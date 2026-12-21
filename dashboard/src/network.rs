use std::collections::VecDeque;

use crate::{Kind, Mac, Obs};

/// An access point, seen via beacons or probe responses.
#[derive(Debug, Clone)]
pub struct Network {
    bssid: Mac,
    ssid: Option<String>,
    channel: Option<u8>,
    rssi: i32,
    rssi_best: i32,
    frames: u64,
    beacons: u64,
    probe_responses: u64,
    deauths: u64,
    first_seen_ms: u64,
    last_seen_ms: u64,
    history: VecDeque<i32>,
}

impl Network {
    /// How many RSSI samples to keep for the sparkline.
    pub const HISTORY: usize = 32;

    pub fn new(o: &Obs, now_ms: u64) -> Self {
        Self {
            bssid: o.bssid(),
            ssid: o.ssid().map(str::to_string),
            channel: o.channel(),
            rssi: o.rssi(),
            rssi_best: o.rssi(),
            frames: 0,
            beacons: 0,
            probe_responses: 0,
            deauths: 0,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            history: VecDeque::with_capacity(Self::HISTORY),
        }
    }

    pub fn update(&mut self, o: &Obs, now_ms: u64) {
        // A hidden-SSID beacon must not erase a name learned from a probe
        // response, so only ever upgrade None -> Some.
        if self.ssid.is_none() {
            self.ssid = o.ssid().map(str::to_string);
        }
        if o.channel().is_some() {
            self.channel = o.channel();
        }
        self.rssi = o.rssi();
        self.rssi_best = self.rssi_best.max(o.rssi());
        self.frames += 1;
        match o.kind() {
            Kind::Beacon => self.beacons += 1,
            Kind::ProbeResponse => self.probe_responses += 1,
            Kind::Deauth => self.deauths += 1,
            Kind::ProbeRequest | Kind::Other(_) => {}
        }
        self.last_seen_ms = now_ms;
        if self.history.len() == Self::HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(o.rssi());
    }

    pub fn age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_seen_ms)
    }

    pub fn display_ssid(&self) -> &str {
        self.ssid.as_deref().unwrap_or("<hidden>")
    }

    /// Case-insensitive match of an already lowercased `needle` on SSID or BSSID.
    pub fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.display_ssid().to_lowercase().contains(needle)
            || self.bssid.to_string().to_lowercase().contains(needle)
    }

    pub fn bssid(&self) -> Mac {
        self.bssid
    }

    pub fn ssid(&self) -> Option<&str> {
        self.ssid.as_deref()
    }

    pub fn channel(&self) -> Option<u8> {
        self.channel
    }

    pub fn rssi(&self) -> i32 {
        self.rssi
    }

    pub fn rssi_best(&self) -> i32 {
        self.rssi_best
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn beacons(&self) -> u64 {
        self.beacons
    }

    pub fn probe_responses(&self) -> u64 {
        self.probe_responses
    }

    pub fn deauths(&self) -> u64 {
        self.deauths
    }

    pub fn first_seen_ms(&self) -> u64 {
        self.first_seen_ms
    }

    pub fn last_seen_ms(&self) -> u64 {
        self.last_seen_ms
    }

    pub fn history(&self) -> &VecDeque<i32> {
        &self.history
    }
}
