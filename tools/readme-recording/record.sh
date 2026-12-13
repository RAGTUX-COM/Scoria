#!/usr/bin/env bash
# Records the README GIFs: tools/readme-recording/record.sh [wallpaper.png] [clip ...]
# Needs a release build (target/release/scoria) and sway, grim, wf-recorder, ffmpeg, ImageMagick
# and python3 with Pillow on PATH; gifsicle, if it is there, shrinks the real-time clip (on NixOS:
# nix-shell -p sway grim wf-recorder ffmpeg imagemagick gifsicle 'python3.withPackages (ps: [ ps.pillow ])').
# Runs Scoria on a scratch copy of docs/scoria-demo inside a private headless sway session, so
# nothing on the desktop is touched or captured, and writes the GIFs and stills to docs/img/app.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$HERE/../.." && pwd)
export SCORIA_REC_WORK=${SCORIA_REC_WORK:-$(mktemp -d /tmp/scoria-rec.XXXXXX)}
W=$SCORIA_REC_WORK
echo "work dir $W"
# The first argument is the wallpaper if it is a file; with none, wallpaper.py draws one.
if [ -f "${1:-}" ]; then WALLPAPER=$1; shift
elif [ -f "$HERE/wallpaper.png" ]; then WALLPAPER=$HERE/wallpaper.png
else WALLPAPER=$W/wallpaper.png; python3 "$HERE/wallpaper.py" "$WALLPAPER"; fi
# hero goes last: it moves the window and leaves a split behind.
CLIPS=${*:-tour media search editing hero}
export SCORIA_SOCK=/run/user/$(id -u)/scoria-rec.sock
# A solid caret: a frame grabbed in the off half of the blink would show none.
export SCORIA_CARET_BLINK=0
# The app's own settings (window size, last vault) stay out of ~/.config.
export SCORIA_CONFIG_DIR=$W/config
export SWAYSOCK=$W/sway.sock
rm -rf "$W/scoria-demo" "$W/config"; mkdir -p "$W/scoria-demo" "$W/config"; cp -r "$REPO/docs/scoria-demo/." "$W/scoria-demo/"
sed "s|WALLPAPER|$WALLPAPER|" "$HERE/sway.cfg" > "$W/sway.cfg"
cleanup() { python3 "$HERE/ctl.py" quit >/dev/null 2>&1 || true; swaymsg -s "$SWAYSOCK" exit >/dev/null 2>&1 || true; }
trap cleanup EXIT
WLR_BACKENDS=headless WLR_RENDERER=gles2 WLR_LIBINPUT_NO_DEVICES=1 \
  sway -c "$W/sway.cfg" --unsupported-gpu > "$W/sway.log" 2>&1 &
for _ in $(seq 50); do [ -S "$SWAYSOCK" ] && break; sleep 0.2; done
rm -f "$W/wl-display.txt"
swaymsg exec "sh -c 'echo \$WAYLAND_DISPLAY > $W/wl-display.txt'"
for _ in $(seq 50); do [ -s "$W/wl-display.txt" ] && break; sleep 0.2; done
export WAYLAND_DISPLAY=$(cat "$W/wl-display.txt")
rm -f "$SCORIA_SOCK"
# SCORIA_LIBS is the library path for Scoria alone (shell.nix's): exported for everything, it can
# break the capture tools, which come from another nixpkgs and bring their own libraries.
LD_LIBRARY_PATH=${SCORIA_LIBS:-${LD_LIBRARY_PATH:-}} \
  "$REPO/target/release/scoria" "$W/scoria-demo" --control "$SCORIA_SOCK" --note Home > "$W/app.log" 2>&1 &
for _ in $(seq 100); do [ -S "$SCORIA_SOCK" ] && break; sleep 0.2; done
if [ ! -S "$SCORIA_SOCK" ]; then
  echo "scoria never opened $SCORIA_SOCK; last lines of $W/app.log:" >&2
  tail -5 "$W/app.log" >&2
  exit 1
fi
python3 "$HERE/ctl.py" wait_loaded '{"timeout_ms": 60000}' >/dev/null
OUT=$REPO/docs/img/app
for c in $CLIPS; do
  python3 "$HERE/clip_$c.py"
  if [ "$c" = hero ]; then
    # Filmed in real time (live.py), not a step at a time: 20 frames a second, the overlay drawn on.
    python3 "$HERE/compose_live.py" hero "$OUT/hero.gif" 1000 20
    if command -v gifsicle >/dev/null; then
      gifsicle -O3 --lossy=40 "$OUT/hero.gif" -o "$OUT/hero.gif.tmp" && mv "$OUT/hero.gif.tmp" "$OUT/hero.gif"
      echo "hero.gif $(( $(stat -c %s "$OUT/hero.gif") / 1024 )) KB after gifsicle"
    fi
  else
    python3 "$HERE/compose.py" "$c" "$OUT/$c.gif" 1000
  fi
done
