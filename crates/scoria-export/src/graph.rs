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
//! ([`GraphShot`]); this draws it at `ratio` with tiny-skia and the faces
//! the other exports use.

use crate::doc::Color;
use crate::fonts::{Face, Fonts};
use crate::layout::{label_run, Item};
use crate::raster::{encode_png, paint, Raster};
use tiny_skia::{FillRule, PathBuilder, Pixmap, Stroke, Transform};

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
    pub lines: Vec<Line>,
    /// Filled triangles.
    pub heads: Vec<([(f32, f32); 3], Color)>,
    pub discs: Vec<Disc>,
    pub labels: Vec<Label>,
}

impl GraphShot {
    /// The image's size in device pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        let ratio = if self.ratio > 0.0 { self.ratio } else { 1.0 };
        (
            (self.width * ratio).round().max(1.0) as u32,
            (self.height * ratio).round().max(1.0) as u32,
        )
    }
}

/// Draws the graph onto a transparent pixmap.
pub fn render_graph(shot: &GraphShot, fonts: &Fonts) -> Result<Pixmap, String> {
    let (w, h) = shot.pixel_size();
    let pixmap = Pixmap::new(w, h).ok_or("the graph has no size")?;
    let mut r = Raster::new(pixmap, fonts);
    let ratio = if shot.ratio > 0.0 { shot.ratio } else { 1.0 };
    let t = Transform::from_scale(ratio, ratio);
    for line in &shot.lines {
        let mut pb = PathBuilder::new();
        pb.move_to(line.from.0, line.from.1);
        pb.line_to(line.to.0, line.to.1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: line.width,
                ..Stroke::default()
            };
            r.pixmap
                .stroke_path(&path, &paint(line.color), &stroke, t, None);
        }
    }
    for (corners, color) in &shot.heads {
        let mut pb = PathBuilder::new();
        pb.move_to(corners[0].0, corners[0].1);
        pb.line_to(corners[1].0, corners[1].1);
        pb.line_to(corners[2].0, corners[2].1);
        pb.close();
        if let Some(path) = pb.finish() {
            r.pixmap
                .fill_path(&path, &paint(*color), FillRule::Winding, t, None);
        }
    }
    let (ascent, descent) = fonts.vertical(Face::Regular);
    for disc in &shot.discs {
        let Some(path) = PathBuilder::from_circle(disc.center.0, disc.center.1, disc.radius) else {
            continue;
        };
        if disc.ring {
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            r.pixmap
                .stroke_path(&path, &paint(disc.color), &stroke, t, None);
        } else {
            r.pixmap
                .fill_path(&path, &paint(disc.color), FillRule::Winding, t, None);
        }
    }
    // Labels after every node: the view paints each after its own node, so
    // the only difference is a label under a later node's disc.
    for label in &shot.labels {
        let (runs, width) = label_run(fonts, &label.text, Face::Regular, label.size, label.color);
        // The line box's baseline, the text centred in it as a line is.
        let baseline = label.top
            + (label.line_height - (ascent + descent) * label.size) / 2.0
            + ascent * label.size;
        let at = t.pre_translate(label.center_x - width / 2.0, baseline);
        for run in runs {
            r.draw(&Item::Text(run), at, None);
        }
    }
    Ok(r.pixmap)
}

/// The screenshot as PNG bytes, RGBA.
pub fn graph_png(shot: &GraphShot, fonts: &Fonts) -> Result<Vec<u8>, String> {
    encode_png(&render_graph(shot, fonts)?, true)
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
}
