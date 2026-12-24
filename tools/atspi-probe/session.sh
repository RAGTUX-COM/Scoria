#!/usr/bin/env bash
# A private desktop session to read an app's accessibility tree in: a headless
# sway under a D-Bus session of its own, with its own runtime directory, so the
# AT-SPI bus it starts, the "accessibility is on" flag and every window are
# apart from the person's desktop. Nothing here opens a window on their screen,
# talks to their session bus or changes their screen reader settings.
#
#   session.sh start            start sway, the bus and a virtual keyboard, so
#                               the app's window has the keyboard focus
#                               (returns once sway and the bus are up)
#   session.sh on               turn accessibility on in the session: sets
#                               org.a11y.Status.IsEnabled, which is what makes
#                               AccessKit (and so gpui) build a tree at all
#   session.sh off              turn it off again
#   session.sh run <cmd...>     run a command inside the session
#   session.sh dump [args]      run dump.py inside it (see its --help)
#   session.sh stop             stop sway; the bus goes with it
#
# ATSPI_PROBE_DIR names the session's runtime directory (default
# $XDG_RUNTIME_DIR/scoria-atspi). Keep it short: sockets live under it, and a
# Unix socket path is at most 108 bytes. Needs nix (sway, at-spi2-core and
# pygobject come from nixpkgs for the commands that use them).
set -euo pipefail
DIR=${ATSPI_PROBE_DIR:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/scoria-atspi}
HERE=$(cd "$(dirname "$0")" && pwd)

# The session's environment. DISPLAY is unset so nothing falls back to the
# desktop's X server (the AT-SPI launcher would otherwise publish its bus on
# the X root window). GSETTINGS_BACKEND=memory and a config home of its own:
# the launcher mirrors IsEnabled into GSettings, and that must not be the
# person's dconf.
session_env() {
  env -u DISPLAY -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH -u DBUS_SESSION_BUS_ADDRESS -u AT_SPI_BUS_ADDRESS \
    XDG_RUNTIME_DIR="$DIR" XDG_CONFIG_HOME="$DIR/config" GSETTINGS_BACKEND=memory "$@"
}
inside() {
  [ -s "$DIR/dbus.addr" ] || { echo "no session in $DIR; run: $0 start" >&2; exit 2; }
  session_env DBUS_SESSION_BUS_ADDRESS="$(cat "$DIR/dbus.addr")" WAYLAND_DISPLAY="$(cat "$DIR/wayland.name")" \
    SWAYSOCK="$DIR/sway.sock" "$@"
}

case "${1:-}" in
  start)
    mkdir -p "$DIR/config"; chmod 700 "$DIR"
    rm -f "$DIR/dbus.addr" "$DIR/wayland.name"
    cat > "$DIR/sway.cfg" <<EOF
output HEADLESS-1 mode 1600x1000 scale 1
default_border none
focus_follows_mouse no
exec sh -c 'echo "\$WAYLAND_DISPLAY" > "$DIR/wayland.name"; echo "\$DBUS_SESSION_BUS_ADDRESS" > "$DIR/dbus.addr"'
EOF
    # pixman: no GPU is asked of the compositor; the app still renders on its own.
    session_env SWAYSOCK="$DIR/sway.sock" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
      setsid nohup dbus-run-session -- nix-shell -p sway --run "sway -c '$DIR/sway.cfg' --unsupported-gpu" \
      > "$DIR/sway.log" 2>&1 &
    for _ in $(seq 1 120); do [ -s "$DIR/dbus.addr" ] && break; sleep 0.5; done
    [ -s "$DIR/dbus.addr" ] || { echo "sway did not come up; see $DIR/sway.log" >&2; exit 1; }
    # A headless seat has no keyboard, so no window is ever given the
    # keyboard focus, and AccessKit tells a client that an unfocused window
    # has no focused object: every `focused` state would be missing. wtype
    # asked to wait (it types nothing) holds a virtual keyboard on the seat
    # for as long as it runs. One wait is at most 71 minutes (wtype sleeps
    # in 32-bit microseconds, and a longer one wraps to a short one), so it
    # is given a day of them.
    KBD=$(nix-build '<nixpkgs>' -A wtype --no-out-link)/bin/wtype
    # shellcheck disable=SC2046
    inside setsid nohup sh -c 'echo $$ > "$1/keyboard.pid"; shift; exec "$@"' sh "$DIR" "$KBD" \
      $(printf -- '-s 4000000 %.0s' $(seq 24)) > "$DIR/keyboard.log" 2>&1 &
    echo "session up in $DIR (display $(cat "$DIR/wayland.name"))"
    ;;
  on|off)
    [ "$1" = on ] && V=true || V=false
    inside busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b "$V"
    inside busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled
    # The registry is where a client lists the applications from. Left to the
    # accessibility bus it is started through the person's systemd (the bus is
    # a dbus-broker with `--scope user`), where the unit fails beside the
    # desktop's own; so it is run here, inside the session.
    if [ "$V" = true ] && ! { [ -s "$DIR/registryd.pid" ] && kill -0 "$(cat "$DIR/registryd.pid")" 2>/dev/null; }; then
      REG=$(nix-build '<nixpkgs>' -A at-spi2-core --no-out-link)/libexec/at-spi2-registryd
      # `exec` keeps the pid the file names; it does not end with the bus, so
      # `stop` ends it.
      inside setsid nohup sh -c 'echo $$ > "$1/registryd.pid"; exec "$2"' sh "$DIR" "$REG" \
        > "$DIR/registryd.log" 2>&1 &
      sleep 1
    fi
    ;;
  run)
    shift; inside "$@"
    ;;
  dump)
    shift
    Q=; [ $# -gt 0 ] && Q=$(printf ' %q' "$@")
    inside nix-shell -p 'python3.withPackages (p: [ p.pygobject3 ])' at-spi2-core gobject-introspection \
      --run "python3 '$HERE/dump.py'$Q"
    ;;
  stop)
    inside swaymsg exit 2>/dev/null || inside nix-shell -p sway --run 'swaymsg exit' 2>/dev/null || true
    [ -s "$DIR/registryd.pid" ] && kill "$(cat "$DIR/registryd.pid")" 2>/dev/null || true
    [ -s "$DIR/keyboard.pid" ] && kill "$(cat "$DIR/keyboard.pid")" 2>/dev/null || true
    rm -f "$DIR/dbus.addr" "$DIR/wayland.name" "$DIR/registryd.pid" "$DIR/keyboard.pid"
    ;;
  *)
    sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 2
    ;;
esac
