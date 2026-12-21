use crate::{Obs, Status};

/// One line of the stream. Parsing is total: boot-log noise and hostile SSIDs
/// share the wire, so anything not understood is [`Line::Other`], never an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Observation(Box<Obs>),
    Status(Status),
    /// Boot-log noise, blank lines, partial reads, anything unrecognised.
    Other,
}

impl From<&str> for Line {
    fn from(line: &str) -> Self {
        let line = line.trim_end_matches(['\r', '\n']);
        let parsed = match line.strip_prefix('#') {
            Some(rest) => Status::parse(rest).map(Self::Status),
            None => Obs::parse(line).map(Box::new).map(Self::Observation),
        };
        parsed.unwrap_or(Self::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Mac};

    impl Obs {
        fn of(line: &str) -> Self {
            match Line::from(line) {
                Line::Observation(o) => *o,
                other => panic!("expected an observation, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_a_beacon() {
        let o = Obs::of("B\t2C:AB:46:12:B2:A1\t2C:AB:46:E6:19:6E\t-52\t6\tBrighton Admin");
        assert_eq!(o.kind(), Kind::Beacon);
        assert_eq!(o.bssid(), Mac::from([0x2C, 0xAB, 0x46, 0x12, 0xB2, 0xA1]));
        assert_eq!(o.source(), Mac::from([0x2C, 0xAB, 0x46, 0xE6, 0x19, 0x6E]));
        assert_eq!(o.rssi(), -52);
        assert_eq!(o.channel(), Some(6));
        assert_eq!(o.ssid(), Some("Brighton Admin"));
    }

    /// SSIDs legitimately contain spaces, so splitting must be on tabs only.
    #[test]
    fn ssid_may_contain_spaces() {
        let o = Obs::of("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-70\t1\tMy Home Network 5G");
        assert_eq!(o.ssid(), Some("My Home Network 5G"));
    }

    #[test]
    fn hidden_ssid_becomes_none() {
        let o = Obs::of("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-70\t1\t<hidden>");
        assert_eq!(o.ssid(), None);
    }

    /// Probe requests carry no DS Parameter Set, so the firmware writes `?`.
    #[test]
    fn unknown_channel_becomes_none() {
        let o = Obs::of("Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\t<hidden>");
        assert_eq!(o.kind(), Kind::ProbeRequest);
        assert_eq!(o.channel(), None);
        assert_eq!(o.rssi(), -86);
    }

    #[test]
    fn parses_status_line() {
        match Line::from("# up=42s seen=1234 mgmt=56 drop=0 sent=56") {
            Line::Status(s) => assert_eq!(s.seen(), 1234),
            other => panic!("expected status, got {other:?}"),
        }
    }

    /// Boot-log output lands on the same wire at every reset; none of it may fail.
    #[test]
    fn garbage_is_never_an_error() {
        for junk in [
            "",
            "\n",
            "#",
            "# not a status line",
            "ets Jun  8 2016 00:22:57",
            "rst:0x1 (POWERON),boot:0x8",
            "B\ttoo\tfew",
            "B\t00:11:22:33:44:55\tZZ:ZZ:ZZ:ZZ:ZZ:ZZ\t-52\t6\tx",
            "B\t00:11:22:33:44:55\t00:11:22:33:44:55\tnotanumber\t6\tx",
            "\u{0}\u{1}\u{2}garbage",
        ] {
            assert_eq!(Line::from(junk), Line::Other, "input was {junk:?}");
        }
    }
}
