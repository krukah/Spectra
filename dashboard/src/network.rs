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
        if self.ssid().is_none() {
            *self.ssid_mut() = o.ssid().map(str::to_string);
        }
        if o.channel().is_some() {
            *self.channel_mut() = o.channel();
        }
        *self.rssi_mut() = o.rssi();
        *self.rssi_best_mut() = self.rssi_best().max(o.rssi());
        *self.frames_mut() += 1;
        match o.kind() {
            Kind::Beacon => *self.beacons_mut() += 1,
            Kind::ProbeResponse => *self.probe_responses_mut() += 1,
            Kind::Deauth => *self.deauths_mut() += 1,
            Kind::ProbeRequest | Kind::Other(_) => {}
        }
        *self.last_seen_ms_mut() = now_ms;
        if self.history().len() == Self::HISTORY {
            self.history_mut().pop_front();
        }
        self.history_mut().push_back(o.rssi());
    }

    #[must_use]
    pub fn age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_seen_ms())
    }

    #[must_use]
    pub fn display_ssid(&self) -> &str {
        self.ssid().unwrap_or("<hidden>")
    }

    /// Case-insensitive match of an already lowercased `needle` on SSID or BSSID.
    #[must_use]
    pub fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.display_ssid().to_lowercase().contains(needle)
            || self.bssid().to_string().to_lowercase().contains(needle)
    }

    #[must_use]
    pub fn bssid(&self) -> Mac {
        self.bssid
    }

    #[must_use]
    pub fn ssid(&self) -> Option<&str> {
        self.ssid.as_deref()
    }

    #[must_use]
    pub fn channel(&self) -> Option<u8> {
        self.channel
    }

    #[must_use]
    pub fn rssi(&self) -> i32 {
        self.rssi
    }

    #[must_use]
    pub fn rssi_best(&self) -> i32 {
        self.rssi_best
    }

    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    #[must_use]
    pub fn beacons(&self) -> u64 {
        self.beacons
    }

    #[must_use]
    pub fn probe_responses(&self) -> u64 {
        self.probe_responses
    }

    #[must_use]
    pub fn deauths(&self) -> u64 {
        self.deauths
    }

    #[must_use]
    pub fn first_seen_ms(&self) -> u64 {
        self.first_seen_ms
    }

    #[must_use]
    pub fn last_seen_ms(&self) -> u64 {
        self.last_seen_ms
    }

    #[must_use]
    pub fn history(&self) -> &VecDeque<i32> {
        &self.history
    }

    fn beacons_mut(&mut self) -> &mut u64 {
        &mut self.beacons
    }

    fn channel_mut(&mut self) -> &mut Option<u8> {
        &mut self.channel
    }

    fn deauths_mut(&mut self) -> &mut u64 {
        &mut self.deauths
    }

    fn frames_mut(&mut self) -> &mut u64 {
        &mut self.frames
    }

    fn history_mut(&mut self) -> &mut VecDeque<i32> {
        &mut self.history
    }

    fn last_seen_ms_mut(&mut self) -> &mut u64 {
        &mut self.last_seen_ms
    }

    fn probe_responses_mut(&mut self) -> &mut u64 {
        &mut self.probe_responses
    }

    fn rssi_mut(&mut self) -> &mut i32 {
        &mut self.rssi
    }

    fn rssi_best_mut(&mut self) -> &mut i32 {
        &mut self.rssi_best
    }

    fn ssid_mut(&mut self) -> &mut Option<String> {
        &mut self.ssid
    }
}
