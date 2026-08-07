#![no_std]
#![no_main]

mod dot11;
mod protocol;
mod sniffer;
mod usb;

use core::sync::atomic::Ordering;

use embassy_executor::Spawner;
use embassy_time::{Duration, Instant, with_timeout};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart};

use sniffer::{DROPPED, FRAMES, MGMT_PARSED, PACKETS_SEEN};

/// How long the writer waits for a frame before emitting a status line. Also
/// the cadence at which a disconnected USB host is re-probed.
const STATUS_EVERY: Duration = Duration::from_secs(2);

/// Budget for a single USB write. Without this, an enumerated-but-unread port
/// would wedge the writer and take the UART path down with it.
const USB_WRITE_TIMEOUT: Duration = Duration::from_millis(50);

extern crate alloc;

// Required by the esp-idf bootloader that ships on the devboard.
esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    // esp-radio allocates internally, so the heap must exist before radio init.
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 139264);

    // esp-rtos supplies both the preemptive scheduler the radio requires and the
    // embassy time driver, so there is no separate esp-hal-embassy init.
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_int =
        esp_hal::interrupt::software::SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    let (_controller, interfaces) =
        esp_radio::wifi::new(peripherals.WIFI, Default::default()).expect("wifi new");
    let mut sniffer = interfaces.sniffer;

    // SMOKE TEST FIRST: before trusting the UART path, confirm the callback
    // actually fires. Temporarily add a counter/`esp_println` inside
    // `sniffer::on_packet` and watch the USB-serial log. Promiscuous mode has a
    // history of being a no-op at runtime (see README) — prove it works here
    // before building anything on top of it.
    sniffer::start(&mut sniffer).expect("enable promiscuous");

    // ── UART to the Flipper over the GPIO header ────────────────────────────
    // Flipper side: pin 13 = TX (USART1_TX), pin 14 = RX (USART1_RX), common
    // GND, 115200 8N1.
    // Devboard side (official pinout, cdn.flipper.net/Flipper_Zero_wifi_devboard
    // _pinout_updated.png + board silkscreen): header pin 13 = RXD0 = GPIO44,
    // header pin 14 = TXD0 = GPIO43. That is the ESP32-S2's UART0 pin pair.
    //
    // NOTE: GPIO43/44 are also the ROM bootloader console, so the Flipper will
    // see the ESP boot log at reset. Keep esp-println off these pins (or off
    // entirely) so it can't interleave with the record stream.
    let uart = Uart::new(
        peripherals.UART1,
        UartConfig::default().with_baudrate(115_200),
    )
    .expect("uart")
    .with_tx(peripherals.GPIO43) // TXD0 → Flipper pin 14 (Flipper RX)
    .with_rx(peripherals.GPIO44) // RXD0 ← Flipper pin 13 (Flipper TX)
    .into_async();

    // ── USB CDC — the board's own serial port ───────────────────────────────
    // D+/D- are GPIO20/GPIO19, fixed by silicon. This is what makes the board
    // readable from a plain Mac with no Flipper and no USB-TTL adapter; see
    // usb.rs for why it is worth the peripheral.
    let (usb_device, usb_tx) = usb::init(peripherals.USB0, peripherals.GPIO20, peripherals.GPIO19);
    spawner.spawn(usb::run(usb_device).expect("task pool"));

    spawner.spawn(writer(uart, usb_tx).expect("task pool"));

    // OPTIONAL — channel hopping. A sniffer on one channel only hears that
    // channel. To sweep, rotate 1..=13 on a timer via the controller's
    // set-channel API. Fixed channel is correct for the first smoke test.
    core::future::pending().await
}

/// Sole consumer of `FRAMES`. Writes one ASCII record per frame to the Flipper
/// over UART and mirrors it to USB CDC; when no frame arrives for `STATUS_EVERY`
/// it emits a diagnostic status line on USB instead.
///
/// One task rather than two because `FRAMES` is a single-consumer queue — two
/// readers would each take a *share* of the records rather than both seeing all
/// of them.
///
/// UART deliberately carries records only. Status lines would corrupt the
/// Flipper's line parser, so they are USB-exclusive.
#[embassy_executor::task]
async fn writer(mut uart: Uart<'static, esp_hal::Async>, mut usb_tx: usb::CdcSender) {
    let mut line = [0u8; protocol::MAX_RECORD_LEN];
    let mut status = [0u8; protocol::MAX_STATUS_LEN];
    let started = Instant::now();
    let mut sent: u32 = 0;

    // Tracked rather than assumed: writing to a host that never opened the port
    // costs USB_WRITE_TIMEOUT every single record, which during a beacon storm
    // would starve the UART. So we probe on a timer and only pay the cost when
    // the port is actually being read.
    let mut usb_up = false;
    let mut last_probe = Instant::now();
    let mut last_status = Instant::now();

    loop {
        // The timeout only fires when the air is quiet. In a busy environment
        // frames arrive continuously and this never elapses, so the status line
        // must also be driven by elapsed time below — otherwise the counters go
        // invisible exactly when the board is working hardest. Measured: 1372
        // records in 8s with zero idle gaps.
        if let Ok(obs) = with_timeout(STATUS_EVERY, FRAMES.receive()).await {
            if let Some(n) = protocol::format_record(&mut line, &obs.frame, obs.rssi) {
                let _ = uart.write_async(&line[..n]).await;
                sent = sent.wrapping_add(1);

                let probe_due = !usb_up && last_probe.elapsed() >= STATUS_EVERY;
                if usb_up || probe_due {
                    if probe_due {
                        last_probe = Instant::now();
                    }
                    usb_up = try_usb(&mut usb_tx, &line[..n]).await;
                }
            }
        }

        if last_status.elapsed() >= STATUS_EVERY {
            last_status = Instant::now();
            let n = protocol::format_status(
                &mut status,
                started.elapsed().as_secs() as u32,
                PACKETS_SEEN.load(Ordering::Relaxed),
                MGMT_PARSED.load(Ordering::Relaxed),
                DROPPED.load(Ordering::Relaxed),
                sent,
            );
            if let Some(n) = n {
                usb_up = try_usb(&mut usb_tx, &status[..n]).await;
                last_probe = Instant::now();
            }
        }
    }
}

/// Attempt one bounded USB write. Returns whether the host is keeping up, which
/// the caller uses to decide whether the next write is worth attempting.
async fn try_usb(tx: &mut usb::CdcSender, bytes: &[u8]) -> bool {
    matches!(
        with_timeout(USB_WRITE_TIMEOUT, usb::write_all(tx, bytes)).await,
        Ok(Ok(()))
    )
}
