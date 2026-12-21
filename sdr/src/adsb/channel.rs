/// 1090 MHz. Every ADS-B transmitter in the world is here.
pub const CENTER_FREQ: f64 = 1_090_000_000.0;

/// 2 Msps: one bit is 2 samples and one half-bit is 1, so nothing resamples.
pub const SAMPLE_RATE: f64 = 2_000_000.0;

/// Samples per microsecond at [`SAMPLE_RATE`].
pub const SAMPLES_PER_US: usize = 2;

/// The preamble is 8 µs.
pub const PREAMBLE_US: usize = 8;
/// ...which is this many samples.
pub const PREAMBLE_SAMPLES: usize = PREAMBLE_US * SAMPLES_PER_US;

/// Preamble samples that carry energy: 0, 1.0, 3.5 and 4.5 µs.
pub const PREAMBLE_HIGH: [usize; 4] = [0, 2, 7, 9];
/// Preamble samples that stay quiet. With [`PREAMBLE_HIGH`], the whole detector.
pub const PREAMBLE_LOW: [usize; 6] = [1, 3, 4, 5, 6, 8];

/// Long (DF >= 16) Mode S frames are 112 bits.
pub const LONG_BITS: usize = 112;
/// Short Mode S frames are 56 bits.
pub const SHORT_BITS: usize = 56;

/// Mode S CRC generator polynomial.
pub const CRC_POLY: u32 = 0x00FF_F409;
