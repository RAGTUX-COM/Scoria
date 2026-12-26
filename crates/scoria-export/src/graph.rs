//! The graph view's **Copy screenshot**: the view as it is drawn, as a PNG.
//!
//! Obsidian 1.15.1 puts on the clipboard one `image/png` of the graph's
//! canvas and nothing else: the view's size in device pixels (1256 by 922
//! for a 1256 by 922 view at a device pixel ratio of 1, 892 by 826 for a
//! 446 by 413 view at 2), RGBA with a **transparent** ground, the nodes,
//! links and labels where the view shows them at its zoom and pan, and the
//! notice "Screenshot copied to the clipboard."
//! (`tools/obsidian-probe/results/2026-12-26-graph-screenshot-ribbon-drag.json`,
//! `s01`).
//!
//! The app hands over what it painted, in the view's own logical pixels
//! ([`GraphShot`]); this draws it at `ratio`. The shapes go through
//! [`draw_shapes`], tiny-skia with one path per run of links or nodes that
//! share a stroke and a colour, so a faster rasteriser can take its place
//! without touching the rest. The labels are shaped by cosmic-text, the
//! shaper gpui's Linux renderer uses, in the interface font with the
//! system's fonts as fallback ([`draw_labels`]): any script and emoji come
//! out as the view draws them, right-to-left text in visual order, and a
//! character no font has is left out rather than drawn as a box.

use crate::doc::Color;
use crate::fonts::{Face, Fonts};
use crate::raster::{encode_png, paint};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{FillRule, Path, PathBuilder, Pixmap, Stroke, Transform};

/// The longest side the image may have, in device pixels.
pub const MAX_SIDE: u32 = 16_384;
/// The most pixels the image may hold: 256 MiB of RGBA.
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// A link: a straight line between two points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub width: f32,
    pub color: Color,
}

/// A node: a disc, or a ring one pixel wide (an unresolved note).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disc {
    pub center: (f32, f32),
    pub radius: f32,
    pub color: Color,
    pub ring: bool,
}

/// A label, one line of text centred on `center_x`, its line box's top at
/// `top`, `line_height` tall.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub text: String,
    pub center_x: f32,
    pub top: f32,
    pub line_height: f32,
    pub size: f32,
    pub color: Color,
}

/// Everything the screenshot is drawn from, in the order the view paints
/// it: the links, the arrowheads, then each node and its label.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphShot {
    /// The view's size in logical pixels.
    pub width: f32,
    pub height: f32,
    /// Device pixels per logical pixel: the window's scale factor.
    pub ratio: f32,
    /// The family the labels are set in, the interface font; empty for
    /// the bundled Inter.
    pub font: String,
    pub lines: Vec<Line>,
    /// Filled triangles.
    pub heads: Vec<([(f32, f32); 3], Color)>,
    pub discs: Vec<Disc>,
    pub labels: Vec<Label>,
}

impl GraphShot {
    fn scale(&self) -> f32 {
        if self.ratio > 0.0 {
            self.ratio
        } else {
            1.0
        }
    }

    /// The image's size in device pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        let ratio = self.scale();
        let side = |v: f32| (v * ratio).round().clamp(1.0, u32::MAX as f32) as u32;
        (side(self.width), side(self.height))
    }

    /// Whether drawing this will take long enough to say so first: many
    /// shapes, or a large image. A 100,000-link graph took seconds.
    pub fn is_slow(&self) -> bool {
        let (w, h) = self.pixel_size();
        self.lines.len() + self.discs.len() + self.labels.len() > 20_000
            || u64::from(w) * u64::from(h) > 8_000_000
    }
}

/// The image's size, or why it cannot be made: an image over
/// [`MAX_SIDE`] on a side or [`MAX_PIXELS`] in all would only abort the
/// process when its memory is asked for.
pub fn checked_size(shot: &GraphShot) -> Result<(u32, u32), String> {
    let (w, h) = shot.pixel_size();
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(format!("the image would be {w} by {h} pixels, too large"));
    }
    Ok((w, h))
}

/// Draws the graph onto a transparent pixmap.
pub fn render_graph(shot: &GraphShot, fonts: &Fonts) -> Result<Pixmap, String> {
    let (w, h) = checked_size(shot)?;
    let mut pixmap = Pixmap::new(w, h).ok_or("the graph has no size")?;
    draw_shapes(&mut pixmap, shot);
    // Labels after every node: the view paints each after its own node, so
    // the only difference is a label under a later node's disc.
    draw_labels(&mut pixmap, shot, fonts);
    Ok(pixmap)
}

/// The screenshot as PNG bytes, RGBA.
pub fn graph_png(shot: &GraphShot, fonts: &Fonts) -> Result<Vec<u8>, String> {
    encode_png(&render_graph(shot, fonts)?, true)
}

/// The links, the arrowheads and the nodes, in logical pixels scaled to the
/// pixmap. Consecutive shapes with the same stroke and colour go into one
/// path, which is what keeps a large graph from costing one rasterisation
/// per link.
pub fn draw_shapes(pixmap: &mut Pixmap, shot: &GraphShot) {
    let scale = shot.scale();
    let t = Transform::from_scale(scale, scale);
    let stroke = |width: f32| Stroke {
        width,
        ..Stroke::default()
    };
    // Lines, batched by width and colour.
    let mut batch: Option<(f32, Color, PathBuilder)> = None;
    let flush_stroke = |pixmap: &mut Pixmap, batch: Option<(f32, Color, PathBuilder)>| {
        if let Some((width, color, pb)) = batch {
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &paint(color), &stroke(width), t, None);
            }
        }
    };
    for line in &shot.lines {
        if !batch
            .as_ref()
            .is_some_and(|(w, c, _)| *w == line.width && *c == line.color)
        {
            flush_stroke(pixmap, batch.take());
            batch = Some((line.width, line.color, PathBuilder::new()));
        }
        let pb = &mut batch.as_mut().expect("set above").2;
        pb.move_to(line.from.0, line.from.1);
        pb.line_to(line.to.0, line.to.1);
    }
    flush_stroke(pixmap, batch.take());
    // Arrowheads, batched by colour.
    let fill = |pixmap: &mut Pixmap, color: Color, path: Option<Path>| {
        if let Some(path) = path {
            pixmap.fill_path(&path, &paint(color), FillRule::Winding, t, None);
        }
    };
    let mut heads: Option<(Color, PathBuilder)> = None;
    for (corners, color) in &shot.heads {
        if !heads.as_ref().is_some_and(|(c, _)| c == color) {
            if let Some((c, pb)) = heads.take() {
                fill(pixmap, c, pb.finish());
            }
            heads = Some((*color, PathBuilder::new()));
        }
        let pb = &mut heads.as_mut().expect("set above").1;
        pb.move_to(corners[0].0, corners[0].1);
        pb.line_to(corners[1].0, corners[1].1);
        pb.line_to(corners[2].0, corners[2].1);
        pb.close();
    }
    if let Some((c, pb)) = heads.take() {
        fill(pixmap, c, pb.finish());
    }
    // Nodes, batched by colour and by fill or ring.
    let mut discs: Option<(Color, bool, PathBuilder)> = None;
    let flush_discs = |pixmap: &mut Pixmap, batch: Option<(Color, bool, PathBuilder)>| {
        if let Some((color, ring, pb)) = batch {
            let path = pb.finish();
            if ring {
                if let Some(path) = path {
                    pixmap.stroke_path(&path, &paint(color), &stroke(1.0), t, None);
                }
            } else {
                fill(pixmap, color, path);
            }
        }
    };
    for disc in &shot.discs {
        if !discs
            .as_ref()
            .is_some_and(|(c, r, _)| *c == disc.color && *r == disc.ring)
        {
            flush_discs(pixmap, discs.take());
            discs = Some((disc.color, disc.ring, PathBuilder::new()));
        }
        let pb = &mut discs.as_mut().expect("set above").2;
        pb.push_circle(disc.center.0, disc.center.1, disc.radius);
    }
    flush_discs(pixmap, discs.take());
}

/// The shaper and its glyph cache, made once: the system's fonts and the
/// bundled faces. Loading the system's fonts takes a moment, which the first
/// screenshot pays on its worker.
fn text_system(fonts: &Fonts) -> &'static Mutex<(FontSystem, SwashCache)> {
    static SYSTEM: OnceLock<Mutex<(FontSystem, SwashCache)>> = OnceLock::new();
    SYSTEM.get_or_init(|| {
        let mut system = FontSystem::new();
        for face in [
            Face::Regular,
            Face::Bold,
            Face::Italic,
            Face::BoldItalic,
            Face::SemiBold,
        ] {
            if let Some(bytes) = fonts.bytes(face) {
                system.db_mut().load_font_data(bytes.to_vec());
            }
        }
        Mutex::new((system, SwashCache::new()))
    })
}

/// The labels, each shaped as one line in the shot's font with fallback and
/// blended in its colour; colour glyphs (emoji) keep their own colours.
pub fn draw_labels(pixmap: &mut Pixmap, shot: &GraphShot, fonts: &Fonts) {
    if shot.labels.is_empty() {
        return;
    }
    let scale = shot.scale();
    let family = if shot.font.is_empty() {
        "Inter"
    } else {
        shot.font.as_str()
    };
    let attrs = Attrs::new().family(Family::Name(family));
    let mut guard = text_system(fonts).lock().unwrap_or_else(|e| e.into_inner());
    let (system, cache) = &mut *guard;
    for label in &shot.labels {
        let metrics = Metrics::new(label.size * scale, (label.line_height * scale).max(1.0));
        let mut buffer = Buffer::new(system, metrics);
        {
            let mut b = buffer.borrow_with(system);
            b.set_size(None, None);
            b.set_text(&label.text, &attrs, Shaping::Advanced, None);
            b.shape_until_scroll(true);
        }
        let left = label.center_x * scale;
        let top = label.top * scale;
        for run in buffer.layout_runs() {
            let x0 = left - run.line_w / 2.0;
            for glyph in run.glyphs {
                // No font had the character: leave it out rather than draw
                // the `.notdef` box.
                if glyph.glyph_id == 0 {
                    continue;
                }
                let physical = glyph.physical((x0, top + run.line_y), 1.0);
                let Some(image) = cache.get_image(system, physical.cache_key) else {
                    continue;
                };
                blit(
                    pixmap,
                    image,
                    physical.x + image.placement.left,
                    physical.y - image.placement.top,
                    label.color,
                );
            }
        }
    }
}

/// Blends one glyph image into the pixmap at `(x, y)`, its top left.
fn blit(pixmap: &mut Pixmap, image: &cosmic_text::SwashImage, x: i32, y: i32, color: Color) {
    let (pw, ph) = (pixmap.width() as i32, pixmap.height() as i32);
    let (w, h) = (image.placement.width as i32, image.placement.height as i32);
    let data = pixmap.data_mut();
    for row in 0..h {
        let py = y + row;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..w {
            let px = x + col;
            if px < 0 || px >= pw {
                continue;
            }
            let i = (row * w + col) as usize;
            // Straight-alpha source colour and coverage.
            let (r, g, b, a) = match image.content {
                SwashContent::Mask => {
                    let cov = u32::from(image.data[i]);
                    (
                        color.r,
                        color.g,
                        color.b,
                        (cov * u32::from(color.a) / 255) as u8,
                    )
                }
                SwashContent::SubpixelMask => {
                    let s = &image.data[i * 4..i * 4 + 4];
                    let cov = (u32::from(s[0]) + u32::from(s[1]) + u32::from(s[2])) / 3;
                    (
                        color.r,
                        color.g,
                        color.b,
                        (cov * u32::from(color.a) / 255) as u8,
                    )
                }
                SwashContent::Color => {
                    let s = &image.data[i * 4..i * 4 + 4];
                    (s[0], s[1], s[2], s[3])
                }
            };
            if a == 0 {
                continue;
            }
            // Source-over onto premultiplied RGBA.
            let o = ((py * pw + px) * 4) as usize;
            let sa = u32::from(a);
            let inv = 255 - sa;
            let premul = |c: u8| u32::from(c) * sa / 255;
            let mix = |src: u32, dst: u8| (src + u32::from(dst) * inv / 255).min(255) as u8;
            data[o] = mix(premul(r), data[o]);
            data[o + 1] = mix(premul(g), data[o + 1]);
            data[o + 2] = mix(premul(b), data[o + 2]);
            data[o + 3] = mix(sa, data[o + 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::tests::fonts;

    fn shot(ratio: f32) -> GraphShot {
        let ink = Color::rgba(92, 92, 92, 255);
        GraphShot {
            width: 200.0,
            height: 100.0,
            ratio,
            font: String::new(),
            lines: vec![Line {
                from: (40.0, 50.0),
                to: (160.0, 50.0),
                width: 1.0,
                color: Color::rgba(219, 219, 219, 255),
            }],
            heads: Vec::new(),
            discs: vec![
                Disc {
                    center: (40.0, 50.0),
                    radius: 8.0,
                    color: ink,
                    ring: false,
                },
                Disc {
                    center: (160.0, 50.0),
                    radius: 8.0,
                    color: ink,
                    ring: true,
                },
            ],
            labels: vec![Label {
                text: "Alpha".into(),
                center_x: 40.0,
                top: 61.0,
                line_height: 16.0,
                size: 11.0,
                color: ink,
            }],
        }
    }

    fn decode(png: &[u8]) -> (u32, u32, png::ColorType, Vec<u8>) {
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info.width, info.height, info.color_type, buf)
    }

    /// Obsidian's screenshot is the view's size in device pixels, RGBA,
    /// on a transparent ground (`2026-12-26-graph-screenshot-ribbon-drag.json`).
    #[test]
    fn the_screenshot_is_the_view_in_device_pixels_on_a_transparent_ground() {
        for (ratio, size) in [(1.0, (200, 100)), (2.0, (400, 200))] {
            let png = graph_png(&shot(ratio), &fonts()).unwrap();
            let (w, h, colour, data) = decode(&png);
            assert_eq!((w, h), size);
            assert_eq!(colour, png::ColorType::Rgba);
            let at = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                [data[i], data[i + 1], data[i + 2], data[i + 3]]
            };
            assert_eq!(at(0, 0), [0, 0, 0, 0], "the ground is transparent");
            let s = ratio as u32;
            assert_eq!(at(40 * s, 50 * s), [92, 92, 92, 255], "a node's middle");
            assert_eq!(at(160 * s, 50 * s)[3], 0, "a ring is hollow");
            assert!(at(100 * s, 50 * s)[3] > 100, "the link between them");
            // The label: some ink under the first node, nothing above it.
            let inked = (30 * s..50 * s)
                .flat_map(|x| (62 * s..76 * s).map(move |y| (x, y)))
                .any(|(x, y)| at(x, y)[3] > 128);
            assert!(inked, "the label is drawn");
            assert_eq!(at(40 * s, 20 * s)[3], 0);
        }
    }

    fn ink(pixmap: &Pixmap) -> usize {
        pixmap.pixels().iter().filter(|p| p.alpha() > 0).count()
    }

    /// A character no font has is left out, not drawn as a `.notdef` box;
    /// the characters around it are drawn.
    #[test]
    fn a_character_no_font_has_draws_nothing() {
        let mut lone = shot(1.0);
        lone.lines.clear();
        lone.discs.clear();
        lone.labels[0].text = "\u{10FFFD}".into();
        assert_eq!(ink(&render_graph(&lone, &fonts()).unwrap()), 0);
        lone.labels[0].text = "Al\u{10FFFD}pha".into();
        assert!(ink(&render_graph(&lone, &fonts()).unwrap()) > 0);
    }

    /// An image too large to allocate is refused with a reason, and a large
    /// graph is one to say "copying" for first.
    #[test]
    fn an_oversized_image_is_refused() {
        let mut huge = shot(1.0);
        huge.width = 20_000.0;
        assert!(render_graph(&huge, &fonts()).is_err());
        huge.width = 9_000.0;
        huge.height = 9_000.0;
        assert!(checked_size(&huge).is_err(), "81 Mpx is over the cap");
        huge.height = 100.0;
        assert_eq!(checked_size(&huge), Ok((9_000, 100)));
        assert!(!shot(1.0).is_slow());
        let mut many = shot(1.0);
        many.lines = vec![many.lines[0]; 30_000];
        assert!(many.is_slow());
    }
}
