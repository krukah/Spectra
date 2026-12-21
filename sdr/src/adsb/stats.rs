/// Demodulator counters. Separate counts for candidates and validated frames
/// are what tell "nothing overhead" apart from "wrong frequency" or a bug.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    samples: u64,
    candidates: u64,
    frames: u64,
    crc_rejects: u64,
}

impl Stats {
    /// Samples consumed. Sanity-checks that the source is delivering.
    #[must_use]
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// Positions whose preamble passed the pre-filter.
    #[must_use]
    pub fn candidates(&self) -> u64 {
        self.candidates
    }

    /// Candidates whose CRC cleared.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Candidates the CRC rejected; a high count is the pre-filter working as meant.
    #[must_use]
    pub fn crc_rejects(&self) -> u64 {
        self.crc_rejects
    }

    /// The `#` status line, read as the README's status-line table describes.
    #[must_use]
    pub fn status(&self, up_secs: u64, aircraft: usize) -> String {
        format!(
            "# up={up_secs}s samples={} cand={} frames={} crcrej={} aircraft={aircraft}",
            self.samples(),
            self.candidates(),
            self.frames(),
            self.crc_rejects()
        )
    }

    pub(super) fn consume(&mut self, samples: usize) {
        *self.samples_mut() += samples as u64;
    }

    pub(super) fn candidate(&mut self, valid: bool) {
        *self.candidates_mut() += 1;
        if valid {
            *self.frames_mut() += 1;
        } else {
            *self.crc_rejects_mut() += 1;
        }
    }

    fn candidates_mut(&mut self) -> &mut u64 {
        &mut self.candidates
    }

    fn crc_rejects_mut(&mut self) -> &mut u64 {
        &mut self.crc_rejects
    }

    fn frames_mut(&mut self) -> &mut u64 {
        &mut self.frames
    }

    fn samples_mut(&mut self) -> &mut u64 {
        &mut self.samples
    }
}
