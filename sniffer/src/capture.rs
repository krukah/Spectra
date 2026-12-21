//! Promiscuous-mode capture. `set_receive_cb` takes a bare `fn` run in the Wi-Fi
//! driver's context, so the callback touches only statics and never blocks.

use core::sync::atomic::Ordering;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use esp_radio::wifi::WifiError;
use esp_radio::wifi::sniffer::{PromiscuousPkt, Sniffer};
// The S2's Xtensa core has no native atomic read-modify-write; portable-atomic
// emulates `fetch_add` in a few-instruction critical section.
use portable_atomic::AtomicU32;

use crate::dot11::MgmtFrame;
use crate::observation::Observation;
use crate::protocol::Status;

/// Every packet the radio hands us, counted before parsing.
static PACKETS_SEEN: AtomicU32 = AtomicU32::new(0);

/// Packets that parsed as management frames.
static MGMT_PARSED: AtomicU32 = AtomicU32::new(0);

/// Observations dropped because the writer could not keep up.
static DROPPED: AtomicU32 = AtomicU32::new(0);

/// Bounded so a beacon storm cannot grow memory; overflow drops the newest frame.
static FRAMES: Channel<CriticalSectionRawMutex, Observation, 64> = Channel::new();

/// The capture path: the receive callback, the queue it fills, and its counters.
pub struct Capture;

impl Capture {
    /// Register the callback and enable promiscuous mode on an owned `Sniffer`.
    pub fn start(sniffer: &mut Sniffer<'_>) -> Result<(), WifiError> {
        sniffer.set_receive_cb(Self::on_packet);
        sniffer.set_promiscuous_mode(true)?;
        Ok(())
    }

    /// The next observation; `FRAMES` is single-consumer, so only the writer calls this.
    pub async fn receive() -> Observation {
        FRAMES.receive().await
    }

    /// The counters as a status line, stamped with uptime and records sent.
    pub fn status(up_secs: u32, sent: u32) -> Status {
        Status::new(
            up_secs,
            PACKETS_SEEN.load(Ordering::Relaxed),
            MGMT_PARSED.load(Ordering::Relaxed),
            DROPPED.load(Ordering::Relaxed),
            sent,
        )
    }

    /// Counts first, so "never called" and "called but rejected" stay distinct.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "`set_receive_cb` fixes the signature as `fn(PromiscuousPkt)`"
    )]
    fn on_packet(pkt: PromiscuousPkt<'_>) {
        PACKETS_SEEN.fetch_add(1, Ordering::Relaxed);
        if let Some(frame) = MgmtFrame::parse(pkt.data) {
            MGMT_PARSED.fetch_add(1, Ordering::Relaxed);
            let obs = Observation::new(frame, Self::dbm(pkt.rx_cntl.rssi));
            if FRAMES.try_send(obs).is_err() {
                DROPPED.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// esp-radio fills the RSSI without sign extension (167..=211 for -89..=-45
    /// dBm); the low byte as `i8` fixes that, idempotently.
    fn dbm(raw: i32) -> i32 {
        let [low, ..] = raw.to_le_bytes();
        i32::from(i8::from_le_bytes([low]))
    }
}
