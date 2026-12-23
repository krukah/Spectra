use core::fmt::{self, Write};

/// A `fmt::Write` cursor over a caller-provided buffer. Overflow is an error,
/// never a truncation.
pub struct ByteWriter<'buf> {
    buf: &'buf mut [u8],
    pos: usize,
}

impl<'buf> ByteWriter<'buf> {
    pub fn new(buf: &'buf mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Bytes written so far.
    pub fn written(&self) -> usize {
        self.pos
    }

    /// `AA:BB:CC:DD:EE:FF`, upper-case hex.
    pub fn mac(&mut self, mac: &[u8; 6]) -> fmt::Result {
        for (i, b) in mac.iter().enumerate() {
            if i > 0 {
                self.write_char(':')?;
            }
            write!(self, "{b:02X}")?;
        }
        Ok(())
    }

    /// The SSID as printable ASCII, anything outside 0x20..=0x7E as '.', which
    /// is what makes tabs and newlines in a hostile SSID harmless.
    pub fn ssid(&mut self, ssid: &[u8]) -> fmt::Result {
        if ssid.is_empty() {
            return self.write_str("<hidden>");
        }
        for &b in ssid {
            let c = if (0x20..=0x7e).contains(&b) { char::from(b) } else { '.' };
            self.write_char(c)?;
        }
        Ok(())
    }
}

impl Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let b = s.as_bytes();
        let Self { buf, pos } = self;
        let end = pos.checked_add(b.len()).ok_or(fmt::Error)?;
        if end > buf.len() {
            return Err(fmt::Error);
        }
        buf[*pos..end].copy_from_slice(b);
        *pos = end;
        Ok(())
    }
}
