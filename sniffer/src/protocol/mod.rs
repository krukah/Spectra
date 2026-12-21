//! UART wire protocol between the ESP32-S2 (sniffer) and the Flipper (display):
//! one newline-terminated, tab-separated ASCII line per observation,
//! `<TYPE>\t<BSSID>\t<SOURCE>\t<RSSI>\t<CH>\t<SSID>\n`, TYPE one of `B`, `R`,
//! `Q`, `?`. SSIDs are sanitised to printable ASCII so a hostile one cannot
//! forge records. Pure `core`: formats into a caller-provided buffer.

mod byte_writer;
mod record;
mod status;

pub use byte_writer::ByteWriter;
pub use record::Record;
pub use status::Status;

#[cfg(test)]
mod tests;
