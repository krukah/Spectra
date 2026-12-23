use std::io::{self, Write};
use std::process::ExitCode;

use super::Opts;
use crate::Error;
use crate::adsb::{CENTER_FREQ, Frame, SAMPLE_RATE, Tracker, Unhex};

const USAGE: &str = "\
sdr — SDR receiver: IQ sources, FFT waterfall, ADS-B decoding

USAGE:
  sdr decode <HEX>...          decode Mode S messages from hex (no radio)
  sdr adsb [OPTIONS]           demodulate ADS-B and print records
  sdr waterfall [OPTIONS]      render the spectrum to the terminal
  sdr info                     show build configuration

OPTIONS:
  --source <SPEC>   synthetic (default) | file:PATH | esp:PORT | soapy[:ARGS]
  --seconds <N>     stop after N seconds (default 10; 0 = run forever)
  --freq <MHz>      centre frequency        (default 1090.0)
  --rate <Msps>     sample rate             (default 2.0)
  --gain <dB>       receiver gain, soapy    (default 40)
  --fft <N>         FFT size, power of two  (default 1024)
  --width <N>       waterfall columns       (default 100)
  --no-color        ASCII waterfall instead of 256-colour

EXAMPLES:
  sdr decode 8D4840D6202CC371C32CE0576098
  sdr adsb                                   # synthetic, proves the chain
  sdr adsb --source soapy --seconds 0        # live, needs --features soapy
  sdr waterfall --source soapy --freq 100.1 --rate 2.0
  sdr waterfall --source esp:/dev/cu.usbmodem01 --freq 2437 --rate 40
";

/// One invocation of the `sdr` binary.
pub struct App {
    args: Vec<String>,
}

impl App {
    /// The process arguments, program name dropped.
    pub fn from_env() -> Self {
        Self {
            args: std::env::args().skip(1).collect(),
        }
    }

    /// Run the command, reporting any error on stderr. A closed stdout pipe
    /// (`sdr adsb | head`) ends the run cleanly.
    pub fn run(self) -> ExitCode {
        match self.dispatch() {
            Ok(code) => code,
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(e) => {
                let usage = matches!(e, Error::UnknownCommand(_));
                let mut err = io::stderr().lock();
                // A failing stderr leaves nowhere to report, so these results are dropped.
                let _ = writeln!(err, "error: {e}");
                if usage {
                    let _ = write!(err, "\n{USAGE}");
                }
                ExitCode::from(if usage { 2 } else { 1 })
            }
        }
    }

    fn dispatch(&self) -> Result<ExitCode, Error> {
        let mut out = io::stdout().lock();
        let Some((cmd, rest)) = self.args().split_first() else {
            write!(out, "{USAGE}")?;
            return Ok(ExitCode::SUCCESS);
        };
        match cmd.as_str() {
            "-h" | "--help" => {
                write!(out, "{USAGE}")?;
                Ok(ExitCode::SUCCESS)
            }
            "decode" => Self::decode(rest, &mut out),
            "adsb" => Opts::parse(rest)?.adsb(&mut out).map(|()| ExitCode::SUCCESS),
            "waterfall" => Opts::parse(rest)?.waterfall(&mut out).map(|()| ExitCode::SUCCESS),
            "info" => Self::info(&mut out).map(|()| ExitCode::SUCCESS),
            other => Err(Error::UnknownCommand(other.to_string())),
        }
    }

    /// Decode hex messages with no radio and no DSP. One tracker spans the
    /// arguments, so a matched even/odd pair on one command line resolves.
    fn decode(args: &[String], out: &mut impl Write) -> Result<ExitCode, Error> {
        if args.is_empty() {
            return Err(Error::NoMessages);
        }
        let mut tracker = Tracker::new();
        let mut ok = 0;
        for hex in args {
            if let Some(f) = hex.unhex().and_then(|b| Frame::parse(&b)) {
                let pos = f.icao().zip(f.cpr()).and_then(|(icao, c)| tracker.update(icao, c));
                writeln!(out, "{}", f.record(pos))?;
                ok += 1;
            } else {
                writeln!(out, "# rejected (bad hex, length, or CRC): {hex}")?;
            }
        }
        Ok(if ok == 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
    }

    fn info(out: &mut impl Write) -> Result<(), Error> {
        let soapy = cfg!(feature = "soapy");
        writeln!(out, "sdr {}", env!("CARGO_PKG_VERSION"))?;
        let support = if soapy {
            "ENABLED"
        } else {
            "disabled (build with --features soapy for live radio)"
        };
        writeln!(out, "soapy support: {support}")?;
        writeln!(out, "adsb center:   {:.3} MHz", CENTER_FREQ / 1e6)?;
        writeln!(out, "adsb rate:     {:.3} Msps", SAMPLE_RATE / 1e6)?;
        writeln!(out, "sources:       synthetic, file:PATH, esp:PORT{}", if soapy { ", soapy[:ARGS]" } else { "" })?;
        Ok(())
    }

    fn args(&self) -> &[String] {
        self.args.as_slice()
    }
}
