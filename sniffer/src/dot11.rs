//! Minimal, allocation-free 802.11 management-frame parser.
//!
//! Only what a passive sniffer needs: pull the SSID, BSSID, source address, and
//! DS-parameter channel out of Beacon / Probe-Request / Probe-Response
//! management frames. Pure `core` — no `std`, no `alloc`, no external crates —
//! so it compiles anywhere and is trivial to unit-test on the host.
//!
//! Frame layout (IEEE 802.11, little-endian on the wire):
//!
//! ```text
//!  0            2          4        10        16        22    24
//!  +------------+----------+--------+---------+---------+-----+ ...
//!  | Frame Ctrl | Duration | Addr1  |  Addr2  |  Addr3  | Seq | body
//!  +------------+----------+--------+---------+---------+-----+
//! ```
//!
//! The management MAC header is always 24 bytes. Beacons and Probe-Responses
//! then carry a 12-byte fixed block (timestamp / interval / capability) before
//! the information elements; Probe-Requests jump straight to the IEs.

pub const MAC_HEADER_LEN: usize = 24;
pub const BEACON_FIXED_LEN: usize = 12; // timestamp(8) + interval(2) + caps(2)
pub const MAX_SSID_LEN: usize = 32;

/// 802.11 frame type — bits 2-3 of the first Frame-Control byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameType {
    Management,
    Control,
    Data,
    Extension,
}

/// Management subtypes we track — bits 4-7 of the first Frame-Control byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MgmtSubtype {
    ProbeRequest,  // 0x4
    ProbeResponse, // 0x5
    Beacon,        // 0x8
    Other(u8),
}

/// A parsed management frame — fixed-size, `Copy`, zero-alloc, so it moves
/// cleanly through a `static` channel out of the sniffer callback.
#[derive(Debug, Clone, Copy)]
pub struct MgmtFrame {
    pub subtype: MgmtSubtype,
    /// Transmitter / source address (Addr2). For beacons this is the AP; for
    /// probe requests this is the *client* doing the probing.
    pub source: [u8; 6],
    /// BSSID (Addr3).
    pub bssid: [u8; 6],
    /// SSID bytes — may be non-UTF8, may be empty (hidden / wildcard).
    ssid: [u8; MAX_SSID_LEN],
    ssid_len: u8,
    /// Channel from the DS-Parameter-Set IE, if the frame advertised one.
    pub channel: Option<u8>,
}

impl MgmtFrame {
    pub fn ssid(&self) -> &[u8] {
        &self.ssid[..self.ssid_len as usize]
    }
    pub fn ssid_is_hidden(&self) -> bool {
        self.ssid_len == 0
    }
}

#[inline]
fn frame_type(fc0: u8) -> FrameType {
    match (fc0 >> 2) & 0b11 {
        0 => FrameType::Management,
        1 => FrameType::Control,
        2 => FrameType::Data,
        _ => FrameType::Extension,
    }
}

#[inline]
fn mgmt_subtype(fc0: u8) -> MgmtSubtype {
    match (fc0 >> 4) & 0b1111 {
        0x4 => MgmtSubtype::ProbeRequest,
        0x5 => MgmtSubtype::ProbeResponse,
        0x8 => MgmtSubtype::Beacon,
        other => MgmtSubtype::Other(other),
    }
}

/// Parse a raw 802.11 frame. Returns `None` if it isn't a management subtype we
/// track, or the buffer is too short / malformed. Never panics, never indexes
/// out of bounds — every slice access is bounds-checked, which matters because
/// the input is attacker-controlled radio data.
pub fn parse_mgmt(frame: &[u8]) -> Option<MgmtFrame> {
    if frame.len() < MAC_HEADER_LEN {
        return None;
    }
    let fc0 = frame[0];
    if frame_type(fc0) != FrameType::Management {
        return None;
    }
    let subtype = mgmt_subtype(fc0);

    let ie_start = match subtype {
        MgmtSubtype::Beacon | MgmtSubtype::ProbeResponse => MAC_HEADER_LEN + BEACON_FIXED_LEN,
        MgmtSubtype::ProbeRequest => MAC_HEADER_LEN,
        MgmtSubtype::Other(_) => return None,
    };

    let mut source = [0u8; 6];
    let mut bssid = [0u8; 6];
    source.copy_from_slice(&frame[10..16]);
    bssid.copy_from_slice(&frame[16..22]);

    let mut out = MgmtFrame {
        subtype,
        source,
        bssid,
        ssid: [0u8; MAX_SSID_LEN],
        ssid_len: 0,
        channel: None,
    };

    parse_ies(frame.get(ie_start..).unwrap_or(&[]), &mut out);
    Some(out)
}

/// Walk the tagged information elements: each is `[id, len, len bytes...]`.
fn parse_ies(mut ies: &[u8], out: &mut MgmtFrame) {
    const EID_SSID: u8 = 0;
    const EID_DS_PARAMS: u8 = 3;

    while ies.len() >= 2 {
        let id = ies[0];
        let len = ies[1] as usize;
        let body = match ies.get(2..2 + len) {
            Some(b) => b,
            None => break, // truncated / malformed — stop cleanly
        };
        match id {
            EID_SSID => {
                let n = core::cmp::min(len, MAX_SSID_LEN);
                out.ssid[..n].copy_from_slice(&body[..n]);
                out.ssid_len = n as u8;
            }
            EID_DS_PARAMS => {
                if let Some(&ch) = body.first() {
                    out.channel = Some(ch);
                }
            }
            _ => {}
        }
        ies = &ies[2 + len..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A hand-built beacon: broadcast DA, BSSID 00:11:22:33:44:55,
    // SSID "Test", DS-params channel 6.
    const BEACON: &[u8] = &[
        0x80, 0x00, // frame control: mgmt(0) / beacon(8)
        0x00, 0x00, // duration
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, // Addr1 (DA) broadcast
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, // Addr2 (SA / BSSID)
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, // Addr3 (BSSID)
        0x00, 0x00, // seq control
        0, 0, 0, 0, 0, 0, 0, 0, // timestamp
        0x64, 0x00, // beacon interval
        0x01, 0x04, // capability info
        0x00, 0x04, b'T', b'e', b's', b't', // IE: SSID "Test"
        0x03, 0x01, 0x06, // IE: DS params, channel 6
    ];

    #[test]
    fn parses_beacon() {
        let f = parse_mgmt(BEACON).expect("should parse");
        assert_eq!(f.subtype, MgmtSubtype::Beacon);
        assert_eq!(f.source, [0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        assert_eq!(f.bssid, [0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        assert_eq!(f.ssid(), b"Test");
        assert_eq!(f.channel, Some(6));
        assert!(!f.ssid_is_hidden());
    }

    #[test]
    fn rejects_short_and_nonmgmt() {
        assert!(parse_mgmt(&[0x80, 0x00]).is_none()); // too short
        let mut data = [0u8; 40];
        data[0] = 0x08; // type 2 = data frame
        assert!(parse_mgmt(&data).is_none());
    }

    #[test]
    fn truncated_ie_does_not_panic() {
        // SSID IE claims 32 bytes but the buffer ends early.
        let mut v = BEACON[..36].to_vec();
        v.extend_from_slice(&[0x00, 0x20, b'x']); // id=0 len=32, only 1 byte
        assert!(parse_mgmt(&v).is_some()); // parses what it can, no panic
    }
}
