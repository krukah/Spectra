//! A software-defined radio receiver: every stage is a function over a stream
//! of complex samples. The README maps the layers onto these modules.

pub mod adsb;
pub mod cli;
pub mod dsp;
mod error;
mod iq;
pub mod source;
pub mod waterfall;

#[cfg(test)]
mod tests;

pub use error::Error;
pub use iq::Iq;
