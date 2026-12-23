use super::super::ellipsize::*;

#[test]
fn short_strings_pass_through_and_long_ones_end_in_an_ellipsis() {
    assert_eq!("abc".ellipsize(3), "abc");
    assert_eq!("abcdef".ellipsize(4), "abc…");
    assert_eq!("abcdef".ellipsize(4).chars().count(), 4);
}
