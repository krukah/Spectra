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
    #[error("opening ESP-SDR board {}: {source}", path.display())]
    EspOpen { path: PathBuf, source: io::Error },
    #[error("the board did not answer {0:?}; is it running ESP-SDR, and is the port free?")]
    EspSilent(String),
    #[error("the board answered {command:?} with {reply:?}")]
    EspRefused { command: String, reply: String },
    #[error("a burst arrived corrupted (CRC mismatch)")]
    EspCrc,
    #[error("the board samples at {offered} Msps, not {rate}; pass --rate")]
    EspRate { rate: f64, offered: String },
    #[error("the board tunes in whole MHz from 1850 up, not {0}; pass --freq")]
    EspFreq(f64),
    #[error("esp source needs a serial port: --source esp:PATH (scripts/ports.sh lists them)")]
    MissingPort,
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
    #[error("unknown source kind {0:?} (want synthetic, file:PATH, esp:PORT, or soapy)")]
    UnknownSource(String),
    #[error("decode needs at least one hex message")]
    NoMessages,
}
