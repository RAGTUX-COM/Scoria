#!/usr/bin/env bash
# Start a built scoria and fail if it does not come up. CI runs this after building the app on
# each of its three runners (.github/workflows/ci.yml and release.yml); it runs the same on a
# developer's machine.
#
#   tools/ci/launch-check.sh target/release/scoria
#
# Three checks:
#
#   1. `--help` and `--version` print and exit 0. On Windows scoria.exe is a GUI-subsystem
#      program (no console window), which must still write to a redirected stdout: the output
#      is captured into a file and must hold the usage text, so output that vanishes fails here.
#      This script runs under bash on every runner, which waits for a GUI-subsystem child; a
#      PowerShell step would not wait for it and would not capture its output at all.
#   2. The app starts on a throwaway vault, binds its control socket, opens a note and paints
#      it, and quits through the socket with exit 0 (crates/scoria-control/examples/launch_check.rs).
#   3. Edits are not lost (crates/scoria-control/examples/smoke_check.rs): fifteen more starts (fourteen on Windows),
#      driven over the socket. Ctrl+Q straight after typing saves the note and the layout, and
#      straight after moving a card the canvas; another program's write under unsaved typing is
#      merged, or on the same line kept apart with the file left as written; a quit that could
#      save such edits nowhere is refused, also when asked twice at once; a config file another
#      program rewrote keeps what it wrote when a setting is changed in the app; a rename, a move,
#      a folder's rename and a delete to .trash straight after typing take the typing along; a
#      click into a pane whose note was deleted outside does not crash; a kept canvas's edits
#      follow its rename; a failed save stays listed and is written once the file allows it; a
#      note in the pane that is not active takes a link rewrite and another program's write.
#      And a vault that arrives with a .git folder runs no Git, and so no program that folder
#      names, until that is allowed.
#
# Linux runners have no display and no GPU, so on Linux the app runs on Xvfb with lavapipe
# (Mesa's software Vulkan) and openbox: without a window manager gpui's X11 backend maps the
# window but never starts its frame loop, so nothing is drawn. While the window is up the X
# server's pixels are read back and must hold more than a blank screen's colors. Needs xvfb,
# openbox, x11-apps (xwd), imagemagick and mesa-vulkan-drivers; SCORIA_LAUNCH_DISPLAY=native
# skips all of that and uses the display you already have.
#
# macOS and Windows runners have a window server and a software or virtual GPU (WARP on
# Windows, the paravirtual Metal device on macOS), so the app runs there as it is.
set -euo pipefail

binary=${1:?usage: launch-check.sh <path to the scoria binary>}
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) os=windows; [ -f "$binary" ] || binary="$binary.exe" ;;
    Darwin) os=macos ;;
    *) os=linux ;;
esac
[ -f "$binary" ] || { echo "launch-check: no binary at $binary" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# ---- 1. --help and --version --------------------------------------------------------------
"$binary" --help >"$work/help.txt" 2>&1 || { echo "launch-check: --help exited $?" >&2; cat "$work/help.txt"; exit 1; }
if ! grep -q '^Usage:' "$work/help.txt"; then
    echo "launch-check: --help printed no usage ($(wc -c <"$work/help.txt") bytes):" >&2
    cat "$work/help.txt" >&2
    exit 1
fi
"$binary" --version >"$work/version.txt" 2>&1
grep -q '^scoria [0-9]' "$work/version.txt" || { echo "launch-check: --version printed:" >&2; cat "$work/version.txt" >&2; exit 1; }
echo "launch-check: --help ($(wc -l <"$work/help.txt") lines) and --version ($(cat "$work/version.txt")) print"

# ---- 2. start, paint, quit ----------------------------------------------------------------
run_check() {
    cargo run --locked --quiet -p scoria-control --example launch_check -- "$binary" --timeout 240 "$@"
}

# ---- 3. edits are not lost ----------------------------------------------------------------
run_smoke() {
    cargo run --locked --quiet -p scoria-control --example smoke_check -- "$binary" --timeout 240
}

if [ "$os" != linux ] || [ "${SCORIA_LAUNCH_DISPLAY:-}" = native ]; then
    run_check
    run_smoke
    exit 0
fi

display=:93
Xvfb "$display" -screen 0 1280x800x24 -nolisten tcp >"$work/xvfb.log" 2>&1 &
xvfb=$!
cleanup() {
    kill "$wm" "$xvfb" 2>/dev/null || true
    rm -rf -- "$work"
}
wm=
trap cleanup EXIT
export DISPLAY=$display
unset WAYLAND_DISPLAY
for _ in $(seq 1 50); do [ -S "/tmp/.X11-unix/X${display#:}" ] && break; sleep 0.2; done
openbox >"$work/openbox.log" 2>&1 &
wm=$!
sleep 1

# Mesa's software Vulkan, so the check does not depend on what the runner happens to have.
for icd in /usr/share/vulkan/icd.d/lvp_icd.*.json /run/opengl-driver/share/vulkan/icd.d/lvp_icd.*.json; do
    if [ -f "$icd" ]; then
        export VK_ICD_FILENAMES=$icd VK_DRIVER_FILES=$icd
        break
    fi
done
echo "launch-check: Xvfb $display, openbox, Vulkan ICD ${VK_ICD_FILENAMES:-none named, the loader picks}"

# Read back what the X server shows: a window that drew its note has hundreds of colors (text is
# antialiased), an empty screen one and openbox's frame a handful.
cat >"$work/pixels.sh" <<EOF
#!/usr/bin/env bash
set -euo pipefail
xwd -root -silent -display $display > "$work/screen.xwd"
im=\$(command -v magick || command -v convert)
colors=\$("\$im" "xwd:$work/screen.xwd" -format %k info:)
echo "launch-check: the screen holds \$colors colors"
[ "\$colors" -gt 200 ]
EOF
chmod +x "$work/pixels.sh"
run_check --before-quit "$work/pixels.sh"
run_smoke
