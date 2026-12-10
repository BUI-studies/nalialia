#!/usr/bin/env bash
# Spike: wrap the capture example in a minimal .app to test macOS permissions
# (TCC) and Gatekeeper with a self-signed, non-notarized signature.
#
#   scripts/spike-macos-app.sh <version> <cert|adhoc> [--quarantine]
#
# cert   signs with the nalialia identity (SHA-1 in $NALIALIA_SIGN_ID) from
#        $NALIALIA_KEYCHAIN; adhoc signs with "-" for comparison.
# --quarantine marks the bundle as downloaded, to see the real Gatekeeper flow.
# Output: target/spike/nalialia-spike.app
set -euo pipefail

VERSION="${1:?version}"
MODE="${2:?cert|adhoc}"
QUARANTINE="${3:-}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/target/spike/nalialia-spike.app"

cargo build --release -q -p nalialia-capture --example record --manifest-path "$ROOT/Cargo.toml"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp "$ROOT/target/release/examples/record" "$APP/Contents/MacOS/record"
# Sealed resource that differs per version, so every "update" gets a new
# code signature (cdhash), like a real release would.
mkdir -p "$APP/Contents/Resources"
printf 'nalialia-spike %s\n' "$VERSION" > "$APP/Contents/Resources/version.txt"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>app.nalialia.spike</string>
  <key>CFBundleName</key><string>nalialia-spike</string>
  <key>CFBundleExecutable</key><string>record</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.2</string>
  <key>LSUIElement</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>nalialia transcribes what you say in meetings.</string>
  <key>NSAudioCaptureUsageDescription</key><string>nalialia transcribes what other meeting participants say.</string>
</dict></plist>
PLIST

ENT="$ROOT/target/spike/entitlements.plist"
cat > "$ENT" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>com.apple.security.device.audio-input</key><true/>
</dict></plist>
PLIST

case "$MODE" in
  cert)  codesign --force --options runtime --entitlements "$ENT" \
           --keychain "${NALIALIA_KEYCHAIN:?}" -s "${NALIALIA_SIGN_ID:?}" "$APP" ;;
  adhoc) codesign --force --options runtime --entitlements "$ENT" -s - "$APP" ;;
  *) echo "mode must be cert or adhoc" >&2; exit 2 ;;
esac

if [[ "$QUARANTINE" == "--quarantine" ]]; then
  xattr -w com.apple.quarantine "0083;$(printf '%x' "$(date +%s)");Safari;" "$APP"
fi

codesign -d -r- "$APP" 2>&1 | tail -1
echo "built $APP ($VERSION, $MODE${QUARANTINE:+, quarantined})"
