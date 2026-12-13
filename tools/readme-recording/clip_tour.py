import sys, os, time; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rec import Rec
r = Rec("tour"); r.reset()
# workspace.png, a still that is not in the clip: two notes split side by side, and Backlinks.
r.command("backlink:open"); r.open("Magma viscosity", mode="reading")
r.command("workspace:split-vertical"); r.open("Strombolian eruptions", mode="reading")
r.scroll(1560, x=520); r.scroll(140, x=520); r.scroll(330, x=880); r.idle(0.5); r.still("workspace")
r.command("workspace:close-tab-group"); r.idle(0.3)
r.command("backlink:open"); r.open("Home", mode="live"); r.idle(0.5)
r.frame(2.0)
r.command("markdown:toggle-preview"); r.frame(1.4)
for dy, d in ((380, 1.0), (380, 1.0), (380, 1.0), (380, 1.3)): r.scroll(dy); r.frame(d)
r.click_row("Rocks"); r.frame(0.9)
r.click_row("Scoria"); r.frame(2.0)
for dy, d in ((420, 1.0), (420, 1.0), (420, 1.3)): r.scroll(dy); r.frame(d)
r.command("outline:open"); r.frame(1.3)
r.click(1190, 182); r.frame(1.8)          # outline row: pass 1 guess, corrected from the frame
r.done()
