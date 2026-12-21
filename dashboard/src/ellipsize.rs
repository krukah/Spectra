/// Cut a string to a column width, marking the cut with `…`.
pub trait Ellipsize {
    fn ellipsize(&self, max: usize) -> String;
}

impl Ellipsize for str {
    fn ellipsize(&self, max: usize) -> String {
        if self.chars().count() <= max {
            self.to_string()
        } else {
            self.chars()
                .take(max.saturating_sub(1))
                .chain(std::iter::once('…'))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_strings_pass_through_and_long_ones_end_in_an_ellipsis() {
        assert_eq!("abc".ellipsize(3), "abc");
        assert_eq!("abcdef".ellipsize(4), "abc…");
        assert_eq!("abcdef".ellipsize(4).chars().count(), 4);
    }
}
