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
