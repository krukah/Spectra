//! Layer 4: ADS-B / Mode S decoding.
//!
//! This is the layer that corresponds to `dot11.rs` in the ESP32 firmware —
//! bytes in, structured observations out — and like that module it is pure,
//! dependency-free, and unit-tested against known-good vectors.
//!
//! ADS-B is the friendliest real-world signal to decode from raw IQ:
//!
//! - **Pulse-position modulation.** Each bit occupies 1 µs; a pulse in the
//!   first half means `1`, in the second half means `0`. There is no carrier to
//!   recover, no phase to track, no equaliser. Take `|IQ|` and compare two
//!   numbers.
//! - **A fixed 8 µs preamble** with pulses at 0, 1.0, 3.5 and 4.5 µs, which
//!   makes frame detection a small correlation rather than a search.
//! - **A 24-bit CRC** that is strong enough to make false positives rare, so
//!   you can be aggressive about candidate detection and let the CRC arbitrate.

pub mod cpr;
pub mod demod;

/// 1090 MHz. Every ADS-B transmitter in the world is here.
pub const CENTER_FREQ: f64 = 1_090_000_000.0;

/// 2 Msps gives exactly 2 samples per microsecond, so one bit is 2 samples and
/// each half-bit is exactly 1. Choosing a rate that divides the symbol period
/// evenly removes all resampling and fractional-index arithmetic from the
/// decoder. (`dump1090` historically used this rate for the same reason.)
pub const SAMPLE_RATE: f64 = 2_000_000.0;

/// Samples per microsecond at [`SAMPLE_RATE`].
pub const SAMPLES_PER_US: usize = 2;

/// The preamble is 8 µs.
pub const PREAMBLE_US: usize = 8;
/// ...which is this many samples.
pub const PREAMBLE_SAMPLES: usize = PREAMBLE_US * SAMPLES_PER_US;

/// Sample offsets within the preamble that should carry energy: 0, 1.0, 3.5 and
/// 4.5 µs, i.e. every 0.5 µs step is one sample.
pub const PREAMBLE_HIGH: [usize; 4] = [0, 2, 7, 9];
/// Offsets that should be quiet. Together with [`PREAMBLE_HIGH`] this is the
/// entire frame-detection criterion.
pub const PREAMBLE_LOW: [usize; 6] = [1, 3, 4, 5, 6, 8];

/// Long (DF >= 16) Mode S frames are 112 bits; short ones are 56.
pub const LONG_BITS: usize = 112;
pub const SHORT_BITS: usize = 56;

/// Mode S CRC generator polynomial.
pub const CRC_POLY: u32 = 0x00FF_F409;

/// 6-bit character set for ADS-B identification messages. Index is the raw
/// 6-bit value; `?` marks unassigned code points.
const CHARSET: &[u8; 64] = b"?ABCDEFGHIJKLMNOPQRSTUVWXYZ????? ???????????????0123456789??????";

/// Running Mode S CRC remainder over `bytes`.
///
/// For a correctly received frame the remainder across the *whole* message —
/// payload and the trailing 24-bit parity together — is zero. Running it over
/// the payload alone instead yields the parity to append, which is how
/// [`demod::modulate`] builds valid test frames.
pub fn crc(bytes: &[u8]) -> u32 {
    let mut rem: u32 = 0;
    for &b in bytes {
        rem ^= (b as u32) << 16;
        for _ in 0..8 {
            rem = if rem & 0x80_0000 != 0 {
                (rem << 1) ^ CRC_POLY
            } else {
                rem << 1
            };
            rem &= 0x00FF_FFFF;
        }
    }
    rem
}

/// Expected frame length in bits for a given downlink format.
pub fn bits_for_df(df: u8) -> usize {
    if df >= 16 {
        LONG_BITS
    } else {
        SHORT_BITS
    }
}

/// A validated Mode S frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub raw: Vec<u8>,
    /// Downlink format, the top 5 bits. 17 is ADS-B extended squitter.
    pub df: u8,
    /// 24-bit aircraft address. Present for DF17/18, which carry it in clear.
    pub icao: Option<u32>,
    /// Type code, the top 5 bits of the ME field. Determines what follows.
    pub tc: Option<u8>,
    /// Flight identification, for TC 1..=4.
    pub callsign: Option<String>,
    /// Barometric altitude in feet, for airborne position TC 9..=18.
    pub altitude_ft: Option<i32>,
    /// Raw compact position, for airborne position TC 9..=18. Needs an
    /// even/odd pair to become a coordinate — see [`cpr::Tracker`].
    pub cpr: Option<cpr::Cpr>,
}

impl Frame {
    /// Validate and decode. Returns `None` if the CRC does not clear, which is
    /// the decoder's entire defence against noise being mistaken for a frame.
    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.len() != 14 && raw.len() != 7 {
            return None;
        }
        if crc(raw) != 0 {
            return None;
        }

        let df = raw[0] >> 3;
        let mut frame = Frame {
            raw: raw.to_vec(),
            df,
            icao: None,
            tc: None,
            callsign: None,
            altitude_ft: None,
            cpr: None,
        };

        // DF17 (and DF18) put the address in the clear at bytes 1..4. Other
        // formats overlay it onto the parity, which needs a candidate list to
        // recover — deliberately out of scope here.
        if (df == 17 || df == 18) && raw.len() == 14 {
            frame.icao = Some(((raw[1] as u32) << 16) | ((raw[2] as u32) << 8) | raw[3] as u32);

            let me = &raw[4..11];
            let tc = me[0] >> 3;
            frame.tc = Some(tc);

            match tc {
                1..=4 => frame.callsign = decode_callsign(me),
                9..=18 => {
                    frame.altitude_ft = decode_altitude(me);
                    frame.cpr = cpr::Cpr::from_me(me);
                }
                _ => {}
            }
        }

        Some(frame)
    }
}

/// Eight 6-bit characters packed into the 48 bits following the ME type code.
fn decode_callsign(me: &[u8]) -> Option<String> {
    if me.len() < 7 {
        return None;
    }
    let mut out = String::with_capacity(8);
    for i in 0..8 {
        let bit = i * 6;
        let byte = 1 + bit / 8;
        let shift = bit % 8;
        // A 6-bit field straddles a byte boundary whenever shift > 2.
        let raw = if shift <= 2 {
            (me[byte] >> (2 - shift)) & 0x3F
        } else {
            let hi = (me[byte] as u16) << 8;
            let lo = *me.get(byte + 1)? as u16;
            (((hi | lo) >> (10 - shift)) & 0x3F) as u8
        };
        out.push(CHARSET[raw as usize] as char);
    }
    let trimmed = out.trim_end().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// 12-bit barometric altitude from an airborne position message.
///
/// Only the Q-bit-set encoding (25 ft increments) is handled; Q=0 uses Gillham
/// coding, which is legacy and rare above 50,000 ft.
fn decode_altitude(me: &[u8]) -> Option<i32> {
    if me.len() < 3 {
        return None;
    }
    let alt12 = ((me[1] as u32) << 4) | ((me[2] as u32) >> 4);
    if alt12 == 0 {
        return None;
    }
    let q = (alt12 >> 4) & 1;
    if q != 1 {
        return None;
    }
    // Drop the Q bit and rejoin the two halves.
    let n = ((alt12 >> 5) << 4) | (alt12 & 0x0F);
    Some(n as i32 * 25 - 1000)
}

/// Parse a hex string into bytes. Convenience for tests and the CLI.
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Render bytes as uppercase hex.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Real, CRC-valid ADS-B frames, used to drive the synthetic source and as
/// decoder test vectors. All are widely published examples.
///
/// 1. Identification from KLM1023.
/// 2. Airborne position at 38,000 ft, **even** CPR format.
/// 3. The matching **odd** frame from the same aircraft.
///
/// The last two are a matched pair on purpose: with both present the synthetic
/// source exercises the full CPR path and resolves an actual coordinate, rather
/// than stopping at "position message received".
pub fn demo_messages() -> Vec<Vec<u8>> {
    [
        "8D4840D6202CC371C32CE0576098",
        "8D40621D58C382D690C8AC2863A7",
        "8D40621D58C386435CC412692AD6",
    ]
    .iter()
    .filter_map(|s| from_hex(s))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strongest single check in this file: real frames off the air must
    /// have a zero CRC residual. If the polynomial or bit order were wrong,
    /// this fails and nothing else can be trusted.
    #[test]
    fn real_frames_have_zero_crc_residual() {
        for msg in demo_messages() {
            assert_eq!(crc(&msg), 0, "CRC failed for {}", to_hex(&msg));
        }
    }

    #[test]
    fn corrupting_any_bit_breaks_the_crc() {
        let msg = &demo_messages()[0];
        for byte in 0..msg.len() {
            for bit in 0..8 {
                let mut bad = msg.clone();
                bad[byte] ^= 1 << bit;
                assert_ne!(
                    crc(&bad),
                    0,
                    "flipping byte {byte} bit {bit} went undetected"
                );
            }
        }
    }

    /// Running the CRC over a payload yields the parity that makes the full
    /// message clear. This is what lets us synthesise valid frames.
    #[test]
    fn parity_generation_round_trips() {
        let payload = &demo_messages()[0][..11];
        let parity = crc(payload);
        let mut full = payload.to_vec();
        full.extend_from_slice(&parity.to_be_bytes()[1..]);
        assert_eq!(crc(&full), 0);
        assert_eq!(full, demo_messages()[0]);
    }

    #[test]
    fn decodes_identification() {
        let f = Frame::parse(&demo_messages()[0]).expect("valid frame");
        assert_eq!(f.df, 17);
        assert_eq!(f.icao, Some(0x4840D6));
        assert_eq!(f.tc, Some(4));
        assert_eq!(f.callsign.as_deref(), Some("KLM1023"));
        assert_eq!(f.altitude_ft, None);
    }

    #[test]
    fn decodes_airborne_altitude() {
        let f = Frame::parse(&demo_messages()[1]).expect("valid frame");
        assert_eq!(f.df, 17);
        assert_eq!(f.icao, Some(0x40621D));
        assert_eq!(f.tc, Some(11));
        assert_eq!(f.altitude_ft, Some(38000));
        assert_eq!(f.callsign, None);
    }

    #[test]
    fn rejects_bad_crc_and_bad_length() {
        let mut bad = demo_messages()[0].clone();
        bad[5] ^= 0x01;
        assert!(Frame::parse(&bad).is_none());
        assert!(Frame::parse(&[0u8; 9]).is_none());
    }

    #[test]
    fn hex_round_trips() {
        let m = &demo_messages()[0];
        assert_eq!(from_hex(&to_hex(m)).as_ref(), Some(m));
        assert!(from_hex("ABC").is_none());
    }

    #[test]
    fn df_length_rule() {
        assert_eq!(bits_for_df(17), LONG_BITS);
        assert_eq!(bits_for_df(11), SHORT_BITS);
    }
}
