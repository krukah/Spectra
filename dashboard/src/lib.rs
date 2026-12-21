//! Live terminal dashboard for the Spectra Wi-Fi record stream.
//!
//! Split so that everything worth testing is testable without a terminal or a
//! radio attached:
//!
//! - [`record`] — parsing one line. Pure, total, never fails.
//! - [`state`] — aggregating lines into networks and clients. Pure, time injected.
//! - [`oui`] — MAC prefix to manufacturer. Pure.
//! - [`source`] — where lines come from. The only part that touches the world.
//! - `ui` (binary only) — drawing. Kept thin, because it is the one piece a
//!   test cannot meaningfully assert on.

pub mod oui;
pub mod record;
pub mod source;
pub mod state;
