#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 1 ] || [ -z "${1:-}" ]; then
  echo "Usage: $0 <path/to/file.dmg>" >&2
  exit 1
fi

DMG_PATH="$1"
if [ ! -f "$DMG_PATH" ]; then
  echo "ERROR: DMG file not found: $DMG_PATH" >&2
  exit 1
fi

MNT=""
cleanup() {
  if [ -n "${MNT:-}" ] && [ -d "$MNT" ]; then
    hdiutil detach "$MNT" -force >/dev/null 2>&1 || true
    rmdir "$MNT" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

MNT="$(mktemp -d)"
echo "Verifying DMG: $DMG_PATH"
echo "Mounting read-only at: $MNT"
hdiutil attach -readonly -nobrowse -mountpoint "$MNT" "$DMG_PATH"

echo "=== DMG root listing ($MNT) ==="
ls -la "$MNT"

APP_DIR="$MNT/Profile Isolator.app"
if [ ! -d "$APP_DIR" ]; then
  echo "ERROR: Expected app bundle directory missing: $APP_DIR" >&2
  exit 1
fi

if [ ! -f "$APP_DIR/Contents/_CodeSignature/CodeResources" ]; then
  echo "ERROR: Expected sealed bundle signature missing: $APP_DIR/Contents/_CodeSignature/CodeResources" >&2
  exit 1
fi

echo "=== Verifying .app code signature ==="
codesign --verify --deep --strict --verbose=2 "$APP_DIR"
codesign -dv "$APP_DIR" 2>&1 || true

PI_BIN="$APP_DIR/Contents/MacOS/pi"
if [ ! -f "$PI_BIN" ] || [ ! -s "$PI_BIN" ]; then
  echo "ERROR: Expected non-empty pi CLI binary missing: $PI_BIN" >&2
  exit 1
fi
if [ ! -x "$PI_BIN" ]; then
  echo "ERROR: Expected pi CLI binary to be executable: $PI_BIN" >&2
  exit 1
fi
echo "OK: pi CLI ($(wc -c < "$PI_BIN" | tr -d ' ') bytes)"
if [ "$(uname -m)" = "arm64" ] && [[ "$DMG_PATH" == *aarch64* ]]; then
  PI_VERSION="$("$PI_BIN" --version)"
  if [ -z "$PI_VERSION" ]; then
    echo "ERROR: pi CLI --version returned empty output" >&2
    exit 1
  fi
  echo "OK: pi CLI version: ${PI_VERSION}"
fi

ASSETS_CAR="$APP_DIR/Contents/Resources/Assets.car"
if [ ! -f "$ASSETS_CAR" ] || [ ! -s "$ASSETS_CAR" ]; then
  echo "ERROR: Expected non-empty macOS 26 Assets.car missing: $ASSETS_CAR" >&2
  exit 1
fi
echo "OK: Assets.car ($(wc -c < "$ASSETS_CAR" | tr -d ' ') bytes)"

INFO_PLIST="$APP_DIR/Contents/Info.plist"
ICON_NAME="$(plutil -extract CFBundleIconName raw "$INFO_PLIST" 2>/dev/null || true)"
if [ -z "$ICON_NAME" ]; then
  echo "ERROR: Expected CFBundleIconName missing in $INFO_PLIST" >&2
  exit 1
fi
echo "OK: Info.plist CFBundleIconName=${ICON_NAME}"

ICON_FILE="$(plutil -extract CFBundleIconFile raw "$INFO_PLIST" 2>/dev/null || true)"
if [ -z "$ICON_FILE" ]; then
  echo "ERROR: Expected CFBundleIconFile missing in $INFO_PLIST (macOS 11-15 fallback)" >&2
  exit 1
fi
ICON_FILE_BASE="${ICON_FILE%.icns}"
ICNS_PATH="$APP_DIR/Contents/Resources/${ICON_FILE_BASE}.icns"
if [ ! -f "$ICNS_PATH" ] || [ ! -s "$ICNS_PATH" ]; then
  echo "ERROR: Expected fallback icon missing or empty: $ICNS_PATH (CFBundleIconFile=${ICON_FILE})" >&2
  exit 1
fi
echo "OK: Info.plist CFBundleIconFile=${ICON_FILE} ($(wc -c < "$ICNS_PATH" | tr -d ' ') bytes)"

APPLICATIONS_LINK="$MNT/Applications"
if [ ! -L "$APPLICATIONS_LINK" ]; then
  echo "ERROR: Expected /Applications symlink missing: $APPLICATIONS_LINK" >&2
  exit 1
fi
LINK_TARGET="$(readlink "$APPLICATIONS_LINK")"
if [ "$LINK_TARGET" != "/Applications" ]; then
  echo "ERROR: Expected $APPLICATIONS_LINK -> /Applications, got: $LINK_TARGET" >&2
  exit 1
fi

BG_FILE="$MNT/.background/background.png"
if [ ! -f "$BG_FILE" ] || [ ! -s "$BG_FILE" ]; then
  echo "ERROR: Expected non-empty DMG background missing: $BG_FILE" >&2
  exit 1
fi

DS_STORE="$MNT/.DS_Store"
if [ ! -f "$DS_STORE" ] || [ ! -s "$DS_STORE" ]; then
  echo "ERROR: Expected non-empty .DS_Store missing (Finder styling was likely skipped): $DS_STORE" >&2
  exit 1
fi

python3 - "$DS_STORE" "$BG_FILE" <<'PY'
import os
import sys

ds_store_path, bg_path = sys.argv[1], sys.argv[2]

ds_size = os.path.getsize(ds_store_path)
bg_size = os.path.getsize(bg_path)
print(f".DS_Store size: {ds_size} bytes")
print(f".background/background.png size: {bg_size} bytes")

with open(ds_store_path, "rb") as f:
    data = f.read()

required_tokens = [
    "background.png",
    "Profile Isolator.app",
    "Applications",
]

missing = []
for token in required_tokens:
    ascii_hit = token.encode("ascii") in data
    utf16be_hit = token.encode("utf-16-be") in data
    if not (ascii_hit or utf16be_hit):
        missing.append(token)
    else:
        encodings = [
            enc
            for enc, hit in (("ascii", ascii_hit), ("utf-16-be", utf16be_hit))
            if hit
        ]
        print(f"OK: .DS_Store contains {token!r} ({', '.join(encodings)})")

if missing:
    print(
        f"ERROR: .DS_Store is missing expected Finder metadata tokens: {missing}",
        file=sys.stderr,
    )
    sys.exit(1)
PY

echo "DMG verification passed: $DMG_PATH"
