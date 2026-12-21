//! CLI front end.
//!
//! Argument parsing is hand-rolled rather than pulling in `clap`, to keep the
//! dependency list short enough to audit at a glance — the interesting parts of
//! this crate are the DSP and the decoder, and neither should be buried under a
//! tree of proc-macro crates.

use std::io::Write;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use flips_sdr::adsb::{self, cpr::Tracker, demod::Demod, Frame};
use flips_sdr::dsp::Spectrum;
use flips_sdr::record;
use flips_sdr::source::{FileSource, IqSource, SyntheticSource};
use flips_sdr::waterfall::Waterfall;
use flips_sdr::Iq;

const USAGE: &str = "\
flips-sdr — SDR receiver: IQ sources, FFT waterfall, ADS-B decoding

USAGE:
  flips-sdr decode <HEX>...          decode Mode S messages from hex (no radio)
  flips-sdr adsb [OPTIONS]           demodulate ADS-B and print records
  flips-sdr waterfall [OPTIONS]      render the spectrum to the terminal
  flips-sdr info                     show build configuration

OPTIONS:
  --source <SPEC>   synthetic (default) | file:PATH | soapy[:ARGS]
  --seconds <N>     stop after N seconds (default 10; 0 = run forever)
  --freq <MHz>      centre frequency        (default 1090.0)
  --rate <Msps>     sample rate             (default 2.0)
  --gain <dB>       receiver gain, soapy    (default 40)
  --fft <N>         FFT size, power of two  (default 1024)
  --width <N>       waterfall columns       (default 100)
  --no-color        ASCII waterfall instead of 256-colour

EXAMPLES:
  flips-sdr decode 8D4840D6202CC371C32CE0576098
  flips-sdr adsb                                   # synthetic, proves the chain
  flips-sdr adsb --source soapy --seconds 0        # live, needs --features soapy
  flips-sdr waterfall --source soapy --freq 100.1 --rate 2.0
";

struct Opts {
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
            freq: adsb::CENTER_FREQ / 1e6,
            rate: adsb::SAMPLE_RATE / 1e6,
            gain: 40.0,
            fft: 1024,
            width: 100,
            color: true,
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print!("{USAGE}");
        return Ok(());
    }

    let (cmd, rest) = args.split_first().unwrap();
    match cmd.as_str() {
        "decode" => cmd_decode(rest),
        "adsb" => cmd_adsb(&parse_opts(rest)?),
        "waterfall" => cmd_waterfall(&parse_opts(rest)?),
        "info" => cmd_info(),
        other => {
            eprintln!("unknown command {other:?}\n");
            print!("{USAGE}");
            std::process::exit(2);
        }
    }
}

fn parse_opts(args: &[String]) -> Result<Opts> {
    let mut o = Opts::default();
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> Result<&String> {
            args.get(i + 1)
                .with_context(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--source" => {
                o.source = need(i)?.clone();
                i += 2;
            }
            "--seconds" => {
                o.seconds = need(i)?.parse()?;
                i += 2;
            }
            "--freq" => {
                o.freq = need(i)?.parse()?;
                i += 2;
            }
            "--rate" => {
                o.rate = need(i)?.parse()?;
                i += 2;
            }
            "--gain" => {
                o.gain = need(i)?.parse()?;
                i += 2;
            }
            "--fft" => {
                o.fft = need(i)?.parse()?;
                i += 2;
            }
            "--width" => {
                o.width = need(i)?.parse()?;
                i += 2;
            }
            "--no-color" => {
                o.color = false;
                i += 1;
            }
            other => bail!("unknown option {other:?}"),
        }
    }
    if !o.fft.is_power_of_two() || o.fft < 8 {
        bail!("--fft must be a power of two >= 8 (got {})", o.fft);
    }
    Ok(o)
}

fn open_source(o: &Opts) -> Result<Box<dyn IqSource>> {
    let (kind, arg) = match o.source.split_once(':') {
        Some((k, a)) => (k, Some(a)),
        None => (o.source.as_str(), None),
    };

    match kind {
        "synthetic" => Ok(Box::new(SyntheticSource::demo())),
        "file" => {
            let path = arg.context("file source needs a path: --source file:PATH")?;
            Ok(Box::new(FileSource::open(
                path,
                o.rate * 1e6,
                o.freq * 1e6,
            )?))
        }
        "soapy" => {
            #[cfg(feature = "soapy")]
            {
                let args = arg.unwrap_or("driver=rtlsdr");
                Ok(Box::new(flips_sdr::source::SoapySource::open(
                    args,
                    o.rate * 1e6,
                    o.freq * 1e6,
                    o.gain,
                )?))
            }
            #[cfg(not(feature = "soapy"))]
            {
                let _ = arg;
                bail!(
                    "this binary was built without SoapySDR support.\n\
                     Install the library, then rebuild:\n\
                     \n    brew install soapysdr soapyrtlsdr\n    \
                     cargo build --release --features soapy\n"
                )
            }
        }
        other => bail!("unknown source kind {other:?} (want synthetic, file:PATH, or soapy)"),
    }
}

/// Decode hex messages with no radio and no DSP. The fastest possible check
/// that the Layer-4 decoder works.
fn cmd_decode(args: &[String]) -> Result<()> {
    if args.is_empty() {
        bail!("decode needs at least one hex message");
    }
    // A tracker spans the whole argument list, so passing a matched even/odd
    // pair on one command line resolves an actual coordinate:
    //   flips-sdr decode 8D40621D58C382D690C8AC2863A7 8D40621D58C386435CC412692AD6
    let mut tracker = Tracker::new();
    let mut ok = 0;
    for hex in args {
        match adsb::from_hex(hex).and_then(|b| Frame::parse(&b)) {
            Some(f) => {
                let pos = f
                    .icao
                    .zip(f.cpr)
                    .and_then(|(icao, c)| tracker.update(icao, c));
                println!("{}", record::format_frame(&f, pos));
                ok += 1;
            }
            None => println!("# rejected (bad hex, length, or CRC): {hex}"),
        }
    }
    if ok == 0 {
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_adsb(o: &Opts) -> Result<()> {
    let mut src = open_source(o)?;
    println!(
        "{}",
        record::format_header(&src.describe(), src.sample_rate(), src.center_freq())
    );

    let mut demod = Demod::new();
    let mut tracker = Tracker::new();
    let mut buf = vec![Iq::default(); 65_536];
    let mut frames = Vec::new();

    let started = Instant::now();
    let mut last_status = Instant::now();
    let deadline = (o.seconds > 0).then(|| Duration::from_secs(o.seconds));

    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break; // file exhausted
        }
        frames.clear();
        demod.push(&buf[..n], &mut frames);
        for f in &frames {
            let pos = f
                .icao
                .zip(f.cpr)
                .and_then(|(icao, c)| tracker.update(icao, c));
            println!("{}", record::format_frame(f, pos));
        }

        // Same cadence and rationale as the firmware: emit counters on a timer,
        // not only when idle, so they stay visible under load.
        if last_status.elapsed() >= Duration::from_secs(2) {
            last_status = Instant::now();
            let s = demod.stats;
            println!(
                "{}",
                record::format_status(
                    started.elapsed().as_secs(),
                    s.samples,
                    s.candidates,
                    s.frames,
                    s.crc_rejects,
                    tracker.len(),
                )
            );
            std::io::stdout().flush().ok();
        }

        if deadline.is_some_and(|d| started.elapsed() >= d) {
            break;
        }
    }

    frames.clear();
    demod.finish(&mut frames);
    for f in &frames {
        let pos = f
            .icao
            .zip(f.cpr)
            .and_then(|(icao, c)| tracker.update(icao, c));
        println!("{}", record::format_frame(f, pos));
    }

    let s = demod.stats;
    println!(
        "{}",
        record::format_status(
            started.elapsed().as_secs(),
            s.samples,
            s.candidates,
            s.frames,
            s.crc_rejects,
            tracker.len(),
        )
    );
    Ok(())
}

fn cmd_waterfall(o: &Opts) -> Result<()> {
    let mut src = open_source(o)?;
    let rate = src.sample_rate();
    let center = src.center_freq();

    let mut spectrum = Spectrum::new(o.fft);
    let mut wf = Waterfall::new(o.width, o.color);
    let mut buf = vec![Iq::default(); o.fft];
    let mut bins = Vec::new();

    eprintln!("{}", record::format_header(&src.describe(), rate, center));
    eprintln!("{}", wf.axis(rate, center));

    let started = Instant::now();
    let deadline = (o.seconds > 0).then(|| Duration::from_secs(o.seconds));

    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        spectrum.power_db(&buf[..n], &mut bins);
        wf.autoscale(&bins);
        println!("{}", wf.render_row(&bins));

        if deadline.is_some_and(|d| started.elapsed() >= d) {
            break;
        }
    }

    eprintln!("{}", wf.axis(rate, center));
    Ok(())
}

fn cmd_info() -> Result<()> {
    println!("flips-sdr {}", env!("CARGO_PKG_VERSION"));
    println!(
        "soapy support: {}",
        if cfg!(feature = "soapy") {
            "ENABLED"
        } else {
            "disabled (build with --features soapy for live radio)"
        }
    );
    println!("adsb center:   {:.3} MHz", adsb::CENTER_FREQ / 1e6);
    println!("adsb rate:     {:.3} Msps", adsb::SAMPLE_RATE / 1e6);
    println!(
        "sources:       synthetic, file:PATH{}",
        if cfg!(feature = "soapy") {
            ", soapy[:ARGS]"
        } else {
            ""
        }
    );
    Ok(())
}
