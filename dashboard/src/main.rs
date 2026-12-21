//! `dashboard`: live terminal dashboard for the Spectra record stream.

mod age;
mod app;
mod cli;
mod cli_error;
mod ellipsize;
mod signal;

use std::process::ExitCode;

use cli::Cli;
use cli_error::CliError;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    Cli::parse(&args)
        .and_then(Cli::run)
        .map_or_else(CliError::report, |()| ExitCode::SUCCESS)
}
