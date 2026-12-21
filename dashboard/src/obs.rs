use crate::{Kind, Mac};

/// One observed frame: `B  bssid  source  -52  6  SomeNetwork`, tab-separated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obs {
    kind: Kind,
    bssid: Mac,
    source: Mac,
    rssi: i32,
    channel: Option<u8>,
    ssid: Option<String>,
}

impl Obs {
    /// The six tab-separated fields of a record, or `None` if they don't parse.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let f = line.split('\t').collect::<Vec<&str>>();
        let [tag, bssid, source, rssi, channel, ssid] = f.as_slice() else {
            return None;
        };
        Some(Self {
            kind: Kind::from_tag(tag)?,
            bssid: Mac::parse(bssid)?,
            source: Mac::parse(source)?,
            rssi: rssi.parse().ok()?,
            channel: channel.parse().ok(),
            ssid: Self::named(ssid),
        })
    }

    /// The firmware writes `<hidden>` for an empty SSID element.
    fn named(field: &str) -> Option<String> {
        match field {
            "<hidden>" | "" => None,
            s => Some(s.to_string()),
        }
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn bssid(&self) -> Mac {
        self.bssid
    }

    #[must_use]
    pub fn source(&self) -> Mac {
        self.source
    }

    #[must_use]
    pub fn rssi(&self) -> i32 {
        self.rssi
    }

    /// `None` when the frame had no DS Parameter Set, which the firmware writes as `?`.
    #[must_use]
    pub fn channel(&self) -> Option<u8> {
        self.channel
    }

    /// `None` for a hidden SSID.
    #[must_use]
    pub fn ssid(&self) -> Option<&str> {
        self.ssid.as_deref()
    }
}
