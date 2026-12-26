//! A large graph drawn into a bitmap off the UI thread.
//!
//! gpui fills a path by binning its curves into tiles on the UI thread, every
//! frame, and files every quad in the scene's bounds tree. At the 10,000-note
//! benchmark vault (14,844 nodes and 101,263 links) that was about 75% of the
//! UI thread's time in the graph's paint: a 1.4 s stall when the graph opened
//! and hundreds of milliseconds a frame after it. Above [`RASTER_EDGES`] or
//! [`RASTER_NODES`] on screen the view instead has the edges and the nodes
//! drawn with tiny-skia on the background executor, at device pixels, and
//! paints the bitmap as one image. A graph of ordinary size stays below both
//! and keeps the vector paint, which looks the same as before.

use super::view::{node_color, node_radius, Node, NodeKind, Palette};
use gpui::{Hsla, RenderImage};
use rayon::prelude::*;
use std::collections::HashSet;
use std::sync::Arc;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

/// Edges on screen above which the graph is drawn as a bitmap. Vector edges
/// cost the UI thread about 2.8 ms per thousand on the benchmark machine, so
/// a graph at this many stays well inside a frame.
pub(crate) const RASTER_EDGES: usize = 4000;
/// Nodes on screen above which the graph is drawn as a bitmap: each one is a
/// quad gpui files in its scene's bounds tree, about 2.7 ms per thousand.
pub(crate) const RASTER_NODES: usize = 2000;

/// Everything a bitmap depends on. A finished bitmap whose key differs from
/// the current one is stale: it is still painted, moved and scaled to the
/// current camera, while the next one is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RasterKey {
    /// Which layout the positions come from; it changes when the view
    /// replaces its layout.
    pub serial: u64,
    /// The layout's step count when the positions were copied.
    pub iterations: u32,
    pub scale: f32,
    /// The camera's centre, in logical pixels from the canvas's top-left.
    pub center: (f32, f32),
    /// The canvas's size in logical pixels.
    pub size: (f32, f32),
    pub scale_factor: f32,
    pub hovered: Option<usize>,
    pub current: Option<usize>,
    pub line_mult: f32,
    pub node_mult: f32,
    pub arrows: bool,
    pub palette: Palette,
}

/// One bitmap to draw: the key, and the graph as it was when it was asked for.
pub(crate) struct RasterJob {
    pub key: RasterKey,
    /// World positions, one per node.
    pub positions: Vec<(f32, f32)>,
    pub nodes: Arc<Vec<Node>>,
    pub edges: Arc<Vec<(u32, u32)>>,
    pub neighbors: Arc<Vec<Vec<usize>>>,
}

/// A drawn bitmap: straight-alpha BGRA, which is what a gpui `RenderImage`
/// holds, `width` by `height` device pixels.
pub(crate) struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Bitmap {
    /// The bitmap as the image gpui paints.
    pub(crate) fn into_image(self) -> Option<Arc<RenderImage>> {
        let buffer = image::RgbaImage::from_raw(self.width, self.height, self.bgra)?;
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
    }
}

fn paint(color: Hsla) -> Paint<'static> {
    let rgba = color.to_rgb();
    let mut paint = Paint::default();
    paint.set_color_rgba8(
        (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    );
    paint.anti_alias = true;
    paint
}

/// Rows of the bitmap each worker draws at a time.
const STRIP_ROWS: usize = 32;

/// A colour premultiplied by its alpha, in 0..=1.
#[derive(Clone, Copy)]
struct Premul([f32; 4]);

impl Premul {
    fn of(color: Hsla) -> Premul {
        let c = color.to_rgb();
        let a = c.a.clamp(0.0, 1.0);
        Premul([
            c.r.clamp(0.0, 1.0) * a,
            c.g.clamp(0.0, 1.0) * a,
            c.b.clamp(0.0, 1.0) * a,
            a,
        ])
    }

    /// Source-over onto one premultiplied RGBA pixel, at `coverage`.
    #[inline]
    fn over(self, pixel: &mut [u8; 4], coverage: f32) {
        let k = 1.0 - self.0[3] * coverage;
        for (channel, src) in pixel.iter_mut().zip(self.0) {
            let out = src * coverage * 255.0 + f32::from(*channel) * k;
            *channel = out.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// An edge in device pixels.
#[derive(Clone, Copy)]
struct Segment {
    from: (f32, f32),
    to: (f32, f32),
}

/// A node in device pixels: a filled disc, or for an unresolved link a
/// ring `ring` wide inside its rim.
#[derive(Clone, Copy)]
struct Disc {
    center: (f32, f32),
    radius: f32,
    ring: Option<f32>,
    color: Premul,
}

/// A run of rows of the bitmap: premultiplied RGBA, `width` pixels a row,
/// the first being row `top`.
struct Strip<'a> {
    data: &'a mut [u8],
    top: usize,
    width: usize,
}

impl Strip<'_> {
    fn rows(&self) -> usize {
        self.data.len() / (self.width * 4)
    }
}

/// The union of `segments`, each `width` device pixels wide, in `color`.
///
/// gpui fills every edge of one colour as a single path, so where edges
/// cross the colour is laid down once rather than built up. Each pixel's
/// coverages are summed and capped at full: two lines half over a pixel
/// cover it, as the union does, where the greater of the two left a dense
/// mesh speckled.
fn stroke_union(strip: &mut Strip, segments: &[Segment], width: f32, color: Premul) {
    let rows = strip.rows();
    let w = strip.width;
    let mut coverage = vec![0u8; rows * w];
    let half = width / 2.0;
    // Pixels whose centre is within this distance of the line get some ink.
    let reach = half + 0.5;
    // A line thinner than a pixel inks none fully.
    let full = width.min(1.0);
    let (top, bottom) = (strip.top as f32, (strip.top + rows) as f32);
    for s in segments {
        let (x0, y0) = s.from;
        let (x1, y1) = s.to;
        if y0.min(y1) - reach > bottom || y0.max(y1) + reach < top {
            continue;
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            continue;
        }
        let (ux, uy) = (dx / len, dy / len);
        let first = ((y0.min(y1) - reach).floor() - top).max(0.0) as usize;
        let last = ((y0.max(y1) + reach).ceil() - top).clamp(0.0, rows as f32) as usize;
        // A steep line crosses many rows and inks a few pixels on each, so
        // the per-row work is kept to multiplications.
        let inv_uy = if uy.abs() < 1e-6 { 0.0 } else { 1.0 / uy };
        let inv_ux = if ux.abs() < 1e-6 { 0.0 } else { 1.0 / ux };
        for row in first..last {
            let t = top + row as f32 + 0.5 - y0;
            // Along this row, the distance across the line and the distance
            // along it are both linear in x: solve each for the x range it
            // allows, and walk only their overlap. With `rel` the pixel
            // centre's x less `x0`, across = across0 - rel * uy and
            // along = along0 + rel * ux.
            let across0 = t * ux;
            let along0 = t * uy;
            let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
            if inv_uy == 0.0 {
                if across0.abs() > reach {
                    continue;
                }
            } else {
                let (a, b) = ((across0 - reach) * inv_uy, (across0 + reach) * inv_uy);
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
            }
            if inv_ux == 0.0 {
                if along0 < -0.5 || along0 > len + 0.5 {
                    continue;
                }
            } else {
                let (a, b) = ((-0.5 - along0) * inv_ux, (len + 0.5 - along0) * inv_ux);
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
            }
            if lo > hi {
                continue;
            }
            // Pixel x's centre is in range when x0 + lo - 0.5 <= x <= x0 +
            // hi - 0.5.
            let start = ceil_at_zero(x0 + lo - 0.5);
            let end = ((x0 + hi + 0.5).max(0.0) as usize).min(w);
            if start >= end {
                continue;
            }
            // Stepped a pixel at a time rather than recomputed: this loop is
            // nearly all of a large graph's drawing time.
            let rel = start as f32 + 0.5 - x0;
            let mut across = across0 - rel * uy;
            let mut along = along0 + rel * ux;
            for cell in &mut coverage[row * w + start..row * w + end] {
                let mut c = fmin(reach - across.abs(), full);
                if along < 0.5 {
                    c = fmin(c, along + 0.5);
                } else if along > len - 0.5 {
                    c = fmin(c, len + 0.5 - along);
                }
                // No branch on `c > 0`: about half the pixels walked are
                // just outside the line, and the cast saturates at zero.
                *cell = cell.saturating_add((c * 255.0) as u8);
                across -= uy;
                along += ux;
            }
        }
    }
    for (pixel, &c) in strip.data.as_chunks_mut::<4>().0.iter_mut().zip(&coverage) {
        if c > 0 {
            color.over(pixel, f32::from(c) / 255.0);
        }
    }
}

/// The smaller of two numbers, as one instruction: `f32::min` also handles
/// NaN, which costs a few more in the hottest loop, and none arise here.
#[inline(always)]
fn fmin(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// `v.ceil()` for `v` clamped at zero, without the libm call.
#[inline(always)]
fn ceil_at_zero(v: f32) -> usize {
    let v = v.max(0.0);
    let floor = v as usize;
    floor + usize::from((floor as f32) < v)
}

/// Draws `discs` in order, each over the ones before it.
fn fill_discs(strip: &mut Strip, discs: &[Disc]) {
    let rows = strip.rows();
    let w = strip.width;
    let (top, bottom) = (strip.top as f32, (strip.top + rows) as f32);
    for d in discs {
        let (cx, cy) = d.center;
        let reach = d.radius + 0.5;
        if cy - reach > bottom || cy + reach < top {
            continue;
        }
        let first = ((cy - reach).floor() - top).max(0.0) as usize;
        let last = ((cy + reach).ceil() - top).clamp(0.0, rows as f32) as usize;
        let left = (cx - reach).floor().max(0.0) as usize;
        let right = ((cx + reach).ceil().max(0.0) as usize).min(w);
        for row in first..last {
            let py = top + row as f32 + 0.5 - cy;
            let line = &mut strip.data[row * w * 4..(row + 1) * w * 4];
            let pixels = line.as_chunks_mut::<4>().0;
            for (x, pixel) in pixels.iter_mut().enumerate().take(right).skip(left) {
                let px = x as f32 + 0.5 - cx;
                let dist = (px * px + py * py).sqrt();
                let mut c = (d.radius + 0.5 - dist).clamp(0.0, 1.0);
                if let Some(ring) = d.ring {
                    c -= (d.radius - ring + 0.5 - dist).clamp(0.0, 1.0);
                }
                if c > 0.0 {
                    d.color.over(pixel, c);
                }
            }
        }
    }
}

/// Runs `draw` over the bitmap a strip of rows at a time, on rayon's pool.
fn by_strips(pixmap: &mut Pixmap, draw: impl Fn(&mut Strip) + Sync) {
    let width = pixmap.width() as usize;
    pixmap
        .data_mut()
        .par_chunks_mut(STRIP_ROWS * width * 4)
        .enumerate()
        .for_each(|(i, data)| {
            draw(&mut Strip {
                data,
                top: i * STRIP_ROWS,
                width,
            })
        });
}

/// Draws the graph the way the vector paint does: plain edges, their
/// arrowheads, highlighted edges, theirs, then the nodes in order. Labels
/// are not drawn here; the view paints them over the bitmap.
///
/// The edges and the nodes are drawn by hand, a strip of rows per worker:
/// tiny-skia's anti-aliased hairlines took about 900 ms for the benchmark
/// vault's 100,000 edges. The arrowheads, off by default, are tiny-skia's.
pub(crate) fn rasterize(job: &RasterJob) -> Option<Bitmap> {
    let key = &job.key;
    let sf = key.scale_factor;
    let width = (key.size.0 * sf).round().max(1.0) as u32;
    let height = (key.size.1 * sf).round().max(1.0) as u32;
    let mut pixmap = Pixmap::new(width, height)?;
    // Logical pixels from the canvas's top-left, as the vector paint
    // measures them, for its culling; device pixels to draw.
    let screen = |(x, y): (f32, f32)| (key.center.0 + x * key.scale, key.center.1 + y * key.scale);
    let positions: Vec<(f32, f32)> = job.positions.iter().copied().map(screen).collect();
    let device = |(x, y): (f32, f32)| (x * sf, y * sf);
    let (w, h) = key.size;
    let inside = |(x, y): (f32, f32)| x >= 0.0 && y >= 0.0 && x < w && y < h;
    let to_device = Transform::from_scale(sf, sf);
    let node_scale = key.scale.clamp(0.35, 1.6);
    let radii: Vec<f32> = job
        .nodes
        .iter()
        .map(|n| node_radius(n.degree, key.node_mult))
        .collect();
    let highlight: HashSet<usize> = match key.hovered {
        Some(h) => {
            let mut s: HashSet<usize> = job
                .neighbors
                .get(h)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .collect();
            s.insert(h);
            s
        }
        None => HashSet::new(),
    };

    let mut plain = Vec::new();
    let mut bright = Vec::new();
    let mut plain_heads = PathBuilder::new();
    let mut bright_heads = PathBuilder::new();
    for &(a, b) in job.edges.iter() {
        let (Some(&pa), Some(&pb)) = (positions.get(a as usize), positions.get(b as usize)) else {
            continue;
        };
        if !inside(pa) && !inside(pb) {
            continue;
        }
        let on = key.hovered.is_some()
            && highlight.contains(&(a as usize))
            && highlight.contains(&(b as usize));
        let (line, heads) = if on {
            (&mut bright, &mut bright_heads)
        } else {
            (&mut plain, &mut plain_heads)
        };
        line.push(Segment {
            from: device(pa),
            to: device(pb),
        });
        if key.arrows {
            let r = radii.get(b as usize).copied().unwrap_or(0.0) * node_scale;
            if let Some([tip, left, right]) = arrowhead(pa, pb, r, 4.0 + 2.0 * key.line_mult) {
                heads.move_to(tip.0, tip.1);
                heads.line_to(left.0, left.1);
                heads.line_to(right.0, right.1);
                heads.close();
            }
        }
    }
    let palette = &key.palette;
    let fade = if key.hovered.is_some() { 0.4 } else { 1.0 };
    let mut edge_color = palette.line;
    edge_color.a *= fade;
    let mut head_color = palette.arrow;
    head_color.a *= 0.5 * fade;
    for (lines, heads, line_width, line_color, heads_color) in [
        (plain, plain_heads, 1.0, edge_color, head_color),
        (bright, bright_heads, 1.5, palette.accent, palette.accent),
    ] {
        if !lines.is_empty() {
            let color = Premul::of(line_color);
            let stroke = line_width * key.line_mult * sf;
            by_strips(&mut pixmap, |strip| {
                stroke_union(strip, &lines, stroke, color)
            });
        }
        if let Some(path) = heads.finish() {
            pixmap.fill_path(
                &path,
                &paint(heads_color),
                FillRule::Winding,
                to_device,
                None,
            );
        }
    }

    let mut discs = Vec::new();
    for (i, node) in job.nodes.iter().enumerate() {
        let Some(&(x, y)) = positions.get(i) else {
            break;
        };
        let r = radii[i] * node_scale;
        if x + r < 0.0 || x - r > w || y + r < 0.0 || y - r > h {
            continue;
        }
        let dim = key.hovered.is_some() && !highlight.contains(&i);
        discs.push(Disc {
            center: device((x, y)),
            radius: r * sf,
            // A quad's border lies inside its bounds: a ring one pixel wide
            // whose outer edge is the node's rim.
            ring: (node.kind == NodeKind::Unresolved).then_some(sf),
            color: Premul::of(node_color(node, i, key.hovered, key.current, dim, palette)),
        });
    }
    by_strips(&mut pixmap, |strip| fill_discs(strip, &discs));

    let mut bgra = pixmap.take_demultiplied();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Bitmap {
        width,
        height,
        bgra,
    })
}

/// The three corners of an arrowhead on the edge from `from` to `to`, its
/// tip `radius` short of `to` so it sits on the node's rim; `None` for an
/// edge too short to carry one.
pub(crate) fn arrowhead(
    from: (f32, f32),
    to: (f32, f32),
    radius: f32,
    length: f32,
) -> Option<[(f32, f32); 3]> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= radius + length {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let tip = (to.0 - ux * radius, to.1 - uy * radius);
    let base = (tip.0 - ux * length, tip.1 - uy * length);
    let half = length * 0.5;
    Some([
        tip,
        (base.0 - uy * half, base.1 + ux * half),
        (base.0 + uy * half, base.1 - ux * half),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::hsla;

    fn palette() -> Palette {
        Palette {
            line: hsla(0.0, 0.0, 0.5, 1.0),
            arrow: hsla(0.0, 0.0, 0.1, 1.0),
            accent: hsla(0.7, 0.8, 0.5, 1.0),
            node: hsla(0.0, 0.0, 0.2, 1.0),
            attachment: hsla(0.3, 0.5, 0.5, 1.0),
            unresolved: hsla(0.0, 0.0, 0.4, 1.0),
            tag: hsla(0.1, 0.5, 0.5, 1.0),
            focused: hsla(0.0, 0.8, 0.5, 1.0),
        }
    }

    fn node(degree: usize, kind: NodeKind) -> Node {
        Node {
            id: String::new(),
            label: "".into(),
            kind,
            degree,
            color: None,
        }
    }

    fn job(positions: Vec<(f32, f32)>, nodes: Vec<Node>, edges: Vec<(u32, u32)>) -> RasterJob {
        let neighbors = vec![Vec::new(); nodes.len()];
        RasterJob {
            key: RasterKey {
                serial: 1,
                iterations: 0,
                scale: 1.0,
                center: (100.0, 50.0),
                size: (200.0, 100.0),
                scale_factor: 1.0,
                hovered: None,
                current: None,
                line_mult: 1.0,
                node_mult: 1.0,
                arrows: false,
                palette: palette(),
            },
            positions,
            nodes: Arc::new(nodes),
            edges: Arc::new(edges),
            neighbors: Arc::new(neighbors),
        }
    }

    /// The pixel at `(x, y)`, as straight-alpha RGBA.
    fn at(bitmap: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * bitmap.width + x) * 4) as usize;
        let p = &bitmap.bgra[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }

    #[test]
    fn an_edge_and_its_nodes_are_drawn_where_the_camera_puts_them() {
        // Two nodes 120 px apart on the canvas's middle row, linked.
        let job = job(
            vec![(-60.0, 0.0), (60.0, 0.0)],
            vec![node(1, NodeKind::Note), node(1, NodeKind::Unresolved)],
            vec![(0, 1)],
        );
        let bitmap = rasterize(&job).unwrap();
        assert_eq!((bitmap.width, bitmap.height), (200, 100));
        // The edge, half way along: grey, inked on the row it runs along,
        // and nothing a few pixels off it.
        let mid = at(&bitmap, 100, 50);
        assert!(mid[3] > 120, "edge pixel {mid:?}");
        assert_eq!(mid[0], mid[1]);
        assert_eq!(at(&bitmap, 100, 54)[3], 0);
        // A note is a filled disc in its colour.
        let note = at(&bitmap, 40, 50);
        assert_eq!(note[3], 255);
        assert!((note[0] as i32 - 51).abs() <= 1, "note pixel {note:?}");
        // An unresolved link is a ring: inked at its rim, and empty inside
        // where no edge runs under it.
        let ring = node_radius(1, 1.0);
        let rim = at(&bitmap, (160.0 + ring - 0.5) as u32, 50);
        assert!(rim[3] > 0, "ring pixel {rim:?}");
        assert_eq!(at(&bitmap, 160, 48)[3], 0);
        // Nothing far from both.
        assert_eq!(at(&bitmap, 10, 10), [0, 0, 0, 0]);
    }

    #[test]
    fn a_hidpi_bitmap_is_drawn_at_device_pixels() {
        let mut job = job(vec![(0.0, 0.0)], vec![node(0, NodeKind::Note)], vec![]);
        job.key.scale_factor = 2.0;
        let bitmap = rasterize(&job).unwrap();
        assert_eq!((bitmap.width, bitmap.height), (400, 200));
        assert_eq!(at(&bitmap, 200, 100)[3], 255);
        // The disc's radius doubles with the pixels: 2.5 logical, 5 device.
        assert_eq!(at(&bitmap, 203, 100)[3], 255);
        assert_eq!(at(&bitmap, 207, 100)[3], 0);
    }

    /// Times one bitmap of a graph the size of the 10,000-note benchmark
    /// vault's (14,844 nodes, 101,263 links), framed the way the view
    /// opens it. Run with `--release --ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_a_benchmark_sized_bitmap() {
        let n = 14_844usize;
        let positions: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let a = i as f32 * 2.399_963;
                let r = 2800.0 * (i as f32 / n as f32).sqrt();
                (r * a.cos(), r * a.sin())
            })
            .collect();
        let mut state = 0x2545_f491_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let edges: Vec<(u32, u32)> = (0..101_263)
            .map(|_| ((next() % n as u64) as u32, (next() % n as u64) as u32))
            .collect();
        let nodes = (0..n).map(|_| node(13, NodeKind::Note)).collect();
        let mut job = job(positions, nodes, edges);
        job.key.size = (950.0, 900.0);
        job.key.center = (475.0, 450.0);
        job.key.scale = 0.147;
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let bitmap = rasterize(&job).unwrap();
            eprintln!(
                "{}x{} in {:?}",
                bitmap.width,
                bitmap.height,
                started.elapsed()
            );
        }
    }
}
