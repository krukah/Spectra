//! USB CDC-ACM over the ESP32-S2's native USB OTG peripheral.
//!
//! WHY THIS EXISTS: the S2 has no USB-Serial-JTAG peripheral, so `esp-println`
//! falls back to UART0 and the devboard's own USB-C goes silent the instant the
//! app boots. That made a working sniffer and a dead one look identical from the
//! host — the exact ambiguity the smoke test in `main` is supposed to resolve.
//! Reading anything at all otherwise costs you a Flipper on the GPIO header
//! (which wants a microSD for its USB-UART Bridge) or a USB-TTL dongle on pins
//! 13/14. This module gives the board a `/dev/cu.usbmodem*` of its own instead,
//! over the cable that is already plugged in.
//!
//! D+ is GPIO20 and D- is GPIO19 on the S2 — fixed by silicon. Those are
//! enforced by the sealed `UsbDp`/`UsbDm` traits, so a wrong pin is a compile
//! error rather than a dead port.
//!
//! Note this is *in addition to* the UART path, not a replacement: UART stays
//! the product channel to the Flipper and remains protocol-clean, while USB is
//! the debug channel and also carries diagnostics.

use embassy_usb::class::cdc_acm::{CdcAcmClass, Sender, State};
use embassy_usb::driver::EndpointError;
use embassy_usb::{Builder, Config as DeviceConfig, UsbDevice};
use esp_hal::otg_fs::Usb;
use esp_hal::otg_fs::asynch::{Config as OtgConfig, Driver};
use static_cell::StaticCell;

/// Espressif's vendor ID. The product ID is deliberately *not* the ROM
/// bootloader's 0x0002, so `scripts/whats-connected.sh` can tell running
/// firmware apart from a board sitting in download mode.
const VID: u16 = 0x303A;
const PID: u16 = 0x4001;

/// Advertised product string. `whats-connected.sh` matches on this.
pub const PRODUCT: &str = "flips-sniffer";

/// Full-speed bulk endpoints are 64 bytes; a record can exceed that, so writes
/// are chunked (see [`write_all`]).
const MAX_PACKET: u16 = 64;

pub type CdcSender = Sender<'static, Driver<'static>>;
pub type Device = UsbDevice<'static, Driver<'static>>;

// The driver borrows every one of these for `'static`, so they cannot live on
// the stack of a function that returns.
static EP_OUT: StaticCell<[u8; 256]> = StaticCell::new();
static CONFIG_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static BOS_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static MSOS_DESC: StaticCell<[u8; 128]> = StaticCell::new();
static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
static CDC_STATE: StaticCell<State<'static>> = StaticCell::new();

/// Bring up the OTG peripheral as a CDC-ACM serial device.
///
/// Returns the device (which must be driven by [`run`]) and the write half of
/// the serial class. The read half is dropped — nothing is expected *from* the
/// host, and holding it would only invite a stalled OUT endpoint.
pub fn init(
    usb0: esp_hal::peripherals::USB0<'static>,
    dp: impl esp_hal::otg_fs::UsbDp + 'static,
    dm: impl esp_hal::otg_fs::UsbDm + 'static,
) -> (Device, CdcSender) {
    let usb = Usb::new(usb0, dp, dm);

    let mut otg = OtgConfig::default();
    // The devboard is bus-powered: if VBUS is gone the chip is unpowered too, so
    // there is nothing to detect and no VBUS sense pin wired for it.
    otg.vbus_detection = false;

    let driver = Driver::new(usb, EP_OUT.init([0; 256]), otg);

    let mut cfg = DeviceConfig::new(VID, PID);
    cfg.manufacturer = Some("flips");
    cfg.product = Some(PRODUCT);
    cfg.serial_number = Some("flips-0001");
    cfg.max_power = 100;
    cfg.max_packet_size_0 = 64;
    // CDC-ACM spans two interfaces (control + data). Without the IAD triple
    // macOS binds only the first one and you get an enumerated device with no
    // /dev node — which looks exactly like a firmware bug.
    cfg.device_class = 0xEF;
    cfg.device_sub_class = 0x02;
    cfg.device_protocol = 0x01;
    cfg.composite_with_iads = true;

    let mut builder = Builder::new(
        driver,
        cfg,
        CONFIG_DESC.init([0; 256]),
        BOS_DESC.init([0; 256]),
        MSOS_DESC.init([0; 128]),
        CONTROL_BUF.init([0; 64]),
    );

    let class = CdcAcmClass::new(&mut builder, CDC_STATE.init(State::new()), MAX_PACKET);
    let (tx, _rx) = class.split();

    (builder.build(), tx)
}

/// Drives enumeration and control transfers. Must run for the port to exist.
#[embassy_executor::task]
pub async fn run(mut device: Device) {
    device.run().await;
}

/// Write `data` across as many packets as it takes.
///
/// `Sender::write_packet` sends exactly one packet and silently truncates
/// nothing — anything longer than the endpoint size must be split by hand.
pub async fn write_all(tx: &mut CdcSender, data: &[u8]) -> Result<(), EndpointError> {
    let max = tx.max_packet_size() as usize;
    for chunk in data.chunks(max) {
        tx.write_packet(chunk).await?;
    }
    // A transfer that happens to be an exact multiple of the packet size leaves
    // the host waiting for a short packet to mark the end. Terminate it.
    if !data.is_empty() && data.len() % max == 0 {
        tx.write_packet(&[]).await?;
    }
    Ok(())
}
