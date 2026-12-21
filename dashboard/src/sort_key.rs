/// The order the network table is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Rssi,
    Frames,
    Ssid,
    LastSeen,
    Channel,
}

impl SortKey {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Rssi => "signal",
            Self::Frames => "frames",
            Self::Ssid => "name",
            Self::LastSeen => "recent",
            Self::Channel => "channel",
        }
    }

    /// Cycle through sort orders for a keypress.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Rssi => Self::Frames,
            Self::Frames => Self::LastSeen,
            Self::LastSeen => Self::Ssid,
            Self::Ssid => Self::Channel,
            Self::Channel => Self::Rssi,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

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
