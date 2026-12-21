//! End-to-end test over a real capture.
//!
//! `capture.tsv` is eight seconds of genuine output from an ESP32-S2 devboard
//! running `flips-sniffer`, recorded off its USB CDC, with every SSID and MAC
//! suffix replaced by a stand-in (OUIs and the randomised-MAC bit are kept).
//! The unit tests elsewhere use hand-written lines, which only prove the code
//! is self-consistent; this proves it survives what the hardware actually
//! emits: hidden networks, randomised MACs and status lines included.

use std::collections::BTreeSet;

use flips_dash::oui::{is_locally_administered, Oui};
use flips_dash::record::{parse_line, Line};
use flips_dash::state::{Dashboard, SortKey};

const CAPTURE: &str = include_str!("capture.tsv");

fn loaded() -> Dashboard {
    let mut d = Dashboard::new();
    for (i, line) in CAPTURE.lines().enumerate() {
        d.ingest(line, i as u64 * 10);
    }
    d
}

/// The strongest claim available: every single line of real hardware output
/// parses. A regression in the parser shows up here immediately.
#[test]
fn every_line_of_real_output_parses() {
    let d = loaded();
    assert_eq!(d.unparsed, 0, "{} real lines failed to parse", d.unparsed);
    assert!(d.records > 500, "only {} records parsed", d.records);
}

#[test]
fn finds_networks_and_clients() {
    let d = loaded();
    assert!(d.networks.len() > 10, "only {} networks", d.networks.len());
    assert!(!d.clients.is_empty(), "no clients found");

    // No network may be keyed by the broadcast address — that would mean probe
    // requests leaked into the AP table.
    assert!(
        !d.networks.contains_key(&[0xFF; 6]),
        "broadcast address ended up in the network table"
    );
}

#[test]
fn firmware_status_line_is_picked_up() {
    let d = loaded();
    let s = d.status.expect("capture contains status lines");
    assert!(s.seen > 0);
    assert!(s.mgmt > 0);
    assert!(s.sent > 0);
}

/// RSSI must have come through as negative dBm. This is exactly the bug that
/// shipped in the firmware once — unsigned values read as 167..211 — so it is
/// worth asserting against real data rather than trusting the fix.
#[test]
fn rssi_values_are_plausible_dbm() {
    let d = loaded();
    for n in d.networks.values() {
        assert!(
            (-100..=0).contains(&n.rssi),
            "{} has implausible RSSI {}",
            n.display_ssid(),
            n.rssi
        );
        assert!(n.rssi_best >= n.rssi || n.rssi_best >= -100);
    }
}

#[test]
fn sorting_by_signal_is_monotonic() {
    let d = loaded();
    let v = d.sorted_networks(SortKey::Rssi, "");
    for w in v.windows(2) {
        assert!(
            w[0].rssi >= w[1].rssi,
            "sort not descending: {} ({}) before {} ({})",
            w[0].display_ssid(),
            w[0].rssi,
            w[1].display_ssid(),
            w[1].rssi
        );
    }
}

#[test]
fn filtering_narrows_results() {
    let d = loaded();
    let all = d.sorted_networks(SortKey::Rssi, "").len();
    let none = d
        .sorted_networks(SortKey::Rssi, "zzz-no-such-network")
        .len();
    assert_eq!(none, 0);
    assert!(all > none);
}

/// The capture contains virtual APs on locally administered addresses — a
/// multi-SSID access point handing out extra BSSIDs. Without the U/L check
/// those would be looked up and, if a prefix collided, mislabelled.
#[test]
fn randomized_addresses_are_recognised_in_real_data() {
    let d = loaded();
    let randomized = d
        .networks
        .keys()
        .filter(|m| is_locally_administered(m))
        .count();
    assert!(
        randomized > 0,
        "expected some locally administered BSSIDs in this capture"
    );

    let oui = Oui::empty();
    for mac in d.networks.keys().filter(|m| is_locally_administered(m)) {
        assert_eq!(oui.describe(mac), "randomized");
    }
}

/// Hidden-SSID beacons are present; they must not be dropped, just unnamed.
#[test]
fn hidden_networks_are_kept() {
    let d = loaded();
    let hidden = d.networks.values().filter(|n| n.ssid.is_none()).count();
    assert!(hidden > 0, "capture should contain hidden networks");
    for n in d.networks.values().filter(|n| n.ssid.is_none()) {
        assert_eq!(n.display_ssid(), "<hidden>");
        assert!(n.frames > 0);
    }
}

/// The firmware is fixed to one channel until channel hopping lands, so this
/// documents current behaviour — and will fail loudly, as a reminder to update
/// the fixture, once hopping is implemented.
#[test]
fn capture_is_single_channel() {
    let d = loaded();
    let chans: BTreeSet<u8> = d.channels_seen();
    assert_eq!(
        chans.len(),
        1,
        "expected a single-channel capture, saw {chans:?} — has channel hopping landed?"
    );
}

/// Spot-check the raw parser against the first record in the file, so a change
/// in the wire format is caught here and not only in aggregate.
#[test]
fn first_observation_round_trips() {
    let first = CAPTURE
        .lines()
        .find(|l| !l.starts_with('#') && !l.trim().is_empty())
        .expect("capture has at least one record");
    match parse_line(first) {
        Line::Observation(o) => {
            assert!((-100..=0).contains(&o.rssi));
            assert_ne!(o.bssid, [0; 6]);
        }
        other => panic!("first record did not parse: {other:?} from {first:?}"),
    }
}
