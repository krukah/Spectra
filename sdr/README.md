# SDR

A software-defined radio receiver in Rust: IQ source abstraction, FFT waterfall, and an ADS-B (aircraft) decoder built from raw samples.

Sibling to [`sniffer`](../sniffer). That project sniffs 2.4 GHz Wi-Fi with the radio doing all the signal processing in hardware. This one starts from raw complex samples and does everything itself — which is the actual jump when you move from a Wi-Fi chip to an SDR.

**It runs today with no hardware.** A signal generator synthesises real ADS-B frames, and the decoder recovers them exactly. Buy a dongle later and the same code path runs against the air.

## The layer map

```
Layer 0  hardware transport   SoapySDR or ESP-SDR       source/     (feature "soapy" for the first)
Layer 1  IQ sample stream     Complex<f32>              iq.rs       (type Iq)
Layer 2  DSP primitives       window, FFT, magnitude    dsp/
Layer 3  flowgraph/scheduler  — not used, see below
Layer 4  protocol decode      preamble, PPM, CRC        adsb/
Layer 5  transport + display  records, waterfall        Frame::record, Stats::status, waterfall.rs
```

On the ESP32, the radio and MAC handed us parsed bytes and we only ever wrote layers 4 and 5. Here we own the whole chain.

### The abstractions worth internalising

**`Iq = Complex<f32>` is the universal currency.** A radio, a file, and a signal generator all produce slices of these; a waterfall, a demodulator, and a filter all consume them. Every stage in this crate is a function over `&[Iq]`. That single type is most of the conceptual jump.

**Sample rate *is* bandwidth.** At 2.0 Msps you observe 2.0 MHz of spectrum centred on the tuned frequency. That is the budget you spend on every decision.

**`IqSource` is where vendor lock-in would otherwise live.** SoapySDR is already a neutral layer over RTL-SDR, HackRF, Airspy, LimeSDR, PlutoSDR and USRP, so swapping a $30 dongle for a $300 HackRF is a connection-string change. Wrapping it in our own trait buys one thing more: `SyntheticSource`, which is why the decoder has end-to-end tests with no hardware attached.

**Magnitude discards phase, and that is often enough.** `|z|` reduces IQ to an envelope. Any amplitude-modulated scheme — ADS-B included — decodes from that alone, with no carrier recovery, no phase tracking, no equaliser.

### Why no flowgraph (Layer 3)

GNU Radio and [FutureSDR](https://github.com/FutureSDR/FutureSDR) model a receiver as a DAG of blocks with typed stream ports and a scheduler moving samples between them. That is the right abstraction at scale and how the field thinks.

It is deliberately absent here. A plain `while` loop over `source.read()` teaches you what the flowgraph is abstracting away. Reach for FutureSDR when the loop starts feeling like a hand-rolled scheduler — you will recognise the moment.

## Quick start (no radio needed)

```bash
cargo test                      # no hardware needed
cargo build --release

# Decode Mode S messages from hex — pure Layer 4, instant
./target/release/sdr decode 8D4840D6202CC371C32CE0576098
# A  4840D6  17  4  KLM1023  -  -  -

# A matched even/odd pair resolves an actual coordinate
./target/release/sdr decode 8D40621D58C382D690C8AC2863A7 8D40621D58C386435CC412692AD6
# A  40621D  17  11  -  38000  -         -
# A  40621D  17  11  -  38000  52.26578  3.93891

# Full chain: synthesise RF, demodulate, decode, resolve position
./target/release/sdr adsb --seconds 3

# See the spectrum
./target/release/sdr waterfall --seconds 5 --width 100
```

## Output format

Same shape as the firmware's `protocol/`, so the same shell pipelines work:

```
A   <ICAO>   <DF>  <TC>  <CALLSIGN>  <ALT_FT>  <LAT>     <LON>
A   4840D6   17    4     KLM1023     -         -         -
A   40621D   17    11    -           38000     -         -
A   40621D   17    11    -           38000     52.26578  3.93891
# up=3s samples=625737728 cand=2234778 frames=744926 crcrej=1489852 aircraft=1
```

Note the two position records: the first has altitude but no coordinate, because
a single CPR message is not decodable on its own. The second completes the
even/odd pair and resolves.

Reading the status line, in the same spirit as the firmware's counters:

| reading | meaning |
|---|---|
| `samples` not climbing | the source is not delivering; check the device |
| `cand=0` | nothing resembles a preamble — wrong frequency, gain, or no antenna |
| `cand` climbing, `frames=0` | front end fine, everything failing CRC; expected in pure noise |
| `frames` climbing | working |

A high `crcrej` is **normal and healthy**: the preamble check is a deliberately cheap pre-filter and the 24-bit CRC is the real arbiter.

## Going live

```bash
brew install soapysdr soapyrtlsdr
cargo build --release --features soapy

./target/release/sdr adsb --source soapy --seconds 0
./target/release/sdr waterfall --source soapy --freq 100.1 --rate 2.0
```

> **Untested against hardware.** `SoapySource` builds and passes clippy against SoapySDR 0.9, but has never been run with a dongle attached. Everything else in this crate is tested.

You will also want an antenna. The stubby one bundled with a dongle will pick up strong aircraft within a few miles; 1090 MHz wants roughly a 69 mm quarter-wave element.

### With the devboard you already have

[ESP-SDR](https://github.com/ESPARGOS/esp-sdr) turns the Flipper Wi-Fi Devboard's ESP32-S2 into a 1.85–2.75 GHz receiver. Flash its ESP32-S2 image from the [browser installer](https://espargos.net/espsdr/app/flash.html); this replaces the sniffer until you flash that back. Then:

```bash
../scripts/ports.sh       # find the port
./target/release/sdr waterfall --source esp:/dev/cu.usbmodemNN --freq 2437 --rate 40
```

- **Bursts, not a stream.** The S2 records 12,284 samples (0.3 ms at 40 Msps), stops, and sends them. `IqSource::contiguous` is false at each seam, so a decoder drops its carry instead of joining samples that were never adjacent.
- **80, 40 or 16 Msps, whole MHz.** 40 and 16 skip samples of the 80 Msps stream with no digital filter, so signals outside the band alias into it.
- **No ADS-B.** 1090 MHz is out of the chip's reach.
- **Native USB only.** A UART bridge needs 2 Mbaud, which this source does not set.
- **It can transmit.** ESP-SDR's docs say the chip's own startup and background calibration may, though the firmware only receives.

> **Untested against hardware.** `EspSource` is tested against a simulated board that speaks the protocol as documented.

This crate only talks to that firmware over serial. ESP-SDR is GPL-3.0; none of its code is here.

## Why ADS-B first

It has the best payoff-to-difficulty ratio of any real signal:

- **Pulse-position modulation** — each bit is 1 µs, a pulse in the first half means `1`, second half means `0`. Take `|IQ|` and compare two numbers.
- **A fixed 8 µs preamble** with pulses at 0, 1.0, 3.5 and 4.5 µs, so detection is a small correlation rather than a search.
- **A 24-bit CRC** strong enough that you can be aggressive about candidate detection and let it arbitrate.
- **2 Msps gives exactly 2 samples per µs**, so one bit is 2 samples and a half-bit is 1. Choosing a rate that divides the symbol period evenly removes all resampling and fractional-index arithmetic.

## What's implemented

- CRC validation against the Mode S polynomial, verified against real published frames
- DF17/18 ICAO address extraction
- TC 1–4 flight identification (callsign)
- TC 9–18 barometric altitude (Q-bit encoding)
- **CPR position decoding** — global (matched even/odd pair) and local (single message against a nearby reference), with per-aircraft tracking
- Streaming demodulation that carries across block boundaries
- FFT waterfall with per-row autoscaling and peak-hold reduction

### A note on CPR

A full-precision coordinate does not fit in the available bits, so ADS-B sends only the *fraction* of a grid zone, alternating between a 60-zone grid ("even") and a 59-zone grid ("odd"). Neither decodes alone; one of each pins the zone down, because the two grids only align the same way once over the globe.

Consequences worth knowing:

- **The first position message from an aircraft never yields a coordinate.** You need its opposite format too. That is why the example above shows a position record with `-` for lat/lon.
- **The fix belongs to the more recent of the pair.** Decoding the canonical example with the even frame newer gives 52.25720, 3.91937; with the odd newer, 52.26578, 3.93891 — about 1.6 km apart, because the aircraft moved between transmissions. Both are correct; they are different instants.
- **`Cpr::decode_local` will lie to you** if the reference position is more than ~180 NM away. It returns a confidently wrong coordinate rather than an error, so it is only used once a global fix has anchored the aircraft.

## Next steps

**Gillham altitude** (Q-bit = 0) for aircraft above 50,000 ft. Rare, legacy encoding.

**Surface position** (TC 5–8) uses CPR with different zone sizes.

**Velocity** (TC 19) gives ground speed, track and vertical rate — straightforward field extraction, no new machinery.

**Other signals**, roughly by difficulty:

- **FM broadcast** — demodulate with the phase derivative, `(s[n] * s[n-1].conj()).arg()`. A good next DSP exercise.
- **`rtl_433`-style ISM at 433/915 MHz** — weather stations, TPMS, doorbells. Mostly OOK/FSK, similar difficulty to ADS-B.
- **NOAA APT weather satellites at ~137 MHz** — FM demod plus an AM subcarrier decode into image lines. The hard part is physical: antenna polarisation and being outside during a pass. [`noaa-apt`](https://github.com/martinber/noaa-apt) is a Rust decoder worth reading.

## Legal

Receive-only, like the Wi-Fi sniffer. ADS-B is an unencrypted broadcast that aircraft transmit specifically so anyone can hear them. Transmitting is an entirely different legal picture and nothing here does it.
