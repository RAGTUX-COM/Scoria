"""A wallpaper for the recordings, in the marks' own inks: glows of the logo's orange, red and
brown on the sheet's near-black ground. Drawn small and scaled up, so it is smooth."""
import math, sys
from PIL import Image, ImageFilter
out = sys.argv[1]; W, H = 3072, 2048; w, h = W // 8, H // 8
GROUND = (0x16, 0x11, 0x10)
GLOWS = [  # centre (fractions of the frame), radius (fraction of the width), colour, strength
    ((0.10, 1.02), 0.62, (0xff, 0x57, 0x21), 0.85),
    ((0.98, -0.05), 0.55, (0xa8, 0x22, 0x23), 0.75),
    ((0.62, 0.55), 0.45, (0x86, 0x36, 0x1e), 0.35),
]
px = []
for y in range(h):
    for x in range(w):
        c = list(GROUND)
        for (cx, cy), r, col, k in GLOWS:
            d = math.hypot(x / w - cx, (y / h - cy) * h / w) / r
            a = k * max(0.0, 1.0 - d) ** 2
            c = [c[i] + (col[i] - c[i]) * a for i in range(3)]
        px.append(tuple(int(v + 0.5) for v in c))
im = Image.new("RGB", (w, h)); im.putdata(px)
im.resize((W, H), Image.BICUBIC).filter(ImageFilter.GaussianBlur(12)).save(out)
