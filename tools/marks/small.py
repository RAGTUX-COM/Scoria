#!/usr/bin/env python3
"""Derive the small-size logo from the master: `clast-orange.svg` -> `clast-small-orange.svg`.

The master is drawn for large sizes. At 24 px its outline is about 0.4 px wide, its fourteen
facets and seven vesicles run together, and the chip off its top right edge reads as a speck of
dirt. This keeps the master's silhouette and inks and simplifies the rest:

  * the silhouette is smoothed, given a 20-unit outline, and set 12% taller, which fills more
    of a square tile;
  * the facets become a body, one shadow on the right and one lit edge at the bottom left;
  * the five largest vesicles stay, slightly enlarged. Not four: without the top one the others
    read as two eyes and a mouth;
  * the chip, the crack and the two smallest vesicles are left out.

The site's `logo-small.svg` is a copy of it, made by the scoria-site repository's `just marks`.
Run by `just marks`, after cut.py, or on its own:

    nix-shell -p 'python3.withPackages (ps: [ ps.shapely ])' --run tools/marks/small.py
"""

import re
import sys
from pathlib import Path

from shapely import affinity
from shapely.geometry import Polygon
from shapely.ops import unary_union

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import cut  # noqa: E402

NAME = "clast-small-orange"
MASTER = cut.OUT / "clast-orange.svg"
COPIES = [cut.OUT / f"{NAME}.svg"]

# Indices into the master's paths, in drawing order. They hold for this master only.
PATHS = 25
CHIP = 22
VESICLES = (11, 17, 18, 21, 24)
SHADOW = (0, 2, 3, 4)
LIT = (7, 8)

OUTLINE = 20  # units of the master's 603-unit width
STRETCH = 1.12


def polygon(d):
    """Path data as a filled shape, each curve cut into eight."""
    rings, cur = [], None
    for cmd, pts in cut.absolute(d, (1, 0, 0, 1, 0, 0)):
        if cmd == "M":
            rings.append([pts[0]])
        elif cmd == "L":
            rings[-1].append(pts[0])
        elif cmd == "C":
            a, b, e = pts
            for k in range(1, 9):
                t, r = k / 8, 1 - k / 8
                rings[-1].append(tuple(
                    r**3 * cur[i] + 3 * r * r * t * a[i] + 3 * r * t * t * b[i] + t**3 * e[i]
                    for i in (0, 1)
                ))
        if pts:
            cur = pts[-1]
    return unary_union([Polygon(r).buffer(0) for r in rings if len(r) > 3])


def smooth(shape, r):
    return shape.buffer(-r).buffer(2 * r).buffer(-r)


def path_data(shape):
    parts = [shape] if shape.geom_type == "Polygon" else [
        g for g in shape.geoms if g.geom_type == "Polygon"
    ]
    rings = [r for p in parts for r in (p.exterior, *p.interiors)]
    return "".join(
        "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in list(r.coords)[:-1]) + "z" for r in rings
    )


def main():
    found = re.findall(r'<path fill="[^"]+" d="([^"]+)"', MASTER.read_text())
    if len(found) != PATHS:
        sys.exit(f"{MASTER.name} has {len(found)} paths, not {PATHS}; re-read the indices")
    shapes = [polygon(d) for d in found]

    whole = unary_union([s for i, s in enumerate(shapes) if i != CHIP]).buffer(1)
    edge = smooth(Polygon(whole.exterior), 9).buffer(OUTLINE * 0.35)
    body = edge.buffer(-OUTLINE)
    shadow = smooth(unary_union([shapes[i] for i in SHADOW]).buffer(22), 2).buffer(-8)
    layers = [
        ("#221f1f", edge),
        ("#ff5721", body),
        ("#ee3300", shadow.intersection(body)),
        ("#ff6f21", unary_union([shapes[i] for i in LIT]).buffer(14).intersection(body)),
    ]
    inside = body.buffer(-6)
    layers += [("#231f20", smooth(shapes[i], 3).buffer(4).intersection(inside)) for i in VESICLES]

    layers = [(f, affinity.scale(s, 1, STRETCH, origin=(0, 0)).simplify(0.5)) for f, s in layers]
    x0, y0, x1, y1 = unary_union([s for _, s in layers]).bounds
    w, h = f"{x1 - x0:.1f}", f"{y1 - y0:.1f}"
    lines = [
        '<svg xmlns="http://www.w3.org/2000/svg" role="img" aria-label="Scoria"',
        f'     width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
        "  <title>Scoria</title>",
        f"  <!-- {NAME}: derived from {MASTER.name} by tools/marks/small.py. Do not edit. -->",
    ]
    for fill, shape in layers:
        d = path_data(affinity.translate(shape, -x0, -y0))
        lines.append(f'  <path fill="{fill}" fill-rule="evenodd" d="{d}"/>')
    text = "\n".join([*lines, "</svg>"]) + "\n"
    for path in COPIES:
        path.write_text(text)
        print(f"{path.relative_to(cut.ROOT)}: {w} x {h}, {len(text)} bytes")


if __name__ == "__main__":
    main()
