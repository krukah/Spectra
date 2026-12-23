use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::Command;

use super::{IqSource, Link};
use crate::{Error, Iq};

/// Sample rates in Hz, at the index the protocol calls their rate code.
const RATES: [u32; 10] = [
    80_000_000, 40_000_000, 20_000_000, 10_000_000, 8_000_000, 4_000_000, 16_000_000, 32_000_000, 10_666_667, 6_400_000,
];

/// No supported chip hears anything lower, though the firmware accepts it.
const LOWEST: f64 = 1_850e6;

/// An ESP32 running ESP-SDR, over its native USB port. The board records a short
/// burst, stops, and sends it, so time is missing between bursts;
/// [`contiguous`](IqSource::contiguous) marks each seam.
pub struct EspSource<T> {
    link: Link<T>,
    board: String,
    capacity: usize,
    code: usize,
    center_freq: f64,
    burst: Vec<Iq>,
    pos: usize,
    contiguous: bool,
}

impl EspSource<File> {
    pub fn open(path: impl AsRef<Path>, sample_rate: f64, center_freq: f64) -> Result<Self, Error> {
        let path = path.as_ref();
        let failed = |source| Error::EspOpen {
            path: path.to_path_buf(),
            source,
        };
        let port = OpenOptions::new().read(true).write(true).open(path).map_err(failed)?;
        Self::configure(&port).map_err(failed)?;
        Self::new(port, sample_rate, center_freq)
    }

    /// Raw mode with a 1 s read timeout. The S2 reboots when RTS falls, so `-hupcl`
    /// keeps it up on close. The port goes in as stdin because BSD and GNU `stty`
    /// disagree on the flag that names a device.
    fn configure(port: &File) -> io::Result<()> {
        let output = Command::new("stty")
            .args(["raw", "-echo", "-hupcl", "min", "0", "time", "10"])
            .stdin(port.try_clone()?)
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_string()))
        }
    }
}

impl<T> EspSource<T>
where
    T: Read + Write,
{
    /// Handshake with the board behind `port`, then tune it. Gain stays on the
    /// hardware AGC, since the board's gain indices are not decibels.
    pub fn new(port: T, sample_rate: f64, center_freq: f64) -> Result<Self, Error> {
        if center_freq < LOWEST || center_freq % 1e6 != 0.0 {
            return Err(Error::EspFreq(center_freq / 1e6));
        }
        let mut link = Link::new(port);
        link.sync()?;
        let info = link.ask("INFO")?;
        let (board, capacity) = Self::identify(&info).ok_or_else(|| Error::EspRefused {
            command: "INFO".into(),
            reply: info.clone(),
        })?;
        let limits = link.ask("LIMITS?")?;
        let code = RATES
            .iter()
            .position(|&rate| f64::from(rate) == sample_rate.round())
            .filter(|&code| Self::rates(&limits).any(|rate| rate == RATES[code]))
            .ok_or_else(|| Error::EspRate {
                rate: sample_rate / 1e6,
                offered: Self::rates(&limits)
                    .map(|rate| (f64::from(rate) / 1e6).to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            })?;
        link.ask(&format!("FREQ {:.0}", center_freq / 1e6))?;
        Ok(Self {
            link,
            board,
            capacity,
            code,
            center_freq,
            burst: Vec::new(),
            pos: 0,
            contiguous: false,
        })
    }

    /// The board's name and longest burst, from e.g. `S2SDR 6 burst 12284`.
    fn identify(info: &str) -> Option<(String, usize)> {
        match info.split(' ').collect::<Vec<_>>()[..] {
            [board, "6", "burst", capacity] => capacity
                .parse()
                .ok()
                .filter(|&capacity| capacity > 0)
                .map(|capacity| (board.to_string(), capacity)),
            _ => None,
        }
    }

    /// The `"rates":[…]` list of a `LIMITS` reply, in Hz.
    fn rates(limits: &str) -> impl Iterator<Item = u32> {
        limits
            .split_once("\"rates\":[")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map_or("", |(list, _)| list)
            .split(',')
            .filter_map(|rate| rate.trim().parse().ok())
    }

    fn board(&self) -> &str {
        self.board.as_str()
    }

    fn code(&self) -> usize {
        self.code
    }
}

impl<T> IqSource for EspSource<T>
where
    T: Read + Write,
{
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize, Error> {
        let Self {
            link,
            capacity,
            code,
            burst,
            pos,
            contiguous,
            ..
        } = self;
        *contiguous = *pos < burst.len();
        if !*contiguous {
            *burst = link.burst(*capacity, *code)?;
            *pos = 0;
        }
        let n = buf.len().min(burst.len() - *pos);
        buf[..n].copy_from_slice(&burst[*pos..*pos + n]);
        *pos += n;
        Ok(n)
    }

    fn sample_rate(&self) -> f64 {
        f64::from(RATES[self.code()])
    }

    fn center_freq(&self) -> f64 {
        self.center_freq
    }

    fn describe(&self) -> String {
        format!("esp:{}", self.board())
    }

    fn contiguous(&self) -> bool {
        self.contiguous
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::f32::consts::TAU;

    use super::*;
    use crate::dsp::Spectrum;
    use crate::source::Crc32;

    const CAPACITY: u16 = 300;
    const RATE: f64 = 16e6;
    const FREQ: f64 = 2_437e6;

    /// A board on the far end of the port, hearing one tone an eighth of the
    /// sample rate above centre. An empty queue reads as a timeout.
    #[derive(Default)]
    struct Board {
        replies: VecDeque<u8>,
        deaf: bool,
        corrupt: bool,
    }

    impl Board {
        /// Mid-boot: noise is already queued when the host connects.
        fn booting() -> Self {
            Self {
                replies: b"\xFF\x00garbage\nSYNC 999\nDATA 4".iter().copied().collect(),
                ..Self::default()
            }
        }

        fn answer(&self, command: &str) -> Vec<u8> {
            match command.split(' ').collect::<Vec<_>>()[..] {
                ["SYNC", nonce] => format!("\nSYNC {nonce}\n").into_bytes(),
                ["INFO"] => format!("S2SDR 6 burst {CAPACITY}\n").into_bytes(),
                ["LIMITS?"] => br#"LIMITS {"gain":[0,82,1],"bandwidth":[15,60,1,0],"rates":[80000000,40000000,16000000],"bits":[8,10]}
"#
                .to_vec(),
                ["FREQ", "2437"] => b"OK\n".to_vec(),
                ["CAP20", "300", "6"] => self.capture(),
                _ => b"ERR command\n".to_vec(),
            }
        }

        /// Two samples in five bytes, LSB first, the second component negated.
        fn capture(&self) -> Vec<u8> {
            let ten = |x: f32| u64::from((x * 400.0) as i16 as u16 & 0x3FF);
            let payload = (0..CAPACITY)
                .map(|n| TAU * 0.125 * f32::from(n))
                .map(|phase| ten(phase.cos()) | ten(-phase.sin()) << 10)
                .collect::<Vec<_>>()
                .chunks(2)
                .flat_map(|pair| (pair[0] | pair[1] << 20).to_le_bytes().into_iter().take(5))
                .collect::<Vec<_>>();
            let Self { corrupt, .. } = self;
            let crc = payload.crc32() ^ u32::from(*corrupt);
            [format!("DATA {CAPACITY} {crc:08x} 768\n").into_bytes(), payload].concat()
        }
    }

    impl Read for Board {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let Self { replies, .. } = self;
            replies.read(buf)
        }
    }

    impl Write for Board {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let reply = self.answer(std::str::from_utf8(buf).unwrap().trim_end());
            let Self { replies, deaf, .. } = self;
            if !*deaf {
                replies.extend(reply);
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Pins the bit unpacking and the sign of Q: a wrong sign mirrors the spectrum.
    #[test]
    fn a_tone_above_centre_lands_above_centre() {
        let mut src = EspSource::new(Board::booting(), RATE, FREQ).unwrap();
        let mut buf = vec![Iq::default(); 256];
        assert_eq!(src.read(&mut buf).unwrap(), 256);

        let mut spectrum = Spectrum::new(256);
        let mut bins = Vec::new();
        spectrum.power_db(&buf, &mut bins);
        let peak = (0..bins.len()).max_by(|&a, &b| bins[a].total_cmp(&bins[b])).unwrap();
        assert_eq!(spectrum.bin_freq(peak, src.sample_rate(), src.center_freq()), FREQ + RATE / 8.0);
    }

    /// A read stops at the end of a burst, and only the next one reports a gap.
    #[test]
    fn reads_never_span_the_gap_between_bursts() {
        let mut src = EspSource::new(Board::default(), RATE, FREQ).unwrap();
        let mut buf = vec![Iq::default(); 200];
        let reads = (0..4)
            .map(|_| (src.read(&mut buf).unwrap(), src.contiguous()))
            .collect::<Vec<_>>();
        assert_eq!(reads, [(200, false), (100, true), (200, false), (100, true)]);
    }

    #[test]
    fn a_corrupt_burst_is_an_error() {
        let board = Board {
            corrupt: true,
            ..Board::default()
        };
        let mut src = EspSource::new(board, RATE, FREQ).unwrap();
        assert!(matches!(src.read(&mut [Iq::default(); 8]), Err(Error::EspCrc)));
    }

    #[test]
    fn a_silent_board_is_an_error_not_a_hang() {
        let board = Board {
            deaf: true,
            ..Board::default()
        };
        assert!(matches!(EspSource::new(board, RATE, FREQ), Err(Error::EspSilent(_))));
    }

    /// The ADS-B defaults, 1090 MHz at 2 Msps, are both out of the board's reach.
    #[test]
    fn unreachable_tunings_are_refused() {
        let open = |rate, freq| EspSource::new(Board::default(), rate, freq);
        assert!(matches!(open(RATE, 1_090e6), Err(Error::EspFreq(_))));
        assert!(matches!(open(RATE, 2_437.5e6), Err(Error::EspFreq(_))));
        assert!(matches!(open(2e6, FREQ), Err(Error::EspRate { .. })));
        assert!(matches!(open(20e6, FREQ), Err(Error::EspRate { .. })));
    }
}
