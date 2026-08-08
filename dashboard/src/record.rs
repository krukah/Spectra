//! Parsing the wire format emitted by `esp32s2-sniffer/src/protocol.rs`.
//!
//! ```text
//! B   aa:bb:cc:dd:ee:ff   aa:bb:cc:dd:ee:ff   -52   6   SomeNetwork
//! # up=42s seen=1234 mgmt=56 drop=0 sent=56
//! ```
//!
//! Deliberately total: every input maps to some [`Line`], and anything not
//! understood becomes [`Line::Other`] rather than an error. The stream carries
//! more than records — the ESP ROM boot log lands on the same UART pins at
//! every reset, and a hostile SSID is attacker-controlled bytes. A parser that
//! could fail here would take the dashboard down with it.

/// What kind of management frame produced a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Beacon,
    ProbeResponse,
    ProbeRequest,
    /// Deauthentication — not emitted by the firmware yet, accepted so the
    /// dashboard does not need changing when it is.
    Deauth,
    Other(char),
}

impl Kind {
    pub fn from_tag(tag: &str) -> Option<Self> {
        let mut chars = tag.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
            return None; // tags are exactly one character
        }
        Some(match c {
            'B' => Kind::Beacon,
            'R' => Kind::ProbeResponse,
            'Q' => Kind::ProbeRequest,
            'D' => Kind::Deauth,
            other => Kind::Other(other),
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Kind::Beacon => "beacon",
            Kind::ProbeResponse => "probe-resp",
            Kind::ProbeRequest => "probe-req",
            Kind::Deauth => "DEAUTH",
            Kind::Other(_) => "other",
        }
    }
}

pub type Mac = [u8; 6];

/// One observed frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obs {
    pub kind: Kind,
    pub bssid: Mac,
    pub source: Mac,
    pub rssi: i32,
    /// `None` when the frame carried no DS Parameter Set element — normal for
    /// probe requests, which the firmware emits as `?`.
    pub channel: Option<u8>,
    /// `None` for a hidden SSID (the firmware writes the literal `<hidden>`).
    pub ssid: Option<String>,
}

/// Counters from a `#` status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    pub up_secs: u64,
    pub seen: u64,
    pub mgmt: u64,
    pub dropped: u64,
    pub sent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Observation(Box<Obs>),
    Status(Status),
    /// Boot-log noise, blank lines, partial reads, anything unrecognised.
    Other,
}

pub fn parse_mac(s: &str) -> Option<Mac> {
    let mut out = [0u8; 6];
    let mut parts = s.split(':');
    for slot in out.iter_mut() {
        let p = parts.next()?;
        if p.len() != 2 {
            return None;
        }
        *slot = u8::from_str_radix(p, 16).ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(out)
}

pub fn format_mac(mac: &Mac) -> String {
    mac.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Parse one line of the stream.
pub fn parse_line(line: &str) -> Line {
    let line = line.trim_end_matches(['\r', '\n']);

    if let Some(rest) = line.strip_prefix('#') {
        return parse_status(rest).map(Line::Status).unwrap_or(Line::Other);
    }

    let f: Vec<&str> = line.split('\t').collect();
    if f.len() != 6 {
        return Line::Other;
    }

    let (Some(kind), Some(bssid), Some(source)) =
        (Kind::from_tag(f[0]), parse_mac(f[1]), parse_mac(f[2]))
    else {
        return Line::Other;
    };
    let Ok(rssi) = f[3].parse::<i32>() else {
        return Line::Other;
    };

    Line::Observation(Box::new(Obs {
        kind,
        bssid,
        source,
        rssi,
        // `?` is the firmware's marker for "no channel in this frame".
        channel: f[4].parse::<u8>().ok(),
        ssid: match f[5] {
            "<hidden>" | "" => None,
            s => Some(s.to_string()),
        },
    }))
}

/// `up=42s seen=1234 mgmt=56 drop=0 sent=56` — tolerant of missing or extra
/// keys so adding a counter to the firmware does not break the dashboard.
fn parse_status(rest: &str) -> Option<Status> {
    let mut s = Status::default();
    let mut matched = 0;
    for tok in rest.split_whitespace() {
        let Some((k, v)) = tok.split_once('=') else {
            continue;
        };
        let v = v.trim_end_matches('s');
        let Ok(n) = v.parse::<u64>() else { continue };
        match k {
            "up" => s.up_secs = n,
            "seen" => s.seen = n,
            "mgmt" => s.mgmt = n,
            "drop" => s.dropped = n,
            "sent" => s.sent = n,
            _ => continue,
        }
        matched += 1;
    }
    // A `#` line with no recognised counters is a comment, not a status.
    (matched > 0).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(line: &str) -> Obs {
        match parse_line(line) {
            Line::Observation(o) => *o,
            other => panic!("expected an observation, got {other:?}"),
        }
    }

    #[test]
    fn parses_a_beacon() {
        let o = obs("B\t2C:AB:46:12:B2:A1\t2C:AB:46:E6:19:6E\t-52\t6\tBrighton Admin");
        assert_eq!(o.kind, Kind::Beacon);
        assert_eq!(o.bssid, [0x2C, 0xAB, 0x46, 0x12, 0xB2, 0xA1]);
        assert_eq!(o.source, [0x2C, 0xAB, 0x46, 0xE6, 0x19, 0x6E]);
        assert_eq!(o.rssi, -52);
        assert_eq!(o.channel, Some(6));
        assert_eq!(o.ssid.as_deref(), Some("Brighton Admin"));
    }

    /// SSIDs legitimately contain spaces, so splitting must be on tabs only.
    #[test]
    fn ssid_may_contain_spaces() {
        let o = obs("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-70\t1\tMy Home Network 5G");
        assert_eq!(o.ssid.as_deref(), Some("My Home Network 5G"));
    }

    #[test]
    fn hidden_ssid_becomes_none() {
        let o = obs("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-70\t1\t<hidden>");
        assert_eq!(o.ssid, None);
    }

    /// Probe requests carry no DS Parameter Set, so the firmware writes `?`.
    #[test]
    fn unknown_channel_becomes_none() {
        let o = obs("Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\t<hidden>");
        assert_eq!(o.kind, Kind::ProbeRequest);
        assert_eq!(o.channel, None);
        assert_eq!(o.rssi, -86);
    }

    #[test]
    fn parses_status_line() {
        let s = match parse_line("# up=42s seen=1234 mgmt=56 drop=0 sent=56") {
            Line::Status(s) => s,
            other => panic!("expected status, got {other:?}"),
        };
        assert_eq!(s.up_secs, 42);
        assert_eq!(s.seen, 1234);
        assert_eq!(s.mgmt, 56);
        assert_eq!(s.dropped, 0);
        assert_eq!(s.sent, 56);
    }

    /// Adding a counter to the firmware must not break the dashboard.
    #[test]
    fn status_tolerates_unknown_and_missing_keys() {
        let s = match parse_line("# up=9s seen=5 channel=11 newfield=3") {
            Line::Status(s) => s,
            other => panic!("expected status, got {other:?}"),
        };
        assert_eq!(s.up_secs, 9);
        assert_eq!(s.seen, 5);
        assert_eq!(s.sent, 0); // absent, defaulted
    }

    /// The parser is total: nothing in the stream can make it fail. Boot-log
    /// output lands on the same wire at every reset.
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
            assert_eq!(parse_line(junk), Line::Other, "input was {junk:?}");
        }
    }

    #[test]
    fn mac_round_trips() {
        let m = parse_mac("2c:ab:46:12:b2:a1").unwrap();
        assert_eq!(format_mac(&m), "2C:AB:46:12:B2:A1");
        assert!(parse_mac("2C:AB:46:5C:E5").is_none());
        assert!(parse_mac("2C:AB:46:12:B2:A1:99").is_none());
        assert!(parse_mac("2C:AB:46:12:B2:A").is_none());
    }

    #[test]
    fn tags_are_single_characters() {
        assert_eq!(Kind::from_tag("B"), Some(Kind::Beacon));
        assert_eq!(Kind::from_tag("D"), Some(Kind::Deauth));
        assert_eq!(Kind::from_tag("?"), Some(Kind::Other('?')));
        assert_eq!(Kind::from_tag("BB"), None);
        assert_eq!(Kind::from_tag(""), None);
    }
}
