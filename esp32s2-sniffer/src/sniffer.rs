//! Promiscuous-mode capture glue.
//!
//! HARD CONSTRAINT that shapes this whole file: `Sniffer::set_receive_cb` takes
//! a bare `fn(PromiscuousPkt)` — a function *pointer*, not a closure. It cannot
//! capture the UART, a channel handle, or anything else. So the callback may
//! only touch `static`s.
//!
//! The callback also runs in the Wi-Fi driver's context (interrupt-ish), so it
//! must not block, allocate, or panic. Design:
//!
//!   sniffer cb (sync)  ──parse──▶  static Channel  ──await──▶  UART task (async)
//!
//! We parse the frame in the callback (cheap for management frames), push a
//! small `Copy` `Observation` into a bounded `static` channel with `try_send`
//! (drops on overflow rather than stalling the radio), and let an async task on
//! the main executor drain it and drive the UART.
//!
//! NOTE ON CRATE NAME: paths below use `esp_radio::` (the crate formerly known
//! as `esp-wifi`, renamed at ~0.15/0.16). If you pin `esp-wifi` 0.13/0.14
//! instead, change these three paths to `esp_wifi::wifi::…` — the *types and
//! method signatures are identical*, only the crate name moved.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;

use crate::dot11::{self, MgmtFrame};

/// One captured management frame plus its measured signal strength.
#[derive(Clone, Copy)]
pub struct Observation {
    pub frame: MgmtFrame,
    pub rssi: i32,
}

/// Bounded queue from the (sync, interrupt-context) sniffer callback to the
/// async UART writer. Bounded so a beacon storm can't grow memory without
/// limit; overflow drops the newest frame, which is fine for a live monitor.
pub static FRAMES: Channel<CriticalSectionRawMutex, Observation, 64> = Channel::new();

/// The receive callback. Bare `fn` — no captures allowed, statics only.
pub fn on_packet(pkt: esp_radio::wifi::sniffer::PromiscuousPkt<'_>) {
    // `pkt.data` is the raw 802.11 frame; `pkt.rx_cntl` carries signal info.
    if let Some(frame) = dot11::parse_mgmt(pkt.data) {
        let obs = Observation {
            frame,
            // `rssi` field on RxControlInfo — confirm the exact name against the
            // RxControlInfo docs for your version if this line doesn't compile.
            rssi: pkt.rx_cntl.rssi,
        };
        // Non-blocking: if the consumer is behind, drop rather than stall the
        // Wi-Fi driver. Never `.await`, never panic in here.
        let _ = FRAMES.try_send(obs);
    }
}

/// Enable promiscuous mode and register the callback on an owned `Sniffer`
/// (obtained from `esp_radio::wifi::new(...)` -> `interfaces.sniffer`).
pub fn start(sniffer: &mut esp_radio::wifi::sniffer::Sniffer<'_>) -> Result<(), esp_radio::wifi::WifiError> {
    sniffer.set_receive_cb(on_packet);
    sniffer.set_promiscuous_mode(true)?;
    Ok(())
}
