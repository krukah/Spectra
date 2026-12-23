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
    pub fn lat(&self) -> u32 {
        self.lat
    }

    /// The 17-bit longitude fraction.
    pub fn lon(&self) -> u32 {
        self.lon
    }

    /// CPR format bit: `false` is the even grid (60 zones), `true` the odd (59).
    pub fn odd(&self) -> bool {
        self.odd
    }

    /// Number of longitude zones at a latitude: 59 at the equator down to 1 at
    /// the poles, so each zone stays roughly constant in physical width.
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
