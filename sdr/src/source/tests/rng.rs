use super::super::rng::*;

#[test]
fn rng_is_deterministic_and_in_range() {
    let mut a = Rng::new(42);
    let mut b = Rng::new(42);
    for _ in 0..1000 {
        let v = a.bipolar();
        assert!((v - b.bipolar()).abs() < f32::EPSILON);
        assert!((-1.0..=1.0).contains(&v));
    }
}
