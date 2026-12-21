/// Deterministic 32-bit xorshift, not `rand`: tests asserting on decoder output
/// need identical noise on every run and machine.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x2545_F491 } else { seed })
    }

    /// Uniform in [-1.0, 1.0).
    #[expect(clippy::cast_precision_loss, reason = "noise needs 24 bits of resolution, not 32")]
    pub fn bipolar(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn next_u32(&mut self) -> u32 {
        let Self(mut x) = *self;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *self = Self(x);
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            let v = a.bipolar();
            assert!((v - b.bipolar()).abs() < f32::EPSILON);
            assert!((-1.0..=1.0).contains(&v));
        }
    }
}
