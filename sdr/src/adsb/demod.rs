//! Turning `|IQ|` into frames, and back again.
//!
//! The forward path is [`Demod`]: magnitude, correlate the preamble, slice
//! pulse-position bits, hand the bytes to [`Frame::parse`] and let the CRC
//! decide. The reverse path is [`modulate`], which renders a frame back into
//! samples — that is what lets the entire decoder be tested against known
//! contents without a radio.
//!
//! The counters on [`Stats`] exist for the same reason the ones in the ESP32
//! firmware's `sniffer.rs` do. With an SDR, "no output" has many more possible
//! causes than a bug — wrong frequency, wrong gain, wrong sample rate, bad
//! antenna, or nothing flying overhead — and only separate counts for
//! *candidates seen* versus *frames validated* can tell them apart.

use crate::source::Rng;
use crate::Iq;

use super::{
    bits_for_df, Frame, LONG_BITS, PREAMBLE_HIGH, PREAMBLE_LOW, PREAMBLE_SAMPLES, SAMPLES_PER_US,
};

/// How much brighter the preamble's four pulses must be than the six gaps
/// between them before a position is worth attempting to decode.
///
/// Deliberately permissive: this is a cheap pre-filter, and the 24-bit CRC is
/// the actual arbiter. Raising it costs you weak aircraft; lowering it only
/// costs CPU.
const PREAMBLE_RATIO: f32 = 3.0;

/// Longest thing we might read starting at a candidate position.
const MAX_FRAME_SAMPLES: usize = PREAMBLE_SAMPLES + LONG_BITS * SAMPLES_PER_US;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Samples consumed. Sanity-checks that the source is actually delivering.
    pub samples: u64,
    /// Positions whose preamble passed [`PREAMBLE_RATIO`].
    pub candidates: u64,
    /// Candidates whose CRC cleared.
    pub frames: u64,
    /// Candidates rejected by the CRC. A healthy ratio here is normal — it
    /// means the pre-filter is doing its job and the CRC is catching the rest.
    pub crc_rejects: u64,
}

/// Streaming ADS-B demodulator.
///
/// Feed it arbitrary-sized blocks; it buffers across boundaries so a frame
/// straddling two reads is not lost.
pub struct Demod {
    mag: Vec<f32>,
    /// Magnitude samples not yet consumed, carried between `push` calls.
    carry: Vec<f32>,
    pub stats: Stats,
}

impl Default for Demod {
    fn default() -> Self {
        Self::new()
    }
}

impl Demod {
    pub fn new() -> Self {
        Self {
            mag: Vec::new(),
            carry: Vec::new(),
            stats: Stats::default(),
        }
    }

    /// Consume a block of IQ, appending any validated frames to `out`.
    pub fn push(&mut self, iq: &[Iq], out: &mut Vec<Frame>) {
        self.stats.samples += iq.len() as u64;
        crate::dsp::magnitude(iq, &mut self.mag);
        self.carry.extend_from_slice(&self.mag);

        let mut i = 0;
        while i + MAX_FRAME_SAMPLES <= self.carry.len() {
            match self.decode_at(i) {
                Some(frame) => {
                    out.push(frame);
                    // Skip the whole frame: overlapping detections of the same
                    // transmission are guaranteed duplicates.
                    i += MAX_FRAME_SAMPLES;
                }
                None => i += 1,
            }
        }

        // Keep the unexamined tail so a frame spanning two blocks still decodes.
        self.carry.drain(..i);
    }

    /// Flush any remaining buffered samples. Call at end of stream.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        let mut i = 0;
        while i + MAX_FRAME_SAMPLES <= self.carry.len() {
            match self.decode_at(i) {
                Some(f) => {
                    out.push(f);
                    i += MAX_FRAME_SAMPLES;
                }
                None => i += 1,
            }
        }
        self.carry.clear();
    }

    fn decode_at(&mut self, i: usize) -> Option<Frame> {
        if !preamble_matches(&self.carry[i..]) {
            return None;
        }
        self.stats.candidates += 1;

        let base = i + PREAMBLE_SAMPLES;
        let m = &self.carry;
        // Pulse position: energy in the first half-bit means 1, second means 0.
        let bit = |k: usize| -> bool { m[base + 2 * k] > m[base + 2 * k + 1] };

        // The downlink format in the leading 5 bits tells us how long the frame
        // is, so read those first rather than assuming 112.
        let df = (0..5).fold(0u8, |acc, k| (acc << 1) | bit(k) as u8);
        let nbits = bits_for_df(df);

        let mut bytes = vec![0u8; nbits / 8];
        for k in 0..nbits {
            if bit(k) {
                bytes[k / 8] |= 0x80 >> (k % 8);
            }
        }

        match Frame::parse(&bytes) {
            Some(f) => {
                self.stats.frames += 1;
                Some(f)
            }
            None => {
                self.stats.crc_rejects += 1;
                None
            }
        }
    }
}

/// Does the window starting at `m[0]` look like the 8 µs Mode S preamble?
fn preamble_matches(m: &[f32]) -> bool {
    if m.len() < PREAMBLE_SAMPLES {
        return false;
    }
    let high: f32 = PREAMBLE_HIGH.iter().map(|&o| m[o]).sum::<f32>() / PREAMBLE_HIGH.len() as f32;
    let low: f32 = PREAMBLE_LOW.iter().map(|&o| m[o]).sum::<f32>() / PREAMBLE_LOW.len() as f32;
    high > 0.0 && high > low * PREAMBLE_RATIO
}

/// Render `msg` as pulse-position-modulated samples, appended to `out`.
///
/// The inverse of [`Demod`], and the reason this crate is developable with no
/// hardware: a frame goes in, samples come out, and the decoder must recover
/// exactly the bytes we started with.
///
/// Amplitude is placed on the real axis only. The decoder takes `|IQ|` and
/// discards phase, so a constant phase is as representative as any other.
pub fn modulate(msg: &[u8], out: &mut Vec<Iq>, rng: &mut Rng, noise: f32) {
    let push = |level: f32, out: &mut Vec<Iq>, rng: &mut Rng| {
        out.push(Iq::new(
            level + rng.bipolar() * noise,
            rng.bipolar() * noise,
        ));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adsb::{demo_messages, to_hex};

    fn round_trip(noise: f32, seed: u32) -> Vec<Frame> {
        let mut rng = Rng::new(seed);
        let mut samples = Vec::new();
        // Lead-in silence so the first frame is not at index 0.
        for _ in 0..64 {
            samples.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
        }
        for msg in demo_messages() {
            modulate(&msg, &mut samples, &mut rng, noise);
            for _ in 0..128 {
                samples.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
            }
        }

        let mut demod = Demod::new();
        let mut frames = Vec::new();
        // Deliberately awkward block size, coprime with the frame length, to
        // exercise the carry-across-boundaries path.
        for chunk in samples.chunks(97) {
            demod.push(chunk, &mut frames);
        }
        demod.finish(&mut frames);
        frames
    }

    /// The end-to-end test: modulate real frames, demodulate, and require the
    /// exact original bytes back. No hardware involved.
    #[test]
    fn modulate_demodulate_round_trip_is_exact() {
        let frames = round_trip(0.0, 1);
        let got: Vec<String> = frames.iter().map(|f| to_hex(&f.raw)).collect();
        let want: Vec<String> = demo_messages().iter().map(|m| to_hex(m)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn survives_moderate_noise() {
        let frames = round_trip(0.15, 7);
        assert_eq!(frames.len(), 3, "expected all frames through 0.15 noise");
        assert_eq!(frames[0].callsign.as_deref(), Some("KLM1023"));
        assert_eq!(frames[1].altitude_ft, Some(38000));
        // The matched pair must survive as a pair, or CPR has nothing to work
        // with downstream.
        assert_eq!(frames[1].cpr.map(|c| c.odd), Some(false));
        assert_eq!(frames[2].cpr.map(|c| c.odd), Some(true));
    }

    #[test]
    fn pure_noise_yields_no_frames() {
        let mut rng = Rng::new(99);
        let samples: Vec<Iq> = (0..200_000)
            .map(|_| Iq::new(rng.bipolar(), rng.bipolar()))
            .collect();

        let mut demod = Demod::new();
        let mut frames = Vec::new();
        demod.push(&samples, &mut frames);
        demod.finish(&mut frames);

        assert!(
            frames.is_empty(),
            "CRC let {} noise frames through",
            frames.len()
        );
        // The pre-filter is expected to fire on noise; the CRC is what stops it.
        assert!(
            demod.stats.candidates > 0,
            "test is not exercising the CRC path"
        );
        assert_eq!(demod.stats.frames, 0);
    }

    #[test]
    fn stats_add_up() {
        let mut rng = Rng::new(3);
        let mut samples = Vec::new();
        modulate(&demo_messages()[0], &mut samples, &mut rng, 0.0);
        samples.extend(std::iter::repeat_n(Iq::default(), MAX_FRAME_SAMPLES));

        let mut demod = Demod::new();
        let mut frames = Vec::new();
        demod.push(&samples, &mut frames);
        demod.finish(&mut frames);

        assert_eq!(demod.stats.samples, samples.len() as u64);
        assert_eq!(demod.stats.frames, 1);
        assert_eq!(
            demod.stats.candidates,
            demod.stats.frames + demod.stats.crc_rejects
        );
    }

    #[test]
    fn preamble_rejects_flat_input() {
        assert!(!preamble_matches(&[1.0; PREAMBLE_SAMPLES]));
        assert!(!preamble_matches(&[0.0; PREAMBLE_SAMPLES]));
        assert!(!preamble_matches(&[1.0; 4]));
    }
}
