//! Layer 4: ADS-B / Mode S decoding. Bytes in, structured observations out,
//! pure and tested against known-good vectors; the README explains the signal.

mod channel;
mod cpr;
mod demod;
mod frame;
mod mode_s;
mod slot;
mod stats;
#[cfg(test)]
mod tests;
mod tracker;
mod unhex;

pub use channel::*;
pub use cpr::Cpr;
pub use demod::Demod;
pub use frame::Frame;
pub use mode_s::ModeS;
pub use stats::Stats;
pub use tracker::Tracker;
pub use unhex::Unhex;
