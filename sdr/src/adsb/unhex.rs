/// Parsing hex text into bytes, for tests and the CLI.
pub trait Unhex {
    /// The bytes spelled by this hex string, whitespace ignored.
    fn unhex(&self) -> Option<Vec<u8>>;
}

impl Unhex for str {
    fn unhex(&self) -> Option<Vec<u8>> {
        let s = self.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        if !s.len().is_multiple_of(2) {
            return None;
        }
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
            .collect()
    }
}
