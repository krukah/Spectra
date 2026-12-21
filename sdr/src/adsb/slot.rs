use super::Cpr;

/// One aircraft's latest even and odd reports, ordered by a monotonic sequence
/// number rather than wall-clock time so tracking stays deterministic.
#[derive(Debug, Default, Clone, Copy)]
pub struct Slot {
    even: Option<Cpr>,
    odd: Option<Cpr>,
    seq_even: u64,
    seq_odd: u64,
    last_fix: Option<(f64, f64)>,
}

impl Slot {
    /// Record a report as of `seq`, returning a fix if one now resolves.
    pub fn record(&mut self, cpr: Cpr, seq: u64) -> Option<(f64, f64)> {
        if cpr.odd() {
            self.odd = Some(cpr);
            self.seq_odd = seq;
        } else {
            self.even = Some(cpr);
            self.seq_even = seq;
        }
        // With one format only, fall back to a local fix against an earlier global one.
        let fix = match (self.even, self.odd) {
            (Some(e), Some(o)) => Cpr::decode_global(&e, &o, self.seq_odd > self.seq_even),
            _ => self.last_fix.map(|(rlat, rlon)| cpr.decode_local(rlat, rlon)),
        };
        if fix.is_some() {
            self.last_fix = fix;
        }
        fix
    }
}
