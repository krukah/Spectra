use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

use super::Crc32;
use crate::{Error, Iq};

/// Opening the port can reboot the board, so the handshake outlasts a boot.
const ATTEMPTS: u64 = 5;
/// How long one handshake waits before asking again.
const PATIENCE: Duration = Duration::from_secs(1);

/// ESP-SDR's serial protocol, version 6: one ASCII line out, one line back,
/// some followed by a binary payload. Spec: `docs/protocol.md` in ESPARGOS/esp-sdr.
/// A read of zero bytes from `T` means the board stayed silent past its timeout.
pub struct Link<T> {
    port: BufReader<T>,
}

impl<T> Link<T>
where
    T: Read + Write,
{
    pub fn new(port: T) -> Self {
        Self {
            port: BufReader::new(port),
        }
    }

    /// Discard boot noise and stale payload until the board echoes a fresh nonce.
    pub fn sync(&mut self) -> Result<(), Error> {
        for nonce in 1..=ATTEMPTS {
            let echo = format!("SYNC {nonce}");
            self.send(&echo)?;
            let asked = Instant::now();
            while asked.elapsed() < PATIENCE {
                match self.line()? {
                    None => break,
                    Some(line) if line == echo => return Ok(()),
                    Some(_) => {}
                }
            }
        }
        Err(Error::EspSilent("SYNC".into()))
    }

    /// Send one command and return its reply line; an `ERR` reply is an error.
    pub fn ask(&mut self, command: &str) -> Result<String, Error> {
        self.send(command)?;
        match self.line()? {
            None => Err(Error::EspSilent(command.into())),
            Some(reply) if reply.starts_with("ERR") => Err(Self::refused(command, reply)),
            Some(reply) => Ok(reply),
        }
    }

    /// Capture one gapless burst of `count` samples at the board's rate code.
    pub fn burst(&mut self, count: usize, code: usize) -> Result<Vec<Iq>, Error> {
        let command = format!("CAP20 {count} {code}");
        let reply = self.ask(&command)?;
        let mut words = reply.split(' ');
        let framed = words.next() == Some("DATA") && words.next().and_then(|n| n.parse().ok()) == Some(count);
        let crc = words
            .next()
            .filter(|_| framed)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or_else(|| Self::refused(&command, reply.clone()))?;
        let mut payload = vec![0; (count * 20).div_ceil(8)];
        self.port_mut().read_exact(&mut payload).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => Error::EspSilent(command.clone()),
            _ => Error::Io(e),
        })?;
        if payload.crc32() != crc {
            return Err(Error::EspCrc);
        }
        Ok(Self::unpack(&payload, count))
    }

    /// 20 bits a sample, LSB first: signed 10-bit I, then signed 10-bit -Q.
    fn unpack(payload: &[u8], count: usize) -> Vec<Iq> {
        let ten = |word: u32| f32::from(((word << 6) as u16).cast_signed() >> 6) / 512.0;
        (0..count)
            .map(|k| {
                let start = k * 20 / 8;
                let word = (0..3).fold(0, |word, b| word | u32::from(payload[start + b]) << (8 * b)) >> (k % 2 * 4);
                Iq::new(ten(word), -ten(word >> 10))
            })
            .collect()
    }

    fn send(&mut self, command: &str) -> Result<(), Error> {
        let port = self.port_mut().get_mut();
        port.write_all(format!("{command}\n").as_bytes())?;
        Ok(port.flush()?)
    }

    /// The next line, or `None` if the board went quiet before finishing one.
    fn line(&mut self) -> Result<Option<String>, Error> {
        let mut raw = Vec::new();
        self.port_mut().read_until(b'\n', &mut raw)?;
        Ok(raw
            .strip_suffix(b"\n")
            .map(|line| String::from_utf8_lossy(line).trim_end().to_string()))
    }

    fn refused(command: &str, reply: String) -> Error {
        Error::EspRefused {
            command: command.into(),
            reply,
        }
    }

    fn port_mut(&mut self) -> &mut BufReader<T> {
        &mut self.port
    }
}
