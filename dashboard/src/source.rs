//! Where lines come from: a serial port, stdin, or a saved capture.
//!
//! All three are flattened to the same thing — a channel of `String` lines
//! filled by a background thread — so the UI never blocks on I/O and never
//! learns which source it is reading.
//!
//! Replaying a capture file is not just a convenience. It makes the dashboard
//! developable and demoable with no hardware attached, the same role
//! `SyntheticSource` plays in the SDR crate.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum Input {
    /// A live serial device, e.g. `/dev/cu.usbmodemflips_00011`.
    Port(PathBuf),
    /// Lines piped in, so `./scripts/watch-uart.sh | flips-dash` works.
    Stdin,
    /// Replay a saved capture at `line_delay` per line.
    Replay { path: PathBuf, line_delay: Duration },
}

/// Find the devboard's serial port.
///
/// Ordering matters and mirrors `scripts/watch-uart.sh`: the sniffer's own CDC
/// first, then a Flipper acting as a UART bridge, then anything. Note the
/// firmware's port is `cu.usbmodemflips_0001N` — `flips_`, with an `s` — which
/// a naive `usbmodemflip` glob would wrongly match as a Flipper.
pub fn autodetect_port() -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir("/dev")
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();

    let named = |needle: &str| -> Option<PathBuf> {
        entries
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(needle))
            })
            .cloned()
    };

    named("cu.usbmodemflips_")
        .or_else(|| named("cu.usbmodemflip_"))
        .or_else(|| named("cu.usbmodem"))
}

/// Put a serial device into raw mode at `baud`.
///
/// Shells out to `stty` rather than pulling in a serial crate: this is the only
/// place the program needs termios, `stty` is on every macOS and Linux box, and
/// it keeps the dependency list at exactly one crate.
fn configure_tty(path: &Path, baud: u32) -> std::io::Result<()> {
    let status = std::process::Command::new("stty")
        .arg("-f") // BSD/macOS spelling; Linux uses -F
        .arg(path)
        .arg(baud.to_string())
        .arg("raw")
        .arg("-echo")
        .status()
        .or_else(|_| {
            std::process::Command::new("stty")
                .arg("-F")
                .arg(path)
                .arg(baud.to_string())
                .arg("raw")
                .arg("-echo")
                .status()
        })?;
    if !status.success() {
        return Err(std::io::Error::other(format!(
            "stty failed on {} — is another program holding the port?",
            path.display()
        )));
    }
    Ok(())
}

/// Start reading, returning a channel of lines.
///
/// The channel closes when the source ends (EOF on a file or stdin). A serial
/// port normally never ends.
pub fn spawn(input: Input, baud: u32) -> std::io::Result<Receiver<String>> {
    let (tx, rx) = mpsc::channel();

    match input {
        Input::Port(path) => {
            configure_tty(&path, baud)?;
            let file = File::open(&path)?;
            thread::spawn(move || {
                // Bytes, not `lines()`: a serial stream can contain invalid
                // UTF-8 (boot-log noise, a garbled frame), and `lines()` would
                // abort the whole reader on the first bad byte.
                for line in BufReader::new(file).split(b'\n') {
                    let Ok(bytes) = line else { break };
                    if tx
                        .send(String::from_utf8_lossy(&bytes).into_owned())
                        .is_err()
                    {
                        break; // UI gone
                    }
                }
            });
        }
        Input::Stdin => {
            thread::spawn(move || {
                for line in BufReader::new(std::io::stdin()).split(b'\n') {
                    let Ok(bytes) = line else { break };
                    if tx
                        .send(String::from_utf8_lossy(&bytes).into_owned())
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        Input::Replay { path, line_delay } => {
            let file = File::open(&path)?;
            thread::spawn(move || {
                for line in BufReader::new(file).split(b'\n') {
                    let Ok(bytes) = line else { break };
                    if tx
                        .send(String::from_utf8_lossy(&bytes).into_owned())
                        .is_err()
                    {
                        break;
                    }
                    if !line_delay.is_zero() {
                        thread::sleep(line_delay);
                    }
                }
            });
        }
    }

    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn replay_delivers_every_line_then_closes() {
        let mut path = std::env::temp_dir();
        path.push("flips_dash_replay_test.tsv");
        let mut f = File::create(&path).unwrap();
        writeln!(f, "B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tA").unwrap();
        writeln!(f, "# up=1s seen=1 mgmt=1 drop=0 sent=1").unwrap();
        drop(f);

        let rx = spawn(
            Input::Replay {
                path: path.clone(),
                line_delay: Duration::ZERO,
            },
            115_200,
        )
        .unwrap();

        let got: Vec<String> = rx.iter().collect();
        assert_eq!(got.len(), 2, "got {got:?}");
        assert!(got[0].starts_with('B'));
        assert!(got[1].starts_with('#'));
        let _ = std::fs::remove_file(path);
    }

    /// Invalid UTF-8 must not kill the reader — boot-log noise is binary.
    #[test]
    fn invalid_utf8_is_replaced_not_fatal() {
        let mut path = std::env::temp_dir();
        path.push("flips_dash_utf8_test.tsv");
        let mut f = File::create(&path).unwrap();
        f.write_all(&[0xFF, 0xFE, b'j', b'u', b'n', b'k', b'\n'])
            .unwrap();
        f.write_all(b"B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tA\n")
            .unwrap();
        drop(f);

        let rx = spawn(
            Input::Replay {
                path: path.clone(),
                line_delay: Duration::ZERO,
            },
            115_200,
        )
        .unwrap();

        let got: Vec<String> = rx.iter().collect();
        assert_eq!(got.len(), 2, "reader stopped early: {got:?}");
        assert!(got[1].starts_with('B'), "good line after bad must survive");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        assert!(spawn(
            Input::Replay {
                path: "/nonexistent/nope.tsv".into(),
                line_delay: Duration::ZERO
            },
            115_200
        )
        .is_err());
    }
}
