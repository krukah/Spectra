use core::fmt::Write;

use super::ByteWriter;
use crate::dot11::{MgmtFrame, MgmtSubtype};

/// One observation as it goes on the wire.
pub struct Record<'frame> {
    frame: &'frame MgmtFrame,
    rssi: i32,
}

impl<'frame> Record<'frame> {
    /// Tag (1) + 2 MACs (17 each) + RSSI (4) + channel (3) + SSID (32) + 6
    /// separators + newline, with headroom.
    pub const MAX_LEN: usize = 128;

    pub fn new(frame: &'frame MgmtFrame, rssi: i32) -> Self {
        Self { frame, rssi }
    }

    /// Format into `buf`, returning the length written, or `None` if `buf` was
    /// too small (the record is dropped rather than truncated).
    pub fn write(&self, buf: &mut [u8]) -> Option<usize> {
        let mut w = ByteWriter::new(buf);
        let rssi = self.rssi();
        let tag = match self.frame().subtype() {
            MgmtSubtype::Beacon => "B",
            MgmtSubtype::ProbeResponse => "R",
            MgmtSubtype::ProbeRequest => "Q",
            MgmtSubtype::Other(_) => "?",
        };
        w.write_str(tag).ok()?;
        w.write_char('\t').ok()?;
        w.mac(self.frame().bssid()).ok()?;
        w.write_char('\t').ok()?;
        w.mac(self.frame().source()).ok()?;
        match self.frame().channel() {
            Some(ch) => write!(w, "\t{rssi}\t{ch}\t").ok()?,
            None => write!(w, "\t{rssi}\t?\t").ok()?,
        }
        w.ssid(self.frame().ssid()).ok()?;
        w.write_char('\n').ok()?;
        Some(w.written())
    }

    fn frame(&self) -> &'frame MgmtFrame {
        self.frame
    }

    fn rssi(&self) -> i32 {
        self.rssi
    }
}
