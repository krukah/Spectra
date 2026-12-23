//! Live terminal dashboard for the Spectra Wi-Fi record stream.
//!
//! Everything worth testing runs without a terminal or a radio: parsing and
//! aggregation are pure and take time as an argument. The README maps the files.

mod age;
mod app;
mod cli;
mod cli_error;
mod ellipsize;
mod signal;

pub mod client;
pub mod dashboard;
pub mod input;
pub mod kind;
pub mod line;
pub mod mac;
pub mod network;
pub mod obs;
pub mod oui;
pub mod sort_key;
pub mod status;

#[cfg(test)]
mod tests;

pub use cli::Cli;
pub use cli_error::CliError;
pub use client::Client;
pub use dashboard::Dashboard;
pub use input::Input;
pub use kind::Kind;
pub use line::Line;
pub use mac::Mac;
pub use network::Network;
pub use obs::Obs;
pub use oui::Oui;
pub use sort_key::SortKey;
pub use status::Status;
