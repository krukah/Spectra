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
