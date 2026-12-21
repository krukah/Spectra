//! Compact Position Reporting: a fraction of a grid zone, alternating between a
//! 60-zone (even) and a 59-zone (odd) grid. One of each pins the zone; the
//! README's CPR note has the consequences.

use std::f64::consts::PI;

/// Number of latitude zones between equator and pole. Fixed by the standard.
const NZ: f64 = 15.0;

/// CPR fields are 17-bit fractions of a zone: 2^17.
const CPR_SCALE: f64 = 131_072.0;

/// Latitude zone height for even-format messages.
const D_LAT_EVEN: f64 = 360.0 / 60.0;
/// ...and for odd, the 59-zone grid that makes the pair unambiguous.
const D_LAT_ODD: f64 = 360.0 / 59.0;

/// One aircraft position report, still in CPR form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cpr {
    lat: u32,
    lon: u32,
    odd: bool,
}

impl Cpr {
    /// Pull the CPR fields out of a 56-bit ME field laid out as
    /// `TC(5) SS(2) SAF(1) ALT(12) T(1) F(1) LAT(17) LON(17)`.
    #[must_use]
    pub fn from_me(me: &[u8]) -> Option<Self> {
        if me.len() < 7 {
            return None;
        }
        let bits = me.iter().take(7).fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
        Some(Self {
            odd: (bits >> 34) & 1 == 1,
            lat: ((bits >> 17) & 0x1_FFFF) as u32,
            lon: (bits & 0x1_FFFF) as u32,
        })
    }

    /// The 17-bit latitude fraction.
    #[must_use]
    pub fn lat(&self) -> u32 {
        self.lat
    }

    /// The 17-bit longitude fraction.
    #[must_use]
    pub fn lon(&self) -> u32 {
        self.lon
    }

    /// CPR format bit: `false` is the even grid (60 zones), `true` the odd (59).
    #[must_use]
    pub fn odd(&self) -> bool {
        self.odd
    }

    /// Number of longitude zones at a latitude: 59 at the equator down to 1 at
    /// the poles, so each zone stays roughly constant in physical width.
    #[must_use]
    pub fn nl(lat: f64) -> f64 {
        let lat = lat.abs();
        // The formula is unstable at these points, and the standard fixes them.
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

    /// The global position from a matched pair, as of the newer one (`latest_odd`).
    /// `None` when the pair straddles a latitude-zone boundary; the next pair works.
    #[must_use]
    pub fn decode_global(even: &Self, odd: &Self, latest_odd: bool) -> Option<(f64, f64)> {
        let (lat_e, lon_e) = (even.lat_frac(), even.lon_frac());
        let (lat_o, lon_o) = (odd.lat_frac(), odd.lon_frac());

        // Latitude zone index, recovered from the disagreement between the grids.
        let j = (59.0 * lat_e - 60.0 * lat_o + 0.5).floor();

        let mut rlat_even = D_LAT_EVEN * (j.rem_euclid(60.0) + lat_e);
        let mut rlat_odd = D_LAT_ODD * (j.rem_euclid(59.0) + lat_o);
        if rlat_even >= 270.0 {
            rlat_even -= 360.0;
        }
        if rlat_odd >= 270.0 {
            rlat_odd -= 360.0;
        }

        // Different longitude-zone counts mean the pair spans a boundary.
        if (Self::nl(rlat_even) - Self::nl(rlat_odd)).abs() > f64::EPSILON {
            return None;
        }

        let lat = if latest_odd { rlat_odd } else { rlat_even };
        let nl_v = Self::nl(lat);

        let m = (lon_e * (nl_v - 1.0) - lon_o * nl_v + 0.5).floor();
        let (ni, lon_frac) = if latest_odd { ((nl_v - 1.0).max(1.0), lon_o) } else { (nl_v.max(1.0), lon_e) };

        let mut lon = (360.0 / ni) * (m.rem_euclid(ni) + lon_frac);
        if lon >= 180.0 {
            lon -= 360.0;
        }

        Some((lat, lon))
    }

    /// This report against a reference known to be within ~180 NM. A distant
    /// reference yields a confidently wrong answer, so anchor on a global fix first.
    #[must_use]
    pub fn decode_local(&self, ref_lat: f64, ref_lon: f64) -> (f64, f64) {
        let d_lat = if self.odd() { D_LAT_ODD } else { D_LAT_EVEN };
        let lat_frac = self.lat_frac();

        let j = (ref_lat / d_lat).floor() + (0.5 + ref_lat.rem_euclid(d_lat) / d_lat - lat_frac).floor();
        let lat = d_lat * (j + lat_frac);

        let nl_v = Self::nl(lat);
        let ni = if self.odd() { (nl_v - 1.0).max(1.0) } else { nl_v.max(1.0) };
        let d_lon = 360.0 / ni;
        let lon_frac = self.lon_frac();

        let m = (ref_lon / d_lon).floor() + (0.5 + ref_lon.rem_euclid(d_lon) / d_lon - lon_frac).floor();
        let mut lon = d_lon * (m + lon_frac);
        if lon >= 180.0 {
            lon -= 360.0;
        }

        (lat, lon)
    }

    fn lat_frac(&self) -> f64 {
        f64::from(self.lat()) / CPR_SCALE
    }

    fn lon_frac(&self) -> f64 {
        f64::from(self.lon()) / CPR_SCALE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
