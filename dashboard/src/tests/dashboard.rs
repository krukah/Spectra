use super::super::dashboard::*;
use crate::{Mac, Network, SortKey};

const BEACON: &str = "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-52\t6\tBrighton Admin";
const HIDDEN: &str = "B\t2C:AB:46:12:B2:A1\t2C:AB:46:12:B2:A1\t-55\t6\t<hidden>";
const PROBE_REQ: &str = "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-86\t?\tBrighton Admin";
const PROBE_REQ2: &str = "Q\tFF:FF:FF:FF:FF:FF\t94:3C:C6:8F:D3:63\t-80\t?\tHomeWiFi";
const OTHER_CLIENT: &str = "Q\tFF:FF:FF:FF:FF:FF\tAA:BB:CC:DD:EE:FF\t-70\t?\t<hidden>";

impl Dashboard {
    fn only(&self) -> &Network {
        self.networks().values().next().unwrap()
    }
}

#[test]
fn beacons_become_networks() {
    let mut d = Dashboard::new();
    d.ingest(BEACON, 0);
    d.ingest(BEACON, 100);
    assert_eq!(d.networks().len(), 1);
    let n = d.only();
    assert_eq!(n.frames(), 2);
    assert_eq!(n.beacons(), 2);
    assert_eq!(n.display_ssid(), "Brighton Admin");
    assert_eq!(n.age_ms(500), 400);
}

/// Probe requests all share the broadcast BSSID, so keying them by BSSID
/// would merge every device in the building into one row.
#[test]
fn probe_requests_are_clients_not_networks() {
    let mut d = Dashboard::new();
    d.ingest(PROBE_REQ, 0);
    d.ingest(OTHER_CLIENT, 0);
    assert_eq!(d.networks().len(), 0, "probe requests must not create APs");
    assert_eq!(d.clients().len(), 2, "distinct devices must stay distinct");
}

#[test]
fn client_accumulates_remembered_networks() {
    let mut d = Dashboard::new();
    d.ingest(PROBE_REQ, 0);
    d.ingest(PROBE_REQ2, 10);
    d.ingest(OTHER_CLIENT, 20);
    let c = &d.clients()[&Mac::from([0x94, 0x3C, 0xC6, 0x8F, 0xD3, 0x63])];
    assert_eq!(c.probes(), 2);
    assert_eq!(c.known_ssids().iter().cloned().collect::<Vec<_>>(), vec!["Brighton Admin", "HomeWiFi"]);
    assert!(
        d.clients()[&Mac::from([0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF])]
            .known_ssids()
            .is_empty()
    );
}

/// Many APs beacon hidden but answer probes by name; a learned name sticks.
#[test]
fn a_hidden_beacon_never_erases_a_known_name() {
    let mut d = Dashboard::new();
    d.ingest(BEACON, 0);
    d.ingest(HIDDEN, 10);
    assert_eq!(d.only().display_ssid(), "Brighton Admin");
}

#[test]
fn rssi_tracks_latest_and_best() {
    let mut d = Dashboard::new();
    d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-80\t1\tX", 0);
    d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-40\t1\tX", 1);
    d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-90\t1\tX", 2);
    assert_eq!(d.only().rssi(), -90, "current should be the most recent");
    assert_eq!(d.only().rssi_best(), -40, "best should be the strongest");
}

#[test]
fn history_is_bounded() {
    let mut d = Dashboard::new();
    for i in 0..200 {
        d.ingest("B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t1\tX", i);
    }
    assert_eq!(d.only().history().len(), Network::HISTORY);
}

/// RSSI is negative, so strongest first is numerically descending.
#[test]
fn rssi_sort_puts_the_closest_first() {
    let mut d = Dashboard::new();
    d.ingest("B\t00:00:00:00:00:01\t00:00:00:00:00:01\t-90\t1\tFar", 0);
    d.ingest("B\t00:00:00:00:00:02\t00:00:00:00:00:02\t-40\t1\tNear", 0);
    d.ingest("B\t00:00:00:00:00:03\t00:00:00:00:00:03\t-65\t1\tMid", 0);
    let order: Vec<&str> = d
        .sorted_networks(SortKey::Rssi, "")
        .iter()
        .map(|n| n.display_ssid())
        .collect();
    assert_eq!(order, vec!["Near", "Mid", "Far"]);
}

#[test]
fn filter_matches_ssid_or_bssid_case_insensitively() {
    let mut d = Dashboard::new();
    d.ingest(BEACON, 0);
    d.ingest("B\t00:00:00:00:00:09\t00:00:00:00:00:09\t-60\t1\tOther", 0);
    assert_eq!(d.sorted_networks(SortKey::Rssi, "brighton").len(), 1);
    assert_eq!(d.sorted_networks(SortKey::Rssi, "2C:AB").len(), 1);
    assert_eq!(d.sorted_networks(SortKey::Rssi, "2c:ab").len(), 1);
    assert_eq!(d.sorted_networks(SortKey::Rssi, "").len(), 2);
    assert_eq!(d.sorted_networks(SortKey::Rssi, "nomatch").len(), 0);
}

#[test]
fn status_and_unparsed_are_tracked() {
    let mut d = Dashboard::new();
    d.ingest("# up=42s seen=100 mgmt=90 drop=1 sent=89", 0);
    d.ingest("ets Jun  8 2016 00:22:57", 0);
    d.ingest("   ", 0);
    assert_eq!(d.status().unwrap().seen(), 100);
    assert_eq!(d.unparsed(), 1, "a blank line is not garbage");
    assert_eq!(d.records(), 0);
}
