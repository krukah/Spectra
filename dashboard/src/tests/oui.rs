use super::super::oui::*;
use crate::Mac;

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
