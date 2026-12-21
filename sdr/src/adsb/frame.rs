use super::{Cpr, LONG_BITS, ModeS, SHORT_BITS, Unhex};

/// 6-bit character set for identification messages; `?` marks unassigned codes.
const CHARSET: &[u8; 64] = b"?ABCDEFGHIJKLMNOPQRSTUVWXYZ????? ???????????????0123456789??????";

/// A validated Mode S frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    raw: Vec<u8>,
    df: u8,
    icao: Option<u32>,
    tc: Option<u8>,
    callsign: Option<String>,
    altitude_ft: Option<i32>,
    cpr: Option<Cpr>,
}

impl Frame {
    /// Validate and decode. `None` unless the CRC clears, the decoder's one defence against noise.
    #[must_use]
    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.len() != 14 && raw.len() != 7 {
            return None;
        }
        if raw.crc() != 0 {
            return None;
        }

        let df = raw[0] >> 3;
        let mut frame = Self {
            raw: raw.to_vec(),
            df,
            icao: None,
            tc: None,
            callsign: None,
            altitude_ft: None,
            cpr: None,
        };

        // DF17/18 carry the address in the clear; other formats overlay it on
        // the parity, which needs a candidate list and is out of scope.
        if (df == 17 || df == 18) && raw.len() == 14 {
            *frame.icao_mut() = Some((u32::from(raw[1]) << 16) | (u32::from(raw[2]) << 8) | u32::from(raw[3]));

            let me = &raw[4..11];
            let tc = me[0] >> 3;
            *frame.tc_mut() = Some(tc);

            match tc {
                1..=4 => *frame.callsign_mut() = Self::callsign_of(me),
                9..=18 => {
                    *frame.altitude_ft_mut() = Self::altitude_of(me);
                    *frame.cpr_mut() = Cpr::from_me(me);
                }
                _ => {}
            }
        }

        Some(frame)
    }

    /// Expected frame length in bits for a downlink format.
    #[must_use]
    pub fn bits_for(df: u8) -> usize {
        if df >= 16 { LONG_BITS } else { SHORT_BITS }
    }

    /// Real CRC-valid frames: KLM1023's identification, then an even and an odd
    /// airborne position from 40621D, a matched pair that resolves a coordinate.
    #[must_use]
    pub fn demo_messages() -> Vec<Vec<u8>> {
        [
            "8D4840D6202CC371C32CE0576098",
            "8D40621D58C382D690C8AC2863A7",
            "8D40621D58C386435CC412692AD6",
        ]
        .iter()
        .filter_map(|s| s.unhex())
        .collect()
    }

    /// The raw bytes, parity included.
    #[must_use]
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    /// Downlink format, the top 5 bits. 17 is ADS-B extended squitter.
    #[must_use]
    pub fn df(&self) -> u8 {
        self.df
    }

    /// 24-bit aircraft address, for DF17/18.
    #[must_use]
    pub fn icao(&self) -> Option<u32> {
        self.icao
    }

    /// Type code, the top 5 bits of the ME field.
    #[must_use]
    pub fn tc(&self) -> Option<u8> {
        self.tc
    }

    /// Flight identification, for TC 1..=4.
    #[must_use]
    pub fn callsign(&self) -> Option<&str> {
        self.callsign.as_deref()
    }

    /// Barometric altitude in feet, for airborne position TC 9..=18.
    #[must_use]
    pub fn altitude_ft(&self) -> Option<i32> {
        self.altitude_ft
    }

    /// Raw compact position, for TC 9..=18; a [`super::Tracker`] pairs it into a coordinate.
    #[must_use]
    pub fn cpr(&self) -> Option<Cpr> {
        self.cpr
    }

    /// The tab-separated record line, with `-` for absent fields and `pos` the CPR fix, if any.
    #[must_use]
    pub fn record(&self, pos: Option<(f64, f64)>) -> String {
        let icao = self.icao().map_or_else(|| "-".into(), |v| format!("{v:06X}"));
        let tc = self.tc().map_or_else(|| "-".into(), |v| v.to_string());
        let callsign = self.callsign().unwrap_or("-");
        let alt = self.altitude_ft().map_or_else(|| "-".into(), |v| v.to_string());
        let (lat, lon) =
            pos.map_or_else(|| ("-".into(), "-".into()), |(la, lo)| (format!("{la:.5}"), format!("{lo:.5}")));
        format!("A\t{icao}\t{}\t{tc}\t{callsign}\t{alt}\t{lat}\t{lon}", self.df())
    }

    /// Eight 6-bit characters packed into the 48 bits after the ME type code.
    fn callsign_of(me: &[u8]) -> Option<String> {
        if me.len() < 7 {
            return None;
        }
        let mut out = String::with_capacity(8);
        for i in 0..8 {
            let bit = i * 6;
            let byte = 1 + bit / 8;
            let shift = bit % 8;
            // A 6-bit field straddles a byte boundary whenever shift > 2.
            let code = if shift <= 2 {
                (me[byte] >> (2 - shift)) & 0x3F
            } else {
                let pair = (u16::from(me[byte]) << 8) | u16::from(*me.get(byte + 1)?);
                (pair >> (10 - shift)).to_le_bytes()[0] & 0x3F
            };
            out.push(char::from(CHARSET[usize::from(code)]));
        }
        let trimmed = out.trim_end().to_string();
        if trimmed.is_empty() { None } else { Some(trimmed) }
    }

    /// 12-bit barometric altitude. Only the Q-bit encoding (25 ft steps) is
    /// handled; Gillham coding (Q=0) is legacy and rare.
    fn altitude_of(me: &[u8]) -> Option<i32> {
        if me.len() < 3 {
            return None;
        }
        let alt12 = (u32::from(me[1]) << 4) | (u32::from(me[2]) >> 4);
        if alt12 == 0 {
            return None;
        }
        if (alt12 >> 4) & 1 != 1 {
            return None;
        }
        // Drop the Q bit and rejoin the two halves.
        let n = ((alt12 >> 5) << 4) | (alt12 & 0x0F);
        Some(n as i32 * 25 - 1000)
    }

    fn altitude_ft_mut(&mut self) -> &mut Option<i32> {
        &mut self.altitude_ft
    }

    fn callsign_mut(&mut self) -> &mut Option<String> {
        &mut self.callsign
    }

    fn cpr_mut(&mut self) -> &mut Option<Cpr> {
        &mut self.cpr
    }

    fn icao_mut(&mut self) -> &mut Option<u32> {
        &mut self.icao
    }

    fn tc_mut(&mut self) -> &mut Option<u8> {
        &mut self.tc
    }
}
