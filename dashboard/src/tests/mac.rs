use super::super::mac::*;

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
