//! `flips-dash` — live terminal dashboard for the flips record stream.

mod ui;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

use flips_dash::oui::Oui;
use flips_dash::source::{self, Input};
use flips_dash::state::{Dashboard, SortKey};

const USAGE: &str = "\
flips-dash — live dashboard for the flips Wi-Fi record stream

USAGE:
  flips-dash [OPTIONS]

INPUT (default: autodetect the devboard's serial port)
  --port <PATH>     read a serial device directly
  --stdin           read piped input:  ./scripts/watch-uart.sh | flips-dash
  --replay <PATH>   replay a saved capture (works with no hardware)

OPTIONS
  --oui <PATH>      IEEE OUI registry for vendor names (see scripts/fetch-oui.sh)
  --baud <N>        serial baud rate (default 115200)
  --speed <N>       replay lines per second (default 400; 0 = as fast as possible)
  --dump            no TUI: ingest, print a plain-text summary, exit
  --seconds <N>     with --dump on a live source, stop after N seconds

KEYS
  q / Esc  quit        s  cycle sort      /  filter
  p        pause       c  clear state

EXAMPLES
  flips-dash                                        # live from the devboard
  flips-dash --replay tests/capture.tsv             # no hardware needed
  flips-dash --replay tests/capture.tsv --dump      # plain text, pipeable
  flips-dash --dump --seconds 10 | tee survey.txt   # live, headless
  flips-dash --oui ~/.config/flips/oui.csv
";

pub struct App {
    pub dash: Dashboard,
    pub oui: Oui,
    pub sort: SortKey,
    pub filter: String,
    pub filtering: bool,
    pub paused: bool,
    /// Milliseconds since start, used for every age calculation. Sampled once
    /// per frame so a single render is internally consistent.
    pub now_ms: u64,
    pub source_label: String,
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return Ok(());
    }

    let mut input: Option<Input> = None;
    let mut oui_path: Option<PathBuf> = None;
    let mut baud = 115_200u32;
    let mut speed = 400u64;
    let mut dump = false;
    let mut seconds = 0u64;

    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> std::io::Result<String> {
            args.get(i + 1).cloned().ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("{} needs a value", args[i]),
                )
            })
        };
        match args[i].as_str() {
            "--port" => {
                input = Some(Input::Port(need(i)?.into()));
                i += 2;
            }
            "--stdin" => {
                input = Some(Input::Stdin);
                i += 1;
            }
            "--replay" => {
                input = Some(Input::Replay {
                    path: need(i)?.into(),
                    line_delay: Duration::ZERO, // set below, once speed is known
                });
                i += 2;
            }
            "--oui" => {
                oui_path = Some(need(i)?.into());
                i += 2;
            }
            "--baud" => {
                baud = need(i)?.parse().unwrap_or(baud);
                i += 2;
            }
            "--speed" => {
                speed = need(i)?.parse().unwrap_or(speed);
                i += 2;
            }
            "--dump" => {
                dump = true;
                i += 1;
            }
            "--seconds" => {
                seconds = need(i)?.parse().unwrap_or(0);
                i += 2;
            }
            other => {
                eprintln!("unknown option {other:?}\n");
                print!("{USAGE}");
                std::process::exit(2);
            }
        }
    }

    // Apply --speed now that both flags have been seen, regardless of order.
    if let Some(Input::Replay { path, .. }) = input.clone() {
        input = Some(Input::Replay {
            path,
            // speed == 0 means "as fast as possible", which checked_div gives
            // us for free.
            line_delay: 1_000_000u64
                .checked_div(speed)
                .map_or(Duration::ZERO, Duration::from_micros),
        });
    }

    let input = match input {
        Some(i) => i,
        None => match source::autodetect_port() {
            Some(p) => Input::Port(p),
            None => {
                eprintln!(
                    "No serial port found, and no input selected.\n\n\
                     Plug in the devboard, or replay a capture instead:\n  \
                     flips-dash --replay tests/capture.tsv\n"
                );
                std::process::exit(1);
            }
        },
    };

    let source_label = match &input {
        Input::Port(p) => p.display().to_string(),
        Input::Stdin => "stdin".into(),
        Input::Replay { path, .. } => format!("replay {}", path.display()),
    };

    // Vendor names are optional; without the registry the column reads "-".
    let oui = oui_path
        .or_else(default_oui_path)
        .and_then(|p| Oui::load(p).ok())
        .unwrap_or_else(Oui::empty);

    let rx = source::spawn(input, baud)?;

    let app = App {
        dash: Dashboard::new(),
        oui,
        sort: SortKey::Rssi,
        filter: String::new(),
        filtering: false,
        paused: false,
        now_ms: 0,
        source_label,
    };

    if dump {
        return dump_mode(app, rx, seconds);
    }

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, app, rx);
    ratatui::restore();
    result
}

/// Ingest to completion (or a deadline) and print a plain-text summary.
///
/// Exists so the aggregation can be exercised without a TTY — in CI, over ssh,
/// or piped into another tool — and so a survey can be captured to a file.
fn dump_mode(mut app: App, rx: Receiver<String>, seconds: u64) -> std::io::Result<()> {
    let started = Instant::now();
    let deadline = (seconds > 0).then(|| Duration::from_secs(seconds));

    loop {
        let timeout = Duration::from_millis(200);
        match rx.recv_timeout(timeout) {
            Ok(line) => app.dash.ingest(&line, started.elapsed().as_millis() as u64),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // A live port simply goes quiet between frames; only a deadline
                // ends that. A replay disconnects and breaks above.
                if deadline.is_none() {
                    break;
                }
            }
        }
        if deadline.is_some_and(|d| started.elapsed() >= d) {
            break;
        }
    }
    app.now_ms = started.elapsed().as_millis() as u64;

    println!("source: {}", app.source_label);
    if let Some(s) = app.dash.status {
        println!(
            "board:  up={}s seen={} mgmt={} drop={} sent={}",
            s.up_secs, s.seen, s.mgmt, s.dropped, s.sent
        );
    }
    println!(
        "parsed: {} records, {} unparsed lines",
        app.dash.records, app.dash.unparsed
    );
    let chans: Vec<String> = app
        .dash
        .channels_seen()
        .iter()
        .map(|c| c.to_string())
        .collect();
    println!("channels: {}", chans.join(" "));

    println!("\n{} NETWORKS (strongest first)", app.dash.networks.len());
    println!(
        "{:<28} {:<20} {:<18} {:>3} {:>5} {:>8}",
        "SSID", "VENDOR", "BSSID", "CH", "dBm", "FRAMES"
    );
    for n in app.dash.sorted_networks(SortKey::Rssi, &app.filter) {
        println!(
            "{:<28} {:<20} {:<18} {:>3} {:>5} {:>8}",
            truncate(n.display_ssid(), 28),
            truncate(&app.oui.describe(&n.bssid), 20),
            flips_dash::record::format_mac(&n.bssid),
            n.channel.map_or("?".into(), |c| c.to_string()),
            n.rssi,
            n.frames
        );
    }

    println!("\n{} CLIENTS (most probes first)", app.dash.clients.len());
    println!(
        "{:<18} {:<20} {:>5} {:>7}  REMEMBERS",
        "DEVICE", "VENDOR", "dBm", "PROBES"
    );
    for c in app.dash.sorted_clients(&app.filter) {
        println!(
            "{:<18} {:<20} {:>5} {:>7}  {}",
            flips_dash::record::format_mac(&c.mac),
            truncate(&app.oui.describe(&c.mac), 20),
            c.rssi,
            c.probes,
            if c.known_ssids.is_empty() {
                "(broadcast only)".to_string()
            } else {
                c.known_ssids.iter().cloned().collect::<Vec<_>>().join(", ")
            }
        );
    }
    Ok(())
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn default_oui_path() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("oui.csv"),
        PathBuf::from("dashboard/oui.csv"),
        dirs_config()?.join("flips/oui.csv"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

fn dirs_config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn run(
    terminal: &mut ratatui::DefaultTerminal,
    mut app: App,
    rx: Receiver<String>,
) -> std::io::Result<()> {
    let started = Instant::now();

    loop {
        app.now_ms = started.elapsed().as_millis() as u64;

        // Drain what has arrived, but bounded: at full tilt the board produces
        // ~250 records/sec and a replay can be far faster. Without a cap a busy
        // stream would starve the event loop and the UI would stop responding
        // to keys.
        let mut drained = 0;
        loop {
            if drained >= 2000 {
                break;
            }
            match rx.try_recv() {
                Ok(line) => {
                    if !app.paused {
                        app.dash.ingest(&line, app.now_ms);
                    }
                    drained += 1;
                }
                Err(TryRecvError::Empty) => break,
                // Source ended (file replay finished). Keep the UI up so the
                // result stays readable rather than flashing and exiting.
                Err(TryRecvError::Disconnected) => break,
            }
        }

        terminal.draw(|f| ui::draw(f, &app))?;

        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if app.filtering {
                    match key.code {
                        KeyCode::Enter | KeyCode::Esc => app.filtering = false,
                        KeyCode::Backspace => {
                            app.filter.pop();
                        }
                        KeyCode::Char(c) => app.filter.push(c),
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Char('s') => app.sort = ui::next_sort(app.sort),
                        KeyCode::Char('p') => app.paused = !app.paused,
                        KeyCode::Char('c') => app.dash = Dashboard::new(),
                        KeyCode::Char('/') => {
                            app.filtering = true;
                            app.filter.clear();
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
