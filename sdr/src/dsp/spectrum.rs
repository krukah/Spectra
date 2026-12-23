use std::sync::Arc;

use rustfft::{Fft, FftPlanner};

use crate::Iq;

/// Floor applied before `log10`, so silence is a large negative dB rather than `-inf`.
const FLOOR: f32 = 1e-12;

/// Reusable FFT and Hann window, planned once: planning costs far more than running.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    window_gain: f32,
    buf: Vec<Iq>,
    size: usize,
}

impl Spectrum {
    /// A Hann-windowed FFT of `size` points; without the window an off-bin tone
    /// leaks across the whole spectrum.
    pub fn new(size: usize) -> Self {
        assert!(size >= 8 && size.is_power_of_two(), "FFT size must be a power of two >= 8");
        let window = (0..size)
            .map(|n| {
                let x = 2.0 * std::f32::consts::PI * n as f32 / (size - 1) as f32;
                0.5 * (1.0 - x.cos())
            })
            .collect::<Vec<f32>>();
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

    /// Power in dB into `out`, FFT-shifted so index 0 is the lowest frequency and
    /// the centre is DC. Short input is zero-padded; long input is truncated.
    pub fn power_db(&mut self, input: &[Iq], out: &mut Vec<f32>) {
        let Self {
            fft,
            window,
            window_gain,
            buf,
            size,
        } = self;
        let size = *size;
        let n = input.len().min(size);
        for ((slot, &sample), &w) in buf.iter_mut().zip(input).zip(window.iter()) {
            *slot = sample * w;
        }
        for slot in buf.iter_mut().take(size).skip(n) {
            *slot = Iq::default();
        }
        fft.process(buf);
        let norm = 1.0 / (size as f32 * *window_gain);
        let half = size / 2;
        out.clear();
        out.reserve(size);
        // Second half first: that is the fftshift.
        for i in 0..size {
            let src = if i < half { i + half } else { i - half };
            let mag = buf[src].norm() * norm;
            out.push(20.0 * mag.max(FLOOR).log10());
        }
    }

    /// Frequency in Hz of shifted bin `index`.
    pub fn bin_freq(&self, index: usize, sample_rate: f64, center_freq: f64) -> f64 {
        let offset = index as f64 - (self.size() as f64 / 2.0);
        center_freq + offset * sample_rate / self.size() as f64
    }
}
