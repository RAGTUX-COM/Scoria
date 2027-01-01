"""The README's first recording: half a minute of Scoria in real time, mostly from the keyboard.
Tabs opened from the quick switcher and flicked through, a tab dragged along the strip, a split
from the command palette, the divider and the window resized, a search typed and a hit opened,
a link completed in Live Preview, and the graph. compose_live.py draws the shortcuts under it."""
import sys, os, shutil, time; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from live import Live, plat

SNAP = os.environ.get("SCORIA_REC_SNAP")          # stills at each stage instead of a film
WIN = (68, 40, 1400, 850)                         # leaves a band under the window for the overlay
r = Live("hero", WIN)
def snap(name):
    if SNAP: r.idle(0.2); r.snap(name)

# --- off camera: one tab on Home, Files showing, the right sidebar shut -------------------
REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
VAULT = r.state(rows=1)["vault"]["root"]
NOTE = "Processes/Magma viscosity.md"                # the clip types into this one; autosave writes it
shutil.copyfile(os.path.join(REPO, "docs", "scoria-demo", NOTE), os.path.join(VAULT, NOTE)); time.sleep(1.0)
for _ in range(8):
    if len(r.state(rows=1)["groups"]["items"]) <= 1: break
    r.call("command", id="workspace:close-tab-group"); r.idle(0.1)
r.call("open", name="Home", mode="reading"); r.call("command", id="workspace:close-others")
r.call("command", id="global-search:open"); r.idle(0.2)       # the pane keeps its last query
r.call("keys", keys=[f"{plat.MOD}-a", "backspace"]); r.idle(0.2)
r.call("command", id="file-explorer:open")
if r.state(rows=1)["docks"]["right"]["visible"]: r.call("command", id="app:toggle-right-sidebar")
r.call("focus", set="reading"); r.idle(0.6)
dock = r.state(rows=1)["docks"]["left"]["width"]
LEFT = 44 + dock                                  # where the main area starts: the ribbon, then the sidebar
TAB_Y = 20

if not SNAP: r.start()

# --- tabs from the quick switcher ---------------------------------------------------------
for name in ("strom", "pum"):
    r.chord([plat.MOD_CAP, "T"], f"{plat.MOD}-t", "New tab", after=0.35)
    r.chord([plat.MOD_CAP, "O"], f"{plat.MOD}-o", "Quick switcher", after=0.35)
    r.type(name, cps=14, after=0.3)
    r.chord(["Enter"], "enter", after=0.75)
    if SNAP: print(r.state(rows=1)["file"]["path"])
snap("a-tabs")
for i in range(5):
    r.chord([plat.CTRL_CAP, "Tab"], "ctrl-tab", "Next tab", after=0.32)
r.pause(0.4)
snap("b-cycled")

# --- a tab dragged to the front of the strip ----------------------------------------------
r.label(["Drag"], "Move a tab")
r.drag(LEFT + 7 + 500, TAB_Y, LEFT + 7 + 40, TAB_Y + 2, dur=0.6)
snap("c-moved")

# --- a split from the command palette, a note in it, the divider --------------------------
r.chord([plat.MOD_CAP, "P"], f"{plat.MOD}-p", "Command palette", after=0.4)
r.type("split right", cps=18, after=0.35)
snap("d-palette")
r.chord(["Enter"], "enter", after=0.6)
r.chord([plat.MOD_CAP, "O"], f"{plat.MOD}-o", "Quick switcher", after=0.3)
r.type("magma", cps=14, after=0.3)
r.chord(["Enter"], "enter", after=0.7)
snap("e-split")

# --- Live Preview: a link completed as it is typed ------------------------------------------
r.label(["Click"], "Live Preview")
r.click(LEFT + 863, 471, after=0.3)               # the end of the first paragraph
r.type(" Compare [[", cps=18, after=0.5)
r.type("teph", cps=10, after=0.6)
snap("e2-popup")
r.chord(["Enter"], "enter", after=0.9)
snap("e3-link")
mid = LEFT + (WIN[2] - LEFT) / 2 + 3
r.label(["Drag"], "Resize the split")
r.drag(mid, 430, mid - 60, 430, dur=1.1, via=[(mid - 230, 430), (mid + 120, 430)])
snap("f-divider")

# --- the window itself ---------------------------------------------------------------------
r.label(["Drag"], "Resize the window")
r.resize(1040, 660, dur=0.9, after=0.25)
snap("g-small")
r.resize(WIN[2], WIN[3], dur=0.8, after=0.5)

# --- search ----------------------------------------------------------------------------------
r.chord([plat.MOD_CAP, plat.SHIFT_CAP, "F"], f"{plat.MOD}-shift-f", "Search the vault", after=0.4)
r.type("vesicularity", cps=16, after=0.9)
snap("h-search")
r.label(["Click"], "Open a match")
r.click(190, 200, after=1.0)
snap("i-hit")

# --- reading: the wheel down a long note ----------------------------------------------------
r.label(["Wheel"], "Scroll")
r.glide(mid + 200, 480, dur=0.3)
r.scroll(1500, dur=1.4, after=0.2)
r.scroll(-1500, dur=0.9, after=0.4)
snap("j-scrolled")

# --- the graph ----------------------------------------------------------------------------------
r.chord([plat.MOD_CAP, "G"], f"{plat.MOD}-g", "Graph view", after=3.0)
snap("k-graph")

if not SNAP: r.stop(tail=0.5)
r.place(68, 62, 1400, 900)                        # where sway.cfg put the window, for the other clips
