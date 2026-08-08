//! Aggregating a stream of records into something worth looking at.
//!
//! The central modelling decision: **beacons describe access points, probe
//! requests describe clients, and they belong in separate tables.**
//!
//! A probe request's BSSID field is the broadcast address — the device is
//! shouting at the whole room, not talking to a particular AP — so keying it by
//! BSSID would collapse every phone in the building into one row called
//! `FF:FF:FF:FF:FF:FF`. Keyed by *source* instead, each row is a device, and
//! the SSIDs it probes for are the networks it remembers being connected to.
//! That second table is the more interesting one.
//!
//! Time is injected as `now_ms` rather than read from the clock, so aggregation
//! is a pure function of its inputs and the tests are deterministic.

use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::record::{parse_line, Kind, Line, Mac, Obs, Status};

/// How many RSSI samples to keep per network for the sparkline.
const HISTORY: usize = 32;

/// An access point, seen via beacons or probe responses.
#[derive(Debug, Clone)]
pub struct Network {
    pub bssid: Mac,
    pub ssid: Option<String>,
    pub channel: Option<u8>,
    pub rssi: i32,
    pub rssi_best: i32,
    pub frames: u64,
    pub beacons: u64,
    pub probe_responses: u64,
    pub deauths: u64,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub history: VecDeque<i32>,
}

impl Network {
    fn new(o: &Obs, now_ms: u64) -> Self {
        Self {
            bssid: o.bssid,
            ssid: o.ssid.clone(),
            channel: o.channel,
            rssi: o.rssi,
            rssi_best: o.rssi,
            frames: 0,
            beacons: 0,
            probe_responses: 0,
            deauths: 0,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            history: VecDeque::with_capacity(HISTORY),
        }
    }

    fn update(&mut self, o: &Obs, now_ms: u64) {
        // A hidden-SSID beacon must not erase a name we already learned from a
        // probe response, so only ever upgrade None -> Some.
        if self.ssid.is_none() {
            self.ssid = o.ssid.clone();
        }
        if o.channel.is_some() {
            self.channel = o.channel;
        }
        self.rssi = o.rssi;
        self.rssi_best = self.rssi_best.max(o.rssi);
        self.frames += 1;
        match o.kind {
            Kind::Beacon => self.beacons += 1,
            Kind::ProbeResponse => self.probe_responses += 1,
            Kind::Deauth => self.deauths += 1,
            _ => {}
        }
        self.last_seen_ms = now_ms;
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(o.rssi);
    }

    pub fn age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_seen_ms)
    }

    pub fn display_ssid(&self) -> &str {
        self.ssid.as_deref().unwrap_or("<hidden>")
    }
}

/// A client device, seen via the probe requests it broadcasts.
#[derive(Debug, Clone)]
pub struct Client {
    pub mac: Mac,
    pub probes: u64,
    pub rssi: i32,
    /// Networks this device has asked for by name — i.e. ones it remembers.
    pub known_ssids: BTreeSet<String>,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
}

impl Client {
    pub fn age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_seen_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Rssi,
    Frames,
    Ssid,
    LastSeen,
    Channel,
}

impl SortKey {
    pub fn label(&self) -> &'static str {
        match self {
            SortKey::Rssi => "signal",
            SortKey::Frames => "frames",
            SortKey::Ssid => "name",
            SortKey::LastSeen => "recent",
            SortKey::Channel => "channel",
        }
    }
    /// Cycle through sort orders for a keypress.
    pub fn next(self) -> Self {
        match self {
            SortKey::Rssi => SortKey::Frames,
            SortKey::Frames => SortKey::LastSeen,
            SortKey::LastSeen => SortKey::Ssid,
            SortKey::Ssid => SortKey::Channel,
            SortKey::Channel => SortKey::Rssi,
        }
    }
}

#[derive(Debug, Default)]
pub struct Dashboard {
    pub networks: HashMap<Mac, Network>,
    pub clients: HashMap<Mac, Client>,
    /// Most recent firmware status line, if one has arrived.
    pub status: Option<Status>,
    pub records: u64,
    /// Lines that did not parse. Boot-log noise makes a few normal; a flood
    /// means the baud rate or the port is wrong.
    pub unparsed: u64,
}

impl Dashboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one raw line.
    pub fn ingest(&mut self, line: &str, now_ms: u64) {
        match parse_line(line) {
            Line::Observation(o) => {
                self.records += 1;
                match o.kind {
                    // Probe requests come FROM a client, addressed to nobody.
                    Kind::ProbeRequest => {
                        let c = self.clients.entry(o.source).or_insert_with(|| Client {
                            mac: o.source,
                            probes: 0,
                            rssi: o.rssi,
                            known_ssids: BTreeSet::new(),
                            first_seen_ms: now_ms,
                            last_seen_ms: now_ms,
                        });
                        c.probes += 1;
                        c.rssi = o.rssi;
                        c.last_seen_ms = now_ms;
                        // A broadcast probe carries no SSID; only directed ones
                        // reveal a remembered network.
                        if let Some(s) = &o.ssid {
                            c.known_ssids.insert(s.clone());
                        }
                    }
                    _ => {
                        self.networks
                            .entry(o.bssid)
                            .or_insert_with(|| Network::new(&o, now_ms))
                            .update(&o, now_ms);
                    }
                }
            }
            Line::Status(s) => self.status = Some(s),
            Line::Other => {
                if !line.trim().is_empty() {
                    self.unparsed += 1;
                }
            }
        }
    }

    /// Networks, filtered and sorted for display.
    ///
    /// `filter` matches case-insensitively against SSID or BSSID; empty matches
    /// everything.
    pub fn sorted_networks(&self, key: SortKey, filter: &str) -> Vec<&Network> {
        let needle = filter.to_lowercase();
        let mut v: Vec<&Network> = self
            .networks
            .values()
            .filter(|n| {
                needle.is_empty()
                    || n.display_ssid().to_lowercase().contains(&needle)
                    || crate::record::format_mac(&n.bssid)
                        .to_lowercase()
                        .contains(&needle)
            })
            .collect();

        use std::cmp::Reverse;
        match key {
            // Strongest first: RSSI is negative, so a larger value is closer.
            SortKey::Rssi => v.sort_by_key(|n| Reverse(n.rssi)),
            SortKey::Frames => v.sort_by_key(|n| Reverse(n.frames)),
            SortKey::LastSeen => v.sort_by_key(|n| Reverse(n.last_seen_ms)),
            // Ascending by channel, then strongest first within each.
            SortKey::Channel => v.sort_by_key(|n| (n.channel, Reverse(n.rssi))),
            SortKey::Ssid => v.sort_by_key(|n| n.display_ssid().to_lowercase()),
        }
        v
    }

    /// Clients, most talkative first.
    pub fn sorted_clients(&self, filter: &str) -> Vec<&Client> {
        let needle = filter.to_lowercase();
        let mut v: Vec<&Client> = self
            .clients
            .values()
            .filter(|c| {
                needle.is_empty()
                    || crate::record::format_mac(&c.mac)
                        .to_lowercase()
                        .contains(&needle)
                    || c.known_ssids
                        .iter()
                        .any(|s| s.to_lowercase().contains(&needle))
            })
            .collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.probes));
        v
    }

    /// How many distinct channels carry traffic — a quick read on whether
    /// channel hopping is running.
    pub fn channels_seen(&self) -> BTreeSet<u8> {
        self.networks.values().filter_map(|n| n.channel).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEACON: &str = "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin";
    const HIDDEN: &str = "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-55\t6\t<hidden>";
    const PROBE_REQ: &str = "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\tBrighton Admin";
    const PROBE_REQ2: &str = "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-80\t?\tHomeWiFi";
    const OTHER_CLIENT: &str = "Q\tFF:FF:FF:FF:FF:FF\tAA:BB:CC:DD:EE:FF\t-70\t?\t<hidden>";

    #[test]
    fn beacons_become_networks() {
        let mut d = Dashboard::new();
        d.ingest(BEACON, 0);
        d.ingest(BEACON, 100);
        assert_eq!(d.networks.len(), 1);
        let n = d.networks.values().next().unwrap();
        assert_eq!(n.frames, 2);
        assert_eq!(n.beacons, 2);
        assert_eq!(n.display_ssid(), "Brighton Admin");
        assert_eq!(n.age_ms(500), 400);
    }

    /// The whole reason clients are keyed by source: probe requests all share
    /// the broadcast BSSID, so keying by BSSID would merge every device in the
    /// building into a single row.
    #[test]
    fn probe_requests_are_clients_not_networks() {
        let mut d = Dashboard::new();
        d.ingest(PROBE_REQ, 0);
        d.ingest(OTHER_CLIENT, 0);
        assert_eq!(d.networks.len(), 0, "probe requests must not create APs");
        assert_eq!(d.clients.len(), 2, "distinct devices must stay distinct");
    }

    #[test]
    fn client_accumulates_remembered_networks() {
        let mut d = Dashboard::new();
        d.ingest(PROBE_REQ, 0);
        d.ingest(PROBE_REQ2, 10);
        d.ingest(OTHER_CLIENT, 20); // hidden: contributes no SSID
        let c = &d.clients[&[0x94, 0x3C, 0xC6, 0x8F, 0xD3, 0x63]];
        assert_eq!(c.probes, 2);
        assert_eq!(
            c.known_ssids.iter().cloned().collect::<Vec<_>>(),
            vec!["Brighton Admin", "HomeWiFi"]
        );
        assert!(d.clients[&[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]]
            .known_ssids
            .is_empty());
    }

    /// Many APs beacon with a hidden SSID but answer probes with their name.
    /// Learning the name must be sticky.
    #[test]
    fn a_hidden_beacon_never_erases_a_known_name() {
        let mut d = Dashboard::new();
        d.ingest(BEACON, 0);
        d.ingest(HIDDEN, 10);
        assert_eq!(
            d.networks.values().next().unwrap().display_ssid(),
            "Brighton Admin"
        );
    }

    #[test]
    fn rssi_tracks_latest_and_best() {
        let mut d = Dashboard::new();
        d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-80\t1\tX", 0);
        d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-40\t1\tX", 1);
        d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-90\t1\tX", 2);
        let n = d.networks.values().next().unwrap();
        assert_eq!(n.rssi, -90, "current should be the most recent");
        assert_eq!(n.rssi_best, -40, "best should be the strongest");
    }

    #[test]
    fn history_is_bounded() {
        let mut d = Dashboard::new();
        for i in 0..200 {
            d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t1\tX", i);
        }
        assert_eq!(d.networks.values().next().unwrap().history.len(), HISTORY);
    }

    /// RSSI is negative, so "strongest first" is descending numerically — easy
    /// to get backwards and it silently inverts the whole display.
    #[test]
    fn rssi_sort_puts_the_closest_first() {
        let mut d = Dashboard::new();
        d.ingest("B\t00:00:00:00:00:01\t00:00:00:00:00:01\t-90\t1\tFar", 0);
        d.ingest("B\t00:00:00:00:00:02\t00:00:00:00:00:02\t-40\t1\tNear", 0);
        d.ingest("B\t00:00:00:00:00:03\t00:00:00:00:00:03\t-65\t1\tMid", 0);
        let order: Vec<&str> = d
            .sorted_networks(SortKey::Rssi, "")
            .iter()
            .map(|n| n.display_ssid())
            .collect();
        assert_eq!(order, vec!["Near", "Mid", "Far"]);
    }

    #[test]
    fn filter_matches_ssid_or_bssid_case_insensitively() {
        let mut d = Dashboard::new();
        d.ingest(BEACON, 0);
        d.ingest("B\t00:00:00:00:00:09\t00:00:00:00:00:09\t-60\t1\tOther", 0);
        assert_eq!(d.sorted_networks(SortKey::Rssi, "brighton").len(), 1);
        assert_eq!(d.sorted_networks(SortKey::Rssi, "2C:AB").len(), 1);
        assert_eq!(d.sorted_networks(SortKey::Rssi, "2c:ab").len(), 1);
        assert_eq!(d.sorted_networks(SortKey::Rssi, "").len(), 2);
        assert_eq!(d.sorted_networks(SortKey::Rssi, "nomatch").len(), 0);
    }

    #[test]
    fn status_and_unparsed_are_tracked() {
        let mut d = Dashboard::new();
        d.ingest("# up=42s seen=100 mgmt=90 drop=1 sent=89", 0);
        d.ingest("ets Jun  8 2016 00:22:57", 0);
        d.ingest("   ", 0); // blank does not count as garbage
        assert_eq!(d.status.unwrap().seen, 100);
        assert_eq!(d.unparsed, 1);
        assert_eq!(d.records, 0);
    }

    #[test]
    fn sort_key_cycles_through_all_variants() {
        let mut k = SortKey::Rssi;
        let mut seen = BTreeSet::new();
        for _ in 0..5 {
            seen.insert(k.label());
            k = k.next();
        }
        assert_eq!(seen.len(), 5, "cycle must cover every sort key");
        assert_eq!(k, SortKey::Rssi, "and return to the start");
    }
}
