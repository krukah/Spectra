use std::fmt;

/// A 48-bit IEEE MAC address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mac([u8; 6]);

impl From<[u8; 6]> for Mac {
    fn from(octets: [u8; 6]) -> Self {
        Self(octets)
    }
}

impl Mac {
    /// `aa:bb:cc:dd:ee:ff`, either case; `None` for anything else.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        let mut out = [0u8; 6];
        let mut parts = s.split(':');
        for slot in &mut out {
            let p = parts.next()?;
            if p.len() != 2 {
                return None;
            }
            *slot = u8::from_str_radix(p, 16).ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        Some(Self(out))
    }

    #[must_use]
    pub fn octets(&self) -> &[u8; 6] {
        &self.0
    }

    /// The first three octets, the IEEE-assigned prefix.
    #[must_use]
    pub fn oui(&self) -> [u8; 3] {
        let Self([a, b, c, ..]) = *self;
        [a, b, c]
    }

    /// Bit 1 of the first octet: a locally administered, typically randomised, address.
    #[must_use]
    pub fn is_locally_administered(&self) -> bool {
        self.0[0] & 0x02 != 0
    }

    /// Bit 0 of the first octet: a group address. Broadcast `FF:FF:...` is the common case.
    #[must_use]
    pub fn is_multicast(&self) -> bool {
        self.0[0] & 0x01 != 0
    }
}

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self([first, rest @ ..]) = self;
        write!(f, "{first:02X}")?;
        rest.iter().try_for_each(|b| write!(f, ":{b:02X}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_round_trips() {
        let m = Mac::parse("2c:ab:46:12:b2:a1").unwrap();
        assert_eq!(m.to_string(), "2C:AB:46:12:B2:A1");
        assert!(Mac::parse("2C:AB:46:5C:E5").is_none());
        assert!(Mac::parse("2C:AB:46:12:B2:A1:99").is_none());
        assert!(Mac::parse("2C:AB:46:12:B2:A").is_none());
    }

    #[test]
    fn detects_randomized_addresses() {
        assert!(!Mac::from([0x2C, 0, 0, 0, 0, 0]).is_locally_administered());
        assert!(Mac::from([0x2E, 0, 0, 0, 0, 0]).is_locally_administered());
        assert!(Mac::from([0x82, 0, 0, 0, 0, 0]).is_locally_administered());
    }

    #[test]
    fn detects_multicast() {
        assert!(Mac::from([0x01, 0, 0x5E, 0, 0, 0]).is_multicast());
        assert!(!Mac::from([0x2C, 0xAB, 0x46, 0, 0, 0]).is_multicast());
    }
}
