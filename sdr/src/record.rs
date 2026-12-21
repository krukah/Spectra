//! Layer 5: the wire format, deliberately identical in spirit to the ESP32
//! firmware's `protocol.rs`.
//!
//! One newline-terminated ASCII record per observation, tab-separated, with
//! `#`-prefixed status lines carrying counters. Keeping the format the same
//! across a Wi-Fi sniffer and an SDR receiver means the same shell pipeline
//! works on both:
//!
//! ```text
//! A   <ICAO>   <DF>  <TC>  <CALLSIGN>  <ALT_FT>  <LAT>     <LON>
//! A   4840D6   17    4     KLM1023     -         -         -
//! A   40621D   17    11    -           38000     -         -
//! A   40621D   17    11    -           38000     52.25720  3.91937
//! # up=5s samples=10485760 cand=42 frames=7 crcrej=35
//! ```
//!
//! `-` means "not present", which is the common case: identification frames
//! carry no altitude, position frames carry no callsign, and a position stays
//! `-` until a matched even/odd CPR pair has been seen — note the first
//! position record above has altitude but no coordinate, and the second one
//! completes the pair.

use crate::adsb::Frame;

/// One aircraft observation. `pos` is the resolved coordinate, if the CPR
/// tracker was able to produce one from this frame.
pub fn format_frame(f: &Frame, pos: Option<(f64, f64)>) -> String {
    let icao = f
        .icao
        .map(|v| format!("{v:06X}"))
        .unwrap_or_else(|| "-".into());
    let tc = f.tc.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
    let callsign = f.callsign.clone().unwrap_or_else(|| "-".into());
    let alt = f
        .altitude_ft
        .map(|v| v.to_string())
        .unwrap_or_else(|| "-".into());
    let (lat, lon) = match pos {
        Some((la, lo)) => (format!("{la:.5}"), format!("{lo:.5}")),
        None => ("-".into(), "-".into()),
    };

    format!("A\t{icao}\t{}\t{tc}\t{callsign}\t{alt}\t{lat}\t{lon}", f.df)
}

/// Diagnostic status line.
///
/// Reading it, in the same spirit as the firmware's counters:
///
/// - `samples` not climbing → the source is not delivering; check the device.
/// - `cand=0` → nothing even looks like a preamble; wrong frequency, wrong
///   gain, or no antenna.
/// - `cand` climbing, `frames=0` → the front end is fine and every candidate is
///   failing CRC. Expected in pure noise; if it persists with an antenna
///   attached, suspect sample rate or a decoder bug.
/// - `frames` climbing → working.
pub fn format_status(
    up_secs: u64,
    samples: u64,
    candidates: u64,
    frames: u64,
    crc_rejects: u64,
    aircraft: usize,
) -> String {
    format!(
        "# up={up_secs}s samples={samples} cand={candidates} frames={frames} \
         crcrej={crc_rejects} aircraft={aircraft}"
    )
}

/// Header describing the run, emitted once at startup.
pub fn format_header(source: &str, sample_rate: f64, center_freq: f64) -> String {
    format!(
        "# source={source} rate={:.3}Msps center={:.3}MHz",
        sample_rate / 1e6,
        center_freq / 1e6
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adsb::demo_messages;

    #[test]
    fn identification_record() {
        let f = Frame::parse(&demo_messages()[0]).unwrap();
        assert_eq!(format_frame(&f, None), "A\t4840D6\t17\t4\tKLM1023\t-\t-\t-");
    }

    #[test]
    fn position_record_without_a_fix_yet() {
        let f = Frame::parse(&demo_messages()[1]).unwrap();
        assert_eq!(format_frame(&f, None), "A\t40621D\t17\t11\t-\t38000\t-\t-");
    }

    #[test]
    fn position_record_with_a_fix() {
        let f = Frame::parse(&demo_messages()[1]).unwrap();
        assert_eq!(
            format_frame(&f, Some((52.2572, 3.91937))),
            "A\t40621D\t17\t11\t-\t38000\t52.25720\t3.91937"
        );
    }

    /// Records must stay parseable by `cut -f`, so the field count is fixed
    /// even when values are absent.
    #[test]
    fn every_record_has_eight_fields() {
        for m in demo_messages() {
            let f = Frame::parse(&m).unwrap();
            assert_eq!(format_frame(&f, None).split('\t').count(), 8);
            assert_eq!(format_frame(&f, Some((1.0, 2.0))).split('\t').count(), 8);
        }
    }

    #[test]
    fn status_is_a_comment() {
        assert!(format_status(5, 100, 4, 2, 2, 1).starts_with('#'));
        assert!(format_header("synthetic", 2e6, 1.09e9).starts_with('#'));
    }
}
