# Spectra

A passive 2.4 GHz Wi-Fi sniffer in bare-metal Rust for the Flipper Zero's Wi-Fi
Devboard (ESP32-S2). The ESP32 captures beacons and probe requests in
promiscuous mode, parses them, and streams one record per frame to the Flipper
for display and to a laptop over USB.

Receive-only: it reads the management traffic every nearby AP and client
already broadcasts, as `airodump-ng`, Kismet and the ESP32 Marauder do.

## Architecture

```mermaid
flowchart LR
    Air["802.11 management frames"] --> Sniffer
    subgraph Devboard["Wi-Fi Devboard (ESP32-S2)"]
        Sniffer["sniffer<br/>promiscuous → parse → record"]
    end
    Sniffer -- "UART 115200 8N1<br/>GPIO43/44 → pins 14/13" --> Flipper["Flipper Zero<br/>flipper/ display app"]
    Sniffer -- "USB CDC-ACM<br/>records + # status lines" --> Laptop["laptop<br/>dashboard/ TUI"]
```

UART is the product channel and stays clean for the Flipper's line parser. USB
is the debug channel and also carries health counters, so a dead sniffer looks
different from a quiet one.

## Layout

| Path | Holds |
|---|---|
| [`sniffer/`](sniffer) | ESP32-S2 firmware (`no_std`, esp-radio 0.18, esp-rtos) |
| [`dashboard/`](dashboard) | live terminal UI over the record stream |
| [`flipper/`](flipper) | the Flipper-side display app |
| [`sdr/`](sdr) | an SDR receiver (ADS-B, FFT waterfall) that shares the record format |
| `scripts/` | `ports.sh` names the serial ports, `watch.sh` tails the live one, `core.sh` runs the parser tests on the host |

`sniffer/src/dot11/` and `protocol/` are dependency-free and tested on the
host; the rest of the firmware is radio and USB bring-up.

## Notes

- Promiscuous capture works on esp-radio 0.18: about 270 packets/s reach the
  callback with zero drops. It needs the `sniffer` Cargo feature, which
  `esp-generate` doesn't add. More version drift is in
  [`sniffer/README.md`](sniffer/README.md).
- `espflash monitor` stays silent: the S2 has no USB-Serial-JTAG, so use
  `./scripts/watch.sh`, which reads the firmware's own USB CDC port.
- Flashing replaces the devboard's stock firmware; qFlipper restores it.
- For a production tool today, use the
  [ESP32 Marauder](https://github.com/justcallmekoko/ESP32Marauder).
