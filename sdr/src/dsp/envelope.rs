use crate::Iq;

/// The envelope `|z|` of a block of samples, phase discarded.
pub trait Envelope {
    /// Write each sample's magnitude into `out`, reusing its allocation.
    fn magnitude(&self, out: &mut Vec<f32>);
}

impl Envelope for [Iq] {
    fn magnitude(&self, out: &mut Vec<f32>) {
        out.clear();
        out.extend(self.iter().copied().map(Iq::norm));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnitude_discards_phase() {
        let mut out = Vec::new();
        [Iq::new(3.0, 4.0), Iq::new(-3.0, -4.0), Iq::new(0.0, 0.0)].magnitude(&mut out);
        assert_eq!(out, vec![5.0, 5.0, 0.0]);
    }
}
