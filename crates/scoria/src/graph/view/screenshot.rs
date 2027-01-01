//! **Copy screenshot**: what the view paints, handed to `scoria-export` to
//! draw as a PNG ([`scoria_export::graph`]).
//!
//! Obsidian copies the graph's canvas: the view's size in device pixels, a
//! transparent ground, the nodes, links and labels as the view shows them
//! (`tools/obsidian-probe/results/2026-12-26-graph-screenshot-ribbon-drag.json`,
//! `s01`). gpui cannot read a view's pixels back, so the shot is built from
//! the same state the canvas paints from, with the same rules: the colours,
//! the node scale, the fades while a node is hovered, and which labels show.
//! A change to the painting in `render` wants the same change here.

use super::*;
use scoria_export::graph::{Disc, GraphShot, Label, Line};

fn color(hsla: Hsla) -> scoria_export::Color {
    let rgba: gpui::Rgba = hsla.into();
    scoria_export::Color::from_f32(rgba.r, rgba.g, rgba.b, rgba.a)
}

impl GraphView {
    /// The view as it is drawn now, in its own logical pixels, for a window
    /// at `ratio` device pixels per pixel; `None` before its first paint.
    pub fn screenshot(&self, theme: &Theme, ratio: f32, line_height: f32) -> Option<GraphShot> {
        let width = f32::from(self.bounds.size.width);
        let height = f32::from(self.bounds.size.height);
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let origin = self.bounds.origin;
        let layout = self.layout.lock().unwrap_or_else(|e| e.into_inner());
        let positions: Vec<(f32, f32)> = layout
            .bodies
            .iter()
            .map(|b| {
                let p = self.to_screen(b.x, b.y);
                (f32::from(p.x - origin.x), f32::from(p.y - origin.y))
            })
            .collect();
        drop(layout);
        let inside = |(x, y): (f32, f32)| x >= 0.0 && y >= 0.0 && x <= width && y <= height;
        let hovered = self.hovered;
        let highlight: HashSet<usize> = match hovered {
            Some(h) => {
                let mut s: HashSet<usize> = self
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
        let current_ix = self
            .current
            .as_ref()
            .and_then(|c| self.index.get(c))
            .copied();
        let line_mult = self.config.line_size_multiplier.unwrap_or(1.0);
        let arrows = self.config.show_arrow.unwrap_or(false);
        let node_scale = self.scale.clamp(0.35, 1.6);
        let fade = if hovered.is_some() { 0.4 } else { 1.0 };
        let mut edge_color = theme.tokens.graph_line;
        edge_color.a *= fade;
        let mut head_color = theme.tokens.text_normal;
        head_color.a *= 0.5 * fade;

        let mut shot = GraphShot {
            width,
            height,
            ratio,
            font: theme.ui_font.to_string(),
            ..GraphShot::default()
        };
        // Links: the plain ones under the highlighted ones, as painted.
        let mut bright = Vec::new();
        let mut bright_heads = Vec::new();
        for &(a, b) in self.edges.iter() {
            let (Some(&pa), Some(&pb)) = (positions.get(a as usize), positions.get(b as usize))
            else {
                continue;
            };
            if !inside(pa) && !inside(pb) {
                continue;
            }
            let on = hovered.is_some()
                && highlight.contains(&(a as usize))
                && highlight.contains(&(b as usize));
            let (width, colour) = if on {
                (1.5 * line_mult, theme.tokens.interactive_accent)
            } else {
                (1.0 * line_mult, edge_color)
            };
            let line = Line {
                from: pa,
                to: pb,
                width,
                color: color(colour),
            };
            let head = arrows
                .then(|| {
                    let r = self.node_radius(&self.nodes[b as usize]) * node_scale;
                    arrowhead(
                        point(px(pa.0), px(pa.1)),
                        point(px(pb.0), px(pb.1)),
                        r,
                        4.0 + 2.0 * line_mult,
                    )
                })
                .flatten()
                .map(|corners| corners.map(|p| (f32::from(p.x), f32::from(p.y))));
            if on {
                bright.push(line);
                bright_heads.extend(head.map(|h| (h, color(theme.tokens.interactive_accent))));
            } else {
                shot.lines.push(line);
                shot.heads.extend(head.map(|h| (h, color(head_color))));
            }
        }
        shot.lines.extend(bright);
        shot.heads.extend(bright_heads);

        let label_from = self.label_threshold();
        let mut labels = 0;
        for (i, node) in self.nodes.iter().enumerate() {
            let Some(&(x, y)) = positions.get(i) else {
                continue;
            };
            let r = self.node_radius(node) * node_scale;
            if x + r < 0.0 || x - r > width || y + r < 0.0 || y - r > height {
                continue;
            }
            let dim = hovered.is_some() && !highlight.contains(&i);
            let mut colour = match node.kind {
                NodeKind::Note => node.color.unwrap_or(theme.tokens.graph_node),
                NodeKind::Attachment => theme.tokens.graph_node_attachment,
                NodeKind::Unresolved => {
                    let mut c = theme.tokens.graph_node_unresolved;
                    c.a *= 0.5;
                    c
                }
                NodeKind::Tag => theme.tokens.graph_node_tag,
            };
            if Some(i) == current_ix {
                colour = theme.tokens.graph_node_focused;
            }
            if Some(i) == hovered {
                colour = theme.tokens.interactive_accent;
            }
            if dim {
                colour.a *= 0.3;
            }
            shot.discs.push(Disc {
                center: (x, y),
                radius: r,
                color: color(colour),
                ring: node.kind == NodeKind::Unresolved,
            });
            let show_label = Some(i) == hovered
                || Some(i) == current_ix
                || (self.scale >= label_from && labels < 400 && !dim);
            if show_label {
                labels += 1;
                shot.labels.push(Label {
                    text: node.label.to_string(),
                    center_x: x,
                    top: y + r + 3.0,
                    line_height,
                    size: 11.0,
                    color: color(if dim {
                        theme.tokens.text_faint
                    } else {
                        theme.tokens.graph_text
                    }),
                });
            }
        }
        Some(shot)
    }
}
