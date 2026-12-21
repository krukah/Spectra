//! The CLI front end. Argument parsing is hand-rolled to keep the dependency
//! list short enough to audit at a glance.

mod app;
mod opts;

pub use app::App;
pub use opts::Opts;
