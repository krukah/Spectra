use soapysdr::Direction::Rx;

use super::IqSource;
use crate::{Error, Iq};

/// Live capture through `SoapySDR`, behind the `soapy` feature because it links
/// the `SoapySDR` C++ library at build time.
pub struct SoapySource {
    stream: soapysdr::RxStream<Iq>,
    sample_rate: f64,
    center_freq: f64,
    args: String,
}

impl SoapySource {
    /// `args` is a `SoapySDR` device string, e.g. `driver=rtlsdr`.
    pub fn open(args: &str, sample_rate: f64, center_freq: f64, gain: f64) -> Result<Self, Error> {
        let dev = soapysdr::Device::new(args).map_err(|source| Error::SoapyOpen {
            args: args.to_string(),
            source,
        })?;
        dev.set_sample_rate(Rx, 0, sample_rate)?;
        dev.set_frequency(Rx, 0, center_freq, ())?;
        dev.set_gain(Rx, 0, gain)?;
        let mut stream = dev.rx_stream::<Iq>(&[0])?;
        stream.activate(None)?;
        Ok(Self {
            stream,
            sample_rate,
            center_freq,
            args: args.to_string(),
        })
    }

    fn args(&self) -> &str {
        self.args.as_str()
    }

    fn stream_mut(&mut self) -> &mut soapysdr::RxStream<Iq> {
        &mut self.stream
    }
}

impl IqSource for SoapySource {
    fn read(&mut self, buf: &mut [Iq]) -> Result<usize, Error> {
        // A 1 s timeout is a device fault, not end of stream, so it surfaces as an error.
        Ok(self.stream_mut().read(&mut [buf], 1_000_000)?)
    }

    fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    fn center_freq(&self) -> f64 {
        self.center_freq
    }

    fn describe(&self) -> String {
        format!("soapy:{}", self.args())
    }
}
