use std::fmt;

/// A compact age, `4s`, `3m` or `2h`, from milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct Age(u64);

impl From<u64> for Age {
    fn from(ms: u64) -> Self {
        Self(ms)
    }
}

impl fmt::Display for Age {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(ms) = *self;
        let s = ms / 1000;
        match s {
            0..60 => write!(f, "{s}s"),
            60..3600 => write!(f, "{}m", s / 60),
            _ => write!(f, "{}h", s / 3600),
        }
    }
}
