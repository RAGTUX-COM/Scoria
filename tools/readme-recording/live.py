"""Records a clip in real time: wf-recorder films the headless output while the clip drives
Scoria over the control socket, and every key, typed letter and pointer move is logged with its
time, so that compose_live.py can draw the shortcut overlay and the pointer on the film
afterwards. Writes $SCORIA_REC_WORK/live/<clip>/raw.mkv and events.json.

Nothing here waits for the app beyond the pauses a person would leave: the film shows how fast
Scoria answers, so the clip must not hide a slow answer behind a wait_idle."""
import json, os, signal, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ctl import Ctl

ROOT = os.environ.get("SCORIA_REC_WORK", os.path.dirname(os.path.abspath(__file__)))
OUTPUT = "HEADLESS-1"


def ease(t):
    return t * t * (3 - 2 * t)


class Live:
    def __init__(self, clip, win=(68, 62, 1400, 900)):
        self.c = Ctl()
        self.dir = os.path.join(ROOT, "live", clip)
        os.makedirs(self.dir, exist_ok=True)
        self.events = []
        self.proc = None
        self.t0 = None
        self.win = list(win)            # x, y, width, height of the window on the output
        self.px, self.py = 700.0, 450.0  # the pointer, window-local
        self.place(*win)

    # --- the film ------------------------------------------------------
    def start(self):
        raw = os.path.join(self.dir, "raw.mkv")
        if os.path.exists(raw): os.remove(raw)
        self.proc = subprocess.Popen(
            ["wf-recorder", "-o", OUTPUT, "-f", raw, "-c", "libx264rgb", "-p", "crf=0", "-p", "preset=ultrafast"],
            stdout=subprocess.DEVNULL, stderr=open(os.path.join(self.dir, "wf-recorder.log"), "w"))
        self.t0 = time.monotonic()
        # wf-recorder films damage: one frame as it starts, then nothing until the window
        # changes. The pause makes the clip's first event the film's second frame, which is
        # how compose_live.py lines the log up with the film.
        time.sleep(1.5)

    def stop(self, tail=1.0):
        time.sleep(tail)
        self.ev("end")
        time.sleep(0.3)
        self.proc.send_signal(signal.SIGINT)
        for i in range(100):
            # wf-recorder leaves on the frame after the signal, and a still window sends none:
            # nudge the output until it has gone.
            try: self.proc.wait(timeout=0.2); break
            except subprocess.TimeoutExpired:
                self.sway(f'[app_id="scoria"] move position {self.win[0] + (i + 1) % 2} {self.win[1]}')
        else: self.proc.kill()
        self.sway(f'[app_id="scoria"] move position {self.win[0]} {self.win[1]}')
        json.dump({"win": self.win, "events": self.events}, open(os.path.join(self.dir, "events.json"), "w"))
        print(f"{len(self.events)} events, {self.now():.1f} s in {self.dir}")

    def now(self):
        return time.monotonic() - self.t0 if self.t0 else 0.0

    def ev(self, kind, **kw):
        if self.t0 is not None:
            self.events.append(dict(t=round(self.now(), 4), kind=kind, **kw))

    def pause(self, s):
        time.sleep(s)

    # --- off camera ------------------------------------------------------
    def call(self, method, **params):
        return self.c.call(method, **params)

    def idle(self, settle=0.25):
        self.c.call("wait_idle", frames=2, timeout_ms=3000); time.sleep(settle)

    def state(self, **kw):
        return self.c.call("state", **kw)

    def sway(self, cmd):
        subprocess.run(["swaymsg", cmd], check=True, capture_output=True)

    def place(self, x, y, w, h):
        self.win = [x, y, w, h]
        self.sway(f'[app_id="scoria"] resize set {w} {h}, move position {x} {y}')

    def snap(self, name):
        """A still of the output, for working out coordinates while writing a clip."""
        path = os.path.join(self.dir, name + ".png")
        subprocess.run(["grim", "-o", OUTPUT, path], check=True)
        return path

    # --- keys ------------------------------------------------------------
    def chord(self, caps, stroke, label=None, after=0.5):
        """Presses one shortcut: `caps` is what the overlay shows, `stroke` what gpui gets."""
        self.ev("keys", caps=caps, label=label)
        r = self.c.call("keys", keys=[stroke])
        time.sleep(after)
        return r

    def type(self, text, cps=16, after=0.4, show=True):
        """Types text a letter at a time, at `cps` letters a second."""
        for ch in text:
            self.ev("type", text=ch if show else "")
            self.c.call("type", text=ch)
            time.sleep(1.0 / cps)
        time.sleep(after)

    def label(self, caps, label=None):
        """Shows a caption without pressing anything: what a pointer gesture is doing."""
        self.ev("keys", caps=caps, label=label)

    # --- pointer ---------------------------------------------------------
    def _move(self, x, y, down=False):
        self.px, self.py = x, y
        self.c.call("mouse", action="move", x=x, y=y)
        self.ev("ptr", x=round(self.win[0] + x, 1), y=round(self.win[1] + y, 1), down=down)

    def glide(self, x, y, dur=0.35, down=False):
        x0, y0 = self.px, self.py
        n = max(2, int(dur * 60))
        for i in range(1, n + 1):
            t = ease(i / n)
            self._move(x0 + (x - x0) * t, y0 + (y - y0) * t, down)
            time.sleep(dur / n)

    def click(self, x, y, after=0.5, **kw):
        self.glide(x, y)
        time.sleep(0.08)
        self.ev("click", x=self.win[0] + x, y=self.win[1] + y)
        self.c.call("click", x=x, y=y, **kw)
        time.sleep(after)

    def drag(self, x0, y0, x1, y1, dur=0.7, hold=0.18, after=0.4, via=None):
        """Presses at one point, glides to another (through `via` points) and lets go."""
        self.glide(x0, y0)
        time.sleep(0.1)
        self.c.call("mouse", action="down", x=x0, y=y0)
        self.ev("ptr", x=self.win[0] + x0, y=self.win[1] + y0, down=True)
        time.sleep(hold)
        pts = list(via or []) + [(x1, y1)]
        for (x, y) in pts:
            self.glide(x, y, dur / len(pts), down=True)
        time.sleep(hold)
        self.c.call("mouse", action="up", x=x1, y=y1)
        self.ev("ptr", x=self.win[0] + x1, y=self.win[1] + y1, down=False)
        time.sleep(after)

    def scroll(self, dy, dur=0.8, x=None, y=None, after=0.3, dx=0):
        """Wheels `dy` pixels further down the content (dx: right) over `dur` seconds."""
        x = self.px if x is None else x; y = self.py if y is None else y
        n = max(1, int(dur * 60)); done = 0.0; donex = 0.0
        for i in range(1, n + 1):
            t = ease(i / n)
            self.c.call("scroll", x=x, y=y, dx=-(dx * t - donex), dy=-(dy * t - done), unit="pixels")
            done, donex = dy * t, dx * t
            time.sleep(dur / n)
        time.sleep(after)

    def resize(self, w, h, dur=0.9, after=0.3):
        """Resizes the window by its bottom-right corner, the pointer riding on it."""
        x, y, w0, h0 = self.win
        n = max(2, int(dur * 60))
        self.ev("ptr", x=x + w0 - 2, y=y + h0 - 2, down=True, shape="resize")
        for i in range(1, n + 1):
            t = ease(i / n)
            wi, hi = round(w0 + (w - w0) * t), round(h0 + (h - h0) * t)
            self.sway(f'[app_id="scoria"] resize set {wi} {hi}, move position {x} {y}')
            self.ev("ptr", x=x + wi - 2, y=y + hi - 2, down=True, shape="resize")
            time.sleep(dur / n)
        self.win = [x, y, w, h]
        self.px, self.py = w - 2, h - 2
        self.ev("ptr", x=x + w - 2, y=y + h - 2, down=False, shape="resize")
        time.sleep(after)
