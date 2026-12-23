use crate::{Obs, Status};

/// One line of the stream. Parsing is total: boot-log noise and hostile SSIDs
/// share the wire, so anything not understood is [`Line::Other`], never an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Observation(Box<Obs>),
    Status(Status),
    /// Boot-log noise, blank lines, partial reads, anything unrecognised.
    Other,
}

impl From<&str> for Line {
    fn from(line: &str) -> Self {
        let line = line.trim_end_matches(['\r', '\n']);
        let parsed = match line.strip_prefix('#') {
            Some(rest) => Status::parse(rest).map(Self::Status),
            None => Obs::parse(line).map(Box::new).map(Self::Observation),
        };
        parsed.unwrap_or(Self::Other)
    }
}
