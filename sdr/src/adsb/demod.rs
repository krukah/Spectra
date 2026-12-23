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
pub(super) const MAX_FRAME_SAMPLES: usize = PREAMBLE_SAMPLES + LONG_BITS * SAMPLES_PER_US;

/// Streaming ADS-B demodulator. Feed it blocks of any size; it buffers across
/// boundaries so a frame straddling two reads is not lost.
#[derive(Debug, Default)]
pub struct Demod {
    mag: Vec<f32>,
    carry: Vec<f32>,
    stats: Stats,
}

impl Demod {
    pub fn new() -> Self {
        Self::default()
    }

    /// The counters so far.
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
    pub(super) fn preamble_matches(m: &[f32]) -> bool {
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
