use super::*;

/// A hand-built beacon: broadcast DA, BSSID 00:11:22:33:44:55, SSID "Test",
/// DS-params channel 6.
const BEACON: &[u8] = &[
    0x80, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x00, 0x11, 0x22,
    0x33, 0x44, 0x55, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0x64, 0x00, 0x01, 0x04, 0x00, 0x04, b'T', b'e', b's', b't',
    0x03, 0x01, 0x06,
];

#[test]
fn parses_beacon() {
    let f = MgmtFrame::parse(BEACON).expect("should parse");
    assert_eq!(f.subtype(), MgmtSubtype::Beacon);
    assert_eq!(f.source(), &[0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
    assert_eq!(f.bssid(), &[0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
    assert_eq!(f.ssid(), b"Test");
    assert_eq!(f.channel(), Some(6));
    assert!(!f.ssid().is_empty());
}

#[test]
fn rejects_short_and_nonmgmt() {
    assert!(MgmtFrame::parse(&[0x80, 0x00]).is_none());
    let mut data = [0u8; 40];
    data[0] = 0x08;
    assert!(MgmtFrame::parse(&data).is_none());
}

#[test]
fn truncated_ie_does_not_panic() {
    // The SSID IE claims 32 bytes but only one follows.
    let mut v = BEACON[..36].to_vec();
    v.extend_from_slice(&[0x00, 0x20, b'x']);
    assert!(MgmtFrame::parse(&v).is_some());
}
