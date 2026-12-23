use super::super::status::*;

#[test]
fn parses_status_line() {
    let s = Status::parse(" up=42s seen=1234 mgmt=56 drop=0 sent=56").unwrap();
    assert_eq!(s.up_secs(), 42);
    assert_eq!(s.seen(), 1234);
    assert_eq!(s.mgmt(), 56);
    assert_eq!(s.dropped(), 0);
    assert_eq!(s.sent(), 56);
}

#[test]
fn status_tolerates_unknown_and_missing_keys() {
    let s = Status::parse(" up=9s seen=5 channel=11 newfield=3").unwrap();
    assert_eq!(s.up_secs(), 9);
    assert_eq!(s.seen(), 5);
    assert_eq!(s.sent(), 0);
}

#[test]
fn no_counters_is_not_a_status() {
    assert_eq!(Status::parse(" not a status line"), None);
    assert_eq!(Status::parse(""), None);
}
