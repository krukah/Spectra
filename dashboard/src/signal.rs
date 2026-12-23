use ratatui::style::Color;

/// Signal strength in dBm: about -30 is next to the antenna, -95 the noise floor.
#[derive(Debug, Clone, Copy)]
pub struct Signal(i32);

impl From<i32> for Signal {
    fn from(rssi: i32) -> Self {
        Self(rssi)
    }
}

impl Signal {
    const FLOOR: i32 = -95;
    const SPAN: usize = 65;

    /// A `width`-cell bar, filled in proportion to where the signal sits above the floor.
    pub fn bar(self, width: usize) -> String {
        let Self(rssi) = self;
        let t = ((rssi - Self::FLOOR) as f32 / Self::SPAN as f32).clamp(0.0, 1.0);
        let filled = ((t * width as f32).round() as usize).min(width);
        "█".repeat(filled) + &"░".repeat(width - filled)
    }

    pub fn color(self) -> Color {
        match self.0 {
            -55.. => Color::Green,
            -70.. => Color::Yellow,
            -85.. => Color::LightRed,
            _ => Color::DarkGray,
        }
    }
}
