#![no_std]
#![no_main]

extern crate alloc;

mod app_desc;
mod capture;
mod cdc;
mod device_task;
mod dot11;
mod observation;
mod protocol;
mod writer;

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::interrupt::software::SoftwareInterruptControl;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart};
use esp_radio::wifi::ControllerConfig;

use capture::Capture;
use cdc::Cdc;
use writer::Writer;

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    // esp-radio allocates internally, so the heap must exist before radio init.
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 139_264);

    // esp-rtos is both the scheduler the radio requires and the embassy time driver.
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    let (_controller, interfaces) =
        esp_radio::wifi::new(peripherals.WIFI, ControllerConfig::default()).expect("wifi new");
    let mut sniffer = interfaces.sniffer;
    Capture::start(&mut sniffer).expect("enable promiscuous");

    // UART0's pins to the Flipper header, 115200 8N1; also the ROM boot console,
    // so keep esp-println off them. Pinout in sniffer/README.md.
    let uart = Uart::new(peripherals.UART1, UartConfig::default().with_baudrate(115_200))
        .expect("uart")
        .with_tx(peripherals.GPIO43)
        .with_rx(peripherals.GPIO44)
        .into_async();

    let (usb_device, usb) = Cdc::new(peripherals.USB0, peripherals.GPIO20, peripherals.GPIO19);
    spawner.spawn(device_task::run(usb_device).expect("task pool"));

    // A sniffer on one fixed channel hears only that channel; hopping would
    // rotate 1..=13 through the controller's set-channel API.
    Writer::new(uart, usb).run().await
}
