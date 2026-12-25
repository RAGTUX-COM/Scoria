//! The `table` layout: a header row over virtualised rows.
//!
//! The shape is Obsidian's own, read off a running 1.14.5 over CDP
//! (`tools/obsidian-probe/results/2026-10-25-bases.json`; the prose is in
//! [[Specification#Observed Bases table view, Obsidian 1.14.5 (installer build 1.13.7)]]):
//!
//! - a **header row** of column display names, each header a fixed-width box
//!   (`columnSize` when the view carries one) with the last column taking the
//!   rest of the width. Observed on `Layout.base`: three headers at x 344, 436
//!   and 524, 92, 88 and 487 wide, 30 px tall, abutting with no gap, the first
//!   flush with the pane's left edge (ribbon 44 + sidebar 300 = 344), and the
//!   last one far wider than its text;
//! - the **rows** beneath it, each cell drawn by its `CellKind`, which is
//!   Obsidian's `data-property-type`: `text`, a `number`, or a **disabled
//!   checkbox** whose text is empty even when the value is `true`
//!   (`<div class="bases-table-cell bases-rendered-value"
//!   data-property-type="checkbox"><input disabled type="checkbox">`);
//! - the `file.name` column as an internal link, which is the one cell the run
//!   rendered as a `span.internal-link` rather than as plain text.
//!
//! The scroll body is virtualised: Obsidian's own table keeps `scrollEl` and
//! `theadEl` apart and calls `updateVirtualDisplay()` on resize, so the header
//! stays put while the rows scroll, and a few thousand rows cost only what is
//! on screen. The list is variable-height because a group header is not a row,
//! and a variable-height [`gpui::list`] must be **reset** when the data
//! changes — a splice lands at the end — so every rebuild goes through
//! [`BasesView::rebuild`](crate::bases::BasesView).
//!
//! The header is also where the table is **written through**: a right-click
//! on one opens the column's context menu and the right edge of one drags the
//! column wider, both of which live in [`edit`](crate::bases::edit) because
//! what they write is observed there. A cell typed into writes the note, not
//! the base, and that is in the same module.

#[cfg(test)]
use crate::bases::cells::lines_for;
use crate::bases::cells::{
    cell_address, cell_text, checkbox, group_header, lines_for_table, renders_as_link, row_of,
    Line, CELL_PAD,
};
use crate::bases::edit::{editable_key, ColumnDrag, HeaderMove, CELL_KEY, CELL_LIST_KEY};
use crate::bases::view::BasesView;
use crate::bases::writes::{sort_direction, DESC};
use crate::theme::{Theme, FONT_UI_SMALL};
use gpui::{
    div, list, prelude::*, px, AnyElement, ClickEvent, Context, DragMoveEvent, ListAlignment,
    ListState, MouseButton, MouseDownEvent, SharedString, Window,
};
use scoria_bases::{CellKind, Column, Row, Table, TableLayout, Value};
use serde_json::{json, Value as Json};

/// The height of a column header, observed: the right-click target of a
/// header on `Layout.base` is 30 px tall.
pub const HEADER_HEIGHT: f32 = 30.;

/// The height of a row at the default `rowHeight` (`""`, Short).
///
/// **Unprobed.** The table layout carries `getRowBaseHeight()` and
/// `getRowHeightMult()`, but both are Obsidian's own source and were left out
/// of the run, and no row's rect was measured. A Short row the height of the
/// header it sits under is the reading consistent with the rest of the shell.
pub const ROW_HEIGHT: f32 = 30.;

/// The narrowest a column is drawn at.
///
/// Read off the two unsized columns of `Layout.base`: "file name" came out
/// 92 px and "status" 88 px, four pixels apart over three characters of
/// difference, so 88 is a floor the shorter label did not clear rather than
/// its content width. The table layout's own `minColWidth` field agrees that
/// there is one.
pub const MIN_COLUMN_WIDTH: f32 = 88.;

/// The widest an unsized column is drawn at. **Unprobed** — `maxColWidth` is
/// a field of the layout, but no column ever reached it in the run.
pub const MAX_COLUMN_WIDTH: f32 = 400.;

/// How wide the grab area at a header's right edge is. **Unprobed**: that a
/// header drag resizes the column is observed, but the grip itself was never
/// measured. 6 px is the narrowest target the rest of the shell uses.
pub const GRIP_WIDTH: f32 = 6.;

/// The anchor key the header row records its box under, so a page opened
/// from a header can hang under that header.
pub const HEADER_ROW_KEY: u64 = 0x4845_4144_4552;

/// A header drag in flight: the column whose right edge is moving and the
/// width it is at. Only the drawing uses it; `columnSize` is written once, at
/// the end of the drag, by
/// [`BasesView::finish_column_resize`](crate::bases::BasesView).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnResize {
    pub column: usize,
    pub width: f32,
}

/// What the table layout keeps between renders.
pub struct TableState {
    /// The scroll body, flattened: group headers interleaved with rows.
    pub lines: Vec<Line>,
    /// One width per column, in the order the table lists them.
    pub widths: Vec<f32>,
    /// The height of one row, from the view's `rowHeight`.
    pub row_height: f32,
    /// Whether the last column stretches to the rest of the width.
    ///
    /// Observed for an **unsized** last column: the third header of
    /// `Layout.base` came out 487 px, far wider than its text. A column the
    /// view's `columnSize` names is drawn at the width it names — "a resized
    /// column writes `columnSize` as a px map (`file.name: 232`), and the
    /// header then measures 232" — so a sized last column does not stretch.
    /// **Unprobed**: the fixture's sized column was its first.
    pub stretch_last: bool,
    /// A header drag in flight, which the widths already follow.
    pub resize: Option<ColumnResize>,
    /// A header being dragged to another slot: the slot the drop line marks.
    pub drop_at: Option<usize>,
    /// The table's own cursor -- a line and a column -- which Tab, the
    /// arrows, Enter, Delete and typing act on. 1.14.5 read as invisible;
    /// 1.15.1 rings it while the view has focus (`2026-11-16` `s01`), and
    /// [`TableState::corner`] and [`TableState::all`] make it a range.
    pub focused: Option<(usize, usize)>,
    /// The range's far corner, in row ordinals: see
    /// [`scoria_bases::selection::Selection`].
    pub corner: Option<scoria_bases::selection::CellAt>,
    /// Ctrl+A's or a paste's range, which the cursor need not be a corner of.
    pub all: Option<scoria_bases::selection::CellRange>,
    /// Whether the view itself holds the keyboard, not a field inside it:
    /// the cursor's ring and the range's wash are drawn only then
    /// (`.bases-table-container:focus`, observed).
    pub view_focused: bool,
    pub list: ListState,
}

impl Default for TableState {
    fn default() -> TableState {
        TableState {
            lines: Vec::new(),
            widths: Vec::new(),
            row_height: ROW_HEIGHT,
            stretch_last: true,
            resize: None,
            drop_at: None,
            focused: None,
            corner: None,
            all: None,
            view_focused: false,
            list: ListState::new(0, ListAlignment::Top, px(400.)),
        }
    }
}

impl TableState {
    /// What the control socket reports for the table layout.
    pub fn state_json(&self) -> Json {
        json!({
            "lines": self.lines.len(),
            "widths": self.widths,
            "row_height": self.row_height,
            "stretch_last": self.stretch_last,
            "resize": self.resize.map(|r| json!({ "column": r.column, "width": r.width })),
            "focused": self.focused.map(|(line, column)| json!({ "line": line, "column": column })),
        })
    }
}

impl BasesView {
    /// Rebuilds the scroll body and the measurements that depend on it.
    ///
    /// The list is **reset** rather than spliced: a splice on a
    /// variable-height list lands at the end, so rows would silently stop
    /// following the data. A base is redrawn only when the file or the vault
    /// changed, where Obsidian starts the view from its top too.
    pub(super) fn rebuild_table(&mut self) {
        let grouped = self.view().is_some_and(|v| v.group_by.is_some());
        let layout = match self.layout() {
            scoria_bases::Layout::Table(table) => table.clone(),
            _ => TableLayout::default(),
        };
        let summaries = self.group_summaries_drawn();
        let (lines, widths, stretch_last) = match self.table() {
            Some(table) => (
                lines_for_table(table, grouped, summaries, &|g| self.is_folded(g)),
                column_widths(&table.columns, &layout),
                stretches_last(&table.columns, &layout),
            ),
            None => (Vec::new(), Vec::new(), true),
        };
        self.table_state.lines = lines;
        self.table_state.widths = widths;
        // A sorted, unsized column makes room for its chevron (the 20 px
        // `bases-table-header-sort` box), so the label is not cut for it.
        if let (Some(table), Some(view)) = (self.table(), self.view()) {
            let sorted: Vec<bool> = table
                .columns
                .iter()
                .map(|col| {
                    layout.width_of(&col.id).is_none() && sort_direction(view, &col.id).is_some()
                })
                .collect();
            for (w, sorted) in self.table_state.widths.iter_mut().zip(sorted) {
                if sorted {
                    *w += 22.;
                }
            }
        }
        self.table_state.stretch_last = stretch_last;
        self.table_state.row_height = ROW_HEIGHT * layout.row_height.mult();
        // A rebuild under a header drag — the watcher re-resolving the table
        // while a column is being pulled wider — must not snap the edge back
        // to the width the file still has.
        if let Some(resize) = self.table_state.resize {
            if let Some(slot) = self.table_state.widths.get_mut(resize.column) {
                *slot = resize.width;
            }
        }
        // An open cell field follows its note: a rebuild re-flattens the
        // body, so the row can move under it -- a list cell stays open over
        // its own writes, which can re-sort the table -- or go away, and the
        // field with it.
        let mut open_at = None;
        if let Some((line, column, path, key)) = self
            .editing
            .cell
            .as_ref()
            .map(|e| (e.line, e.column, e.path.clone(), e.key.clone()))
        {
            let is_note = |at: usize| {
                self.table_state
                    .lines
                    .get(at)
                    .and_then(|line| self.table().and_then(|t| row_of(t, *line)))
                    .is_some_and(|row| row.file.path == path)
            };
            let now = Some(line)
                .filter(|at| is_note(*at))
                .or_else(|| (0..self.table_state.lines.len()).find(|at| is_note(*at)));
            match now {
                Some(now) => {
                    open_at = Some((now, now != line));
                    if let Some(edit) = self.editing.cell.as_mut() {
                        edit.line = now;
                    }
                    self.table_state.focused = Some((now, column));
                    self.refresh_pills(&path, &key);
                }
                None => {
                    self.editing.cell = None;
                    self.editing.pills = None;
                }
            }
        }
        // A write from a paste or a Delete comes back as a rebuild, and
        // Obsidian keeps the range up over it; a range the new rows no longer
        // reach goes.
        let rows = self
            .table_state
            .lines
            .iter()
            .filter(|l| matches!(l, Line::Row { .. }))
            .count();
        let columns = self.table().map_or(0, |t| t.columns.len());
        let inside = |(r, c): (usize, usize)| r < rows && c < columns;
        if self.table_state.corner.is_some_and(|at| !inside(at)) {
            self.table_state.corner = None;
        }
        if self
            .table_state
            .all
            .is_some_and(|r| !inside((r.bottom, r.end)))
        {
            self.table_state.all = None;
        }
        if self
            .table_state
            .focused
            .is_some_and(|(l, c)| l >= self.table_state.lines.len() || c >= columns)
        {
            self.table_state.focused = None;
            self.table_state.corner = None;
            self.table_state.all = None;
        }
        let count = self.table_state.lines.len();
        let top = self.table_state.list.logical_scroll_top();
        self.table_state.list.reset(count);
        // Except under an open cell, which has to stay on screen to be typed
        // in: the scroll is kept, or follows the row where it moved.
        match open_at {
            Some((_, false)) => self.table_state.list.scroll_to(top),
            Some((line, true)) => self.table_state.list.scroll_to(gpui::ListOffset {
                item_ix: line,
                offset_in_item: px(0.),
            }),
            None => {}
        }
    }

    /// The header row over the virtualised body, or the empty state when the
    /// view resolved to no rows at all, and the column menu over both.
    ///
    /// Header and body share one box so a header drag keeps being followed
    /// once the pointer has left the 30 px header:
    /// [`gpui::InteractiveElement::on_drag_move`] reports every move while the
    /// drag that started on a grip is alive, and the box's own left edge is
    /// the table's, which is what the width is measured from.
    pub(super) fn render_table(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(table) = self.table() else {
            return Vec::new();
        };
        let header = self.render_header(table, theme, cx);
        let embedded = self.is_embedded();
        let drop_line = self
            .table_state
            .drop_at
            .map(|slot| self.table_state.widths.iter().take(slot).sum::<f32>() - 1.);
        let table_height = HEADER_HEIGHT
            + self
                .table_state
                .lines
                .iter()
                .map(|line| match line {
                    Line::Row { .. } => self.table_state.row_height,
                    Line::Group(_) => crate::bases::cells::GROUP_HEIGHT,
                    Line::Summary(_) => super::summary::SUMMARY_HEIGHT,
                })
                .sum::<f32>();
        // Observed on 1.15.1 (`2026-12-10-gate-day6.json`, `s40`): a view
        // with summaries draws the foot row (`.bases-tr.bases-table-footer`,
        // a child of the view after the scroller, `position: sticky`)
        // whether it groups or not -- a grouped one has a row under each
        // heading *and* the foot. It comes straight after the last row
        // (`foot.top` 478 was the container's bottom) and stays at the
        // bottom of the pane once the table is taller than it (`a group
        // that scrolls: the foot stays`). The 1.14.5 run's `s18` read
        // `footer: null` while grouped; 1.15.1 does not.
        let footer = (self.view().is_some_and(super::summary::has_summaries)
            && !self.table_state.lines.is_empty())
        .then(|| self.render_summary_row(None, theme, cx));
        let content_height = table_height - HEADER_HEIGHT;
        let body = if self.table_state.lines.is_empty() {
            self.render_empty(theme)
        } else if embedded {
            // An embed is as tall as its rows and scrolls with the note
            // (observed: `overflowY: visible`, `maxHeight: none`), so the
            // lines are laid out in full rather than virtualised.
            let count = self.table_state.lines.len();
            div()
                .flex()
                .flex_col()
                .w_full()
                .children((0..count).map(|ix| self.line_element(ix, cx)))
                .into_any_element()
        } else {
            let scroller = div().min_h(px(0.)).w_full();
            // With a foot the scroller is as tall as its lines and gives way
            // when the pane is shorter, so the foot follows the last row or
            // sits at the pane's bottom; without one it takes the pane.
            let scroller = if footer.is_some() {
                scroller.h(px(content_height)).flex_shrink(1.)
            } else {
                scroller.flex_1()
            };
            scroller
                .child(
                    list(
                        self.table_state.list.clone(),
                        cx.processor(Self::render_line),
                    )
                    .size_full(),
                )
                .into_any_element()
        };
        let mut body = vec![div()
            .flex()
            .flex_col()
            .when(!embedded, |d| d.flex_1().min_h(px(0.)))
            .w_full()
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ColumnDrag>, _, cx| {
                    let column = event.drag(cx).column;
                    this.resize_column(column, event.event.position.x, event.bounds.left(), cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.finish_column_resize(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.table_state.drop_at = None;
                    this.finish_column_resize(cx)
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<HeaderMove>, _, cx| {
                    this.header_drag_over(event.event.position.x, event.bounds.left(), cx);
                }),
            )
            .on_drop(cx.listener(|this, drag: &HeaderMove, _, cx| {
                if let Some(to) = this.table_state.drop_at {
                    this.drop_column(drag.column, to, cx);
                }
            }))
            .relative()
            .child(header)
            .child(body)
            .when_some(footer, |d, row| d.child(row))
            .when_some(drop_line, |d, x| {
                // Obsidian's `table-drag-target mod-col`: a line at the slot's
                // left edge, the table's own height, in the accent colour.
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .h(px(table_height))
                        .left(px(x))
                        .w(px(2.))
                        .bg(theme.tokens.interactive_accent),
                )
            })
            .into_any_element()];
        body.extend(self.render_header_menu(theme, cx));
        body.extend(self.render_cell_suggestions(theme, cx));
        body
    }

    /// The header row: one box per column, abutting, an unsized last column
    /// taking the rest of the width, over a hairline.
    ///
    /// Each header is also its own target: a right-click opens the column's
    /// context menu and the 6 px at its right edge drag the column wider.
    fn render_header(&self, table: &Table, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let last = table.columns.len().saturating_sub(1);
        let stretch_last = self.table_state.stretch_last;
        let view = self.view().cloned();
        let props = match (self.base(), view.as_ref()) {
            (Some(base), Some(view)) => self.properties_of(base, view),
            (Some(base), None) => {
                let view = self.showing_view(base);
                self.properties_of(base, &view)
            }
            _ => Vec::new(),
        };
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .relative()
            .w_full()
            .h(px(HEADER_HEIGHT))
            // `.bases-thead`: its own ground over a `--bases-table-border-color`
            // rule (probe of 2026-11-04, `theme-plugins.mjs`).
            .bg(theme.tokens.bases_table_header_background)
            .border_b_1()
            .border_color(theme.tokens.bases_table_border_color)
            .child(self.measure(HEADER_ROW_KEY))
            .children(table.columns.iter().enumerate().map(|(ix, col)| {
                let width = self
                    .table_state
                    .widths
                    .get(ix)
                    .copied()
                    .unwrap_or(MIN_COLUMN_WIDTH);
                // The type icon before the name is the properties panel's own
                // for the same id: `info` for `file.*`, `square-function`
                // for a formula, the kind's icon for a note property
                // (observed, `s08` `headerDom`).
                let icon_name = props
                    .iter()
                    .find(|p| crate::bases::writes::same_property(&p.id, &col.id))
                    .map(|p| p.panel_icon())
                    .unwrap_or("text");
                // `chevron-down` while the column sorts Z -> A (observed on a
                // `file.name DESC` sort); `chevron-up` for A -> Z is the
                // reading of the other half.
                let sort = view.as_ref().and_then(|v| sort_direction(v, &col.id));
                let chevron = sort.as_deref().map(|d| {
                    if d == DESC {
                        "chevron-down"
                    } else {
                        "chevron-up"
                    }
                });
                let mut cell = div()
                    .id(("bases-header", ix))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .h_full()
                    .px(px(CELL_PAD))
                    .overflow_hidden()
                    .text_size(px(FONT_UI_SMALL))
                    .text_color(theme.tokens.bases_table_header_color)
                    .hover(|s| s.bg(theme.tokens.bases_table_header_background_hover))
                    .when(ix > 0, |d| {
                        d.border_l_1().border_color(theme.tokens.table_border_color)
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.open_header_menu(ix, event.position, cx)
                        }),
                    )
                    // The header itself drags to another slot; a plain click
                    // does nothing (observed: `leftClick` raised no surface).
                    .on_drag(HeaderMove { column: ix }, |drag, _, _, cx| {
                        cx.new(|_| drag.clone())
                    });
                cell = if ix == last && stretch_last {
                    cell.flex_1().min_w(px(width))
                } else {
                    cell.flex_shrink_0().w(px(width))
                };
                let label_color = theme.tokens.bases_table_header_color;
                cell.child(crate::assets::icon(icon_name, 16., label_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(SharedString::from(col.display.clone())),
                    )
                    .children(chevron.map(|name| {
                        div()
                            .flex_shrink_0()
                            .w(px(20.))
                            .h_full()
                            .mr(px(2.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::assets::icon(name, 14., theme.tokens.text_muted))
                    }))
                    .child(
                        div()
                            .id(("bases-header-grip", ix))
                            .absolute()
                            .top(px(0.))
                            .right(px(0.))
                            .w(px(GRIP_WIDTH))
                            .h_full()
                            .cursor_col_resize()
                            // `.bases-table-header-resizer:hover`: the
                            // divider's hover colour (`--color-accent` only
                            // while dragging, `is-active`).
                            .hover(|s| s.bg(theme.tokens.divider_color_hover))
                            .on_drag(ColumnDrag { column: ix }, |drag, _, _, cx| {
                                cx.stop_propagation();
                                cx.new(|_| drag.clone())
                            })
                            // The press that starts the drag is not a press on
                            // the header, which would open its menu.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    )
            }))
            .into_any_element()
    }

    fn render_line(&mut self, ix: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.line_element(ix, cx)
    }

    /// One line of the body, by index: a group header or a row.
    fn line_element(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let Some(line) = self.table_state.lines.get(ix).copied() else {
            return div().into_any_element();
        };
        let Some(table) = self.table() else {
            return div().into_any_element();
        };
        match line {
            Line::Group(g) => {
                let Some(group) = table.groups.get(g) else {
                    return div().into_any_element();
                };
                // A click anywhere on the heading folds the group or opens
                // it (`s31`: on the value, the label, the chevron and the
                // far right alike); the cursor stays the default one.
                let folded = self.is_folded(group);
                group_header(ix, &self.group_label(), &group.value, Some(folded), &theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(g, cx)))
                    .into_any_element()
            }
            Line::Row { .. } => {
                let Some(row) = row_of(table, line).cloned() else {
                    return div().into_any_element();
                };
                self.render_row(ix, &row, &theme, cx)
            }
            Line::Summary(g) => self.render_summary_row(Some(g), &theme, cx),
        }
    }

    /// One row: a cell per column.
    ///
    /// What a click on a cell does is this build's reading, and **unprobed**:
    /// a cell the frontmatter owns opens the field over it, and every other
    /// cell — a `file.*` the filesystem owns, a `formula.*` that is computed —
    /// activates the file, which is what the read-only first cut did for all
    /// of them. The cursor says which is which, so a cell that refuses is
    /// drawn as refusing rather than dropping the click.
    fn render_row(
        &self,
        ix: usize,
        row: &Row,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use scoria_bases::rule::PropertyKind;
        let last = row.cells.len().saturating_sub(1);
        let columns: Vec<Column> = self.table().map(|t| t.columns.clone()).unwrap_or_default();
        // The column of this row a field is open over, if any.
        let open = self
            .editing
            .cell
            .as_ref()
            .filter(|edit| edit.line == ix)
            .map(|edit| edit.column);
        let field = self.editing.field.clone();
        // The range's wash and the cursor's ring, drawn only while the view
        // itself holds the keyboard (`.bases-table-container:focus`).
        let focused_view = self.table_state.view_focused && self.editing.cell.is_none();
        let range = focused_view.then(|| self.selected_range()).flatten();
        let ring_at = self
            .table_state
            .focused
            .filter(|(line, _)| focused_view && *line == ix)
            .map(|(_, column)| column);
        let in_range: Vec<bool> = (0..row.cells.len())
            .map(|c| self.cell_in_range(range, ix, c))
            .collect();
        div()
            .id(("bases-row", ix))
            .flex()
            .flex_row()
            .w_full()
            .h(px(self.table_state.row_height))
            .border_b_1()
            .border_color(theme.tokens.table_border_color)
            // Transparent by default: a row has no hover wash of its own.
            .hover(|s| s.bg(theme.tokens.bases_table_row_background_hover))
            .children(row.cells.iter().enumerate().map(|(c, cell)| {
                let width = self
                    .table_state
                    .widths
                    .get(c)
                    .copied()
                    .unwrap_or(MIN_COLUMN_WIDTH);
                let column = columns.get(c);
                let link = column.is_some_and(|col| renders_as_link(col, cell));
                let is_name = column.is_some_and(|col| {
                    matches!(&col.source, scoria_bases::ColumnSource::File(f) if f.eq_ignore_ascii_case("name"))
                });
                let key = column.and_then(editable_key).map(str::to_string);
                let kind = key.as_deref().map(|k| self.note_kind(k));
                let mut box_ = div()
                    .id(SharedString::from(format!("bases-cell-{ix}-{c}")))
                    .group("bases-cell")
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .px(px(CELL_PAD))
                    .overflow_hidden()
                    .text_size(px(FONT_UI_SMALL))
                    .when(c > 0, |d| d.border_l_1().border_color(theme.tokens.table_border_color));
                box_ = if c == last && self.table_state.stretch_last {
                    box_.flex_1().min_w(px(width))
                } else {
                    box_.flex_shrink_0().w(px(width))
                };
                // A field is open over this very cell: it draws instead of the
                // value inside Obsidian's 2 px accent ring, and a press
                // anywhere else commits it.
                if open == Some(c) {
                    if let Some(field) = field.clone() {
                        // `.bases-td:focus-within`: the cell's active ground
                        // inside the `--bases-table-cell-shadow-focus` ring.
                        let ringed = box_
                            .px(px(0.))
                            .border_2()
                            .border_color(crate::theme::ring(
                                &theme.tokens.bases_table_cell_shadow_focus,
                            ))
                            .bg(theme.tokens.bases_table_cell_background_active)
                            .on_mouse_down_out(
                                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                                    // The suggestions hang outside the cell
                                    // and are part of it.
                                    let on_list = this
                                        .anchor(CELL_LIST_KEY)
                                        .is_some_and(|b| b.contains(&event.position));
                                    if !on_list {
                                        this.commit_cell_edit(cx);
                                    }
                                }),
                            )
                            .child(self.measure(CELL_KEY));
                        return match self.editing.pills.clone() {
                            Some(pills) => self.render_open_pills(ringed, pills, field, ix, c, theme, cx),
                            None => ringed.child(field),
                        };
                    }
                }
                // `.bases-table-selection`: the accent at a tenth over every
                // cell of the range (`--bases-table-cell-background-selected`,
                // the same mix as `--table-selection`).
                if in_range.get(c).copied().unwrap_or(false) {
                    box_ = box_.bg(theme.tokens.table_selection);
                }
                // `.bases-table-active-cell`: a 2 px ring, radius 2, in
                // `--background-modifier-border-focus` (#555) on a lone
                // cursor and in the accent (`--bases-table-cell-shadow-focus`)
                // at the cursor of a range (observed, `s01`).
                if ring_at == Some(c) {
                    let color = if range.is_some() {
                        crate::theme::ring(&theme.tokens.bases_table_cell_shadow_focus)
                    } else {
                        theme.tokens.background_modifier_border_focus
                    };
                    box_ = box_.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .border_2()
                            .rounded(px(2.))
                            .border_color(color),
                    );
                }
                let path = row.file.path.clone();
                let menu_path = row.file.path.clone();
                box_ = match (kind, cell.kind, is_name) {
                    // The name is an internal link: a click opens the note,
                    // a right click raises the file menu (observed, `s09`
                    // `nameLinkClick`, `s24` `linkMenu`). A Shift+click on
                    // any cell runs the range to it (`s02`).
                    (_, _, true) => box_
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.modifiers().shift {
                                this.shift_click(ix, c, window, cx);
                            } else {
                                this.collapse_selection();
                                this.open(path.clone(), cx)
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.file_menu(menu_path.clone(), event.position, cx)
                            }),
                        ),
                    // A boolean has no text to type, so the click flips it
                    // (observed: the checkbox writes on click).
                    // A Shift+click on its margin selects and flips nothing
                    // (`s02`).
                    (Some(_), CellKind::Checkbox, _) => box_.cursor_pointer().on_click(
                        cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.modifiers().shift {
                                this.shift_click(ix, c, window, cx);
                            } else {
                                this.collapse_selection();
                                this.toggle_checkbox_cell(ix, c, cx)
                            }
                        }),
                    ),
                    // Every other frontmatter cell clicks straight into its
                    // editor.
                    (Some(_), _, _) => box_.cursor_text().on_click(cx.listener(
                        move |this, event: &ClickEvent, window, cx| {
                            if event.modifiers().shift {
                                this.shift_click(ix, c, window, cx);
                            } else {
                                this.start_cell_edit(ix, c, window, cx)
                            }
                        },
                    )),
                    // A `file.*` or formula cell is read-only: a click only
                    // puts the cursor on it (observed: no file opened, the
                    // cursor moved).
                    (None, _, _) => box_.on_click(cx.listener(
                        move |this, event: &ClickEvent, window, cx| {
                            if event.modifiers().shift {
                                this.shift_click(ix, c, window, cx);
                            } else {
                                this.place_cursor(ix, c, window, cx);
                            }
                        },
                    )),
                };
                match (kind, cell.kind) {
                    // A boolean is Obsidian's checkbox, so there is no text
                    // even when the value is `true`.
                    (_, CellKind::Checkbox) => {
                        box_.child(checkbox(matches!(cell.value, Value::Bool(true)), theme))
                    }
                    // A list draws its items as pills (`multi-select-pill`),
                    // which is what the editor keeps for a list property.
                    (Some(PropertyKind::List) | Some(PropertyKind::Tags), _) => {
                        // `.multi-select-pill`: the pill tokens, a bordered
                        // box as in the properties block.
                        box_.gap(px(4.)).children(list_items(cell).into_iter().map(|item| {
                            div()
                                .flex_shrink_0()
                                .px(px(6.))
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .rounded(px(4.))
                                .bg(theme.tokens.pill_background)
                                .border_1()
                                .border_color(theme.tokens.pill_border_color)
                                .text_size(px(FONT_UI_SMALL))
                                .text_color(theme.tokens.pill_color)
                                .child(SharedString::from(item))
                        }))
                    }
                    // A date cell carries *Open daily note* (`lucide-link`,
                    // 22 by 22 at the cell's right, shown on hover), which
                    // opens the daily note of that day.
                    (Some(PropertyKind::Date) | Some(PropertyKind::DateTime), _) => {
                        let date = match &cell.value {
                            Value::Date(d) => Some(d.at.date()),
                            _ => None,
                        };
                        box_.text_color(theme.tokens.text_normal)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(SharedString::from(cell_text(cell))),
                            )
                            .when_some(date, |d, date| {
                                d.child(
                                    div()
                                        .id(("bases-cell-daily", ix * 4096 + c))
                                        .flex_shrink_0()
                                        .size(px(22.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .opacity(0.)
                                        .group_hover("bases-cell", |s| s.opacity(1.))
                                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                        .tooltip(crate::canvas::menu::tooltip("Open daily note"))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.stop_propagation();
                                            cx.emit(super::view::BasesEvent::OpenDaily { date });
                                        }))
                                        .child(crate::assets::icon("link", 16., theme.tokens.icon_color)),
                                )
                            })
                    }
                    // **Unprobed**: no number column's alignment was measured;
                    // right is the convention a number column reads in.
                    (_, CellKind::Number) => box_.justify_end().text_color(theme.tokens.text_normal).child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(SharedString::from(cell_text(cell))),
                    ),
                    (_, CellKind::Text) => {
                        let text = div()
                            .id(SharedString::from(format!("bases-cell-text-{ix}-{c}")))
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(SharedString::from(cell_text(cell)));
                        // An address is a link of its own in the cell: a
                        // click on the words opens it and a right click
                        // raises its two rows, while the cell around it
                        // still opens its editor (`link-places.mjs` `p05`).
                        let address = cell_address(cell);
                        let link = link || address.is_some();
                        let text = match address {
                            Some(address) => {
                                let (open, menu) = (address.clone(), address);
                                text.cursor_pointer()
                                    .underline()
                                    .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                                        // A double click opens it once.
                                        let press = crate::properties::link_press(
                                            event.modifiers().shift,
                                            event.click_count(),
                                        );
                                        if let Some(follows) = press {
                                            cx.stop_propagation();
                                            if follows {
                                                cx.emit(super::view::BasesEvent::OpenAddress(open.clone()));
                                            }
                                        }
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            cx.emit(super::view::BasesEvent::AddressMenu {
                                                address: menu.clone(),
                                                position: event.position,
                                            });
                                        }),
                                    )
                            }
                            None => text,
                        };
                        // The name's link previews its file, anchored on the
                        // link's own text as Obsidian's `span.internal-link`
                        // is (`s11` `bases`).
                        let text = if is_name {
                            // Obsidian's link is an inline span, 17 px tall
                            // at this size: the box the popover hangs under.
                            // The cell centres it, so the text does not move.
                            let text = text.line_height(px(17.));
                            let path = row.file.path.clone();
                            let this = cx.weak_entity();
                            crate::hover_preview::hover_row(text, move |over, anchor, modifiers, _, cx| {
                                let path = path.clone();
                                this.update(cx, |_, cx| {
                                    cx.emit(super::view::BasesEvent::Hover {
                                        path,
                                        over,
                                        anchor,
                                        modifiers,
                                    })
                                })
                                .ok();
                            })
                        } else {
                            text
                        };
                        box_.text_color(if link { theme.tokens.link_color } else { theme.tokens.text_normal })
                            .child(text)
                    }
                }
            }))
            .into_any_element()
    }
}

impl BasesView {
    /// A list or tags cell open for editing: Obsidian's
    /// `multi-select-container`, one `multi-select-pill` per item with its
    /// `multi-select-pill-remove-button` (a `lucide-x`, always drawn), then
    /// the `multi-select-input` — here the cell's field — which holds the
    /// focus (observed, `s24` `cells.tags`). The pill a first Backspace
    /// selected is drawn in the focus ring, as the properties block draws
    /// its own.
    #[allow(clippy::too_many_arguments)]
    fn render_open_pills(
        &self,
        ringed: gpui::Stateful<gpui::Div>,
        pills: crate::bases::edit::CellPills,
        field: gpui::Entity<crate::text_input::TextInput>,
        line: usize,
        column: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let pill_row = pills
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .px(px(6.))
                    .h(px(20.))
                    .rounded(px(4.))
                    .bg(theme.tokens.pill_background)
                    .border_1()
                    .border_color(if pills.selected == Some(i) {
                        theme.tokens.background_modifier_border_focus
                    } else {
                        theme.tokens.pill_border_color
                    })
                    .text_size(px(FONT_UI_SMALL))
                    .text_color(theme.tokens.pill_color)
                    .child(SharedString::from(item.clone()))
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "bases-cell-pill-remove-{line}-{column}-{i}"
                            )))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.remove_cell_pill(i, window, cx);
                            }))
                            .child(crate::assets::icon(
                                "x",
                                12.,
                                theme.tokens.pill_color_remove,
                            )),
                    )
            })
            .collect::<Vec<_>>();
        ringed
            .px(px(CELL_PAD - 2.))
            .gap(px(4.))
            // In a column too narrow for every pill the row is pinned at its
            // end, so the input and the pills nearest it stay in sight and
            // the first ones run out of the cell's left edge.
            .justify_end()
            .capture_action(cx.listener(Self::pill_backspace_action))
            // A click on the pills' own ground is inside the cell: it keeps
            // the cell open rather than reopening it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(pill_row)
            .child(div().flex_1().flex_shrink_0().min_w(px(40.)).child(field))
    }
}

/// The items a list cell draws as pills: the list's own values, each as
/// its text.
fn list_items(cell: &scoria_bases::Cell) -> Vec<String> {
    match &cell.value {
        Value::List(items) => items.iter().map(|v| v.to_string()).collect(),
        Value::Tags(tags) => tags.clone(),
        Value::Null => Vec::new(),
        other => vec![other.to_string()],
    }
}

/// How wide each column is drawn.
///
/// `columnSize` is observed — a header drag wrote `columnSize:` /
/// `  file.name: 232` and the header then measured 232 px — and it is one of
/// the view's layout keys, so it arrives through
/// [`scoria_bases::TableLayout`]. A column the map does not name is sized
/// from its label, floored at [`MIN_COLUMN_WIDTH`], which is the only reading
/// that fits both unsized columns of the fixture (92 for "file name", 88 for
/// "status"). The label's own width is **estimated** rather than measured: the
/// real table content-fits its header with the text it has already laid out,
/// and this element sizes its columns before the text exists.
pub fn column_widths(columns: &[Column], layout: &TableLayout) -> Vec<f32> {
    columns
        .iter()
        .map(|col| match layout.width_of(&col.id) {
            Some(w) => w,
            // ~7 px a glyph at 13 px of Inter, plus the cell's two pads
            // and the room Obsidian leaves for a header's type icon.
            None => (col.display.chars().count() as f32 * 7. + 2. * CELL_PAD + 24.)
                .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH),
        })
        .collect()
}

/// Whether the last column takes the rest of the width.
///
/// An unsized last column does, observed: the third header of `Layout.base`
/// came out 487 px wide. A column `columnSize` names is drawn at the width it
/// names — the resized `file.name` measured exactly its 232 — so a last
/// column the map names keeps that width instead of stretching, which is what
/// makes a header drag on the last column do anything at all. **Unprobed**:
/// the fixture's one sized column was its first.
pub fn stretches_last(columns: &[Column], layout: &TableLayout) -> bool {
    match columns.last() {
        Some(col) => layout.width_of(&col.id).is_none(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_bases::{Cell, ColumnSource, FileData, Group};
    use std::sync::Arc;

    fn file(path: &str) -> Arc<FileData> {
        Arc::new(FileData {
            path: path.to_string(),
            name: path.to_string(),
            basename: path.trim_end_matches(".md").to_string(),
            ..FileData::default()
        })
    }

    fn row(path: &str) -> Row {
        Row {
            file: file(path),
            cells: vec![Cell {
                value: Value::Str(path.to_string()),
                error: None,
                kind: CellKind::Text,
                text: path.to_string(),
            }],
            image: None,
        }
    }

    fn column(id: &str, display: &str, source: ColumnSource) -> Column {
        Column {
            id: id.to_string(),
            display: display.to_string(),
            source,
        }
    }

    fn table_of(rows: Vec<Row>, groups: Vec<Group>) -> Table {
        Table {
            columns: vec![column(
                "file.name",
                "file name",
                ColumnSource::File("name".into()),
            )],
            rows,
            groups,
            limited: false,
            all_groups: Vec::new(),
            unknown_kind: None,
        }
    }

    #[test]
    fn an_ungrouped_table_is_one_line_a_row() {
        let rows = vec![row("A.md"), row("B.md")];
        let table = table_of(
            rows.clone(),
            vec![Group {
                key: None,
                value: scoria_bases::Value::Null,
                rows: rows.clone(),
            }],
        );
        assert_eq!(
            lines_for(&table, false),
            vec![
                Line::Row { group: None, ix: 0 },
                Line::Row { group: None, ix: 1 },
            ]
        );
        assert_eq!(
            row_of(&table, Line::Row { group: None, ix: 1 }),
            Some(&rows[1])
        );
    }

    #[test]
    fn a_grouped_table_puts_a_header_before_each_group() {
        let a = row("A.md");
        let b = row("B.md");
        let table = table_of(
            vec![a.clone(), b.clone()],
            vec![
                Group {
                    key: None,
                    value: scoria_bases::Value::Null,
                    rows: vec![a.clone()],
                },
                Group {
                    key: Some("todo".to_string()),
                    value: scoria_bases::Value::Null,
                    rows: vec![b.clone()],
                },
            ],
        );
        assert_eq!(
            lines_for(&table, true),
            vec![
                Line::Group(0),
                Line::Row {
                    group: Some(0),
                    ix: 0
                },
                Line::Group(1),
                Line::Row {
                    group: Some(1),
                    ix: 0
                },
            ]
        );
        assert_eq!(
            row_of(
                &table,
                Line::Row {
                    group: Some(1),
                    ix: 0
                }
            ),
            Some(&b)
        );
        assert_eq!(row_of(&table, Line::Group(0)), None);
    }

    #[test]
    fn a_grouped_view_with_no_groups_falls_back_to_the_flat_rows() {
        let table = table_of(vec![row("A.md")], Vec::new());
        assert_eq!(
            lines_for(&table, true),
            vec![Line::Row { group: None, ix: 0 }]
        );
    }

    #[test]
    fn a_column_size_the_view_carries_wins_over_the_label() {
        let mut layout = TableLayout::default();
        layout.column_size.insert("file.name".to_string(), 232.);
        let widths = column_widths(
            &[column(
                "file.name",
                "file name",
                ColumnSource::File("name".into()),
            )],
            &layout,
        );
        assert_eq!(widths, vec![232.]);
    }

    #[test]
    fn only_an_unsized_last_column_stretches() {
        let columns = [
            column("file.name", "file name", ColumnSource::File("name".into())),
            column("status", "status", ColumnSource::Property("status".into())),
        ];
        let mut layout = TableLayout::default();
        assert!(stretches_last(&columns, &layout));
        layout.column_size.insert("file.name".to_string(), 232.);
        assert!(
            stretches_last(&columns, &layout),
            "a sized column that is not the last one changes nothing"
        );
        layout.column_size.insert("status".to_string(), 120.);
        assert!(!stretches_last(&columns, &layout));
        assert!(stretches_last(&[], &layout));
    }

    #[test]
    fn an_unsized_column_never_leaves_the_floor_and_ceiling() {
        let layout = TableLayout::default();
        let widths = column_widths(
            &[
                column("s", "s", ColumnSource::Property("s".into())),
                column(
                    "long",
                    &"x".repeat(200),
                    ColumnSource::Property("long".into()),
                ),
            ],
            &layout,
        );
        assert_eq!(widths[0], MIN_COLUMN_WIDTH);
        assert_eq!(widths[1], MAX_COLUMN_WIDTH);
    }
}
