#![no_std]
#![no_main]

mod dot11;
mod protocol;
mod sniffer;

use embassy_executor::Spawner;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart};

use sniffer::FRAMES;

// ═══════════════════════════════════════════════════════════════════════════
//  ⚠  INIT BOILERPLATE — RECONCILE WITH `esp-generate` OUTPUT
//
//  The esp-rs bring-up sequence changes across versions. Generate a skeleton
//  for YOUR resolved versions (see README) and align the block marked below
//  with the generated `main.rs`. Everything OUTSIDE that block — the sniffer
//  wiring, the UART writer task, the parser, the protocol — is stable and is
//  the part `flips` actually contributes.
//
//  Shown here: the esp-hal 1.0 + esp-radio 0.16 + esp-rtos flavour.
//  On esp-wifi 0.13/0.14 the radio init is instead:
//      let init = esp_wifi::init(timg.timer0, Rng::new(p.RNG), p.RADIO_CLK)?;
//      let (mut ctrl, ifaces) = esp_wifi::wifi::new(&init, p.WIFI, cfg)?;
// ═══════════════════════════════════════════════════════════════════════════

#[esp_hal_embassy::main]
async fn main(spawner: Spawner) {
    let peripherals = esp_hal::init(esp_hal::Config::default());

    // Async executor timer.
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_hal_embassy::init(timg0.timer0);

    // ── reconcile-with-esp-generate: radio bring-up ─────────────────────────
    let timg1 = TimerGroup::new(peripherals.TIMG1);
    esp_rtos::start(timg1.timer0); // preemptive scheduler required by the radio
    let radio = esp_radio::init().expect("radio init");
    let (_controller, interfaces) =
        esp_radio::wifi::new(&radio, peripherals.WIFI, Default::default()).expect("wifi new");
    let mut sniffer = interfaces.sniffer;
    // ────────────────────────────────────────────────────────────────────────

    // SMOKE TEST FIRST: before trusting the UART path, confirm the callback
    // actually fires. Temporarily add a counter/`esp_println` inside
    // `sniffer::on_packet` and watch the USB-serial log. Promiscuous mode has a
    // history of being a no-op at runtime (see README) — prove it works here
    // before building anything on top of it.
    sniffer::start(&mut sniffer).expect("enable promiscuous");

    // ── UART to the Flipper over the GPIO header ────────────────────────────
    // Flipper side: pin 13 = TX, pin 14 = RX, common GND, 115200 8N1.
    // The ESP32-S2 GPIOs below must match how the *devboard* routes its UART to
    // the header — CONFIRM against the Wi-Fi Devboard schematic (README).
    let uart = Uart::new(
        peripherals.UART1,
        UartConfig::default().with_baudrate(115_200),
    )
    .expect("uart")
    .with_tx(peripherals.GPIO17) // ⚠ confirm devboard TX pin
    .with_rx(peripherals.GPIO18) // ⚠ confirm devboard RX pin
    .into_async();

    spawner.spawn(uart_writer(uart)).ok();

    // OPTIONAL — channel hopping. A sniffer on one channel only hears that
    // channel. To sweep, rotate 1..=13 on a timer via the controller's
    // set-channel API (confirm the exact call for your version). Fixed channel
    // is correct for the first smoke test.
}

/// Drains parsed observations and writes one ASCII record per frame to the
/// Flipper. This half is version-stable.
#[embassy_executor::task]
async fn uart_writer(mut uart: Uart<'static, esp_hal::Async>) {
    let mut line = [0u8; protocol::MAX_RECORD_LEN];
    loop {
        let obs = FRAMES.receive().await;
        if let Some(n) = protocol::format_record(&mut line, &obs.frame, obs.rssi) {
            let _ = uart.write_async(&line[..n]).await;
        }
    }
}

// Panic handler comes from `esp-backtrace` (add it in Cargo.toml):
//   use esp_backtrace as _;
