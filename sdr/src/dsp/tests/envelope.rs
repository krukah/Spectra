use super::super::envelope::*;
use crate::Iq;

#[test]
fn magnitude_discards_phase() {
    let mut out = Vec::new();
    [Iq::new(3.0, 4.0), Iq::new(-3.0, -4.0), Iq::new(0.0, 0.0)].magnitude(&mut out);
    assert_eq!(out, vec![5.0, 5.0, 0.0]);
}
