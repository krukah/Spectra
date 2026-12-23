//! Layer 2: the DSP primitives. Magnitude keeps the envelope, enough for any
//! amplitude-modulated scheme; the FFT gives power per bin, a waterfall row.

mod envelope;
mod spectrum;

#[cfg(test)]
mod tests;

pub use envelope::Envelope;
pub use spectrum::Spectrum;
