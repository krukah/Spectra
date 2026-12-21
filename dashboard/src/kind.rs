/// What kind of management frame produced a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Beacon,
    ProbeResponse,
    ProbeRequest,
    /// Not emitted by the firmware yet; accepted so the dashboard needn't change when it is.
    Deauth,
    Other(char),
}

impl Kind {
    /// The one-character record tag; `None` for anything longer or empty.
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        let mut chars = tag.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        Some(match c {
            'B' => Self::Beacon,
            'R' => Self::ProbeResponse,
            'Q' => Self::ProbeRequest,
            'D' => Self::Deauth,
            other => Self::Other(other),
        })
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Beacon => "beacon",
            Self::ProbeResponse => "probe-resp",
            Self::ProbeRequest => "probe-req",
            Self::Deauth => "DEAUTH",
            Self::Other(_) => "other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_single_characters() {
        assert_eq!(Kind::from_tag("B"), Some(Kind::Beacon));
        assert_eq!(Kind::from_tag("D"), Some(Kind::Deauth));
        assert_eq!(Kind::from_tag("?"), Some(Kind::Other('?')));
        assert_eq!(Kind::from_tag("BB"), None);
        assert_eq!(Kind::from_tag(""), None);
    }
}
