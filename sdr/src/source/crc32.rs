/// The zlib CRC-32, which guards every ESP-SDR payload.
pub trait Crc32 {
    fn crc32(&self) -> u32;
}

impl Crc32 for [u8] {
    fn crc32(&self) -> u32 {
        !self.iter().fold(u32::MAX, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |crc, _| (crc >> 1) ^ (0xEDB8_8320 * (crc & 1)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check value every CRC catalogue lists for CRC-32/ISO-HDLC.
    #[test]
    fn matches_the_published_check_value() {
        assert_eq!(b"123456789".crc32(), 0xCBF4_3926);
    }
}
