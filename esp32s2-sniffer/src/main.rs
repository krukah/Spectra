#![no_std]
#![no_main]

mod dot11;
mod protocol;
mod sniffer;

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart};

use sniffer::FRAMES;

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

    spawner.spawn(uart_writer(uart).expect("task pool"));

    // OPTIONAL — channel hopping. A sniffer on one channel only hears that
    // channel. To sweep, rotate 1..=13 on a timer via the controller's
    // set-channel API. Fixed channel is correct for the first smoke test.
    core::future::pending().await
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
