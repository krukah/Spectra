use super::super::cpr::*;
use crate::adsb::{Frame, Tracker, Unhex};

/// The canonical worked example: a matched pair from aircraft 40621D.
const EVEN_HEX: &str = "8D40621D58C382D690C8AC2863A7";
const ODD_HEX: &str = "8D40621D58C386435CC412692AD6";

impl Cpr {
    fn of(hex: &str) -> Self {
        let frame = Frame::parse(&hex.unhex().unwrap()).expect("valid frame");
        frame.cpr().expect("airborne position carries CPR")
    }
}

#[test]
fn reference_pair_is_valid() {
    for h in [EVEN_HEX, ODD_HEX] {
        assert!(Frame::parse(&h.unhex().unwrap()).is_some(), "{h} failed CRC");
    }
}

#[test]
fn extracts_known_cpr_fields() {
    let e = Cpr::of(EVEN_HEX);
    assert!(!e.odd());
    assert_eq!(e.lat(), 93_000);
    assert_eq!(e.lon(), 51_372);
    let o = Cpr::of(ODD_HEX);
    assert!(o.odd());
    assert_eq!(o.lat(), 74_158);
    assert_eq!(o.lon(), 50_194);
}

#[test]
fn global_decode_matches_published_position() {
    let (lat, lon) = Cpr::decode_global(&Cpr::of(EVEN_HEX), &Cpr::of(ODD_HEX), false).unwrap();
    assert!((lat - 52.2572).abs() < 1e-4, "lat was {lat}");
    assert!((lon - 3.91937).abs() < 1e-4, "lon was {lon}");
}

/// Odd-newer resolves a short hop from even-newer, the aircraft having moved;
/// a wrong zone index would displace it by degrees.
#[test]
fn odd_newer_fix_is_a_short_hop_from_even_newer() {
    let e = Cpr::of(EVEN_HEX);
    let o = Cpr::of(ODD_HEX);
    let (lat_e, lon_e) = Cpr::decode_global(&e, &o, false).unwrap();
    let (lat_o, lon_o) = Cpr::decode_global(&e, &o, true).unwrap();
    // Equirectangular approximation is plenty at this scale.
    let km_per_deg = 111.32;
    let dy = (lat_o - lat_e) * km_per_deg;
    let dx = (lon_o - lon_e) * km_per_deg * lat_e.to_radians().cos();
    let dist = (dx * dx + dy * dy).sqrt();
    assert!((0.1..5.0).contains(&dist), "fixes are {dist:.2} km apart: ({lat_e}, {lon_e}) vs ({lat_o}, {lon_o})");
}

/// A local fix anchored near the true position agrees with the global one.
#[test]
fn local_decode_agrees_with_global() {
    let (glat, glon) = Cpr::decode_global(&Cpr::of(EVEN_HEX), &Cpr::of(ODD_HEX), false).unwrap();
    let (llat, llon) = Cpr::of(EVEN_HEX).decode_local(52.0, 4.0);
    assert!((llat - glat).abs() < 1e-6, "{llat} vs {glat}");
    assert!((llon - glon).abs() < 1e-6, "{llon} vs {glon}");
}

#[test]
fn nl_endpoints_and_monotonicity() {
    assert!((Cpr::nl(0.0) - 59.0).abs() < f64::EPSILON);
    assert!((Cpr::nl(87.0) - 2.0).abs() < f64::EPSILON);
    assert!((Cpr::nl(89.0) - 1.0).abs() < f64::EPSILON);
    assert!((Cpr::nl(-89.0) - 1.0).abs() < f64::EPSILON);
    // Never increases as you move away from the equator.
    let mut prev = Cpr::nl(0.0);
    for deg in 1..=89 {
        let cur = Cpr::nl(f64::from(deg));
        assert!(cur <= prev, "nl({deg}) = {cur} > nl({}) = {prev}", deg - 1);
        prev = cur;
    }
}

/// Southern and western coordinates are where a sign-keeping `%` goes wrong.
#[test]
fn southern_zone_index_is_euclidean() {
    assert!(((-1.0_f64).rem_euclid(60.0) - 59.0).abs() < f64::EPSILON);
    assert!(((-61.0_f64).rem_euclid(60.0) - 59.0).abs() < f64::EPSILON);
}

#[test]
fn tracker_needs_both_formats_then_resolves() {
    let mut t = Tracker::new();
    // Odd alone cannot be resolved and there is no prior fix to anchor to.
    assert_eq!(t.update(0x0040_621D, Cpr::of(ODD_HEX)), None);
    assert_eq!(t.len(), 1);
    // Even completes the pair; even is newer, so expect the published fix.
    let (lat, lon) = t.update(0x0040_621D, Cpr::of(EVEN_HEX)).expect("pair resolves");
    assert!((lat - 52.2572).abs() < 1e-4, "lat was {lat}");
    assert!((lon - 3.91937).abs() < 1e-4, "lon was {lon}");
}

#[test]
fn tracker_keeps_aircraft_separate() {
    let mut t = Tracker::new();
    t.update(0x00AA_AAAA, Cpr::of(EVEN_HEX));
    // A different aircraft's odd frame must not complete the first's pair.
    assert_eq!(t.update(0x00BB_BBBB, Cpr::of(ODD_HEX)), None);
    assert_eq!(t.len(), 2);
}
