//! USB CDC-ACM over the S2's OTG peripheral. The S2 has no USB-Serial-JTAG, so
//! without this the devboard's own USB-C goes silent once the app boots. This
//! gives the board a `/dev/cu.usbmodem*` debug channel beside the UART product
//! channel. D+/D- are GPIO20/GPIO19, enforced by the sealed `UsbDp`/`UsbDm`.

use embassy_time::{Duration, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, Sender, State};
use embassy_usb::driver::EndpointError;
use embassy_usb::{Builder, Config as DeviceConfig, UsbDevice};
use esp_hal::otg_fs::asynch::{Config as OtgConfig, Driver};
use esp_hal::otg_fs::{Usb, UsbDm, UsbDp};
use esp_hal::peripherals::USB0;
use static_cell::StaticCell;

pub type Device = UsbDevice<'static, Driver<'static>>;

// The driver borrows every one of these for `'static`, so they cannot live on
// the stack of a function that returns.
static EP_OUT: StaticCell<[u8; 256]> = StaticCell::new();
static CONFIG_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static BOS_DESC: StaticCell<[u8; 256]> = StaticCell::new();
static MSOS_DESC: StaticCell<[u8; 128]> = StaticCell::new();
static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
static CDC_STATE: StaticCell<State<'static>> = StaticCell::new();

/// The write half of the CDC-ACM serial port.
pub struct Cdc(Sender<'static, Driver<'static>>);

impl Cdc {
    /// Espressif's vendor ID. The product ID is deliberately not the ROM
    /// bootloader's 0x0002, so `scripts/ports.sh` can tell firmware from download mode.
    const VID: u16 = 0x303A;
    const PID: u16 = 0x4001;

    /// Advertised product string; `ports.sh` matches on it.
    pub const PRODUCT: &str = "Spectra";

    /// Full-speed bulk endpoints are 64 bytes, so longer writes are chunked.
    const MAX_PACKET: u16 = 64;

    /// Budget for one write, so an enumerated-but-unread port cannot wedge the writer.
    const WRITE_TIMEOUT: Duration = Duration::from_millis(50);

    /// Bring up the OTG peripheral as a CDC-ACM device. The device must be
    /// driven by [`Cdc::run`]; the read half is dropped, since nothing comes from the host.
    pub fn new(usb0: USB0<'static>, dp: impl UsbDp + 'static, dm: impl UsbDm + 'static) -> (Device, Self) {
        let usb = Usb::new(usb0, dp, dm);

        // Bus-powered: without VBUS the chip is off too, and no sense pin is wired.
        let mut otg = OtgConfig::default();
        otg.vbus_detection = false;

        let driver = Driver::new(usb, EP_OUT.init([0; 256]), otg);

        let mut cfg = DeviceConfig::new(Self::VID, Self::PID);
        cfg.manufacturer = Some("Spectra");
        cfg.product = Some(Self::PRODUCT);
        cfg.serial_number = Some("Spectra0001");
        cfg.max_power = 100;
        cfg.max_packet_size_0 = 64;
        // CDC-ACM spans two interfaces; without the IAD triple macOS binds only
        // the first and the device enumerates with no /dev node.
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

        let class = CdcAcmClass::new(&mut builder, CDC_STATE.init(State::new()), Self::MAX_PACKET);
        let (tx, _rx) = class.split();

        (builder.build(), Self(tx))
    }

    /// One bounded write: whether the host is keeping up, which decides whether
    /// the next write is worth attempting.
    pub async fn try_write(&mut self, bytes: &[u8]) -> bool {
        matches!(with_timeout(Self::WRITE_TIMEOUT, self.write_all(bytes)).await, Ok(Ok(())))
    }

    /// Write `data` across as many packets as it takes, ending an exact multiple
    /// of the packet size with a zero-length packet so the host sees the end.
    async fn write_all(&mut self, data: &[u8]) -> Result<(), EndpointError> {
        let Self(tx) = self;
        let max = usize::from(tx.max_packet_size());
        for chunk in data.chunks(max) {
            tx.write_packet(chunk).await?;
        }
        if !data.is_empty() && data.len().is_multiple_of(max) {
            tx.write_packet(&[]).await?;
        }
        Ok(())
    }
}
