//! Layers 0 and 1: where samples come from. Downstream only sees `&[Iq]`, so a
//! radio, a capture and a signal generator are interchangeable.

mod file;
mod iq_source;
mod rng;
#[cfg(feature = "soapy")]
mod soapy;
mod synthetic;

#[cfg(test)]
mod tests;

pub use file::FileSource;
pub use iq_source::IqSource;
pub use rng::Rng;
#[cfg(feature = "soapy")]
pub use soapy::SoapySource;
pub use synthetic::SyntheticSource;
