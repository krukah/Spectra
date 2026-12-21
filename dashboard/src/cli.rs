use std::path::PathBuf;
use std::time::Duration;

use dashboard::{Input, Oui};

use crate::app::App;
use crate::cli_error::CliError;

/// The parsed command line.
#[derive(Debug)]
pub struct Cli {
    input: Option<Input>,
    oui: Option<PathBuf>,
    baud: u32,
    speed: u64,
    dump: bool,
    seconds: u64,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            input: None,
            oui: None,
            baud: 115_200,
            speed: 400,
            dump: false,
            seconds: 0,
        }
    }
}

impl Cli {
    pub const USAGE: &str = "\
dashboard — live dashboard for the Spectra Wi-Fi record stream

USAGE:
  dashboard [OPTIONS]

INPUT (default: autodetect the devboard's serial port)
  --port <PATH>     read a serial device directly
  --stdin           read piped input:  ./scripts/watch.sh | dashboard
  --replay <PATH>   replay a saved capture (works with no hardware)

OPTIONS
  --oui <PATH>      IEEE OUI registry for vendor names (see scripts/oui.sh)
  --baud <N>        serial baud rate (default 115200)
  --speed <N>       replay lines per second (default 400; 0 = as fast as possible)
  --dump            no TUI: ingest, print a plain-text summary, exit
  --seconds <N>     with --dump on a live source, stop after N seconds

KEYS
  q / Esc  quit        s  cycle sort      /  filter
  p        pause       c  clear state

EXAMPLES
  dashboard                                        # live from the devboard
  dashboard --replay tests/capture.tsv             # no hardware needed
  dashboard --replay tests/capture.tsv --dump      # plain text, pipeable
  dashboard --dump --seconds 10 | tee survey.txt   # live, headless
  dashboard --oui ~/.config/spectra/oui.csv
";

    /// Parse the arguments after the program name. `--help` anywhere wins.
    pub fn parse(args: &[String]) -> Result<Self, CliError> {
        if args.iter().any(|a| a == "-h" || a == "--help") {
            return Err(CliError::Help);
        }
        let mut cli = Self::default();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let mut value = || args.next().cloned().ok_or_else(|| CliError::MissingValue(flag.clone()));
            match flag.as_str() {
                "--port" => {
                    cli = Self {
                        input: Some(Input::Port(value()?.into())),
                        ..cli
                    }
                }
                "--stdin" => {
                    cli = Self {
                        input: Some(Input::Stdin),
                        ..cli
                    }
                }
                "--replay" => {
                    let path = value()?.into();
                    cli = Self {
                        input: Some(Input::Replay {
                            path,
                            line_delay: Duration::ZERO,
                        }),
                        ..cli
                    };
                }
                "--oui" => {
                    cli = Self {
                        oui: Some(value()?.into()),
                        ..cli
                    }
                }
                "--baud" => {
                    cli = Self {
                        baud: value()?.parse().unwrap_or(cli.baud()),
                        ..cli
                    }
                }
                "--speed" => {
                    cli = Self {
                        speed: value()?.parse().unwrap_or(cli.speed()),
                        ..cli
                    }
                }
                "--dump" => cli = Self { dump: true, ..cli },
                "--seconds" => {
                    cli = Self {
                        seconds: value()?.parse().unwrap_or(0),
                        ..cli
                    }
                }
                other => return Err(CliError::UnknownOption(other.to_string())),
            }
        }
        Ok(cli)
    }

    /// Run the TUI, or with `--dump` print a plain-text summary to stdout.
    pub fn run(self) -> Result<(), CliError> {
        let input = self.selected_input()?;
        let app = App::new(self.registry(), input.to_string());
        let rx = input.spawn(self.baud())?;
        if self.dump() {
            return Ok(app.dump(&rx, self.seconds(), &mut std::io::stdout().lock())?);
        }
        let mut terminal = ratatui::init();
        let result = app.run(&mut terminal, &rx);
        ratatui::restore();
        Ok(result?)
    }

    /// The selected input, with `--speed` applied to a replay whatever the flag
    /// order, or else the autodetected port. Speed 0 replays as fast as possible.
    fn selected_input(&self) -> Result<Input, CliError> {
        match self.input().cloned() {
            Some(Input::Replay { path, .. }) => {
                let line_delay = 1_000_000u64
                    .checked_div(self.speed())
                    .map_or(Duration::ZERO, Duration::from_micros);
                Ok(Input::Replay { path, line_delay })
            }
            Some(input) => Ok(input),
            None => Input::autodetect().ok_or(CliError::NoInput),
        }
    }

    /// The vendor registry, if one is found; without it the vendor column reads `-`.
    fn registry(&self) -> Oui {
        self.oui()
            .cloned()
            .or_else(Self::default_oui_path)
            .and_then(|p| Oui::load(p).ok())
            .unwrap_or_else(Oui::empty)
    }

    fn default_oui_path() -> Option<PathBuf> {
        let candidates = [
            PathBuf::from("oui.csv"),
            PathBuf::from("dashboard/oui.csv"),
            Self::config_dir()?.join("spectra/oui.csv"),
        ];
        // lint:allow(forwarding-closure) find hands &PathBuf; Path::exists wants &Path, no path type-checks
        candidates.into_iter().find(|p| p.exists())
    }

    fn config_dir() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }

    fn baud(&self) -> u32 {
        self.baud
    }

    fn dump(&self) -> bool {
        self.dump
    }

    fn input(&self) -> Option<&Input> {
        self.input.as_ref()
    }

    fn oui(&self) -> Option<&PathBuf> {
        self.oui.as_ref()
    }

    fn seconds(&self) -> u64 {
        self.seconds
    }

    fn speed(&self) -> u64 {
        self.speed
    }
}
