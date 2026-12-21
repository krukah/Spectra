use std::collections::BTreeSet;

use crate::{Mac, Obs};

/// A client device, seen via the probe requests it broadcasts.
#[derive(Debug, Clone)]
pub struct Client {
    mac: Mac,
    probes: u64,
    rssi: i32,
    known_ssids: BTreeSet<String>,
    first_seen_ms: u64,
    last_seen_ms: u64,
}

impl Client {
    #[must_use]
    pub fn new(o: &Obs, now_ms: u64) -> Self {
        Self {
            mac: o.source(),
            probes: 0,
            rssi: o.rssi(),
            known_ssids: BTreeSet::new(),
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
        }
    }

    pub fn update(&mut self, o: &Obs, now_ms: u64) {
        *self.probes_mut() += 1;
        *self.rssi_mut() = o.rssi();
        *self.last_seen_ms_mut() = now_ms;
        // A broadcast probe carries no SSID; only a directed one reveals a remembered network.
        if let Some(s) = o.ssid() {
            self.known_ssids_mut().insert(s.to_string());
        }
    }

    #[must_use]
    pub fn age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_seen_ms())
    }

    /// Case-insensitive match of an already lowercased `needle` on MAC or a remembered SSID.
    #[must_use]
    pub fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.mac().to_string().to_lowercase().contains(needle)
            || self.known_ssids().iter().any(|s| s.to_lowercase().contains(needle))
    }

    /// The remembered SSIDs, comma-joined, or a note that it only broadcasts.
    #[must_use]
    pub fn remembers(&self) -> String {
        if self.known_ssids().is_empty() {
            "(broadcast only)".to_string()
        } else {
            self.known_ssids().iter().cloned().collect::<Vec<_>>().join(", ")
        }
    }

    #[must_use]
    pub fn mac(&self) -> Mac {
        self.mac
    }

    #[must_use]
    pub fn probes(&self) -> u64 {
        self.probes
    }

    #[must_use]
    pub fn rssi(&self) -> i32 {
        self.rssi
    }

    /// Networks this device has asked for by name, i.e. ones it remembers.
    #[must_use]
    pub fn known_ssids(&self) -> &BTreeSet<String> {
        &self.known_ssids
    }

    #[must_use]
    pub fn first_seen_ms(&self) -> u64 {
        self.first_seen_ms
    }

    #[must_use]
    pub fn last_seen_ms(&self) -> u64 {
        self.last_seen_ms
    }

    fn known_ssids_mut(&mut self) -> &mut BTreeSet<String> {
        &mut self.known_ssids
    }

    fn last_seen_ms_mut(&mut self) -> &mut u64 {
        &mut self.last_seen_ms
    }

    fn probes_mut(&mut self) -> &mut u64 {
        &mut self.probes
    }

    fn rssi_mut(&mut self) -> &mut i32 {
        &mut self.rssi
    }
}
