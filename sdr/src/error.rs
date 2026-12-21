use std::io;
use std::path::PathBuf;

/// Everything that stops a command: a bad flag, a missing device, a failed read.
// lint:allow(stringly-error) argv tokens and device strings, echoed verbatim, are the typed values
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("opening IQ capture {}: {source}", path.display())]
    Open { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[cfg(feature = "soapy")]
    #[error("opening SoapySDR device {args:?}: {source}")]
    SoapyOpen { args: String, source: soapysdr::Error },
    #[cfg(feature = "soapy")]
    #[error(transparent)]
    Soapy(#[from] soapysdr::Error),
    #[error(
        "this binary was built without SoapySDR support.\nInstall the library, then rebuild:\n\n    brew install soapysdr soapyrtlsdr\n    cargo build --release --features soapy\n"
    )]
    SoapyUnsupported,
    #[error("unknown command {0:?}")]
    UnknownCommand(String),
    #[error("unknown option {0:?}")]
    UnknownOption(String),
    #[error("{0} needs a value")]
    MissingValue(String),
    #[error("{flag} cannot parse {value:?}")]
    BadValue { flag: String, value: String },
    #[error("--fft must be a power of two >= 8 (got {0})")]
    BadFft(usize),
    #[error("file source needs a path: --source file:PATH")]
    MissingPath,
    #[error("unknown source kind {0:?} (want synthetic, file:PATH, or soapy)")]
    UnknownSource(String),
    #[error("decode needs at least one hex message")]
    NoMessages,
}
