//! Minimal, allocation-free 802.11 management-frame parser.
//!
//! Pulls the SSID, BSSID, source address and DS-parameter channel out of Beacon,
//! Probe-Request and Probe-Response frames. Pure `core`, so it compiles anywhere
//! and its tests run on the host (`scripts/core.sh`).

mod frame_type;
mod mgmt_frame;
mod mgmt_subtype;

pub use frame_type::FrameType;
pub use mgmt_frame::MgmtFrame;
pub use mgmt_subtype::MgmtSubtype;

#[cfg(test)]
mod tests;
