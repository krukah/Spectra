#!/usr/bin/env bash
# Watch the raw serial stream. Ctrl-C to stop.
#
#   ./scripts/watch.sh                 # auto-pick a port
#   ./scripts/watch.sh /dev/cu.usbmodemflip_Xxxx1
#   ./scripts/watch.sh -b 9600 <port>  # non-default baud
#
# Expected records (sniffer/src/protocol/), tab-separated, one per observed frame:
#   B  aa:bb:cc:dd:ee:ff  aa:bb:cc:dd:ee:ff  -52  6  SomeNetwork
#   ^ B beacon | R probe-response | Q probe-request | ? other
#
# Plus, on the devboard's own USB CDC only, a status line every ~2s idle:
#   # up=42s seen=1234 mgmt=56 drop=0 sent=56
#   seen=0 -> promiscuous callback never fires; seen>0 & mgmt=0 -> parser bug.
set -uo pipefail

BAUD=115200
if [ "${1:-}" = "-b" ]; then
  BAUD="$2"; shift 2
fi
PORT="${1:-}"

if [ -z "$PORT" ]; then
  # Prefer the devboard's OWN CDC when sniffer is running: it streams
  # records and status unconditionally, whereas the Flipper bridge shows nothing
  # until you start it from the GPIO menu. With both plugged in, picking the
  # Flipper first would look like a dead board.
  # Its port is cu.usbmodemSpectra0001N, named from the 'Spectra0001' serial
  # string; the Flipper's is cu.usbmodemflip_<name>N.
  if ioreg -p IOUSB -w0 -l 2>/dev/null |
    grep -qE '"(USB Product Name|kUSBProductString)" = "Spectra"'; then
    PORT=$(find /dev -maxdepth 1 -name 'cu.usbmodemSpectra*' 2>/dev/null | head -1)
  fi
  # Else the Flipper (the USB-UART bridge endpoint), else any usbmodem.
  [ -z "$PORT" ] && PORT=$(find /dev -maxdepth 1 -name 'cu.usbmodemflip*' 2>/dev/null | head -1)
  [ -z "$PORT" ] && PORT=$(find /dev -maxdepth 1 -name 'cu.usbmodem*' 2>/dev/null | head -1)
fi

if [ -z "$PORT" ] || [ ! -e "$PORT" ]; then
  echo "No serial port found. Plug in and check ./scripts/ports.sh" >&2
  exit 1
fi

echo "== $PORT @ ${BAUD} 8N1 — Ctrl-C to stop ==" >&2
echo "   '#' lines are status counters, emitted every ~2s while idle." >&2
echo "   Over the devboard's own CDC, total silence now means something is" >&2
echo "   wrong (no firmware / not running). Over the Flipper bridge it may" >&2
echo "   just mean the bridge isn't started. See README §3." >&2
echo >&2

# The port becomes stdin: BSD and GNU stty disagree on the flag that names a
# device, and holding it open keeps the settings until cat takes over.
{ exec <"$PORT" && stty "$BAUD" raw -echo; } 2>/dev/null || {
  echo "Could not configure $PORT — is another program holding it?" >&2
  exit 1
}

# cat -v so stray binary from a boot log is visible rather than eating the terminal.
# -u because BSD cat otherwise buffers when piped into the dashboard.
exec cat -uv
