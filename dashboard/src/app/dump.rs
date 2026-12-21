use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use dashboard::SortKey;

use super::App;
use crate::ellipsize::Ellipsize;

impl App {
    /// Ingest to completion, or for `seconds` on a live source, then write a
    /// plain-text summary: the aggregation without a TTY, for ssh, pipes, files.
    pub fn dump(mut self, rx: &Receiver<String>, seconds: u64, out: &mut impl Write) -> std::io::Result<()> {
        self.drain(rx, (seconds > 0).then(|| Duration::from_secs(seconds)));
        self.tick();
        self.summary(out)?;
        self.networks(out)?;
        self.clients(out)
    }

    /// A replay ends by disconnecting; a live port only goes quiet, so only a deadline ends it.
    fn drain(&mut self, rx: &Receiver<String>, deadline: Option<Duration>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    self.tick();
                    let now_ms = self.now_ms();
                    self.dash_mut().ingest(&line, now_ms);
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) if deadline.is_none() => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if deadline.is_some_and(|d| self.started().elapsed() >= d) {
                break;
            }
        }
    }

    fn summary(&self, out: &mut impl Write) -> std::io::Result<()> {
        writeln!(out, "source: {}", self.source_label())?;
        if let Some(s) = self.dash().status() {
            writeln!(
                out,
                "board:  up={}s seen={} mgmt={} drop={} sent={}",
                s.up_secs(),
                s.seen(),
                s.mgmt(),
                s.dropped(),
                s.sent()
            )?;
        }
        writeln!(out, "parsed: {} records, {} unparsed lines", self.dash().records(), self.dash().unparsed())?;
        let chans = self
            .dash()
            .channels_seen()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<String>>();
        writeln!(out, "channels: {}", chans.join(" "))
    }

    fn networks(&self, out: &mut impl Write) -> std::io::Result<()> {
        writeln!(out, "\n{} NETWORKS (strongest first)", self.dash().networks().len())?;
        writeln!(out, "{:<28} {:<20} {:<18} {:>3} {:>5} {:>8}", "SSID", "VENDOR", "BSSID", "CH", "dBm", "FRAMES")?;
        for n in self.dash().sorted_networks(SortKey::Rssi, self.filter()) {
            writeln!(
                out,
                "{:<28} {:<20} {:<18} {:>3} {:>5} {:>8}",
                n.display_ssid().ellipsize(28),
                self.oui().describe(&n.bssid()).ellipsize(20),
                n.bssid().to_string(),
                n.channel().map_or_else(|| "?".into(), |c| c.to_string()),
                n.rssi(),
                n.frames()
            )?;
        }
        Ok(())
    }

    fn clients(&self, out: &mut impl Write) -> std::io::Result<()> {
        writeln!(out, "\n{} CLIENTS (most probes first)", self.dash().clients().len())?;
        writeln!(out, "{:<18} {:<20} {:>5} {:>7}  REMEMBERS", "DEVICE", "VENDOR", "dBm", "PROBES")?;
        for c in self.dash().sorted_clients(self.filter()) {
            writeln!(
                out,
                "{:<18} {:<20} {:>5} {:>7}  {}",
                c.mac().to_string(),
                self.oui().describe(&c.mac()).ellipsize(20),
                c.rssi(),
                c.probes(),
                c.remembers()
            )?;
        }
        Ok(())
    }
}
