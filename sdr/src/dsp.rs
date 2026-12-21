//! Layer 2: the handful of DSP primitives everything else is built from.
//!
//! Two operations carry almost all the weight in this crate:
//!
//! - **Magnitude** (`|z|`) throws away phase and leaves envelope. That is
//!   sufficient for any amplitude-modulated scheme, ADS-B included — which is
//!   why its decoder needs no carrier recovery and no equaliser.
//! - **FFT** turns a block of time-domain samples into power per frequency bin.
//!   Stack the results over time and you have a waterfall.

use std::sync::Arc;

use rustfft::{Fft, FftPlanner};

use crate::Iq;

/// Floor applied before `log10` so silence becomes a large negative dB value
/// rather than `-inf`, which would poison the autoscaling in the renderer.
const FLOOR: f32 = 1e-12;

/// Envelope of each sample. Allocation-free into a caller-provided buffer,
/// because the ADS-B decoder calls this on every block at 2 Msps.
pub fn magnitude(input: &[Iq], out: &mut Vec<f32>) {
    out.clear();
    out.extend(input.iter().map(|s| s.norm()));
}

/// Reusable FFT + window, sized once.
///
/// Held across calls because planning an FFT and building a window are far more
/// expensive than running one, and a waterfall runs thousands.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Coherent gain of the window, used to undo the amplitude it removes.
    window_gain: f32,
    buf: Vec<Iq>,
    size: usize,
}

impl Spectrum {
    pub fn new(size: usize) -> Self {
        assert!(
            size >= 8 && size.is_power_of_two(),
            "FFT size must be a power of two >= 8"
        );

        // Hann. Without a window, a tone that does not land exactly on a bin
        // centre smears across the whole spectrum (spectral leakage) and the
        // waterfall turns into mush.
        let window: Vec<f32> = (0..size)
            .map(|n| {
                let x = 2.0 * std::f32::consts::PI * n as f32 / (size - 1) as f32;
                0.5 * (1.0 - x.cos())
            })
            .collect();
        let window_gain = window.iter().sum::<f32>() / size as f32;

        Self {
            fft: FftPlanner::new().plan_fft_forward(size),
            window,
            window_gain,
            buf: vec![Iq::default(); size],
            size,
        }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Power spectrum in dB, written into `out`, **FFT-shifted** so that index
    /// 0 is the lowest frequency and the centre index is DC (the tuned
    /// frequency). Unshifted output has DC at index 0 and negative frequencies
    /// in the upper half, which reads backwards on a display.
    ///
    /// `input` shorter than the FFT size is zero-padded; longer is truncated.
    pub fn power_db(&mut self, input: &[Iq], out: &mut Vec<f32>) {
        let n = input.len().min(self.size);
        // zip stops at the shorter of the three, which is exactly `n`.
        for ((slot, &sample), &w) in self.buf.iter_mut().zip(input).zip(&self.window) {
            *slot = sample * w;
        }
        for slot in self.buf.iter_mut().take(self.size).skip(n) {
            *slot = Iq::default();
        }

        self.fft.process(&mut self.buf);

        let norm = 1.0 / (self.size as f32 * self.window_gain);
        let half = self.size / 2;
        out.clear();
        out.reserve(self.size);
        // Second half first: that is the fftshift.
        for i in 0..self.size {
            let src = if i < half { i + half } else { i - half };
            let mag = self.buf[src].norm() * norm;
            out.push(20.0 * mag.max(FLOOR).log10());
        }
    }
}

/// Frequency in Hz represented by shifted bin `index`.
pub fn bin_freq(index: usize, size: usize, sample_rate: f64, center_freq: f64) -> f64 {
    let offset = index as f64 - (size as f64 / 2.0);
    center_freq + offset * sample_rate / size as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn magnitude_discards_phase() {
        let mut out = Vec::new();
        magnitude(
            &[Iq::new(3.0, 4.0), Iq::new(-3.0, -4.0), Iq::new(0.0, 0.0)],
            &mut out,
        );
        assert_eq!(out, vec![5.0, 5.0, 0.0]);
    }

    /// A complex tone at a known offset must land in exactly the bin that
    /// `bin_freq` predicts. This pins down the fftshift, which is the single
    /// easiest thing to get backwards.
    #[test]
    fn tone_lands_in_the_predicted_bin() {
        let size = 1024;
        let rate = 2_000_000.0_f64;
        let center = 1_090_000_000.0_f64;
        let offset = 250_000.0_f64; // +250 kHz from centre

        let input: Vec<Iq> = (0..size)
            .map(|n| {
                let p = TAU * (offset / rate) as f32 * n as f32;
                Iq::new(p.cos(), p.sin())
            })
            .collect();

        let mut spec = Spectrum::new(size);
        let mut out = Vec::new();
        spec.power_db(&input, &mut out);
        assert_eq!(out.len(), size);

        let peak = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .map(|(i, _)| i)
            .unwrap();

        let got = bin_freq(peak, size, rate, center);
        assert!(
            (got - (center + offset)).abs() < rate / size as f64,
            "peak bin {peak} -> {got} Hz, expected {} Hz",
            center + offset
        );
    }

    #[test]
    fn silence_does_not_produce_infinities() {
        let mut spec = Spectrum::new(256);
        let mut out = Vec::new();
        spec.power_db(&vec![Iq::default(); 256], &mut out);
        assert!(out.iter().all(|v| v.is_finite()), "log10(0) leaked through");
    }
}
