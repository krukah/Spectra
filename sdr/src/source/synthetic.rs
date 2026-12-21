use super::{IqSource, Rng};
use crate::adsb::{CENTER_FREQ, Demod, Frame, SAMPLE_RATE, SAMPLES_PER_US};
use crate::{Error, Iq};

/// A fixed scene of modulated ADS-B frames in noise, looped forever, so a run
/// is deterministic and its expected output known exactly.
pub struct SyntheticSource {
    scene: Vec<Iq>,
    pos: usize,
    planted: Vec<Vec<u8>>,
}

impl SyntheticSource {
    /// A scene of `messages`, each separated by `gap_us` microseconds of noise at amplitude `noise`.
    #[must_use]
    pub fn new(messages: &[Vec<u8>], noise: f32, gap_us: usize, seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut scene = Vec::new();
        let noise_gap = |scene: &mut Vec<Iq>, rng: &mut Rng| {
            for _ in 0..(gap_us * SAMPLES_PER_US) {
                scene.push(Iq::new(rng.bipolar() * noise, rng.bipolar() * noise));
            }
        };
        noise_gap(&mut scene, &mut rng);
        for msg in messages {
            Demod::modulate(msg, &mut scene, &mut rng, noise);
            noise_gap(&mut scene, &mut rng);
        }
        Self {
            scene,
            pos: 0,
            planted: messages.to_vec(),
        }
    }

    /// The demo frames in light noise: the default when no radio is present.
    #[must_use]
    pub fn demo() -> Self {
        Self::new(&Frame::demo_messages(), 0.06, 200, 0xC0FF_EE01)
    }

    /// The frames that were planted, for tests to assert against.
    #[must_use]
    pub fn planted(&self) -> &[Vec<u8>] {
        &self.planted
    }

    fn pos(&self) -> usize {
        self.pos
    }

    fn pos_mut(&mut self) -> &mut usize {
        &mut self.pos
    }

    fn scene(&self) -> &[Iq] {
        self.scene.as_slice()
    }
}

impl IqSource for SyntheticSource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize, Error> {
        for slot in buf.iter_mut() {
            *slot = self.scene()[self.pos()];
            *self.pos_mut() = (self.pos() + 1) % self.scene().len();
        }
        Ok(buf.len())
    }

    fn sample_rate(&self) -> f64 {
        SAMPLE_RATE
    }

    fn center_freq(&self) -> f64 {
        CENTER_FREQ
    }

    fn describe(&self) -> String {
        format!("synthetic:{}frames", self.planted().len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_source_wraps_forever() {
        let mut src = SyntheticSource::demo();
        assert_eq!(src.planted().len(), 3);
        let mut buf = vec![Iq::default(); src.scene().len() + 137];
        assert_eq!(src.read(&mut buf).unwrap(), buf.len());
        // Wrapping past the end must not panic and must keep producing.
        assert_eq!(src.read(&mut buf).unwrap(), buf.len());
    }
}
