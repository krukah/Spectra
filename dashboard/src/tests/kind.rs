use super::super::kind::*;

#[test]
fn tags_are_single_characters() {
    assert_eq!(Kind::from_tag("B"), Some(Kind::Beacon));
    assert_eq!(Kind::from_tag("D"), Some(Kind::Deauth));
    assert_eq!(Kind::from_tag("?"), Some(Kind::Other('?')));
    assert_eq!(Kind::from_tag("BB"), None);
    assert_eq!(Kind::from_tag(""), None);
}
