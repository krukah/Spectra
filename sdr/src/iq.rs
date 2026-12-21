/// One complex baseband sample: what every source yields and every stage consumes.
///
/// Aliased through `rustfft`'s re-export so the build graph holds one `Complex`.
pub type Iq = rustfft::num_complex::Complex<f32>;
