mod dump;
mod ui;

#[cfg(test)]
mod tests;

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};

use crate::{Dashboard, Oui, SortKey};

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
        *self.now_ms_mut() = self.started().elapsed().as_millis() as u64;
    }

    /// The TUI loop. A finished replay leaves the screen up so the result stays readable.
    pub fn run(mut self, terminal: &mut ratatui::DefaultTerminal, rx: &Receiver<String>) -> std::io::Result<()> {
        loop {
            self.tick();
            let now_ms = self.now_ms();
            for line in rx.try_iter().take(Self::DRAIN) {
                if !self.paused() {
                    self.dash_mut().ingest(&line, now_ms);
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
        if self.filtering() {
            match key.code {
                KeyCode::Enter | KeyCode::Esc => *self.filtering_mut() = false,
                KeyCode::Backspace => _ = self.filter_mut().pop(),
                KeyCode::Char(c) => self.filter_mut().push(c),
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Char('s') => *self.sort_mut() = self.sort().next(),
            KeyCode::Char('p') => *self.paused_mut() = !self.paused(),
            KeyCode::Char('c') => *self.dash_mut() = Dashboard::new(),
            KeyCode::Char('/') => {
                *self.filtering_mut() = true;
                self.filter_mut().clear();
            }
            _ => {}
        }
        false
    }

    fn dash(&self) -> &Dashboard {
        &self.dash
    }

    fn dash_mut(&mut self) -> &mut Dashboard {
        &mut self.dash
    }

    fn filter(&self) -> &str {
        self.filter.as_str()
    }

    fn filter_mut(&mut self) -> &mut String {
        &mut self.filter
    }

    fn filtering(&self) -> bool {
        self.filtering
    }

    fn filtering_mut(&mut self) -> &mut bool {
        &mut self.filtering
    }

    fn now_ms(&self) -> u64 {
        self.now_ms
    }

    fn now_ms_mut(&mut self) -> &mut u64 {
        &mut self.now_ms
    }

    fn oui(&self) -> &Oui {
        &self.oui
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn paused_mut(&mut self) -> &mut bool {
        &mut self.paused
    }

    fn sort(&self) -> SortKey {
        self.sort
    }

    fn sort_mut(&mut self) -> &mut SortKey {
        &mut self.sort
    }

    fn source_label(&self) -> &str {
        self.source_label.as_str()
    }

    fn started(&self) -> Instant {
        self.started
    }
}
