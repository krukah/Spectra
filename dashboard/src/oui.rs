use std::collections::HashMap;
use std::path::Path;

use crate::Mac;

/// MAC prefix to manufacturer, from the IEEE registry fetched by `scripts/oui.sh`.
/// No table is embedded: a hand-written one would look authoritative and be
/// wrong. Both `oui.csv` and `oui.txt` formats parse; lookups are `None` without one.
#[derive(Debug, Default)]
pub struct Oui {
    map: HashMap<[u8; 3], String>,
}

impl Oui {
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn load(path: impl AsRef<Path>) -> std::io::Result<Self> {
        Ok(Self::parse(&std::fs::read_to_string(path)?))
    }

    /// Best-effort parse; unrecognised lines are skipped rather than failing.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::new();
        for (prefix, org) in text
            .lines()
            .filter_map(|l| Self::csv_line(l).or_else(|| Self::txt_line(l)))
        {
            map.entry(prefix).or_insert(org);
        }
        Self { map }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Manufacturer for `mac`, or `None` if unknown or not globally assigned.
    pub fn lookup(&self, mac: &Mac) -> Option<&str> {
        if mac.is_locally_administered() {
            return None;
        }
        self.map().get(&mac.oui()).map(String::as_str)
    }

    /// A vendor column cell: a name, `randomized`, `broadcast`, or `-`. A blank
    /// cell would hide that a device is deliberately anonymous.
    #[must_use]
    pub fn describe(&self, mac: &Mac) -> String {
        if mac.is_multicast() {
            return "broadcast".into();
        }
        if mac.is_locally_administered() {
            return "randomized".into();
        }
        self.lookup(mac).unwrap_or("-").to_string()
    }

    /// Split a CSV line, honouring double-quoted fields: org names contain commas.
    fn split_csv(line: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if in_quotes && chars.peek() == Some(&'"') => {
                    cur.push('"');
                    chars.next();
                }
                '"' => in_quotes = !in_quotes,
                ',' if !in_quotes => out.push(std::mem::take(&mut cur)),
                _ => cur.push(c),
            }
        }
        out.push(cur);
        out
    }

    /// `MA-L,A8BBCC,Example Networks Inc,...`, skipping the header row.
    fn csv_line(line: &str) -> Option<([u8; 3], String)> {
        let fields = Self::split_csv(line);
        let [_, hex, org, ..] = fields.as_slice() else {
            return None;
        };
        let prefix = Self::hex_prefix(hex.trim())?;
        let org = org.trim();
        if org.is_empty() || org.eq_ignore_ascii_case("Organization Name") {
            return None;
        }
        Some((prefix, org.to_string()))
    }

    /// `A8-BB-CC   (hex)      Example Networks Inc`, whitespace-separated.
    fn txt_line(line: &str) -> Option<([u8; 3], String)> {
        let (head, rest) = line.split_once("(hex)")?;
        let prefix = Self::hex_prefix(&head.trim().replace('-', ""))?;
        let org = rest.trim();
        if org.is_empty() {
            return None;
        }
        Some((prefix, org.to_string()))
    }

    fn hex_prefix(s: &str) -> Option<[u8; 3]> {
        if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some([
            u8::from_str_radix(&s[0..2], 16).ok()?,
            u8::from_str_radix(&s[2..4], 16).ok()?,
            u8::from_str_radix(&s[4..6], 16).ok()?,
        ])
    }

    fn map(&self) -> &HashMap<[u8; 3], String> {
        &self.map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fictional vendor names: these tests verify the parser, not real assignments.
    const CSV: &str = "\
Registry,Assignment,Organization Name,Organization Address
MA-L,A8BBCC,Example Networks Inc,123 Fake St
MA-L,DCEEFF,\"Second, Example Ltd\",456 Other Rd
MA-L,BADROW
";

    const TXT: &str = "\
A8-BB-CC   (hex)\t\tExample Networks Inc
DC-EE-FF   (hex)\t\tSecond, Example Ltd
garbage line with no marker
";

    #[test]
    fn parses_csv_including_quoted_commas() {
        let o = Oui::parse(CSV);
        assert_eq!(o.len(), 2, "header and malformed row must be skipped");
        assert_eq!(o.lookup(&Mac::from([0xA8, 0xBB, 0xCC, 0x11, 0x22, 0x33])), Some("Example Networks Inc"));
        assert_eq!(o.lookup(&Mac::from([0xDC, 0xEE, 0xFF, 0, 0, 0])), Some("Second, Example Ltd"));
    }

    #[test]
    fn parses_txt_format_too() {
        let o = Oui::parse(TXT);
        assert_eq!(o.len(), 2);
        assert_eq!(o.lookup(&Mac::from([0xA8, 0xBB, 0xCC, 0, 0, 0])), Some("Example Networks Inc"));
    }

    #[test]
    fn unknown_prefix_is_none_and_empty_table_is_harmless() {
        let o = Oui::parse(CSV);
        assert_eq!(o.lookup(&Mac::from([0x11, 0x22, 0x33, 0, 0, 0])), None);
        assert_eq!(Oui::empty().lookup(&Mac::from([0xA8, 0xBB, 0xCC, 0, 0, 0])), None);
        assert_eq!(Oui::empty().describe(&Mac::from([0xA8, 0xBB, 0xCC, 0, 0, 0])), "-");
    }

    /// A randomised address that collides with a real OUI must not claim a vendor.
    #[test]
    fn randomized_addresses_have_no_vendor() {
        let o = Oui::parse("MA-L,AEBBCC,Should Not Appear,x");
        assert_eq!(o.lookup(&Mac::from([0xAE, 0xBB, 0xCC, 0, 0, 0])), None);
        assert_eq!(o.describe(&Mac::from([0xAE, 0xBB, 0xCC, 0, 0, 0])), "randomized");
    }

    #[test]
    fn detects_broadcast() {
        assert_eq!(Oui::empty().describe(&Mac::from([0xFF; 6])), "broadcast");
    }

    #[test]
    fn split_csv_handles_escaped_quotes() {
        assert_eq!(Oui::split_csv(r#"a,"b,c","d""e""#), vec!["a".to_string(), "b,c".into(), r#"d"e"#.into()]);
    }
}
