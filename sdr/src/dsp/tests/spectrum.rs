use super::super::spectrum::*;
use crate::Iq;
use std::f32::consts::TAU;

/// A tone at +250 kHz lands in the bin `bin_freq` predicts, pinning the fftshift.
#[test]
fn tone_lands_in_the_predicted_bin() {
    let size: u16 = 1024;
    let rate = 2_000_000.0_f64;
    let center = 1_090_000_000.0_f64;
    let offset = 250_000.0_f64;
    let cycles_per_sample = 0.125_f32;
    let input: Vec<Iq> = (0..size)
        .map(|n| {
            let p = TAU * cycles_per_sample * f32::from(n);
            Iq::new(p.cos(), p.sin())
        })
        .collect();
    let mut spec = Spectrum::new(usize::from(size));
    let mut out = Vec::new();
    spec.power_db(&input, &mut out);
    assert_eq!(out.len(), usize::from(size));
    let peak = out
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap();
    let got = spec.bin_freq(peak, rate, center);
    assert!(
        (got - (center + offset)).abs() < rate / f64::from(size),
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
