/// Management subtypes we track, bits 4-7 of the first Frame-Control byte:
/// 0x4 probe request, 0x5 probe response, 0x8 beacon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MgmtSubtype {
    ProbeRequest,
    ProbeResponse,
    Beacon,
    Other(u8),
}

impl From<u8> for MgmtSubtype {
    #[inline]
    fn from(fc0: u8) -> Self {
        match (fc0 >> 4) & 0b1111 {
            0x4 => Self::ProbeRequest,
            0x5 => Self::ProbeResponse,
            0x8 => Self::Beacon,
            other => Self::Other(other),
        }
    }
}
