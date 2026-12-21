use crate::{Error, Iq};

/// A source of complex baseband samples.
pub trait IqSource {
    /// Fill as much of `buf` as possible, returning the count written. `Ok(0)`
    /// means exhausted for good; a live radio blocks instead.
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize, Error>;

    /// Samples per second, which is the observed bandwidth around [`center_freq`](Self::center_freq).
    fn sample_rate(&self) -> f64;

    /// Tuned centre frequency in Hz. DC in the sample stream corresponds here.
    fn center_freq(&self) -> f64;

    /// Human-readable identification, for status lines.
    fn describe(&self) -> String;

    /// The `#` header line describing a run, emitted once at startup.
    fn header(&self) -> String {
        format!(
            "# source={} rate={:.3}Msps center={:.3}MHz",
            self.describe(),
            self.sample_rate() / 1e6,
            self.center_freq() / 1e6
        )
    }
}
