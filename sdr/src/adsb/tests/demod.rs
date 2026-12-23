use super::super::demod::*;
use super::super::{Frame, PREAMBLE_SAMPLES};
use crate::Iq;
use crate::adsb::ModeS;
use crate::source::Rng;

impl Demod {
    /// Modulate the demo frames between noise gaps, then demodulate them in
    /// awkward 97-sample blocks to exercise the carry path.
    fn round_trip(noise: f32, seed: u32) -> Vec<Frame> {
        let mut rng = Rng::new(seed);
        let mut samples = Vec::new();
        for _ in 0..64 {
            samples.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
        }
        for msg in Frame::demo_messages() {
            Self::modulate(&msg, &mut samples, &mut rng, noise);
            for _ in 0..128 {
                samples.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
            }
        }
        let mut demod = Self::new();
        let mut frames = Vec::new();
        for chunk in samples.chunks(97) {
            demod.push(chunk, &mut frames);
        }
        demod.finish(&mut frames);
        frames
    }
}

/// Modulate real frames, demodulate, and require the exact bytes back.
#[test]
fn modulate_demodulate_round_trip_is_exact() {
    let frames = Demod::round_trip(0.0, 1);
    let got: Vec<String> = frames.iter().map(|f| f.raw().hex()).collect();
    let want: Vec<String> = Frame::demo_messages().iter().map(|m| m.hex()).collect();
    assert_eq!(got, want);
}

#[test]
fn survives_moderate_noise() {
    let frames = Demod::round_trip(0.15, 7);
    assert_eq!(frames.len(), 3, "expected all frames through 0.15 noise");
    assert_eq!(frames[0].callsign(), Some("KLM1023"));
    assert_eq!(frames[1].altitude_ft(), Some(38000));
    // The matched pair must survive as a pair, or CPR has nothing downstream.
    assert_eq!(frames[1].cpr().map(|c| c.odd()), Some(false));
    assert_eq!(frames[2].cpr().map(|c| c.odd()), Some(true));
}

#[test]
fn pure_noise_yields_no_frames() {
    let mut rng = Rng::new(99);
    let samples: Vec<Iq> = (0..200_000).map(|_| Iq::new(rng.bipolar(), rng.bipolar())).collect();
    let mut demod = Demod::new();
    let mut frames = Vec::new();
    demod.push(&samples, &mut frames);
    demod.finish(&mut frames);
    assert!(frames.is_empty(), "CRC let {} noise frames through", frames.len());
    // The pre-filter is expected to fire on noise; the CRC is what stops it.
    assert!(demod.stats().candidates() > 0, "test is not exercising the CRC path");
    assert_eq!(demod.stats().frames(), 0);
}

#[test]
fn stats_add_up() {
    let mut rng = Rng::new(3);
    let mut samples = Vec::new();
    Demod::modulate(&Frame::demo_messages()[0], &mut samples, &mut rng, 0.0);
    samples.extend(std::iter::repeat_n(Iq::default(), MAX_FRAME_SAMPLES));
    let mut demod = Demod::new();
    let mut frames = Vec::new();
    demod.push(&samples, &mut frames);
    demod.finish(&mut frames);
    let stats = demod.stats();
    assert_eq!(stats.samples(), samples.len() as u64);
    assert_eq!(stats.frames(), 1);
    assert_eq!(stats.candidates(), stats.frames() + stats.crc_rejects());
}

#[test]
fn preamble_rejects_flat_input() {
    assert!(!Demod::preamble_matches(&[1.0; PREAMBLE_SAMPLES]));
    assert!(!Demod::preamble_matches(&[0.0; PREAMBLE_SAMPLES]));
    assert!(!Demod::preamble_matches(&[1.0; 4]));
}
