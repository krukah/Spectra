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

echo "== serial ports =="
found=0
for p in $(find /dev -maxdepth 1 -name 'cu.*' 2>/dev/null | sort); do
  case "$p" in
    *Bluetooth*|*debug-console*) continue ;;
  esac
  found=1
  case "$p" in
    *usbmodemflip*)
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
      if [ "$rom_present" -eq 1 ]; then
        echo "      -> ESP32-S2 ROM BOOTLOADER (download mode). Flash here, now."
      else
        echo "      -> unrecognised usbmodem device; could be custom app firmware."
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
else
  echo "== ESP32-S2 ROM bootloader not detected =="
  echo "  Custom app firmware provides no USB CDC, so an absent port is expected"
  echo "  once flips-sniffer is running — it is not proof of a failed flash."
fi
exit 0
