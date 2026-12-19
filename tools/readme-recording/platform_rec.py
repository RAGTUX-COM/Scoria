"""Where a recording runs: a private headless sway session on Linux (record.sh), or the real
desktop on macOS (record-mac.sh), filmed through mac/scap, which captures the wallpaper and
Scoria's own windows and nothing else.

Both present the clips with the same "output": 1536x1024 logical pixels at 2x, the window placed
in it at the clip's (x, y). On macOS that output is a rectangle of the display that record-mac.sh
fixes once, from where the window first opened (centred under the menu bar), so that the window
sits at (68, 62) in it as it does in sway.cfg: SCORIA_REC_ORIGIN, "x,y" in points."""
import json, os, subprocess, sys, time

MAC = sys.platform == "darwin"
OUT_W, OUT_H = 1536, 1024
# The shortcut modifier: Mod is Cmd on macOS, Ctrl elsewhere, and the keycaps say so.
MOD = "cmd" if MAC else "ctrl"
MOD_CAP = "⌘" if MAC else "Ctrl"
SHIFT_CAP = "⇧" if MAC else "Shift"
CTRL_CAP = "⌃" if MAC else "Ctrl"

SCAP = os.environ.get("SCORIA_SCAP", "")
PID = os.environ.get("SCORIA_PID", "")


def scap(*args, capture=True):
    r = subprocess.run([SCAP, args[0], PID, *map(str, args[1:])], capture_output=capture, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"scap {args[0]}: {r.stderr.strip()}")
    return r.stdout


def where():
    """The main window's frame on the display, and the display's, in points."""
    return json.loads(scap("where"))


def origin():
    """Where the output's top-left corner is on the display."""
    x, y = os.environ["SCORIA_REC_ORIGIN"].split(",")
    return float(x), float(y)


def region():
    o = origin()
    return (o[0], o[1], OUT_W, OUT_H)


def shot(path):
    scap("shot", *region(), path)


def place(x, y, w, h):
    """Puts the window at (x, y) of the output, w by h. Needs Accessibility, unless the window
    is already there."""
    o = origin(); f = where()
    now = (f["x"] - o[0], f["y"] - o[1], f["w"], f["h"])
    if all(abs(a - b) <= 1 for a, b in zip(now, (x, y, w, h))):     # macOS rounds a point now and then
        return
    scap("size", o[0] + x, o[1] + y, w, h)


def front(ctl):
    """Makes Scoria the active app, so its title bar buttons are in colour and not grey, and
    refuses to go on when macOS will not let it: a locked screen, or someone using the Mac."""
    if not MAC: return
    for _ in range(10):
        if ctl.call("window")["active"]: return
        scap("front"); time.sleep(0.3)
    raise RuntimeError("Scoria's window will not become active: is the Mac locked, or in use?")


def film(path):
    """Starts filming the output; returns the process, which stops when its stdin is closed."""
    p = subprocess.Popen([SCAP, "film", PID, *map(str, region()), path],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    line = p.stdout.readline()
    if "started" not in line:
        raise RuntimeError("scap film did not start")
    return p
