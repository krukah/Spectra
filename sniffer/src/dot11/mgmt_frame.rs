use super::{FrameType, MgmtSubtype};

/// A parsed management frame: fixed-size, `Copy` and zero-alloc, so it moves
/// cleanly through a `static` channel out of the sniffer callback.
#[derive(Debug, Clone, Copy)]
pub struct MgmtFrame {
    subtype: MgmtSubtype,
    source: [u8; 6],
    bssid: [u8; 6],
    ssid_bytes: [u8; Self::MAX_SSID_LEN],
    ssid_len: u8,
    channel: Option<u8>,
}

impl MgmtFrame {
    /// Frame Ctrl (2), Duration (2), Addr1..3 (6 each), Seq (2).
    pub const MAC_HEADER_LEN: usize = 24;
    /// Beacons and probe responses: timestamp (8), interval (2), caps (2).
    pub const BEACON_FIXED_LEN: usize = 12;
    pub const MAX_SSID_LEN: usize = 32;

    const EID_SSID: u8 = 0;
    const EID_DS_PARAMS: u8 = 3;

    /// Parse a raw 802.11 frame: `None` for untracked subtypes and short or
    /// malformed buffers. Never panics, since the input is hostile radio data.
    pub fn parse(frame: &[u8]) -> Option<Self> {
        if frame.len() < Self::MAC_HEADER_LEN {
            return None;
        }
        let fc0 = frame[0];
        if FrameType::from(fc0) != FrameType::Management {
            return None;
        }
        let subtype = MgmtSubtype::from(fc0);

        let ie_start = match subtype {
            MgmtSubtype::Beacon | MgmtSubtype::ProbeResponse => Self::MAC_HEADER_LEN + Self::BEACON_FIXED_LEN,
            MgmtSubtype::ProbeRequest => Self::MAC_HEADER_LEN,
            MgmtSubtype::Other(_) => return None,
        };

        let mut source = [0u8; 6];
        let mut bssid = [0u8; 6];
        source.copy_from_slice(&frame[10..16]);
        bssid.copy_from_slice(&frame[16..22]);

        let mut out = Self {
            subtype,
            source,
            bssid,
            ssid_bytes: [0u8; Self::MAX_SSID_LEN],
            ssid_len: 0,
            channel: None,
        };
        out.read_ies(frame.get(ie_start..).unwrap_or(&[]));
        Some(out)
    }

    pub fn subtype(&self) -> MgmtSubtype {
        self.subtype
    }

    /// Transmitter address (Addr2): the AP for beacons, the probing client for
    /// probe requests.
    pub fn source(&self) -> &[u8; 6] {
        &self.source
    }

    /// BSSID (Addr3).
    pub fn bssid(&self) -> &[u8; 6] {
        &self.bssid
    }

    /// Channel from the DS-Parameter-Set IE, if the frame advertised one.
    pub fn channel(&self) -> Option<u8> {
        self.channel
    }

    /// SSID bytes: may be non-UTF-8, may be empty (hidden or wildcard).
    pub fn ssid(&self) -> &[u8] {
        &self.ssid_bytes()[..usize::from(self.ssid_len())]
    }

    /// The SSID buffer, `MAX_SSID_LEN` bytes of which `ssid_len` are set.
    fn ssid_bytes(&self) -> &[u8; Self::MAX_SSID_LEN] {
        &self.ssid_bytes
    }

    fn ssid_bytes_mut(&mut self) -> &mut [u8; Self::MAX_SSID_LEN] {
        &mut self.ssid_bytes
    }

    fn ssid_len(&self) -> u8 {
        self.ssid_len
    }

    fn ssid_len_mut(&mut self) -> &mut u8 {
        &mut self.ssid_len
    }

    fn channel_mut(&mut self) -> &mut Option<u8> {
        &mut self.channel
    }

    /// Walk the tagged information elements, each `[id, len, len bytes...]`,
    /// stopping cleanly at the first truncated one.
    fn read_ies(&mut self, mut ies: &[u8]) {
        while ies.len() >= 2 {
            let id = ies[0];
            let len = usize::from(ies[1]);
            let Some(body) = ies.get(2..2 + len) else { break };
            match id {
                Self::EID_SSID => {
                    let n = core::cmp::min(len, Self::MAX_SSID_LEN);
                    self.ssid_bytes_mut()[..n].copy_from_slice(&body[..n]);
                    *self.ssid_len_mut() = n as u8;
                }
                Self::EID_DS_PARAMS => {
                    if let Some(&ch) = body.first() {
                        *self.channel_mut() = Some(ch);
                    }
                }
                _ => {}
            }
            ies = &ies[2 + len..];
        }
    }
}
