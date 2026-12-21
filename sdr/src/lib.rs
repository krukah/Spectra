//! A software-defined radio receiver, built around one idea: **everything is a
//! function over a stream of complex samples.**
//!
//! The layer map, and where this crate sits relative to `flips`'s ESP32
//! firmware:
//!
//! ```text
//! Layer 0  hardware transport   SoapySDR            source.rs   (feature "soapy")
//! Layer 1  IQ sample stream     Complex<f32>        Iq, below
//! Layer 2  DSP primitives       window, FFT, mag    dsp.rs
//! Layer 3  flowgraph/scheduler  -- not used yet, see README
//! Layer 4  protocol decode      preamble, PPM, CRC  adsb/
//! Layer 5  transport + display  records, waterfall  record.rs, waterfall.rs
//! ```
//!
//! On the ESP32 the radio hardware handed us parsed bytes and we only ever
//! wrote layers 4 and 5. Here we own everything from the antenna up. Layers 4
//! and 5 keep the same shape they had in the firmware — a bounded queue between
//! a fast producer and a slower writer, tab-separated ASCII records, and `#`
//! status lines carrying counters that distinguish "saw nothing" from "saw
//! things and rejected them all".

pub mod adsb;
pub mod dsp;
pub mod record;
pub mod source;
pub mod waterfall;

/// One complex baseband sample.
///
/// This is the universal currency. A radio, a file, and a signal generator all
/// produce slices of these; a waterfall, a demodulator, and a filter all
/// consume them. Internalising this single type is most of the conceptual jump
/// from "parsed frames arrive" to "I own the signal chain".
///
/// Aliased through `rustfft`'s re-export rather than depending on `num-complex`
/// directly, so there is exactly one `Complex` type in the build graph.
pub type Iq = rustfft::num_complex::Complex<f32>;
