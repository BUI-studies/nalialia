#!/usr/bin/env bash
# Spike: launch target/spike/nalialia-spike.app through LaunchServices (so the
# app, not the terminal, owns the macOS permissions), wait for it, show output.
#
#   scripts/spike-run.sh [seconds]
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$HOME/Desktop/nalialia-spike"
mkdir -p "$OUT"
rm -f "$OUT/log.txt"

open -W --stdout "$OUT/log.txt" --stderr "$OUT/log.txt" \
  "$ROOT/target/spike/nalialia-spike.app" --args "${1:-15}" "$OUT"

if [[ -s "$OUT/log.txt" ]]; then
  cat "$OUT/log.txt"
else
  echo "No output: the app was probably blocked by Gatekeeper."
  echo "Open System Settings -> Privacy & Security -> Open Anyway, then run this again."
fi
