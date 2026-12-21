use crate::dot11::MgmtFrame;

/// One captured management frame plus its measured signal strength.
#[derive(Clone, Copy)]
pub struct Observation {
    frame: MgmtFrame,
    rssi: i32,
}

impl Observation {
    pub fn new(frame: MgmtFrame, rssi: i32) -> Self {
        Self { frame, rssi }
    }

    pub fn frame(&self) -> &MgmtFrame {
        &self.frame
    }

    /// Signal strength in dBm.
    pub fn rssi(&self) -> i32 {
        self.rssi
    }
}
