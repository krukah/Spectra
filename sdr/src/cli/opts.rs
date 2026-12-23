use std::io::{self, Write};
use std::slice::Iter;
use std::str::FromStr;
use std::time::{Duration, Instant};

use crate::adsb::{CENTER_FREQ, Demod, Frame, SAMPLE_RATE, Tracker};
use crate::dsp::Spectrum;
use crate::source::{EspSource, FileSource, IqSource, SyntheticSource};
use crate::waterfall::Waterfall;
use crate::{Error, Iq};

/// The options shared by `adsb` and `waterfall`.
pub struct Opts {
    source: String,
    seconds: u64,
    freq: f64,
    rate: f64,
    gain: f64,
    fft: usize,
    width: usize,
    color: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            source: "synthetic".into(),
            seconds: 10,
            freq: CENTER_FREQ / 1e6,
            rate: SAMPLE_RATE / 1e6,
            gain: 40.0,
            fft: 1024,
            width: 100,
            color: true,
        }
    }
}

impl Opts {
    /// Parse the flags after the command name.
    pub fn parse(args: &[String]) -> Result<Self, Error> {
        let mut o = Self::default();
        let mut it = args.iter();
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "--source" => {
                    o = Self {
                        source: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--seconds" => {
                    o = Self {
                        seconds: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--freq" => {
                    o = Self {
                        freq: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--rate" => {
                    o = Self {
                        rate: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--gain" => {
                    o = Self {
                        gain: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--fft" => {
                    o = Self {
                        fft: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--width" => {
                    o = Self {
                        width: Self::value(flag, &mut it)?,
                        ..o
                    }
                }
                "--no-color" => o = Self { color: false, ..o },
                other => return Err(Error::UnknownOption(other.to_string())),
            }
        }
        if !o.fft().is_power_of_two() || o.fft() < 8 {
            return Err(Error::BadFft(o.fft()));
        }
        Ok(o)
    }

    /// Demodulate ADS-B, writing records and a status line every 2 s to `out`.
    pub fn adsb(&self, out: &mut impl Write) -> Result<(), Error> {
        let mut src = self.open_source()?;
        writeln!(out, "{}", src.header())?;

        let mut demod = Demod::new();
        let mut tracker = Tracker::new();
        let mut buf = vec![Iq::default(); 65_536];
        let mut frames = Vec::new();
        let started = Instant::now();
        let mut last_status = Instant::now();

        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            frames.clear();
            if !src.contiguous() {
                demod.finish(&mut frames);
            }
            demod.push(&buf[..n], &mut frames);
            Self::emit(&frames, &mut tracker, out)?;
            // On a timer, not only when idle, so the counters stay visible under load.
            if last_status.elapsed() >= Duration::from_secs(2) {
                last_status = Instant::now();
                writeln!(out, "{}", demod.stats().status(started.elapsed().as_secs(), tracker.len()))?;
                out.flush()?;
            }
            if self.expired(started) {
                break;
            }
        }

        frames.clear();
        demod.finish(&mut frames);
        Self::emit(&frames, &mut tracker, out)?;
        writeln!(out, "{}", demod.stats().status(started.elapsed().as_secs(), tracker.len()))?;
        Ok(())
    }

    /// Render the spectrum as one terminal row per FFT, the header and axis on stderr.
    pub fn waterfall(&self, out: &mut impl Write) -> Result<(), Error> {
        let mut src = self.open_source()?;
        let rate = src.sample_rate();
        let center = src.center_freq();
        let mut spectrum = Spectrum::new(self.fft());
        let mut wf = Waterfall::new(self.width(), self.color());
        let mut buf = vec![Iq::default(); self.fft()];
        let mut bins = Vec::new();
        let mut err = io::stderr().lock();
        writeln!(err, "{}", src.header())?;
        writeln!(err, "{}", wf.axis(rate, center))?;

        let started = Instant::now();
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            spectrum.power_db(&buf[..n], &mut bins);
            wf.autoscale(&bins);
            writeln!(out, "{}", wf.render_row(&bins))?;
            if self.expired(started) {
                break;
            }
        }

        writeln!(err, "{}", wf.axis(rate, center))?;
        Ok(())
    }

    fn emit(frames: &[Frame], tracker: &mut Tracker, out: &mut impl Write) -> Result<(), Error> {
        for f in frames {
            let pos = f.icao().zip(f.cpr()).and_then(|(icao, c)| tracker.update(icao, c));
            writeln!(out, "{}", f.record(pos))?;
        }
        Ok(())
    }

    fn expired(&self, started: Instant) -> bool {
        self.seconds() > 0 && started.elapsed() >= Duration::from_secs(self.seconds())
    }

    fn open_source(&self) -> Result<Box<dyn IqSource>, Error> {
        let (kind, arg) = match self.source().split_once(':') {
            Some((k, a)) => (k, Some(a)),
            None => (self.source(), None),
        };
        match kind {
            "synthetic" => Ok(Box::new(SyntheticSource::demo())),
            "file" => {
                let path = arg.ok_or(Error::MissingPath)?;
                Ok(Box::new(FileSource::open(path, self.rate() * 1e6, self.freq() * 1e6)?))
            }
            "esp" => {
                let port = arg.ok_or(Error::MissingPort)?;
                Ok(Box::new(EspSource::open(port, self.rate() * 1e6, self.freq() * 1e6)?))
            }
            "soapy" => Self::soapy(arg, self.rate() * 1e6, self.freq() * 1e6, self.gain()),
            other => Err(Error::UnknownSource(other.to_string())),
        }
    }

    #[cfg(feature = "soapy")]
    fn soapy(arg: Option<&str>, rate: f64, freq: f64, gain: f64) -> Result<Box<dyn IqSource>, Error> {
        let args = arg.unwrap_or("driver=rtlsdr");
        Ok(Box::new(crate::source::SoapySource::open(args, rate, freq, gain)?))
    }

    #[cfg(not(feature = "soapy"))]
    fn soapy(_arg: Option<&str>, _rate: f64, _freq: f64, _gain: f64) -> Result<Box<dyn IqSource>, Error> {
        Err(Error::SoapyUnsupported)
    }

    fn value<T>(flag: &str, it: &mut Iter<'_, String>) -> Result<T, Error>
    where
        T: FromStr,
    {
        let value = it.next().ok_or_else(|| Error::MissingValue(flag.to_string()))?;
        value.parse().map_err(|_| Error::BadValue {
            flag: flag.to_string(),
            value: value.clone(),
        })
    }

    fn color(&self) -> bool {
        self.color
    }

    fn fft(&self) -> usize {
        self.fft
    }

    fn freq(&self) -> f64 {
        self.freq
    }

    fn gain(&self) -> f64 {
        self.gain
    }

    fn rate(&self) -> f64 {
        self.rate
    }

    fn seconds(&self) -> u64 {
        self.seconds
    }

    fn source(&self) -> &str {
        self.source.as_str()
    }

    fn width(&self) -> usize {
        self.width
    }
}
