use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use super::IqSource;
use crate::{Error, Iq};

/// Replays unsigned 8-bit interleaved IQ, the `rtl_sdr` capture format; each
/// byte maps to roughly [-1, 1) by `(b - 127.5) / 127.5`.
pub struct FileSource {
    reader: BufReader<File>,
    sample_rate: f64,
    center_freq: f64,
    raw: Vec<u8>,
    path: String,
}

impl FileSource {
    pub fn open(path: impl AsRef<Path>, sample_rate: f64, center_freq: f64) -> Result<Self, Error> {
        let path = path.as_ref();
        match File::open(path) {
            Ok(file) => Ok(Self {
                reader: BufReader::new(file),
                sample_rate,
                center_freq,
                raw: Vec::new(),
                path: path.display().to_string(),
            }),
            Err(source) => Err(Error::Open {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    fn path(&self) -> &str {
        self.path.as_str()
    }
}

impl IqSource for FileSource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize, Error> {
        let Self { reader, raw, .. } = self;
        raw.resize(buf.len() * 2, 0);
        let mut filled = 0;
        // Short reads are normal; loop to whole pairs or EOF, dropping a final half-pair.
        while filled < raw.len() {
            match reader.read(&mut raw[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        for (slot, &[i, q]) in buf.iter_mut().zip(raw[..filled].as_chunks::<2>().0) {
            *slot = Iq::new((f32::from(i) - 127.5) / 127.5, (f32::from(q) - 127.5) / 127.5);
        }
        Ok(filled / 2)
    }

    fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    fn center_freq(&self) -> f64 {
        self.center_freq
    }

    fn describe(&self) -> String {
        format!("file:{}", self.path())
    }
}
