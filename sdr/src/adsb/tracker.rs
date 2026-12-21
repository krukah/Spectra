use std::collections::HashMap;

use super::Cpr;
use super::slot::Slot;

/// Per-aircraft CPR state: the latest even and odd report for each ICAO
/// address, resolved to a position as soon as both are present.
#[derive(Debug, Default)]
pub struct Tracker {
    aircraft: HashMap<u32, Slot>,
    seq: u64,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a position report, returning a fix if one can now be resolved.
    pub fn update(&mut self, icao: u32, cpr: Cpr) -> Option<(f64, f64)> {
        let Self { aircraft, seq } = self;
        *seq += 1;
        aircraft.entry(icao).or_default().record(cpr, *seq)
    }

    /// Aircraft with at least one report.
    pub fn len(&self) -> usize {
        self.aircraft.len()
    }

    pub fn is_empty(&self) -> bool {
        self.aircraft.is_empty()
    }
}
