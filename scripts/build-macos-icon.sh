#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ICONS="$ROOT/desktop/src-tauri/icons"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

cp -R "$ICONS/AppIcon.icon" "$WORK/Icon.icon"
mkdir -p "$WORK/out"
xcrun actool --version || true

for attempt in 1 2 3; do
  rm -rf "$WORK/out"/*
  if xcrun actool "$WORK/Icon.icon" --compile "$WORK/out" \
    --output-format human-readable-text --notices --warnings \
    --output-partial-info-plist "$WORK/out/info.plist" \
    --app-icon Icon --include-all-app-icons --enable-on-demand-resources NO \
    --development-region en --target-device mac --minimum-deployment-target 26.0 \
    --platform macosx </dev/null; then
    break
  fi
  if [ "$attempt" -eq 3 ]; then
    echo "ERROR: actool failed after 3 attempts" >&2
    exit 1
  fi
  echo "WARN: actool attempt ${attempt} failed; resetting ibtoold and retrying..." >&2
  pkill -x ibtoold 2>/dev/null || true
  sleep 2
done

if [ ! -s "$WORK/out/Assets.car" ]; then
  echo "ERROR: actool did not emit a non-empty Assets.car" >&2
  exit 1
fi
plutil -p "$WORK/out/info.plist" 2>/dev/null || true
cp "$WORK/out/Assets.car" "$ICONS/Assets.car"
ls -lh "$ICONS/Assets.car"
