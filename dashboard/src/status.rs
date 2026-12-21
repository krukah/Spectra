/// Counters from a firmware `#` status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    up_secs: u64,
    seen: u64,
    mgmt: u64,
    dropped: u64,
    sent: u64,
}

impl Status {
    /// `up=42s seen=1234 mgmt=56 drop=0 sent=56`, after the `#`. Unknown and
    /// missing keys are tolerated so a new firmware counter breaks nothing.
    pub fn parse(rest: &str) -> Option<Self> {
        let mut s = Self::default();
        let mut matched = 0;
        for (k, n) in rest.split_whitespace().filter_map(Self::pair) {
            let slot = match k {
                "up" => s.up_secs_mut(),
                "seen" => s.seen_mut(),
                "mgmt" => s.mgmt_mut(),
                "drop" => s.dropped_mut(),
                "sent" => s.sent_mut(),
                _ => continue,
            };
            *slot = n;
            matched += 1;
        }
        // A `#` line with no recognised counters is a comment, not a status.
        (matched > 0).then_some(s)
    }

    /// One `key=value` token, with the trailing `s` of `up=42s` dropped.
    fn pair(tok: &str) -> Option<(&str, u64)> {
        let (k, v) = tok.split_once('=')?;
        Some((k, v.trim_end_matches('s').parse().ok()?))
    }

    #[must_use]
    pub fn up_secs(&self) -> u64 {
        self.up_secs
    }

    #[must_use]
    pub fn seen(&self) -> u64 {
        self.seen
    }

    #[must_use]
    pub fn mgmt(&self) -> u64 {
        self.mgmt
    }

    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    #[must_use]
    pub fn sent(&self) -> u64 {
        self.sent
    }

    fn dropped_mut(&mut self) -> &mut u64 {
        &mut self.dropped
    }

    fn mgmt_mut(&mut self) -> &mut u64 {
        &mut self.mgmt
    }

    fn seen_mut(&mut self) -> &mut u64 {
        &mut self.seen
    }

    fn sent_mut(&mut self) -> &mut u64 {
        &mut self.sent
    }

    fn up_secs_mut(&mut self) -> &mut u64 {
        &mut self.up_secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_line() {
        let s = Status::parse(" up=42s seen=1234 mgmt=56 drop=0 sent=56").unwrap();
        assert_eq!(s.up_secs(), 42);
        assert_eq!(s.seen(), 1234);
        assert_eq!(s.mgmt(), 56);
        assert_eq!(s.dropped(), 0);
        assert_eq!(s.sent(), 56);
    }

    #[test]
    fn status_tolerates_unknown_and_missing_keys() {
        let s = Status::parse(" up=9s seen=5 channel=11 newfield=3").unwrap();
        assert_eq!(s.up_secs(), 9);
        assert_eq!(s.seen(), 5);
        assert_eq!(s.sent(), 0);
    }

    #[test]
    fn no_counters_is_not_a_status() {
        assert_eq!(Status::parse(" not a status line"), None);
        assert_eq!(Status::parse(""), None);
    }
}
