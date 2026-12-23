use super::super::*;

/// Real frames off the air must have a zero CRC residual, or nothing else here
/// can be trusted.
#[test]
fn real_frames_have_zero_crc_residual() {
    for msg in Frame::demo_messages() {
        assert_eq!(msg.crc(), 0, "CRC failed for {}", msg.hex());
    }
}

#[test]
fn corrupting_any_bit_breaks_the_crc() {
    let msg = &Frame::demo_messages()[0];
    for byte in 0..msg.len() {
        for bit in 0..8 {
            let mut bad = msg.clone();
            bad[byte] ^= 1 << bit;
            assert_ne!(bad.crc(), 0, "flipping byte {byte} bit {bit} went undetected");
        }
    }
}

/// The CRC over a payload is the parity that clears the whole message.
#[test]
fn parity_generation_round_trips() {
    let payload = &Frame::demo_messages()[0][..11];
    let parity = payload.crc();
    let mut full = payload.to_vec();
    full.extend_from_slice(&parity.to_be_bytes()[1..]);
    assert_eq!(full.crc(), 0);
    assert_eq!(full, Frame::demo_messages()[0]);
}

#[test]
fn decodes_identification() {
    let f = Frame::parse(&Frame::demo_messages()[0]).expect("valid frame");
    assert_eq!(f.df(), 17);
    assert_eq!(f.icao(), Some(0x0048_40D6));
    assert_eq!(f.tc(), Some(4));
    assert_eq!(f.callsign(), Some("KLM1023"));
    assert_eq!(f.altitude_ft(), None);
}

#[test]
fn decodes_airborne_altitude() {
    let f = Frame::parse(&Frame::demo_messages()[1]).expect("valid frame");
    assert_eq!(f.df(), 17);
    assert_eq!(f.icao(), Some(0x0040_621D));
    assert_eq!(f.tc(), Some(11));
    assert_eq!(f.altitude_ft(), Some(38000));
    assert_eq!(f.callsign(), None);
}

#[test]
fn rejects_bad_crc_and_bad_length() {
    let mut bad = Frame::demo_messages()[0].clone();
    bad[5] ^= 0x01;
    assert!(Frame::parse(&bad).is_none());
    assert!(Frame::parse(&[0u8; 9]).is_none());
}

#[test]
fn hex_round_trips() {
    let m = &Frame::demo_messages()[0];
    assert_eq!(m.hex().unhex().as_ref(), Some(m));
    assert!("ABC".unhex().is_none());
}

#[test]
fn df_length_rule() {
    assert_eq!(Frame::bits_for(17), LONG_BITS);
    assert_eq!(Frame::bits_for(11), SHORT_BITS);
}

#[test]
fn identification_record() {
    let f = Frame::parse(&Frame::demo_messages()[0]).unwrap();
    assert_eq!(f.record(None), "A\t4840D6\t17\t4\tKLM1023\t-\t-\t-");
}

#[test]
fn position_record_without_a_fix_yet() {
    let f = Frame::parse(&Frame::demo_messages()[1]).unwrap();
    assert_eq!(f.record(None), "A\t40621D\t17\t11\t-\t38000\t-\t-");
}

#[test]
fn position_record_with_a_fix() {
    let f = Frame::parse(&Frame::demo_messages()[1]).unwrap();
    assert_eq!(f.record(Some((52.2572, 3.91937))), "A\t40621D\t17\t11\t-\t38000\t52.25720\t3.91937");
}

/// Records stay parseable by `cut -f`: the field count is fixed even when values are absent.
#[test]
fn every_record_has_eight_fields() {
    for m in Frame::demo_messages() {
        let f = Frame::parse(&m).unwrap();
        assert_eq!(f.record(None).split('\t').count(), 8);
        assert_eq!(f.record(Some((1.0, 2.0))).split('\t').count(), 8);
    }
}

#[test]
fn status_is_a_comment() {
    assert!(Stats::default().status(5, 1).starts_with('#'));
}
