mod dump;
mod ui;

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};

use dashboard::{Dashboard, Oui, SortKey};

/// The dashboard plus everything the screen needs to draw it.
pub struct App {
    dash: Dashboard,
    oui: Oui,
    sort: SortKey,
    filter: String,
    filtering: bool,
    paused: bool,
    started: Instant,
    /// Milliseconds since start, sampled once per frame so a render is consistent.
    now_ms: u64,
    source_label: String,
}

impl App {
    /// Lines ingested per frame at most, so a fast replay can't starve the keyboard.
    const DRAIN: usize = 2000;

    pub fn new(oui: Oui, source_label: String) -> Self {
        Self {
            dash: Dashboard::new(),
            oui,
            sort: SortKey::Rssi,
            filter: String::new(),
            filtering: false,
            paused: false,
            started: Instant::now(),
            now_ms: 0,
            source_label,
        }
    }

    fn tick(&mut self) {
        self.now_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
    }

    /// The TUI loop. A finished replay leaves the screen up so the result stays readable.
    pub fn run(mut self, terminal: &mut ratatui::DefaultTerminal, rx: &Receiver<String>) -> std::io::Result<()> {
        loop {
            self.tick();
            for line in rx.try_iter().take(Self::DRAIN) {
                if !self.paused {
                    self.dash.ingest(&line, self.now_ms);
                }
            }
            terminal.draw(|f| self.draw(f))?;
            if !event::poll(Duration::from_millis(50))? {
                continue;
            }
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
                && self.on_key(key)
            {
                return Ok(());
            }
        }
    }

    /// Apply one keypress; `true` means quit.
    fn on_key(&mut self, key: KeyEvent) -> bool {
        if self.filtering {
            match key.code {
                KeyCode::Enter | KeyCode::Esc => self.filtering = false,
                KeyCode::Backspace => _ = self.filter.pop(),
                KeyCode::Char(c) => self.filter.push(c),
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Char('s') => self.sort = self.sort.next(),
            KeyCode::Char('p') => self.paused = !self.paused,
            KeyCode::Char('c') => self.dash = Dashboard::new(),
            KeyCode::Char('/') => {
                self.filtering = true;
                self.filter.clear();
            }
            _ => {}
        }
        false
    }
}
