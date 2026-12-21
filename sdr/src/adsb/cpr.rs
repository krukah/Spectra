//! Compact Position Reporting: turning ADS-B position messages into lat/lon.
//!
//! CPR exists because a full-precision global coordinate does not fit in the
//! bits available. The trick: transmit only the *fractional* position within a
//! grid zone, and alternate between two grids with slightly different zone
//! heights — 60 zones for "even" messages, 59 for "odd". Neither is decodable
//! alone, but one of each pins down which zone you are in, because the two
//! grids only align the same way once over the globe.
//!
//! Two decoders follow from that:
//!
//! - [`decode_global`] needs a matched even/odd pair and no prior knowledge.
//!   Use it to acquire an aircraft.
//! - [`decode_local`] needs a single message plus a reference position already
//!   known to be within ~180 NM. Cheaper, works on every message, but will
//!   silently produce a wrong answer if the reference is too far away.
//!
//! [`Tracker`] does the bookkeeping: hold the most recent even and odd frame
//! per aircraft and emit a position as soon as both exist.
//!
//! Reference: ICAO Annex 10 Vol IV; the worked example in Junzi Sun's
//! *The 1090MHz Riddle*, whose canonical frame pair is used in the tests below.

use std::collections::HashMap;
use std::f64::consts::PI;

/// Number of latitude zones between equator and pole. Fixed by the standard.
const NZ: f64 = 15.0;

/// CPR fields are 17-bit fractions of a zone.
const CPR_SCALE: f64 = 131_072.0; // 2^17

/// Latitude zone height for even-format messages.
const D_LAT_EVEN: f64 = 360.0 / 60.0;
/// ...and for odd, the 59-zone grid that makes the pair unambiguous.
const D_LAT_ODD: f64 = 360.0 / 59.0;

/// Euclidean modulo. Rust's `%` keeps the sign of the dividend, which produces
/// wrong zone indices for southern latitudes and western longitudes.
fn modulo(a: f64, b: f64) -> f64 {
    ((a % b) + b) % b
}

/// One aircraft position report, still in CPR form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cpr {
    pub lat_cpr: u32,
    pub lon_cpr: u32,
    /// CPR format bit: `false` = even grid (60 zones), `true` = odd (59).
    pub odd: bool,
}

impl Cpr {
    fn lat_frac(&self) -> f64 {
        self.lat_cpr as f64 / CPR_SCALE
    }
    fn lon_frac(&self) -> f64 {
        self.lon_cpr as f64 / CPR_SCALE
    }

    /// Pull the CPR fields out of a 56-bit ME field.
    ///
    /// Layout for airborne position (TC 9..=18):
    /// `TC(5) SS(2) SAF(1) ALT(12) T(1) F(1) LAT(17) LON(17)`
    pub fn from_me(me: &[u8]) -> Option<Self> {
        if me.len() < 7 {
            return None;
        }
        let bits = me
            .iter()
            .take(7)
            .fold(0u64, |acc, &b| (acc << 8) | b as u64);
        Some(Cpr {
            // F is bit 21 counting from the MSB of a 56-bit field.
            odd: (bits >> 34) & 1 == 1,
            lat_cpr: ((bits >> 17) & 0x1_FFFF) as u32,
            lon_cpr: (bits & 0x1_FFFF) as u32,
        })
    }
}

/// Number of longitude zones at a given latitude.
///
/// Zones get wider toward the poles so that each stays roughly constant in
/// physical width — 59 at the equator down to 1 at the poles.
pub fn nl(lat: f64) -> f64 {
    let lat = lat.abs();
    // The formula is undefined or numerically unstable at these points, and the
    // standard specifies them directly.
    if lat < 1e-9 {
        return 59.0;
    }
    if (lat - 87.0).abs() < 1e-9 {
        return 2.0;
    }
    if lat > 87.0 {
        return 1.0;
    }
    let numerator = 1.0 - (PI / (2.0 * NZ)).cos();
    let denominator = (PI * lat / 180.0).cos().powi(2);
    (2.0 * PI / (1.0 - numerator / denominator).acos()).floor()
}

/// Decode an unambiguous global position from a matched even/odd pair.
///
/// `latest_odd` selects which of the two messages is the more recent; the
/// result is that message's position, since the aircraft has moved between
/// them.
///
/// Returns `None` when the pair straddles a latitude-zone boundary — the two
/// messages then disagree about how many longitude zones exist and no position
/// can be resolved. That is normal and transient; the next pair will work.
pub fn decode_global(even: &Cpr, odd: &Cpr, latest_odd: bool) -> Option<(f64, f64)> {
    let (lat_e, lon_e) = (even.lat_frac(), even.lon_frac());
    let (lat_o, lon_o) = (odd.lat_frac(), odd.lon_frac());

    // Latitude zone index, recovered from the disagreement between the grids.
    let j = (59.0 * lat_e - 60.0 * lat_o + 0.5).floor();

    let mut rlat_even = D_LAT_EVEN * (modulo(j, 60.0) + lat_e);
    let mut rlat_odd = D_LAT_ODD * (modulo(j, 59.0) + lat_o);
    // Southern hemisphere wraps around.
    if rlat_even >= 270.0 {
        rlat_even -= 360.0;
    }
    if rlat_odd >= 270.0 {
        rlat_odd -= 360.0;
    }

    // If the two solutions land in different longitude-zone counts, the pair
    // spans a boundary and the longitude maths below would be inconsistent.
    if nl(rlat_even) != nl(rlat_odd) {
        return None;
    }

    let lat = if latest_odd { rlat_odd } else { rlat_even };
    let nl_v = nl(lat);

    // Longitude zone index, same trick in the other axis.
    let m = (lon_e * (nl_v - 1.0) - lon_o * nl_v + 0.5).floor();
    let (ni, lon_frac) = if latest_odd {
        ((nl_v - 1.0).max(1.0), lon_o)
    } else {
        (nl_v.max(1.0), lon_e)
    };

    let mut lon = (360.0 / ni) * (modulo(m, ni) + lon_frac);
    if lon >= 180.0 {
        lon -= 360.0;
    }

    Some((lat, lon))
}

/// Decode a single message against a known nearby reference position.
///
/// Cheaper than [`decode_global`] and works on every message rather than
/// needing a pair — but it assumes the true position is within half a zone of
/// the reference (~180 NM). Feed it a stale or distant reference and it returns
/// a confidently wrong answer rather than an error, so only use it once a
/// global fix has been established.
pub fn decode_local(ref_lat: f64, ref_lon: f64, p: &Cpr) -> (f64, f64) {
    let d_lat = if p.odd { D_LAT_ODD } else { D_LAT_EVEN };
    let lat_frac = p.lat_frac();

    let j = (ref_lat / d_lat).floor() + (0.5 + modulo(ref_lat, d_lat) / d_lat - lat_frac).floor();
    let lat = d_lat * (j + lat_frac);

    let nl_v = nl(lat);
    let ni = if p.odd {
        (nl_v - 1.0).max(1.0)
    } else {
        nl_v.max(1.0)
    };
    let d_lon = 360.0 / ni;
    let lon_frac = p.lon_frac();

    let m = (ref_lon / d_lon).floor() + (0.5 + modulo(ref_lon, d_lon) / d_lon - lon_frac).floor();
    let mut lon = d_lon * (m + lon_frac);
    if lon >= 180.0 {
        lon -= 360.0;
    }

    (lat, lon)
}

#[derive(Debug, Default, Clone, Copy)]
struct Slot {
    even: Option<Cpr>,
    odd: Option<Cpr>,
    /// Monotonic counters rather than wall-clock time, so tracking is
    /// deterministic and testable. Only their relative order matters.
    seq_even: u64,
    seq_odd: u64,
    last_fix: Option<(f64, f64)>,
}

/// Per-aircraft CPR state.
///
/// Holds the most recent even and odd report for each ICAO address and resolves
/// a position as soon as both are present.
#[derive(Debug, Default)]
pub struct Tracker {
    aircraft: HashMap<u32, Slot>,
    seq: u64,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a position report, returning a fix if one can now be resolved.
    pub fn update(&mut self, icao: u32, cpr: Cpr) -> Option<(f64, f64)> {
        self.seq += 1;
        let seq = self.seq;
        let slot = self.aircraft.entry(icao).or_default();

        if cpr.odd {
            slot.odd = Some(cpr);
            slot.seq_odd = seq;
        } else {
            slot.even = Some(cpr);
            slot.seq_even = seq;
        }

        let fix = match (slot.even, slot.odd) {
            (Some(e), Some(o)) => decode_global(&e, &o, slot.seq_odd > slot.seq_even),
            // Only one format so far — fall back to a local fix if this
            // aircraft already had a global one to anchor against.
            _ => slot
                .last_fix
                .map(|(rlat, rlon)| decode_local(rlat, rlon, &cpr)),
        };

        if let Some(f) = fix {
            slot.last_fix = Some(f);
        }
        fix
    }

    /// Aircraft with at least one report.
    pub fn len(&self) -> usize {
        self.aircraft.len()
    }
    pub fn is_empty(&self) -> bool {
        self.aircraft.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adsb::{from_hex, Frame};

    /// The canonical worked example: a matched pair from aircraft 40621D.
    const EVEN_HEX: &str = "8D40621D58C382D690C8AC2863A7";
    const ODD_HEX: &str = "8D40621D58C386435CC412692AD6";

    fn cpr_of(hex: &str) -> Cpr {
        let bytes = from_hex(hex).unwrap();
        let frame = Frame::parse(&bytes).expect("valid frame");
        frame.cpr.expect("airborne position carries CPR")
    }

    /// Both reference frames must survive CRC, or the rest is meaningless.
    #[test]
    fn reference_pair_is_valid() {
        for h in [EVEN_HEX, ODD_HEX] {
            assert!(
                Frame::parse(&from_hex(h).unwrap()).is_some(),
                "{h} failed CRC"
            );
        }
    }

    #[test]
    fn extracts_known_cpr_fields() {
        let e = cpr_of(EVEN_HEX);
        assert!(!e.odd);
        assert_eq!(e.lat_cpr, 93_000);
        assert_eq!(e.lon_cpr, 51_372);

        let o = cpr_of(ODD_HEX);
        assert!(o.odd);
        assert_eq!(o.lat_cpr, 74_158);
        assert_eq!(o.lon_cpr, 50_194);
    }

    /// The published answer for this pair, with the even frame the more recent.
    #[test]
    fn global_decode_matches_published_position() {
        let (lat, lon) = decode_global(&cpr_of(EVEN_HEX), &cpr_of(ODD_HEX), false).unwrap();
        assert!((lat - 52.2572).abs() < 1e-4, "lat was {lat}");
        assert!((lon - 3.91937).abs() < 1e-4, "lon was {lon}");
    }

    /// Same pair, odd taken as newer. This resolves to a *different* point,
    /// because the aircraft moved between the two transmissions — so rather
    /// than pinning a magic constant, assert the physical invariant: the two
    /// fixes must be a short hop apart, consistent with a few seconds of
    /// cruise, and never a zone-sized jump.
    ///
    /// A wrong zone index is the characteristic CPR failure and it displaces
    /// the answer by degrees, so this catches the bug that matters.
    #[test]
    fn odd_newer_fix_is_a_short_hop_from_even_newer() {
        let e = cpr_of(EVEN_HEX);
        let o = cpr_of(ODD_HEX);
        let (lat_e, lon_e) = decode_global(&e, &o, false).unwrap();
        let (lat_o, lon_o) = decode_global(&e, &o, true).unwrap();

        // Equirectangular approximation is plenty at this scale.
        let km_per_deg = 111.32;
        let dy = (lat_o - lat_e) * km_per_deg;
        let dx = (lon_o - lon_e) * km_per_deg * lat_e.to_radians().cos();
        let dist = (dx * dx + dy * dy).sqrt();

        assert!(
            (0.1..5.0).contains(&dist),
            "fixes are {dist:.2} km apart: ({lat_e}, {lon_e}) vs ({lat_o}, {lon_o})"
        );
    }

    /// A local fix anchored near the true position must agree with the global
    /// one. This is the check that the two decoders are mutually consistent.
    #[test]
    fn local_decode_agrees_with_global() {
        let (glat, glon) = decode_global(&cpr_of(EVEN_HEX), &cpr_of(ODD_HEX), false).unwrap();
        let (llat, llon) = decode_local(52.0, 4.0, &cpr_of(EVEN_HEX));
        assert!((llat - glat).abs() < 1e-6, "{llat} vs {glat}");
        assert!((llon - glon).abs() < 1e-6, "{llon} vs {glon}");
    }

    #[test]
    fn nl_endpoints_and_monotonicity() {
        assert_eq!(nl(0.0), 59.0);
        assert_eq!(nl(87.0), 2.0);
        assert_eq!(nl(89.0), 1.0);
        assert_eq!(nl(-89.0), 1.0);
        // Never increases as you move away from the equator.
        let mut prev = nl(0.0);
        for deg in 1..=89 {
            let cur = nl(deg as f64);
            assert!(cur <= prev, "nl({deg}) = {cur} > nl({}) = {prev}", deg - 1);
            prev = cur;
        }
    }

    /// Southern/western coordinates are where a sign-preserving `%` silently
    /// produces garbage, so pin the Euclidean modulo down.
    #[test]
    fn modulo_is_euclidean() {
        assert_eq!(modulo(-1.0, 60.0), 59.0);
        assert_eq!(modulo(-61.0, 60.0), 59.0);
        assert_eq!(modulo(5.0, 60.0), 5.0);
    }

    #[test]
    fn tracker_needs_both_formats_then_resolves() {
        let mut t = Tracker::new();
        // Odd alone cannot be resolved and there is no prior fix to anchor to.
        assert_eq!(t.update(0x40621D, cpr_of(ODD_HEX)), None);
        assert_eq!(t.len(), 1);

        // Even completes the pair; even is newer, so expect the published fix.
        let (lat, lon) = t.update(0x40621D, cpr_of(EVEN_HEX)).expect("pair resolves");
        assert!((lat - 52.2572).abs() < 1e-4, "lat was {lat}");
        assert!((lon - 3.91937).abs() < 1e-4, "lon was {lon}");
    }

    #[test]
    fn tracker_keeps_aircraft_separate() {
        let mut t = Tracker::new();
        t.update(0xAAAAAA, cpr_of(EVEN_HEX));
        // A different aircraft's odd frame must not complete the first's pair.
        assert_eq!(t.update(0xBBBBBB, cpr_of(ODD_HEX)), None);
        assert_eq!(t.len(), 2);
    }
}
