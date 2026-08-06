#!/usr/bin/env bash
# Watch the raw serial stream. Ctrl-C to stop.
#
#   ./scripts/watch-uart.sh                 # auto-pick a port
#   ./scripts/watch-uart.sh /dev/cu.usbmodemflip_Xxxx1
#   ./scripts/watch-uart.sh -b 9600 <port>  # non-default baud
#
# Expected records (protocol.rs), tab-separated, one per observed frame:
#   B  aa:bb:cc:dd:ee:ff  aa:bb:cc:dd:ee:ff  -52  6  SomeNetwork
#   ^ B beacon | R probe-response | Q probe-request | ? other
set -uo pipefail

BAUD=115200
if [ "${1:-}" = "-b" ]; then BAUD="$2"; shift 2; fi
PORT="${1:-}"

if [ -z "$PORT" ]; then
  # Prefer the Flipper (it's the USB-UART bridge endpoint), else any usbmodem.
  PORT=$(find /dev -maxdepth 1 -name 'cu.usbmodemflip*' 2>/dev/null | head -1)
  [ -z "$PORT" ] && PORT=$(find /dev -maxdepth 1 -name 'cu.usbmodem*' 2>/dev/null | head -1)
fi

if [ -z "$PORT" ] || [ ! -e "$PORT" ]; then
  echo "No serial port found. Plug in and check ./scripts/whats-connected.sh" >&2
  exit 1
fi

echo "== $PORT @ ${BAUD} 8N1 — Ctrl-C to stop ==" >&2
echo "   (silence is meaningful: see README §3 before concluding anything)" >&2
echo >&2

stty -f "$PORT" "$BAUD" raw -echo 2>/dev/null || {
  echo "Could not configure $PORT — is another program holding it?" >&2
  exit 1
}

# cat -v so stray binary from a boot log is visible rather than eating the terminal.
exec cat -v "$PORT"
