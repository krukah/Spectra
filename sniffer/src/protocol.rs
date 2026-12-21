//! UART wire protocol between the ESP32-S2 (sniffer) and the Flipper (display).
//!
//! Deliberately dead-simple: one newline-terminated ASCII record per
//! observation, tab-separated fields. Trivial to parse on the Flipper side, and
//! human-readable if you just attach a plain serial terminal to debug.
//!
//! ```text
//! <TYPE>\t<BSSID>\t<SOURCE>\t<RSSI>\t<CH>\t<SSID>\n
//! B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tMyNetwork\n
//! ```
//!
//! TYPE is `B` beacon, `R` probe-response, `Q` probe-request, `?` other.
//!
//! SSIDs are attacker-controlled bytes — they can contain tabs, newlines, or
//! invalid UTF-8. We sanitise to printable ASCII so a hostile SSID can never
//! forge extra records or break the Flipper's line parser. This is pure `core`
//! (a small `fmt::Write` cursor over a caller-provided buffer), so no alloc.

use core::fmt::{self, Write};

use crate::dot11::{MgmtFrame, MgmtSubtype};

/// A safe upper bound for one formatted record:
/// tag(1) + 2×MAC(17) + rssi(4) + ch(3) + SSID(32, worst case) + 6 separators
/// + newline. 128 bytes leaves comfortable headroom.
pub const MAX_RECORD_LEN: usize = 128;

/// Upper bound for one status line: five `u32` (10 digits each) plus labels and
/// separators. 96 bytes is comfortable.
pub const MAX_STATUS_LEN: usize = 96;

struct ByteWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> Write for ByteWriter<'a> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let b = s.as_bytes();
        let end = self.pos.checked_add(b.len()).ok_or(fmt::Error)?;
        if end > self.buf.len() {
            return Err(fmt::Error);
        }
        self.buf[self.pos..end].copy_from_slice(b);
        self.pos = end;
        Ok(())
    }
}

/// Format one observation into `buf`. Returns the byte length written, or
/// `None` if `buf` was too small (record dropped rather than truncated).
pub fn format_record(buf: &mut [u8], frame: &MgmtFrame, rssi: i32) -> Option<usize> {
    let mut w = ByteWriter { buf, pos: 0 };

    let tag = match frame.subtype {
        MgmtSubtype::Beacon => "B",
        MgmtSubtype::ProbeResponse => "R",
        MgmtSubtype::ProbeRequest => "Q",
        MgmtSubtype::Other(_) => "?",
    };

    w.write_str(tag).ok()?;
    w.write_char('\t').ok()?;
    write_mac(&mut w, &frame.bssid).ok()?;
    w.write_char('\t').ok()?;
    write_mac(&mut w, &frame.source).ok()?;

    match frame.channel {
        Some(ch) => write!(w, "\t{rssi}\t{ch}\t").ok()?,
        None => write!(w, "\t{rssi}\t?\t").ok()?,
    }

    write_ssid(&mut w, frame.ssid()).ok()?;
    w.write_char('\n').ok()?;
    Some(w.pos)
}

/// Format a diagnostic status line.
///
/// Leads with `#` so it reads as a comment: a record parser can skip these
/// without special-casing, and they can never be mistaken for an observation.
/// Sent over USB only — putting them on the UART would corrupt the Flipper's
/// line parser.
///
/// Reading it: `seen` at zero means the promiscuous callback is not firing at
/// all. `seen` climbing with `mgmt` at zero means the radio works and the parser
/// is rejecting everything. `drop` climbing means the writer is the bottleneck.
pub fn format_status(
    buf: &mut [u8],
    up_secs: u32,
    seen: u32,
    mgmt: u32,
    dropped: u32,
    sent: u32,
) -> Option<usize> {
    let mut w = ByteWriter { buf, pos: 0 };
    writeln!(
        w,
        "# up={up_secs}s seen={seen} mgmt={mgmt} drop={dropped} sent={sent}"
    )
    .ok()?;
    Some(w.pos)
}

fn write_mac(w: &mut ByteWriter, mac: &[u8; 6]) -> fmt::Result {
    for (i, b) in mac.iter().enumerate() {
        if i > 0 {
            w.write_char(':')?;
        }
        write!(w, "{b:02X}")?;
    }
    Ok(())
}

/// Emit the SSID as printable ASCII; anything outside 0x20..=0x7E becomes '.'.
/// This is what makes tabs/newlines in a hostile SSID harmless.
fn write_ssid(w: &mut ByteWriter, ssid: &[u8]) -> fmt::Result {
    if ssid.is_empty() {
        return w.write_str("<hidden>");
    }
    for &b in ssid {
        let c = if (0x20..=0x7e).contains(&b) {
            b as char
        } else {
            '.'
        };
        w.write_char(c)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot11::parse_mgmt;

    const BEACON: &[u8] = &[
        0x80, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x11, 0x22, 0x33, 0x44,
        0x55, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0x64, 0x00,
        0x01, 0x04, 0x00, 0x04, b'T', b'e', b's', b't', 0x03, 0x01, 0x06,
    ];

    #[test]
    fn formats_beacon_record() {
        let f = parse_mgmt(BEACON).unwrap();
        let mut buf = [0u8; MAX_RECORD_LEN];
        let n = format_record(&mut buf, &f, -52).unwrap();
        assert_eq!(
            &buf[..n],
            b"B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tTest\n"
        );
    }

    #[test]
    fn formats_status_line() {
        let mut buf = [0u8; MAX_STATUS_LEN];
        let n = format_status(&mut buf, 42, 1234, 56, 0, 56).unwrap();
        assert_eq!(&buf[..n], b"# up=42s seen=1234 mgmt=56 drop=0 sent=56\n");
    }

    #[test]
    fn status_line_fits_worst_case() {
        // Every counter saturated must still fit MAX_STATUS_LEN.
        let mut buf = [0u8; MAX_STATUS_LEN];
        let m = u32::MAX;
        assert!(format_status(&mut buf, m, m, m, m, m).is_some());
    }

    #[test]
    fn sanitises_hostile_ssid() {
        // SSID containing a tab and a newline must not create extra fields/lines.
        let mut raw = BEACON[..36].to_vec();
        raw.extend_from_slice(&[0x00, 0x03, b'a', b'\t', b'\n']);
        raw.extend_from_slice(&[0x03, 0x01, 0x01]);
        let f = parse_mgmt(&raw).unwrap();
        let mut buf = [0u8; MAX_RECORD_LEN];
        let n = format_record(&mut buf, &f, -70).unwrap();
        let line = core::str::from_utf8(&buf[..n]).unwrap();
        assert_eq!(line.matches('\n').count(), 1); // exactly one terminator
        assert!(line.ends_with("\ta..\n")); // tab & newline both became '.'
    }
}
