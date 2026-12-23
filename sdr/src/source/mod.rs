//! Layers 0 and 1: where samples come from. Downstream only sees `&[Iq]`, so a
//! radio, a capture and a signal generator are interchangeable.

mod crc32;
mod esp;
mod file;
mod iq_source;
mod link;
mod rng;
#[cfg(feature = "soapy")]
mod soapy;
mod synthetic;

pub use crc32::Crc32;
pub use esp::EspSource;
pub use file::FileSource;
pub use iq_source::IqSource;
pub use link::Link;
pub use rng::Rng;
#[cfg(feature = "soapy")]
pub use soapy::SoapySource;
pub use synthetic::SyntheticSource;
