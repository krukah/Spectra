# flips

A passive 2.4 GHz Wi-Fi management-frame sniffer for the **Flipper Zero + official Wi-Fi Devboard (ESP32-S2)**, written in bare-metal Rust. The ESP32-S2 captures beacons and probe requests in promiscuous mode, parses them, and streams compact records over UART to the Flipper, which acts purely as the display.

Receive-only. It transmits nothing over the air — it reads the beacon/probe traffic every nearby AP and client already broadcasts, the same thing `airodump-ng`, Kismet, and the ESP32 Marauder do. Use it where you're authorized to; know your local laws.

## Hardware — read this first

The common guide floating around describes an *"RP2040 alongside an ESP32-S3"* board. **No such Flipper board exists.** Two separate products get conflated:

| | Video Game Module | **Wi-Fi Devboard**  ← this project |
|---|---|---|
| Chip | Raspberry Pi **RP2040** | **ESP32-S2**-WROVER (Xtensa LX7) |
| Radio | none | 2.4 GHz Wi-Fi 802.11 b/g/n |
| Good for | DVI-D video out, motion games | Wi-Fi sniffing / attacks, debug probe |

The "external chip sniffs Wi-Fi → UART → Flipper displays" architecture only works on the **Wi-Fi Devboard**. The Video Game Module has no radio at all. The chip is ESP32-**S2**, not S3 (both are Xtensa, so the `espup` toolchain applies either way; only third-party boards use S3/C-series).

## Architecture

```
[ 2.4 GHz 802.11 mgmt frames ]                          the air
              │
              ▼
┌───────────────────────────────┐    UART     ┌──────────────────────────┐
│  Wi-Fi Devboard (ESP32-S2)    │  115200 8N1 │       Flipper Zero       │
│  flips/esp32s2-sniffer (Rust) │────────────▶│  display .fap (C / Rust) │
│  promiscuous → parse → frame  │  pins 13/14 │  renders each record     │
└───────────────────────────────┘   + GND     └──────────────────────────┘
        no_std · esp-radio · embassy               furi_hal_serial
              │
              │ USB CDC-ACM over the devboard's own USB-C (src/usb.rs)
              ▼
      /dev/cu.usbmodem*  — same records, plus '#' status lines
      host-side debug path; needs no Flipper and no USB-TTL adapter
```

Two output paths, deliberately: **UART** is the product channel and stays
protocol-clean for the Flipper's line parser, while **USB CDC** is the debug
channel and additionally carries health counters. Without the second one, a
working sniffer and a dead one are indistinguishable from a laptop.

## Layout

```
flips/
├── esp32s2-sniffer/       # ESP32-S2 firmware (Rust, no_std) — see its README
│   ├── Cargo.toml         #  pinned by esp-generate 1.3.0; builds as committed
│   ├── .cargo/config.toml #  target + build-std + espflash runner
│   └── src/
│       ├── dot11.rs       #  802.11 mgmt-frame parser  (pure core, unit-tested)
│       ├── protocol.rs    #  wire format + status line (pure core, unit-tested)
│       ├── sniffer.rs     #  promiscuous callback → static channel + counters
│       ├── usb.rs         #  USB CDC-ACM on the S2's OTG peripheral
│       └── main.rs        #  esp-rtos + radio bring-up, writer task
├── dashboard/             # host-side live TUI (Rust, std) — see its README
│   └── src/
│       ├── record.rs      #  parse one record line     (pure, total, tested)
│       ├── state.rs       #  aggregate networks/clients (pure, time injected)
│       ├── oui.rs         #  MAC prefix → vendor, randomized-MAC detection
│       ├── source.rs      #  serial / stdin / capture replay
│       └── ui.rs          #  ratatui rendering
├── flipper-app/           # Flipper-side receiver/display — see its README
└── scripts/
    ├── whats-connected.sh #  name the attached serial port (Flipper vs ESP32)
    ├── watch-uart.sh      #  read the record stream from whichever port is live
    └── test-core.sh       #  run dot11/protocol tests on the host, no espup
```

## Sibling project: `sdr/`

A host-side SDR receiver (ADS-B aircraft decoding, FFT waterfall) lives in its
own repo alongside this one — `../sdr`, split out of this history.

It is a different point on the same spectrum-listening problem. The ESP32's
radio does all the signal processing in hardware and hands over parsed bytes; an
SDR hands you raw complex samples and you own everything from the antenna up.
The tab-separated record format and the counter discipline are shared
deliberately, so the same shell pipelines work against both.

`dot11.rs` and `protocol.rs` are dependency-free and carry host-runnable tests — they're the durable core. `sniffer.rs`/`main.rs` are the integration layer; the init boilerplate is version-sensitive and flagged inline.

## The stack has moved — two things to know

1. **`esp-wifi` was renamed to `esp-radio`** (now **0.18.0**), with a companion scheduler crate `esp-rtos`. The **sniffer API itself is unchanged** across the rename (`set_promiscuous_mode`, `set_receive_cb`, `PromiscuousPkt`) — but the crate name, the module path, the required features, and the whole init sequence all differ. `esp_radio::init()` is now private and `esp-hal-embassy` has been absorbed into `esp-rtos`.
2. **`sniffer` is its own Cargo feature**, separate from `unstable`, and `esp-generate` won't add it for you. Without it, `interfaces.sniffer` doesn't exist. This and the rest of the version drift are catalogued in [`esp32s2-sniffer/README.md`](esp32s2-sniffer/README.md).

The firmware crate is generated, pinned, and **building** — `Cargo.toml`/`Cargo.lock` are committed, so there's no `esp-generate` step to run.

## ⚠ Caveats I won't bury

- **~~Promiscuous mode may be a no-op~~ — resolved, it works.** This was the project's largest standing risk: promiscuous capture has a runtime history of silently doing nothing on esp-wifi/esp-radio (the `queue_msg_waiting()` blocker — [esp-hal#1603](https://github.com/esp-rs/esp-hal/issues/1603); [esp32-phantom](https://github.com/gemesa/esp32-phantom) hit it on plain ESP32). Measured on an ESP32-S2 devboard with esp-radio 0.18: **~270 packets/sec reaching the callback, ~245/sec parsing as management frames, zero drops**, across beacons, probe responses and probe requests. The `sniffer` feature does what it implies. The counters in `sniffer.rs` are permanent, so you can re-confirm this on your own hardware in two seconds rather than trusting this paragraph.
- **The devboard's UART GPIOs** are **GPIO43 (`TXD0`) → Flipper pin 14** and **GPIO44 (`RXD0`) ← Flipper pin 13** — confirmed against the official pinout, the WROVER datasheet, and Flipper firmware ([details](esp32s2-sniffer/README.md#pinout)). That pair is also the ROM boot console, so the Flipper sees the ESP boot log at reset.
- **`espflash monitor` still shows nothing over the devboard's USB-C** — the ESP32-S2 has no USB-Serial-JTAG peripheral, so `esp-println` falls back to UART0, i.e. the Flipper header pins. The firmware works around this by bringing up **its own USB CDC-ACM** (`src/usb.rs`) on the S2's OTG peripheral, so the board enumerates as a plain `/dev/cu.usbmodem*` and streams records and diagnostics over the cable that's already plugged in. `espflash monitor` remains silent regardless; use `./scripts/watch-uart.sh` instead.
- **Flashing custom firmware overwrites** the devboard's stock Black Magic / Marauder firmware. Restore it anytime with qFlipper.

## Prior art

The production-grade version of this exact idea is the **[ESP32 Marauder](https://github.com/justcallmekoko/ESP32Marauder)** (C/Arduino) with its Flipper companion app — worth studying, and worth using if you want results today rather than a Rust learning project.

## Sources

- [Video Game Module — flipper.net](https://flipper.net/products/video-game-module-for-flipper-zero) · [docs](https://docs.flipper.net/zero/video-game-module)
- [Wi-Fi Devboard — flipper.net](https://flipper.net/products/wifi-devboard) · [developer docs](https://developer.flipper.net/flipperzero/doxygen/dev_board.html)
- [esp-radio 0.18 `wifi::sniffer` module (Sniffer, PromiscuousPkt)](https://docs.espressif.com/projects/rust/esp-radio/0.18.0/esp32s2/esp_radio/wifi/sniffer/index.html) · [`wifi` module](https://docs.espressif.com/projects/rust/esp-radio/0.18.0/esp32s2/esp_radio/wifi/index.html)
- [esp-generate](https://github.com/esp-rs/esp-generate) · [The Rust on ESP Book](https://docs.esp-rs.org/book/)
- Devboard pinout: [official pinout image](https://cdn.flipper.net/Flipper_Zero_wifi_devboard_pinout_updated.png) · [board schematics](https://docs.flipper.net/zero/development/hardware/devboard-schematics) · [ESP32-S2-WROVER datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s2-wrover_esp32-s2-wrover-i_datasheet_en.pdf) · [Flipper `furi_hal_resources.c`](https://github.com/flipperdevices/flipperzero-firmware/blob/dev/targets/f7/furi_hal/furi_hal_resources.c)
