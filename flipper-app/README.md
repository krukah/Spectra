# flipper-app

The Flipper Zero side. It does one thing: read UART records from the ESP32-S2 and render them. All the Wi-Fi work happens on the devboard.

## Wiring

The devboard mates to the Flipper's GPIO header, so this is handled by the connector — but for reference / breadboarding:

- **ESP `TXD0` (GPIO43) → Flipper pin 14 (RX)** — this is the data path (records in).
- Flipper pin 13 (TX) → ESP `RXD0` (GPIO44) — unused today (reserved for sending commands back).
- Common **GND**.
- **115200 baud, 8N1.**

The Flipper's USART is on pins 13/14. Read it with the `furi_hal_serial` API (`FuriHalSerialIdUsart`).

## Wire format (must match `esp32s2-sniffer/src/protocol.rs`)

One newline-terminated, tab-separated ASCII record per frame:

```
<TYPE>\t<BSSID>\t<SOURCE>\t<RSSI>\t<CH>\t<SSID>\n
B\t8C:1F:64:AA:BB:CC\t8C:1F:64:AA:BB:CC\t-52\t6\tMyNetwork\n
```

- `TYPE` — `B` beacon · `R` probe-response · `Q` probe-request · `?` other
- `SSID` is sanitised to printable ASCII on the ESP side (empty → `<hidden>`), so you can safely split on `\t` and `\n` without worrying about hostile SSIDs injecting fields.

## Two ways to build the display

### A. Fastest — reuse an existing serial viewer

To just *see* records working, you don't need a custom app yet:
- Attach a serial terminal on your PC to the devboard's USB-C, **or**
- Use an existing Flipper serial-terminal / Marauder companion app that reads pins 13/14.

Good for validating the ESP side before writing UI.

### B. Custom `.fap`

**Recommended: C** — the Flipper SDK is C-first and there's abundant prior art (the [Marauder companion app](https://github.com/justcallmekoko/ESP32Marauder) reads UART exactly like this). Illustrative receive loop (check API names against your firmware version):

```c
// Illustrative — furi_hal_serial API, current firmware.
static void on_rx(FuriHalSerialHandle* h, FuriHalSerialRxEvent ev, void* ctx) {
    if(ev & FuriHalSerialRxEventData) {
        uint8_t b = furi_hal_serial_async_rx(h);
        line_buffer_push(ctx, b);          // accumulate until '\n', then parse fields
    }
}

FuriHalSerialHandle* serial = furi_hal_serial_control_acquire(FuriHalSerialIdUsart);
furi_hal_serial_init(serial, 115200);
furi_hal_serial_async_rx_start(serial, on_rx, ctx, false);
// ... GUI/ViewPort draws the parsed rows; release the handle on exit.
```

Split each completed line on `\t` into the six fields and draw a scrolling list (SSID + RSSI bar + channel).

**Also possible: Rust** via [`flipperzero-rs`](https://github.com/flipperzero-rs/flipperzero) — real bindings, but they wrap the C firmware API and are less mature than the C path. Fine if the point is "Rust end to end"; use C if the point is "working display fast."

## Build

Set up the Flipper firmware SDK (`ufbt` is the standard app-build tool), scaffold an app with an `application.fam` manifest, build the `.fap`, and drop it on the SD card under `apps/`. See the [Flipper app tutorial](https://developer.flipper.net/flipperzero/doxygen/apps_on_sd_card.html).

> Not yet implemented here — this README is the spec for the receiver. The wire format above is the contract with the ESP side.
