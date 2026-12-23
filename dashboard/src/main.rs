//! `dashboard`: live terminal dashboard for the Spectra record stream.

use std::process::ExitCode;

use dashboard::{Cli, CliError};

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<String>>();
    Cli::parse(&args)
        .and_then(Cli::run)
        .map_or_else(CliError::report, |()| ExitCode::SUCCESS)
}
