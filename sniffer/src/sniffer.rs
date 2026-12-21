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

// The S2's Xtensa core has no native atomic read-modify-write, so `core`'s
// AtomicU32 offers load/store but not `fetch_add`. `portable-atomic` fills the
// gap by emulating RMW inside a critical section — correct here because the
// sections are a few instructions long and the callback already must not block.
use core::sync::atomic::Ordering;

use portable_atomic::AtomicU32;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;

use crate::dot11::{self, MgmtFrame};

/// Every packet the radio hands us, counted *before* any parsing.
///
/// This is the single most important number on the board. Promiscuous mode has
/// a history of being a silent no-op on this stack (see README): if this stays
/// at zero while APs are plainly beaconing around you, the callback is never
/// firing and nothing downstream can help. Non-zero proves the radio path works
/// and moves any remaining blame to the parser.
pub static PACKETS_SEEN: AtomicU32 = AtomicU32::new(0);

/// Packets that parsed as management frames. `PACKETS_SEEN > 0` with this stuck
/// at zero means the radio is fine and `dot11::parse_mgmt` is rejecting
/// everything — a parser bug, not a hardware or driver problem.
pub static MGMT_PARSED: AtomicU32 = AtomicU32::new(0);

/// Observations discarded because the writer could not keep up. Non-zero is not
/// fatal (a live monitor may drop), but sustained growth means the UART/USB side
/// is the bottleneck.
pub static DROPPED: AtomicU32 = AtomicU32::new(0);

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
    // Counted first and unconditionally: this is what distinguishes "the radio
    // never called us" from "we saw traffic but rejected it".
    PACKETS_SEEN.fetch_add(1, Ordering::Relaxed);

    // `pkt.data` is the raw 802.11 frame; `pkt.rx_cntl` carries signal info.
    if let Some(frame) = dot11::parse_mgmt(pkt.data) {
        MGMT_PARSED.fetch_add(1, Ordering::Relaxed);
        let obs = Observation {
            frame,
            // `RxControlInfo::rssi` is declared `i32` and documented as dBm, but
            // esp-radio fills it from a bitfield getter that does not
            // sign-extend, so it arrives as the raw unsigned byte: observed
            // 167..=211 on hardware, i.e. -89..=-45 dBm read as i8. Reinterpret.
            //
            // Idempotent if this is ever fixed upstream: a correctly-signed -82
            // round-trips through `as u8` (174) back to -82.
            rssi: (pkt.rx_cntl.rssi as u8) as i8 as i32,
        };
        // Non-blocking: if the consumer is behind, drop rather than stall the
        // Wi-Fi driver. Never `.await`, never panic in here.
        if FRAMES.try_send(obs).is_err() {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Enable promiscuous mode and register the callback on an owned `Sniffer`
/// (obtained from `esp_radio::wifi::new(...)` -> `interfaces.sniffer`).
pub fn start(
    sniffer: &mut esp_radio::wifi::sniffer::Sniffer<'_>,
) -> Result<(), esp_radio::wifi::WifiError> {
    sniffer.set_receive_cb(on_packet);
    sniffer.set_promiscuous_mode(true)?;
    Ok(())
}
