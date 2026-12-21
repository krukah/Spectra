use std::fmt;
use std::io::Write;
use std::process::ExitCode;

use crate::cli::Cli;

/// Every way `dashboard` stops short of a clean exit, `--help` included.
#[derive(Debug)]
pub enum CliError {
    Help,
    UnknownOption(String),
    MissingValue(String),
    NoInput,
    Io(std::io::Error),
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Help => f.write_str(Cli::USAGE),
            Self::UnknownOption(o) => write!(f, "unknown option {o:?}\n\n{}", Cli::USAGE),
            Self::MissingValue(o) => write!(f, "{o} needs a value"),
            Self::NoInput => f.write_str(
                "No serial port found, and no input selected.\n\n\
                 Plug in the devboard, or replay a capture instead:\n  \
                 dashboard --replay tests/capture.tsv\n",
            ),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl CliError {
    /// Print this where it belongs (help to stdout, the rest to stderr) and pick the exit code.
    pub fn report(self) -> ExitCode {
        let (written, code) = match self {
            Self::Help => (write!(std::io::stdout().lock(), "{self}"), ExitCode::SUCCESS),
            Self::UnknownOption(_) => (write!(std::io::stderr().lock(), "{self}"), ExitCode::from(2)),
            _ => (writeln!(std::io::stderr().lock(), "error: {self}"), ExitCode::FAILURE),
        };
        written.map_or(ExitCode::FAILURE, |()| code)
    }
}
