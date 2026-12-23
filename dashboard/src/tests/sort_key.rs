use std::collections::BTreeSet;

use super::super::sort_key::*;

#[test]
fn sort_key_cycles_through_all_variants() {
    let mut k = SortKey::Rssi;
    let mut seen = BTreeSet::new();
    for _ in 0..5 {
        seen.insert(k.label());
        k = k.next();
    }
    assert_eq!(seen.len(), 5, "cycle must cover every sort key");
    assert_eq!(k, SortKey::Rssi, "and return to the start");
}
