use super::super::IqSource;
use super::super::synthetic::*;
use crate::Iq;

#[test]
fn synthetic_source_wraps_forever() {
    let mut src = SyntheticSource::demo();
    assert_eq!(src.planted().len(), 3);
    let mut buf = vec![Iq::default(); src.scene().len() + 137];
    assert_eq!(src.read(&mut buf).unwrap(), buf.len());
    // Wrapping past the end must not panic and must keep producing.
    assert_eq!(src.read(&mut buf).unwrap(), buf.len());
}
