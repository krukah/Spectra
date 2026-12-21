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
            *self.odd_mut() = Some(cpr);
            *self.seq_odd_mut() = seq;
        } else {
            *self.even_mut() = Some(cpr);
            *self.seq_even_mut() = seq;
        }
        // With one format only, fall back to a local fix against an earlier global one.
        let fix = match (self.even(), self.odd()) {
            (Some(e), Some(o)) => Cpr::decode_global(&e, &o, self.seq_odd() > self.seq_even()),
            _ => self.last_fix().map(|(rlat, rlon)| cpr.decode_local(rlat, rlon)),
        };
        if fix.is_some() {
            *self.last_fix_mut() = fix;
        }
        fix
    }

    fn even(&self) -> Option<Cpr> {
        self.even
    }

    fn even_mut(&mut self) -> &mut Option<Cpr> {
        &mut self.even
    }

    fn last_fix(&self) -> Option<(f64, f64)> {
        self.last_fix
    }

    fn last_fix_mut(&mut self) -> &mut Option<(f64, f64)> {
        &mut self.last_fix
    }

    fn odd(&self) -> Option<Cpr> {
        self.odd
    }

    fn odd_mut(&mut self) -> &mut Option<Cpr> {
        &mut self.odd
    }

    fn seq_even(&self) -> u64 {
        self.seq_even
    }

    fn seq_even_mut(&mut self) -> &mut u64 {
        &mut self.seq_even
    }

    fn seq_odd(&self) -> u64 {
        self.seq_odd
    }

    fn seq_odd_mut(&mut self) -> &mut u64 {
        &mut self.seq_odd
    }
}
