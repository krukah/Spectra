//! End-to-end tests over `capture.tsv`: eight seconds of real devboard output,
//! SSIDs and MAC suffixes replaced by stand-ins, OUIs and the randomised bit
//! kept. Unit tests prove self-consistency; these prove the code survives what
//! the hardware actually emits.

use std::collections::BTreeSet;

use dashboard::{Dashboard, Line, Mac, Oui, SortKey};

const CAPTURE: &str = include_str!("capture.tsv");

/// The capture ingested ten milliseconds apart.
trait Loaded {
    fn loaded() -> Self;
}

impl Loaded for Dashboard {
    fn loaded() -> Self {
        let mut d = Self::new();
        for (ms, line) in (0..).step_by(10).zip(CAPTURE.lines()) {
            d.ingest(line, ms);
        }
        d
    }
}

/// The strongest claim available: every line of real hardware output parses.
#[test]
fn every_line_of_real_output_parses() {
    let d = Dashboard::loaded();
    assert_eq!(d.unparsed(), 0, "{} real lines failed to parse", d.unparsed());
    assert!(d.records() > 500, "only {} records parsed", d.records());
}

#[test]
fn finds_networks_and_clients() {
    let d = Dashboard::loaded();
    assert!(d.networks().len() > 10, "only {} networks", d.networks().len());
    assert!(!d.clients().is_empty(), "no clients found");

    // A network keyed by broadcast would mean probe requests leaked into the AP table.
    assert!(!d.networks().contains_key(&Mac::from([0xFF; 6])), "broadcast address ended up in the network table");
}

#[test]
fn firmware_status_line_is_picked_up() {
    let d = Dashboard::loaded();
    let s = d.status().expect("capture contains status lines");
    assert!(s.seen() > 0);
    assert!(s.mgmt() > 0);
    assert!(s.sent() > 0);
}

/// RSSI must arrive as negative dBm: the firmware once shipped it unsigned (167..211).
#[test]
fn rssi_values_are_plausible_dbm() {
    let d = Dashboard::loaded();
    for n in d.networks().values() {
        assert!((-100..=0).contains(&n.rssi()), "{} has implausible RSSI {}", n.display_ssid(), n.rssi());
        assert!(n.rssi_best() >= n.rssi() || n.rssi_best() >= -100);
    }
}

#[test]
fn sorting_by_signal_is_monotonic() {
    let d = Dashboard::loaded();
    let v = d.sorted_networks(SortKey::Rssi, "");
    for w in v.windows(2) {
        assert!(
            w[0].rssi() >= w[1].rssi(),
            "sort not descending: {} ({}) before {} ({})",
            w[0].display_ssid(),
            w[0].rssi(),
            w[1].display_ssid(),
            w[1].rssi()
        );
    }
}

#[test]
fn filtering_narrows_results() {
    let d = Dashboard::loaded();
    let all = d.sorted_networks(SortKey::Rssi, "").len();
    let none = d.sorted_networks(SortKey::Rssi, "zzz-no-such-network").len();
    assert_eq!(none, 0);
    assert!(all > none);
}

/// The capture has virtual APs on locally administered BSSIDs, which a vendor
/// lookup would mislabel without the U/L check.
#[test]
fn randomized_addresses_are_recognised_in_real_data() {
    let d = Dashboard::loaded();
    let randomized = d.networks().keys().filter(|m| m.is_locally_administered()).count();
    assert!(randomized > 0, "expected some locally administered BSSIDs in this capture");

    let oui = Oui::empty();
    for mac in d.networks().keys().filter(|m| m.is_locally_administered()) {
        assert_eq!(oui.describe(mac), "randomized");
    }
}

/// Hidden-SSID beacons are present; they must not be dropped, just unnamed.
#[test]
fn hidden_networks_are_kept() {
    let d = Dashboard::loaded();
    let hidden = d.networks().values().filter(|n| n.ssid().is_none()).count();
    assert!(hidden > 0, "capture should contain hidden networks");
    for n in d.networks().values().filter(|n| n.ssid().is_none()) {
        assert_eq!(n.display_ssid(), "<hidden>");
        assert!(n.frames() > 0);
    }
}

/// The firmware sits on one channel until hopping lands; this fails loudly then,
/// as a reminder to refresh the fixture.
#[test]
fn capture_is_single_channel() {
    let d = Dashboard::loaded();
    let chans: BTreeSet<u8> = d.channels_seen();
    assert_eq!(chans.len(), 1, "expected a single-channel capture, saw {chans:?} — has channel hopping landed?");
}

/// Spot-check the raw parser on the first record, so a wire-format change is
/// caught here and not only in aggregate.
#[test]
fn first_observation_round_trips() {
    let first = CAPTURE
        .lines()
        .find(|l| !l.starts_with('#') && !l.trim().is_empty())
        .expect("capture has at least one record");
    match Line::from(first) {
        Line::Observation(o) => {
            assert!((-100..=0).contains(&o.rssi()));
            assert_ne!(o.bssid(), Mac::from([0; 6]));
        }
        other => panic!("first record did not parse: {other:?} from {first:?}"),
    }
}
