use super::super::age::*;

#[test]
fn age_formats_by_magnitude() {
    assert_eq!(Age::from(4_000).to_string(), "4s");
    assert_eq!(Age::from(120_000).to_string(), "2m");
    assert_eq!(Age::from(7_200_000).to_string(), "2h");
}
