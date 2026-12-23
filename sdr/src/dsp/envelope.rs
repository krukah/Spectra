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
