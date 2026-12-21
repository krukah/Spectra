use super::*;
use crate::dot11::MgmtFrame;

const BEACON: &[u8] = &[
    0x80, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x00, 0x11, 0x22,
    0x33, 0x44, 0x55, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0x64, 0x00, 0x01, 0x04, 0x00, 0x04, b'T', b'e', b's', b't',
    0x03, 0x01, 0x06,
];

#[test]
fn formats_beacon_record() {
    let f = MgmtFrame::parse(BEACON).unwrap();
    let mut buf = [0u8; Record::MAX_LEN];
    let n = Record::new(&f, -52).write(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tTest\n");
}

#[test]
fn formats_status_line() {
    let mut buf = [0u8; Status::MAX_LEN];
    let n = Status::new(42, 1234, 56, 0, 56).write(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"# up=42s seen=1234 mgmt=56 drop=0 sent=56\n");
}

#[test]
fn status_line_fits_worst_case() {
    let mut buf = [0u8; Status::MAX_LEN];
    let m = u32::MAX;
    assert!(Status::new(m, m, m, m, m).write(&mut buf).is_some());
}

#[test]
fn sanitises_hostile_ssid() {
    // A tab and a newline in the SSID must not create extra fields or lines.
    let mut raw = BEACON[..36].to_vec();
    raw.extend_from_slice(&[0x00, 0x03, b'a', b'\t', b'\n']);
    raw.extend_from_slice(&[0x03, 0x01, 0x01]);
    let f = MgmtFrame::parse(&raw).unwrap();
    let mut buf = [0u8; Record::MAX_LEN];
    let n = Record::new(&f, -70).write(&mut buf).unwrap();
    let line = core::str::from_utf8(&buf[..n]).unwrap();
    assert_eq!(line.matches('\n').count(), 1);
    assert!(line.ends_with("\ta..\n"));
}
