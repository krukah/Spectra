#!/usr/bin/env bash
# Fetch the IEEE OUI registry so flips-dash can show manufacturer names.
#
# The registry is NOT vendored into this repo: it is ~1.5 MB of third-party data
# that changes continuously, and a stale or hand-written copy produces
# confidently wrong vendor names on screen. Without it the VENDOR column simply
# reads "-", which is honest.
#
#   ./scripts/fetch-oui.sh              # writes ./oui.csv
#   ./scripts/fetch-oui.sh ~/.config/flips/oui.csv
#
# flips-dash looks for ./oui.csv, ./dashboard/oui.csv, then
# $XDG_CONFIG_HOME/flips/oui.csv (or ~/.config/flips/oui.csv).
set -euo pipefail

DEST="${1:-oui.csv}"
URL="https://standards-oui.ieee.org/oui/oui.csv"
TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

echo "fetching $URL"
# IEEE occasionally rejects requests without a user agent.
curl -fsSL -A "flips-dash/0.1 (+https://github.com/)" "$URL" -o "$TMP"

# Sanity-check before overwriting: an error page is a valid HTTP 200 body.
lines=$(wc -l < "$TMP" | tr -d ' ')
if [ "$lines" -lt 1000 ]; then
  echo "refusing to install: only $lines lines, that is not the registry" >&2
  head -3 "$TMP" >&2
  exit 1
fi
if ! head -1 "$TMP" | grep -qi "Assignment"; then
  echo "refusing to install: unexpected header" >&2
  head -1 "$TMP" >&2
  exit 1
fi

mkdir -p "$(dirname "$DEST")"
mv "$TMP" "$DEST"
trap - EXIT
echo "wrote $DEST ($lines lines)"
echo
echo "flips-dash will pick this up automatically if it is ./oui.csv;"
echo "otherwise pass --oui $DEST"
