#!/usr/bin/env bash
# Identify which Flipper-adjacent USB device is currently attached, and whether
# the ESP32-S2 is in ROM download mode (i.e. ready to flash).
# Run it after plugging the cable in; it names the port you want.
set -uo pipefail

# ROM bootloader identity: VID 0x303A (12346), PID 0x0002.
rom_present=0
if ioreg -p IOUSB -w0 -l 2>/dev/null | grep -q '"USB Product Name" = "ESP32_S2"'; then
  rom_present=1
fi

# Our own app firmware's CDC identity: VID 0x303A, PID 0x4001, product string
# set in esp32s2-sniffer/src/usb.rs. Distinct PID so it can never be confused
# with the ROM loader above.
# macOS rewrites '-' to '_' in "USB Product Name" but keeps the literal string in
# "kUSBProductString", and which one is populated changes during enumeration.
# Match both spellings in both keys or this misses the device intermittently.
app_present=0
if ioreg -p IOUSB -w0 -l 2>/dev/null |
  grep -qE '"(USB Product Name|kUSBProductString)" = "flips[-_]sniffer"'; then
  app_present=1
fi

echo "== serial ports =="
found=0
for p in $(find /dev -maxdepth 1 -name 'cu.*' 2>/dev/null | sort); do
  case "$p" in
    *Bluetooth*|*debug-console*) continue ;;
  esac
  found=1
  case "$p" in
    # Must be 'flip_' not 'flip': our own CDC enumerates as cu.usbmodemflips_0001N
    # (from the 'flips-0001' serial string) and would otherwise match here and be
    # reported as a Flipper. The Flipper's own port is cu.usbmodemflip_<name>N.
    *usbmodemflip_*)
      echo "  $p"
      echo "      -> Flipper Zero itself (STM32). qFlipper / Flipper CLI talk here."
      echo "         Also the endpoint when GPIO -> USB-UART Bridge is running." ;;
    *blackmagic*)
      echo "  $p"
      echo "      -> devboard running STOCK Black Magic firmware."
      echo "         Not flashable as-is: its CDC ignores DTR/RTS reset-to-bootloader."
      echo "         Hold BOOT, tap RESET, release BOOT to reach the ROM loader." ;;
    *usbmodem*)
      echo "  $p"
      if [ "$app_present" -eq 1 ]; then
        echo "      -> flips-sniffer RUNNING, on its own USB CDC. Read it with:"
        echo "           ./scripts/watch-uart.sh $p"
        echo "         Records stream here; lines starting '#' are diagnostics."
      elif [ "$rom_present" -eq 1 ]; then
        echo "      -> ESP32-S2 ROM BOOTLOADER (download mode). Flash here, now."
      else
        echo "      -> unrecognised usbmodem device; could be other app firmware."
      fi ;;
    *)
      echo "  $p"
      echo "      -> unknown serial device." ;;
  esac
done
[ "$found" -eq 1 ] || echo "  (none — nothing plugged in, cable is charge-only, or board is not powered)"

echo
if [ "$rom_present" -eq 1 ]; then
  echo "== ESP32-S2 is in download mode =="
  echo "  Flash with (single invocation — the ROM accepts ~one connect per BOOT entry):"
  echo "    espflash flash --port <port> --chip esp32s2 --no-stub \\"
  echo "      --before no-reset --after no-reset \\"
  echo "      esp32s2-sniffer/target/xtensa-esp32s2-none-elf/release/flips-sniffer"
elif [ "$app_present" -eq 1 ]; then
  echo "== flips-sniffer is running =="
  echo "  It now exposes its own USB CDC, so you can read it over the devboard's"
  echo "  own USB-C — no Flipper, no microSD, no USB-TTL adapter:"
  echo "    ./scripts/watch-uart.sh"
  echo
  echo "  A '#' status line every ~2s means the firmware is alive. Read it as:"
  echo "    seen=0            promiscuous callback never fires (the known no-op)"
  echo "    seen>0, mgmt=0    radio fine, dot11::parse_mgmt rejects everything"
  echo "    drop climbing     writer is the bottleneck"
  echo
  echo "  To reflash: hold BOOT, tap RESET, release BOOT."
else
  echo "== nothing recognised on the bus =="
  echo "  Neither the ROM bootloader nor flips-sniffer is enumerating."
  echo "  A dark board with no port is usually a charge-only cable or no power,"
  echo "  not a dead chip. Try a known-good data cable, direct to the Mac."
  echo "  To reach the flasher: hold BOOT, tap RESET, release BOOT."
fi
exit 0
