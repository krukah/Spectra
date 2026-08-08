//! MAC prefix → manufacturer, from the IEEE registry.
//!
//! No vendor table is embedded in this binary on purpose. OUI assignments are
//! external facts; a hand-written table would be wrong in ways that look
//! authoritative on screen. The registry file is fetched separately (see
//! `scripts/fetch-oui.sh`) and lookups return `None` until it is present.
//!
//! Both published formats are accepted, because it is not obvious which one you
//! will end up downloading:
//!
//! ```text
//! oui.csv:  MA-L,2CAB46,"Ubiquiti Inc",...
//! oui.txt:  2C-AB-46   (hex)      Ubiquiti Inc
//! ```

use std::collections::HashMap;
use std::path::Path;

use crate::record::Mac;

#[derive(Debug, Default)]
pub struct Oui {
    map: HashMap<[u8; 3], String>,
}

/// Is this a locally administered (i.e. randomised) address?
///
/// Bit 1 of the first octet is the U/L flag. Modern phones randomise their MAC
/// for probe requests specifically to defeat the kind of tracking this
/// dashboard makes easy, so a randomised address has no manufacturer to look up
/// — and saying so is more informative than an empty cell.
pub fn is_locally_administered(mac: &Mac) -> bool {
    mac[0] & 0x02 != 0
}

/// Is this a group/multicast address? Broadcast `FF:FF:...` is the common case.
pub fn is_multicast(mac: &Mac) -> bool {
    mac[0] & 0x01 != 0
}

impl Oui {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn load(path: impl AsRef<Path>) -> std::io::Result<Self> {
        Ok(Self::parse(&std::fs::read_to_string(path)?))
    }

    /// Best-effort parse; unrecognised lines are skipped rather than failing.
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::new();
        for line in text.lines() {
            if let Some((prefix, org)) = parse_csv_line(line).or_else(|| parse_txt_line(line)) {
                map.entry(prefix).or_insert(org);
            }
        }
        Self { map }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Manufacturer for `mac`, or `None` if unknown or not globally assigned.
    pub fn lookup(&self, mac: &Mac) -> Option<&str> {
        if is_locally_administered(mac) {
            return None;
        }
        self.map.get(&[mac[0], mac[1], mac[2]]).map(String::as_str)
    }

    /// What to show in a vendor column: a name, `randomized`, `broadcast`, or
    /// `-`. Distinguishing these is the point — a blank cell hides the fact
    /// that a device is deliberately anonymous.
    pub fn describe(&self, mac: &Mac) -> String {
        if is_multicast(mac) {
            return "broadcast".into();
        }
        if is_locally_administered(mac) {
            return "randomized".into();
        }
        self.lookup(mac).unwrap_or("-").to_string()
    }
}

/// Split a CSV line, honouring double-quoted fields (org names contain commas:
/// `"Apple, Inc."`).
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                cur.push('"'); // escaped quote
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

/// `MA-L,2CAB46,Ubiquiti Inc,...`
fn parse_csv_line(line: &str) -> Option<([u8; 3], String)> {
    let fields = split_csv(line);
    if fields.len() < 3 {
        return None;
    }
    let hex = fields[1].trim();
    if hex.len() != 6 {
        return None;
    }
    let prefix = hex_prefix(hex)?;
    let org = fields[2].trim();
    if org.is_empty() || org.eq_ignore_ascii_case("Organization Name") {
        return None; // header row
    }
    Some((prefix, org.to_string()))
}

/// `2C-AB-46   (hex)      Ubiquiti Inc`  (whitespace-separated)
fn parse_txt_line(line: &str) -> Option<([u8; 3], String)> {
    let (head, rest) = line.split_once("(hex)")?;
    let prefix = hex_prefix(&head.trim().replace('-', ""))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    // Deliberately fictional vendor names: these tests verify the *parser*,
    // and must not bake in real assignments that could go stale or be wrong.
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
        assert_eq!(
            o.lookup(&[0xA8, 0xBB, 0xCC, 0x11, 0x22, 0x33]),
            Some("Example Networks Inc")
        );
        assert_eq!(
            o.lookup(&[0xDC, 0xEE, 0xFF, 0, 0, 0]),
            Some("Second, Example Ltd")
        );
    }

    #[test]
    fn parses_txt_format_too() {
        let o = Oui::parse(TXT);
        assert_eq!(o.len(), 2);
        assert_eq!(
            o.lookup(&[0xA8, 0xBB, 0xCC, 0, 0, 0]),
            Some("Example Networks Inc")
        );
    }

    #[test]
    fn unknown_prefix_is_none_and_empty_table_is_harmless() {
        let o = Oui::parse(CSV);
        assert_eq!(o.lookup(&[0x11, 0x22, 0x33, 0, 0, 0]), None);
        assert_eq!(Oui::empty().lookup(&[0xA8, 0xBB, 0xCC, 0, 0, 0]), None);
        assert_eq!(Oui::empty().describe(&[0xA8, 0xBB, 0xCC, 0, 0, 0]), "-");
    }

    /// The U/L bit is the whole reason many phones show no vendor. Bit 1 of
    /// octet 0: 0x02 set means locally administered.
    #[test]
    fn detects_randomized_addresses() {
        assert!(!is_locally_administered(&[0x2C, 0, 0, 0, 0, 0])); // 0x2C = 0b0010_1100
        assert!(is_locally_administered(&[0x2E, 0, 0, 0, 0, 0])); // 0x2E = 0b0010_1110
        assert!(is_locally_administered(&[0x82, 0, 0, 0, 0, 0]));

        // Even if a randomised address happens to collide with a real OUI, we
        // must not claim a manufacturer for it.
        let o = Oui::parse("MA-L,AEBBCC,Should Not Appear,x");
        assert_eq!(o.lookup(&[0xAE, 0xBB, 0xCC, 0, 0, 0]), None);
        assert_eq!(o.describe(&[0xAE, 0xBB, 0xCC, 0, 0, 0]), "randomized");
    }

    #[test]
    fn detects_broadcast() {
        assert_eq!(Oui::empty().describe(&[0xFF; 6]), "broadcast");
        assert!(is_multicast(&[0x01, 0, 0x5E, 0, 0, 0]));
        assert!(!is_multicast(&[0x2C, 0xAB, 0x46, 0, 0, 0]));
    }

    #[test]
    fn split_csv_handles_escaped_quotes() {
        assert_eq!(
            split_csv(r#"a,"b,c","d""e""#),
            vec!["a".to_string(), "b,c".into(), r#"d"e"#.into()]
        );
    }
}
