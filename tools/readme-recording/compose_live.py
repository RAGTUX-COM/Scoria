"""live/<clip>/raw.mkv + events.json -> <out>.gif: the film cut to the clip, scaled, with the
shortcut overlay in the band under the window and the pointer drawn where the clip moved it.

The pointer and the keys reach Scoria over the control socket, so the compositor has no cursor
to film and no keyboard to listen to; both are drawn here from the clip's own log."""
import json, os, subprocess, sys
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.environ.get("SCORIA_REC_WORK", HERE)
FONTS = os.path.join(HERE, "..", "..", "crates", "scoria", "assets", "fonts")
clip, out = sys.argv[1], sys.argv[2]
W = int(sys.argv[3]) if len(sys.argv) > 3 else 1000
FPS = float(sys.argv[4]) if len(sys.argv) > 4 else 20   # 100 / FPS must be whole: a GIF counts in centiseconds
d = os.path.join(ROOT, "live", clip)
log = json.load(open(os.path.join(d, "events.json")))
events, win = log["events"], log["win"]
MAC = "p0" in log                           # filmed by mac/scap, not wf-recorder
raw = os.path.join(d, "raw.mov" if MAC else "raw.mkv")

# --- line the log up with the film ----------------------------------------------------------
first = next(e for e in events if e["kind"] in ("keys", "type", "ptr"))
LEAD = 0.7                                  # the idle window before the first key
if MAC:
    # The log and the film share the host clock: film time = log time + (t0 - p0).
    shift = log["t0"] - log["p0"]
    pts = [None, first["t"] + shift]
else:
    # The film's first frame is the idle window; its second is the first thing the clip did.
    pts = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "frame=pts_time",
                          "-of", "csv=p=0", "-read_intervals", "%+8", raw], capture_output=True, text=True).stdout.split()
    pts = [float(p.strip(",")) for p in pts if p.strip(",")]
    shift = pts[1] - first["t"] - 0.03      # film time = log time + shift
start = pts[1] - LEAD
end = next(e["t"] for e in events if e["kind"] == "end") + shift
for e in events: e["t"] = e["t"] + shift - start
dur = end - start

SRC_W, SRC_H = 3072, 2048                   # the headless output, 2x
band_bottom = min(SRC_H, int((win[1] + win[3]) * 2 + 2 * 96))   # crop: the window and a band under it
band_bottom -= band_bottom % 2
H = round(W * band_bottom / SRC_W); H -= H % 2
K = W / (SRC_W / 2)                         # output pixels per logical pixel

# --- the overlay: lines of keycaps ------------------------------------------------------------
# A labelled chord starts a line; an unlabelled one (Enter) and typed letters join the line
# that is showing. A line stays HOLD seconds after its last event.
HOLD, FADE_IN, FADE_OUT = 1.5, 0.08, 0.25
lines = []
for e in events:
    if e["kind"] == "keys":
        cur = lines[-1] if lines else None
        if e.get("label") is None and cur and e["t"] - cur["last"] < HOLD and cur["caps"] != e["caps"]:
            cur["steps"].append((e["t"], ("caps", e["caps"]))); cur["last"] = e["t"]
        elif cur and cur["caps"] == e["caps"] and cur["label"] == e.get("label") and e["t"] - cur["last"] < HOLD and not cur["steps"]:
            cur["last"] = e["t"]; cur["presses"].append(e["t"])
        else:
            lines.append(dict(t=e["t"], last=e["t"], caps=e["caps"], label=e.get("label"), steps=[], presses=[e["t"]]))
    elif e["kind"] == "type" and e["text"]:
        cur = lines[-1] if lines else None
        if not cur or e["t"] - cur["last"] >= HOLD:
            cur = dict(t=e["t"], last=e["t"], caps=None, label=None, steps=[], presses=[]); lines.append(cur)
        cur["steps"].append((e["t"], ("text", e["text"]))); cur["last"] = e["t"]
for i, ln in enumerate(lines):
    ln["until"] = ln["last"] + HOLD
    ln["cut"] = False
    if i + 1 < len(lines) and lines[i + 1]["t"] < ln["until"] + FADE_OUT:
        ln["until"] = min(ln["until"], lines[i + 1]["t"]); ln["cut"] = True   # the next line takes its place

f_cap = ImageFont.truetype(os.path.join(FONTS, "Inter-SemiBold.ttf"), 15)
f_lab = ImageFont.truetype(os.path.join(FONTS, "Inter-Medium.ttf"), 15)
CAP_H, PAD, GAP = 30, 10, 6
INK, DIM, FACE, EDGE, LIT = (245, 240, 236), (200, 188, 180), (38, 34, 33), (92, 82, 78), (255, 87, 33)
GLYPH = {"Enter": "Return ↩", "Tab": "⇥ Tab"} if MAC else {"Enter": "Enter ↵", "Tab": "Tab ⇥", "Shift": "⇧ Shift"}

def items_at(ln, t):
    """What the line shows at t: keycaps, typed text and the label, in order."""
    items = [("cap", GLYPH.get(c, c)) for c in (ln["caps"] or [])]
    typed = None
    for (ts, (kind, v)) in ln["steps"]:
        if ts > t: break
        if kind == "text":
            typed = (typed or "") + v
        else:
            if typed is not None: items.append(("text", typed)); typed = None
            items += [("cap", GLYPH.get(c, c)) for c in v]
    if typed is not None: items.append(("text", typed))
    return items

def draw_line(ln, t):
    items = items_at(ln, t)
    tmp = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    widths = []
    for kind, v in items:
        v = v if kind == "cap" or len(v) <= 28 else "…" + v[-27:]
        widths.append((kind, v, int(tmp.textlength(v.replace(" ", " "), font=f_cap)) + 2 * PAD))
    lab_w = int(tmp.textlength(ln["label"], font=f_lab)) + 14 if ln["label"] else 0
    total = sum(w for _, _, w in widths) + GAP * (len(widths) - 1) + lab_w
    im = Image.new("RGBA", (total + 4, CAP_H + 6), (0, 0, 0, 0)); dr = ImageDraw.Draw(im)
    pressed = any(0 <= t - p < 0.12 for p in ln["presses"])
    x = 2
    for kind, v, w in widths:
        if kind == "cap":
            dr.rounded_rectangle((x, 4, x + w, 4 + CAP_H), 7, fill=(18, 15, 14, 255))          # the key's skirt
            dr.rounded_rectangle((x, 1 + (2 if pressed else 0), x + w, CAP_H - 1 + (2 if pressed else 0)), 7,
                                 fill=FACE + (255,), outline=(LIT if pressed else EDGE) + (255,), width=1)
            dr.text((x + w / 2, CAP_H / 2 + (2 if pressed else 0)), v, font=f_cap, fill=INK + (255,), anchor="mm")
        else:
            dr.rounded_rectangle((x, 2, x + w, CAP_H + 1), 7, fill=(24, 20, 19, 235), outline=(70, 60, 56, 255), width=1)
            dr.text((x + PAD, CAP_H / 2 + 1), v.replace(" ", " "), font=f_cap, fill=(255, 150, 110, 255), anchor="lm")
        x += w + GAP
    if ln["label"]:
        dr.text((x + 8, CAP_H / 2 + 1), ln["label"], font=f_lab, fill=DIM + (255,), anchor="lm")
    return im

def cursor_image(shape):
    s = 4; im = Image.new("RGBA", (28 * s, 28 * s), (0, 0, 0, 0)); dr = ImageDraw.Draw(im)
    if shape == "resize":   # a two-headed diagonal arrow, centred on (14, 14)
        pts = [(5, 5), (12, 5), (9.7, 7.3), (20.7, 18.3), (23, 16), (23, 23), (16, 23), (18.3, 20.7), (7.3, 9.7), (5, 12)]
    else:                   # the arrow, its tip at (4, 3)
        pts = [(4, 3), (4, 20.5), (8.4, 16.6), (11.4, 23.6), (14.2, 22.4), (11.2, 15.6), (17, 15.6)]
    pts = [(x * s, y * s) for x, y in pts]
    dr.polygon(pts, fill=(20, 18, 18, 255)); dr.line(pts + [pts[0]], fill=(255, 255, 255, 255), width=int(1.5 * s), joint="curve")
    dr.polygon(pts, fill=(20, 18, 18, 255), outline=None) if False else None
    return im.resize((28, 28), Image.LANCZOS)
CURSORS = {"arrow": (cursor_image("arrow"), (4, 3)), "resize": (cursor_image("resize"), (14, 14))}

ptr = [e for e in events if e["kind"] == "ptr"]
clicks = [e for e in events if e["kind"] == "click"]
PTR_HOLD = 1.1

def pointer_at(t):
    prev = None
    for e in ptr:
        if e["t"] > t: nxt = e; break
        prev = e
    else: nxt = None
    if prev is None:
        if nxt and nxt["t"] - t < 0.15: return nxt, (0.15 - (nxt["t"] - t)) / 0.15
        return None, 0
    if nxt and nxt["t"] - prev["t"] < 0.2:      # mid-glide: between two logged points
        k = (t - prev["t"]) / max(1e-6, nxt["t"] - prev["t"])
        return dict(prev, x=prev["x"] + (nxt["x"] - prev["x"]) * k, y=prev["y"] + (nxt["y"] - prev["y"]) * k), 1.0
    age = t - prev["t"]
    if nxt and nxt["t"] - t < PTR_HOLD + 1.0: return prev, 1.0     # it is about to move again
    if age < PTR_HOLD: return prev, 1.0
    return prev, max(0.0, 1 - (age - PTR_HOLD) / 0.25)

def paste(frame, im, x, y, alpha):
    if alpha <= 0: return
    if alpha < 1:
        im = im.copy(); im.putalpha(im.getchannel("A").point(lambda a: int(a * alpha)))
    frame.paste(im, (int(round(x)), int(round(y))), im)

# --- film in, frames out ----------------------------------------------------------------------------
dec = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-ss", f"{start:.3f}", "-t", f"{dur:.3f}", "-i", raw,
                        "-vf", f"fps={FPS}:start_time=0,crop={SRC_W}:{band_bottom}:0:0,scale={W}:{H}:flags=lanczos",
                        "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
filt = "split[a][b];[a]palettegen=max_colors=256:stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle"
enc = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}",
                        "-r", str(FPS), "-i", "-", "-vf", filt, "-loop", "0", out], stdin=subprocess.PIPE)
band_y = ((win[1] + win[3]) * K + H) / 2          # the middle of the band under the window
n = 0; total = int(dur * FPS)
held = None

def steady(frame):
    """A lossy film (scap's HEVC) shimmers where nothing moved, and the GIF would then re-dither
    the whole picture every frame: pixels that changed only that little keep the last frame's."""
    global held
    if held is not None:
        moved = ImageChops.difference(frame, held).convert("L").point(lambda v: 255 if v > 10 else 0)
        moved = moved.filter(ImageFilter.MaxFilter(5))
        frame = Image.composite(frame, held, moved)
    held = frame
    return frame.copy()

while True:
    got = dec.stdout.read(W * H * 3)
    if len(got) == W * H * 3: buf = got
    elif n >= total: break                        # the film stops at its last change: hold that frame
    t = n / FPS; n += 1
    frame = Image.frombuffer("RGB", (W, H), buf, "raw", "RGB", 0, 1).copy()
    if MAC: frame = steady(frame)
    for ln in lines:
        if ln["t"] <= t < ln["until"] + (0 if ln["cut"] else FADE_OUT):
            a = min(1.0, (t - ln["t"] + 1 / FPS) / FADE_IN) if t < ln["until"] else 1 - (t - ln["until"]) / FADE_OUT
            im = draw_line(ln, min(t, ln["until"]))
            paste(frame, im, (W - im.width) / 2, band_y - im.height / 2, a)
    for cl in clicks:                             # a ring that opens where a click landed
        k = (t - cl["t"]) / 0.35
        if 0 <= k < 1:
            ring = Image.new("RGBA", (60, 60), (0, 0, 0, 0)); rr = 6 + 18 * k
            ImageDraw.Draw(ring).ellipse((30 - rr, 30 - rr, 30 + rr, 30 + rr), outline=LIT + (int(255 * (1 - k)),), width=3)
            paste(frame, ring, cl["x"] * K - 30, cl["y"] * K - 30, 1.0)
    p, a = pointer_at(t)
    if p:
        im, (hx, hy) = CURSORS["resize" if p.get("shape") == "resize" else "arrow"]
        paste(frame, im, p["x"] * K - hx, p["y"] * K - hy, a)
    enc.stdin.write(frame.tobytes())
enc.stdin.close(); enc.wait(); dec.wait()
print(out, os.path.getsize(out) // 1024, "KB,", n, "frames,", f"{n / FPS:.1f} s at {FPS} fps, {W}x{H}")
