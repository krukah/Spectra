use core::fmt::Write;

use super::ByteWriter;

/// A `#`-led diagnostic line, USB only: `seen` at zero means the callback never
/// fires, `mgmt` at zero means the parser rejects everything, and a climbing
/// `drop` means the writer is the bottleneck.
#[derive(Debug, Clone, Copy)]
pub struct Status {
    up_secs: u32,
    seen: u32,
    mgmt: u32,
    dropped: u32,
    sent: u32,
}

impl Status {
    /// Five `u32` of 10 digits each, plus labels and separators.
    pub const MAX_LEN: usize = 96;

    pub fn new(up_secs: u32, seen: u32, mgmt: u32, dropped: u32, sent: u32) -> Self {
        Self {
            up_secs,
            seen,
            mgmt,
            dropped,
            sent,
        }
    }

    /// Format into `buf`, returning the length written, or `None` if it did not fit.
    pub fn write(&self, buf: &mut [u8]) -> Option<usize> {
        let Self {
            up_secs,
            seen,
            mgmt,
            dropped,
            sent,
        } = *self;
        let mut w = ByteWriter::new(buf);
        writeln!(w, "# up={up_secs}s seen={seen} mgmt={mgmt} drop={dropped} sent={sent}").ok()?;
        Some(w.written())
    }
}
