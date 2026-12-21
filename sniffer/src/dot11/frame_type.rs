/// 802.11 frame type, bits 2-3 of the first Frame-Control byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameType {
    Management,
    Control,
    Data,
    Extension,
}

impl From<u8> for FrameType {
    #[inline]
    fn from(fc0: u8) -> Self {
        match (fc0 >> 2) & 0b11 {
            0 => Self::Management,
            1 => Self::Control,
            2 => Self::Data,
            _ => Self::Extension,
        }
    }
}
