use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use crate::{Client, Kind, Line, Mac, Network, Obs, SortKey, Status};

/// The stream aggregated into two tables: access points keyed by BSSID, and
/// clients keyed by the *source* of their probe requests, whose BSSID is
/// always broadcast. Time is injected as `now_ms`, so aggregation is pure.
#[derive(Debug, Default)]
pub struct Dashboard {
    networks: HashMap<Mac, Network>,
    clients: HashMap<Mac, Client>,
    status: Option<Status>,
    records: u64,
    unparsed: u64,
}

impl Dashboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one raw line.
    pub fn ingest(&mut self, line: &str, now_ms: u64) {
        match Line::from(line) {
            Line::Observation(o) => self.observe(&o, now_ms),
            Line::Status(s) => *self.status_mut() = Some(s),
            Line::Other if line.trim().is_empty() => {}
            Line::Other => *self.unparsed_mut() += 1,
        }
    }

    /// A probe request comes from a client addressed to nobody; anything else describes an AP.
    fn observe(&mut self, o: &Obs, now_ms: u64) {
        *self.records_mut() += 1;
        if o.kind() == Kind::ProbeRequest {
            self.clients_mut()
                .entry(o.source())
                .or_insert_with(|| Client::new(o, now_ms))
                .update(o, now_ms);
        } else {
            self.networks_mut()
                .entry(o.bssid())
                .or_insert_with(|| Network::new(o, now_ms))
                .update(o, now_ms);
        }
    }

    /// Networks matching `filter` (SSID or BSSID, case-insensitive; empty matches all), sorted.
    pub fn sorted_networks(&self, key: SortKey, filter: &str) -> Vec<&Network> {
        let needle = filter.to_lowercase();
        let mut v = self
            .networks()
            .values()
            .filter(|n| n.matches(&needle))
            .collect::<Vec<&Network>>();
        // RSSI is negative dBm, so strongest first is descending. Channel sorts
        // ascending, strongest first within each.
        match key {
            SortKey::Rssi => v.sort_by_key(|n| Reverse(n.rssi())),
            SortKey::Frames => v.sort_by_key(|n| Reverse(n.frames())),
            SortKey::LastSeen => v.sort_by_key(|n| Reverse(n.last_seen_ms())),
            SortKey::Channel => v.sort_by_key(|n| (n.channel(), Reverse(n.rssi()))),
            SortKey::Ssid => v.sort_by_key(|n| n.display_ssid().to_lowercase()),
        }
        v
    }

    /// Clients matching `filter`, most talkative first.
    pub fn sorted_clients(&self, filter: &str) -> Vec<&Client> {
        let needle = filter.to_lowercase();
        let mut v = self
            .clients()
            .values()
            .filter(|c| c.matches(&needle))
            .collect::<Vec<&Client>>();
        v.sort_by_key(|c| Reverse(c.probes()));
        v
    }

    /// Distinct channels carrying traffic: a quick read on whether hopping runs.
    pub fn channels_seen(&self) -> BTreeSet<u8> {
        self.networks().values().filter_map(Network::channel).collect()
    }

    pub fn networks(&self) -> &HashMap<Mac, Network> {
        &self.networks
    }

    pub fn clients(&self) -> &HashMap<Mac, Client> {
        &self.clients
    }

    /// The most recent firmware status line, if one has arrived.
    pub fn status(&self) -> Option<Status> {
        self.status
    }

    pub fn records(&self) -> u64 {
        self.records
    }

    /// Lines that did not parse. A few are boot-log noise; a flood means the
    /// baud rate or the port is wrong.
    pub fn unparsed(&self) -> u64 {
        self.unparsed
    }

    fn clients_mut(&mut self) -> &mut HashMap<Mac, Client> {
        &mut self.clients
    }

    fn networks_mut(&mut self) -> &mut HashMap<Mac, Network> {
        &mut self.networks
    }

    fn records_mut(&mut self) -> &mut u64 {
        &mut self.records
    }

    fn status_mut(&mut self) -> &mut Option<Status> {
        &mut self.status
    }

    fn unparsed_mut(&mut self) -> &mut u64 {
        &mut self.unparsed
    }
}
