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
```

## Layout

```
flips/
├── esp32s2-sniffer/       # ESP32-S2 firmware (Rust, no_std) — see its README
│   └── src/
│       ├── dot11.rs       #  802.11 mgmt-frame parser  (pure core, unit-tested)
│       ├── protocol.rs    #  UART wire format          (pure core, unit-tested)
│       ├── sniffer.rs     #  promiscuous callback → static channel
│       └── main.rs        #  embassy wiring (init block: reconcile w/ esp-generate)
└── flipper-app/           # Flipper-side receiver/display — see its README
```

`dot11.rs` and `protocol.rs` are dependency-free and carry host-runnable tests — they're the durable core. `sniffer.rs`/`main.rs` are the integration layer; the init boilerplate is version-sensitive and flagged inline.

## The stack has moved — two things to know

1. **`esp-wifi` was renamed to `esp-radio`** (now 0.16.0), with a companion scheduler crate `esp-rtos` and an argless `esp_radio::init()`. The **sniffer API is unchanged** across the rename (`set_promiscuous_mode`, `set_receive_cb`, `PromiscuousPkt`) — only the crate name and the init sequence differ.
2. **Let `esp-generate` pin your versions.** The esp-rs ecosystem moves fast; hand-pinning a Cargo.toml is how you get a project that won't resolve. Generate a coherent skeleton, drop these `src/` files in. Full steps in [`esp32s2-sniffer/README.md`](esp32s2-sniffer/README.md).

## ⚠ Caveats I won't bury

- **Promiscuous mode has a runtime history of being a no-op** on esp-wifi/esp-radio (the `queue_msg_waiting()` blocker — [esp-hal#1603](https://github.com/esp-rs/esp-hal/issues/1603); the [esp32-phantom](https://github.com/gemesa/esp32-phantom) project hit it on plain ESP32). 0.16 ships the `Sniffer` publicly, which implies it's fixed, but **smoke-test that the callback fires before building on it** (steps in the sniffer README).
- **The devboard's UART GPIOs** on the ESP32-S2 side must match the devboard schematic — the pins in `main.rs` are placeholders to confirm.
- **Flashing custom firmware overwrites** the devboard's stock Black Magic / Marauder firmware. Restore it anytime with qFlipper.

## Prior art

The production-grade version of this exact idea is the **[ESP32 Marauder](https://github.com/justcallmekoko/ESP32Marauder)** (C/Arduino) with its Flipper companion app — worth studying, and worth using if you want results today rather than a Rust learning project.

## Sources

- [Video Game Module — flipper.net](https://flipper.net/products/video-game-module-for-flipper-zero) · [docs](https://docs.flipper.net/zero/video-game-module)
- [Wi-Fi Devboard — flipper.net](https://flipper.net/products/wifi-devboard) · [developer docs](https://developer.flipper.net/flipperzero/doxygen/dev_board.html)
- [esp-radio 0.16 `wifi` module (Sniffer, PromiscuousPkt)](https://docs.espressif.com/projects/rust/esp-radio/0.16.0/esp32s2/esp_radio/wifi/index.html)
- [esp-wifi 0.13 `Sniffer` struct](https://docs.espressif.com/projects/rust/esp-wifi/0.13.0/esp32s2/esp_wifi/wifi/struct.Sniffer.html)
- [esp-generate](https://github.com/esp-rs/esp-generate) · [The Rust on ESP Book](https://docs.esp-rs.org/book/)
