# esp32s2-sniffer

Bare-metal (`no_std`) Rust firmware for the **ESP32-S2** on the Flipper Wi-Fi Devboard. Captures 802.11 management frames in promiscuous mode and streams ASCII records to the Flipper over UART.

**This crate is generated and building.** `Cargo.toml`, `Cargo.lock`, `build.rs`, `.cargo/config.toml`, and `rust-toolchain.toml` are committed and verified against real hardware toolchains — you no longer need the `esp-generate` dance described in earlier revisions. Versions were pinned by `esp-generate` 1.3.0 and the whole crate compiles to an Xtensa ELF.

## 1. Toolchain (ESP32-S2 is Xtensa → you need `espup`)

```bash
cargo install espup espflash
espup install                 # installs the Xtensa rustc fork + toolchain
. $HOME/export-esp.sh         # puts the esp toolchain on PATH (add to your shell rc)
```

RISC-V ESP32s (C3/C6/H2) build on stock Rust and skip `espup`; the S2 does **not** — it's Xtensa.

`rust-toolchain.toml` pins `channel = "esp"`, so cargo picks the right fork automatically once espup has installed it. Note the Xtensa fork ships **no precompiled `core`** — `.cargo/config.toml` sets `build-std = ["alloc", "core"]` and the toolchain's `rust-src` component supplies the source. That's why the first build is slow and why a bare `rustc --target xtensa-esp32s2-none-elf` outside cargo fails with "can't find crate for `core`".

## 2. Build

```bash
. $HOME/export-esp.sh
cargo build --release
```

Target is preset to `xtensa-esp32s2-none-elf` in `.cargo/config.toml`, so no `--target` flag is needed.

### Version facts worth knowing

The esp-rs stack moved considerably, and several things that older guides (including this README's previous revision) tell you are now wrong:

- **`esp-wifi` is now `esp-radio`**, currently **0.18.0** — not 0.16.
- **`sniffer` is its own Cargo feature.** `Interfaces::sniffer`, `Sniffer`, `PromiscuousPkt`, and `RxControlInfo` are all gated on `all(feature = "sniffer", feature = "unstable")`. Enabling only `unstable` is not enough and `esp-generate` does not offer `sniffer` as a generation option — it is added by hand in `Cargo.toml`.
- **`Sniffer` and `PromiscuousPkt` live in `esp_radio::wifi::sniffer::`**, not `esp_radio::wifi::`. `Sniffer` also carries a lifetime: `Sniffer<'_>`.
- **`esp_radio::init()` is private now.** Radio bring-up is just `esp_radio::wifi::new(peripherals.WIFI, Default::default())` — two arguments, no separate init handle.
- **`esp-hal-embassy` is gone from this stack.** `esp-rtos` provides both the preemptive scheduler the radio needs *and* the embassy time driver. Entry point is `#[esp_rtos::main]` returning `-> !`, and startup is `esp_rtos::start(timg0.timer0, sw_int.software_interrupt0)` — two arguments.
- **`embassy-sync` is a direct dependency** (`sniffer.rs` uses its `Channel`). `esp-generate` does not add it.
- **embassy-executor 0.10 task functions return `Result<SpawnToken, SpawnError>`**, so spawning reads `spawner.spawn(uart_writer(uart).expect("task pool"))`.
- `esp_alloc::heap_allocator!` must run before radio init — esp-radio allocates internally.

Confirmed still true: `set_receive_cb` really does take a bare `fn(PromiscuousPkt<'_>)` function pointer, not a closure. The statics-only design in `sniffer.rs` is forced by the API, exactly as its module docs claim. `RxControlInfo.rssi` is `i32` on both `wifi_mac_version` variants, so `pkt.rx_cntl.rssi` is safe.

## 3. Smoke-test promiscuous mode BEFORE anything else

Promiscuous capture has [a history of silently doing nothing](https://github.com/esp-rs/esp-hal/issues/1603) on this stack. Prove the callback fires first:

1. In `sniffer::on_packet`, temporarily add:
   ```rust
   use core::sync::atomic::{AtomicU32, Ordering};
   static N: AtomicU32 = AtomicU32::new(0);
   esp_println::println!("pkt {} len={}", N.fetch_add(1, Ordering::Relaxed), pkt.data.len());
   ```
2. Flash, then read the output — **but not over the devboard's USB-C**, see below. Sit near any Wi-Fi.
3. **Counter climbing** → promiscuous works; delete the debug lines and continue.
   **Stuck at zero** → your version has the runtime blocker; pin a version where it's fixed, or fall back to the ESP32 Marauder firmware. Don't build the UART path until this passes.

### ⚠ `espflash monitor` will not show you this on an ESP32-S2

The ESP32-S2 has no USB-Serial-JTAG peripheral — only USB OTG. `esp-println` knows this: with the default `auto` feature it buckets the S2 under "models that only have UART" and writes straight to the **UART0 TX FIFO**, which on this board is GPIO43/44 — the *Flipper header pins*, not the USB-C port. The ROM bootloader's USB CDC device disappears the moment your app starts, so `cargo run --release` will flash successfully and then monitor silence.

That silence looks exactly like "promiscuous mode is a no-op," which is the one failure this test exists to distinguish. Don't misread it.

To actually see the counter, pick one:

- **Flipper as the bridge** — seat the devboard, plug USB-C into the *Flipper*, and run `GPIO → USB-UART Bridge` (it defaults to pins 13/14, which is this exact pair). Needs no extra hardware, but the GPIO menu may want a microSD present.
- **USB-TTL adapter** on header pins 13/14 + GND, 115200 8N1.
- **Implement USB CDC** in the firmware via `usb-device` + `usbd-serial` on the S2's OTG peripheral. Most work, but makes the devboard self-sufficient over its own USB-C.

Because `esp-println` and the record stream both land on UART0, keep the debug lines strictly temporary — or the Flipper-side parser will have to tolerate them.

## 4. Flash & run

Flash over the **devboard's own USB-C port** — not the Flipper's. Seating the devboard on the GPIO header puts two USB-C ports on the same object; the Flipper's goes to the STM32, the devboard's goes to the ESP32-S2's native USB. Use a data cable, not a charge-only one.

If it doesn't enter download mode on its own: hold **BOOT**, tap **RESET**, release **BOOT**. Or hold BOOT while plugging in and release within ~3 seconds.

```bash
espflash flash --port /dev/cu.usbmodemNN --chip esp32s2 --no-stub \
  --before no-reset --after no-reset \
  target/xtensa-esp32s2-none-elf/release/flips-sniffer
```

`cargo run --release` also works (`.cargo/config.toml` wires espflash as the runner) but it uses the default flags, and on this board those fail — see below.

### Flashing over ESP32-S2 native USB: hard-won notes

This board has no USB-UART bridge chip, so espflash/esptool are talking to the ROM bootloader's own USB CDC. It is markedly more fragile than a CP2102, and the defaults are wrong for it. Verified on real hardware:

- **Always pass `--no-stub`.** The default RAM flash-stub upload times out mid-transfer (`Timeout while running MemData command`) and leaves the ROM wedged. This is the single most important flag.
- **The ROM accepts roughly one connection per BOOT entry.** After any command finishes, the next connect fails with `No serial data received` until you physically re-enter download mode. Do everything you need in a *single* invocation, and pass `--after no-reset` if a follow-up command is coming.
- **`esptool ... --after hard-reset` can hang the USB peripheral outright** — the device disappears from the bus entirely, not even re-enumerating as its application firmware. Recover by unplugging and replugging; a RESET tap alone may not do it.
- **Entering download mode is physical.** Stock Black Magic firmware presents two CDC ports (`cu.usbmodemblackmagic1` / `...3`) and neither honours the DTR/RTS reset-to-bootloader handshake, so no `--before` strategy can get you there from software. Hold **BOOT**, tap **RESET**, release **BOOT**.
- **Know the two USB identities.** Application firmware enumerates under its own name; the ROM bootloader is **VID `0x303A` / PID `0x0002`**, product string `ESP32_S2`, and shows up as a plain `/dev/cu.usbmodemNN`. `../scripts/whats-connected.sh` distinguishes them.
- **Ignore a lone "Secure Download Mode is enabled" warning.** It shows up as a false positive during a garbled sync. A clean connection reports no such thing — and if SDM were genuinely burned, the board could never be reflashed at all.

To confirm a write landed without trusting the tool's own success message, read back the app partition header:

```bash
esptool --port /dev/cu.usbmodemNN --chip esp32s2 --no-stub --before no-reset \
  read-flash 0x10000 64 /tmp/readback.bin
xxd /tmp/readback.bin | head -3
```

Byte 0 must be `e9` (ESP image magic), and offset `0x20` must be `3254 cdab` — little-endian `0xABCD5432`, the esp-idf app-descriptor magic emitted by `esp_app_desc!()`.

`../scripts/whats-connected.sh` will tell you which serial port is which if you're unsure.

The runner passes `--monitor`, but as §3 explains the monitor stays silent on an S2 once the app boots — flashing still succeeds. Use `espflash flash` without `--monitor` if the hang bothers you.

Then seat the devboard on the Flipper for the UART display path.

> Restoring stock Black Magic firmware later: qFlipper → devboard firmware update.

## 5. Run the pure-logic tests on your host

`dot11.rs` and `protocol.rs` are `core`-only and unit-tested, so they run under plain stable Rust with no espup involved:

```bash
../scripts/test-core.sh
```

That assembles a throwaway std crate in a temp dir and runs `cargo test`. The tests cover beacon parsing, truncated/malformed IEs (no panic on hostile input), and SSID sanitisation.

## Pinout

| Signal | Flipper header | ESP32-S2 side |
|---|---|---|
| ESP → Flipper (records) | pin 14 (Flipper RX, `USART1_RX`/PB7) | **GPIO43** = `U0TXD` (module pad `TXD0`) |
| Flipper → ESP (unused now) | pin 13 (Flipper TX, `USART1_TX`/PB6) | **GPIO44** = `U0RXD` (module pad `RXD0`) |
| GND | pin 8/11/18 | GND |

115200 8N1. Sources: the [official devboard pinout](https://cdn.flipper.net/Flipper_Zero_wifi_devboard_pinout_updated.png) (linked from the [dev board docs](https://developer.flipper.net/flipperzero/doxygen/dev_board.html)) labels header pins 13/14 `RXD0`/`TXD0`; the [ESP32-S2-WROVER datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s2-wrover_esp32-s2-wrover-i_datasheet_en.pdf) maps `TXD0` → `U0TXD, GPIO43` and `RXD0` → `U0RXD, GPIO44`; Flipper firmware [`furi_hal_resources.c`](https://github.com/flipperdevices/flipperzero-firmware/blob/dev/targets/f7/furi_hal/furi_hal_resources.c) gives header pin 13 = `gpio_usart_tx`, pin 14 = `gpio_usart_rx`.

GPIO43/44 double as the ROM bootloader console, so the Flipper sees the ESP boot log after every reset — keep `esp-println` off that pair.

The devboard also brings **GPIO17/GPIO18** out to header pins **16/15**, which are the Flipper's LPUART1 (PC0/PC1). That is a second, independent serial link (the stock Black Magic firmware uses it for its CLI) — not the one this project uses.

## Known gaps / next steps

- **Channel hopping** — currently single-channel. Rotate 1..=13 on a timer via the controller's set-channel API to see every network.
- **Binary framing** — the ASCII protocol is easy to debug; switch to COBS if you want robust binary records.
- **Data/EAPOL frames** — the parser only does mgmt frames today; extend `dot11.rs` for more.
