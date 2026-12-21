use super::CRC_POLY;

/// The byte-level Mode S operations: parity and hex rendering.
pub trait ModeS {
    /// Running CRC remainder: zero over a whole valid frame, the parity over a payload.
    fn crc(&self) -> u32;
    /// Uppercase hex.
    fn hex(&self) -> String;
}

impl ModeS for [u8] {
    fn crc(&self) -> u32 {
        let mut rem: u32 = 0;
        for &b in self {
            rem ^= u32::from(b) << 16;
            for _ in 0..8 {
                rem = if rem & 0x80_0000 != 0 { (rem << 1) ^ CRC_POLY } else { rem << 1 };
                rem &= 0x00FF_FFFF;
            }
        }
        rem
    }

    fn hex(&self) -> String {
        const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
        self.iter()
            .flat_map(|&b| [b >> 4, b & 0x0F])
            .map(|d| char::from(DIGITS[usize::from(d)]))
            .collect()
    }
}
