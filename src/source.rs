//! Layer 0–1: where samples come from.
//!
//! Everything downstream takes `&[Iq]` and has no idea whether it came from a
//! radio, a captured file, or a signal generator. That indirection is not
//! ceremony — it is what lets the ADS-B decoder be tested end to end, against
//! synthesised frames with known contents, on a machine with no dongle plugged
//! in. The identical code path then runs against real hardware.
//!
//! It is also the seam where vendor lock-in would otherwise live. [`SoapySource`]
//! wraps SoapySDR, which is itself a vendor-neutral layer over RTL-SDR, HackRF,
//! Airspy, LimeSDR, PlutoSDR and USRP — so swapping a $30 dongle for a $300
//! HackRF is a connection-string change, not a rewrite.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result};

use crate::Iq;

/// A source of complex baseband samples.
pub trait IqSource {
    /// Fill as much of `buf` as possible, returning the count written.
    ///
    /// `Ok(0)` means permanently exhausted — a file hitting EOF. A live radio
    /// blocks instead of returning zero, so treat `0` as "stop", not "retry".
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize>;

    /// Samples per second. This *is* your bandwidth: at 2.0 Msps you observe
    /// 2.0 MHz of spectrum centred on [`center_freq`](Self::center_freq).
    fn sample_rate(&self) -> f64;

    /// Tuned centre frequency in Hz. DC in the sample stream corresponds here.
    fn center_freq(&self) -> f64;

    /// Human-readable identification, for status lines.
    fn describe(&self) -> String;
}

// ─── file ────────────────────────────────────────────────────────────────────

/// Replays a capture of unsigned 8-bit interleaved IQ — the format `rtl_sdr`
/// writes and the de-facto interchange format for cheap SDR captures.
///
/// The dongle's ADC is unsigned with a midpoint at 127.5, so each byte maps to
/// roughly [-1, 1) by `(b - 127.5) / 127.5`.
pub struct FileSource {
    reader: BufReader<File>,
    sample_rate: f64,
    center_freq: f64,
    raw: Vec<u8>,
    path: String,
}

impl FileSource {
    pub fn open(path: impl AsRef<Path>, sample_rate: f64, center_freq: f64) -> Result<Self> {
        let path = path.as_ref();
        let file =
            File::open(path).with_context(|| format!("opening IQ capture {}", path.display()))?;
        Ok(Self {
            reader: BufReader::new(file),
            sample_rate,
            center_freq,
            raw: Vec::new(),
            path: path.display().to_string(),
        })
    }
}

impl IqSource for FileSource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize> {
        self.raw.resize(buf.len() * 2, 0);
        let mut filled = 0;
        // Short reads are normal on a BufReader; loop until we have whole IQ
        // pairs or genuinely hit EOF. A half-pair at EOF is discarded.
        while filled < self.raw.len() {
            match self.reader.read(&mut self.raw[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        let pairs = filled / 2;
        for (slot, iq) in buf.iter_mut().zip(self.raw[..filled].chunks_exact(2)) {
            *slot = Iq::new(
                (iq[0] as f32 - 127.5) / 127.5,
                (iq[1] as f32 - 127.5) / 127.5,
            );
        }
        Ok(pairs)
    }

    fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    fn center_freq(&self) -> f64 {
        self.center_freq
    }
    fn describe(&self) -> String {
        format!("file:{}", self.path)
    }
}

// ─── synthetic ───────────────────────────────────────────────────────────────

/// Deterministic 32-bit xorshift.
///
/// Deliberately not `rand`: tests that assert on decoder output must produce
/// identical noise on every run, and a dependency-free generator makes the
/// signal-generation path trivially reproducible across machines.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x2545_F491 } else { seed })
    }
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [-1.0, 1.0).
    pub fn bipolar(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Generates a repeating scene of modulated ADS-B frames buried in noise.
///
/// This is the piece that makes the whole crate developable without hardware.
/// It renders a fixed buffer once and then loops it forever, so a decoder run
/// against it is fully deterministic and the expected output is known exactly.
pub struct SyntheticSource {
    scene: Vec<Iq>,
    pos: usize,
    sample_rate: f64,
    center_freq: f64,
    /// The frames that were actually planted, for tests to assert against.
    pub planted: Vec<Vec<u8>>,
}

impl SyntheticSource {
    /// Build a scene containing `messages`, each separated by `gap_us`
    /// microseconds of noise at amplitude `noise`.
    pub fn new(messages: &[Vec<u8>], noise: f32, gap_us: usize, seed: u32) -> Self {
        let sample_rate = crate::adsb::SAMPLE_RATE;
        let sps = crate::adsb::SAMPLES_PER_US;
        let mut rng = Rng::new(seed);
        let mut scene = Vec::new();

        let noise_gap = |scene: &mut Vec<Iq>, rng: &mut Rng, us: usize| {
            for _ in 0..(us * sps) {
                scene.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
            }
        };

        noise_gap(&mut scene, &mut rng, gap_us);
        for msg in messages {
            crate::adsb::demod::modulate(msg, &mut scene, &mut rng, noise);
            noise_gap(&mut scene, &mut rng, gap_us);
        }

        Self {
            scene,
            pos: 0,
            sample_rate,
            center_freq: crate::adsb::CENTER_FREQ,
            planted: messages.to_vec(),
        }
    }

    /// A scene with one valid airborne-position frame and one identification
    /// frame, both with correct CRC — the default demo when no radio is present.
    pub fn demo() -> Self {
        Self::new(&crate::adsb::demo_messages(), 0.06, 200, 0xC0FF_EE01)
    }
}

impl IqSource for SyntheticSource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize> {
        for slot in buf.iter_mut() {
            *slot = self.scene[self.pos];
            self.pos = (self.pos + 1) % self.scene.len();
        }
        Ok(buf.len())
    }

    fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    fn center_freq(&self) -> f64 {
        self.center_freq
    }
    fn describe(&self) -> String {
        format!("synthetic:{}frames", self.planted.len())
    }
}

// ─── live radio ──────────────────────────────────────────────────────────────

/// Live capture through SoapySDR.
///
/// Gated behind the `soapy` feature because the crate links the SoapySDR C++
/// library at build time; without it, `cargo build` would fail on a machine
/// that has never seen a dongle. Everything else here works regardless.
#[cfg(feature = "soapy")]
pub struct SoapySource {
    stream: soapysdr::RxStream<Iq>,
    sample_rate: f64,
    center_freq: f64,
    args: String,
}

#[cfg(feature = "soapy")]
impl SoapySource {
    /// `args` is a SoapySDR device string, e.g. `driver=rtlsdr`.
    pub fn open(args: &str, sample_rate: f64, center_freq: f64, gain: f64) -> Result<Self> {
        use soapysdr::Direction::Rx;

        let dev = soapysdr::Device::new(args)
            .with_context(|| format!("opening SoapySDR device {args:?}"))?;
        dev.set_sample_rate(Rx, 0, sample_rate)?;
        dev.set_frequency(Rx, 0, center_freq, ())?;
        dev.set_gain(Rx, 0, gain)?;

        let mut stream = dev.rx_stream::<Iq>(&[0])?;
        stream.activate(None)?;

        Ok(Self {
            stream,
            sample_rate,
            center_freq,
            args: args.to_string(),
        })
    }
}

#[cfg(feature = "soapy")]
impl IqSource for SoapySource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize> {
        // 1s timeout in microseconds. A live radio should never actually hit
        // this; if it does, something is wrong with the device rather than the
        // stream being over, so surface it rather than reporting EOF.
        Ok(self.stream.read(&mut [buf], 1_000_000)?)
    }

    fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    fn center_freq(&self) -> f64 {
        self.center_freq
    }
    fn describe(&self) -> String {
        format!("soapy:{}", self.args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            let v = a.bipolar();
            assert_eq!(v, b.bipolar());
            assert!((-1.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn synthetic_source_wraps_forever() {
        let mut src = SyntheticSource::demo();
        let mut buf = vec![Iq::default(); src.scene.len() + 137];
        assert_eq!(src.read(&mut buf).unwrap(), buf.len());
        // Wrapping past the end must not panic and must keep producing.
        assert_eq!(src.read(&mut buf).unwrap(), buf.len());
    }
}
