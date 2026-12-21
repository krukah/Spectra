use crate::cdc::Device;

/// Drives USB enumeration and control transfers; the port exists only while it runs.
// lint:allow(free-function) `#[embassy_executor::task]` only accepts a bare `async fn`
#[embassy_executor::task]
pub async fn run(mut device: Device) {
    device.run().await;
}
