//! Layer 5: seeing the spectrum.
//!
//! A waterfall is one FFT per row, rendered as colour, stacked over time. There
//! is nothing more to it — which is exactly why building one is the fastest way
//! to make "sample rate *is* bandwidth" stop being an abstract claim. Tune to a
//! frequency, watch a 2 MHz-wide slice of the radio spectrum scroll past, and
//! the relationship becomes obvious.
//!
//! Renders to the terminal with xterm-256 colour so it needs no GUI toolkit.

/// Dark blue → cyan → green → yellow → red → white, as xterm-256 indices.
const PALETTE: [u8; 20] = [
    16, 17, 18, 19, 20, 21, 26, 31, 37, 42, 47, 82, 154, 190, 226, 220, 208, 202, 196, 231,
];

pub struct Waterfall {
    width: usize,
    color: bool,
    /// dB values at or below this render as background.
    floor: f32,
    /// dB values at or above this render as the top of the palette.
    ceiling: f32,
}

impl Waterfall {
    pub fn new(width: usize, color: bool) -> Self {
        Self {
            width: width.max(16),
            color,
            floor: -90.0,
            ceiling: -20.0,
        }
    }

    /// Adapt the colour range to what is actually present.
    ///
    /// Without this every row is either black or saturated, because absolute dB
    /// levels depend entirely on gain settings that vary by orders of magnitude
    /// between devices. Tracking percentiles per row makes the display
    /// self-calibrating.
    pub fn autoscale(&mut self, bins: &[f32]) {
        let mut sorted: Vec<f32> = bins.iter().copied().filter(|v| v.is_finite()).collect();
        if sorted.is_empty() {
            return;
        }
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];
        // 20th percentile is a good proxy for the noise floor; 99.5th keeps a
        // single strong carrier from flattening everything else.
        let lo = pct(0.20);
        let hi = pct(0.995).max(lo + 6.0);
        // Smooth so the display does not flicker between rows.
        self.floor = self.floor * 0.8 + lo * 0.2;
        self.ceiling = self.ceiling * 0.8 + hi * 0.2;
    }

    /// Render one FFT result as a single terminal line.
    ///
    /// Bins are reduced to the display width by taking the **maximum** of each
    /// group, not the mean: a narrow carrier occupying one bin out of thirty
    /// must stay visible rather than being averaged into the noise.
    pub fn render_row(&self, bins: &[f32]) -> String {
        if bins.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(self.width * 12);
        let span = (self.ceiling - self.floor).max(1e-6);

        for x in 0..self.width {
            let start = x * bins.len() / self.width;
            let end = (((x + 1) * bins.len()) / self.width)
                .max(start + 1)
                .min(bins.len());
            let peak = bins[start..end].iter().copied().fold(f32::MIN, f32::max);

            let t = ((peak - self.floor) / span).clamp(0.0, 1.0);
            if self.color {
                let idx = PALETTE[(t * (PALETTE.len() - 1) as f32).round() as usize];
                out.push_str(&format!("\x1b[38;5;{idx}m\u{2588}"));
            } else {
                const RAMP: &[u8] = b" .:-=+*#%@";
                let c = RAMP[(t * (RAMP.len() - 1) as f32).round() as usize];
                out.push(c as char);
            }
        }
        if self.color {
            out.push_str("\x1b[0m");
        }
        out
    }

    /// A frequency ruler for the bottom of the display.
    pub fn axis(&self, sample_rate: f64, center_freq: f64) -> String {
        let lo = (center_freq - sample_rate / 2.0) / 1e6;
        let mid = center_freq / 1e6;
        let hi = (center_freq + sample_rate / 2.0) / 1e6;
        let left = format!("{lo:.3}");
        let center = format!("{mid:.3} MHz");
        let right = format!("{hi:.3}");
        let pad = self
            .width
            .saturating_sub(left.len() + center.len() + right.len());
        format!(
            "{left}{}{center}{}{right}",
            " ".repeat(pad / 2),
            " ".repeat(pad - pad / 2)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_is_exactly_display_width() {
        let wf = Waterfall::new(64, false);
        let bins: Vec<f32> = (0..1024).map(|i| -90.0 + (i % 50) as f32).collect();
        assert_eq!(wf.render_row(&bins).chars().count(), 64);
    }

    /// Peak-hold reduction, not averaging: a single hot bin must survive.
    #[test]
    fn narrow_carrier_survives_reduction() {
        let mut bins = vec![-90.0f32; 1024];
        bins[500] = -10.0;
        let mut wf = Waterfall::new(32, false);
        wf.autoscale(&bins);
        let row = wf.render_row(&bins);
        assert!(
            row.chars().any(|c| c != ' ' && c != '.'),
            "carrier vanished: {row:?}"
        );
    }

    #[test]
    fn handles_empty_and_flat_input() {
        let mut wf = Waterfall::new(32, false);
        assert_eq!(wf.render_row(&[]), "");
        wf.autoscale(&[]);
        wf.autoscale(&[-50.0; 16]);
        assert_eq!(wf.render_row(&[-50.0; 16]).chars().count(), 32);
    }

    #[test]
    fn axis_spans_the_sample_rate() {
        let wf = Waterfall::new(60, false);
        let a = wf.axis(2e6, 1.09e9);
        assert!(a.contains("1089.000"), "{a}");
        assert!(a.contains("1090.000 MHz"), "{a}");
        assert!(a.contains("1091.000"), "{a}");
    }
}
