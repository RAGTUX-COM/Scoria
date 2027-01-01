//! GPUI rendering of a reading-view [`Model`].
//!
//! Top-level blocks go through a lazily measured `list`, so a long note only
//! lays out the blocks on screen. Inline content is one `InteractiveText`
//! per run of text, with the styled ranges from the model and clickable
//! ranges for links, tags and footnote references.

use super::extend::{self, Area, Geometry, Grain, Head, Motion, Moved, Spot};
use super::model::{
    Embed, EmbedKind, HtmlTableExtras, InlineStyle, LinkTarget, Model, RBlock, RItem, RichText,
    Script, Segment, TaskMarker,
};
use crate::assets::{callout_icon, icon};
use crate::editor::{pane_field_keys, CloseFind, Editor, PropertySurface, PANE_CONTEXT};
use crate::fold::{self, FoldKey};
use crate::inline_field;
use crate::math::{self, FormulaElement, Inline, Overlay, ScriptText, SpaceWidths};
use crate::properties::{Field, Part, Target};
use crate::properties::{PROPERTIES_FOLD_ID, PROPERTY_ID_BASE};
use crate::text_input;
use crate::theme::Theme;
use crate::title_field::TitleRename;
use gpui::{
    actions, canvas, div, img, list, prelude::*, px, AnyElement, App, Bounds, ClipboardItem,
    Context, CursorStyle, DispatchPhase, DragMoveEvent, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, FontStyle, FontWeight,
    GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    InteractiveText, LayoutId, ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, ObjectFit, Pixels, Point, SharedString, SharedUri, StrikethroughStyle,
    StyledText, Subscription, Task, TextLayout, TextRun, UTF16Selection, UnderlineStyle, Window,
    WindowTextSystem,
};
use scoria_formats::config::PropertyTypes;
use scoria_formats::properties::{PropertiesInDocument, Property, PropertyType};
use scoria_formats::FileKind;
use scoria_highlight::{highlight, Paint};
use scoria_markdown::Alignment;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

actions!(
    reading,
    [
        ScrollPageDown,
        ScrollPageUp,
        ScrollLineDown,
        ScrollLineUp,
        ScrollToTop,
        ScrollToBottom,
        SelectAll,
        Copy,
        ExtendLeft,
        ExtendRight,
        ExtendWordLeft,
        ExtendWordRight,
        ExtendUp,
        ExtendDown,
        ExtendLineStart,
        ExtendLineEnd,
        ExtendPageUp,
        ExtendPageDown,
        ExtendToEnd,
        /// Tab in the inline title, which leaves it.
        LeaveTitle,
    ]
);

/// The key context while the inline title is being typed into.
const TITLE_CONTEXT: &str = "ReadingTitle";

/// Binds the reading view's scrolling and selection keys in its own context;
/// call once at startup. Obsidian's reading view is a DOM scroller with no
/// commands of its own, so this is the browser's set of page-scrolling keys
/// rather than a probed Obsidian binding: the page keys and Space for a page,
/// the arrows for a line, Home and End (plain and with Mod, which a document
/// scroller treats alike) for the ends. The selection's keys were probed
/// (`tools/obsidian-probe/reading-selection-and-title.mjs`): Shift with a
/// motion extends a selection, Mod+C copies it, and Mod+A selects nothing.
pub fn bind_keys(cx: &mut App) {
    crate::keys::bind(cx, keys());
}

/// The reading view's keys for every platform (see [`crate::keys`]): Mod
/// is Cmd on macOS, where a document also goes to its ends with Cmd+Up and
/// Cmd+Down.
pub(crate) fn keys() -> Vec<crate::keys::Key> {
    use crate::keys::key;
    let ctx = Some("ReadingView");
    vec![
        key("pagedown", ScrollPageDown, ctx),
        key("pageup", ScrollPageUp, ctx),
        key("space", ScrollPageDown, ctx),
        key("shift-space", ScrollPageUp, ctx),
        key("down", ScrollLineDown, ctx),
        key("up", ScrollLineUp, ctx),
        key("home", ScrollToTop, ctx),
        key("mod-home", ScrollToTop, ctx),
        key("mac:cmd-up", ScrollToTop, ctx),
        key("end", ScrollToBottom, ctx),
        key("mod-end", ScrollToBottom, ctx),
        key("mac:cmd-down", ScrollToBottom, ctx),
        key("mod-a", SelectAll, ctx),
        key("mod-c", Copy, ctx),
        key("shift-left", ExtendLeft, ctx),
        key("shift-right", ExtendRight, ctx),
        key("pc:ctrl-shift-left", ExtendWordLeft, ctx),
        key("pc:ctrl-shift-right", ExtendWordRight, ctx),
        key("mac:alt-shift-left", ExtendWordLeft, ctx),
        key("mac:alt-shift-right", ExtendWordRight, ctx),
        key("shift-up", ExtendUp, ctx),
        key("shift-down", ExtendDown, ctx),
        key("pc:ctrl-shift-up", ExtendUp, ctx),
        key("pc:ctrl-shift-down", ExtendDown, ctx),
        key("shift-home", ExtendLineStart, ctx),
        key("shift-end", ExtendLineEnd, ctx),
        key("mac:cmd-shift-left", ExtendLineStart, ctx),
        key("mac:cmd-shift-right", ExtendLineEnd, ctx),
        key("shift-pageup", ExtendPageUp, ctx),
        key("shift-pagedown", ExtendPageDown, ctx),
        key("mod-shift-end", ExtendToEnd, ctx),
        key("mac:cmd-shift-down", ExtendToEnd, ctx),
    ]
    .into_iter()
    .chain(text_input::field_keys(Some(TITLE_CONTEXT)))
    .chain([key("tab", LeaveTitle, Some(TITLE_CONTEXT))])
    .collect()
}

/// What `render` multiplies the base font size by for the line height, and so
/// how tall the line an arrow key scrolls is.
pub(crate) const LINE_HEIGHT: f32 = 1.6;

/// Pixels a page key scrolls a viewport this tall: the viewport less an eighth
/// of it capped at 40 px, which is what a browser's page keys do, so a strip of
/// the page just read stays on screen. A viewport of zero is a view that has
/// not been painted yet, which has nothing to scroll.
pub(crate) fn page_distance(viewport: f32) -> f32 {
    if viewport <= 0. {
        return 0.;
    }
    viewport - (viewport / 8.).min(40.)
}

/// Pixels an arrow key scrolls: one rendered line.
pub(crate) fn line_distance(base_font_size: f32) -> f32 {
    base_font_size * LINE_HEIGHT
}

/// Whether a [`ReadingView::set_note`] is a reload of the note already on
/// screen, which keeps the reader's place and their folds. Moving to another
/// note, or to no note at all, drops both.
pub(crate) fn same_note(current: Option<&str>, next: Option<&str>) -> bool {
    next.is_some() && current == next
}

/// The space above the first block in both views: the pane body's top
/// padding, with the inline title inside it when one is shown.
pub(crate) const HEADER_TOP: f32 = 24.;

/// The reading view's list items ahead of the blocks: one, the header (the
/// top padding and the inline title). It is an item of the list rather than
/// a sibling above it so it scrolls away with the note, as Obsidian's
/// `.mod-header` does: drawn outside the list it stayed pinned while the
/// blocks scrolled under it (#72).
const HEAD: usize = 1;

/// The list item that draws top-level block `ix`.
fn item_of_block(ix: usize) -> usize {
    ix + HEAD
}

/// The top-level block list item `item` draws: none for the header. The
/// footer's item comes out as one past the last block, which callers that
/// index the model see as no block.
fn block_of_item(item: usize) -> Option<usize> {
    item.checked_sub(HEAD)
}

/// How many items the list holds: the header, one per top-level block, and
/// the footer when there is one.
fn item_count(blocks: usize, footer: bool) -> usize {
    HEAD + blocks + usize::from(footer)
}

/// The top-level block a scroll position reads as: the one at the top of
/// the view, or the first block while the header is showing, since nothing
/// of the note comes before it.
fn block_at_top(item: usize) -> usize {
    block_of_item(item).unwrap_or(0)
}

/// The item a scroll to top-level block `ix` puts at the top of the view:
/// the block's own, but the header for the first block, so a jump to the
/// start of the note (Scroll to top, a history entry or a mode switch made
/// at the top, which [`block_at_top`] reads as block 0) shows the title
/// again rather than scrolling it away.
fn scroll_item(ix: usize) -> usize {
    if ix == 0 {
        0
    } else {
        item_of_block(ix)
    }
}

/// The inline title a note shows above its first block: the basename
/// without its extension. Only a markdown note has one; the image a
/// synthetic model embeds, or a file no view can draw, shows none.
pub(crate) fn inline_title(path: &str) -> Option<&str> {
    if !FileKind::from_path(path).is_markdown() {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    Some(name.rsplit_once('.').map_or(name, |(stem, _)| stem))
}

/// The title the header row shows: none unless `showInlineTitle` is on and
/// a note is open.
pub(crate) fn shown_title(show: bool, path: Option<&str>) -> Option<&str> {
    if !show {
        return None;
    }
    path.and_then(inline_title)
}

/// Height of the header row above the first block, in pixels, for a body
/// font of `base` pixels: the top padding, plus the title when there is
/// one. Obsidian's `.inline-title` is an h1 — 1.618em at weight 700 on a
/// 1.2 line, 25.888 px / 31.07 px at the 16 px default — with a 0.5em
/// margin below it, the 12.944 px measured. The editor reserves the same
/// height above its first line, so a mode switch does not move the text.
pub(crate) fn header_height(base: f32, title: bool) -> f32 {
    let (size, _, line_height) = crate::theme::heading_style(1);
    let h1 = base * size;
    HEADER_TOP
        + if title {
            h1 * line_height + h1 * 0.5
        } else {
            0.
        }
}

// ----- selection ---------------------------------------------------------------

/// A place in the reading view's text: which top-level block it belongs to,
/// which [`RichText`] inside that block, and a byte offset into that run's
/// own string. Obsidian's reading view is a DOM document, so a position
/// there is a text node and an offset; this is the same triple over the
/// model the view paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadingPos {
    /// Index into [`Model::blocks`].
    pub block: usize,
    /// [`RichText::id`], unique within one model.
    pub rich: usize,
    /// Byte offset into that run's text.
    pub offset: usize,
}

/// One [`RichText`] of a note, in document order: what a selection can
/// cover, and what copying it joins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run<'a> {
    pub block: usize,
    pub rich: usize,
    pub text: &'a str,
    /// What separates this run from the one before it when a selection is
    /// joined into plain text: a newline for a new line of the document,
    /// or a tab between the cells of one table row, which is what copying
    /// a table out of a browser gives.
    pub before: &'static str,
}

/// Every [`RichText`] of `model`, in document order, with the top-level
/// block each belongs to. This is the order a selection is read in and the
/// order copying joins, so it walks the model the way the renderer draws
/// it: an embedded note's blocks where the embed sits, a callout's title
/// before its children, a table's header row before its body.
///
/// Blocks with no inline model carry nothing here and so cannot be
/// selected: a code block (which has a copy button of its own), raw HTML,
/// a display formula, and the properties block, whose rows are built by
/// the properties module rather than held in the model.
pub(crate) fn runs(model: &Model) -> Vec<Run<'_>> {
    let mut out = Vec::new();
    for (ix, block) in model.blocks.iter().enumerate() {
        collect_runs(std::slice::from_ref(block), ix, &mut out);
    }
    out
}

fn collect_runs<'a>(blocks: &'a [RBlock], block: usize, out: &mut Vec<Run<'a>>) {
    let push = |text: &'a RichText, before: &'static str, out: &mut Vec<Run<'a>>| {
        out.push(Run {
            block,
            rich: text.id,
            text: &text.text,
            before,
        });
    };
    for b in blocks {
        match b {
            // The renderer lays a paragraph's segments out in a column, so
            // every text segment of one starts a line of its own.
            RBlock::Paragraph(segments) => {
                for segment in segments {
                    match segment {
                        Segment::Text(text) => push(text, "\n", out),
                        Segment::Embed(embed) => {
                            if let EmbedKind::Note { blocks, .. } = &embed.kind {
                                collect_runs(blocks, block, out);
                            }
                        }
                        Segment::Math(_) => {}
                    }
                }
            }
            RBlock::Heading { text, .. } => push(text, "\n", out),
            RBlock::Quote(children) => collect_runs(children, block, out),
            RBlock::Callout {
                title, children, ..
            } => {
                push(title, "\n", out);
                collect_runs(children, block, out);
            }
            RBlock::List { items, .. } => {
                for item in items {
                    collect_runs(&item.children, block, out);
                }
            }
            RBlock::Table { header, rows, .. } => {
                for row in std::iter::once(header).chain(rows.iter()) {
                    for (at, cell) in row.iter().enumerate() {
                        push(cell, if at == 0 { "\n" } else { "\t" }, out);
                    }
                }
            }
            RBlock::Footnotes(notes) => {
                for (_, body) in notes {
                    collect_runs(body, block, out);
                }
            }
            RBlock::Details { summary, body, .. } => {
                push(summary, "\n", out);
                collect_runs(body, block, out);
            }
            RBlock::Processed(blocks) => collect_runs(blocks, block, out),
            RBlock::Properties(_)
            | RBlock::ThematicBreak
            | RBlock::Code { .. }
            | RBlock::Html(_)
            | RBlock::Math(_)
            | RBlock::ProcessorError { .. } => {}
        }
    }
}

/// Where `pos` sits in `runs`, by block and run id.
fn run_index(runs: &[Run<'_>], pos: ReadingPos) -> Option<usize> {
    runs.iter()
        .position(|r| r.block == pos.block && r.rich == pos.rich)
}

/// The two ends of a selection in document order, lowest first. `None`
/// when either end names a run this model does not have, which is what an
/// anchor left over from another note looks like.
pub(crate) fn ordered(
    runs: &[Run<'_>],
    anchor: ReadingPos,
    head: ReadingPos,
) -> Option<(ReadingPos, ReadingPos)> {
    let a = run_index(runs, anchor)?;
    let b = run_index(runs, head)?;
    Some(if (a, anchor.offset) <= (b, head.offset) {
        (anchor, head)
    } else {
        (head, anchor)
    })
}

/// The byte range selected inside each run the selection covers, as indices
/// into `runs`, in document order. Runs with nothing of them selected are
/// left out, so an empty selection yields nothing at all.
pub(crate) fn selected_ranges(
    runs: &[Run<'_>],
    anchor: ReadingPos,
    head: ReadingPos,
) -> Vec<(usize, Range<usize>)> {
    let Some((start, end)) = ordered(runs, anchor, head) else {
        return Vec::new();
    };
    let (first, last) = match (run_index(runs, start), run_index(runs, end)) {
        (Some(a), Some(b)) => (a, b),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (at, run) in runs.iter().enumerate().take(last + 1).skip(first) {
        let text = run.text;
        let from = if at == first {
            floor_boundary(text, start.offset)
        } else {
            0
        };
        let to = if at == last {
            floor_boundary(text, end.offset)
        } else {
            text.len()
        };
        if from < to {
            out.push((at, from..to));
        }
    }
    out
}

/// The plain text a selection yields: the selected part of each run in
/// document order, joined by the separation the reader sees — a newline
/// between the lines of the document, a tab between the cells of one table
/// row. Obsidian's reading view is DOM, so this is what a copy out of the
/// browser gives, without the markers the source carries.
pub(crate) fn selected_text(runs: &[Run<'_>], anchor: ReadingPos, head: ReadingPos) -> String {
    let mut out = String::new();
    for (n, (at, range)) in selected_ranges(runs, anchor, head).into_iter().enumerate() {
        if n > 0 {
            out.push_str(runs[at].before);
        }
        // A picture's placeholder is not text: a browser copies nothing
        // for an `<img>` either.
        out.extend(
            runs[at].text[range]
                .chars()
                .filter(|c| *c != super::model::IMAGE_PLACEHOLDER),
        );
    }
    out
}

/// The end of the note's last run of text, where Mod+Shift+End takes a
/// selection. `None` when the note has no selectable text at all.
pub(crate) fn note_end(runs: &[Run<'_>]) -> Option<ReadingPos> {
    runs.last().map(|last| ReadingPos {
        block: last.block,
        rich: last.rich,
        offset: last.text.len(),
    })
}

/// The word around `offset`, the range a double-click takes: a run of
/// alphanumerics, underscores and apostrophes, or the run of whitespace or
/// punctuation that is there instead, so a press always takes something.
pub(crate) fn word_at(text: &str, offset: usize) -> Range<usize> {
    let at = floor_boundary(text, offset);
    if text.is_empty() {
        return 0..0;
    }
    let wordish = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    // A press at the very end of the text takes the word before it.
    let probe = if at == text.len() {
        text[..at].chars().next_back()
    } else {
        text[at..].chars().next()
    };
    let word = probe.is_some_and(wordish);
    let like = |c: char| wordish(c) == word;
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| like(*c))
        .map(|(i, _)| i)
        .last()
        .unwrap_or(at);
    let end = text[at..]
        .char_indices()
        .take_while(|(_, c)| like(*c))
        .map(|(i, c)| at + i + c.len_utf8())
        .last()
        .unwrap_or(at);
    start..end
}

/// The start of the grapheme cluster at or below `at`, so an offset that
/// came from a hit test against a shaped string can never slice a run
/// apart, nor a selection end split an accent from its letter or an emoji.
fn floor_boundary(text: &str, at: usize) -> usize {
    scoria_text::floor_grapheme_boundary(text, at)
}

/// One end of a selection, for the control socket's state dump.
fn describe_pos(pos: ReadingPos) -> Value {
    json!({"block": pos.block, "rich": pos.rich, "offset": pos.offset})
}

/// What the reader did over a run of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectGesture {
    /// Left button down: the anchor and the head go here.
    Press,
    /// Left button down with Shift held: the head goes here.
    Extend,
    /// Moved with the left button down: the head follows.
    Drag,
    /// Double-click: the word under the pointer.
    Word,
    /// Triple-click: the whole run, which is Obsidian's paragraph.
    Line,
}

/// Told which run a gesture landed on and the byte offset in it.
pub type SelectHandler = Rc<dyn Fn(SelectGesture, usize, usize, &mut Window, &mut App)>;

/// Lets the text the renderer draws be selected. Only the reading view sets
/// one; Live Preview's widgets sit behind the editor's own selection, so
/// they pass none and the runs take no mouse of their own.
pub(crate) struct SelectHost {
    /// The selected byte range of each [`RichText`], by id, painted as a
    /// wash behind the text.
    pub ranges: Rc<HashMap<usize, Range<usize>>>,
    pub color: Hsla,
    pub on_select: SelectHandler,
    /// Where each run is painted, written as it is.
    pub painted: Rc<RefCell<Painted>>,
}

/// A run of text on screen, or one piece of a paragraph that flows around
/// pictures ([`flow_pieces`]).
struct PaintedPiece {
    /// The piece's own offsets in its run.
    range: Range<usize>,
    layout: TextHit,
    remap: Option<Rc<Remap>>,
    bounds: Bounds<Pixels>,
}

/// The runs the last frame painted, by [`RichText::id`]: what the keys that
/// go by the lines on screen measure.
#[derive(Default)]
pub(crate) struct Painted(HashMap<usize, Vec<PaintedPiece>>);

impl Geometry for Painted {
    fn area(&self, rich: usize) -> Option<Area> {
        let pieces = self.0.get(&rich)?;
        let all = pieces.iter().map(|p| p.bounds).reduce(|a, b| a.union(&b))?;
        Some(Area {
            left: all.left().into(),
            top: all.top().into(),
            right: all.right().into(),
            bottom: all.bottom().into(),
        })
    }

    fn spot(&self, rich: usize, offset: usize) -> Option<Spot> {
        let pieces = self.0.get(&rich)?;
        let piece = pieces
            .iter()
            .find(|p| offset <= p.range.end)
            .or(pieces.last())?;
        let shaped = piece.remap.as_ref().map_or(offset, |r| r.to_shaped(offset));
        let at = piece.layout.position_for_index(shaped)?;
        Some(Spot {
            x: at.x.into(),
            top: at.y.into(),
            height: piece.layout.line_height().into(),
        })
    }

    fn offset_at(&self, rich: usize, x: f32, y: f32) -> Option<usize> {
        let away = |low: Pixels, high: Pixels, at: f32| {
            (f32::from(low) - at).max(at - f32::from(high)).max(0.)
        };
        // Words set side by side: the ones on the point's line, then the
        // nearest of those.
        let piece = self.0.get(&rich)?.iter().min_by(|a, b| {
            let key = |p: &PaintedPiece| {
                (
                    away(p.bounds.top(), p.bounds.bottom(), y),
                    away(p.bounds.left(), p.bounds.right(), x),
                )
            };
            key(a)
                .partial_cmp(&key(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        let shaped = piece.layout.caret_at(gpui::point(px(x), px(y)));
        Some(
            piece
                .remap
                .as_ref()
                .map_or(shaped, |r| r.to_model(shaped))
                .clamp(piece.range.start, piece.range.end),
        )
    }
}

/// What a key that extends the selection waits for: text it goes to that is
/// not on screen yet. Tried again after each frame that brings more of the
/// note in, a few times at most.
#[derive(Debug, Clone, Copy)]
struct Awaited {
    what: Await,
    tries: u8,
}

#[derive(Debug, Clone, Copy)]
enum Await {
    /// The first line of the run going down, or the last going up.
    Line { rich: usize, down: bool, goal: f32 },
    /// The place at this point of the window, a page away.
    Page { x: f32, y: f32 },
    /// The head itself, to bring its line into view.
    Head,
}

/// Where a paragraph's own bytes landed in the string laid out for it, when
/// formulas and scripted runs stand there as placeholders: each edit is a
/// range of the paragraph's text and the length of what replaced it.
///
/// `base` is where the laid-out string starts in the paragraph, when it is
/// one piece of a paragraph that flows around pictures ([`flow_pieces`]):
/// the edits are the piece's own, and an offset before the piece is its
/// start.
#[derive(Debug, Clone, Default)]
pub(crate) struct Remap {
    edits: Vec<(Range<usize>, usize)>,
    base: usize,
}

impl Remap {
    /// A paragraph offset in the laid-out string; one inside a replaced
    /// range is that placeholder's start.
    pub(crate) fn to_shaped(&self, offset: usize) -> usize {
        let offset = offset.saturating_sub(self.base);
        let mut shift = 0isize;
        for (range, len) in &self.edits {
            if offset <= range.start {
                break;
            }
            if offset < range.end {
                return (range.start as isize + shift) as usize;
            }
            shift += *len as isize - range.len() as isize;
        }
        (offset as isize + shift) as usize
    }

    /// A laid-out offset back in the paragraph's text; one inside a
    /// placeholder is the nearer end of what it stands for.
    pub(crate) fn to_model(&self, shaped: usize) -> usize {
        let mut shift = 0isize;
        for (range, len) in &self.edits {
            let start = (range.start as isize + shift) as usize;
            if shaped <= start {
                break;
            }
            if shaped < start + len {
                return self.base
                    + if (shaped - start) * 2 < *len {
                        range.start
                    } else {
                        range.end
                    };
            }
            shift += *len as isize - range.len() as isize;
        }
        self.base + (shaped as isize - shift).max(0) as usize
    }
}

/// One piece of a paragraph that flows around pictures: a word with the
/// spaces after it, a picture, or a line break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FlowPiece {
    Text(Range<usize>),
    /// Index into [`RichText::images`].
    Image(usize),
    Break,
}

/// The pieces a paragraph with pictures flows as: every picture on its
/// own, every `\n` a break, and the text between cut after each run of
/// spaces, so a line can wrap at any word as a browser's would. A formula
/// or a scripted run is never cut, whatever spaces it holds.
pub(crate) fn flow_pieces(text: &RichText) -> Vec<FlowPiece> {
    let s = text.text.as_str();
    let atomic: Vec<Range<usize>> = text
        .runs
        .iter()
        .filter(|(_, st)| st.math || st.script().is_some())
        .map(|(r, _)| r.clone())
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev_space = false;
    let flush = |out: &mut Vec<FlowPiece>, from: usize, to: usize| {
        if from < to {
            out.push(FlowPiece::Text(from..to));
        }
    };
    for (at, ch) in s.char_indices() {
        let image = text.images.iter().position(|(r, _)| r.start == at);
        if let Some(ix) = image {
            flush(&mut out, start, at);
            out.push(FlowPiece::Image(ix));
            start = at + ch.len_utf8();
            prev_space = false;
            continue;
        }
        if text.images.iter().any(|(r, _)| r.contains(&at)) {
            continue;
        }
        if ch == '\n' {
            flush(&mut out, start, at);
            out.push(FlowPiece::Break);
            start = at + 1;
            prev_space = false;
            continue;
        }
        let space = ch == ' ' || ch == '\t';
        // A word starts after a run of spaces: the piece before it ends.
        if prev_space && !space && !atomic.iter().any(|r| r.start < at && at < r.end) {
            flush(&mut out, start, at);
            start = at;
        }
        prev_space = space;
    }
    flush(&mut out, start, s.len());
    out
}

/// `text`'s bytes `range` as a text of their own, for one piece of a
/// flowing paragraph: the same id, so a selection over the piece is the
/// paragraph's; the runs cut to the piece; and every link kept at its own
/// index, empty where it does not reach the piece, so a click or a hover
/// names the paragraph's link.
pub(crate) fn rich_slice(text: &RichText, range: Range<usize>) -> RichText {
    let clip = |r: &Range<usize>| -> Range<usize> {
        let a = r.start.clamp(range.start, range.end) - range.start;
        let b = r.end.clamp(range.start, range.end) - range.start;
        a..b.max(a)
    };
    RichText {
        id: text.id,
        text: text.text[range.clone()].to_string(),
        runs: text
            .runs
            .iter()
            .map(|(r, s)| (clip(r), *s))
            .filter(|(r, _)| !r.is_empty())
            .collect(),
        links: text
            .links
            .iter()
            .map(|(r, l)| (clip(r), l.clone()))
            .collect(),
        images: Vec::new(),
    }
}

/// The byte offset a point fell on in a laid-out run: the exact one when
/// the point is inside the text, and the nearest otherwise — past the end
/// of a wrapped line, or in the gap a short last line leaves.
fn index_at(layout: &gpui::TextLayout, position: gpui::Point<Pixels>) -> usize {
    match layout.index_for_position(position) {
        Ok(at) | Err(at) => at,
    }
}

/// A laid-out run of text as the selection and the link hover hit-test
/// it: gpui's layout for a left-to-right run, Scoria's rows for one that
/// runs right to left (`crate::rtl`).
#[derive(Clone)]
enum TextHit {
    Ltr(TextLayout),
    Rtl(crate::rtl::RtlLayout),
}

impl From<TextLayout> for TextHit {
    fn from(layout: TextLayout) -> TextHit {
        TextHit::Ltr(layout)
    }
}

impl From<&TextLayout> for TextHit {
    fn from(layout: &TextLayout) -> TextHit {
        TextHit::Ltr(layout.clone())
    }
}

impl TextHit {
    /// The byte a press or a drag at `position` selects from.
    fn caret_at(&self, position: gpui::Point<Pixels>) -> usize {
        match self {
            TextHit::Ltr(layout) => index_at(layout, position),
            TextHit::Rtl(layout) => layout.caret_at(position),
        }
    }

    /// The byte of the text under `position`, `None` beside it.
    fn glyph_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        match self {
            TextHit::Ltr(layout) => layout.index_for_position(position).ok(),
            TextHit::Rtl(layout) => layout.glyph_at(position),
        }
    }

    fn position_for_index(&self, index: usize) -> Option<gpui::Point<Pixels>> {
        match self {
            TextHit::Ltr(layout) => layout.position_for_index(index),
            TextHit::Rtl(layout) => layout.position_for_index(index),
        }
    }

    /// The box of the text itself, `len` bytes long, once it is painted in
    /// an element at `bounds`, whose padding is not part of it.
    fn text_bounds(&self, bounds: Bounds<Pixels>, len: usize) -> Bounds<Pixels> {
        if let TextHit::Ltr(layout) = self {
            return layout.bounds();
        }
        let ends = self.position_for_index(0).zip(self.position_for_index(len));
        ends.map_or(bounds, |(first, last)| {
            Bounds::from_corners(
                gpui::point(bounds.left(), first.y),
                gpui::point(bounds.right(), last.y + self.line_height()),
            )
        })
    }

    fn line_height(&self) -> Pixels {
        match self {
            TextHit::Ltr(layout) => layout.line_height(),
            TextHit::Rtl(layout) => layout.line_height(),
        }
    }
}

/// The wash behind selected text: the accent at the alpha the editor's own
/// selection uses, so the two views look alike.
pub(crate) fn selection_color(theme: &Theme) -> Hsla {
    let mut color = theme.tokens.interactive_accent;
    color.a = if theme.dark { 0.35 } else { 0.25 };
    color
}

/// Merges a selection's wash into a text's style runs: the pieces the
/// selection covers gain its background, and any run it starts or ends
/// inside is split, so the list stays sorted and non-overlapping the way
/// `StyledText::with_highlights` needs it.
/// Whether the first paragraph among `blocks` runs right to left, by its
/// first strong character: what a `dir="auto"` container goes by.
fn blocks_rtl(blocks: &[RBlock]) -> bool {
    blocks.iter().find_map(|b| match b {
        RBlock::Paragraph(segments) => segments.iter().find_map(|s| match s {
            Segment::Text(t) => scoria_text::bidi::strong_direction(&t.text),
            _ => None,
        }),
        _ => None,
    }) == Some(scoria_text::bidi::Direction::Rtl)
}

pub(crate) fn with_selection(
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    text: &str,
    selection: Range<usize>,
    color: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let len = text.len();
    // The offsets came from a hit test, and over a paragraph with inline
    // formulas the string laid out is not the run's own, so both ends are
    // walked back to a boundary the string can be cut on.
    let selection = floor_boundary(text, selection.start)..floor_boundary(text, selection.end);
    if selection.is_empty() {
        return highlights;
    }
    let mut cuts: Vec<usize> = vec![0, len, selection.start, selection.end];
    for (range, _) in &highlights {
        cuts.push(range.start.min(len));
        cuts.push(range.end.min(len));
    }
    cuts.retain(|at| *at <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::with_capacity(cuts.len());
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let base = highlights
            .iter()
            .find(|(range, _)| range.start <= from && to <= range.end)
            .map(|(_, style)| *style);
        let inside = selection.start <= from && to <= selection.end;
        let Some(mut style) = base.or(if inside {
            Some(HighlightStyle::default())
        } else {
            None
        }) else {
            continue;
        };
        if inside {
            style.background_color = Some(color);
        }
        out.push((from..to, style));
    }
    out
}

/// Something the reader did to a property row. Every surface that draws the
/// block -- Live Preview, the File properties pane, the reading view -- hands
/// these to the editor holding the note, which turns each into the same
/// document edit.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyAction {
    /// A click on a row of the open field's suggestion list: the row is
    /// taken as Enter takes the selected one.
    PickSuggestion {
        index: usize,
    },
    /// The pointer moved onto a row of that list, which selects it.
    PointSuggestion {
        index: usize,
    },
    /// The wheel turned over that list, by so many pixels (down is
    /// negative): the list scrolls, and nothing under it does.
    ScrollSuggestions {
        dy: f32,
    },
    /// Start typing in a row's key or value.
    Edit {
        target: Target,
        part: Part,
    },
    /// Start typing in one item of a list-shaped value. `index` past the
    /// last item is the empty input Obsidian keeps after the pills, where
    /// a new item is written.
    EditItem {
        key: String,
        index: usize,
    },
    /// A pill's own remove control: drop that item and leave the rest.
    RemoveItem {
        key: String,
        index: usize,
    },
    /// Flip a checkbox row.
    Toggle {
        key: String,
    },
    Remove {
        key: String,
    },
    Retype {
        key: String,
        ty: PropertyType,
    },
    /// Open an unnamed row at the end of the block.
    AddRow,
    /// Show the menu of a row's type icon.
    OpenTypeMenu {
        key: String,
    },
    /// Open or close that menu's "Property type" submenu.
    OpenTypeSubmenu,
    /// "Automatic": drop the key's assigned type.
    Automatic {
        key: String,
    },
    /// The menu's clipboard rows. Paste takes no key: the property goes
    /// to the end of the block whichever row's menu it was picked from.
    Copy {
        key: String,
    },
    Cut {
        key: String,
    },
    Paste,
}

/// Lets the properties block be edited: the open field and a sink for what
/// the reader does. Live Preview, the File properties pane and the reading
/// view each pass one the editor holding the note builds. `None` draws the
/// rows read-only, but for the pills' remove control when
/// [`ReadingHost::on_remove_item`] takes it.
pub(crate) struct PropertiesHost {
    /// The field being typed into, when it belongs to this block.
    pub field: Option<Field>,
    /// The suggestion list under that field: the vault's property names
    /// for a name, its values for a text, list or tags value.
    pub suggest: Option<crate::suggest::PropertyList>,
    /// The pill a Backspace selected, by item index in `field`'s row: the
    /// first of the two presses that remove it moves focus there, and the
    /// pill is drawn focused until the second press takes it.
    pub selected_pill: Option<usize>,
    /// `propertiesInDocument`: `Hidden` draws nothing at all.
    pub mode: PropertiesInDocument,
    /// What the vault's notes make of a key, for the type a row with no
    /// value is drawn as ([`crate::properties::drawn_type`]).
    pub vault_types: Option<crate::properties::VaultTypes>,
    /// The key whose menu is open, if any.
    pub menu: Option<String>,
    /// Whether that menu's "Property type" submenu is open.
    pub menu_types: bool,
    /// Whether `types.json` assigns that key a type. Unassigned, the
    /// submenu checks "Automatic" and names the type the value gave.
    pub menu_assigned: bool,
    /// Whether the foldable "Properties" heading is drawn. The File
    /// properties pane draws the rows without it, and never folds.
    pub heading: bool,
    /// Whether the rows take clicks: a value or key opens a field, the
    /// glyph opens the type menu, the `×` removes the row, a pill opens
    /// itself, and "Add property" is drawn. Off, the host only draws its
    /// field among read-only rows.
    pub edits_rows: bool,
    pub on_action: PropertyHandler,
}

/// What a property row's affordances do when clicked.
pub type PropertyHandler = Rc<dyn Fn(PropertyAction, &mut Window, &mut App)>;

/// Something the reader did to a table cell. The reading view raises none
/// of these; Live Preview turns each into a document edit.
#[derive(Debug, Clone, PartialEq)]
pub enum TableAction {
    /// Start typing in the cell standing for these bytes. `cell` says which
    /// it is: where its table's first cell starts, its row and its column.
    Edit {
        span: Range<usize>,
        cell: Option<(usize, usize, usize)>,
    },
    /// A press on a row or column handle: that line is selected. `table`
    /// names the table by where its first cell starts.
    Select {
        table: usize,
        axis: TableAxis,
        index: usize,
    },
    /// A handle's line is held over `index`: it would land before it, or
    /// after it when `after` is set.
    DragOver {
        table: usize,
        axis: TableAxis,
        from: usize,
        index: usize,
        after: bool,
    },
    /// A click on the "+" bar under the table (`Row`) or to its right
    /// (`Col`): an empty line is appended there.
    Append { table: usize, axis: TableAxis },
    /// A left press on a link in a cell: the press is the link's, which is
    /// followed when it is let go, and the cell is not opened. Whatever
    /// field is open is left as on any click away from it (Obsidian 1.15.1,
    /// `link-places.mjs` `p02`, `table-menu.mjs` `t05`, `t08`), in a
    /// callout's table as in the note's own (`table-callout-leftovers.mjs`
    /// `l01`).
    LinkPress,
    /// A middle press on a link in a cell: it opens in a new tab.
    LinkInNewTab(LinkTarget),
    /// A right press landed in this cell, at `position`: the menu it raises
    /// carries the table's rows. `cell` is where the table's first cell
    /// starts, the row and the column.
    Menu {
        cell: (usize, usize, usize),
        position: Point<Pixels>,
    },
}

/// Whether a handle moves a row or a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAxis {
    Row,
    Col,
}

/// The line a table handle has in hand, carried by gpui's drag. Where it
/// would land is the document's to keep (the editor sees the release, which
/// can be anywhere in the window), so this only says what is held.
#[derive(Clone)]
pub struct TableLineDrag {
    pub table: usize,
    pub axis: TableAxis,
    pub from: usize,
}

/// What a dragged handle shows under the pointer. Obsidian draws no ghost
/// (the line itself is outlined and the gap marked), so this is nothing.
pub struct TableGhost;

impl Render for TableGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(0.))
    }
}

/// The row or column a handle press selected, drawn outlined and tinted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSelect {
    pub table: usize,
    pub axis: TableAxis,
    pub index: usize,
}

/// A handle's line being dragged and the gap it is held over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableDragView {
    pub table: usize,
    pub axis: TableAxis,
    pub from: usize,
    pub target: Option<(usize, bool)>,
}

/// What a table cell does when clicked.
pub type TableHandler = Rc<dyn Fn(TableAction, &mut Window, &mut App)>;

/// The table cell being typed into: the bytes it stands for and the text in
/// hand.
#[derive(Clone)]
pub(crate) struct OpenCell {
    pub span: Range<usize>,
    /// Which cell of the note it is; `None` in a callout's table.
    pub place: Option<NoteCell>,
    pub field: Field,
}

/// A cell of a table of the note, told by what typing in it does not move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteCell {
    /// The bytes of the table's header line, in which its first cell starts.
    pub header: Range<usize>,
    /// The row, the header being 0, and the column.
    pub row: usize,
    pub col: usize,
}

impl NoteCell {
    /// Whether a widget whose first cell starts at `first` draws this
    /// cell's table. The widget can be a key older than the text: the
    /// header's padding may have changed, not the line it is on.
    pub fn is_table_of(&self, first: usize) -> bool {
        self.header.start <= first && first <= self.header.end
    }
}

impl OpenCell {
    /// The row and column of the cell in the table drawn with `spans`, when
    /// it is in that table. By its place, not its bytes: a key moves the
    /// cells of the whole table, and until the note is parsed again the
    /// widget has them where they were.
    fn position(&self, spans: &[Vec<Range<usize>>]) -> Option<(usize, usize)> {
        let Some(place) = self.place.as_ref() else {
            return spans.iter().enumerate().find_map(|(row, cells)| {
                let ix = cells.iter().position(|s| *s == self.span)?;
                Some((row, ix))
            });
        };
        let first = spans.first()?.first()?.start;
        place.is_table_of(first).then_some((place.row, place.col))
    }
}

/// Lets a table's cells be edited. The reading view passes `None` and draws
/// the cells read-only; Live Preview passes the open cell and a sink for
/// what the reader does.
pub(crate) struct TableHost {
    /// The cell being typed into.
    pub cell: Option<OpenCell>,
    /// The row or column a handle press selected, and the drag in progress.
    pub select: Option<TableSelect>,
    pub drag: Option<TableDragView>,
    /// Filled as a table is laid out: the window bounds of its rows, the
    /// header first. The editor reads it after each table of its own, to
    /// know where in the table's height a caret is.
    pub rows: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    pub on_action: TableHandler,
}

/// What a rendered link does when clicked.
pub type LinkHandler = Rc<dyn Fn(LinkTarget, &mut Window, &mut App)>;
/// What a rendered link does when right-clicked, at the click's position.
pub type MenuHandler = Rc<dyn Fn(LinkTarget, Option<String>, Point<Pixels>, &mut Window, &mut App)>;
/// Told that a left or a middle press at a point landed on a rendered
/// link, ahead of whatever else takes the press.
pub type PressHandler = Rc<dyn Fn(LinkTarget, MouseButton, Point<Pixels>, &mut Window, &mut App)>;
/// The pointer resting on a rendered link, for page preview: the link, the
/// first glyph's line box in window coordinates (Obsidian anchors the
/// popover to the hovered element's left edge and its bottom), and the
/// modifiers held when the pointer arrived.
#[derive(Clone, Debug)]
pub struct LinkHover {
    pub target: LinkTarget,
    pub anchor: Bounds<Pixels>,
    pub modifiers: gpui::Modifiers,
}
/// Told when the pointer comes onto a rendered link (`Some`) or leaves the
/// one it was on (`None`).
pub type HoverHandler = Rc<dyn Fn(Option<LinkHover>, &mut Window, &mut App)>;
/// A host's hover reporting: the handler, and which link of which text the
/// pointer is on now — `(RichText::id, link index)` — so each text reports
/// only a change, and only the text that reported a link reports leaving it.
#[derive(Clone)]
pub(crate) struct HoverHost {
    pub on_hover: HoverHandler,
    pub current: Rc<std::cell::Cell<Option<(usize, usize)>>>,
}
/// What a host draws under a note, at the content width it is given (the
/// readable line, or the view less its padding): the backlinks block of
/// `backlink:toggle-backlinks-in-document`, which Obsidian puts in the
/// editor's `.cm-sizer` and the reading view's `.mod-footer`. `None` draws
/// nothing. Built while the view is laid out, so it reads the host as it is
/// that frame.
pub type FooterBuilder = Rc<dyn Fn(f32, &mut Window, &mut App) -> Option<AnyElement>>;
/// What a foldable callout's title does when clicked, by title id.
pub type ToggleHandler = Rc<dyn Fn(usize, &mut App)>;
/// What a task checkbox does when clicked.
pub type TaskHandler = Rc<dyn Fn(TaskMarker, &mut App)>;
/// Told which code block's copy button was pressed, so its check can show.
pub type CopyHandler = Rc<dyn Fn(usize, &mut App)>;

/// The settings and affordances only the reading view has. Live Preview
/// passes `None` and keeps the click handling it already does on the
/// source line behind a widget.
pub(crate) struct ReadingHost {
    /// `propertiesInDocument`: `Hidden` draws no properties block.
    pub properties: PropertiesInDocument,
    /// The code block whose copy button is showing its check.
    pub copied: Option<usize>,
    pub on_copy: CopyHandler,
    pub on_task: TaskHandler,
    /// A pill's remove control where the block has no [`PropertiesHost`]
    /// (the reading view before its editor holds the note it shows), handed
    /// [`PropertyAction::RemoveItem`] and nothing else. With a host the
    /// pill's control goes to the host like every other affordance. `None`
    /// draws no control at all, for a host with no way to write the note
    /// (a canvas card).
    pub on_remove_item: Option<PropertyHandler>,
    /// What a right click on a rendered link raises. The reading view
    /// passes the file menu; a host with no menu of its own passes `None`
    /// and a right click on its text does nothing, which is what Obsidian's
    /// reading view does everywhere but on a link.
    pub on_menu: Option<MenuHandler>,
    /// Page preview's hover. `None` reports nothing, for a host whose
    /// links preview nothing (a canvas card, the popover itself).
    pub hover: Option<HoverHost>,
}

pub enum ReadingEvent {
    OpenLink(LinkTarget),
    /// A Ctrl+click on a link: it opens in a new tab.
    OpenLinkInNewTab(LinkTarget),
    /// A right click on a rendered link: the file menu, at the click.
    /// Obsidian's reading view raises this and nothing else — a right click
    /// on plain text, and on a drag-made selection, raised no menu at all
    /// ([[Specification#Observed editor context menu and view header actions, Obsidian 1.14.5 (installer build 1.13.7)]]).
    ContextMenu {
        target: LinkTarget,
        /// The link's words as drawn, which its Copy row copies; `None` on
        /// a property's link, whose menu has no such row.
        text: Option<String>,
        position: Point<Pixels>,
    },
    /// The pointer came onto a rendered link, or left it (`None`).
    Hover(Option<LinkHover>),
    /// The inline title was left with another name in it, by Enter or by
    /// losing the keyboard: the workspace renames the file, as it does for
    /// the editor's title.
    RenameTo(TitleRename),
    /// Something to say the way Obsidian says it in a notice.
    Notice(SharedString),
}

/// A reader clicked a task checkbox. The reading view does not write the
/// note itself: the workspace turns this into the same edit Live Preview
/// makes when the same box is clicked there.
pub struct TaskToggled {
    /// The note the reading view was showing, so an event that outlived
    /// its note writes nothing.
    pub path: String,
    /// Where the three bytes `[`, status, `]` are in it.
    pub marker: TaskMarker,
}

/// A reader clicked the remove control of a list property's pill. As with
/// [`TaskToggled`], the reading view writes nothing itself: the workspace
/// makes the edit the same pill makes in Live Preview.
pub struct PropertyItemRemoved {
    /// The note the reading view was showing, so an event that outlived
    /// its note writes nothing.
    pub path: String,
    /// The property the pill belongs to.
    pub key: String,
    /// The pill's index among the list's items.
    pub index: usize,
}

pub struct ReadingView {
    focus_handle: FocusHandle,
    pub path: Option<String>,
    model: Arc<Model>,
    /// The note was opened into the leaf and this view has not drawn it
    /// since: its first render asks again for its remote images that failed
    /// to load, as Obsidian's reading view does on its first render of a
    /// note it opened (and not on a tab switch or a second switch to
    /// reading). Kept until a render, not a build: a fold restore or a
    /// state dump builds the model of a view nobody sees.
    remote_opened: bool,
    list: ListState,
    /// What the host draws under the last block, as the list's one item
    /// past the blocks (see [`FooterBuilder`]).
    footer: Option<FooterBuilder>,
    /// Callouts whose fold state the reader flipped, by title id.
    toggled: HashSet<usize>,
    /// The note's heading and list folds, by key — the same keys the
    /// editor keeps, handed across on a mode switch. Only the heading ones
    /// collapse anything here; the list ones ride along so a switch to the
    /// editor and back loses nothing.
    folds: Vec<FoldKey>,
    /// `foldHeading`: with it off the indicator is not drawn.
    fold_headings: bool,
    /// `showIndentGuide` and `rightToLeft`, for the renderer.
    chrome: crate::gutter::Chrome,
    /// Per top-level block: inside a collapsed heading's section.
    hidden: Vec<bool>,
    readable_line_length: bool,
    /// `showInlineTitle`: the note's name at h1 size above its first block.
    show_inline_title: bool,
    /// What the header item was last measured for: the title, the base
    /// font size, the readable line length and whether the title is a field,
    /// which does not wrap (see `render`).
    header_key: Option<(Option<String>, u32, bool, bool)>,
    properties_in_document: PropertiesInDocument,
    /// The vault's `types.json`, for the type each property row shows.
    property_types: PropertyTypes,
    /// The code block whose copy button is showing its check, and the
    /// timer that takes it away again.
    copied: Option<usize>,
    flash: Option<Task<()>>,
    /// Width of the view as last painted; tables lay their columns out for it.
    width: Pixels,
    /// The reader's text selection: where the drag started and where it is
    /// now, each a block, a run and a byte offset. Dropped when the note
    /// changes.
    selection: Option<(ReadingPos, ReadingPos)>,
    /// Whether a press landed on text and the button has not come up yet,
    /// so a move extends the selection.
    dragging: bool,
    /// The link page preview last heard the pointer come onto, shared
    /// with every text of the view (see [`HoverHost`]).
    hover_current: Rc<std::cell::Cell<Option<(usize, usize)>>>,
    /// The selected byte range of each run, by [`RichText::id`]: derived
    /// from `selection` whenever it changes, because the painted blocks ask
    /// for it on every frame.
    selected: Rc<HashMap<usize, Range<usize>>>,
    /// The selection's head as the keys that move it left it: which line of
    /// a wrap it is on and the column Up and Down keep to. The place itself
    /// is `selection`'s, and one that differs is another selection's.
    head: Option<Head>,
    /// The word or paragraph a double or triple click took, until the next
    /// plain click or key.
    grain: Option<Grain>,
    /// Where the runs of the last frame are.
    painted: Rc<RefCell<Painted>>,
    awaited: Option<Awaited>,
    /// The inline title while it is being edited, painted and edited by the
    /// module the editor's own title is.
    title_edit: Option<inline_field::Editing>,
    /// Hears the view lose the keyboard while the title is open.
    title_blur: Option<Subscription>,
    title_layout: Rc<RefCell<Option<inline_field::Layout>>>,
    /// The box the title was last painted in; none while it is scrolled off.
    title_hit: Rc<Cell<Option<Bounds<Pixels>>>>,
    title_blink: crate::caret::CaretBlink,
    /// The live views behind the note's embedded bases, shared with the
    /// workspace that made them; `None` until it hands them over.
    embed_views: Option<crate::bases::embed::EmbedViews>,
    /// This view's own entity id, which is what names it as a host of
    /// those views.
    id: gpui::EntityId,
    /// A note handed over while an editing mode is showing: its text and
    /// vault, built into a model only when something reads it -- the first
    /// render in reading view, a fold sync, the control socket. An editing
    /// session does not pay for a view it is not showing.
    pending: Option<(String, String, Arc<crate::workspace::VaultState>)>,
    /// The note the current `model` was built from, which is what a reload
    /// of the same note compares against to keep the reader's place.
    built_path: Option<String>,
    /// The editor behind this view, which holds the note it shows: the
    /// properties block is edited through it -- its field, keys, menu and
    /// writer ([`Editor::reading_properties_host`]) -- and draws the field
    /// while the editor says it is the reading view's. `None` (a view with
    /// no editor, such as a stacked tab's) draws the block read-only.
    property_editor: Option<Entity<Editor>>,
    /// Redraws the view as the editor's field changes, and writes the field
    /// when the view loses the keyboard.
    property_subscriptions: Vec<Subscription>,
    /// Whether the editor's field or menu was this view's at its last
    /// change, so the view redraws when one leaves as well as when it
    /// comes, and not on every keystroke typed in Live Preview.
    property_shown: bool,
}

impl EventEmitter<ReadingEvent> for ReadingView {}
impl EventEmitter<TaskToggled> for ReadingView {}
impl EventEmitter<PropertyItemRemoved> for ReadingView {}

impl Focusable for ReadingView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// A fenced block's body as one styled run per token.
///
/// `scoria-highlight` is a port of Prism, which is what Obsidian highlights
/// a rendered block with, and it answers flat runs in painting order — a
/// nested token after the one that holds it — so applying them in sequence
/// leaves the innermost showing, as the cascade does over nested spans. A
/// language with no grammar ported answers no runs and the block is plain,
/// which is what Obsidian does for a fence Prism has no grammar for.
fn code_text(text: &str, language: Option<&str>, theme: &Theme) -> AnyElement {
    let runs = highlight(text, language);
    if runs.is_empty() {
        return SharedString::from(text.to_string()).into_any_element();
    }
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = runs
        .into_iter()
        .map(|run| {
            (
                run.start..run.end,
                HighlightStyle {
                    color: Some(code_colour(run.style.paint, theme)),
                    font_weight: run.style.bold.then_some(FontWeight::BOLD),
                    font_style: run.style.italic.then_some(FontStyle::Italic),
                    ..Default::default()
                },
            )
        })
        .collect();
    StyledText::new(SharedString::from(text.to_string()))
        .with_highlights(highlights)
        .into_any_element()
}

/// The registry token a highlighted run is painted from.
fn code_colour(paint: Paint, theme: &Theme) -> Hsla {
    let t = &theme.tokens;
    match paint {
        Paint::Normal => t.code_normal,
        Paint::Comment => t.code_comment,
        Paint::Keyword => t.code_keyword,
        Paint::String => t.code_string,
        Paint::Function => t.code_function,
        Paint::Value => t.code_value,
        Paint::Operator => t.code_operator,
        Paint::Punctuation => t.code_punctuation,
        Paint::Property => t.code_property,
        Paint::Tag => t.code_tag,
        Paint::Important => t.code_important,
    }
}

impl ReadingView {
    pub fn new(cx: &mut Context<Self>) -> ReadingView {
        ReadingView {
            focus_handle: cx.focus_handle(),
            path: None,
            model: Arc::new(Model::default()),
            remote_opened: false,
            list: ListState::new(HEAD, ListAlignment::Top, px(1200.)),
            footer: None,
            toggled: HashSet::new(),
            folds: Vec::new(),
            fold_headings: true,
            chrome: crate::gutter::Chrome::default(),
            hidden: Vec::new(),
            readable_line_length: true,
            show_inline_title: true,
            header_key: None,
            properties_in_document: PropertiesInDocument::default(),
            property_types: PropertyTypes::default(),
            copied: None,
            flash: None,
            width: px(900.),
            selection: None,
            dragging: false,
            hover_current: Rc::default(),
            selected: Rc::new(HashMap::new()),
            head: None,
            grain: None,
            painted: Rc::default(),
            awaited: None,
            title_edit: None,
            title_blur: None,
            title_layout: Rc::default(),
            title_hit: Rc::default(),
            title_blink: crate::caret::CaretBlink::default(),
            embed_views: None,
            id: cx.entity_id(),
            pending: None,
            built_path: None,
            property_editor: None,
            property_subscriptions: Vec::new(),
            property_shown: false,
        }
    }

    /// Pairs the view with the editor behind it, through which its
    /// properties block is edited. Called once, when the workspace makes
    /// the two; a second call with the same editor does nothing.
    pub fn attach_property_editor(
        &mut self,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .property_editor
            .as_ref()
            .is_some_and(|e| e.entity_id() == editor.entity_id())
        {
            return;
        }
        self.property_subscriptions = vec![
            cx.observe(&editor, |this, editor, cx| {
                let shown = editor.read(cx).property_surface() == PropertySurface::Reading;
                if shown || this.property_shown {
                    cx.notify();
                }
                this.property_shown = shown;
            }),
            cx.on_focus_out(&self.focus_handle, window, |this, _, window, cx| {
                this.leave_property_field(window, cx)
            }),
        ];
        self.property_editor = Some(editor);
    }

    /// A field the editor has just opened in this view's block from a
    /// command -- `markdown:add-alias` (Obsidian 1.15.0 puts it there,
    /// `add-alias-reading.mjs`, `s01`) or `markdown:add-metadata-property`
    /// -- with `editor` already holding it on [`PropertySurface::Reading`].
    /// This unfolds the block, as the command does a collapsed one (`s04`),
    /// and takes the keyboard. The view writes the field when it loses the
    /// keyboard, as a click away does (`s05`).
    pub fn edit_properties_with(
        &mut self,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggled.remove(&PROPERTIES_FOLD_ID);
        self.attach_property_editor(editor, window, cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The field this view's block has open, if any.
    pub fn property_field(&self, cx: &App) -> Option<Field> {
        let editor = self.property_editor.as_ref()?;
        editor
            .read(cx)
            .surface_field(PropertySurface::Reading)
            .cloned()
    }

    fn property_field_open(&self, cx: &App) -> bool {
        self.property_editor
            .as_ref()
            .is_some_and(|e| e.read(cx).surface_field_open(PropertySurface::Reading))
    }

    /// The keyboard or a click left the block's field: what was typed is
    /// written, as leaving a field anywhere else writes it.
    fn leave_property_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.property_field_open(cx) {
            return;
        }
        if let Some(editor) = self.property_editor.clone() {
            editor.update(cx, |e, cx| {
                e.leave_surface_field(PropertySurface::Reading, window, cx)
            });
        }
    }

    /// Escape in the block's field: it is abandoned, and the keyboard stays
    /// in the view (Obsidian's focus stays on the row, and a second Escape
    /// leaves it there).
    fn escape_property_field(&mut self, _: &CloseFind, _: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.property_editor.clone() else {
            cx.propagate();
            return;
        };
        if !editor.update(cx, |e, cx| {
            e.escape_surface_field(PropertySurface::Reading, cx)
        }) {
            cx.propagate();
        }
    }

    /// Hands the view a note without building it: `path` is the note it
    /// shows from now on, and the model is built on the first read. A note
    /// other than the built one drops the built model at once, so nothing
    /// of another note can be read in the meantime.
    pub fn set_note_later(
        &mut self,
        path: String,
        text: String,
        state: Arc<crate::workspace::VaultState>,
        cx: &mut Context<Self>,
    ) {
        if self.path.as_deref() != Some(&path) {
            self.blur_title(cx);
        }
        if !same_note(self.built_path.as_deref(), Some(&path)) {
            self.model = Arc::new(Model::default());
            self.list.reset(item_count(0, self.footer.is_some()));
            self.built_path = None;
        }
        if !same_note(self.path.as_deref(), Some(&path)) {
            // Another note in the leaf: an open the workspace announced is
            // announced again after this, and a tab switch is not one.
            self.remote_opened = false;
        }
        self.path = Some(path.clone());
        self.pending = Some((path, text, state));
        cx.notify();
    }

    /// Builds the note handed over by [`ReadingView::set_note_later`], if
    /// one is waiting.
    pub fn ensure_built(&mut self, cx: &mut Context<Self>) {
        if let Some((path, text, state)) = self.pending.take() {
            let model =
                crate::reading::build_with(&path, &text, state.as_ref(), state.build_options());
            self.set_note(Some(path), model, cx);
        }
    }

    /// Whether a note is waiting to be built.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The registry an embedded base's view comes from. The workspace hands
    /// it over once; the view syncs it on every note it shows.
    /// Forgets the link the pointer was last reported on (page preview).
    pub fn clear_hover(&mut self) {
        self.hover_current.set(None);
    }

    pub fn set_embed_views(&mut self, views: crate::bases::embed::EmbedViews) {
        self.embed_views = Some(views);
    }

    pub fn set_readable_line_length(&mut self, on: bool) {
        self.readable_line_length = on;
    }

    pub fn set_show_inline_title(&mut self, on: bool) {
        self.show_inline_title = on;
    }

    /// Hands the view what to draw under the note's last block: one more
    /// item at the end of the list.
    pub fn set_footer(&mut self, footer: Option<FooterBuilder>) {
        let n = item_of_block(self.model.blocks.len());
        match (self.footer.is_some(), footer.is_some()) {
            (false, true) if self.list.item_count() == n => self.list.splice(n..n, 1),
            (true, false) if self.list.item_count() == n + 1 => self.list.splice(n..n + 1, 0),
            _ => {}
        }
        self.footer = footer;
    }

    pub fn set_properties_in_document(&mut self, mode: PropertiesInDocument) {
        self.properties_in_document = mode;
    }

    /// The inline title over the blocks, if the setting and the file give
    /// one.
    pub fn inline_title(&self) -> Option<&str> {
        shown_title(self.show_inline_title, self.path.as_deref())
    }

    pub fn set_property_types(&mut self, types: PropertyTypes) {
        self.property_types = types;
    }

    /// The note just handed over was opened into the leaf: this view's
    /// first render of it asks again for its remote images that failed to
    /// load.
    pub fn opened_note(&mut self) {
        self.remote_opened = true;
    }

    /// The note shown was renamed: the same note under another path, so the
    /// rebuild that follows keeps the reader's place.
    pub fn renamed(&mut self, to: &str) {
        if self.built_path.is_some() && self.built_path == self.path {
            self.built_path = Some(to.to_string());
        }
        self.path = Some(to.to_string());
    }

    pub fn set_note(&mut self, path: Option<String>, model: Model, cx: &mut Context<Self>) {
        if self.path != path {
            // Another note is a blur of this one's title.
            self.blur_title(cx);
        }
        let same = same_note(self.built_path.as_deref(), path.as_deref());
        // A failed remote image is asked for again when this view draws a
        // new picture of it: a rebuild that changed the block holding it
        // (and the first render of a note it was opened with, below in
        // `render`). A tab switch, or a rebuild that left the block alone,
        // draws from gpui's cache
        // ([[Specification#The 2026-12-24 pass: when a failed remote image is asked for again]]).
        if !same_note(self.path.as_deref(), path.as_deref()) {
            // Another note than the one handed over: an open the workspace
            // announces after this. (The first build of the note handed
            // over by `set_note_later` keeps the announcement.)
            self.remote_opened = false;
        } else if same && !self.remote_opened {
            let again = super::model::changed_remote_images(&self.model, &model);
            crate::remote::ask_again(again, &mut **cx);
        }
        let top = self.list.logical_scroll_top();
        self.pending = None;
        self.built_path = path.clone();
        self.path = path;
        self.list
            .reset(item_count(model.blocks.len(), self.footer.is_some()));
        if same {
            // A reload after a change on disk keeps the reader's place.
            self.list.scroll_to(top);
        }
        // A selection names runs of the model that is being replaced, so it
        // goes unless the rebuild came to the same runs: an autosave, or the
        // rename a click into the text has just made of the title.
        let kept = same && runs(&self.model) == runs(&model);
        self.model = Arc::new(model);
        // The embedded bases of this model get live views: new ones made,
        // the ones still drawn kept with their panels, the rest dropped.
        if let Some(views) = self.embed_views.clone() {
            let embeds = crate::bases::embed::embeds_in(&self.model.blocks);
            views.sync(self.id, &embeds, cx);
        }
        if !same {
            // ... and the folds they opened: the watcher re-enters this on
            // every autosave, so clearing them unconditionally collapsed an
            // expanded callout 1.5 s after any save of the note being read.
            self.toggled.clear();
            self.folds.clear();
        }
        self.recompute_hidden();
        self.copied = None;
        if !kept {
            self.selection = None;
            self.dragging = false;
            self.selected = Rc::new(HashMap::new());
            self.awaited = None;
        }
        cx.notify();
    }

    // ----- selection ------------------------------------------------------------

    /// Stores a selection and derives the per-run ranges the blocks paint.
    fn set_selection(
        &mut self,
        selection: Option<(ReadingPos, ReadingPos)>,
        cx: &mut Context<Self>,
    ) {
        let model = self.model.clone();
        let runs = runs(&model);
        let mut ranges = HashMap::new();
        let selection = selection.filter(|(a, h)| ordered(&runs, *a, *h).is_some());
        if let Some((anchor, head)) = selection {
            for (at, range) in selected_ranges(&runs, anchor, head) {
                ranges.insert(runs[at].rich, range);
            }
        }
        self.selection = selection;
        self.selected = Rc::new(ranges);
        cx.notify();
    }

    /// What the reader did over a run of text.
    fn gesture(&mut self, gesture: SelectGesture, pos: ReadingPos, cx: &mut Context<Self>) {
        match gesture {
            SelectGesture::Press => {
                self.dragging = true;
                self.grain = None;
                self.set_selection(Some((pos, pos)), cx);
            }
            SelectGesture::Extend => {
                self.dragging = true;
                let model = self.model.clone();
                let anchor = self.selection.map(|(anchor, _)| anchor);
                let ends = extend::shift_click(&runs(&model), anchor, self.grain, pos);
                self.set_selection(Some(ends), cx);
            }
            SelectGesture::Drag => {
                // A drag fires for every move the pointer makes, and most
                // of them are still on the byte the last one landed on.
                if self.dragging {
                    if let Some((anchor, head)) = self.selection {
                        if head != pos {
                            self.set_selection(Some((anchor, pos)), cx);
                        }
                    }
                }
            }
            SelectGesture::Word | SelectGesture::Line => {
                let model = self.model.clone();
                let runs = runs(&model);
                let Some(at) = runs
                    .iter()
                    .position(|r| r.block == pos.block && r.rich == pos.rich)
                else {
                    return;
                };
                let range = extend::grain_range(&runs[at], gesture, pos.offset);
                self.dragging = false;
                let (start, end) = (
                    ReadingPos {
                        offset: range.start,
                        ..pos
                    },
                    ReadingPos {
                        offset: range.end,
                        ..pos
                    },
                );
                self.grain = Some(Grain {
                    by: gesture,
                    start,
                    end,
                });
                self.set_selection(Some((start, end)), cx);
            }
        }
    }

    /// A press that landed on no text at all: the selection goes, the way a
    /// click on a browser's margin drops one.
    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_some() {
            self.set_selection(None, cx);
        }
        self.dragging = false;
    }

    /// The plain text of the selection, empty when there is none.
    pub fn selected_text(&self) -> String {
        let Some((anchor, head)) = self.selection else {
            return String::new();
        };
        selected_text(&runs(&self.model), anchor, head)
    }

    /// Ctrl+A selects nothing, and leaves a selection there is alone:
    /// Obsidian answers it with a notice about Ctrl+C, which copies the
    /// whole note when nothing is selected (`s18`, `s19`).
    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let hotkey = scoria_commands::hotkey_label(&scoria_formats::config::Hotkey {
            modifiers: vec!["Mod".into()],
            key: "C".into(),
            extra: Default::default(),
        });
        cx.emit(ReadingEvent::Notice(
            format!("Press {hotkey} to copy source").into(),
        ));
    }

    /// Ctrl+C: the selection as plain text, or with nothing selected the
    /// note's own source, frontmatter and line endings included, with a
    /// notice saying so (`s19`).
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    /// What Ctrl+C does, and `editor:copy` run by id over a reading leaf.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let text = self.selected_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return;
        }
        // The editor behind the view holds the note's text.
        let source = self.property_editor.as_ref().and_then(|editor| {
            let editor = editor.read(cx);
            (self.path.as_deref() == Some(editor.name.as_ref())).then(|| editor.file_contents())
        });
        if let Some(source) = source {
            cx.write_to_clipboard(ClipboardItem::new_string(source));
            cx.emit(ReadingEvent::Notice("Copied to your clipboard".into()));
        }
    }

    // ----- extending it from the keyboard ----------------------------------------

    /// The runs a key can move the selection to: not those a collapsed
    /// heading hides, nor those of a painted block that are not painted,
    /// which a collapsed callout or `<details>` hides.
    fn reachable<'a>(&self, all: &[Run<'a>]) -> Vec<Run<'a>> {
        let painted = self.painted.borrow();
        let shown: HashSet<usize> = all
            .iter()
            .filter(|r| painted.0.contains_key(&r.rich))
            .map(|r| r.block)
            .collect();
        all.iter()
            .filter(|r| !self.hidden.get(r.block).copied().unwrap_or(false))
            .filter(|r| !shown.contains(&r.block) || painted.0.contains_key(&r.rich))
            .cloned()
            .collect()
    }

    /// The selection's two ends when it covers something. A key does not
    /// extend a bare click, nor a selection a key has shrunk to nothing
    /// (`s13`, and `s16`'s `throughTheAnchor`).
    fn range(&self) -> Option<(ReadingPos, Head)> {
        let (anchor, head) = self.selection.filter(|(a, h)| a != h)?;
        let head = self
            .head
            .filter(|h| h.pos == head)
            .unwrap_or(Head::at(head));
        Some((anchor, head))
    }

    /// Puts the head of the selection at `head` and its line in view.
    fn move_head(&mut self, anchor: ReadingPos, head: Head, cx: &mut Context<Self>) {
        self.grain = None;
        self.head = Some(head);
        self.set_selection(Some((anchor, head.pos)), cx);
        self.reveal_head(3, cx);
    }

    fn extend(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let Some((anchor, head)) = self.range() else {
            return;
        };
        let model = self.model.clone();
        let runs = self.reachable(&runs(&model));
        let moved = extend::extend(&runs, &*self.painted.borrow(), head, motion);
        match moved {
            Some(Moved::To(head)) => self.move_head(anchor, head, cx),
            Some(Moved::Offscreen { run, goal }) => {
                let Motion::Line { down } = motion else {
                    return;
                };
                self.wait_for(
                    Await::Line {
                        rich: runs[run].rich,
                        down,
                        goal,
                    },
                    runs[run].block,
                    3,
                    cx,
                );
            }
            // The head was scrolled out of the view: back to it first.
            None => self.reveal_head(3, cx),
        }
    }

    /// Scrolls top-level block `block` in, for `what` to be tried again once
    /// it has been painted.
    fn wait_for(&mut self, what: Await, block: usize, tries: u8, cx: &mut Context<Self>) {
        self.awaited = Some(Awaited { what, tries });
        self.list.scroll_to_reveal_item(item_of_block(block));
        cx.notify();
    }

    /// Scrolls no further than it takes to have the head's line in view.
    fn reveal_head(&mut self, tries: u8, cx: &mut Context<Self>) {
        let Some((_, head)) = self.selection else {
            return;
        };
        let head = self
            .head
            .filter(|h| h.pos == head)
            .unwrap_or(Head::at(head));
        let spot = {
            let model = self.model.clone();
            let runs = runs(&model);
            run_index(&runs, head.pos)
                .and_then(|ix| extend::spot_of(&*self.painted.borrow(), &runs[ix], head))
        };
        let Some(spot) = spot else {
            if tries > 0 {
                self.wait_for(Await::Head, head.pos.block, tries - 1, cx);
            }
            return;
        };
        let view = self.list.viewport_bounds();
        let (top, bottom) = (f32::from(view.top()), f32::from(view.bottom()));
        if spot.top < top {
            self.scroll_by(spot.top - top, cx);
        } else if spot.top + spot.height > bottom {
            self.scroll_by(spot.top + spot.height - bottom, cx);
        }
    }

    /// Shift+PageUp and PageDown: the head goes the distance the page keys
    /// scroll, and the view follows it only as far as it has to (`s14`: 26 px
    /// from a head near the top of an 846 px view).
    fn extend_page(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some((_, head)) = self.range() else {
            return;
        };
        let model = self.model.clone();
        let runs = self.reachable(&runs(&model));
        let spot = run_index(&runs, head.pos)
            .and_then(|ix| extend::spot_of(&*self.painted.borrow(), &runs[ix], head));
        let Some(spot) = spot else {
            self.reveal_head(3, cx);
            return;
        };
        let view = self.list.viewport_bounds();
        let (top, bottom) = (f32::from(view.top()), f32::from(view.bottom()));
        let dy = page_distance(bottom - top);
        let y = spot.top + spot.height / 2. + if down { dy } else { -dy };
        let (low, high) = (top + spot.height / 2., bottom - spot.height / 2.);
        let past = y - y.clamp(low, high.max(low));
        self.awaited = Some(Awaited {
            what: Await::Page {
                x: head.goal.unwrap_or(spot.x),
                y: y - past,
            },
            tries: 1,
        });
        // At either end of the note there is nothing more to scroll to, and
        // the page ends where the note does.
        let at_end = if down {
            self.list.is_scrolled_to_end() == Some(true)
        } else {
            let at = self.list.logical_scroll_top();
            at.item_ix == 0 && at.offset_in_item <= px(0.)
        };
        if past == 0. {
            self.settle_awaited(cx);
        } else if at_end {
            self.awaited = None;
            let run = if down { runs.last() } else { runs.first() };
            if let (Some(run), Some((anchor, _))) = (run, self.range()) {
                let offset = if down { run.text.len() } else { 0 };
                let to = ReadingPos {
                    block: run.block,
                    rich: run.rich,
                    offset,
                };
                self.move_head(anchor, Head::at(to), cx);
            }
        } else {
            self.scroll_by(past, cx);
        }
    }

    /// Mod+Shift+End.
    fn extend_to_end(&mut self, _: &ExtendToEnd, _: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let runs = self.reachable(&runs(&model));
        if let (Some((anchor, _)), Some(end)) = (self.range(), note_end(&runs)) {
            self.move_head(anchor, Head::at(end), cx);
        }
    }

    /// A frame has been painted: what a key was waiting for is tried again.
    fn settle_awaited(&mut self, cx: &mut Context<Self>) {
        let Some(Awaited { what, tries }) = self.awaited.take() else {
            return;
        };
        let Some((anchor, _)) = self.range() else {
            return;
        };
        let model = self.model.clone();
        let runs = self.reachable(&runs(&model));
        match what {
            Await::Head => self.reveal_head(tries, cx),
            Await::Page { x, y } => {
                let head = extend::nearest(&runs, &*self.painted.borrow(), x, y);
                if let Some(head) = head {
                    self.move_head(anchor, head, cx);
                }
            }
            Await::Line { rich, down, goal } => {
                let Some(ix) = runs.iter().position(|r| r.rich == rich) else {
                    return;
                };
                let head = extend::land(&runs, &*self.painted.borrow(), ix, down, goal);
                match head {
                    Some(head) => self.move_head(anchor, head, cx),
                    None if tries > 0 => self.wait_for(what, runs[ix].block, tries - 1, cx),
                    None => {}
                }
            }
        }
    }

    // ----- the inline title --------------------------------------------------------

    /// Whether the inline title is being typed into.
    pub fn title_open(&self) -> bool {
        self.title_edit.is_some()
    }

    /// A press on the title: it is a field in its resting state here as in
    /// the editing modes (Obsidian 1.15.1, `s20`), with the caret where the
    /// pointer landed. `at` is the offset pressed in the text on screen.
    fn click_title(
        &mut self,
        at: usize,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self.inline_title().map(str::to_string) else {
            return;
        };
        let edit = self
            .title_edit
            .get_or_insert_with(|| inline_field::Editing::new(title));
        edit.field
            .click(at, event.click_count, event.modifiers.shift);
        self.title_blink.restart();
        window.focus(&self.focus_handle, cx);
        let focus = self.focus_handle.clone();
        self.title_blur =
            Some(cx.on_focus_out(&focus, window, |this, _, _, cx| this.blur_title(cx)));
        cx.notify();
    }

    /// The title opened with the caret at its start and nothing selected,
    /// which is where closing the quick switcher leaves a title that had the
    /// keyboard when it opened (Obsidian 1.15.1, `s30` `blur-by-switcher`).
    pub fn enter_title_at_start(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.property_editor.is_none() {
            return false;
        }
        let Some(title) = self.inline_title().map(str::to_string) else {
            return false;
        };
        let mut edit = inline_field::Editing::new(title);
        edit.field.move_to(0, false);
        self.title_edit = Some(edit);
        self.title_blink.restart();
        window.focus(&self.focus_handle, cx);
        let focus = self.focus_handle.clone();
        self.title_blur =
            Some(cx.on_focus_out(&focus, window, |this, _, _, cx| this.blur_title(cx)));
        cx.notify();
        true
    }

    /// The open title, for the tooltip the workspace draws under it: the
    /// text typed and the box the title was last painted in.
    pub fn title_typed(&self) -> Option<(&str, Option<Bounds<Pixels>>)> {
        let edit = self.title_edit.as_ref()?;
        Some((edit.field.text(), self.title_hit.get()))
    }

    /// Closes the title without asking for anything: Escape, and what the
    /// workspace calls once the name Enter gave is one the file can take.
    /// The keyboard stays in the view.
    pub fn close_title(&mut self, cx: &mut Context<Self>) {
        self.title_edit = None;
        self.title_blur = None;
        cx.notify();
    }

    /// The name the open title asks for as it is left, if it asks.
    fn title_rename(&self, entered: bool) -> Option<TitleRename> {
        let typed = self.title_edit.as_ref()?.field.text();
        TitleRename::new(self.path.as_deref()?, self.inline_title()?, typed, entered)
    }

    /// The title lost the keyboard, or the note went from under it: a
    /// changed name is taken as Enter takes it, and the field closes.
    fn blur_title(&mut self, cx: &mut Context<Self>) {
        if self.title_edit.is_none() {
            return;
        }
        if let Some(rename) = self.title_rename(false) {
            cx.emit(ReadingEvent::RenameTo(rename));
        }
        self.close_title(cx);
    }

    // ----- heading folds --------------------------------------------------------

    /// Every top-level heading: its block index, level and key.
    fn headings(&self) -> Vec<(usize, u8, FoldKey)> {
        let heads: Vec<(usize, u8, &str)> = self
            .model
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(ix, b)| match b {
                RBlock::Heading { level, plain, .. } => Some((ix, *level, plain.as_str())),
                _ => None,
            })
            .collect();
        let keys = fold::heading_keys(heads.iter().map(|(_, l, t)| (*l, *t)));
        heads
            .into_iter()
            .zip(keys)
            .map(|((ix, level, _), key)| (ix, level, key))
            .collect()
    }

    /// Marks the blocks a collapsed heading hides: from the block after it
    /// to the one before the next heading of the same or a higher level —
    /// absent from the view, as Obsidian's are absent from the DOM.
    fn recompute_hidden(&mut self) {
        let heads = self.headings();
        let mut hidden = vec![false; self.model.blocks.len()];
        for (i, (ix, level, key)) in heads.iter().enumerate() {
            if !self.folds.contains(key) {
                continue;
            }
            let end = heads[i + 1..]
                .iter()
                .find(|(_, l, _)| l <= level)
                .map(|(next, _, _)| *next)
                .unwrap_or(hidden.len());
            for h in hidden.iter_mut().take(end).skip(ix + 1) {
                *h = true;
            }
        }
        self.hidden = hidden;
    }

    fn toggle_heading(&mut self, key: FoldKey, cx: &mut Context<Self>) {
        match self.folds.iter().position(|k| *k == key) {
            Some(at) => {
                self.folds.remove(at);
            }
            None => self.folds.push(key),
        }
        self.recompute_hidden();
        cx.notify();
    }

    /// The folds by key, for the editor to take over on a mode switch.
    pub fn fold_keys(&self) -> Vec<FoldKey> {
        self.folds.clone()
    }

    pub fn set_fold_keys(&mut self, keys: Vec<FoldKey>, cx: &mut Context<Self>) {
        self.ensure_built(cx);
        self.folds = keys;
        self.recompute_hidden();
        cx.notify();
    }

    pub fn set_chrome(&mut self, chrome: crate::gutter::Chrome) {
        self.chrome = chrome;
    }

    pub fn set_fold_headings(&mut self, on: bool) {
        self.fold_headings = on;
    }

    pub fn properties_folded(&self) -> bool {
        self.toggled.contains(&PROPERTIES_FOLD_ID)
    }

    pub fn set_properties_folded(&mut self, on: bool, cx: &mut Context<Self>) {
        if on != self.properties_folded() {
            self.toggle_callout(PROPERTIES_FOLD_ID, cx);
        }
    }

    /// `editor:toggle-fold-properties` run from a preview leaf, which
    /// Obsidian honours.
    pub fn toggle_properties_fold(&mut self, cx: &mut Context<Self>) {
        self.toggle_callout(PROPERTIES_FOLD_ID, cx);
    }

    /// Scrolls so the top-level block `ix` is at the top of the view.
    /// The note on screen, as built.
    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn scroll_to_block(&mut self, ix: usize, cx: &mut Context<Self>) {
        // A jump into a collapsed section expands it, as a link into a
        // folded section was observed doing in the editor.
        if self.hidden.get(ix).copied().unwrap_or(false) {
            let heads = self.headings();
            let hiding: Vec<FoldKey> = heads
                .iter()
                .enumerate()
                .filter(|(i, (at, level, _))| {
                    let end = heads[i + 1..]
                        .iter()
                        .find(|(_, l, _)| l <= level)
                        .map(|(next, _, _)| *next)
                        .unwrap_or(self.model.blocks.len());
                    *at < ix && ix < end
                })
                .map(|(_, (_, _, key))| key.clone())
                .collect();
            self.folds.retain(|k| !hiding.contains(k));
            self.recompute_hidden();
        }
        if ix < self.model.blocks.len() {
            self.list.scroll_to(ListOffset {
                item_ix: scroll_item(ix),
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    pub fn scroll_to_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        if let Some(ix) = self.model.block_at(offset) {
            self.scroll_to_block(ix, cx);
        }
    }

    /// Byte offset of the top-level block at the top of the view, which
    /// is what the Outline marks in reading mode.
    pub fn top_offset(&self) -> Option<usize> {
        let top = self.list.logical_scroll_top();
        self.model.starts.get(block_at_top(top.item_ix)).copied()
    }

    pub fn scroll_to_end(&mut self, cx: &mut Context<Self>) {
        self.list.scroll_to_end();
        cx.notify();
    }

    /// Scrolls by `distance` pixels, the way the wheel does. A distance past
    /// either end is left to the list: its layout pass walks the scroll top
    /// back until the content fills the view again, which is what
    /// [`ReadingView::scroll_to_end`] relies on too.
    fn scroll_by(&mut self, distance: f32, cx: &mut Context<Self>) {
        self.list.scroll_by(px(distance));
        cx.notify();
    }

    /// One page of the painted viewport, down or up.
    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let height = f32::from(self.list.viewport_bounds().size.height);
        let dy = page_distance(height);
        self.scroll_by(if down { dy } else { -dy }, cx);
    }

    /// One rendered line, down or up.
    fn line(&mut self, down: bool, cx: &mut Context<Self>) {
        let dy = line_distance(cx.global::<Theme>().base_font_size);
        self.scroll_by(if down { dy } else { -dy }, cx);
    }

    fn scroll_page_down(&mut self, _: &ScrollPageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.page(true, cx);
    }

    fn scroll_page_up(&mut self, _: &ScrollPageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.page(false, cx);
    }

    fn scroll_line_down(&mut self, _: &ScrollLineDown, _: &mut Window, cx: &mut Context<Self>) {
        self.line(true, cx);
    }

    fn scroll_line_up(&mut self, _: &ScrollLineUp, _: &mut Window, cx: &mut Context<Self>) {
        self.line(false, cx);
    }

    fn scroll_to_top(&mut self, _: &ScrollToTop, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_to_block(0, cx);
    }

    fn scroll_to_bottom(&mut self, _: &ScrollToBottom, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_to_end(cx);
    }

    /// What the reader is looking at, for the control socket's state dump.
    /// The scroll position is the list's own: the item at the top of the
    /// view (0 the header with the inline title, then one per top-level
    /// block) and how far into it the view starts; `block` is the top-level
    /// block that reads as, which is what [`ReadingView::scroll_to_block`]
    /// takes back.
    pub fn describe(&self, cx: &gpui::App) -> Value {
        let top = self.list.logical_scroll_top();
        json!({
            "path": self.path,
            // The inline title while it is being typed into.
            "title_edit": self.title_edit.as_ref().map(|edit| json!({
                "text": edit.field.text(),
                "selection": [edit.field.selection().start, edit.field.selection().end],
            })),
            "scroll": {
                "item": top.item_ix,
                "block": block_at_top(top.item_ix),
                "offset": f32::from(top.offset_in_item),
            },
            // The reader's text selection, the way `editor.selection`
            // reports the editor's: the two ends as the view holds them,
            // in document order, and the plain text they cover. `null`
            // with nothing selected.
            "selection": self.selection.and_then(|(anchor, head)| {
                let runs = runs(&self.model);
                let (start, end) = ordered(&runs, anchor, head)?;
                Some(json!({
                    "anchor": describe_pos(start),
                    "head": describe_pos(end),
                    "runs": selected_ranges(&runs, start, end).len(),
                    "text": selected_text(&runs, start, end),
                }))
            }),
            // A note handed over in an editing mode and not built yet.
            "pending": self.is_pending(),
            // An embedded base is a live view of its own; its state is the
            // one the leaf's view reports, under the embed that names it.
            "bases": crate::bases::embed::describe_all(&self.model.blocks, &|base| {
                let views = self.embed_views.as_ref()?;
                let view = views.get(self.id, base)?;
                Some(view.read(cx).state_json())
            }),
            // And an embedded PDF likewise: its pages are images and its
            // box has no title, so the dump is what names it.
            "pdfs": crate::pdf::embed::describe_all(&self.model.blocks),
        })
    }

    /// Shows the check on a code block's copy button for as long as
    /// Obsidian shows its own: sampled every 100 ms from the click, its
    /// icon is `lucide-check` through 900 ms and back to `lucide-copy` at
    /// 1000.
    fn flash_copied(&mut self, id: usize, cx: &mut Context<Self>) {
        self.copied = Some(id);
        self.flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1000))
                .await;
            this.update(cx, |view, cx| {
                view.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn toggle_callout(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.toggled.remove(&id) {
            self.toggled.insert(id);
        }
        cx.notify();
    }

    /// Extra blank space below the end of a note so scrolling past the last
    /// block leaves a healthy margin, matching Obsidian's reading view.
    fn bottom_padding(&self) -> Pixels {
        let h = f32::from(self.list.viewport_bounds().size.height);
        px((h * 0.5).max(120.))
    }

    /// The footer item: the host's block in the blocks' column, 48 px
    /// under the last block (Obsidian's `.mod-footer` margin) with the
    /// view's bottom padding under it.
    fn render_footer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(build) = self.footer.clone() else {
            return div().into_any_element();
        };
        let pad = self.bottom_padding();
        let mut available = f32::from(self.width) - 64.;
        if self.readable_line_length {
            available = available.min(700.);
        }
        let Some(element) = build(available.max(100.), window, cx) else {
            return div().pb(pad).into_any_element();
        };
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .px(px(32.))
            .pt(px(48.))
            .pb(pad)
            .child(
                div()
                    .w_full()
                    .when(self.readable_line_length, |d| d.max_w(px(700.)))
                    .child(element),
            )
            .into_any_element()
    }

    /// Obsidian's `div.mod-header`: the inline title, the note's basename at
    /// h1 size, above the properties block, as the list's first item so it
    /// scrolls with the note. It holds the top padding the first block used
    /// to carry, so the blocks sit where they did; with the title off it is
    /// that padding alone.
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let base = cx.global::<Theme>().base_font_size;
        let title = self
            .inline_title()
            .map(|t| SharedString::from(t.to_string()));
        let (size, weight, line_height) = crate::theme::heading_style(1);
        let h1 = base * size;
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .px(px(32.))
            .pt(px(HEADER_TOP))
            .child(
                div()
                    .w_full()
                    .when(self.readable_line_length, |d| d.max_w(px(700.)))
                    .children(title.map(|title| {
                        div()
                            .text_size(px(h1))
                            .line_height(px(h1 * line_height))
                            .font_weight(FontWeight(weight))
                            .mb(px(h1 * 0.5))
                            .child(self.render_title(title, h1 * line_height, cx))
                    })),
            )
            .into_any_element()
    }

    /// The inline title: text that a press opens as a field, and the field
    /// while it is open. Only a view paired with an editor has one, as with
    /// the properties block; a stacked tab's or the release notes' draws it.
    fn render_title(&self, title: SharedString, line: f32, cx: &mut Context<Self>) -> AnyElement {
        if self.property_editor.is_none() {
            return title.into_any_element();
        }
        let hit = self.title_hit.clone();
        let measured = canvas(move |bounds, _, _| hit.set(Some(bounds)), |_, _, _, _| {})
            .absolute()
            .size_full();
        let host = div().relative().w_full().cursor_text().child(measured);
        let Some(edit) = self.title_edit.clone() else {
            let text = StyledText::new(title);
            let layout = text.layout().clone();
            return host
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.click_title(index_at(&layout, event.position), event, window, cx)
                    }),
                )
                .child(text)
                .into_any_element();
        };
        let theme = cx.global::<Theme>();
        let color = theme.tokens.text_normal;
        let selection = selection_color(theme);
        let text = SharedString::from(edit.field.text().to_string());
        let slot = self.title_layout.clone();
        let scrolled = slot.borrow().as_ref().map_or(px(0.), |l| l.scroll_x);
        let view = cx.entity();
        let focus = self.focus_handle.clone();
        host.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                let Some(text) = this.title_edit.as_ref().map(|e| e.field.text().to_string())
                else {
                    return;
                };
                let at = this
                    .title_layout
                    .borrow()
                    .as_ref()
                    .and_then(|l| l.offset_for(event.position, &text));
                this.click_title(at.unwrap_or(text.len()), event, window, cx)
            }),
        )
        .child(
            canvas(
                move |bounds, window, cx| {
                    let live = focus.is_focused(window) && window.is_window_active();
                    let key = edit.caret_key();
                    let caret = view.update(cx, |v, cx| v.title_blink.frame(key, live, cx));
                    inline_field::shape(
                        text,
                        Some(&edit),
                        color,
                        live && caret,
                        bounds,
                        scrolled,
                        window,
                    )
                },
                move |bounds, prepaint, window, cx| {
                    let layout =
                        inline_field::paint(prepaint, bounds, selection, color, window, cx);
                    *slot.borrow_mut() = Some(layout);
                },
            )
            .w_full()
            .h(px(line)),
        )
        .into_any_element()
    }

    /// List item `item`: the header, a top-level block, or the footer.
    fn render_item(
        &mut self,
        item: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match block_of_item(item) {
            None => self.render_header(cx),
            Some(ix) => self.render_block(ix, window, cx),
        }
    }

    fn render_block(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let model = self.model.clone();
        let Some(block) = model.blocks.get(ix) else {
            return self.render_footer(window, cx);
        };
        if self.hidden.get(ix).copied().unwrap_or(false) {
            // Collapsed content takes no room at all.
            return div().into_any_element();
        }
        // The block's inner width: the view minus its padding, capped at the
        // readable line length.
        let mut available = f32::from(self.width) - 64.;
        if self.readable_line_length {
            available = available.min(700.);
        }
        let view = cx.entity();
        let on_link: LinkHandler = Rc::new({
            let view = view.clone();
            move |target, window, cx| {
                // Mod+click: Cmd on macOS, Ctrl elsewhere.
                let new_tab = crate::keys::mod_held(&window.modifiers());
                view.update(cx, |_, cx| {
                    cx.emit(if new_tab {
                        ReadingEvent::OpenLinkInNewTab(target)
                    } else {
                        ReadingEvent::OpenLink(target)
                    })
                });
            }
        });
        let on_toggle: ToggleHandler = Rc::new({
            let view = view.clone();
            move |id, cx| {
                view.update(cx, |v, cx| v.toggle_callout(id, cx));
            }
        });
        let on_copy: CopyHandler = Rc::new({
            let view = view.clone();
            move |id, cx| {
                view.update(cx, |v, cx| v.flash_copied(id, cx));
            }
        });
        let on_task: TaskHandler = Rc::new({
            let view = view.clone();
            move |marker, cx| {
                view.update(cx, |v, cx| {
                    if let Some(path) = v.path.clone() {
                        cx.emit(TaskToggled { path, marker });
                    }
                });
            }
        });
        let on_remove_item: PropertyHandler = Rc::new({
            let view = view.clone();
            move |action, _window, cx| {
                // Only the pill gesture, for a view whose editor does not
                // hold its note; anything else handed over is ignored
                // rather than written.
                if let PropertyAction::RemoveItem { key, index } = action {
                    view.update(cx, |v, cx| {
                        if let Some(path) = v.path.clone() {
                            cx.emit(PropertyItemRemoved { path, key, index });
                        }
                    });
                }
            }
        });
        let on_menu: MenuHandler = Rc::new({
            let view = view.clone();
            move |target, text, position, _window, cx| {
                view.update(cx, |_, cx| {
                    cx.emit(ReadingEvent::ContextMenu {
                        target,
                        text,
                        position,
                    })
                });
            }
        });
        let host = ReadingHost {
            properties: self.properties_in_document,
            copied: self.copied,
            on_copy,
            on_task,
            on_remove_item: Some(on_remove_item),
            on_menu: Some(on_menu),
            hover: Some(HoverHost {
                on_hover: Rc::new({
                    let view = view.clone();
                    move |hover, _window, cx| {
                        view.update(cx, |_, cx| cx.emit(ReadingEvent::Hover(hover)));
                    }
                }),
                current: self.hover_current.clone(),
            }),
        };
        // Selection: the runs of this block take the mouse themselves, so
        // the press lands on the text it hit rather than being fitted to a
        // bounding box afterwards, and the ranges already selected ride in
        // to be painted.
        let select = SelectHost {
            ranges: self.selected.clone(),
            color: selection_color(&theme),
            painted: self.painted.clone(),
            on_select: Rc::new({
                let view = view.clone();
                move |gesture, rich, offset, _window, cx| {
                    view.update(cx, |v, cx| {
                        v.gesture(
                            gesture,
                            ReadingPos {
                                block: ix,
                                rich,
                                offset,
                            },
                            cx,
                        )
                    });
                }
            }),
        };
        // The properties block is the editor's widget, edited through the
        // editor holding the note, as Obsidian's reading view edits it.
        // A click on one of its affordances takes the keyboard into the
        // view, whose keys then go to the field, and stops there: the
        // view's own press handler would otherwise take it for a click
        // away and write the field it has just opened.
        let properties_host = match block {
            RBlock::Properties(_) => self.property_editor.as_ref().and_then(|e| {
                let mut host = Editor::reading_properties_host(e, self.path.as_deref(), cx)?;
                let inner = host.on_action.clone();
                let focus = self.focus_handle.clone();
                host.on_action = Rc::new(move |action, window, cx| {
                    window.focus(&focus, cx);
                    inner(action, window, cx);
                    cx.stop_propagation();
                });
                Some(host)
            }),
            _ => None,
        };
        let r = Renderer::new(
            &theme,
            window.text_system().clone(),
            available,
            &self.toggled,
            &self.property_types,
            properties_host.as_ref(),
            None,
            on_link,
            on_toggle,
        )
        .with_reading_host(&host)
        .with_selection(&select)
        .with_chrome(self.chrome)
        .with_media_host(self.id);
        let r = match self.embed_views.as_ref() {
            Some(views) => r.with_embed_views(self.id, views),
            None => r,
        };
        let mut inner = r.block(block, false);
        // A heading carries Obsidian's `heading-collapse-indicator`: a
        // chevron in the margin to its left, shown on hover or while
        // collapsed, that only its own click toggles (the heading's text
        // and the space beside it were observed doing nothing). `foldHeading`
        // off hides the affordance. The heading is drawn here rather than
        // by the renderer so that its margins sit outside the box the
        // chevron is placed in.
        if let RBlock::Heading { level, text, .. } = block {
            if self.fold_headings {
                if let Some((_, _, key)) = self.headings().into_iter().find(|(at, _, _)| *at == ix)
                {
                    let collapsed = self.folds.contains(&key);
                    let base = theme.base_font_size;
                    let (size, weight, line_height) = crate::theme::heading_style(*level);
                    let top = match level {
                        1 => 1.0,
                        2 => 2.5,
                        _ => 1.5,
                    };
                    let line_px = base * size * line_height;
                    let view = view.clone();
                    // The box reaches 28 px into the left margin, where the
                    // chevron sits, so that hovering the chevron itself
                    // counts as hovering the heading; the padding puts the
                    // text back where it was.
                    inner = div()
                        .mt(px(base * top))
                        .mb(px(base))
                        .ml(px(-28.))
                        .pl(px(28.))
                        .relative()
                        .group("heading")
                        .child(
                            div()
                                .text_size(px(base * size))
                                .line_height(px(line_px))
                                .font_weight(FontWeight(weight))
                                .child(r.rich_at(text, base * size, line_px)),
                        )
                        .child(
                            div()
                                .id(("heading-fold", ix))
                                .absolute()
                                .left(px(0.))
                                .top(px((line_px - 16.) / 2.))
                                .size(px(16.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .when(!collapsed, |d| d.invisible())
                                .group_hover("heading", |s| s.visible())
                                .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                    let key = key.clone();
                                    view.update(cx, |v, cx| v.toggle_heading(key, cx));
                                })
                                .child(icon(
                                    if collapsed {
                                        "chevron-right"
                                    } else {
                                        "chevron-down"
                                    },
                                    16.,
                                    theme.tokens.text_muted,
                                )),
                        )
                        .into_any_element();
                }
            }
        }
        // The view's bottom padding goes under the footer when there is one.
        let last = ix + 1 == model.blocks.len() && self.footer.is_none();
        let pad = self.bottom_padding();
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .px(px(32.))
            .when(last, |d| d.pb(pad))
            .child(
                div()
                    .w_full()
                    .when(self.readable_line_length, |d| d.max_w(px(700.)))
                    .child(inner),
            )
            .into_any_element()
    }
}

impl Render for ReadingView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_built(cx);
        // Filled again by what this frame paints.
        self.painted.borrow_mut().0.clear();
        self.title_hit.set(None);
        if self.built_path.is_some() && std::mem::take(&mut self.remote_opened) {
            let model = self.model.clone();
            crate::remote::ask_again(model.remote.iter().map(|r| r.url.as_str()), &mut **cx);
        }
        // A field open in the properties block: the block grows and shrinks
        // as it is typed into, which the list cannot see, so it is measured
        // again each frame; the view wears the pane's key context, whose
        // keys go to the editor's field, and typed text reaches the field
        // through the editor's input handler, registered against this
        // view's handle.
        let field_editor = self
            .property_editor
            .clone()
            .filter(|e| e.read(cx).surface_field_open(PropertySurface::Reading));
        if field_editor.is_some() {
            if let Some(ix) = self
                .model
                .blocks
                .iter()
                .position(|b| matches!(b, RBlock::Properties(_)))
            {
                let item = item_of_block(ix);
                if item < self.list.item_count() {
                    self.list.remeasure_items(item..item + 1);
                }
            }
        }
        let field_input = field_editor.clone().map(|editor| {
            let focus = self.focus_handle.clone();
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, editor), cx);
                },
            )
            .absolute()
            .size_full()
        });
        let theme = cx.global::<Theme>().clone();
        let base = theme.base_font_size;
        let view = cx.entity().downgrade();
        // The header item's height follows the title, the setting and the
        // font size, none of which the list sees change: it is measured
        // again when one of them does.
        let header_key = (
            self.inline_title().map(str::to_string),
            base.to_bits(),
            self.readable_line_length,
            self.title_open(),
        );
        if self.header_key.as_ref() != Some(&header_key) {
            self.header_key = Some(header_key);
            if self.list.item_count() > 0 {
                self.list.remeasure_items(0..HEAD);
            }
        }
        let title_open = self.title_open();
        let title_input = title_open.then(|| {
            let (focus, view) = (self.focus_handle.clone(), cx.entity());
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, view), cx);
                },
            )
            .absolute()
            .size_full()
        });
        let root = div()
            .key_context(if title_open {
                TITLE_CONTEXT
            } else if field_editor.is_some() {
                PANE_CONTEXT
            } else {
                "ReadingView"
            })
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::escape_property_field))
            // A press anywhere in the view but the field itself (which stops
            // it) writes the field, as Obsidian's blur does (`s05`).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.leave_property_field(window, cx)),
            )
            .children(field_input)
            .children(title_input)
            .on_action(cx.listener(Self::scroll_page_down))
            .on_action(cx.listener(Self::scroll_page_up))
            .on_action(cx.listener(Self::scroll_line_down))
            .on_action(cx.listener(Self::scroll_line_up))
            .on_action(cx.listener(Self::scroll_to_top))
            .on_action(cx.listener(Self::scroll_to_bottom))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(|this, _: &ExtendLeft, _, cx| {
                this.extend(Motion::Step { forward: false }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendRight, _, cx| {
                this.extend(Motion::Step { forward: true }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendWordLeft, _, cx| {
                this.extend(Motion::Word { forward: false }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendWordRight, _, cx| {
                this.extend(Motion::Word { forward: true }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| {
                this.extend(Motion::Line { down: false }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| {
                this.extend(Motion::Line { down: true }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendLineStart, _, cx| {
                this.extend(Motion::Edge { end: false }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendLineEnd, _, cx| {
                this.extend(Motion::Edge { end: true }, cx)
            }))
            .on_action(cx.listener(|this, _: &ExtendPageUp, _, cx| this.extend_page(false, cx)))
            .on_action(cx.listener(|this, _: &ExtendPageDown, _, cx| this.extend_page(true, cx)))
            .on_action(cx.listener(Self::extend_to_end))
            // A press off the inline title is a blur of it. A left press
            // anywhere in the view drops the selection, but one with Shift,
            // which extends it; a press that landed on a run puts one back, because the run's
            // own handler is a bubble listener and so runs after this
            // capture one. A right press leaves the selection alone, so a
            // context menu can still act on it.
            .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if event.button == MouseButton::Left {
                    let on_title = this
                        .title_hit
                        .get()
                        .is_some_and(|b| b.contains(&event.position));
                    if !on_title {
                        this.blur_title(cx);
                    }
                    if !event.modifiers.shift || on_title {
                        this.clear_selection(cx);
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .size_full()
            .font_family(theme.text_font.clone())
            .text_size(px(base))
            .line_height(px(base * LINE_HEIGHT))
            .text_color(theme.tokens.text_normal)
            .relative()
            .flex()
            .flex_col()
            .child(
                // The footer's height follows the host's state, which the
                // list cannot see change: it is measured again each frame.
                {
                    if self.footer.is_some() {
                        let n = item_of_block(self.model.blocks.len());
                        if self.list.item_count() == n + 1 {
                            self.list.remeasure_items(n..n + 1);
                        }
                    }
                    list(self.list.clone(), move |item, window, cx| {
                        view.update(cx, |this, cx| this.render_item(item, window, cx))
                            .unwrap_or_else(|_| div().into_any_element())
                    })
                    .w_full()
                    .flex_1()
                    .min_h(px(0.))
                },
            )
            .child(
                // Records the painted width; a change lays the blocks out again.
                canvas(
                    {
                        let view = cx.entity();
                        move |bounds, _, cx| {
                            view.update(cx, |this, cx| {
                                if this.width != bounds.size.width {
                                    this.width = bounds.size.width;
                                    cx.notify();
                                }
                            });
                        }
                    },
                    {
                        // Painted after the text: a key waiting for a line
                        // to come on screen can measure it now.
                        let view = cx.entity();
                        move |_, _, _, cx| {
                            if view.read(cx).awaited.is_some() {
                                cx.defer(move |cx| view.update(cx, |v, cx| v.settle_awaited(cx)));
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(crate::theme::fonts::quick_size_layer(true));
        let root = if title_open {
            // Up and Down are the field's own ends and its way out (`s21`).
            inline_field::bind_keys(root, cx)
                .on_action(cx.listener(|this, _: &text_input::Up, _, cx| {
                    inline_field::apply(this, cx, |f| f.move_to_edge(false, false))
                }))
                .on_action(cx.listener(|this, _: &text_input::Down, _, cx| this.blur_title(cx)))
                .on_action(cx.listener(|this, _: &LeaveTitle, _, cx| this.blur_title(cx)))
        } else {
            root
        };
        match self.property_editor.as_ref() {
            Some(editor) => pane_field_keys(root, editor, PropertySurface::Reading),
            None => root,
        }
    }
}

/// Enter and Escape in the inline title.
impl inline_field::Host for ReadingView {
    fn editing(&mut self) -> Option<&mut inline_field::Editing> {
        self.title_edit.as_mut()
    }

    fn commit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        // The workspace closes the field if the file can take the name.
        match self.title_rename(true) {
            Some(rename) => cx.emit(ReadingEvent::RenameTo(rename)),
            None => self.close_title(cx),
        }
    }

    fn cancel(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.close_title(cx);
    }
}

/// Typed, composed and pasted text while the inline title is open; the
/// handler is registered only then.
impl EntityInputHandler for ReadingView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        inline_field::text_for_range(self.title_edit.as_ref()?, range_utf16, adjusted_range)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(inline_field::selected_text_range(self.title_edit.as_ref()?))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        inline_field::marked_text_range(self.title_edit.as_ref()?)
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        if let Some(edit) = self.title_edit.as_mut() {
            edit.marked = None;
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = self.title_edit.as_mut() {
            inline_field::replace_text_in_range(edit, range_utf16, new_text);
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = self.title_edit.as_mut() {
            inline_field::replace_and_mark_text_in_range(
                edit,
                range_utf16,
                new_text,
                new_selected_range,
            );
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The handler covers the view; the text is where the title is.
        let layout = self.title_layout.borrow();
        let layout = layout.as_ref()?;
        Some(inline_field::bounds_for_range(
            self.title_edit.as_ref()?,
            layout,
            range_utf16,
            layout.bounds,
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

/// The block metrics the renderer sets text in: the reading view's
/// ([`BlockStyle::READING`]), or a presentation slide's
/// ([`BlockStyle::SLIDE`]). Sizes are in multiples of the theme's base font
/// size; everything not named here (lists, quotes, tables, callouts) scales
/// with that base in either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BlockStyle {
    /// `(size, weight, line height)` of h1 to h6.
    pub headings: [(f32, f32, f32); 6],
    /// The margin above h1 to h6.
    pub heading_top: [f32; 6],
    /// The margin below every heading.
    pub heading_bottom: f32,
    /// Headings are set in capitals.
    pub uppercase_headings: bool,
    /// The margin below a paragraph or a code block.
    pub gap: f32,
    /// A code block's text size.
    pub code_size: f32,
}

impl BlockStyle {
    /// Obsidian's reading view: h1 1.618em at 700 down to h6 1em at 600,
    /// 1.2 line heights at the top; a 40 px gap above an h2 and 16 px below
    /// every heading, the body margin.
    pub(crate) const READING: BlockStyle = BlockStyle {
        headings: crate::theme::HEADINGS,
        heading_top: [1.0, 2.5, 1.5, 1.5, 1.5, 1.5],
        heading_bottom: 1.0,
        uppercase_headings: false,
        gap: 0.9,
        code_size: 0.875,
    };

    /// A slide of `slides:start`, as observed on Obsidian 1.15.0's
    /// presentation (the body at 42 px on a 960 × 700 stage): headings
    /// 2.5em, 1.6em, 1.3em and 1em at weight 600, line height 1.2, in
    /// capitals, no margin above and 20 px below; paragraphs 20 px apart;
    /// code at 0.55em. h5 and h6 were not observed and take h4's size.
    pub(crate) const SLIDE: BlockStyle = BlockStyle {
        headings: [
            (2.5, 600., 1.2),
            (1.6, 600., 1.2),
            (1.3, 600., 1.2),
            (1.0, 600., 1.2),
            (1.0, 600., 1.2),
            (1.0, 600., 1.2),
        ],
        heading_top: [0.; 6],
        heading_bottom: 20. / 42.,
        uppercase_headings: true,
        gap: 20. / 42.,
        code_size: 0.55,
    };

    fn heading(&self, level: u8) -> (f32, f32, f32) {
        self.headings[(level.clamp(1, 6) - 1) as usize]
    }
}

/// Builds GPUI elements for model blocks; the reading view and Live
/// Preview's widgets share it, each with its own click handlers.
pub(crate) struct Renderer<'a> {
    /// The metrics blocks are set in.
    style: BlockStyle,
    theme: &'a Theme,
    toggled: &'a HashSet<usize>,
    /// The vault's `types.json`, so a property row can draw the type its key
    /// is assigned rather than only the one its value infers.
    property_types: &'a PropertyTypes,
    /// Set by Live Preview to make the properties block editable.
    properties_host: Option<&'a PropertiesHost>,
    /// Set by Live Preview to make a table's cells editable.
    table_host: Option<&'a TableHost>,
    /// Set by the reading view for the affordances only it draws.
    reading_host: Option<&'a ReadingHost>,
    /// Set by the reading view so its text can be selected and the
    /// selection painted.
    select: Option<&'a SelectHost>,
    on_link: LinkHandler,
    /// Set by Live Preview: what a right click on a link in one of its
    /// rendered blocks raises, ahead of the editor's own menu.
    widget_menu: Option<MenuHandler>,
    on_toggle: ToggleHandler,
    text_system: Rc<WindowTextSystem>,
    /// Inner width of a top-level block, in pixels.
    available: f32,
    /// The host's live views for its embedded bases, by the host's id. A
    /// renderer without one draws an embedded base as a titled box.
    embeds: Option<(gpui::EntityId, &'a crate::bases::embed::EmbedViews)>,
    /// The view drawing the note, which with the embed's note and ordinal
    /// names an audio embed's player (`media`): one per embed, kept while
    /// the tab is in the background. `None` for a host with no state of
    /// its own (a hover preview, a canvas card).
    media_host: Option<gpui::EntityId>,
    /// `showIndentGuide` (a nested list's guide) and `rightToLeft`.
    chrome: crate::gutter::Chrome,
    /// Whether an open field's caret is in the on half of its blink. The
    /// host's [`crate::caret::CaretBlink`] decides; the caret keeps its
    /// width when it is off, so the text beside it does not move.
    caret_shown: bool,
    /// Set while a cell of a table Live Preview edits is being built: the
    /// text in it hands a press on one of its links to the cell.
    cell_press: RefCell<Option<CellPress>>,
    /// Set by Live Preview: told of a press on a link in one of its
    /// rendered blocks before anything acts on the press.
    widget_press: Option<PressHandler>,
}

/// A cell's side of a press on a link inside it. The link's text sees the
/// press first and sets `link`; the cell, which sees it next, then leaves
/// its field shut.
#[derive(Clone)]
struct CellPress {
    link: Rc<Cell<bool>>,
    on_action: TableHandler,
}

/// Whether a press on `link` in a table's cell is the link's rather than
/// the cell's. A footnote's number is not: Obsidian draws it as plain text
/// in a cell, and a click on it opens the cell (`table-menu.mjs` `t08`).
pub(crate) fn cell_link_takes_press(link: &LinkTarget) -> bool {
    !matches!(link, LinkTarget::Footnote(_))
}

impl<'a> Renderer<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        theme: &'a Theme,
        text_system: Rc<WindowTextSystem>,
        available: f32,
        toggled: &'a HashSet<usize>,
        property_types: &'a PropertyTypes,
        properties_host: Option<&'a PropertiesHost>,
        table_host: Option<&'a TableHost>,
        on_link: LinkHandler,
        on_toggle: ToggleHandler,
    ) -> Renderer<'a> {
        Renderer {
            style: BlockStyle::READING,
            theme,
            toggled,
            property_types,
            properties_host,
            table_host,
            reading_host: None,
            select: None,
            on_link,
            widget_menu: None,
            on_toggle,
            embeds: None,
            media_host: None,
            text_system,
            available: available.max(100.),
            chrome: crate::gutter::Chrome::default(),
            caret_shown: true,
            cell_press: RefCell::new(None),
            widget_press: None,
        }
    }

    /// Live Preview's part in a press on a link in a rendered block: the
    /// editor would put the caret in a callout that is pressed, which
    /// shows its source and takes the link away before the button is let
    /// go. In Obsidian 1.15.1 the link is followed and the callout stays
    /// drawn (`table-callout-leftovers.mjs` `l01`).
    pub(crate) fn with_widget_press(mut self, on_press: PressHandler) -> Renderer<'a> {
        self.widget_press = Some(on_press);
        self
    }

    /// Live Preview's menu on a link in a rendered block: Obsidian draws a
    /// table's cells as the reading view draws them, and a right click on a
    /// link there raises the reading view's link menu, not the editor's
    /// (`link-places.mjs` `p02`).
    pub(crate) fn with_widget_menu(mut self, on_menu: MenuHandler) -> Renderer<'a> {
        self.widget_menu = Some(on_menu);
        self
    }

    /// The Editor tab's `showIndentGuide` and `rightToLeft`.
    pub(crate) fn with_chrome(mut self, chrome: crate::gutter::Chrome) -> Renderer<'a> {
        self.chrome = chrome;
        self
    }

    /// Draws an open field's caret or, in the off half of its blink, leaves
    /// its place empty.
    pub(crate) fn with_caret_shown(mut self, shown: bool) -> Renderer<'a> {
        self.caret_shown = shown;
        self
    }

    /// Sets the blocks in `style` instead of the reading view's metrics.
    pub(crate) fn with_style(mut self, style: BlockStyle) -> Renderer<'a> {
        self.style = style;
        self
    }

    /// Makes the text selectable: each run takes the mouse and paints the
    /// part of it the selection covers. Live Preview leaves it unset — the
    /// editor's own selection is drawn over its source lines.
    pub(crate) fn with_selection(mut self, host: &'a SelectHost) -> Renderer<'a> {
        self.select = Some(host);
        self
    }

    /// The reading view's own settings and handlers. Live Preview leaves
    /// them unset, so its widgets keep the one click path they have.
    pub(crate) fn with_reading_host(mut self, host: &'a ReadingHost) -> Renderer<'a> {
        self.reading_host = Some(host);
        self
    }

    /// The live views behind the host's embedded bases, so `![[x.base]]`
    /// is drawn as the view itself rather than as a box.
    pub(crate) fn with_embed_views(
        mut self,
        host: gpui::EntityId,
        views: &'a crate::bases::embed::EmbedViews,
    ) -> Renderer<'a> {
        self.embeds = Some((host, views));
        self
    }

    /// The view whose audio embeds' players these are.
    pub(crate) fn with_media_host(mut self, host: gpui::EntityId) -> Renderer<'a> {
        self.media_host = Some(host);
        self
    }

    /// Width of `text` set in the note's font, in pixels.
    fn measure(&self, text: &str, font_size: f32, bold: bool, mono: bool) -> f32 {
        let t = self.theme;
        let font = Font {
            family: if mono {
                t.mono_font.clone()
            } else {
                t.text_font.clone()
            },
            features: Default::default(),
            fallbacks: None,
            weight: if bold {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            },
            style: FontStyle::Normal,
        };
        let run = TextRun {
            len: text.len(),
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self.text_system.shape_line(
            SharedString::from(text.to_string()),
            px(font_size),
            &[run],
            None,
        );
        f32::from(line.width)
    }

    /// Column widths the way an HTML table's automatic layout sizes them: a
    /// column wants its longest cell (max-content) and needs at least its
    /// longest word (min-content); when the note is too narrow for every
    /// column's wish, the slack is shared in proportion to each column's
    /// range, and below the minimum the table overflows.
    /// `editing` is the column a cell is being typed into and the text in
    /// hand, so the column grows with what is typed rather than clipping it.
    fn column_widths(
        &self,
        header: &[RichText],
        rows: &[Vec<RichText>],
        font_size: f32,
        editing: Option<(usize, &str)>,
    ) -> Vec<f32> {
        let count = header
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        let mut max = vec![0f32; count];
        let mut min = vec![0f32; count];
        let mut fold = |ix: usize, cell: &RichText, bold: bool| {
            let (mx, mn) = self.cell_extent(cell, font_size, bold);
            max[ix] = max[ix].max(mx);
            min[ix] = min[ix].max(mn);
        };
        for (ix, cell) in header.iter().enumerate() {
            fold(ix, cell, true);
        }
        for row in rows {
            for (ix, cell) in row.iter().enumerate() {
                fold(ix, cell, false);
            }
        }
        if let Some((ix, text)) = editing.filter(|(ix, _)| *ix < count) {
            let width = self.measure(text, font_size, false, false);
            max[ix] = max[ix].max(width);
            min[ix] = min[ix].max(width);
        }
        self.fit_columns(&max, &min)
    }

    /// A cell's content widths: its longest line (max-content) and its
    /// longest word (min-content).
    fn cell_extent(&self, cell: &RichText, font_size: f32, bold: bool) -> (f32, f32) {
        let mono = cell.runs.iter().any(|(_, s)| s.code || s.kbd || s.mono);
        // A picture in the cell is as wide as its box, and is a word no
        // narrower than itself; its placeholder is not text to measure.
        let pictures: Vec<f32> = cell
            .images
            .iter()
            .filter(|(_, e)| e.is_inline_image())
            .map(|(_, e)| e.image_box().map_or(0., |b| b.0))
            .collect();
        // An embedded note in the cell is a block as wide as the cell is
        // given: it asks for the note's whole width and settles for
        // `BLOCK_EMBED_MIN_WIDTH`. (Obsidian's cell takes the embed's own
        // longest line, 281 px in the probe's table; that is not measured
        // here, so a table holding a note runs the note's width.)
        let block = cell.images.iter().any(|(_, e)| !e.is_inline_image());
        let owned;
        let text = if cell.images.is_empty() {
            cell.text.as_str()
        } else {
            owned = cell.text.replace(super::model::IMAGE_PLACEHOLDER, " ");
            owned.as_str()
        };
        let longest_line = text.lines().max_by_key(|l| l.chars().count()).unwrap_or("");
        let longest_word = text
            .split_whitespace()
            .max_by_key(|w| w.chars().count())
            .unwrap_or("");
        let widest_picture = pictures.iter().copied().fold(0f32, f32::max);
        let (max, min) = (
            self.measure(longest_line, font_size, bold, mono) + pictures.iter().sum::<f32>(),
            self.measure(longest_word, font_size, bold, mono)
                .max(widest_picture),
        );
        if block {
            (max.max(self.available), min.max(BLOCK_EMBED_MIN_WIDTH))
        } else {
            (max, min)
        }
    }

    /// Column widths from each column's content widths: the padding added,
    /// and the slack shared out when the note cannot give every column its
    /// longest line.
    fn fit_columns(&self, max: &[f32], min: &[f32]) -> Vec<f32> {
        // Two pixels of slack: the wrapper measures advances a little
        // differently from the shaper and must not break a line that fits.
        let max: Vec<f32> = max
            .iter()
            .map(|m| m.ceil() + 2. + TABLE_CELL_PADDING)
            .collect();
        let min: Vec<f32> = min
            .iter()
            .map(|m| m.max(8.).ceil() + 2. + TABLE_CELL_PADDING)
            .collect();
        let sum_max: f32 = max.iter().sum();
        let sum_min: f32 = min.iter().sum();
        if sum_max <= self.available {
            max
        } else if sum_min >= self.available {
            min
        } else {
            let share = (self.available - sum_min) / (sum_max - sum_min);
            max.iter()
                .zip(&min)
                .map(|(mx, mn)| (mn + (mx - mn) * share).floor())
                .collect()
        }
    }

    /// A raw table's `<caption>` with the table: centred across the
    /// table's width (or its own longest word, when that is wider), in the
    /// note's text at the body size, above the table or, under
    /// `caption-side: bottom`, below it (Obsidian 1.15.0, probe of
    /// 2026-11-15).
    fn captioned(
        &self,
        table: AnyElement,
        caption: &RichText,
        bottom: bool,
        table_width: f32,
        gap: Pixels,
    ) -> AnyElement {
        let (_, word) = self.cell_extent(caption, self.theme.base_font_size, false);
        let width = table_width.max(word.ceil() + 2.);
        let caption = div()
            .w(px(width))
            .flex_shrink_0()
            .text_center()
            .child(self.rich(caption))
            .into_any_element();
        let (first, second) = if bottom {
            (table, caption)
        } else {
            (caption, table)
        };
        div()
            .mb(gap)
            .flex()
            .flex_col()
            .items_start()
            .child(first)
            .child(second)
            .into_any_element()
    }

    /// A raw table whose cells span columns or rows: a grid with every cell
    /// placed where the table model puts it ([`super::model::NoteCell`]), columns sized
    /// the way `column_widths` sizes them from the cells that span one
    /// column, with a spanning cell's extra need shared over its columns,
    /// and rows as tall as their content (a cell spanning rows as tall as
    /// those rows together). The cells look like a Markdown table's; the
    /// first row is the header when the table has one. Never edited in
    /// place: a raw table is source in Live Preview.
    fn spanned_table(
        &self,
        header: &[RichText],
        rows: &[Vec<RichText>],
        extras: &HtmlTableExtras,
        font_size: f32,
        gap: Pixels,
    ) -> AnyElement {
        let t = self.theme;
        let columns = extras.columns.max(1);
        let has_header = !header.is_empty();
        let mut lines: Vec<&[RichText]> = Vec::with_capacity(rows.len() + 1);
        if has_header {
            lines.push(header);
        }
        lines.extend(rows.iter().map(Vec::as_slice));
        let row_count = lines.len();
        let bold_at = |r: usize| has_header && r == 0;
        // Content widths: one-column cells first, then each spanning cell's
        // shortfall shared evenly over its columns.
        let mut max = vec![0f32; columns];
        let mut min = vec![0f32; columns];
        let mut spanning = Vec::new();
        for (r, line) in lines.iter().enumerate() {
            let places = extras.places.get(r).map(Vec::as_slice).unwrap_or(&[]);
            for (cell, place) in line.iter().zip(places) {
                let (mx, mn) = self.cell_extent(cell, font_size, bold_at(r));
                if place.colspan == 1 {
                    max[place.col] = max[place.col].max(mx);
                    min[place.col] = min[place.col].max(mn);
                } else {
                    spanning.push((*place, mx, mn));
                }
            }
        }
        let between = 2. + TABLE_CELL_PADDING;
        for (place, mx, mn) in spanning {
            let cols = place.col..place.col + place.colspan;
            let n = place.colspan as f32;
            for (need, have) in [(mx, &mut max), (mn, &mut min)] {
                let room: f32 = have[cols.clone()].iter().sum::<f32>() + (n - 1.) * between;
                if need > room {
                    for w in &mut have[cols.clone()] {
                        *w += (need - room) / n;
                    }
                }
            }
        }
        let widths = self.fit_columns(&max, &min);
        let table_width: f32 = widths.iter().sum();
        let mut cells: Vec<AnyElement> = Vec::new();
        for (r, line) in lines.iter().enumerate() {
            let places = extras.places.get(r).map(Vec::as_slice).unwrap_or(&[]);
            for (cell, place) in line.iter().zip(places) {
                let width: f32 = widths[place.col..place.col + place.colspan].iter().sum();
                let last_col = place.col + place.colspan >= columns;
                let last_row = r + place.rowspan >= row_count;
                let head = bold_at(r);
                cells.push(
                    div()
                        .col_start(place.col as i16 + 1)
                        .col_end((place.col + place.colspan) as i16 + 1)
                        .row_start(r as i16 + 1)
                        .row_end((r + place.rowspan) as i16 + 1)
                        .w(px(width))
                        .px_2()
                        .py_1()
                        .when(!last_col, |d| d.border_r_1())
                        .when(!last_row, |d| d.border_b_1())
                        .border_color(if head && place.rowspan == 1 {
                            t.tokens.table_header_border_color
                        } else {
                            t.tokens.table_border_color
                        })
                        .when(head, |d| {
                            d.bg(t.tokens.table_header_background)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.tokens.table_header_color)
                        })
                        .map(|d| match place.align {
                            Alignment::Center => d.text_center(),
                            Alignment::Right => d.text_right(),
                            _ => d,
                        })
                        .child(self.rich(cell))
                        .into_any_element(),
                );
            }
        }
        // A zero-height row that pins every column to its width, so a column
        // only spanning cells reach is not left for the grid to guess.
        for (ix, w) in widths.iter().enumerate() {
            cells.push(
                div()
                    .col_start(ix as i16 + 1)
                    .col_end(ix as i16 + 2)
                    .row_start(row_count as i16 + 1)
                    .row_end(row_count as i16 + 2)
                    .w(px(*w))
                    .h(px(0.))
                    .into_any_element(),
            );
        }
        let table = div()
            .w(px(table_width + 2.))
            .flex_shrink_0()
            .grid()
            .grid_cols_max_content(columns as u16)
            .border_1()
            .border_color(t.tokens.table_border_color)
            .rounded_sm()
            .text_size(px(font_size))
            .children(cells)
            .into_any_element();
        match &extras.caption {
            Some(caption) => {
                self.captioned(table, caption, extras.caption_bottom, table_width + 2., gap)
            }
            None => div().mb(gap).flex().child(table).into_any_element(),
        }
    }

    fn blocks(&self, blocks: &[RBlock], tight: bool) -> Vec<AnyElement> {
        blocks.iter().map(|b| self.block(b, tight)).collect()
    }

    pub(crate) fn block(&self, block: &RBlock, tight: bool) -> AnyElement {
        let t = self.theme;
        let base = t.base_font_size;
        let style = self.style;
        let gap = if tight { px(0.) } else { px(base * style.gap) };
        match block {
            RBlock::Properties(entries) => self.properties(entries),
            RBlock::Paragraph(segments) => div()
                .mb(gap)
                .flex()
                .flex_col()
                .children(segments.iter().map(|s| self.segment(s)))
                .into_any_element(),
            RBlock::Heading { level, text, .. } => {
                let (size, weight, line_height) = style.heading(*level);
                let top = style.heading_top[(level.clamp(&1, &6) - 1) as usize];
                let upper;
                let text = if style.uppercase_headings {
                    upper = uppercased(text);
                    &upper
                } else {
                    text
                };
                div()
                    .mt(px(base * top))
                    .mb(px(base * style.heading_bottom))
                    .text_size(px(base * size))
                    .line_height(px(base * size * line_height))
                    .font_weight(FontWeight(weight))
                    .child(self.rich_at(text, base * size, base * size * line_height))
                    .into_any_element()
            }
            // `hr`: `--hr-color`.
            RBlock::ThematicBreak => div()
                .my(px(base * 1.5))
                .h(px(1.))
                .w_full()
                .bg(t.tokens.hr_color)
                .into_any_element(),
            RBlock::Code {
                id,
                language,
                text,
                copy,
                wrap,
                copyable,
            } => {
                // A ```mermaid fence is the diagram, with no band, no copy
                // button and the block's width to lay out in; an inline
                // `<svg>` leaves a few pixels under itself.
                if scoria_mermaid::is_mermaid(language.as_deref()) {
                    return div()
                        .mb(gap)
                        .w_full()
                        .pb(px(crate::mermaid::BOTTOM_GAP))
                        .child(crate::mermaid::block(text, t))
                        .into_any_element();
                }
                let id = *id;
                let (wrap, copyable) = (*wrap, *copyable);
                let payload = copy.clone();
                let on_copy = self.reading_host.map(|h| h.on_copy.clone());
                let copied = self.reading_host.is_some_and(|h| h.copied == Some(id));
                div()
                    .mb(gap)
                    .relative()
                    .group("code-block")
                    .bg(t.tokens.code_background)
                    .rounded_md()
                    .py_2()
                    .font_family(t.mono_font.clone())
                    .text_size(px(base * style.code_size))
                    .line_height(px(base * style.code_size * 1.5))
                    .child(
                        // Code keeps its columns: long lines scroll sideways
                        // -- except a raw `<pre>`, which wraps (observed).
                        div()
                            .id(("code", id))
                            .when(!wrap, |d| d.overflow_x_scroll())
                            .px_3()
                            .child(
                                div()
                                    .when(!wrap, |d| d.whitespace_nowrap())
                                    .child(code_text(text, language.as_deref(), t)),
                            ),
                    )
                    .when(copyable, |d| {
                        d.child(
                            // Obsidian draws no language name on a rendered
                            // block; the only thing on it is a copy button,
                            // and only while the block is hovered.
                            div()
                                .id(("copy-code", id))
                                .absolute()
                                .top_0()
                                .right_0()
                                .m(px(6.))
                                .px_2()
                                .py(px(6.))
                                .rounded_sm()
                                .invisible()
                                .group_hover("code-block", |s| s.visible())
                                .cursor_pointer()
                                .hover(|s| s.bg(t.tokens.background_secondary))
                                // `lucide-copy`, and `lucide-check` for as long
                                // as the check shows. A 16 px icon in this box
                                // is the 31.98 x 27.97 px button Obsidian paints.
                                .child(icon(
                                    if copied { "check" } else { "copy" },
                                    16.,
                                    t.tokens.text_muted,
                                ))
                                .on_click(move |_, _, cx| {
                                    // An empty fence's button writes nothing at
                                    // all -- a click on one in Obsidian left the
                                    // clipboard holding what it already had, so
                                    // an empty body is not copied as an empty
                                    // string. Whether its check still flashes is
                                    // unobserved; flashing one for a copy that
                                    // did not happen would be a lie, so it does
                                    // not.
                                    if payload.is_empty() {
                                        return;
                                    }
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        payload.clone(),
                                    ));
                                    if let Some(on_copy) = &on_copy {
                                        on_copy(id, cx);
                                    }
                                }),
                        )
                    })
                    .into_any_element()
            }
            // A raw `<details>`: the summary row folds the body, the way a
            // browser's does; `open` opens it, and a click flips it for the
            // session through the same toggle a callout uses.
            RBlock::Details {
                id,
                open,
                summary,
                body,
            } => {
                let id = *id;
                let flipped = self.toggled.contains(&id);
                let collapsed = *open == flipped;
                let on_toggle = self.on_toggle.clone();
                div()
                    .mb(gap)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(("details", id))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .block_mouse_except_scroll()
                            .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                on_toggle(id, cx)
                            })
                            .child(icon(
                                if collapsed {
                                    "chevron-right"
                                } else {
                                    "chevron-down"
                                },
                                14.,
                                t.tokens.text_muted,
                            ))
                            .child(div().flex_1().child(self.rich(summary))),
                    )
                    .when(!collapsed, |d| {
                        d.child(
                            div()
                                .pl(px(22.))
                                .flex()
                                .flex_col()
                                .children(self.blocks(body, false)),
                        )
                    })
                    .into_any_element()
            }
            RBlock::Html(text) => div()
                .mb(gap)
                .font_family(t.mono_font.clone())
                .text_size(px(base * 0.875))
                .text_color(t.tokens.text_muted)
                .child(SharedString::from(text.clone()))
                .into_any_element(),
            // A quote whose text runs right to left has its bar on the
            // right (`blockquote` is `dir="auto"`).
            RBlock::Quote(children) if blocks_rtl(children) => div()
                .mb(gap)
                .border_r_2()
                .border_color(t.tokens.interactive_accent)
                .pr_4()
                .flex()
                .flex_col()
                .children(self.blocks(children, false))
                .into_any_element(),
            RBlock::Quote(children) => div()
                .mb(gap)
                .border_l_2()
                .border_color(t.tokens.interactive_accent)
                .pl_4()
                .flex()
                .flex_col()
                .children(self.blocks(children, false))
                .into_any_element(),
            RBlock::Callout {
                kind,
                fold,
                title,
                children,
            } => {
                let color = t.callout_color(kind);
                let foldable = fold.is_some();
                let flipped = self.toggled.contains(&title.id);
                let collapsed = fold.unwrap_or(false) != flipped;
                let id = title.id;
                let on_toggle = self.on_toggle.clone();
                let mut bg = color;
                bg.a = if t.dark { 0.12 } else { 0.08 };
                div()
                    .mb(gap)
                    .bg(bg)
                    .border_l_4()
                    .border_color(color)
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(("callout", id))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            // Mouse-down rather than click, and blocking the
                            // mouse rather than letting it through: in Live
                            // Preview the editor's own window listener runs
                            // ahead of this element and would put the caret
                            // on the title line, which reveals the source
                            // and takes the widget — chevron and all — away
                            // before the button-up that a click needs. Scroll
                            // still falls through to the editor behind.
                            .when(foldable, |d| {
                                d.cursor_pointer()
                                    .block_mouse_except_scroll()
                                    .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                        on_toggle(id, cx)
                                    })
                            })
                            // The type's Lucide icon, in the callout's own
                            // colour, which is where Obsidian puts it and
                            // what Obsidian paints it (see [`callout_icon`]).
                            .child(icon(callout_icon(kind), 16., color))
                            .child(
                                div().flex_1().child(
                                    // Where the title holds a link the link
                                    // wins: Obsidian navigates and leaves the
                                    // fold alone, so the text keeps the
                                    // mouse-down to itself. The chevron and the
                                    // rest of the row still fold.
                                    match foldable && !title.links.is_empty() {
                                        true => div()
                                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .child(self.rich(title))
                                            .into_any_element(),
                                        false => self.rich(title).into_any_element(),
                                    },
                                ),
                            )
                            .when(foldable, |d| {
                                // Obsidian's `.callout-fold` holds
                                // `lucide-chevron-down` collapsed and
                                // expanded alike, turned a quarter turn when
                                // collapsed by something that is not a
                                // transform on that element;
                                // `chevron-right` is the same drawing
                                // already turned.
                                d.child(icon(
                                    if collapsed {
                                        "chevron-right"
                                    } else {
                                        "chevron-down"
                                    },
                                    16.,
                                    t.tokens.text_muted,
                                ))
                            }),
                    )
                    .when(!collapsed && !children.is_empty(), |d| {
                        d.child(
                            div()
                                .mt_2()
                                .flex()
                                .flex_col()
                                .children(self.blocks(children, false)),
                        )
                    })
                    .into_any_element()
            }
            RBlock::List { tight, items } => div()
                .mb(gap)
                .flex()
                .flex_col()
                .children(items.iter().map(|item| self.item(item, *tight)))
                .into_any_element(),
            RBlock::Table {
                alignments,
                header,
                rows,
                spans,
                html,
            } => {
                let font_size = base * 0.9375;
                if let Some(extras) = html.as_deref().filter(|e| !e.places.is_empty()) {
                    return self.spanned_table(header, rows, extras, font_size, gap);
                }
                let caption = html
                    .as_deref()
                    .and_then(|e| e.caption.as_ref().map(|c| (c, e.caption_bottom)));
                let host = self.table_host;
                // The column holding the open cell measures the text in
                // hand, so it grows as the cell is typed into.
                let open = host
                    .and_then(|h| h.cell.as_ref())
                    .and_then(|c| Some((c.position(spans)?, &c.field)));
                let editing = open.map(|((_, ix), f)| (ix, f.text.as_str()));
                let columns = self.column_widths(header, rows, font_size, editing);
                let table_width: f32 = columns.iter().sum();
                // A table is named by where its first cell starts, which is
                // what the handles' actions carry back.
                let table_id = spans.first().and_then(|r| r.first()).map(|s| s.start);
                let handles = host.is_some() && table_id.is_some() && !header.is_empty();
                let last_row = rows.len();
                let last_col = columns.len().saturating_sub(1);
                let accent = t.tokens.interactive_accent;
                let selected = host
                    .and_then(|h| h.select)
                    .filter(|s| Some(s.table) == table_id);
                let dragging = host
                    .and_then(|h| h.drag)
                    .filter(|d| Some(d.table) == table_id);
                // `row` is 0 for the header, so the span of every cell is
                // where the model put it.
                let cell = |text: &RichText, row: usize, ix: usize, head: bool| -> AnyElement {
                    let align = alignments.get(ix).copied().unwrap_or(Alignment::None);
                    let width = columns.get(ix).copied().unwrap_or(80.);
                    let span = spans.get(row).and_then(|r| r.get(ix)).cloned();
                    // The cell being typed into shows the text in hand with
                    // a caret, the way a property row's field does.
                    let editing = open.filter(|(at, _)| *at == (row, ix)).map(|(_, f)| f);
                    // A cell that can be clicked into leaves a press on one
                    // of its links to the link.
                    *self.cell_press.borrow_mut() = match (host, &span, editing) {
                        (Some(host), Some(_), None) => Some(CellPress {
                            link: Rc::new(Cell::new(false)),
                            on_action: host.on_action.clone(),
                        }),
                        _ => None,
                    };
                    // `th` and `td`: `--table-border-width` lines in
                    // `--table-border-color`, the header in
                    // `--table-header-color` at `--table-header-weight`
                    // (600) on `--table-header-background`, which is
                    // transparent (probe of 2026-11-02, `preview.th`).
                    let mut drawn = div()
                        .id((
                            "table-cell",
                            span.as_ref().map(|s| s.start).unwrap_or(row * 4096 + ix),
                        ))
                        .relative()
                        .w(px(width))
                        .flex_shrink_0()
                        .px_2()
                        .py_1()
                        // A line between columns only: the table's own border
                        // is the last column's right edge, and a cell border
                        // as well would draw it twice.
                        .when(ix != last_col, |d| d.border_r_1())
                        .border_color(t.tokens.table_border_color)
                        .when(head, |d| {
                            d.font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.tokens.table_header_color)
                        })
                        .map(|d| match align {
                            Alignment::Center => d.text_center(),
                            Alignment::Right => d.text_right(),
                            _ => d,
                        })
                        .map(|d| match editing {
                            Some(field) => d.child(self.property_field(field, false)),
                            None => d.child(self.rich(text)),
                        });
                    // What the cell's links told it of the press, if any.
                    let link_press = self.cell_press.borrow_mut().take().map(|p| p.link);
                    if handles {
                        let id = table_id.unwrap_or(0);
                        let host = host.expect("handles are only drawn with a host");
                        // The selected row or column: an accent outline and
                        // a tint over each of its cells (probe of 2026-11-08).
                        if let Some(sel) = selected {
                            let hit = match sel.axis {
                                TableAxis::Row => sel.index == row,
                                TableAxis::Col => sel.index == ix,
                            };
                            if hit {
                                let mut tint = accent;
                                tint.a = 0.15;
                                let mut over = div()
                                    .absolute()
                                    .top(px(-1.))
                                    .left(px(-1.))
                                    .right(px(-1.))
                                    .bottom(px(-1.))
                                    .bg(tint)
                                    .border_color(accent);
                                over = match sel.axis {
                                    TableAxis::Row => over
                                        .border_t_2()
                                        .border_b_2()
                                        .when(ix == 0, |d| d.border_l_2())
                                        .when(ix == last_col, |d| d.border_r_2()),
                                    TableAxis::Col => over
                                        .border_l_2()
                                        .border_r_2()
                                        .when(row == 0, |d| d.border_t_2())
                                        .when(row == last_row, |d| d.border_b_2()),
                                };
                                drawn = drawn.child(over);
                            }
                        }
                        // The gap a held line would land in: a thick accent
                        // bar along the edge of the row or column it is
                        // over, on the side the pointer is.
                        if let Some(drag) = dragging {
                            if let Some((at, after)) = drag.target {
                                let on_it = match drag.axis {
                                    TableAxis::Row => at == row,
                                    TableAxis::Col => at == ix,
                                };
                                if on_it {
                                    let bar = div().absolute().bg(accent);
                                    drawn = drawn.child(match (drag.axis, after) {
                                        (TableAxis::Row, false) => {
                                            bar.top(px(-2.)).left(px(0.)).right(px(0.)).h(px(4.))
                                        }
                                        (TableAxis::Row, true) => {
                                            bar.bottom(px(-2.)).left(px(0.)).right(px(0.)).h(px(4.))
                                        }
                                        (TableAxis::Col, false) => {
                                            bar.left(px(-2.)).top(px(0.)).bottom(px(0.)).w(px(4.))
                                        }
                                        (TableAxis::Col, true) => {
                                            bar.right(px(-2.)).top(px(0.)).bottom(px(0.)).w(px(4.))
                                        }
                                    });
                                }
                            }
                        }
                        // A handle is held over the table, or past it. One cell
                        // per line answers for it: a column's header cell, a
                        // row's first cell. The gap is the half of the line the
                        // pointer is over, and a pointer beyond either end of
                        // the table takes the nearest edge, so the bar keeps
                        // following it out of the table.
                        let over = host.on_action.clone();
                        drawn = drawn.on_drag_move(
                            move |event: &DragMoveEvent<TableLineDrag>, window, cx| {
                                let drag = event.drag(cx).clone();
                                if drag.table != id {
                                    return;
                                }
                                let at = event.event.position;
                                let b = event.bounds;
                                let target = match drag.axis {
                                    TableAxis::Row if ix == 0 => {
                                        if row == 0 && at.y < b.top() {
                                            Some((0, false))
                                        } else if row == last_row && at.y >= b.bottom() {
                                            Some((last_row, true))
                                        } else if at.y >= b.top() && at.y < b.bottom() {
                                            Some((row, at.y > b.center().y))
                                        } else {
                                            None
                                        }
                                    }
                                    TableAxis::Col if row == 0 => {
                                        if ix == 0 && at.x < b.left() {
                                            Some((0, false))
                                        } else if ix == last_col && at.x >= b.right() {
                                            Some((last_col, true))
                                        } else if at.x >= b.left() && at.x < b.right() {
                                            Some((ix, at.x > b.center().x))
                                        } else {
                                            None
                                        }
                                    }
                                    _ => None,
                                };
                                if let Some((index, after)) = target {
                                    over(
                                        TableAction::DragOver {
                                            table: id,
                                            axis: drag.axis,
                                            from: drag.from,
                                            index,
                                            after,
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            },
                        );
                        // The handles: a grip above each column and left of
                        // each row, there to be hovered (opacity 0 until
                        // then), pressed to select the line and dragged to
                        // move it. The row handle of the header sits with
                        // the first column's.
                        let make = |axis: TableAxis, index: usize| -> AnyElement {
                            let held = dragging.is_some_and(|d| d.axis == axis && d.from == index);
                            let chosen =
                                selected.is_some_and(|s| s.axis == axis && s.index == index);
                            let act = host.on_action.clone();
                            let drag = TableLineDrag {
                                table: id,
                                axis,
                                from: index,
                            };
                            let base = div()
                                .id(match axis {
                                    TableAxis::Col => ("table-col-handle", id * 64 + index),
                                    TableAxis::Row => ("table-row-handle", id * 64 + index),
                                })
                                .absolute()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor(if held {
                                    CursorStyle::ClosedHand
                                } else {
                                    CursorStyle::OpenHand
                                })
                                .opacity(if held || chosen { 1. } else { 0. })
                                .hover(|s| s.opacity(1.))
                                .when(held, |d| d.bg(accent))
                                .child(icon(
                                    match axis {
                                        TableAxis::Col => "grip-horizontal",
                                        TableAxis::Row => "grip-vertical",
                                    },
                                    14.,
                                    if held {
                                        gpui::white()
                                    } else {
                                        t.tokens.text_faint
                                    },
                                ));
                            let base = match axis {
                                TableAxis::Col => base
                                    .top(px(-14.))
                                    .left(px(0.))
                                    .w_full()
                                    .h(px(14.))
                                    .rounded_tl(px(4.))
                                    .rounded_tr(px(4.)),
                                TableAxis::Row => base
                                    .left(px(-14.))
                                    .top(px(0.))
                                    .h_full()
                                    .w(px(14.))
                                    .rounded_tl(px(4.))
                                    .rounded_bl(px(4.)),
                            };
                            base.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cx.stop_propagation();
                                act(
                                    TableAction::Select {
                                        table: id,
                                        axis,
                                        index,
                                    },
                                    window,
                                    cx,
                                );
                            })
                            .on_drag(drag, |_, _, _, cx: &mut App| -> Entity<TableGhost> {
                                cx.new(|_| TableGhost)
                            })
                            .into_any_element()
                        };
                        if head {
                            drawn = drawn.child(make(TableAxis::Col, ix));
                        }
                        if ix == 0 {
                            drawn = drawn.child(make(TableAxis::Row, row));
                        }
                    }
                    // A cell is clicked into, the way a property row is; a
                    // press on a link in it is the link's. A right press
                    // names the cell before anything acts on it, so the
                    // menu that follows has the table's rows.
                    match (host, span) {
                        (Some(host), Some(span)) => {
                            let on_action = host.on_action.clone();
                            let on_menu = host.on_action.clone();
                            drawn
                                .cursor_text()
                                .capture_any_mouse_down(move |event, window, cx| {
                                    let cell = table_id.map(|first| (first, row, ix));
                                    if let (MouseButton::Right, Some(cell)) = (event.button, cell) {
                                        let position = event.position;
                                        on_menu(TableAction::Menu { cell, position }, window, cx);
                                    }
                                })
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    let cell = table_id.map(|first| (first, row, ix));
                                    let span = span.clone();
                                    if link_press.as_ref().is_some_and(|p| p.replace(false)) {
                                        on_action(TableAction::LinkPress, window, cx);
                                        return;
                                    }
                                    on_action(TableAction::Edit { span, cell }, window, cx);
                                })
                                .into_any_element()
                        }
                        _ => drawn.into_any_element(),
                    }
                };
                // The "+" bars (probe of 2026-11-08): "Add row below", a
                // 16 px strip as wide as the table under its last row, and
                // "Add column to the right", a 16 px strip as tall as the
                // table past its last column, each with a `plus` centred in
                // it and invisible until hovered. A click appends an empty
                // padded line there. They sit in the table's margin, so the
                // outer box is the one they are placed against.
                let plus = |axis: TableAxis| -> Option<AnyElement> {
                    let host = host.filter(|_| handles)?;
                    let id = table_id?;
                    let act = host.on_action.clone();
                    let base = div()
                        .id(match axis {
                            TableAxis::Row => ("table-row-btn", id),
                            TableAxis::Col => ("table-col-btn", id),
                        })
                        .absolute()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .hover(|s| s.opacity(1.))
                        .child(icon("plus", 16., t.tokens.text_faint));
                    let base = match axis {
                        TableAxis::Row => base
                            .left(px(0.))
                            .bottom(px(-16.))
                            .w(px(table_width))
                            .h(px(16.))
                            .cursor(CursorStyle::ResizeDown),
                        TableAxis::Col => base
                            .top(px(0.))
                            .left(px(table_width))
                            .h_full()
                            .w(px(16.))
                            .cursor(CursorStyle::ResizeRight),
                    };
                    Some(
                        base.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            act(TableAction::Append { table: id, axis }, window, cx);
                        })
                        .into_any_element(),
                    )
                };
                // The table is as wide as its columns, like an HTML table.
                let table = div()
                    .when(caption.is_none(), |d| d.mb(gap))
                    .relative()
                    .flex()
                    .flex_row()
                    .children(plus(TableAxis::Row))
                    .children(plus(TableAxis::Col))
                    .child({
                        let laid_out = host.map(|h| h.rows.clone());
                        let grid = div()
                            .when_some(laid_out, |d, slot| {
                                d.on_children_prepainted(move |rows, _, _| {
                                    *slot.borrow_mut() = rows;
                                })
                            })
                            .w(px(table_width))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .border_1()
                            .border_color(t.tokens.table_border_color)
                            .rounded_sm()
                            .text_size(px(font_size))
                            // A raw `<table>` with neither `<thead>` nor a
                            // row of `<th>` has no header row to draw.
                            .when(!header.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .bg(t.tokens.table_header_background)
                                        .border_b_1()
                                        .border_color(t.tokens.table_header_border_color)
                                        .children(
                                            header
                                                .iter()
                                                .enumerate()
                                                .map(|(i, c)| cell(c, 0, i, true)),
                                        ),
                                )
                            })
                            .children(rows.iter().enumerate().map(|(ri, row)| {
                                div()
                                    .flex()
                                    .flex_row()
                                    .when(ri + 1 < rows.len(), |d| {
                                        d.border_b_1().border_color(t.tokens.table_border_color)
                                    })
                                    .children(
                                        row.iter()
                                            .enumerate()
                                            .map(|(i, c)| cell(c, ri + 1, i, false)),
                                    )
                            }));
                        // The release is the editor's to see, wherever it is.
                        grid.into_any_element()
                    })
                    .into_any_element();
                match caption {
                    Some((caption, bottom)) => {
                        self.captioned(table, caption, bottom, table_width, gap)
                    }
                    None => table,
                }
            }
            RBlock::Math(text) => self.math_block(text, gap),
            // What a plugin's code-block processor made of a fence: its
            // blocks keep their own gaps, as an embedded note's do.
            RBlock::Processed(blocks) => div()
                .flex()
                .flex_col()
                .children(self.blocks(blocks, tight))
                .into_any_element(),
            RBlock::ProcessorError { source, message } => div()
                .mb(gap)
                .bg(t.tokens.code_background)
                .rounded_md()
                .py_2()
                .px_3()
                .flex()
                .flex_col()
                .gap_1()
                .text_color(math::error_color())
                .child(SharedString::from(message.clone()))
                .child(
                    div()
                        .font_family(t.mono_font.clone())
                        .text_size(px(base * style.code_size))
                        .line_height(px(base * style.code_size * 1.5))
                        .child(SharedString::from(source.clone())),
                )
                .into_any_element(),
            RBlock::Footnotes(notes) => div()
                .mt(px(base * 2.))
                .pt(px(base))
                .border_t_1()
                .border_color(t.tokens.background_modifier_border)
                .text_size(px(base * 0.875))
                .flex()
                .flex_col()
                .children(notes.iter().map(|(n, blocks)| {
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            div()
                                .w(px(28.))
                                .flex_shrink_0()
                                .text_color(t.tokens.text_muted)
                                .child(SharedString::from(format!("{n}."))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .children(self.blocks(blocks, true)),
                        )
                }))
                .into_any_element(),
        }
    }

    fn item(&self, item: &RItem, tight: bool) -> AnyElement {
        let t = self.theme;
        let k = &t.tokens;
        let base = t.base_font_size;
        let marker: AnyElement = match (item.task, item.number) {
            (Some(c), _) => {
                let checked = c != ' ';
                // Obsidian's checkbox: a `--checkbox-border-color` line (the
                // faint text colour) until checked, then `--checkbox-color`
                // (the interactive accent) with the mark in
                // `--checkbox-marker-color` (probe of 2026-11-02,
                // `preview.task.checkbox`).
                let check = div()
                    .w(px(16.))
                    .h(px(16.))
                    .mt(px(base * 0.3))
                    .rounded_sm()
                    .border_1()
                    .border_color(if checked {
                        k.checkbox_color
                    } else {
                        k.checkbox_border_color
                    })
                    .when(checked, |d| d.bg(k.checkbox_color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.))
                    .text_color(k.checkbox_marker_color)
                    .when(checked, |d| d.child("✓"));
                // Clicking the box rewrites its line, the way it does in
                // Live Preview. An item that came out of an embed has no
                // marker and stays inert: those bytes are another file's.
                match (self.reading_host, item.marker) {
                    (Some(host), Some(marker)) => {
                        let on_task = host.on_task.clone();
                        check
                            .id(("task", marker.line))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| on_task(marker, cx))
                            .into_any_element()
                    }
                    _ => check.into_any_element(),
                }
            }
            // `li::marker`: `--list-marker-color`, the faint text colour.
            (None, Some(n)) => div()
                .text_color(k.list_marker_color)
                .child(SharedString::from(format!("{n}.")))
                .into_any_element(),
            (None, None) => div()
                .text_color(k.list_marker_color)
                .child("•")
                .into_any_element(),
        };
        let done = item.task.is_some_and(|c| c != ' ');
        // An item whose text runs right to left has its marker on the right
        // (Obsidian's `li` is `dir="auto"`).
        let rtl = blocks_rtl(&item.children);
        // `showIndentGuide`: a line down a nested list, under this item's
        // marker (`--indentation-guide-color`, 1 px, from the item's first
        // line to its end; Obsidian 1.15.0 drew it on the nested `ul`, at
        // the parent's bullet).
        let guide = (self.chrome.indent_guides
            && item
                .children
                .iter()
                .any(|b| matches!(b, RBlock::List { .. })))
        .then(|| {
            let line = div()
                .absolute()
                .top(px(base * 1.5))
                .bottom_0()
                .w(px(1.))
                .bg(k.indentation_guide_color);
            // The marker's middle: 3 px in from the column's inner edge,
            // across the 8 px gap.
            if rtl {
                line.right(px(-11.))
            } else {
                line.left(px(-11.))
            }
        });
        div()
            .flex()
            .when(rtl, |d| d.flex_row_reverse())
            .when(!rtl, |d| d.flex_row())
            .gap_2()
            .when(!tight, |d| d.mb(px(base * 0.4)))
            .child(
                div()
                    .min_w(px(22.))
                    .flex_shrink_0()
                    .flex()
                    .when(rtl, |d| d.justify_start())
                    .when(!rtl, |d| d.justify_end())
                    .child(marker),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    // Obsidian's default theme dims a done task
                    // (`--checklist-done-color`) and strikes it through
                    // (`--checklist-done-decoration`).
                    .when(done, |d| {
                        d.text_color(k.checklist_done_color).line_through()
                    })
                    .relative()
                    .children(guide)
                    .children(self.blocks(&item.children, tight)),
            )
            .into_any_element()
    }

    fn segment(&self, segment: &Segment) -> AnyElement {
        match segment {
            Segment::Text(text) => self.rich(text),
            Segment::Embed(embed) => self.embed(embed),
            // Display math inside a paragraph is a block of its own; the
            // paragraph's own gap follows the paragraph, not this.
            Segment::Math(tex) => self.math_block(tex, px(0.)),
        }
    }

    /// `$$...$$`: the formula typeset in display style, centred, at the
    /// body size, and wide formulas scroll sideways rather than wrap, as
    /// MathJax's display container does. A formula that does not parse
    /// shows its source in the error red, the way MathJax's error output
    /// does.
    fn math_block(&self, tex: &str, gap: Pixels) -> AnyElement {
        let t = self.theme;
        let base = t.base_font_size;
        let tex = tex.trim();
        match math::typeset(tex, true) {
            Ok(formula) => div()
                .id(ElementId::Name(format!("math-block:{tex}").into()))
                .mb(gap)
                .py(px(base * 0.5))
                .w_full()
                .overflow_x_scroll()
                .flex()
                .flex_row()
                .child(div().mx_auto().flex_shrink_0().child(FormulaElement::new(
                    formula,
                    px(base),
                    t.tokens.text_normal,
                )))
                .into_any_element(),
            Err(_) => div()
                .mb(gap)
                .py(px(base * 0.5))
                .text_color(math::error_color())
                .text_center()
                .child(SharedString::from(tex.to_string()))
                .into_any_element(),
        }
    }

    fn embed(&self, embed: &Embed) -> AnyElement {
        let t = self.theme;
        let base = t.base_font_size;
        match &embed.kind {
            EmbedKind::Image(path) => {
                let mut image = img(path.clone())
                    .max_w_full()
                    .object_fit(ObjectFit::Contain);
                if let Some(w) = embed.width {
                    image = image.w(px(w));
                }
                if let Some(h) = embed.height {
                    image = image.h(px(h));
                }
                div().my_1().child(image).into_any_element()
            }
            // `![alt|60x30](https://...)`: fetched through the app's HTTP
            // client (`remote.rs`) and drawn at its own size or the hint's,
            // `|60x30` filling exactly that box the way the `<img>`'s width
            // and height attributes do. Nothing is reserved while it loads,
            // and a failed load is the alt text, as tall as a line of text:
            // Chromium's broken `<img>` showing its alt, less the
            // broken-image glyph (observed: a 404 measures the alt's own box
            // at the line height).
            EmbedKind::Remote(url) => {
                let alt = SharedString::from(embed.alt.clone());
                let failed = url.clone();
                let mut image = img(SharedUri::from(url.clone()))
                    .max_w_full()
                    .object_fit(ObjectFit::Fill)
                    .with_fallback(move || {
                        crate::remote::record_failure(&failed);
                        div().child(alt.clone()).into_any_element()
                    });
                if let Some(w) = embed.width {
                    image = image.w(px(w));
                }
                if let Some(h) = embed.height {
                    image = image.h(px(h));
                }
                div().my_1().child(image).into_any_element()
            }
            EmbedKind::Note {
                path,
                title,
                blocks,
            } => {
                let on_link = self.on_link.clone();
                let link = embed.link.clone();
                div()
                    .my_2()
                    .border_1()
                    .border_color(t.tokens.background_modifier_border)
                    .rounded_md()
                    .px_4()
                    .py_3()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(("embed-title", path.len() + title.len()))
                            .mb_2()
                            .text_size(px(base * 0.75))
                            .text_color(t.tokens.text_muted)
                            .cursor_pointer()
                            .hover(|s| s.text_color(t.tokens.link_color))
                            .on_click(move |_, window, cx| {
                                on_link(LinkTarget::Internal(link.clone()), window, cx)
                            })
                            .child(SharedString::from(format!("↗ {title}"))),
                    )
                    .children(self.blocks(blocks, false))
                    .into_any_element()
            }
            // `![[x.base]]`: the live view the host's registry holds for
            // this embed, drawn whole -- toolbar, panels, rows -- in a box
            // with no border, title or padding, as tall as its content and
            // clipped at the note's edge when its table is wider (observed,
            // see `bases::embed`). A host with no registry draws the box
            // with the base's name, which opens the base.
            EmbedKind::Base(base) => {
                let live = self.embeds.and_then(|(host, views)| views.get(host, base));
                match live {
                    Some(view) => div()
                        .w_full()
                        .overflow_hidden()
                        .child(view)
                        .into_any_element(),
                    None => {
                        let on_link = self.on_link.clone();
                        let open: crate::bases::embed::OpenPath =
                            Rc::new(move |path: &str, window: &mut Window, cx: &mut App| {
                                on_link(LinkTarget::Internal(path.to_string()), window, cx)
                            });
                        crate::bases::embed::render_fallback(base, t, open)
                    }
                }
            }
            // `![[x.pdf]]`: the pages are drawn by `pdf::embed`, which asks
            // the document cache for them when it is painted; the model
            // carried only the path and the subpath. A click opens the file
            // by vault path, as every other embed's target is opened.
            EmbedKind::Pdf(pdf) => {
                let on_link = self.on_link.clone();
                let open: crate::pdf::embed::OpenPath =
                    Rc::new(move |path: &str, window: &mut Window, cx: &mut App| {
                        on_link(LinkTarget::Internal(path.to_string()), window, cx)
                    });
                crate::pdf::embed::render(pdf, t, self.available, open)
            }
            // `![[x.canvas]]`: the minimap under the name (`canvas::minimap`),
            // and a click anywhere on it opens the canvas.
            EmbedKind::Canvas(canvas) => {
                let on_link = self.on_link.clone();
                let open: crate::canvas::minimap::OpenPath =
                    Rc::new(move |path: &str, window: &mut Window, cx: &mut App| {
                        on_link(LinkTarget::Internal(path.to_string()), window, cx)
                    });
                crate::canvas::minimap::render(canvas, t, self.available, open)
            }
            // `![[x.mp3]]`: the player; `![[x.mp4]]`: Scoria's card (`media`).
            EmbedKind::Audio(media) => crate::media::audio(media, self.media_host, t),
            EmbedKind::Video(media) => crate::media::video(media, t),
            // A missing canvas is offered for creation, as a missing note is
            // (observed: `“Missing.canvas” is not created yet. Click to
            // create.`, `file-embed mod-empty`; `![[Nope]]` measured on
            // 1.15.1 in a paragraph, a heading, a cell, a callout's title,
            // a list item, a quote and a footnote: the same centred box in
            // each, [[Specification#Note embeds in headings, cells, callout titles and beside text, Obsidian 1.15.1]]).
            // A note that is there with a heading or a block that is not
            // was not probed and keeps the line below.
            EmbedKind::Missing if missing_is_offered(&embed.link) => {
                let on_link = self.on_link.clone();
                let link = embed.link.clone();
                div()
                    .id(SharedString::from(format!("embed-missing:{}", embed.link)))
                    .my_1()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(t.tokens.background_modifier_hover)
                    .text_size(px(14.))
                    .text_color(t.tokens.text_muted)
                    .text_center()
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        on_link(LinkTarget::Internal(link.clone()), window, cx)
                    })
                    .child(SharedString::from(format!(
                        "\u{201c}{}\u{201d} is not created yet. Click to create.",
                        embed.link
                    )))
                    .into_any_element()
            }
            // A missing attachment is Obsidian's `file-embed
            // mod-empty-attachment` box (observed on `![[missing.pdf]]`,
            // `tools/obsidian-probe/results/2026-10-26-pdf.json` s08): a
            // block padded 8 px with an 8 px radius on the alternate
            // ground, 14 px muted text saying `“missing.pdf” could not be
            // found.` A missing note keeps the shell's own line.
            EmbedKind::Missing
                if FileKind::from_path(scoria_markdown::parse_linktext(&embed.link).path)
                    != FileKind::Markdown =>
            {
                div()
                    .my_1()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(t.tokens.background_modifier_hover)
                    .text_size(px(14.))
                    .text_color(t.tokens.text_muted)
                    .child(SharedString::from(format!(
                        "\u{201c}{}\u{201d} could not be found.",
                        embed.link
                    )))
                    .into_any_element()
            }
            EmbedKind::Missing => div()
                .my_1()
                .text_color(t.tokens.text_muted)
                .italic()
                .child(SharedString::from(format!("{}: file not found", embed.alt)))
                .into_any_element(),
            EmbedKind::Unsupported(kind) => {
                let on_link = self.on_link.clone();
                let link = embed.link.clone();
                div()
                    .id(("embed-file", embed.link.len()))
                    .my_1()
                    .text_color(t.tokens.link_color)
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        on_link(LinkTarget::Internal(link.clone()), window, cx)
                    })
                    .child(SharedString::from(format!("{} ({kind:?})", embed.alt)))
                    .into_any_element()
            }
            EmbedKind::TooDeep => div()
                .my_1()
                .text_color(t.tokens.text_muted)
                .italic()
                .child(SharedString::from(format!(
                    "{}: embed nested too deep",
                    embed.alt
                )))
                .into_any_element(),
        }
    }

    /// The properties block: a foldable "Properties" heading and one row per
    /// property, each with its type glyph, its key and its value. Links and
    /// tags inside a value are clickable. With a [`PropertiesHost`] whose
    /// rows edit (Live Preview, the File properties pane, the reading view)
    /// a key or value opens a field, the type icon its menu, and "Add
    /// property" ends the block. Without one the rows are not editable, bar
    /// a list pill's remove control when [`ReadingHost::on_remove_item`]
    /// takes it.
    pub(crate) fn properties(&self, entries: &[Property]) -> AnyElement {
        let t = self.theme;
        let base = t.base_font_size;
        let host = self.properties_host;
        let hidden = host.is_some_and(|h| h.mode == PropertiesInDocument::Hidden)
            || self
                .reading_host
                .is_some_and(|h| h.properties == PropertiesInDocument::Hidden);
        if hidden {
            // "Hide" in `propertiesInDocument`: the YAML stays in the file,
            // and neither the editor nor the rendered text shows it.
            return div().into_any_element();
        }
        let heading = host.is_none_or(|h| h.heading);
        let folded = heading && self.toggled.contains(&PROPERTIES_FOLD_ID);
        let mut next_id = PROPERTY_ID_BASE;
        let vault_types = host.and_then(|h| h.vault_types.as_ref());
        let rows = crate::properties::rows(
            entries,
            |key| crate::properties::drawn_type(key, entries, self.property_types, vault_types),
            &mut next_id,
        );
        let on_toggle = self.on_toggle.clone();
        let add = self.row_actions();
        // `.metadata-container`: `--text-muted` inside a
        // `--metadata-border-color` line; its "Properties" title is
        // `--text-normal` at `--font-medium` (probe of 2026-11-02).
        div()
            .mb(px(base * 1.2))
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(t.tokens.metadata_border_color)
            .pb(px(base * 0.6))
            .text_size(px(base * 0.875))
            .when(!heading, |d| d.mb_0().border_b_0())
            .when(heading, |d| {
                d.child(
                    div()
                        .id("properties-heading")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .py_1()
                        .cursor_pointer()
                        .text_color(t.tokens.text_normal)
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(if folded {
                            "\u{25b8}"
                        } else {
                            "\u{25be}"
                        }))
                        .child(SharedString::from("Properties"))
                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                            on_toggle(PROPERTIES_FOLD_ID, cx);
                        }),
                )
            })
            .when(!folded, |d| {
                d.children(rows.into_iter().map(|row| self.property_row(row)))
            })
            .when_some(
                host.and_then(|h| h.field.clone())
                    .filter(|f| f.target == Target::New && !folded),
                |d, field| {
                    // The row "Add file property" opened: a key field with
                    // nothing written to the note behind it yet.
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .py_1()
                            .child(
                                div()
                                    .w(px(base))
                                    .flex_shrink_0()
                                    .text_color(t.tokens.text_faint)
                                    .child(SharedString::from("T")),
                            )
                            .child(self.suggesting_field(&field, false)),
                    )
                },
            )
            .when_some(
                add.filter(|_| {
                    !folded
                        && !host.is_some_and(|h| {
                            h.field.as_ref().is_some_and(|f| f.target == Target::New)
                        })
                }),
                |d, on_action| {
                    // The row Obsidian's "Add file property" opens. Nothing is
                    // written until it is named.
                    d.child(
                        div()
                            .id("properties-add")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .py_1()
                            .cursor_pointer()
                            .text_color(t.tokens.text_faint)
                            .child(SharedString::from("+"))
                            .child(SharedString::from("Add property"))
                            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                on_action(PropertyAction::AddRow, window, cx);
                            }),
                    )
                },
            )
            .into_any_element()
    }

    /// A properties field with its suggestion list hung under it, 5 px
    /// below as Obsidian hangs its own (a name field ending at y 511.5 had
    /// the list at 516.5). The list is drawn over whatever follows, and is
    /// kept inside the window: where there is no room under the field it
    /// goes above it ([`crate::suggest::hang`]), so that the field stays in
    /// sight.
    fn suggesting_field(&self, field: &Field, wide: bool) -> AnyElement {
        let input = self.property_field(field, wide);
        let Some((host, list)) = self
            .properties_host
            .and_then(|h| Some((h, h.suggest.as_ref()?)))
        else {
            return input;
        };
        let pick = host.on_action.clone();
        let point = host.on_action.clone();
        let wheel = host.on_action.clone();
        let popup = crate::suggest::render_property_list(
            list,
            self.theme,
            Rc::new(move |index, window, cx| {
                pick(PropertyAction::PickSuggestion { index }, window, cx)
            }),
            Rc::new(move |index, window, cx| {
                point(PropertyAction::PointSuggestion { index }, window, cx)
            }),
            Rc::new(move |dy, window, cx| {
                wheel(PropertyAction::ScrollSuggestions { dy }, window, cx)
            }),
        );
        div()
            .relative()
            .flex()
            .flex_row()
            .when(wide, |d| d.flex_1())
            .min_w_0()
            .child(input)
            .child(crate::suggest::hung(popup))
            .into_any_element()
    }

    /// The caret-bearing field a row shows while it is being typed into.
    fn property_field(&self, field: &Field, wide: bool) -> AnyElement {
        let t = self.theme;
        let before = &field.text[..field.cursor];
        let after = &field.text[field.cursor..];
        let caret = field.caret.clone();
        div()
            .flex()
            .flex_row()
            .items_center()
            .when(wide, |d| d.flex_1())
            .min_w_0()
            .px_1()
            .rounded_sm()
            .bg(t.tokens.background_modifier_hover)
            .child(SharedString::from(before.to_string()))
            .child(
                div()
                    .w(px(1.))
                    .h(px(t.base_font_size))
                    .when(self.caret_shown, |d| d.bg(t.tokens.interactive_accent))
                    .flex_shrink_0()
                    // The input method puts its candidate window here.
                    .child(
                        canvas(move |bounds, _, _| caret.set(bounds), |_, _, _, _| {}).size_full(),
                    ),
            )
            .child(SharedString::from(after.to_string()))
            .into_any_element()
    }

    fn property_row(&self, row: crate::properties::Row) -> AnyElement {
        let t = self.theme;
        let base = t.base_font_size;
        let host = self.properties_host;
        // The type menu opens under the row rather than beside it, so a
        // narrow column (the File properties pane) keeps the value's width.
        let menu = host
            .filter(|h| h.menu.as_deref() == Some(row.key.as_str()))
            .map(|h| self.property_type_menu(&row, h));
        let line = div()
            .flex()
            .flex_row()
            .items_start()
            .gap_2()
            .py_1()
            .child(
                // The type glyph and the key share the left column, as the
                // properties UI lays them out.
                div()
                    .w(px(160.))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .text_color(t.tokens.text_muted)
                    .child({
                        // Obsidian's own icon for the type, the one the
                        // All properties pane draws.
                        let glyph = div().w(px(base)).flex_shrink_0().child(crate::assets::icon(
                            crate::panes::property_icon(Some(row.ty)),
                            base,
                            t.tokens.text_faint,
                        ));
                        match self.row_actions() {
                            Some(on_action) => {
                                let key = row.key.clone();
                                glyph
                                    .id(("property-type", row.id))
                                    .cursor_pointer()
                                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                        on_action(
                                            PropertyAction::OpenTypeMenu { key: key.clone() },
                                            window,
                                            cx,
                                        );
                                    })
                                    .into_any_element()
                            }
                            None => glyph.into_any_element(),
                        }
                    })
                    .child(match self.open_field(&row, Part::Key) {
                        Some(field) => self.suggesting_field(field, true),
                        None => {
                            let cell = div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .overflow_hidden()
                                .child(SharedString::from(row.key.clone()));
                            match self.row_actions() {
                                Some(on_action) => {
                                    let key = row.key.clone();
                                    cell.id(("property-key", row.id))
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            gpui::MouseButton::Left,
                                            move |_, window, cx| {
                                                on_action(
                                                    PropertyAction::Edit {
                                                        target: Target::Existing(key.clone()),
                                                        part: Part::Key,
                                                    },
                                                    window,
                                                    cx,
                                                );
                                            },
                                        )
                                        .into_any_element()
                                }
                                None => cell.into_any_element(),
                            }
                        }
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(match self.open_field(&row, Part::Value) {
                        Some(field) => self.suggesting_field(field, true),
                        None => self.property_value_cell(&row, host),
                    })
                    .when(row.mismatched, |d| {
                        // Obsidian marks a value that does not fit its type
                        // and keeps the text as written.
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_color(t.tokens.text_faint)
                                .child(SharedString::from("\u{26a0}")),
                        )
                    })
                    .when_some(self.row_actions(), |d, on_action| {
                        let key = row.key.clone();
                        d.child(
                            div()
                                .id(("property-remove", row.id))
                                .flex_shrink_0()
                                .px_1()
                                .cursor_pointer()
                                .text_color(t.tokens.text_faint)
                                .child(SharedString::from("\u{00d7}"))
                                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                    on_action(
                                        PropertyAction::Remove { key: key.clone() },
                                        window,
                                        cx,
                                    );
                                }),
                        )
                    }),
            );
        div()
            .flex()
            .flex_col()
            .child(line)
            .children(menu)
            .into_any_element()
    }

    /// The menu Obsidian opens from a row's type icon: Property type with
    /// its submenu, Cut, Copy and Paste, a separator, and Remove
    /// ([[Specification#The type icon's menu]]). It is drawn under the row
    /// rather than floating beside it, and the submenu opens inside it, so
    /// the File properties pane's narrow column can hold both.
    fn property_type_menu(
        &self,
        row: &crate::properties::Row,
        host: &PropertiesHost,
    ) -> AnyElement {
        let t = self.theme;
        let size = t.base_font_size;
        let entry = |id: usize, icon: &'static str, label: SharedString, action: PropertyAction| {
            let on_action = host.on_action.clone();
            div()
                .id(("property-menu-row", row.id * 32 + id))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_0p5()
                .cursor_pointer()
                .hover(|d| d.bg(t.tokens.background_modifier_hover))
                .child(crate::assets::icon(icon, size, t.tokens.text_muted))
                .child(div().flex_1().child(label))
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    on_action(action.clone(), window, cx);
                })
        };
        let key = row.key.clone();
        let mut rows: Vec<AnyElement> = vec![entry(
            0,
            "info",
            "Property type".into(),
            PropertyAction::OpenTypeSubmenu,
        )
        .child(crate::assets::icon(
            if host.menu_types {
                "chevron-down"
            } else {
                "chevron-right"
            },
            size,
            t.tokens.text_faint,
        ))
        .into_any_element()];
        if host.menu_types {
            let tick = |on: bool| {
                div().w(px(size)).flex_shrink_0().when(on, |d| {
                    d.child(crate::assets::icon("check", size, t.tokens.text_muted))
                })
            };
            let automatic: SharedString = match host.menu_assigned {
                true => "Automatic".into(),
                false => format!("Automatic ({})", row.ty.label()).into(),
            };
            rows.push(
                entry(
                    1,
                    "loader",
                    automatic,
                    PropertyAction::Automatic { key: key.clone() },
                )
                .pl(px(24.))
                .child(tick(!host.menu_assigned))
                .into_any_element(),
            );
            for (i, ty) in PropertyType::menu_order().iter().copied().enumerate() {
                rows.push(
                    entry(
                        2 + i,
                        crate::panes::property_icon(Some(ty)),
                        ty.label().into(),
                        PropertyAction::Retype {
                            key: key.clone(),
                            ty,
                        },
                    )
                    .pl(px(24.))
                    .child(tick(host.menu_assigned && ty == row.ty))
                    .into_any_element(),
                );
            }
        }
        rows.push(
            entry(
                10,
                "scissors",
                "Cut".into(),
                PropertyAction::Cut { key: key.clone() },
            )
            .into_any_element(),
        );
        rows.push(
            entry(
                11,
                "copy",
                "Copy".into(),
                PropertyAction::Copy { key: key.clone() },
            )
            .into_any_element(),
        );
        rows.push(
            entry(12, "clipboard-check", "Paste".into(), PropertyAction::Paste).into_any_element(),
        );
        rows.push(
            div()
                .my_1()
                .h(px(1.))
                .bg(t.tokens.background_modifier_border)
                .into_any_element(),
        );
        rows.push({
            let on_action = host.on_action.clone();
            div()
                .id(("property-menu-row", row.id * 32 + 13))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_0p5()
                .cursor_pointer()
                .text_color(t.tokens.text_error)
                .hover(|d| d.bg(t.tokens.background_modifier_hover))
                .child(crate::assets::icon("trash-2", size, t.tokens.text_error))
                .child(SharedString::from("Remove"))
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    on_action(PropertyAction::Remove { key: key.clone() }, window, cx);
                })
                .into_any_element()
        });
        div()
            .ml(px(24.))
            .mb_1()
            .max_w(px(280.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(t.tokens.background_modifier_border)
            .rounded_md()
            .bg(t.tokens.background_secondary)
            .py_1()
            .children(rows)
            .into_any_element()
    }

    /// What a click on a row's affordances goes to: the host's sink when
    /// its rows are editable, else nothing, and the row is drawn read-only.
    fn row_actions(&self) -> Option<PropertyHandler> {
        self.properties_host
            .filter(|h| h.edits_rows)
            .map(|h| h.on_action.clone())
    }

    /// The open field when it belongs to this row and part. A field holding
    /// one item of a list is not one of these: the value cell draws it among
    /// the pills, in the place of the item it stands for.
    fn open_field(&self, row: &crate::properties::Row, part: Part) -> Option<&Field> {
        let field = self.properties_host?.field.as_ref()?;
        (field.part == part
            && field.key() == Some(row.key.as_str())
            && field.item_index().is_none())
        .then_some(field)
    }

    /// Which item of this row's list the open field holds, if it holds one.
    /// An index past the last item is the empty input Obsidian keeps after
    /// the pills, where a new item is typed.
    fn open_item(&self, row: &crate::properties::Row) -> Option<(usize, &Field)> {
        let field = self.properties_host?.field.as_ref()?;
        Some((field.item_of(row)?, field))
    }

    /// The value cell when no field is open: read-only in the reading view,
    /// clickable in Live Preview (a checkbox flips, anything else opens a
    /// field).
    fn property_value_cell(
        &self,
        row: &crate::properties::Row,
        host: Option<&PropertiesHost>,
    ) -> AnyElement {
        let Some(on_action) = host.filter(|h| h.edits_rows).map(|h| h.on_action.clone()) else {
            return self.property_value(row);
        };
        // A checkbox with no value yet is a box too: one click checks it.
        let blank_checkbox = row.ty == PropertyType::Checkbox && row.is_blank();
        let checked = match row.value {
            crate::properties::Display::Checkbox(checked) => Some(checked),
            _ if blank_checkbox => Some(false),
            _ => None,
        };
        if let Some(checked) = checked {
            let key = row.key.clone();
            let on_toggle = on_action.clone();
            return div()
                .id(("property-checkbox", row.id))
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .child(self.property_value(row))
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    let _ = checked;
                    on_toggle(PropertyAction::Toggle { key: key.clone() }, window, cx);
                })
                .into_any_element();
        }
        let key = row.key.clone();
        // A list value is never opened whole: a click in the cell lands in
        // the empty input after the pills, so what is typed becomes one
        // more item however many commas it holds. Only a scalar opens on
        // its whole text.
        let append = row.is_list_valued().then_some(row.items.len());
        div()
            .id(("property-value", row.id))
            .flex_1()
            .min_w_0()
            .cursor_text()
            .child(self.property_value(row))
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                let action = match append {
                    Some(index) => PropertyAction::EditItem {
                        key: key.clone(),
                        index,
                    },
                    None => PropertyAction::Edit {
                        target: Target::Existing(key.clone()),
                        part: Part::Value,
                    },
                };
                on_action(action, window, cx);
            })
            .into_any_element()
    }

    fn property_value(&self, row: &crate::properties::Row) -> AnyElement {
        let t = self.theme;
        let open = self.open_item(row);
        match &row.value {
            crate::properties::Display::Scalar(text) => div()
                .flex_1()
                .min_w_0()
                .child(self.rich(text))
                .into_any_element(),
            crate::properties::Display::Pills(items) if !row.is_blank() => {
                self.property_pills(row, items, open)
            }
            // A value with no items still takes a new one, and then the
            // field for it is the only thing the cell has to draw.
            crate::properties::Display::Empty | crate::properties::Display::Pills(_)
                if open.is_some() =>
            {
                self.property_pills(row, &[], open)
            }
            // The box keeps its own size; the cell around it takes the width,
            // so the row's affordances still sit at the right edge.
            crate::properties::Display::Checkbox(checked) => div()
                .flex_1()
                .flex()
                .flex_row()
                .items_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .w(px(t.base_font_size))
                        .h(px(t.base_font_size))
                        .border_1()
                        .border_color(t.tokens.background_modifier_border)
                        .rounded_sm()
                        .when(*checked, |d| {
                            d.bg(t.tokens.interactive_accent)
                                .text_color(t.tokens.background_primary)
                                .child(SharedString::from("\u{2713}"))
                        }),
                )
                .into_any_element(),
            // `aliases: []` lands here along with a key that has no value:
            // both are blank, and a blank cell that drew nothing would have
            // no height and so take no click at all.
            // A Checkbox property with nothing written is Obsidian's
            // indeterminate box, a dash in it, not the word.
            crate::properties::Display::Empty if row.ty == PropertyType::Checkbox => div()
                .flex_1()
                .flex()
                .flex_row()
                .items_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .w(px(t.base_font_size))
                        .h(px(t.base_font_size))
                        .border_1()
                        .border_color(t.tokens.background_modifier_border)
                        .rounded_sm()
                        .child(
                            div()
                                .w(px(t.base_font_size * 0.5))
                                .h(px(2.))
                                .bg(t.tokens.text_muted),
                        ),
                )
                .into_any_element(),
            crate::properties::Display::Empty | crate::properties::Display::Pills(_) => div()
                .text_color(t.tokens.text_faint)
                .child(SharedString::from("Empty"))
                .into_any_element(),
        }
    }

    /// A list value: one pill per item, with the open field standing in for
    /// the item it holds, so editing one item never touches the others. A
    /// field past the last item draws last, as the empty input Obsidian
    /// keeps after the pills.
    ///
    /// With an editing host each pill is its own affordance — clicking it
    /// opens that item alone, and its remove button drops that item — which
    /// is the markup a real Obsidian was observed to draw in both views
    /// (`div.multi-select-pill` with its own
    /// `div.multi-select-pill-remove-button` holding a `lucide-x`). With no
    /// host a click on the pill opens nothing, but the remove button is
    /// still drawn when [`ReadingHost::on_remove_item`] can take it to the
    /// workspace, which writes the note.
    fn property_pills(
        &self,
        row: &crate::properties::Row,
        items: &[RichText],
        open: Option<(usize, &Field)>,
    ) -> AnyElement {
        let t = self.theme;
        let on_action = self.row_actions();
        // The remove control is drawn for whichever host can take the item
        // away: Live Preview's sink, or the reading view's narrower one.
        let remove = on_action
            .clone()
            .or_else(|| self.reading_host.and_then(|h| h.on_remove_item.clone()));
        // The pill a Backspace selected, drawn focused until the second
        // press removes it. It belongs to the open field's row, so it only
        // means anything while a field of this row is open.
        let selected = open.and_then(|_| self.properties_host.and_then(|h| h.selected_pill));
        // A click inside the open field is not a click on the cell behind
        // it, which would commit this item and open a fresh one.
        let item_field = |field: &Field| {
            div()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.suggesting_field(field, false))
                .into_any_element()
        };
        let mut cells: Vec<AnyElement> = Vec::new();
        for (ix, item) in items.iter().enumerate() {
            if let Some((at, field)) = open {
                if at == ix {
                    cells.push(item_field(field));
                    continue;
                }
            }
            cells.push(
                div()
                    .id(("property-pill", item.id))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .rounded_sm()
                    // `.multi-select-pill`: `--pill-color` on
                    // `--pill-background` (transparent) inside a
                    // `--pill-border-color` line, which brightens to the
                    // focus ring on the selected pill.
                    .bg(t.tokens.pill_background)
                    .text_color(t.tokens.pill_color)
                    .border_1()
                    .border_color(if selected == Some(ix) {
                        t.tokens.background_modifier_border_focus
                    } else {
                        t.tokens.pill_border_color
                    })
                    .child(self.rich(item))
                    .when_some(on_action.clone(), |d, on_action| {
                        let key = row.key.clone();
                        d.cursor_text().on_mouse_down(
                            gpui::MouseButton::Left,
                            move |_, window, cx| {
                                // The cell behind opens the append input;
                                // this pill opens itself instead.
                                cx.stop_propagation();
                                on_action(
                                    PropertyAction::EditItem {
                                        key: key.clone(),
                                        index: ix,
                                    },
                                    window,
                                    cx,
                                );
                            },
                        )
                    })
                    .when_some(remove.clone(), |d, remove| {
                        let key = row.key.clone();
                        d.child(
                            div()
                                .id(("property-pill-remove", item.id))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                // Obsidian's `.multi-select-pill-remove-button`
                                // holds a `lucide-x`, 14 px wide, and it is
                                // always drawn rather than revealed on hover.
                                .child(crate::assets::icon(
                                    "x",
                                    t.base_font_size * 0.875,
                                    t.tokens.text_faint,
                                ))
                                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    remove(
                                        PropertyAction::RemoveItem {
                                            key: key.clone(),
                                            index: ix,
                                        },
                                        window,
                                        cx,
                                    );
                                }),
                        )
                    })
                    .into_any_element(),
            );
        }
        if let Some((_, field)) = open.filter(|(at, _)| *at >= items.len()) {
            // A selected pill has the focus, so the input does not: it is
            // empty by then (the gesture only starts from an empty one), so
            // dropping its caret leaves nothing of it to draw.
            if selected.is_none() {
                cells.push(item_field(field));
            }
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_1()
            .children(cells)
            .into_any_element()
    }

    /// Inline content at the body size.
    fn rich(&self, text: &RichText) -> AnyElement {
        let base = self.theme.base_font_size;
        self.rich_at(text, base, base * LINE_HEIGHT)
    }

    /// Inline content set at `size` pixels on lines `line` pixels tall: one
    /// `InteractiveText`, or, when pictures flow with the text, the
    /// paragraph cut into pieces that wrap around them ([`Self::flow`]).
    pub(crate) fn rich_at(&self, text: &RichText, size: f32, line: f32) -> AnyElement {
        if text.images.is_empty() {
            self.rich_run(text, size, 0, None)
        } else {
            self.flow(text, size, line)
        }
    }

    /// A paragraph, heading or cell with pictures in it, laid out the way a
    /// browser lays out an `<img>` among words: a row that wraps, each word
    /// a piece of text and each picture a box, every piece on the bottom of
    /// its row and every picture raised off it by the text's depth below
    /// its baseline, so the picture's foot stands on the baseline and a row
    /// with a picture in it is as tall as the picture. Each word is the
    /// paragraph's own text ([`rich_slice`]): a selection, a link and a
    /// hover over it are the paragraph's.
    fn flow(&self, text: &RichText, size: f32, line: f32) -> AnyElement {
        let below = self.below_baseline(size, line);
        let mut items: Vec<AnyElement> = Vec::new();
        let mut after_break = false;
        for (n, piece) in flow_pieces(text).into_iter().enumerate() {
            match piece {
                FlowPiece::Text(range) => {
                    let start = range.start;
                    let piece = rich_slice(text, range);
                    items.push(self.rich_run(&piece, size, start, Some(n)));
                    after_break = false;
                }
                // An embedded note (a PDF, a base, the box of a note not
                // yet created) written among the words: Obsidian's
                // `span.internal-embed` is `display: block` there, so the
                // words before it end their row, the embed takes the
                // place's whole width under them and the words after start
                // a row of their own. Drawn by the same `embed` a paragraph
                // of its own is drawn by.
                FlowPiece::Image(ix) if !text.images[ix].1.is_inline_image() => {
                    items.push(
                        div()
                            .w_full()
                            .child(self.embed(&text.images[ix].1))
                            .into_any_element(),
                    );
                    after_break = false;
                }
                FlowPiece::Image(ix) => {
                    let (range, embed) = &text.images[ix];
                    let link = text
                        .links
                        .iter()
                        .find(|(r, _)| r.start <= range.start && range.end <= r.end)
                        .map(|(_, l)| l.clone());
                    items.push(self.inline_picture(embed, link, below, (text.id, n)));
                    after_break = false;
                }
                // A full-width piece of no height ends the row; a second
                // one in a row is an empty line.
                FlowPiece::Break => {
                    items.push(
                        div()
                            .w_full()
                            .h(px(if after_break { line } else { 0. }))
                            .into_any_element(),
                    );
                    after_break = true;
                }
            }
        }
        div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_end()
            .children(items)
            .into_any_element()
    }

    /// How far a line's box reaches below its text's baseline: the
    /// descent, and half the leading the line height adds. A picture
    /// standing on the baseline is raised this far off the row's bottom.
    fn below_baseline(&self, size: f32, line: f32) -> f32 {
        let font = Font {
            family: self.theme.text_font.clone(),
            features: Default::default(),
            fallbacks: None,
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
        };
        let run = TextRun {
            len: 1,
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = self
            .text_system
            .shape_line(SharedString::from(" "), px(size), &[run], None);
        let (ascent, descent) = (f32::from(shaped.ascent), f32::from(shaped.descent));
        ((line - ascent - descent) / 2. + descent).max(0.)
    }

    /// A picture among words: the vault image or the remote one at its
    /// hinted or own size, no wider than the note's text, with its foot on
    /// the baseline; a missing image is Obsidian's `mod-empty-attachment`
    /// box, as the corpus has it inside its `<p>`. A picture inside a link
    /// follows the link when clicked.
    fn inline_picture(
        &self,
        embed: &Embed,
        link: Option<LinkTarget>,
        below: f32,
        key: (usize, usize),
    ) -> AnyElement {
        let t = self.theme;
        let size = embed
            .image_box()
            .map(|b| super::model::fit_width(b, self.available));
        let sized = |mut image: gpui::Img| {
            image = image.max_w_full();
            if let Some((w, h)) = size {
                image = image.w(px(w)).h(px(h));
            }
            image
        };
        let (element, raise) = match &embed.kind {
            EmbedKind::Image(path) => (
                sized(img(path.clone()).object_fit(ObjectFit::Contain)).into_any_element(),
                below,
            ),
            // A failed load is its alt text, one line of it (observed).
            EmbedKind::Remote(url) => {
                let alt = SharedString::from(embed.alt.clone());
                let failed = url.clone();
                (
                    sized(
                        img(SharedUri::from(url.clone()))
                            .object_fit(ObjectFit::Fill)
                            .with_fallback(move || {
                                crate::remote::record_failure(&failed);
                                div().child(alt.clone()).into_any_element()
                            }),
                    )
                    .into_any_element(),
                    below,
                )
            }
            _ => (
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(8.))
                    .bg(t.tokens.background_modifier_hover)
                    .text_size(px(14.))
                    .text_color(t.tokens.text_muted)
                    .child(SharedString::from(format!(
                        "\u{201c}{}\u{201d} could not be found.",
                        embed.link
                    )))
                    .into_any_element(),
                0.,
            ),
        };
        let boxed = div()
            .id(ElementId::Name(
                format!("inline-image:{}:{}", key.0, key.1).into(),
            ))
            .max_w_full()
            .flex_shrink_0()
            .mb(px(raise))
            .child(element);
        match link {
            Some(target) => {
                let on_link = self.on_link.clone();
                boxed
                    .cursor_pointer()
                    .on_click(move |_, window, cx| on_link(target.clone(), window, cx))
                    .into_any_element()
            }
            None => boxed.into_any_element(),
        }
    }

    /// One run of inline content set at `size` pixels: one `InteractiveText`,
    /// with inline formulas typeset over placeholders when the text has
    /// any, and the runs set at another size (`<sup>`, `<sub>`, `<small>`, a
    /// footnote reference) painted over placeholders of their own. `base`
    /// is where `text` starts in its paragraph and `piece` which piece of
    /// it this is, when it is one word of a paragraph that flows around
    /// pictures; a whole text is `0` and `None`.
    fn rich_run(
        &self,
        text: &RichText,
        size: f32,
        base: usize,
        piece: Option<usize>,
    ) -> AnyElement {
        let id: ElementId = match piece {
            None => ("rich", text.id).into(),
            Some(n) => ElementId::Name(format!("rich:{}:{n}", text.id).into()),
        };
        // Each `$x$` run, typeset in text style. A formula that does not
        // parse stays as its source, in the error red (`highlight`).
        let formulas: Vec<(Range<usize>, Arc<scoria_math::Formula>)> = text
            .runs
            .iter()
            .filter(|(_, s)| s.math)
            .filter_map(|(r, _)| {
                let tex = text.text.get(r.clone())?;
                math::typeset(tex, false).ok().map(|f| (r.clone(), f))
            })
            .collect();
        // A paragraph that runs right to left is laid out by Scoria, since
        // gpui's wrapping cannot (see `crate::rtl`); its scripted runs stay
        // at the paragraph's size there.
        if formulas.is_empty() && crate::rtl::is_rtl(&text.text) {
            return self.rtl_text(id, text, base);
        }
        let scripts: Vec<(Range<usize>, InlineStyle, Script)> = text
            .runs
            .iter()
            .filter(|(r, s)| !s.math && !r.is_empty() && !text.text[r.clone()].contains('\n'))
            .filter_map(|(r, s)| s.script().map(|sc| (r.clone(), *s, sc)))
            .collect();
        if formulas.is_empty() && scripts.is_empty() {
            let remap = (base > 0).then(|| {
                Rc::new(Remap {
                    edits: Vec::new(),
                    base,
                })
            });
            let (interactive, layout) = self.interactive_with_layout(
                id,
                text,
                &text.text,
                &text.runs,
                &text.links,
                remap.as_deref(),
            );
            let element = self.selectable(interactive.into_any_element(), text, &layout, remap);
            return self.with_link_menu(element, layout, text, text.links.clone());
        }
        let t = self.theme;
        let em = px(size);
        let font = Font {
            family: t.text_font.clone(),
            features: Default::default(),
            fallbacks: None,
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
        };
        let spaces = SpaceWidths::measure(&self.text_system, &font, em);
        enum Stand {
            Formula(Arc<scoria_math::Formula>),
            Script(InlineStyle, Script),
        }
        let mut stands: Vec<(Range<usize>, Stand)> = formulas
            .into_iter()
            .map(|(r, f)| (r, Stand::Formula(f)))
            .chain(
                scripts
                    .into_iter()
                    .map(|(r, s, sc)| (r, Stand::Script(s, sc))),
            )
            .collect();
        stands.sort_by_key(|(r, _)| r.start);
        // Rebuild the string with a placeholder where each formula or
        // scripted run was, and carry the other runs and the links across
        // the edits.
        let mut edits: Vec<(Range<usize>, usize)> = Vec::new();
        let mut shaped = String::with_capacity(text.text.len());
        let mut inlines = Vec::new();
        let mut texts = Vec::new();
        let mut at = 0;
        for (range, stand) in &stands {
            if range.start < at {
                continue;
            }
            shaped.push_str(&text.text[at..range.start]);
            let start = shaped.len();
            match stand {
                Stand::Formula(formula) => {
                    let (placeholder, slot) = spaces.placeholder(math::width_px(formula, em));
                    shaped.push_str(&placeholder);
                    inlines.push(Inline {
                        range: start..shaped.len(),
                        formula: formula.clone(),
                        slot,
                    });
                }
                Stand::Script(style, script) => {
                    let own = &text.text[range.clone()];
                    let (scaled, _) = script.at(size);
                    let width = self.measure_styled(own, scaled, *style);
                    let (placeholder, _) = spaces.nearest(px(width));
                    shaped.push_str(&placeholder);
                    texts.push(ScriptText {
                        range: start..shaped.len(),
                        text: SharedString::from(own.to_string()),
                        highlight: self.highlight(*style),
                        family: style.monospace().then(|| t.mono_font.clone()),
                        script: *script,
                    });
                }
            }
            edits.push((range.clone(), shaped.len() - start));
            at = range.end;
        }
        shaped.push_str(&text.text[at..]);
        // The runs and links are this text's own offsets; a selection's are
        // the paragraph's, `base` further on.
        let local = Remap { edits, base: 0 };
        let runs: Vec<(Range<usize>, InlineStyle)> = text
            .runs
            .iter()
            .filter(|(r, _)| !stands.iter().any(|(f, _)| f == r))
            .map(|(r, s)| (local.to_shaped(r.start)..local.to_shaped(r.end), *s))
            .collect();
        let links: Vec<(Range<usize>, LinkTarget)> = text
            .links
            .iter()
            .map(|(r, l)| (local.to_shaped(r.start)..local.to_shaped(r.end), l.clone()))
            .collect();
        let remap = Rc::new(Remap { base, ..local });
        let (interactive, layout) =
            self.interactive_with_layout(id, text, &shaped, &runs, &links, Some(&remap));
        let overlay = Overlay::new(
            interactive.into_any_element(),
            layout.clone(),
            inlines,
            em,
            t.tokens.text_normal,
        )
        .with_texts(texts)
        .into_any_element();
        let element = self.selectable(overlay, text, &layout, Some(remap));
        self.with_link_menu(element, layout, text, links)
    }

    /// The advance of `text` set at `size` in the run style `s`.
    fn measure_styled(&self, text: &str, size: f32, s: InlineStyle) -> f32 {
        let t = self.theme;
        let font = Font {
            family: if s.monospace() {
                t.mono_font.clone()
            } else {
                t.text_font.clone()
            },
            features: Default::default(),
            fallbacks: None,
            weight: if s.bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            },
            style: if s.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
        };
        let run = TextRun {
            len: text.len(),
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self.text_system.shape_line(
            SharedString::from(text.to_string()),
            px(size),
            &[run],
            None,
        );
        f32::from(line.width)
    }

    /// The text element with a right click on a link raising the host's
    /// menu, where the host has one. Only the reading view does: a right
    /// click in Live Preview belongs to the editor, which places the caret
    /// and raises the editor's own menu, and a canvas card has no menu at
    /// all.
    ///
    /// The same element reports the pointer coming onto a link and leaving
    /// it, where the host previews links (page preview).
    fn with_link_menu(
        &self,
        child: AnyElement,
        layout: impl Into<TextHit>,
        text: &RichText,
        links: Vec<(Range<usize>, LinkTarget)>,
    ) -> AnyElement {
        let host_menu = self.reading_host.and_then(|h| h.on_menu.clone());
        // The editor takes every right click over its text in the bubble
        // phase, ahead of its widgets, so a widget's link answers first.
        let ahead = host_menu.is_none() && self.widget_menu.is_some();
        let on_menu = host_menu.or_else(|| self.widget_menu.clone());
        let hover = self.reading_host.and_then(|h| h.hover.clone());
        // A value's cell opens its field on a press anywhere in it, so the
        // link in a value takes the press itself and is followed: in
        // Obsidian a click on the link opens it and a click beside it
        // edits (`link-places.mjs` `p04`).
        let press = (text.id >= crate::properties::PROPERTY_ID_BASE
            && self.properties_host.is_some_and(|h| h.edits_rows))
        .then(|| self.on_link.clone());
        let cell = self.cell_press.borrow().clone();
        // A property's link takes its own press, above.
        let widget_press = self.widget_press.clone().filter(|_| press.is_none());
        let idle = on_menu.is_none() && hover.is_none() && press.is_none() && cell.is_none();
        if (idle && widget_press.is_none()) || links.is_empty() {
            return child;
        }
        // Each link's words as drawn, for its Copy row: by its place in the
        // text it was written in, since `links` may be laid out anew.
        // A property's value is not the note's text: Obsidian's menu on
        // its link has no Copy (`p04`), so none is named.
        let in_note = text.id < crate::properties::PROPERTY_ID_BASE;
        let labels = if in_note {
            link_labels(text)
        } else {
            Vec::new()
        };
        LinkMenu {
            child,
            layout: layout.into(),
            text_id: text.id,
            links,
            labels,
            on_menu,
            ahead,
            hover,
            press,
            cell,
            widget_press,
        }
        .into_any_element()
    }

    /// Wraps a run of text so a press, a drag or a multiple click over it
    /// reaches the view with the byte offset it landed on. A layout can
    /// only be asked where a point fell once it has been laid out *and*
    /// prepainted, which is why the handlers hang here rather than on the
    /// view's root: gpui registers an element's mouse listeners while
    /// painting it, by when the text inside has both.
    fn selectable(
        &self,
        element: AnyElement,
        text: &RichText,
        layout: impl Into<TextHit>,
        remap: Option<Rc<Remap>>,
    ) -> AnyElement {
        let Some(host) = self.select else {
            return element;
        };
        let id = text.id;
        let layout: TextHit = layout.into();
        // Where the run is, once it is painted: until then its layout has
        // no place to answer with.
        let place = canvas(|_, _, _| {}, {
            let (painted, layout, remap) = (host.painted.clone(), layout.clone(), remap.clone());
            let from = remap.as_ref().map_or(0, |r| r.base);
            let range = from..from + text.text.len();
            move |bounds, _, _, _| {
                let bounds = layout.text_bounds(bounds, range.len());
                let mut painted = painted.borrow_mut();
                painted.0.entry(id).or_default().push(PaintedPiece {
                    range,
                    layout,
                    remap,
                    bounds,
                });
            }
        })
        .absolute()
        .size_full();
        // A hit in the laid-out string, as an offset of the paragraph's own.
        let at = move |layout: &TextHit, position| {
            let shaped = layout.caret_at(position);
            remap.as_ref().map_or(shaped, |r| r.to_model(shaped))
        };
        let at2 = at.clone();
        div()
            .relative()
            .child(element)
            .child(place)
            .on_mouse_down(MouseButton::Left, {
                let (on_select, layout) = (host.on_select.clone(), layout.clone());
                move |event: &gpui::MouseDownEvent, window, cx| {
                    let gesture = match event.click_count {
                        _ if event.modifiers.shift => SelectGesture::Extend,
                        0 | 1 => SelectGesture::Press,
                        2 => SelectGesture::Word,
                        _ => SelectGesture::Line,
                    };
                    on_select(gesture, id, at(&layout, event.position), window, cx);
                }
            })
            .on_mouse_move({
                let (on_select, layout) = (host.on_select.clone(), layout.clone());
                move |event: &gpui::MouseMoveEvent, window, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        on_select(
                            SelectGesture::Drag,
                            id,
                            at2(&layout, event.position),
                            window,
                            cx,
                        );
                    }
                }
            })
            .into_any_element()
    }

    /// The `InteractiveText` of `string` styled by `runs`, and its layout
    /// handle, which reports where each byte landed once the text has been
    /// laid out.
    fn interactive_with_layout(
        &self,
        id: ElementId,
        text: &RichText,
        string: &str,
        runs: &[(Range<usize>, InlineStyle)],
        links: &[(Range<usize>, LinkTarget)],
        remap: Option<&Remap>,
    ) -> (InteractiveText, gpui::TextLayout) {
        let t = self.theme;
        let highlights: Vec<_> = runs
            .iter()
            .map(|(range, style)| (range.clone(), self.highlight(*style)))
            .collect();
        let mono: Vec<_> = runs
            .iter()
            .filter(|(_, s)| s.monospace())
            .map(|(range, _)| (range.clone(), t.mono_font.clone()))
            .collect();
        // The selection is a background behind whatever styles the runs
        // already carry, so it is merged into the same highlight list the
        // model's own styles build rather than drawn as a quad of its own.
        let highlights = match self
            .select
            .and_then(|h| h.ranges.get(&text.id).map(|range| (range.clone(), h.color)))
            .map(|(range, color)| match remap {
                Some(r) => (r.to_shaped(range.start)..r.to_shaped(range.end), color),
                None => (range, color),
            }) {
            Some((range, color)) => with_selection(highlights, string, range, color),
            None => highlights,
        };
        let mut styled =
            StyledText::new(SharedString::from(string.to_string())).with_highlights(highlights);
        if !mono.is_empty() {
            styled = styled.with_font_family_overrides(mono);
        }
        let layout = styled.layout().clone();
        let (ranges, on_click) = self.link_clicks(links);
        let interactive = InteractiveText::new(id, styled).on_click(ranges, on_click);
        (interactive, layout)
    }

    /// The clickable ranges of `links` and what a click on the `ix`th
    /// does: follow its link (in a new tab with Mod held).
    fn link_clicks(
        &self,
        links: &[(Range<usize>, LinkTarget)],
    ) -> (
        Vec<Range<usize>>,
        impl Fn(usize, &mut Window, &mut App) + 'static,
    ) {
        let ranges: Vec<_> = links.iter().map(|(r, _)| r.clone()).collect();
        let targets: Vec<LinkTarget> = links.iter().map(|(_, l)| l.clone()).collect();
        let on_link = self.on_link.clone();
        (ranges, move |ix, window: &mut Window, cx: &mut App| {
            if let Some(target) = targets.get(ix).cloned() {
                on_link(target, window, cx);
            }
        })
    }

    /// A right-to-left run of inline content, in its styles, right-aligned
    /// in rows of the block's width.
    ///
    /// It takes a press, a drag, a multiple click, a click on a link and
    /// the pointer over one as a left-to-right run does (`selectable`,
    /// `with_link_menu`), hit-tested through Scoria's rows; `base` and the
    /// selection are as in [`Self::rich_run`].
    fn rtl_text(&self, id: ElementId, text: &RichText, base: usize) -> AnyElement {
        let highlights: Vec<_> = text
            .runs
            .iter()
            .map(|(range, style)| (range.clone(), self.highlight(*style)))
            .collect();
        let mono: Vec<_> = text
            .runs
            .iter()
            .filter(|(_, s)| s.monospace())
            .map(|(range, _)| (range.clone(), self.theme.mono_font.clone()))
            .collect();
        let remap = (base > 0).then(|| {
            Rc::new(Remap {
                edits: Vec::new(),
                base,
            })
        });
        let (ranges, on_click) = self.link_clicks(&text.links);
        let mut rtl =
            crate::rtl::RtlText::new(id, SharedString::from(text.text.clone()), highlights, mono)
                .on_click(ranges, on_click);
        if let Some((range, color)) = self
            .select
            .and_then(|h| h.ranges.get(&text.id).map(|range| (range.clone(), h.color)))
        {
            let range = match &remap {
                Some(r) => r.to_shaped(range.start)..r.to_shaped(range.end),
                None => range,
            };
            rtl = rtl.with_selection(range, color);
        }
        let layout = TextHit::Rtl(rtl.layout());
        let element = self.selectable(rtl.into_any_element(), text, layout.clone(), remap);
        self.with_link_menu(element, layout, text, text.links.clone())
    }

    /// The inline runs, by the tokens Obsidian's reading view paints them
    /// from (probe of 2026-11-02, `preview.*`): `<del>` is struck through
    /// in its own colour, `==mark==` sits on `--highlight-background`,
    /// inline code on `--code-background` in `--code-normal`, a tag is
    /// `--tag-color`, a link or footnote `--link-color`.
    fn highlight(&self, s: InlineStyle) -> HighlightStyle {
        let t = self.theme;
        let k = &t.tokens;
        let mut h = HighlightStyle::default();
        if s.bold {
            h.font_weight = Some(FontWeight::BOLD);
        }
        if s.italic {
            h.font_style = Some(FontStyle::Italic);
        }
        if s.strike {
            h.strikethrough = Some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            });
        }
        if s.highlight {
            h.background_color = Some(match s.highlight_color {
                Some(c) => t.highlight_color(c),
                None => k.highlight_background,
            });
        }
        // `<kbd>` wears inline code's look, the box Obsidian themes it with.
        if s.code || s.kbd {
            h.background_color = Some(k.code_background);
            h.color = Some(k.code_normal);
        }
        // `<u>`: underlined in the text colour; a link's own underline below
        // takes over when both apply.
        if s.underline {
            h.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
        }
        // An inline `style`'s colour and background (or `<font color>`):
        // after the tags' own looks, as an author's style attribute wins
        // over the stylesheet, and before a link's colour, since in
        // Obsidian `a { color }` is the anchor's own rule. A `var(--…)` is
        // read from this theme, so it is the light or dark one's as drawn.
        if let Some(c) = s.color.and_then(|c| c.resolve(&t.vars)) {
            h.color = Some(rgba_hsla(c));
        }
        if let Some(c) = s.background.and_then(|c| c.resolve(&t.vars)) {
            h.background_color = Some(rgba_hsla(c));
        }
        if s.math {
            // Only a formula that failed to typeset is still text here.
            h.color = Some(math::error_color());
        }
        if s.html {
            h.color = Some(k.text_muted);
        }
        if s.tag {
            h.color = Some(k.tag_color);
        }
        if s.footnote {
            h.color = Some(k.link_color);
        }
        if s.link {
            h.color = Some(k.link_color);
            h.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(k.link_color),
                wavy: false,
            });
        }
        h
    }
}

/// A table cell's horizontal padding, both sides, plus its border.
const TABLE_CELL_PADDING: f32 = 17.;

/// Whether an embed whose target did not resolve is the box that offers to
/// create it: a canvas, or a note named with no heading or block (so it is
/// the file that is missing, not a part of one that is there).
pub(crate) fn missing_is_offered(link: &str) -> bool {
    let parsed = scoria_markdown::parse_linktext(link);
    // A name with no extension is a note's, as a wikilink reads it.
    let name = parsed.path.rsplit('/').next().unwrap_or("").trim();
    match FileKind::from_path(parsed.path) {
        FileKind::Canvas => true,
        FileKind::Markdown => parsed.subpath.is_none(),
        FileKind::Other => parsed.subpath.is_none() && !name.is_empty() && !name.contains('.'),
        _ => false,
    }
}

/// The least a table gives a cell that holds an embedded note.
const BLOCK_EMBED_MIN_WIDTH: f32 = 160.;

/// A `0xRRGGBBAA` colour as gpui's.
pub(crate) fn rgba_hsla(c: u32) -> Hsla {
    gpui::rgba(c).into()
}

/// `text` in capitals, for a slide's headings. A character whose capital is
/// not one character of the same length in UTF-8 (`ß`, `ŉ`) is left as it
/// is, so the styled runs and the links keep their byte ranges.
pub(crate) fn uppercased(text: &RichText) -> RichText {
    let mut out = text.clone();
    out.text = text
        .text
        .chars()
        .map(|c| {
            let mut up = c.to_uppercase();
            match (up.next(), up.next()) {
                (Some(u), None) if u.len_utf8() == c.len_utf8() => u,
                _ => c,
            }
        })
        .collect();
    out
}

/// Shaped text whose links answer a right click: it wraps the text element,
/// reads where the click landed from the text's own layout, and raises the
/// host's menu only when that byte is inside a link's range.
///
/// It wraps rather than sits at the view's root because the reading view has
/// no text menu to raise anywhere else — a right click on plain text, and on
/// a drag-made selection, raised nothing in Obsidian. It also takes the
/// mouse down it acts on: the `InteractiveText` underneath treats a mouse
/// down of any button as the start of a click, and would follow the link on
/// the right button's mouse up.
struct LinkMenu {
    child: AnyElement,
    layout: TextHit,
    text_id: usize,
    links: Vec<(Range<usize>, LinkTarget)>,
    /// Each link's words as drawn, in the order of `links`; empty where
    /// the menu has no Copy row.
    labels: Vec<String>,
    on_menu: Option<MenuHandler>,
    /// Whether the menu is raised in the capture phase, ahead of a host
    /// that takes the right click itself (the editor, over its widgets).
    ahead: bool,
    hover: Option<HoverHost>,
    /// What follows a link on a left press, where the text stands in a
    /// box that would take the press for itself (a property's value).
    press: Option<LinkHandler>,
    /// The table cell the text stands in, where Live Preview would open
    /// the cell on a press: a press on a link is told to it instead.
    cell: Option<CellPress>,
    /// Live Preview's editor, told of a press on a link before it acts on
    /// the press itself ([`Renderer::with_widget_press`]).
    widget_press: Option<PressHandler>,
}

/// Each link's words as drawn, in the order the text holds its links.
fn link_labels(text: &RichText) -> Vec<String> {
    let words = |range: &Range<usize>| text.text.get(range.clone()).unwrap_or_default();
    text.links
        .iter()
        .map(|(range, _)| words(range).to_string())
        .collect()
}

/// The link under glyph `at` with its own words, for its menu's Copy row.
/// `labels` runs beside `links` (or is empty, for a menu with no such row),
/// so two links to one address each copy what they show.
fn link_under<'a>(
    links: &'a [(Range<usize>, LinkTarget)],
    labels: &[String],
    at: usize,
) -> Option<(&'a LinkTarget, Option<String>)> {
    let ix = links.iter().position(|(range, _)| range.contains(&at))?;
    Some((&links[ix].1, labels.get(ix).cloned()))
}

impl Element for LinkMenu {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.child.prepaint(window, cx);
        // `Normal`: the hitbox answers "is the pointer over this text" and
        // occludes nothing, so the text's own hitbox still reports hovered
        // and left clicks keep working.
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let hitbox = hitbox.clone();
        let layout = self.layout.clone();
        let links = Rc::new(std::mem::take(&mut self.links));
        if let Some(host) = self.hover.clone() {
            let (hitbox, layout, links, id) =
                (hitbox.clone(), layout.clone(), links.clone(), self.text_id);
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let over = (event.pressed_button.is_none() && hitbox.is_hovered(window))
                    .then(|| layout.glyph_at(event.position))
                    .flatten()
                    .and_then(|at| links.iter().position(|(range, _)| range.contains(&at)));
                let now = host.current.get();
                match over {
                    Some(ix) if now != Some((id, ix)) => {
                        host.current.set(Some((id, ix)));
                        let (range, target) = &links[ix];
                        let Some(origin) = layout.position_for_index(range.start) else {
                            return;
                        };
                        let anchor = Bounds::new(origin, gpui::size(px(1.), layout.line_height()));
                        (host.on_hover)(
                            Some(LinkHover {
                                target: target.clone(),
                                anchor,
                                modifiers: event.modifiers,
                            }),
                            window,
                            cx,
                        );
                    }
                    None if now.is_some_and(|(t, _)| t == id) => {
                        host.current.set(None);
                        (host.on_hover)(None, window, cx);
                    }
                    _ => {}
                }
            });
        }
        if let Some(on_link) = self.press.clone() {
            let (hitbox, layout, links) = (hitbox.clone(), layout.clone(), links.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let left = event.button == MouseButton::Left;
                if phase != DispatchPhase::Bubble || !left || !hitbox.is_hovered(window) {
                    return;
                }
                let press = crate::properties::link_press(event.modifiers.shift, event.click_count);
                let at = layout.glyph_at(event.position);
                let link = at.and_then(|at| links.iter().find(|(range, _)| range.contains(&at)));
                if let (Some(follows), Some((_, target))) = (press, link) {
                    cx.stop_propagation();
                    // A double click follows once, on its first press.
                    if follows {
                        on_link(target.clone(), window, cx);
                    }
                }
            });
        }
        if let Some(on_press) = self.widget_press.clone() {
            let (hitbox, layout, links) = (hitbox.clone(), layout.clone(), links.clone());
            // A cell's own middle press is told to the cell, below.
            let in_cell = self.cell.is_some();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !hitbox.is_hovered(window) {
                    return;
                }
                let at = layout.glyph_at(event.position);
                let link = at.and_then(|at| links.iter().find(|(range, _)| range.contains(&at)));
                let Some((_, target)) = link else {
                    return;
                };
                // A footnote's number is plain text to a press, as in a cell.
                let takes = cell_link_takes_press(target);
                match event.button {
                    MouseButton::Left if takes => {}
                    // The text under this would follow it in this tab.
                    MouseButton::Middle if !in_cell => {
                        cx.stop_propagation();
                        if !takes {
                            return;
                        }
                    }
                    _ => return,
                }
                on_press(target.clone(), event.button, event.position, window, cx);
            });
        }
        if let Some(cell) = self.cell.clone() {
            let (hitbox, layout, links) = (hitbox.clone(), layout.clone(), links.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                    return;
                }
                let at = layout.glyph_at(event.position);
                let link = at.and_then(|at| links.iter().find(|(range, _)| range.contains(&at)));
                let Some((_, target)) = link.filter(|(_, l)| cell_link_takes_press(l)) else {
                    return;
                };
                match event.button {
                    // The text under this follows the link when the button
                    // is let go on it; the cell only has to stay shut.
                    MouseButton::Left => cell.link.set(true),
                    // That text would follow it in this tab.
                    MouseButton::Middle => {
                        cx.stop_propagation();
                        (cell.on_action)(TableAction::LinkInNewTab(target.clone()), window, cx);
                    }
                    _ => {}
                }
            });
        }
        let Some(on_menu) = self.on_menu.clone() else {
            return;
        };
        let labels = std::mem::take(&mut self.labels);
        let ahead = self.ahead;
        let at_phase = match ahead {
            true => DispatchPhase::Capture,
            false => DispatchPhase::Bubble,
        };
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != at_phase || event.button != MouseButton::Right || !hitbox.is_hovered(window)
            {
                return;
            }
            // `index_for_position` is an `Err` for a point past the end of a
            // row, so a click in the empty space beside the text raises
            // nothing, like a click on text that is not a link.
            let Some(at) = layout.glyph_at(event.position) else {
                return;
            };
            let Some((target, label)) = link_under(&links, &labels, at) else {
                return;
            };
            // Ahead of the editor, only a link with a menu to raise takes
            // the right click: on a tag or a footnote's number it stays the
            // editor's, whose menu it raised before.
            if ahead && !crate::file_menu::Target::has_reading_menu(target) {
                return;
            }
            cx.stop_propagation();
            on_menu(target.clone(), label, event.position, window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{
        block_at_top, block_of_item, header_height, inline_title, item_count, item_of_block,
        line_distance, note_end, ordered, page_distance, runs, same_note, scroll_item,
        selected_ranges, selected_text, shown_title, with_selection, word_at, Field, NoteCell,
        OpenCell, ReadingPos, Remap, HEADER_TOP, LINE_HEIGHT,
    };

    /// A press on a link in a table's cell is the link's, and the cell
    /// stays shut: an address, a note, a tag. A footnote's number is the
    /// cell's (Obsidian 1.15.1, `table-menu.mjs` `t05`, `t08`).
    #[test]
    fn a_press_on_a_cells_link_is_the_links_but_for_a_footnote() {
        use super::{cell_link_takes_press, LinkTarget};
        assert!(cell_link_takes_press(&LinkTarget::External(
            "https://e.com".into()
        )));
        assert!(cell_link_takes_press(&LinkTarget::Internal("Other".into())));
        assert!(cell_link_takes_press(&LinkTarget::Tag("tag".into())));
        assert!(!cell_link_takes_press(&LinkTarget::Footnote(1)));
    }

    /// Copy in a link's menu copies that link's words: two links to one
    /// address each have their own, also where the links were laid out
    /// anew and their ranges are not the text's. A menu with no Copy row
    /// names none.
    #[test]
    fn two_links_to_one_address_each_copy_their_own_words() {
        use super::{link_labels, link_under};
        use crate::reading::model::{LinkTarget, RichText};
        let same = LinkTarget::External("https://example.invalid/same".into());
        let text = RichText {
            text: "one then two".into(),
            links: vec![(0..3, same.clone()), (9..12, same.clone())],
            ..Default::default()
        };
        let labels = link_labels(&text);
        assert_eq!(labels, ["one", "two"]);
        assert_eq!(
            link_under(&text.links, &labels, 1),
            Some((&same, Some("one".into())))
        );
        assert_eq!(
            link_under(&text.links, &labels, 10),
            Some((&same, Some("two".into())))
        );
        assert_eq!(link_under(&text.links, &labels, 5), None);
        // Laid out anew, the second link stands elsewhere and is still the
        // second.
        let moved = [(0..3, same.clone()), (20..23, same.clone())];
        assert_eq!(
            link_under(&moved, &labels, 21),
            Some((&same, Some("two".into())))
        );
        assert_eq!(link_under(&text.links, &[], 10), Some((&same, None)));
    }

    /// The open cell is found in a widget one key older than the text: the
    /// table's cells have moved, the header line has not.
    #[test]
    fn an_open_cell_is_drawn_by_its_place_not_its_bytes() {
        let field = Field::new(
            crate::properties::Target::New,
            crate::properties::Part::Value,
            "wide",
        );
        let open = |place| OpenCell {
            span: 45..49,
            place,
            field: field.clone(),
        };
        // `|   A |   B |`, the first column right-aligned, before a key made
        // it wider.
        let stale = [vec![14..15, 20..21], vec![42..43, 46..46]];
        let place = NoteCell {
            header: 10..25,
            row: 1,
            col: 1,
        };
        assert_eq!(open(Some(place.clone())).position(&stale), Some((1, 1)));
        // Another table's cells are not it, even one inside the bytes this
        // one has grown to.
        let other = [vec![40..41, 43..44], vec![45..49, 52..53]];
        assert_eq!(open(Some(place)).position(&other), None);
        // A callout's table is told by the cell's bytes.
        assert_eq!(open(None).position(&other), Some((1, 0)));
        assert_eq!(open(None).position(&stale), None);
    }

    /// A paragraph with a scripted run or a formula is laid out with a
    /// placeholder in its place: offsets either side map across both ways,
    /// and a hit inside a placeholder lands on the nearer end of what it
    /// stands for, so a selection over `x<sup>2</sup> end` copies the
    /// paragraph's own bytes.
    #[test]
    fn offsets_map_across_placeholders_both_ways() {
        // "ab[cd]ef[g]h": `cd` (2..4) became 5 bytes, `g` (6..7) 2 bytes.
        let r = Remap {
            edits: vec![(2..4, 5), (6..7, 2)],
            base: 0,
        };
        assert_eq!(r.to_shaped(0), 0);
        assert_eq!(r.to_shaped(2), 2);
        assert_eq!(r.to_shaped(3), 2);
        assert_eq!(r.to_shaped(4), 7);
        assert_eq!(r.to_shaped(6), 9);
        assert_eq!(r.to_shaped(7), 11);
        assert_eq!(r.to_shaped(8), 12);
        for model in [0, 1, 2, 4, 5, 6, 7, 8] {
            assert_eq!(r.to_model(r.to_shaped(model)), model, "{model}");
        }
        assert_eq!(r.to_model(3), 2);
        assert_eq!(r.to_model(6), 4);
        assert_eq!(r.to_model(10), 7);
    }

    /// One word of a paragraph that flows around a picture maps its own
    /// offsets onto the paragraph's: a hit at its start is the word's start
    /// in the paragraph, and a selection reaching past either end of the
    /// word is cut at the word's edges.
    #[test]
    fn a_flowing_word_maps_onto_its_paragraph() {
        let r = Remap {
            edits: Vec::new(),
            base: 10,
        };
        assert_eq!(r.to_model(0), 10);
        assert_eq!(r.to_model(3), 13);
        assert_eq!(r.to_shaped(13), 3);
        assert_eq!(r.to_shaped(4), 0, "before the word is its start");
    }

    /// A paragraph with pictures flows as words, pictures and breaks: a
    /// word keeps the spaces after it, every picture and every `\n` is a
    /// piece of its own, and a formula's spaces never cut it.
    #[test]
    fn a_paragraph_with_pictures_flows_as_words_pictures_and_breaks() {
        let m = image_model("Look: ![[pic.png]] here $a + b$ end\nnext ![[pic.png|20]]");
        let RBlock::Paragraph(segments) = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0]);
        };
        let [Segment::Text(text)] = segments.as_slice() else {
            panic!("one text: {segments:?}");
        };
        let shown: Vec<String> = flow_pieces(text)
            .into_iter()
            .map(|p| match p {
                FlowPiece::Text(r) => text.text[r].to_string(),
                FlowPiece::Image(ix) => format!("<{ix}>"),
                FlowPiece::Break => "|".into(),
            })
            .collect();
        assert_eq!(
            shown,
            ["Look: ", "<0>", " ", "here ", "a + b ", "end", "|", "next ", "<1>"]
        );
    }

    /// A word cut out of a paragraph keeps the paragraph's id and every
    /// link at its own index, empty where the link does not reach it, and
    /// the styles cut to it.
    #[test]
    fn a_flowing_word_keeps_its_paragraphs_links_by_index() {
        let m = image_model("[[A]] **bold** ![[pic.png]] [[B]]");
        let RBlock::Paragraph(segments) = &m.blocks[0] else {
            panic!();
        };
        let [Segment::Text(text)] = segments.as_slice() else {
            panic!("{segments:?}");
        };
        let start = text.text.find("bold").unwrap();
        let word = rich_slice(text, start..start + 5);
        assert_eq!(word.id, text.id);
        assert_eq!(word.text, "bold ");
        assert_eq!(word.links.len(), 2);
        assert!(word.links.iter().all(|(r, _)| r.is_empty()));
        assert_eq!(word.runs.len(), 1);
        assert_eq!(word.runs[0].0, 0..4);
        assert!(word.images.is_empty());
    }

    /// Copying across a picture copies the words around it and nothing
    /// for the picture, as a browser copies nothing for an `<img>`.
    #[test]
    fn a_selection_across_a_picture_copies_only_the_words() {
        let m = image_model("Look: ![[pic.png]] here");
        let rs = runs(&m);
        let end = rs[0].text.len();
        assert_eq!(
            selected_text(&rs, at(&m, 0, 0), at(&m, 0, end)),
            "Look:  here"
        );
    }

    /// A vault holding `pic.png`, 40 by 20.
    struct PicVault;

    impl EmbedSource for PicVault {
        fn resolve(&self, link: &str, _: &str) -> Option<String> {
            link.starts_with("pic.png").then(|| "pic.png".to_string())
        }
        fn read(&self, _: &str) -> Option<String> {
            None
        }
        fn absolute(&self, path: &str) -> PathBuf {
            PathBuf::from(path)
        }
        fn image_size(&self, _: &str) -> Option<(u32, u32)> {
            Some((40, 20))
        }
    }

    fn image_model(text: &str) -> Model {
        build("Note.md", text, &PicVault)
    }

    use super::{flow_pieces, rich_slice, FlowPiece};
    use crate::reading::model::{build, EmbedSource, Model};
    use crate::reading::model::{RBlock, Segment};
    use gpui::{hsla, HighlightStyle};
    use std::ops::Range;
    use std::path::PathBuf;

    #[test]
    fn a_page_is_the_viewport_less_a_strip_of_overlap() {
        // Tall viewport: the overlap is the 40 px cap.
        assert_eq!(page_distance(800.), 760.);
        // Short viewport: the overlap is an eighth of it, so the page keys
        // still move most of a view rather than a fixed 40 px.
        assert_eq!(page_distance(160.), 140.);
        // The cap and the eighth meet at 320 px.
        assert_eq!(page_distance(320.), 280.);
    }

    #[test]
    fn a_page_never_scrolls_backwards_and_an_unpainted_view_not_at_all() {
        assert_eq!(page_distance(0.), 0.);
        assert_eq!(page_distance(-1.), 0.);
        for viewport in [1., 10., 41., 320., 1000., 4000.] {
            let d = page_distance(viewport);
            assert!(d > 0., "{viewport} scrolled {d}");
            assert!(d <= viewport, "{viewport} scrolled {d}, past a page");
            assert!(
                d >= viewport * 0.875,
                "{viewport} scrolled only {d}, less than seven eighths"
            );
        }
    }

    #[test]
    fn a_line_is_the_rendered_line_height() {
        assert_eq!(line_distance(16.), 16. * LINE_HEIGHT);
        assert_eq!(line_distance(20.), 32.);
        // An arrow key moves less than a page key for every viewport a
        // window can have.
        assert!(line_distance(16.) < page_distance(200.));
    }

    #[test]
    fn only_a_reload_of_the_same_note_is_the_same_note() {
        // The reload the watcher drives on every autosave: the reader's
        // place and their folds are kept.
        assert!(same_note(Some("Notes/A.md"), Some("Notes/A.md")));
        // Another note, or no note: both are dropped.
        assert!(!same_note(Some("Notes/A.md"), Some("Notes/B.md")));
        assert!(!same_note(Some("Notes/A.md"), None));
        assert!(!same_note(None, Some("Notes/A.md")));
        // Clearing the view twice is not a reload of a note.
        assert!(!same_note(None, None));
    }

    #[test]
    fn the_inline_title_is_a_notes_basename_without_its_extension() {
        assert_eq!(inline_title("Folder/Note.md"), Some("Note"));
        assert_eq!(inline_title("Note.md"), Some("Note"));
        // Only the extension comes off: a dotted name keeps its dots.
        assert_eq!(inline_title("Notes/v1.2 release.md"), Some("v1.2 release"));
        assert_eq!(inline_title("Notes/README.MD"), Some("README"));
        // An image opens through the reading view with a synthetic model,
        // and a file no view draws comes through with no path at all:
        // neither is a note, so neither gets a title.
        assert_eq!(inline_title("Attachments/photo.png"), None);
        assert_eq!(inline_title("Board.canvas"), None);
        assert_eq!(inline_title("Paper.pdf"), None);
    }

    #[test]
    fn the_title_shows_only_with_the_setting_on_and_a_note_open() {
        // What `set_note` + `showInlineTitle` come to.
        assert_eq!(shown_title(true, Some("Folder/Note.md")), Some("Note"));
        assert_eq!(shown_title(true, None), None);
        assert_eq!(shown_title(false, Some("Folder/Note.md")), None);
        assert_eq!(shown_title(true, Some("Folder/photo.jpg")), None);
    }

    #[test]
    fn the_header_is_the_top_padding_plus_an_h1_line_and_its_margin() {
        // Without a title the row is only the padding the first block used
        // to carry.
        assert_eq!(header_height(16., false), HEADER_TOP);
        // With one: Obsidian's 25.888 px h1 on a 31.07 px line with a
        // 12.944 px margin below, at the 16 px default.
        let with = header_height(16., true);
        assert!(
            (with - (HEADER_TOP + 31.0656 + 12.944)).abs() < 0.01,
            "{with}"
        );
        // It scales with the body font, as an em-sized heading does.
        assert!(header_height(20., true) > with);
    }

    #[test]
    fn the_header_is_the_lists_first_item_and_scrolls_with_the_blocks() {
        // #72: the header (and the inline title in it) is item 0 of the
        // scrolled list, not a row pinned above it; block `ix` is item
        // `ix + 1`, and the footer comes after the last block.
        assert_eq!(block_of_item(0), None);
        assert_eq!(item_of_block(0), 1);
        assert_eq!(block_of_item(item_of_block(7)), Some(7));
        assert_eq!(item_count(0, false), 1, "an empty note still has its title");
        assert_eq!(item_count(3, false), 4);
        assert_eq!(item_count(3, true), 5);
        // With the header at the top the view reads as the first block, so
        // the Outline and the history see the start of the note ...
        assert_eq!(block_at_top(0), 0);
        assert_eq!(block_at_top(1), 0);
        assert_eq!(block_at_top(5), 4);
        // ... and a scroll back to the first block shows the title again,
        // while any other block goes to the top edge itself.
        assert_eq!(scroll_item(0), 0);
        assert_eq!(scroll_item(4), item_of_block(4));
        for item in 0..6 {
            let back = scroll_item(block_at_top(item));
            assert!(back <= item, "{item} came back as {back}");
        }
    }

    // ----- selection ------------------------------------------------------------

    /// A vault with nothing in it: the model builder wants a source, and
    /// these notes have no embeds to resolve.
    struct NoVault;

    impl EmbedSource for NoVault {
        fn resolve(&self, _: &str, _: &str) -> Option<String> {
            None
        }
        fn read(&self, _: &str) -> Option<String> {
            None
        }
        fn absolute(&self, path: &str) -> PathBuf {
            PathBuf::from(path)
        }
    }

    fn model(text: &str) -> Model {
        build("Note.md", text, &NoVault)
    }

    /// The position `offset` bytes into the `n`th run of the note.
    fn at(model: &Model, n: usize, offset: usize) -> ReadingPos {
        let runs = runs(model);
        let run = &runs[n];
        ReadingPos {
            block: run.block,
            rich: run.rich,
            offset,
        }
    }

    fn texts(model: &Model) -> Vec<String> {
        runs(model).iter().map(|r| r.text.to_string()).collect()
    }

    #[test]
    fn the_runs_of_a_note_are_its_inline_text_in_document_order() {
        let m = model("# Title\n\nfirst para\n\n- one\n- two\n\n```\ncode\n```\n\n> quoted\n");
        assert_eq!(
            texts(&m),
            ["Title", "first para", "one", "two", "quoted"],
            "a code block carries no inline model, so it cannot be selected"
        );
        // Every run knows the top-level block it was drawn in, and the
        // blocks only ever move forwards.
        let blocks: Vec<usize> = runs(&m).iter().map(|r| r.block).collect();
        assert!(blocks.windows(2).all(|p| p[0] <= p[1]), "{blocks:?}");
        assert_eq!(blocks[0], 0);
        // The two list items share their block and have ids of their own.
        assert_eq!(blocks[2], blocks[3]);
        assert_ne!(runs(&m)[2].rich, runs(&m)[3].rich);
    }

    #[test]
    fn a_callouts_title_comes_before_its_body() {
        let m = model("> [!note] Heads up\n> the body\n");
        assert_eq!(texts(&m), ["Heads up", "the body"]);
    }

    #[test]
    fn an_anchor_below_the_head_is_ordered_for_painting() {
        let m = model("one\n\ntwo\n");
        let r = runs(&m);
        let (first, second) = (at(&m, 0, 2), at(&m, 1, 1));
        assert_eq!(ordered(&r, second, first), Some((first, second)));
        assert_eq!(ordered(&r, first, second), Some((first, second)));
        // Inside one run it is the offsets that order the pair.
        let (low, high) = (at(&m, 0, 1), at(&m, 0, 3));
        assert_eq!(ordered(&r, high, low), Some((low, high)));
        // An end naming a run this note has not got is no selection at
        // all, which is what an anchor left over from another note is.
        let stray = ReadingPos {
            block: 0,
            rich: usize::MAX,
            offset: 0,
        };
        assert_eq!(ordered(&r, stray, first), None);
        assert_eq!(ordered(&r, first, stray), None);
    }

    #[test]
    fn a_selection_across_blocks_copies_a_line_for_each() {
        let m = model("# Heading\n\nfirst para\n\nsecond para\n");
        let r = runs(&m);
        let (from, to) = (at(&m, 0, 3), at(&m, 2, 6));
        assert_eq!(selected_text(&r, from, to), "ding\nfirst para\nsecond");
        // The same selection dragged the other way copies the same text.
        assert_eq!(selected_text(&r, to, from), "ding\nfirst para\nsecond");
        // Three runs are touched: the first and last partly, the middle
        // one whole.
        assert_eq!(
            selected_ranges(&r, from, to),
            vec![(0, 3..7), (1, 0..10), (2, 0..6)]
        );
    }

    #[test]
    fn a_tables_cells_copy_tab_separated_and_its_rows_by_line() {
        let m = model("| a | b |\n| - | - |\n| c | d |\n");
        let r = runs(&m);
        let to = note_end(&r).unwrap();
        assert_eq!(selected_text(&r, at(&m, 0, 0), to), "a\tb\nc\td");
    }

    #[test]
    fn the_note_ends_with_its_last_run_and_a_note_with_no_text_nowhere() {
        let m = model("alpha\n\nbeta\n");
        let r = runs(&m);
        let to = note_end(&r).unwrap();
        assert_eq!(to, at(&m, 1, 4));
        assert_eq!(selected_text(&r, at(&m, 0, 0), to), "alpha\nbeta");
        // A note that is nothing but a code block has no selectable run.
        let bare = model("```\ncode\n```\n");
        assert!(runs(&bare).is_empty());
        assert_eq!(note_end(&runs(&bare)), None);
    }

    #[test]
    fn an_empty_selection_covers_no_runs_and_copies_nothing() {
        let m = model("alpha\n\nbeta\n");
        let r = runs(&m);
        let caret = at(&m, 0, 2);
        assert_eq!(selected_ranges(&r, caret, caret), Vec::new());
        assert_eq!(selected_text(&r, caret, caret), "");
        // Two ends in different runs that still cover no bytes: the end of
        // one run and the start of the next. Nothing is copied, so no
        // stray newline is either.
        assert_eq!(selected_text(&r, at(&m, 0, 5), at(&m, 1, 0)), "");
    }

    #[test]
    fn an_offset_past_a_runs_text_is_clamped_rather_than_slicing_it() {
        let m = model("héllo\n");
        let r = runs(&m);
        // Past the end.
        assert_eq!(selected_text(&r, at(&m, 0, 0), at(&m, 0, 99)), "héllo");
        // Inside the two bytes of the é: the cut walks back to the
        // boundary below it.
        assert_eq!(selected_text(&r, at(&m, 0, 0), at(&m, 0, 2)), "h");
    }

    #[test]
    fn a_double_click_takes_the_word_under_it() {
        assert_eq!(word_at("the quick brown", 4), 4..9);
        assert_eq!(word_at("the quick brown", 7), 4..9);
        // A press at the very end takes the word before it.
        assert_eq!(word_at("the quick brown", 15), 10..15);
        // Spaces and punctuation are a run of their own, so a press always
        // takes something.
        assert_eq!(word_at("a, b", 1), 1..3);
        assert_eq!(word_at("", 0), 0..0);
        // An apostrophe is part of the word, as a browser's word select
        // treats one.
        assert_eq!(word_at("don't stop", 2), 0..5);
    }

    #[test]
    fn the_selection_wash_splits_the_style_runs_it_overlaps() {
        let bold = HighlightStyle {
            font_weight: Some(gpui::FontWeight::BOLD),
            ..Default::default()
        };
        let wash = hsla(0.5, 0.5, 0.5, 0.3);
        // "plain bold plain" with the bold run at 6..10, selected from
        // inside it to the middle of the plain tail.
        let out = with_selection(vec![(6..10, bold)], "plain bold plain", 8..14, wash);
        let ranges: Vec<Range<usize>> = out.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(ranges, vec![6..8, 8..10, 10..14]);
        assert_eq!(out[0].1.background_color, None, "outside the selection");
        assert_eq!(out[1].1.background_color, Some(wash));
        assert_eq!(
            out[1].1.font_weight, bold.font_weight,
            "the wash is behind the style the model gave the run"
        );
        assert_eq!(out[2].1.background_color, Some(wash));
        // Sorted and non-overlapping, which is what
        // `StyledText::with_highlights` needs of its list.
        assert!(out.windows(2).all(|p| p[0].0.end <= p[1].0.start));
        // An empty selection leaves the runs exactly as they were.
        assert_eq!(
            with_selection(vec![(6..10, bold)], "plain bold plain", 3..3, wash),
            vec![(6..10, bold)]
        );
    }
}
