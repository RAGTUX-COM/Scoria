//! Right-to-left text laid out by Scoria rather than by gpui.
//!
//! The pinned gpui shapes a right-to-left run correctly (cosmic-text runs
//! the bidi algorithm and positions the glyphs where they belong), but it
//! keeps the glyphs in byte order with x falling, and its wrapping and its
//! byte-to-x maps assume x rises with the byte: a Hebrew paragraph was
//! never wrapped (each glyph's measured width came out negative) and ran
//! off the left edge as one row, and the caret stood at the wrong end.
//! So a right-to-left line is laid out here: its rows are broken in
//! logical order (`scoria_text::bidi::break_rows`) from the advances of
//! the unwrapped layout, each row is shaped on its own (the shaper then
//! reorders within the row, as the bidi algorithm does per visual line),
//! the rows are right-aligned, and the caret is mapped with
//! `scoria_text::bidi::VisualRow`. The editor uses [`RtlRows`] for its
//! lines and the reading view [`RtlText`] for its paragraphs, whose clicks,
//! selection and hover are hit-tested through [`RowGeometry`]: a press
//! maps to the nearest caret, a link to the glyph under the pointer, and a
//! selection, which is logical, is washed in one rectangle per run of
//! selected glyphs that stand side by side, as a browser draws it.

use gpui::{
    point, px, relative, App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId,
    HighlightStyle, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId, LineLayout,
    MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Style,
    TextAlign, TextRun, TextStyle, Window, WrappedLine,
};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// A right-to-left line's rows, right-aligned in `align`.
pub struct RtlRows {
    /// The width the rows are right-aligned in.
    pub align: Pixels,
    pub rows: Vec<RtlRow>,
}

pub struct RtlRow {
    /// The bytes of the line the row holds.
    pub range: Range<usize>,
    pub line: ShapedLine,
    pub map: scoria_text::bidi::VisualRow,
}

impl RtlRows {
    /// The left edge of row `r`, from the text's left edge.
    pub fn offset(&self, r: usize) -> Pixels {
        self.rows
            .get(r)
            .map_or(px(0.), |row| (self.align - row.line.width).max(px(0.)))
    }

    /// The row byte `d` is on: the last row starting at or before it, so
    /// a byte on a break belongs to the row it starts.
    pub fn row_of(&self, d: usize) -> usize {
        self.rows
            .iter()
            .rposition(|row| row.range.start <= d)
            .unwrap_or(0)
    }

    /// The row and x of the caret before byte `d`.
    pub fn caret(&self, d: usize) -> (usize, Pixels) {
        let r = self.row_of(d);
        let row = &self.rows[r];
        let x = row.map.caret_x(d.saturating_sub(row.range.start));
        (r, self.offset(r) + px(x))
    }
}

/// Lays out a right-to-left line from `line`, its unwrapped layout: the
/// glyphs, put left to right, give each byte's advance; the rows break in
/// logical order at `wrap_width`; and each row is shaped again on its own
/// with its share of the runs.
pub fn rtl_rows(
    window: &mut Window,
    text: &str,
    line: &WrappedLine,
    runs: &[TextRun],
    size: Pixels,
    wrap_width: Option<Pixels>,
) -> RtlRows {
    let layout = &line.unwrapped_layout;
    let mut sorted = glyphs(layout);
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let advances: Vec<(usize, f32)> = sorted
        .iter()
        .enumerate()
        .map(|(i, &(byte, x))| {
            let next = sorted.get(i + 1).map_or(f32::from(layout.width), |g| g.1);
            (byte, (next - x).max(0.))
        })
        .collect();
    let align = wrap_width.unwrap_or(layout.width);
    let ranges = match wrap_width {
        Some(w) if layout.width > w => scoria_text::bidi::break_rows(text, &advances, f32::from(w)),
        _ => std::iter::once(0..text.len()).collect(),
    };
    let rows = ranges
        .into_iter()
        .map(|range| {
            let row_text = &text[range.clone()];
            let shaped = window.text_system().shape_line(
                SharedString::from(row_text.to_string()),
                size,
                &slice_runs(runs, range.clone()),
                None,
            );
            let map = scoria_text::bidi::VisualRow::new(
                row_text,
                &glyphs(&shaped),
                f32::from(shaped.width),
            );
            RtlRow {
                range,
                line: shaped,
                map,
            }
        })
        .collect();
    RtlRows { align, rows }
}

/// Where row `r` of a right-to-left line whose top-left is `origin` is
/// painted: right-aligned, `row_height` per row down.
pub fn rtl_row_origin(
    origin: Point<Pixels>,
    rtl: &RtlRows,
    r: usize,
    row_height: Pixels,
) -> Point<Pixels> {
    point(origin.x + rtl.offset(r), origin.y + row_height * r as f32)
}

/// A layout's glyphs as `(byte, x)`, in the order gpui keeps them (byte
/// order, for a right-to-left run as much as any: the x positions are the
/// visual ones).
fn glyphs(layout: &LineLayout) -> Vec<(usize, f32)> {
    layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|g| (g.index, f32::from(g.position.x)))
        .collect()
}

/// The part of `runs` that covers the bytes `range`.
fn slice_runs(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let (start, end) = (at, at + run.len);
        at = end;
        let (s, e) = (start.max(range.start), end.min(range.end));
        if s < e {
            let mut piece = run.clone();
            piece.len = e - s;
            out.push(piece);
        }
    }
    out
}

// ----- the reading view's paragraphs ---------------------------------------

/// One row of a right-to-left paragraph as its hit tests see it: the
/// paragraph's bytes the row holds, its left edge from the paragraph's,
/// and its glyphs left to right. Pure data, so the hit tests run without a
/// window.
#[derive(Debug, Clone, Default)]
pub struct RowGeometry {
    /// The paragraph's bytes on this row.
    pub range: Range<usize>,
    /// The row's left edge from the paragraph's (its rows are
    /// right-aligned).
    pub left: f32,
    map: scoria_text::bidi::VisualRow,
    /// Each glyph left to right: the row's bytes of its cluster, and its
    /// left and right edges from the row's.
    spans: Vec<(Range<usize>, f32, f32)>,
}

impl RowGeometry {
    /// The row holding `text`, the paragraph's bytes `range`, from the
    /// `(byte, x)` of its glyphs (row bytes, any order) and its width.
    pub fn new(
        text: &str,
        range: Range<usize>,
        left: f32,
        glyphs: &[(usize, f32)],
        width: f32,
    ) -> RowGeometry {
        let map = scoria_text::bidi::VisualRow::new(text, glyphs, width);
        let mut sorted = glyphs.to_vec();
        sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut starts: Vec<usize> = sorted.iter().map(|g| g.0).collect();
        starts.sort_unstable();
        starts.dedup();
        let spans = sorted
            .iter()
            .enumerate()
            .map(|(i, &(byte, x))| {
                let next = sorted.get(i + 1).map_or(width, |g| g.1);
                let at = starts.partition_point(|&s| s <= byte);
                let end = starts.get(at).copied().unwrap_or(text.len());
                (byte..end, x, next.max(x))
            })
            .collect();
        RowGeometry {
            range,
            left,
            map,
            spans,
        }
    }
}

/// The row a point `y` down the paragraph is on, the first or last one
/// above or below it.
fn row_at(rows: &[RowGeometry], y: f32, line_height: f32) -> usize {
    let r = (y / line_height).floor().max(0.) as usize;
    r.min(rows.len().saturating_sub(1))
}

/// The caret position nearest the point `(x, y)` from the paragraph's
/// top-left, as a byte of the paragraph: what a press or a drag selects
/// from. Right of a row is its logical start, left of it its end.
pub fn caret_at(rows: &[RowGeometry], x: f32, y: f32, line_height: f32) -> usize {
    let Some(row) = rows.get(row_at(rows, y, line_height)) else {
        return 0;
    };
    (row.range.start + row.map.index_at(x - row.left)).min(row.range.end)
}

/// The byte of the glyph under `(x, y)`, or `None` beside or between the
/// rows' glyphs: what a link answers to.
pub fn glyph_at(rows: &[RowGeometry], x: f32, y: f32, line_height: f32) -> Option<usize> {
    if y < 0. || y >= line_height * rows.len() as f32 {
        return None;
    }
    let row = rows.get(row_at(rows, y, line_height))?;
    row.map.glyph_at(x - row.left).map(|b| row.range.start + b)
}

/// The top of the caret before byte `index`, from the paragraph's
/// top-left.
pub fn caret_point(rows: &[RowGeometry], index: usize, line_height: f32) -> (f32, f32) {
    let r = rows
        .iter()
        .rposition(|row| row.range.start <= index)
        .unwrap_or(0);
    let Some(row) = rows.get(r) else {
        return (0., 0.);
    };
    let local = index.saturating_sub(row.range.start).min(row.range.len());
    (row.left + row.map.caret_x(local), line_height * r as f32)
}

/// The rectangles a selection of the paragraph's bytes `range` is washed
/// in, from its top-left, as a browser draws one: the selection is
/// logical, so on a row of mixed direction it covers glyphs that stand
/// apart and is drawn in as many pieces, each the run of selected glyphs
/// side by side. An empty row whose line break is selected gets a sliver
/// at its right edge, so a selection across it shows.
pub fn range_rects(
    rows: &[RowGeometry],
    range: Range<usize>,
    line_height: f32,
) -> Vec<Bounds<Pixels>> {
    let mut out = Vec::new();
    if range.is_empty() {
        return out;
    }
    for (r, row) in rows.iter().enumerate() {
        let top = line_height * r as f32;
        let mut push = |x0: f32, x1: f32| {
            out.push(Bounds::new(
                point(px(row.left + x0), px(top)),
                gpui::size(px(x1 - x0), px(line_height)),
            ))
        };
        if row.range.is_empty() {
            if range.start <= row.range.start && row.range.start < range.end {
                push(-line_height / 4., 0.);
            }
            continue;
        }
        if row.range.end <= range.start || range.end <= row.range.start {
            continue;
        }
        let (s, e) = (
            range.start.saturating_sub(row.range.start),
            range.end - row.range.start,
        );
        let mut piece: Option<(f32, f32)> = None;
        for (cluster, x0, x1) in &row.spans {
            if cluster.start < e && s < cluster.end.max(cluster.start + 1) {
                piece = Some(match piece {
                    Some((a, b)) if *x0 <= b + 0.5 => (a, b.max(*x1)),
                    Some((a, b)) => {
                        push(a, b);
                        (*x0, *x1)
                    }
                    None => (*x0, *x1),
                });
            }
        }
        if let Some((a, b)) = piece {
            push(a, b);
        }
    }
    out
}

/// A laid-out row of a reading-view paragraph: its shaped glyphs and its
/// geometry.
struct PlacedRow {
    line: ShapedLine,
    geometry: RowGeometry,
}

#[derive(Default)]
struct Laid {
    /// The width the rows were broken at.
    width: Pixels,
    line_height: Pixels,
    /// The paragraph's top-left, once prepainted.
    origin: Option<Point<Pixels>>,
    rows: Vec<PlacedRow>,
}

impl Laid {
    fn geometry(&self) -> Vec<RowGeometry> {
        self.rows.iter().map(|r| r.geometry.clone()).collect()
    }
}

/// Where a right-to-left paragraph was laid out and painted: what gpui's
/// `TextLayout` is to a left-to-right one, for the hit tests the reading
/// view makes once the frame is painted (a press, a drag, the pointer
/// over a link).
#[derive(Clone, Default)]
pub struct RtlLayout(Rc<RefCell<Laid>>);

impl RtlLayout {
    /// `position` in the paragraph's own coordinates, and its rows.
    fn local(&self, position: Point<Pixels>) -> Option<(f32, f32, Vec<RowGeometry>, f32)> {
        let laid = self.0.borrow();
        let origin = laid.origin?;
        Some((
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
            laid.geometry(),
            f32::from(laid.line_height),
        ))
    }

    /// The byte nearest `position`, a caret position ([`caret_at`]).
    pub fn caret_at(&self, position: Point<Pixels>) -> usize {
        self.local(position)
            .map_or(0, |(x, y, rows, lh)| caret_at(&rows, x, y, lh))
    }

    /// The byte of the glyph under `position` ([`glyph_at`]).
    pub fn glyph_at(&self, position: Point<Pixels>) -> Option<usize> {
        self.local(position)
            .and_then(|(x, y, rows, lh)| glyph_at(&rows, x, y, lh))
    }

    /// Where the caret before byte `index` stands, in window coordinates.
    pub fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        let laid = self.0.borrow();
        let origin = laid.origin?;
        let (x, y) = caret_point(&laid.geometry(), index, f32::from(laid.line_height));
        Some(point(origin.x + px(x), origin.y + px(y)))
    }

    pub fn line_height(&self) -> Pixels {
        self.0.borrow().line_height
    }
}

type ClickListener = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A right-to-left paragraph of the reading view: the text with its
/// styled ranges (and the ranges set in another family, inline code's),
/// laid out in rows of the width the block is given and right-aligned,
/// each line of it (a `\n` in the text) starting a row of its own. Like
/// `InteractiveText`, a press and release on one of its clickable ranges
/// calls back with the range's index, and the pointer over one is a hand;
/// the reading view hit-tests it through [`RtlText::layout`] for
/// selection and hover. Backgrounds (a highlight's, inline code's) and the
/// selection are painted by Scoria from the rows, since gpui's background
/// painting assumes x rises with the byte.
pub struct RtlText {
    id: ElementId,
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    families: Vec<(Range<usize>, SharedString)>,
    selection: Option<(Range<usize>, Hsla)>,
    clickable: Rc<Vec<Range<usize>>>,
    on_click: Option<ClickListener>,
    layout: RtlLayout,
    /// The text style in force where the element stands (a heading's
    /// size and weight), taken at layout: the measuring closure runs
    /// outside it.
    style: Option<TextStyle>,
}

impl RtlText {
    pub fn new(
        id: impl Into<ElementId>,
        text: SharedString,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        families: Vec<(Range<usize>, SharedString)>,
    ) -> RtlText {
        RtlText {
            id: id.into(),
            text,
            highlights,
            families,
            selection: None,
            clickable: Rc::new(Vec::new()),
            on_click: None,
            layout: RtlLayout::default(),
            style: None,
        }
    }

    /// Washes the bytes `range` in `color`, a selection.
    pub fn with_selection(mut self, range: Range<usize>, color: Hsla) -> RtlText {
        self.selection = Some((range, color));
        self
    }

    /// Calls `listener` with the index of the range among `ranges` a left
    /// press and its release both landed in, as `InteractiveText::on_click`.
    pub fn on_click(
        mut self,
        ranges: Vec<Range<usize>>,
        listener: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> RtlText {
        self.clickable = Rc::new(ranges);
        self.on_click = Some(Rc::new(listener));
        self
    }

    /// The handle the paragraph's rows can be hit-tested through once it
    /// has been painted.
    pub fn layout(&self) -> RtlLayout {
        self.layout.clone()
    }
}

/// The text runs of `text` in the window's text style with `highlights`
/// over it and `families` swapped in.
fn runs_for(
    base: &TextStyle,
    text: &str,
    highlights: &[(Range<usize>, HighlightStyle)],
    families: &[(Range<usize>, SharedString)],
) -> Vec<TextRun> {
    // Every boundary any range has, so each run is one style.
    let mut cuts: Vec<usize> = vec![0, text.len()];
    for (r, _) in highlights {
        cuts.extend([r.start, r.end]);
    }
    for (r, _) in families {
        cuts.extend([r.start, r.end]);
    }
    cuts.retain(|&c| c <= text.len() && text.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let (s, e) = (w[0], w[1]);
            let mut style = base.clone();
            for (r, h) in highlights {
                if r.start <= s && e <= r.end {
                    style = style.highlight(*h);
                }
            }
            for (r, family) in families {
                if r.start <= s && e <= r.end {
                    style.font_family = family.clone();
                }
            }
            style.to_run(e - s)
        })
        .collect()
}

/// The rows of the paragraph: each of its lines broken in rows of `width`,
/// right-aligned, with the paragraph's bytes each row holds.
fn layout_rows(
    window: &mut Window,
    style: &TextStyle,
    text: &SharedString,
    highlights: &[(Range<usize>, HighlightStyle)],
    families: &[(Range<usize>, SharedString)],
    width: Pixels,
) -> Vec<PlacedRow> {
    let runs = runs_for(style, text, highlights, families);
    let size = style.font_size.to_pixels(window.rem_size());
    let lines = window
        .text_system()
        .shape_text(text.clone(), size, &runs, None, None)
        .map(|lines| lines.into_iter().collect::<Vec<_>>())
        .unwrap_or_default();
    let empty = WrappedLine::default();
    let mut out = Vec::new();
    let mut start = 0;
    for (n, line_text) in text.split('\n').enumerate() {
        let range = start..start + line_text.len();
        start = range.end + 1;
        let line = lines.get(n).unwrap_or(&empty);
        let line_runs = slice_runs(&runs, range.clone());
        let rows = rtl_rows(window, line_text, line, &line_runs, size, Some(width));
        for (r, row) in rows.rows.iter().enumerate() {
            let row_text = &line_text[row.range.clone()];
            let geometry = RowGeometry::new(
                row_text,
                range.start + row.range.start..range.start + row.range.end,
                f32::from(rows.offset(r)),
                &glyphs(&row.line),
                f32::from(row.line.width),
            );
            out.push(PlacedRow {
                line: row.line.clone(),
                geometry,
            });
        }
    }
    out
}

impl Element for RtlText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let (text, highlights, families) = (
            self.text.clone(),
            self.highlights.clone(),
            self.families.clone(),
        );
        let slot = self.layout.clone();
        let line_height = window.line_height();
        let text_style = window.text_style();
        self.style = Some(text_style.clone());
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                gpui::AvailableSpace::Definite(w) => w,
                _ => px(f32::MAX / 4.),
            });
            let rows = layout_rows(window, &text_style, &text, &highlights, &families, width);
            let height = line_height * rows.len().max(1) as f32;
            *slot.0.borrow_mut() = Laid {
                width,
                line_height,
                origin: None,
                rows,
            };
            gpui::size(width, height)
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        _cx: &mut App,
    ) -> Hitbox {
        // Laid out again when the final width is not the one measured.
        let stale = {
            let laid = self.layout.0.borrow();
            laid.rows.is_empty() || laid.width != bounds.size.width
        };
        if stale {
            let style = self.style.clone().unwrap_or_else(|| window.text_style());
            let rows = layout_rows(
                window,
                &style,
                &self.text,
                &self.highlights,
                &self.families,
                bounds.size.width,
            );
            let mut laid = self.layout.0.borrow_mut();
            laid.width = bounds.size.width;
            laid.rows = rows;
        }
        {
            let mut laid = self.layout.0.borrow_mut();
            laid.line_height = window.line_height();
            laid.origin = Some(bounds.origin);
        }
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        {
            let laid = self.layout.0.borrow();
            let line_height = laid.line_height;
            let geometry = laid.geometry();
            let wash = |range: Range<usize>, color: Hsla, window: &mut Window| {
                for rect in range_rects(&geometry, range, f32::from(line_height)) {
                    let rect = Bounds::new(bounds.origin + rect.origin, rect.size);
                    window.paint_quad(gpui::fill(rect, color));
                }
            };
            // Backgrounds first, then the selection over them, then the
            // glyphs.
            for (range, h) in &self.highlights {
                if let Some(color) = h.background_color {
                    wash(range.clone(), color, window);
                }
            }
            if let Some((range, color)) = self.selection.clone() {
                wash(range, color, window);
            }
            for (r, row) in laid.rows.iter().enumerate() {
                let at = point(
                    bounds.origin.x + px(row.geometry.left),
                    bounds.origin.y + line_height * r as f32,
                );
                let _ = row
                    .line
                    .paint(at, line_height, TextAlign::Left, None, window, cx);
            }
        }
        let (Some(listener), Some(global_id)) = (self.on_click.clone(), global_id) else {
            return;
        };
        let clickable = self.clickable.clone();
        let layout = self.layout.clone();
        let on_link = {
            let (layout, clickable) = (layout.clone(), clickable.clone());
            move |position| {
                layout
                    .glyph_at(position)
                    .and_then(|at| clickable.iter().position(|r| r.contains(&at)))
            }
        };
        if hitbox.is_hovered(window) && on_link(window.mouse_position()).is_some() {
            window.set_cursor_style(gpui::CursorStyle::PointingHand, hitbox);
        }
        window.with_element_state::<Rc<Cell<Option<usize>>>, _>(global_id, |down, window| {
            let down = down.unwrap_or_default();
            {
                let (down, hitbox, on_link) = (down.clone(), hitbox.clone(), on_link.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                    if phase == DispatchPhase::Bubble
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        down.set(on_link(event.position));
                    }
                });
            }
            {
                let (down, hitbox) = (down.clone(), hitbox.clone());
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                        return;
                    }
                    let pressed = down.take();
                    if !hitbox.is_hovered(window) {
                        return;
                    }
                    if let Some(ix) = pressed.filter(|&ix| on_link(event.position) == Some(ix)) {
                        listener(ix, window, cx);
                    }
                });
            }
            ((), down)
        });
    }
}

/// Whether `text` runs right to left, by its first strong character.
pub fn is_rtl(text: &str) -> bool {
    scoria_text::bidi::strong_direction(text) == Some(scoria_text::bidi::Direction::Rtl)
}

#[cfg(test)]
mod tests {
    use super::{caret_at, caret_point, glyph_at, range_rects, RowGeometry};

    const LH: f32 = 20.;

    /// The rectangles as `(left, right, top)`.
    fn rects(rows: &[RowGeometry], range: std::ops::Range<usize>) -> Vec<(f32, f32, f32)> {
        range_rects(rows, range, LH)
            .into_iter()
            .map(|b| {
                let (x, y, w) = (
                    f32::from(b.origin.x),
                    f32::from(b.origin.y),
                    f32::from(b.size.width),
                );
                (x, x + w, y)
            })
            .collect()
    }

    /// `שלום abc` in a right-to-left paragraph: the Latin run stands at
    /// the left, read left to right, the space between them takes the
    /// paragraph's direction. Bytes: ש0 ל2 ו4 ם6, the space 8, a9 b10 c11.
    fn mixed() -> Vec<RowGeometry> {
        let text = "שלום abc";
        let glyphs = [
            (9, 0.),
            (10, 10.),
            (11, 20.),
            (8, 30.),
            (6, 40.),
            (4, 50.),
            (2, 60.),
            (0, 70.),
        ];
        vec![RowGeometry::new(text, 0..text.len(), 0., &glyphs, 80.)]
    }

    #[test]
    fn a_press_finds_the_nearer_edge_in_either_direction() {
        let rows = mixed();
        // The right half of ש is before it, its left half after it.
        assert_eq!(caret_at(&rows, 75., 5., LH), 0);
        assert_eq!(caret_at(&rows, 72., 5., LH), 2);
        // In the Latin run the left half of a glyph is before it.
        assert_eq!(caret_at(&rows, 12., 5., LH), 10);
        assert_eq!(caret_at(&rows, 18., 5., LH), 11);
        // Right of a right-to-left row is its start.
        assert_eq!(caret_at(&rows, 200., 5., LH), 0);
    }

    #[test]
    fn a_link_at_a_direction_boundary_answers_only_over_its_glyphs() {
        let rows = mixed();
        let link = 9..12;
        let over = |x: f32, y: f32| glyph_at(&rows, x, y, LH).is_some_and(|b| link.contains(&b));
        assert!(over(5., 5.));
        assert!(over(25., 5.));
        // The space beside it and the Hebrew beyond are not the link.
        assert!(!over(35., 5.));
        assert!(!over(45., 5.));
        // Nor is anything beside the row, above it or below it.
        assert_eq!(glyph_at(&rows, 85., 5., LH), None);
        assert_eq!(glyph_at(&rows, 5., -1., LH), None);
        assert_eq!(glyph_at(&rows, 5., 25., LH), None);
        // The link's start is the left edge of its first glyph.
        assert_eq!(caret_point(&rows, 9, LH), (0., 0.));
        // A right-to-left glyph's caret is at its right edge.
        assert_eq!(caret_point(&rows, 6, LH), (50., 0.));
    }

    #[test]
    fn a_logical_selection_over_mixed_text_is_drawn_in_pieces() {
        let rows = mixed();
        // ם, the space, a and b: logically one run, visually two, with c
        // standing between them unselected.
        assert_eq!(rects(&rows, 6..11), vec![(0., 20., 0.), (30., 50., 0.)]);
        // The whole row is one piece.
        assert_eq!(rects(&rows, 0..12), vec![(0., 80., 0.)]);
        assert!(rects(&rows, 4..4).is_empty());
    }

    #[test]
    fn digits_in_arabic_run_left_to_right_and_split_a_selection() {
        // `مرحبا 123`: the five letters at 0..10, the space 10, the digits
        // 11..14 at the left, read left to right.
        let text = "مرحبا 123";
        let glyphs = [
            (11, 0.),
            (12, 8.),
            (13, 16.),
            (10, 24.),
            (8, 30.),
            (6, 38.),
            (4, 46.),
            (2, 54.),
            (0, 62.),
        ];
        let rows = vec![RowGeometry::new(text, 0..text.len(), 0., &glyphs, 70.)];
        assert_eq!(rects(&rows, 8..12), vec![(0., 8., 0.), (24., 38., 0.)]);
        assert_eq!(caret_point(&rows, 11, LH), (0., 0.));
        assert_eq!(caret_at(&rows, 6., 5., LH), 12);
        assert_eq!(caret_at(&rows, 64., 5., LH), 2);
    }

    /// `אב גד הו` broken after the second word in a 100 px column: the
    /// first row keeps its trailing space, which runs right to left and so
    /// stands at its left end, and each row is right-aligned.
    fn wrapped() -> Vec<RowGeometry> {
        let text = "אב גד הו";
        let first = [(9, 0.), (7, 5.), (5, 15.), (4, 25.), (2, 30.), (0, 40.)];
        let second = [(2, 0.), (0, 10.)];
        vec![
            RowGeometry::new(&text[0..10], 0..10, 50., &first, 50.),
            RowGeometry::new(&text[10..], 10..14, 80., &second, 20.),
        ]
    }

    #[test]
    fn a_press_finds_its_row_and_the_trailing_space_ends_it() {
        let rows = wrapped();
        assert_eq!(caret_at(&rows, 95., 5., LH), 0);
        assert_eq!(caret_at(&rows, 95., 25., LH), 10);
        // Left of the first row, past its trailing space, is its end.
        assert_eq!(caret_at(&rows, 40., 5., LH), 10);
        assert_eq!(caret_at(&rows, 52., 5., LH), 10);
        // Below the last row is the last row; above the first the first.
        assert_eq!(caret_at(&rows, 60., 300., LH), 14);
        assert_eq!(caret_at(&rows, 95., -30., LH), 0);
        assert_eq!(caret_point(&rows, 12, LH), (90., 20.));
    }

    #[test]
    fn a_selection_across_a_wrap_is_washed_on_each_row() {
        let rows = wrapped();
        assert_eq!(rects(&rows, 2..12), vec![(50., 90., 0.), (90., 100., 20.)]);
        // The trailing space alone, at the row's left end.
        assert_eq!(rects(&rows, 9..10), vec![(50., 55., 0.)]);
    }

    #[test]
    fn an_empty_line_takes_a_press_and_shows_a_selection_across_it() {
        // `אב`, a line break, an empty line, a line break, `גד`.
        let text = "אב\n\nגד";
        let rows = vec![
            RowGeometry::new(&text[0..4], 0..4, 80., &[(2, 0.), (0, 10.)], 20.),
            RowGeometry::new("", 5..5, 100., &[], 0.),
            RowGeometry::new(&text[6..10], 6..10, 80., &[(2, 0.), (0, 10.)], 20.),
        ];
        assert_eq!(caret_at(&rows, 50., 25., LH), 5);
        assert_eq!(glyph_at(&rows, 99., 25., LH), None);
        assert_eq!(
            rects(&rows, 0..10),
            vec![(80., 100., 0.), (95., 100., 20.), (80., 100., 40.)]
        );
        // A selection ending at the empty line leaves it bare.
        assert_eq!(rects(&rows, 0..5), vec![(80., 100., 0.)]);
    }
}
