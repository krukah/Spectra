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
        let above = usize::try_from((rssi - Self::FLOOR).max(0))
            .unwrap_or(0)
            .min(Self::SPAN);
        let filled = ((2 * above * width + Self::SPAN) / (2 * Self::SPAN)).min(width);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_bar_is_bounded_and_ordered() {
        assert_eq!(Signal::from(-30).bar(10).chars().count(), 10);
        assert_eq!(Signal::from(-200).bar(10).chars().count(), 10);
        assert_eq!(Signal::from(0).bar(10).chars().count(), 10);
        let strong = Signal::from(-35).bar(10).matches('█').count();
        let weak = Signal::from(-90).bar(10).matches('█').count();
        assert!(strong > weak, "stronger signal must fill more: {strong} vs {weak}");
    }

    #[test]
    fn colour_steps_down_with_strength() {
        assert_eq!(Signal::from(-40).color(), Color::Green);
        assert_eq!(Signal::from(-60).color(), Color::Yellow);
        assert_eq!(Signal::from(-80).color(), Color::LightRed);
        assert_eq!(Signal::from(-90).color(), Color::DarkGray);
    }
}
