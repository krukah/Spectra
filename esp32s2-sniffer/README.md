# esp32s2-sniffer

Bare-metal (`no_std`) Rust firmware for the **ESP32-S2** on the Flipper Wi-Fi Devboard. Captures 802.11 management frames in promiscuous mode and streams ASCII records to the Flipper over UART.

## 1. Toolchain (ESP32-S2 is Xtensa → you need `espup`)

```bash
cargo install espup espflash
espup install                 # installs the Xtensa rustc fork + toolchain
. $HOME/export-esp.sh         # puts the esp toolchain on PATH (add to your shell rc)
```

RISC-V ESP32s (C3/C6/H2) build on stock Rust and skip `espup`; the S2 does **not** — it's Xtensa.

## 2. Generate a version-coherent skeleton, then drop these files in

Do **not** hand-write `Cargo.toml` — let the generator pin a matching set:

```bash
cargo install esp-generate
esp-generate --chip esp32s2 flips-sniffer
# In the TUI enable: alloc · Wi-Fi/radio (esp-radio) · embassy
```

Then:

```bash
cp src/*.rs flips-sniffer/src/        # dot11.rs protocol.rs sniffer.rs main.rs
```

Make sure the generated `Cargo.toml` pulls in what the code imports (names may vary slightly by template version):

```toml
esp-hal            = { version = "*", features = ["esp32s2"] }
esp-hal-embassy    = { version = "*", features = ["esp32s2"] }
esp-radio          = { version = "*", features = ["esp32s2", "wifi", "unstable"] } # "unstable" gates Sniffer
esp-rtos           = { version = "*", features = ["esp32s2"] }
embassy-executor   = "*"
embassy-sync       = "*"
esp-backtrace      = { version = "*", features = ["esp32s2", "panic-handler"] }
esp-println        = { version = "*", features = ["esp32s2"] }  # for the smoke test
```

> `Sniffer` / `PromiscuousPkt` are marked **unstable** in esp-radio — you must enable the `unstable` feature or they won't be in scope.

Add the panic handler import to `main.rs` (`use esp_backtrace as _;`) and reconcile the flagged **init block** in `main.rs` with the generated `main.rs`.

## 3. Smoke-test promiscuous mode BEFORE anything else

Promiscuous capture has [a history of silently doing nothing](https://github.com/esp-rs/esp-hal/issues/1603) on this stack. Prove the callback fires first:

1. In `sniffer::on_packet`, temporarily add:
   ```rust
   use core::sync::atomic::{AtomicU32, Ordering};
   static N: AtomicU32 = AtomicU32::new(0);
   esp_println::println!("pkt {} len={}", N.fetch_add(1, Ordering::Relaxed), pkt.data.len());
   ```
2. Flash and watch the USB-serial log (`espflash monitor`). Sit near any Wi-Fi.
3. **Counter climbing** → promiscuous works; delete the debug lines and continue.
   **Stuck at zero** → your version has the runtime blocker; pin a version where it's fixed, or fall back to the ESP32 Marauder firmware. Don't build the UART path until this passes.

## 4. Flash & run

Flash over the **devboard's own USB-C** (hold BOOT if it won't enter download mode):

```bash
cargo run --release          # esp-generate wires espflash as the cargo runner
# or explicitly:  espflash flash --monitor target/xtensa-esp32s2-none-elf/release/flips-sniffer
```

Then seat the devboard on the Flipper for the UART display path.

> Restoring stock firmware later: qFlipper → devboard firmware update.

## 5. Run the pure-logic tests on your host

`dot11.rs` and `protocol.rs` are `core`-only and unit-tested. Easiest way to run them: copy the two files into a throwaway std crate (`cargo new --lib`, `mod dot11; mod protocol;`) and `cargo test`, or add a `[lib]` target gated for the host. The tests cover beacon parsing, truncated/malformed IEs (no panic on hostile input), and SSID sanitisation.

## Pinout (confirm against the devboard schematic)

| Signal | Flipper header | ESP32-S2 side |
|---|---|---|
| ESP → Flipper (records) | pin 14 (Flipper RX) | devboard UART TX |
| Flipper → ESP (unused now) | pin 13 (Flipper TX) | devboard UART RX |
| GND | pin 8/11/18 | GND |

115200 8N1. The GPIO numbers in `main.rs` (`GPIO17`/`GPIO18`) are **placeholders** — set them to the pins the devboard actually routes to the header.

## Known gaps / next steps

- **Channel hopping** — currently single-channel. Rotate 1..=13 on a timer via the controller's set-channel API to see every network.
- **Binary framing** — the ASCII protocol is easy to debug; switch to COBS if you want robust binary records.
- **Data/EAPOL frames** — the parser only does mgmt frames today; extend `dot11.rs` for more.
