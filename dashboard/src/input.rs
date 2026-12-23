use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

/// Where lines come from. Every source flattens to a channel of lines filled by
/// a background thread, so the UI never blocks on I/O. Replay makes the
/// dashboard usable with no hardware attached.
#[derive(Debug, Clone)]
pub enum Input {
    /// A live serial device, e.g. `/dev/cu.usbmodemSpectra00011`.
    Port(PathBuf),
    /// Lines piped in, so `./scripts/watch.sh | dashboard` works.
    Stdin,
    /// Replay a saved capture at `line_delay` per line.
    Replay { path: PathBuf, line_delay: Duration },
}

impl Input {
    /// The devboard's serial port, in `scripts/watch.sh` order: the sniffer's own
    /// CDC, then a Flipper acting as UART bridge, then any USB modem.
    pub fn autodetect() -> Option<Self> {
        let entries = std::fs::read_dir("/dev")
            .ok()?
            .filter_map(Result::ok)
            // lint:allow(forwarding-closure) an owned DirEntry; DirEntry::path takes &self
            .map(|e| e.path())
            .collect::<Vec<PathBuf>>();
        let named = |needle: &str| {
            entries
                .iter()
                .find(|p| {
                    p.file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|n| n.starts_with(needle))
                })
                .cloned()
        };
        named("cu.usbmodemSpectra")
            .or_else(|| named("cu.usbmodemflip_"))
            .or_else(|| named("cu.usbmodem"))
            .map(Self::Port)
    }

    /// Start reading, returning a channel of lines that closes when the source
    /// ends (EOF on a file or stdin). A serial port normally never ends.
    pub fn spawn(self, baud: u32) -> std::io::Result<Receiver<String>> {
        let (tx, rx) = mpsc::channel();
        match self {
            Self::Port(path) => {
                Self::configure_tty(&path, baud)?;
                let file = File::open(&path)?;
                thread::spawn(move || Self::pump(file, &tx, Duration::ZERO));
            }
            Self::Stdin => {
                thread::spawn(move || Self::pump(std::io::stdin(), &tx, Duration::ZERO));
            }
            Self::Replay { path, line_delay } => {
                let file = File::open(&path)?;
                thread::spawn(move || Self::pump(file, &tx, line_delay));
            }
        }
        Ok(rx)
    }

    /// Forward lines until EOF, a read error, or the receiver hanging up. Bytes
    /// rather than `lines()`, so invalid UTF-8 from boot noise is replaced, not fatal.
    fn pump(reader: impl Read, tx: &Sender<String>, line_delay: Duration) {
        for line in BufReader::new(reader).split(b'\n') {
            let Ok(bytes) = line else { break };
            if tx.send(String::from_utf8_lossy(&bytes).into_owned()).is_err() {
                break;
            }
            if !line_delay.is_zero() {
                thread::sleep(line_delay);
            }
        }
    }

    /// Put a serial device into raw mode at `baud` via `stty`, which every macOS
    /// and Linux box has, instead of a serial crate. `-f` is BSD, `-F` Linux.
    fn configure_tty(path: &Path, baud: u32) -> std::io::Result<()> {
        let stty = |flag: &str| {
            Command::new("stty")
                .arg(flag)
                .arg(path)
                .arg(baud.to_string())
                .arg("raw")
                .arg("-echo")
                .status()
        };
        let status = stty("-f").or_else(|_| stty("-F"))?;
        if !status.success() {
            return Err(std::io::Error::other(format!(
                "stty failed on {} — is another program holding the port?",
                path.display()
            )));
        }
        Ok(())
    }
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port(p) => write!(f, "{}", p.display()),
            Self::Stdin => write!(f, "stdin"),
            Self::Replay { path, .. } => write!(f, "replay {}", path.display()),
        }
    }
}
