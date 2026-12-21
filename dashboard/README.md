# Dashboard

Live terminal dashboard for the Spectra Wi-Fi record stream. Turns the tab-separated lines coming out of the ESP32-S2 devboard into a sorted, filterable view of the networks and devices around you.

Works with no hardware attached — replay a capture instead.

```bash
cargo run --release -- --replay tests/capture.tsv
```

## Usage

```
dashboard [OPTIONS]

INPUT (default: autodetect the devboard's serial port)
  --port <PATH>     read a serial device directly
  --stdin           read piped input:  ./scripts/watch.sh | dashboard
  --replay <PATH>   replay a saved capture (works with no hardware)

OPTIONS
  --oui <PATH>      IEEE OUI registry for vendor names
  --baud <N>        serial baud rate (default 115200)
  --speed <N>       replay lines per second (default 400; 0 = as fast as possible)
  --dump            no TUI: ingest, print a plain-text summary, exit
  --seconds <N>     with --dump on a live source, stop after N seconds

KEYS
  q / Esc  quit        s  cycle sort      /  filter
  p        pause       c  clear state
```

Sort cycles through signal → frames → recent → name → channel. Filter matches SSID or BSSID, case-insensitively, and applies to both tables.

## Two tables, and why

**Networks** are keyed by BSSID and come from beacons and probe responses.

**Clients** are keyed by *source* address and come from probe requests.

That split is the central modelling decision. A probe request's BSSID field is the broadcast address — the device is shouting at the whole room, not talking to a particular AP — so keying it by BSSID would collapse every phone in the building into one row called `FF:FF:FF:FF:FF:FF`. Keyed by source, each row is a device, and the SSIDs it probes for are networks it remembers having joined. That second table is the more interesting one.

## Vendor names

There is **no OUI table compiled into this binary**, on purpose. Assignments are external facts that change continuously; a hand-written table would be wrong in ways that look authoritative on screen. Fetch the real registry:

```bash
./scripts/oui.sh          # writes ./oui.csv, picked up automatically
```

`dashboard` looks for `./oui.csv`, `./dashboard/oui.csv`, then `$XDG_CONFIG_HOME/spectra/oui.csv`. Without it the column reads `-`.

The column distinguishes three cases, which a blank cell would hide:

| shown | meaning |
|---|---|
| a name | globally assigned OUI, found in the registry |
| `randomized` | locally administered address — bit 1 of the first octet is set |
| `broadcast` | group/multicast address |

`randomized` matters. Modern phones randomise their MAC for probe requests specifically to defeat the kind of tracking this dashboard makes easy, and multi-SSID access points hand out virtual BSSIDs the same way. Both show up in the sample capture.

## Headless mode

`--dump` skips the TUI entirely — useful over ssh, in a pipe, or to capture a survey:

```
$ dashboard --replay tests/capture.tsv --speed 0 --dump
source: replay tests/capture.tsv
board:  up=84592s seen=20907087 mgmt=19374474 drop=138 sent=19374336
parsed: 1167 records, 0 unparsed lines
channels: 1

27 NETWORKS (strongest first)
SSID                         VENDOR               BSSID               CH   dBm   FRAMES
Verizon_K3PWD8-IoT           randomized           82:67:0E:40:94:5D    1   -68       52
Brighton_Resident            -                    2C:AB:46:74:DF:B9    1   -68       64
...

5 CLIENTS (most probes first)
DEVICE             VENDOR                 dBm  PROBES  REMEMBERS
94:3C:C6:8F:D3:63  -                      -85       3  (broadcast only)
2C:AB:46:FE:5E:80  -                      -76       2  Brighton Admin
```

## Layout

```
src/
├── line.rs       one line of the stream: record, status, or other — total, never fails
├── obs.rs        one observed frame          kind.rs  its frame type
├── status.rs     the firmware's # counters   mac.rs   a MAC address
├── dashboard.rs  aggregate into two tables   network.rs, client.rs  their rows
├── sort_key.rs   network table order
├── oui.rs        MAC prefix → vendor
├── input.rs      serial / stdin / replay — the only part touching the world
├── cli.rs        argument parsing, cli_error.rs its failures
├── app.rs        event loop; app/ui.rs drawing, app/dump.rs --dump
└── main.rs       entry point
```

Time is passed into `Dashboard::ingest` as `now_ms` rather than read from the clock, so aggregation is a pure function of its inputs and every test is deterministic.

## Tests

**50 tests, no hardware required.**

`tests/capture.tsv` is eight seconds of real output from a devboard running `sniffer`. The unit tests use hand-written lines and prove internal consistency; the fixture tests prove the code survives what the hardware actually emits — every line of it parses, RSSI arrives as plausible negative dBm, hidden networks are kept, and locally administered BSSIDs are recognised.

The UI is rendered through ratatui's `TestBackend` at sizes from 200×60 down to 8×3, because unsatisfiable layout constraints and underflowing subtractions are the classic way a TUI panics on someone else's terminal.

## Notes

Only one program can hold a serial port. If `watch.sh` is running, `dashboard --port` will fail — and so will `espflash`. Close one first.

The dashboard is read-only and does exactly what the sniffer does: observe frames that are already being broadcast.
