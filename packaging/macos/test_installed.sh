#!/bin/bash
# Install from the finished .dmg, hide Homebrew, open the app the way a user
# does, and run the native self-test in the installed copy.
#   test_installed.sh FILE.dmg MEDIA OUT_DIR
set -euo pipefail
DMG=$1
mkdir -p "$3"
MEDIA=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
OUT=$(cd "$3" && pwd)
APP="/Applications/Alur Studio.app"

shot() {
  screencapture -x "$OUT/$1.png" || { echo "screencapture failed"; return 0; }
  sips -Z 960 "$OUT/$1.png" --out "$OUT/small.png" >/dev/null
  echo "$1-BASE64-BEGIN"; base64 -i "$OUT/small.png"; echo "$1-BASE64-END"
}

hdiutil attach "$DMG" -nobrowse -mountpoint /tmp/alur-dmg >/dev/null
ls -la /tmp/alur-dmg
rm -rf "$APP"
ditto "/tmp/alur-dmg/Alur Studio.app" "$APP"
hdiutil detach /tmp/alur-dmg >/dev/null
codesign --verify --deep --strict "$APP"
du -sh "$APP"
echo "Gatekeeper without a certificate (rejected is expected):"
spctl -a -t exec -vv "$APP" 2>&1 || true

# nothing from Homebrew can help the app now
sudo mv /opt/homebrew /opt/homebrew.hidden
trap 'sudo mv /opt/homebrew.hidden /opt/homebrew' EXIT
if PATH=/usr/bin:/bin:/usr/sbin:/sbin command -v ffmpeg; then echo "ffmpeg is still there"; exit 1; fi

# 1. open it like a double click and close it again
open "$APP"
for _ in $(seq 1 60); do PID=$(pgrep -f "$APP/Contents/MacOS/alur-app" || true); [ -n "$PID" ] && break; sleep 1; done
[ -n "$PID" ] || { echo "did not start"; exit 1; }
sleep 8
kill -0 "$PID" || { echo "closed by itself"; exit 1; }
shot START
kill "$PID"; sleep 2

# 2. import, proxy, playback, export in three codecs, all six screens
open -n --env ALUR_VIEWER_SELFTEST="$OUT/report.json" --env ALUR_SELFTEST_MEDIA="$MEDIA" "$APP"
for _ in $(seq 1 300); do { [ -f "$OUT/report.hold" ] || [ -f "$OUT/report.json" ]; } && break; sleep 1; done
if [ -f "$OUT/report.hold" ]; then
  sleep 2
  shot SELFTEST
  lsof -Fn -p "$(pgrep -f "$APP/Contents/MacOS/alur-app" | tail -1)" | sed -n 's/^n//p' | grep '\.dylib$' | sort -u > "$OUT/loaded.txt" || true
fi
for _ in $(seq 1 60); do [ -f "$OUT/report.json" ] && break; sleep 1; done
cat "$OUT/report.json"; echo
grep -q '"ok": true' "$OUT/report.json"
grep -q "\"$APP/Contents/MacOS/ffmpeg\"" "$OUT/report.json"
echo "loaded libraries:"; cat "$OUT/loaded.txt"
grep -q "^$APP/Contents/Frameworks/libavcodec" "$OUT/loaded.txt"
if grep -v -e "^$APP/" -e '^/usr/lib/' -e '^/System/' -e '^/private/var/' -e '^/Library/Apple/' "$OUT/loaded.txt"; then
  echo "loads something that the package does not carry"; exit 1
fi
echo "OK: install, open, edit and export work without Homebrew on this Mac"
