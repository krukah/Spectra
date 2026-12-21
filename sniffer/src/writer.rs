use embassy_time::{Duration, Instant, with_timeout};
use esp_hal::Async;
use esp_hal::uart::Uart;

use crate::capture::Capture;
use crate::cdc::Cdc;
use crate::protocol::{Record, Status};

/// Sole consumer of the capture queue: one record per frame to the Flipper over
/// UART, mirrored to USB, plus a periodic status line on USB only (it would
/// corrupt the Flipper's line parser). One task, because the queue is
/// single-consumer: two readers would each see only a share of the records.
pub struct Writer {
    uart: Uart<'static, Async>,
    usb: Cdc,
    line: [u8; Record::MAX_LEN],
    status: [u8; Status::MAX_LEN],
    started: Instant,
    sent: u32,
    usb_up: bool,
    last_probe: Instant,
    last_status: Instant,
}

impl Writer {
    /// How long to wait for a frame before a status line; also the cadence at
    /// which a disconnected USB host is re-probed.
    const STATUS_EVERY: Duration = Duration::from_secs(2);

    pub fn new(uart: Uart<'static, Async>, usb: Cdc) -> Self {
        let now = Instant::now();
        Self {
            uart,
            usb,
            line: [0; Record::MAX_LEN],
            status: [0; Status::MAX_LEN],
            started: now,
            sent: 0,
            usb_up: false,
            last_probe: now,
            last_status: now,
        }
    }

    /// Status is driven by elapsed time, not only by the receive timeout: under
    /// steady traffic the timeout never fires, and the counters would vanish
    /// exactly when the board is busiest.
    pub async fn run(mut self) -> ! {
        loop {
            if let Ok(obs) = with_timeout(Self::STATUS_EVERY, Capture::receive()).await {
                self.record(Record::new(obs.frame(), obs.rssi())).await;
            }
            if self.last_status().elapsed() >= Self::STATUS_EVERY {
                self.report().await;
            }
        }
    }

    /// Writing to a host that never opened the port costs the USB timeout per
    /// record, so a down port is only re-probed every `STATUS_EVERY`.
    async fn record(&mut self, record: Record<'_>) {
        let Self {
            uart,
            usb,
            line,
            sent,
            usb_up,
            last_probe,
            ..
        } = self;
        let Some(n) = record.write(line) else { return };
        let _ = uart.write_async(&line[..n]).await;
        *sent = sent.wrapping_add(1);

        let probe_due = !*usb_up && last_probe.elapsed() >= Self::STATUS_EVERY;
        if *usb_up || probe_due {
            if probe_due {
                *last_probe = Instant::now();
            }
            *usb_up = usb.try_write(&line[..n]).await;
        }
    }

    async fn report(&mut self) {
        let Self {
            usb,
            status,
            started,
            sent,
            usb_up,
            last_probe,
            last_status,
            ..
        } = self;
        *last_status = Instant::now();
        let up_secs = started.elapsed().as_secs() as u32;
        if let Some(n) = Capture::status(up_secs, *sent).write(status) {
            *usb_up = usb.try_write(&status[..n]).await;
            *last_probe = Instant::now();
        }
    }

    fn last_status(&self) -> Instant {
        self.last_status
    }
}
