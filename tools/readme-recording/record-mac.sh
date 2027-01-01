#!/usr/bin/env bash
# Records the README GIFs on macOS: tools/readme-recording/record-mac.sh [clip ...]
# The macOS twin of record.sh. Where that one films a private headless sway session, this one
# films the real desktop through mac/scap (ScreenCaptureKit), which captures the desktop's own
# wallpaper and Scoria's windows and nothing else: the window keeps its title bar buttons and its
# shadow, and other windows, the menu bar and the Dock stay out even when they are in front.
# Needs a release build, Screen Recording and Accessibility for the terminal (Accessibility
# brings Scoria to the front and resizes its window), and ffmpeg, ImageMagick, gifsicle and python3 with Pillow on PATH
# (nix-shell -p ffmpeg imagemagick gifsicle 'python3.withPackages (ps: [ ps.pillow ])').
# Scoria's window comes up on the desktop for the length of the run: leave the Mac alone, or the
# window loses focus and its title bar buttons go grey (the clips check, and stop if it has).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$HERE/../.." && pwd)
# A short path: a Unix socket's name is capped at 104 bytes on macOS.
export SCORIA_REC_WORK=${SCORIA_REC_WORK:-$(mktemp -d /tmp/scoria-rec.XXXXXX)}
W=$SCORIA_REC_WORK
echo "work dir $W"
# hero goes last: it resizes the window and leaves a split behind.
CLIPS=${*:-tour media search editing hero}
BIN=${CARGO_TARGET_DIR:-$REPO/target}/release/scoria
[ -x "$BIN" ] || { echo "no release build at $BIN" >&2; exit 1; }
# Apple's swiftc and SDK: a nix-shell points DEVELOPER_DIR and SDKROOT at nixpkgs' older SDK.
# Built from a local copy: on the SMB share swiftc sees the file "modified during the build".
cp "$HERE/mac/scap.swift" "$W/scap.swift"
env -u DEVELOPER_DIR -u SDKROOT -u MACOSX_DEPLOYMENT_TARGET /usr/bin/swiftc -O "$W/scap.swift" -o "$W/scap" 2>&1 \
  | grep -v -e warning: -e '^ *[0-9]* |' -e '^ *|' -e '^$' || true
[ -x "$W/scap" ] || { echo "mac/scap.swift did not build" >&2; exit 1; }
export SCORIA_SCAP=$W/scap
export SCORIA_SOCK=$W/rec.sock
# A solid caret: a frame grabbed in the off half of the blink would show none.
export SCORIA_CARET_BLINK=0
# The app's own settings (window size, last vault) stay out of ~/Library.
export SCORIA_CONFIG_DIR=$W/config
rm -rf "$W/scoria-demo" "$W/config"; mkdir -p "$W/scoria-demo" "$W/config"; cp -r "$REPO/docs/scoria-demo/." "$W/scoria-demo/"
cleanup() { python3 "$HERE/ctl.py" quit >/dev/null 2>&1 || true; }
trap cleanup EXIT
rm -f "$SCORIA_SOCK"
# --new-window: a Scoria already running on this Mac must not take the vault over.
"$BIN" "$W/scoria-demo" --new-window --control "$SCORIA_SOCK" --note Home > "$W/app.log" 2>&1 &
export SCORIA_PID=$!
for _ in $(seq 100); do [ -S "$SCORIA_SOCK" ] && break; sleep 0.2; done
if [ ! -S "$SCORIA_SOCK" ]; then
  echo "scoria never opened $SCORIA_SOCK; last lines of $W/app.log:" >&2
  tail -5 "$W/app.log" >&2
  exit 1
fi
python3 "$HERE/ctl.py" wait_loaded '{"timeout_ms": 60000}' >/dev/null
sleep 1
# The output: the 1536x1024 rectangle that has the window, as it opened, at (68, 62).
export SCORIA_REC_ORIGIN=$("$SCORIA_SCAP" where "$SCORIA_PID" | python3 -c "import json,sys; w=json.load(sys.stdin); print(w['x'] - 68, w['y'] - 62, sep=',')")
echo "output origin $SCORIA_REC_ORIGIN"
# Keep the display awake (and the screen unlocked) for as long as this script runs.
caffeinate -dimsu -w $$ &
OUT=$REPO/docs/img/app
for c in $CLIPS; do
  python3 "$HERE/clip_$c.py"
  [ -n "${SCORIA_REC_SNAP:-}" ] && continue
  if [ "$c" = hero ]; then
    python3 "$HERE/compose_live.py" hero "$OUT/hero.gif" 1000 20
    if command -v gifsicle >/dev/null; then
      gifsicle -O3 --lossy=40 "$OUT/hero.gif" -o "$OUT/hero.gif.tmp" && mv "$OUT/hero.gif.tmp" "$OUT/hero.gif"
      echo "hero.gif $(( $(wc -c < "$OUT/hero.gif") / 1024 )) KB after gifsicle"
    fi
  else
    python3 "$HERE/compose.py" "$c" "$OUT/$c.gif" 1000
  fi
done
