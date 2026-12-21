//! Turning `|IQ|` into frames, and back: [`Demod`] correlates the preamble and
//! slices pulse-position bits for the CRC to judge; [`Demod::modulate`] renders
//! a frame into samples, so the decoder tests end to end with no radio.

use super::{Frame, LONG_BITS, PREAMBLE_HIGH, PREAMBLE_LOW, PREAMBLE_SAMPLES, SAMPLES_PER_US, Stats};
use crate::Iq;
use crate::dsp::Envelope;
use crate::source::Rng;

/// How much brighter the preamble pulses must be than its gaps. A cheap,
/// permissive pre-filter; the CRC is the arbiter.
const PREAMBLE_RATIO: f32 = 3.0;

/// Longest thing we might read starting at a candidate position.
const MAX_FRAME_SAMPLES: usize = PREAMBLE_SAMPLES + LONG_BITS * SAMPLES_PER_US;

/// Streaming ADS-B demodulator. Feed it blocks of any size; it buffers across
/// boundaries so a frame straddling two reads is not lost.
#[derive(Debug, Default)]
pub struct Demod {
    mag: Vec<f32>,
    carry: Vec<f32>,
    stats: Stats,
}

impl Demod {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The counters so far.
    #[must_use]
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Consume a block of IQ, appending any validated frames to `out`.
    pub fn push(&mut self, iq: &[Iq], out: &mut Vec<Frame>) {
        let Self { mag, carry, stats } = self;
        stats.consume(iq.len());
        iq.magnitude(mag);
        carry.extend_from_slice(mag);
        let examined = self.scan(out);
        // Keep the unexamined tail so a frame spanning two blocks still decodes.
        self.carry_mut().drain(..examined);
    }

    /// Flush any remaining buffered samples. Call at end of stream.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        self.scan(out);
        self.carry_mut().clear();
    }

    /// Append `msg` to `out` as pulse-position samples with `noise` on both axes.
    /// Phase is constant (real axis) since the decoder discards it.
    pub fn modulate(msg: &[u8], out: &mut Vec<Iq>, rng: &mut Rng, noise: f32) {
        let push = |level: f32, out: &mut Vec<Iq>, rng: &mut Rng| {
            out.push(Iq::new(level + rng.bipolar() * noise, rng.bipolar() * noise));
        };
        for s in 0..PREAMBLE_SAMPLES {
            let level = if PREAMBLE_HIGH.contains(&s) { 1.0 } else { 0.0 };
            push(level, out, rng);
        }
        for k in 0..msg.len() * 8 {
            let set = msg[k / 8] & (0x80 >> (k % 8)) != 0;
            let (first, second) = if set { (1.0, 0.0) } else { (0.0, 1.0) };
            push(first, out, rng);
            push(second, out, rng);
        }
    }

    /// Decode every whole-frame window in the carry, returning how far it got.
    fn scan(&mut self, out: &mut Vec<Frame>) -> usize {
        let mut i = 0;
        while i + MAX_FRAME_SAMPLES <= self.carry().len() {
            if let Some(frame) = self.decode_at(i) {
                out.push(frame);
                // Overlapping detections of one transmission are duplicates.
                i += MAX_FRAME_SAMPLES;
            } else {
                i += 1;
            }
        }
        i
    }

    fn decode_at(&mut self, i: usize) -> Option<Frame> {
        if !Self::preamble_matches(&self.carry()[i..]) {
            return None;
        }
        let base = i + PREAMBLE_SAMPLES;
        let m = &self.carry();
        // Pulse position: energy in the first half-bit means 1, second means 0.
        let bit = |k: usize| -> bool { m[base + 2 * k] > m[base + 2 * k + 1] };

        // The leading 5 bits give the downlink format, and so the frame length.
        let df = (0..5).fold(0u8, |acc, k| (acc << 1) | u8::from(bit(k)));
        let nbits = Frame::bits_for(df);

        let mut bytes = vec![0u8; nbits / 8];
        for k in 0..nbits {
            if bit(k) {
                bytes[k / 8] |= 0x80 >> (k % 8);
            }
        }

        let frame = Frame::parse(&bytes);
        self.stats_mut().candidate(frame.is_some());
        frame
    }

    /// Does the window starting at `m[0]` look like the 8 µs Mode S preamble?
    fn preamble_matches(m: &[f32]) -> bool {
        if m.len() < PREAMBLE_SAMPLES {
            return false;
        }
        let high = PREAMBLE_HIGH.iter().map(|&o| m[o]).sum::<f32>() / PREAMBLE_HIGH.len() as f32;
        let low = PREAMBLE_LOW.iter().map(|&o| m[o]).sum::<f32>() / PREAMBLE_LOW.len() as f32;
        high > 0.0 && high > low * PREAMBLE_RATIO
    }

    fn carry(&self) -> &[f32] {
        self.carry.as_slice()
    }

    fn carry_mut(&mut self) -> &mut Vec<f32> {
        &mut self.carry
    }

    fn stats_mut(&mut self) -> &mut Stats {
        &mut self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adsb::ModeS;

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
}
