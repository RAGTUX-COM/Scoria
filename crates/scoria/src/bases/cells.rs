//! What one **row** of a base, and one cell of it, draws — shared by all
//! four layouts.
//!
//! A cell's *value* is `scoria_bases::cell`'s business — null and a boolean
//! are empty, a List joins with a bare `,`, a Link is its text — and this
//! module is only the drawing: the text a cell shows, whether it shows as a
//! link, the disabled checkbox a boolean draws as, and the image a cards or
//! kanban row names.
//!
//! Every layout draws the same values, so none of this belongs to the table:
//! a card shows the same cell the table's row does, in a different box, and a
//! group header is the same header above any of them. The scroll body's own
//! shape — a group header is not a row — is here for the same reason: the
//! table and the list layouts walk the resolved table identically.

use std::path::PathBuf;

use crate::reading::EmbedSource;
use crate::theme::{Theme, FONT_UI_SMALL, FONT_UI_SMALLER};
use gpui::{div, prelude::*, px, SharedString};
use scoria_bases::{Cell, Column, ColumnSource, Group, Row, Table, Value};

/// Padding inside a cell and a header, left and right. **Unprobed**: the
/// headers of `Layout.base` abut exactly (344 + 92 = 436, 436 + 88 = 524), so
/// the padding is inside the box, but its size was never read. 8 px is the
/// shell's own (`0 8px` on a dock tab header).
pub const CELL_PAD: f32 = 8.;

/// What a cell draws.
///
/// [`Cell::text`] already carries an evaluation refusal as its content, which
/// is what Obsidian renders for one; this prefers the error anyway so a cell
/// whose text was never filled in still says why.
pub fn cell_text(cell: &Cell) -> String {
    match (&cell.error, cell.text.is_empty()) {
        (Some(e), true) => e.clone(),
        _ => cell.text.clone(),
    }
}

/// Whether a cell draws as an internal link.
///
/// The one link the run rendered is the `file.name` column's — a
/// `span.internal-link` inside a `markdown-rendered` cell where every other
/// cell is bare text — and a Link value reaches a cell as its display text, so
/// both are drawn in the link colour. **Unprobed**: whether `file.path` and
/// the other file columns are links too.
pub fn renders_as_link(column: &Column, cell: &Cell) -> bool {
    matches!(cell.value, Value::Link(_) | Value::File(_))
        || matches!(&column.source, ColumnSource::File(f) if f.eq_ignore_ascii_case("name"))
}

/// Obsidian's `<input disabled type="checkbox">`: the box the reading view's
/// property rows draw, dimmed, because a base's own cell is read-only until
/// something edits it.
pub fn checkbox(checked: bool, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .opacity(0.5)
        .w(px(theme.base_font_size))
        .h(px(theme.base_font_size))
        .border_1()
        .border_color(theme.tokens.checkbox_border_color)
        .rounded_sm()
        .when(checked, |d| {
            d.bg(theme.tokens.checkbox_color)
                .border_color(theme.tokens.checkbox_color)
                .text_color(theme.tokens.checkbox_marker_color)
                .child(crate::assets::icon(
                    "check",
                    theme.base_font_size - 4.,
                    theme.tokens.checkbox_marker_color,
                ))
        })
}

/// The visible columns as TSV: one header row of display names, tab
/// separators, no trailing newline.
///
/// **Observed**, as the bytes `bases:copy-table` put on the clipboard:
/// `status\tPrice per unit\ntodo\t0.02\ntodo\t0.06`. The results panel's
/// own *Copy to clipboard* row produces the same bytes, so both go through
/// here; a grouped view's rows come out in group order with no group
/// headings, which is [`Table::rows`] as the engine answers it.
pub fn table_tsv(table: &Table) -> String {
    let mut out = String::new();
    let heads: Vec<&str> = table.columns.iter().map(|c| c.display.as_str()).collect();
    out.push_str(&heads.join("\t"));
    for row in &table.rows {
        out.push('\n');
        let cells: Vec<String> = row.cells.iter().map(cell_text).collect();
        out.push_str(&cells.join("\t"));
    }
    out
}

/// Where a row's image comes from: a file in the vault, or a URL the layout's
/// property named directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRef {
    File(PathBuf),
    Url(String),
}

/// The image a cards or kanban row draws, from the cell the view's `image`
/// property answered.
///
/// Four shapes reach here, and all four are shapes a frontmatter property
/// really takes: a wikilink to an attachment (`cover: "[[rock.png]]"`, which
/// the language answers as a Link), a vault path as a plain string, an
/// external URL, and a list of any of those — of which the first is taken,
/// the way an embed takes one target.
///
/// **Unprobed**: no `image` key was ever rendered in the run, so which of
/// these Obsidian accepts is a reading of the property picker (it offers any
/// property) rather than an observation.
pub fn image_ref(cell: &Cell, source_path: &str, vault: &dyn EmbedSource) -> Option<ImageRef> {
    fn of(value: &Value, source_path: &str, vault: &dyn EmbedSource) -> Option<ImageRef> {
        match value {
            Value::Link(link) => resolve(&link.path, source_path, vault),
            Value::File(file) => resolve(&file.path, source_path, vault),
            Value::Str(text) => resolve(text, source_path, vault),
            Value::List(items) => items.iter().find_map(|v| of(v, source_path, vault)),
            _ => None,
        }
    }
    fn resolve(text: &str, source_path: &str, vault: &dyn EmbedSource) -> Option<ImageRef> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if text.starts_with("http://") || text.starts_with("https://") {
            return Some(ImageRef::Url(text.to_string()));
        }
        // A wikilink's own body may have reached the property as text.
        let body = text
            .strip_prefix("[[")
            .and_then(|t| t.strip_suffix("]]"))
            .unwrap_or(text);
        let path = vault.resolve(body, source_path)?;
        Some(ImageRef::File(vault.absolute(&path)))
    }
    of(&cell.value, source_path, vault)
}

// ---------------------------------------------------------------------------
// The scroll body
// ---------------------------------------------------------------------------

/// One line of a layout's scroll body. A group header is not a row, which is
/// why the table's and the list's bodies are variable-height lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A `groupBy` header, by index into [`Table::groups`].
    Group(usize),
    /// A row: its group, and its index inside that group — or `None` and an
    /// index into [`Table::rows`] when the view does not group.
    Row { group: Option<usize>, ix: usize },
    /// The summary row under group `g`'s heading, which only the table
    /// layout draws and only when the view has `summaries`.
    Summary(usize),
}

/// The scroll body of a resolved table: group headers interleaved with rows
/// when the view groups, and the flat rows when it does not.
///
/// A view with no `groupBy` still has one group holding the same rows, so the
/// caller says whether the view groups rather than this guessing from the
/// shape; a grouped view whose groups came back empty falls back to the flat
/// rows so nothing disappears.
pub fn lines_for(table: &Table, grouped: bool) -> Vec<Line> {
    lines_for_table(table, grouped, false, &|_| false)
}

/// The same, with a summary line under each group heading when the view
/// has `summaries` -- observed: `bases-group-heading`, then the
/// `bases-table-group-summary-row`, then the group's rows -- and without
/// the rows of a group `folded` answers true for.
///
/// **Observed** on 1.15.1 (`tools/obsidian-probe/results/2026-12-10-gate-day6.json`,
/// `s31` `afterClickOnValue`, `s40` `the foot under a fold`): a folded
/// group keeps its heading and its summary row and loses its rows -- 120 px
/// of heading, summary and two rows became 60.
pub fn lines_for_table(
    table: &Table,
    grouped: bool,
    summaries: bool,
    folded: &dyn Fn(&Group) -> bool,
) -> Vec<Line> {
    if grouped && !table.groups.is_empty() {
        let mut out = Vec::with_capacity(table.rows.len() + 2 * table.groups.len());
        for (g, group) in table.groups.iter().enumerate() {
            out.push(Line::Group(g));
            if summaries {
                out.push(Line::Summary(g));
            }
            if !folded(group) {
                out.extend((0..group.rows.len()).map(|ix| Line::Row { group: Some(g), ix }));
            }
        }
        out
    } else {
        (0..table.rows.len())
            .map(|ix| Line::Row { group: None, ix })
            .collect()
    }
}

/// The row a line points at, through its group when it has one.
pub fn row_of(table: &Table, line: Line) -> Option<&Row> {
    match line {
        Line::Group(_) | Line::Summary(_) => None,
        Line::Row { group: Some(g), ix } => table.groups.get(g)?.rows.get(ix),
        Line::Row { group: None, ix } => table.rows.get(ix),
    }
}

// ---------------------------------------------------------------------------
// What a row shows
// ---------------------------------------------------------------------------

/// What a card, a line or a kanban card shows as its title.
///
/// **Unprobed**: the first column is the plain reading — it is `order`'s
/// first id, which is usually `file.name` — and a row whose first cell
/// rendered nothing falls back to the file's own name, because a card with no
/// title names nothing for the click to be about.
pub fn title_of(row: &Row) -> String {
    match row.cells.first().map(cell_text) {
        Some(text) if !text.is_empty() => text,
        _ => row.file.name.clone(),
    }
}

/// What a row shows beneath its title: every cell but the first, with the
/// ones that rendered nothing left out.
///
/// **Unprobed**, both parts. A checkbox cell renders no text at all — that is
/// observed — so a boolean property contributes nothing here; drawing the box
/// itself would need a column the body does not keep.
pub fn body_of(row: &Row) -> Vec<String> {
    row.cells
        .iter()
        .skip(1)
        .map(cell_text)
        .filter(|text| !text.is_empty())
        .collect()
}

/// The address a cell's text opens when clicked, for a cell whose value is
/// one: Obsidian draws a property's value in a table as the properties block
/// does, an address as a link that a click opens while a click beside it
/// edits the cell, and a `link()` to an address likewise
/// (`link-places.mjs` `p05`, 2026-12-25).
pub fn cell_address(cell: &Cell) -> Option<String> {
    use crate::reading::model::LinkTarget;
    let written = match &cell.value {
        Value::Str(text) => text,
        Value::Link(link) => &link.path,
        _ => return None,
    };
    match crate::properties::address_link(written)? {
        (_, LinkTarget::External(address)) => Some(address),
        _ => None,
    }
}

/// Whether a row's title draws in the link colour.
///
/// The one link the run rendered is `file.name`'s, and [`renders_as_link`] is
/// what decides it for every layout. A row with no columns at all shows its
/// file name, which is a link to that file.
pub fn renders_title_as_link(columns: &[Column], row: &Row) -> bool {
    match (columns.first(), row.cells.first()) {
        (Some(column), Some(cell)) => renders_as_link(column, cell),
        _ => true,
    }
}

/// The height of a group header: `.bases-group-heading` measured 30 px
/// (`2026-12-10-gate-day6.json`, `s31` `style.heading`).
pub const GROUP_HEIGHT: f32 = 30.;

/// The value a group heading shows, as text: what the control socket
/// reports and what [`group_header`] draws for everything but a checkbox
/// and a list. A boolean reads `[x]` or `[ ]` here, since its heading is a
/// box with no text.
pub fn group_value_text(value: &Value) -> String {
    match value {
        Value::Bool(true) => "[x]".to_string(),
        Value::Bool(false) => "[ ]".to_string(),
        other => scoria_bases::table::heading_text_of(other),
    }
}

/// A `groupBy` header, shared by every layout that draws one.
///
/// **Observed** on 1.15.1 (`tools/obsidian-probe/results/2026-12-10-gate-day6.json`,
/// `s30` `headings`, `s31` `style`/`hover`/`rightClick`): one 30 px flex
/// row, 8 px of left padding and a 4 px gap, holding
///
/// - `.bases-group-property`, the grouped property's label as the column
///   header writes it, 12 px, weight 400, muted;
/// - `.bases-group-value`, the value, 13.125 px, weight 600, in the normal
///   text colour: the string; a number plain; `None` for the no-value
///   group; a **disabled checkbox** and no text for a boolean; a list's
///   items as the cell draws them. A date reads as Scoria's date cells do
///   (ISO) where Obsidian writes the system's short date -- the cells'
///   own accepted difference;
/// - `.collapse-indicator`, a 10 px `chevron-right` in a 14 px box, faint,
///   turned a quarter to point down while the group is open and lying as
///   drawn once it is folded.
///
/// There is **no count**, no hover wash, no tooltip and no menu. `folded`
/// is `None` for a layout whose groups do not fold here (cards and the
/// list), which then draws no chevron; the caller hangs the click on what
/// this returns.
///
/// The ground is probed (2026-11-04, `theme-plugins.mjs`): a grouped table
/// sits on `--bases-table-group-background`.
pub fn group_header(
    ix: usize,
    label: &str,
    value: &Value,
    folded: Option<bool>,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let mut row = div()
        .id(("bases-group", ix))
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .h(px(GROUP_HEIGHT))
        .pl(px(CELL_PAD))
        .gap(px(4.))
        .bg(theme.tokens.bases_table_group_background)
        .border_b_1()
        .border_color(theme.tokens.table_border_color)
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(FONT_UI_SMALLER))
                .text_color(theme.tokens.text_muted)
                .child(SharedString::from(label.to_string())),
        );
    let value_box = div()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_size(px(GROUP_VALUE_SIZE))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.tokens.text_normal);
    row = row.child(match value {
        Value::Bool(checked) => value_box.child(checkbox(*checked, theme)),
        // `.multi-select-pill`, as the table's list cells draw their items.
        Value::List(_) | Value::Tags(_) => {
            let items: Vec<String> = match value {
                Value::List(items) => items.iter().map(|v| v.to_string()).collect(),
                Value::Tags(tags) => tags.clone(),
                _ => Vec::new(),
            };
            value_box.children(items.into_iter().map(|item| {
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
                    .font_weight(gpui::FontWeight::NORMAL)
                    .text_color(theme.tokens.pill_color)
                    .child(SharedString::from(item))
            }))
        }
        other => value_box.child(SharedString::from(group_value_text(other))),
    });
    if let Some(folded) = folded {
        row = row.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .w(px(14.))
                .h_full()
                .child(crate::assets::icon(
                    if folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    10.,
                    theme.tokens.text_faint,
                )),
        );
    }
    row
}

/// `.bases-group-value`'s font size, as computed: 13.125 px.
const GROUP_VALUE_SIZE: f32 = 13.125;

/// What the control socket reports for one group: the key, the row count,
/// and the heading as drawn -- its label, its value's text (`None`, `[x]`),
/// and whether it is folded. The one group of a view that does not group
/// has no heading, so `label` is `None` and both read null.
pub fn group_json(group: &Group, label: Option<&str>, folded: bool) -> serde_json::Value {
    serde_json::json!({
        "key": group.key,
        "rows": group.rows.len(),
        "label": label,
        "value": label.map(|_| group_value_text(&group.value)),
        "folded": folded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_bases::{CellKind, LinkValue};
    use std::path::Path;

    struct Vault;

    impl EmbedSource for Vault {
        fn resolve(&self, linktext: &str, _source: &str) -> Option<String> {
            (linktext == "rock.png" || linktext == "img/rock.png")
                .then(|| "img/rock.png".to_string())
        }
        fn read(&self, _path: &str) -> Option<String> {
            None
        }
        fn absolute(&self, path: &str) -> PathBuf {
            Path::new("/vault").join(path)
        }
    }

    fn cell(value: Value) -> Cell {
        Cell {
            value,
            error: None,
            kind: CellKind::Text,
            text: String::new(),
        }
    }

    #[test]
    fn an_images_text_is_resolved_against_the_vault() {
        let got = image_ref(&cell(Value::Str("rock.png".into())), "Note.md", &Vault);
        assert_eq!(
            got,
            Some(ImageRef::File(PathBuf::from("/vault/img/rock.png")))
        );
    }

    /// A cell whose value is an address opens it; a wikilink and plain
    /// words do not (`link-places.mjs` `p05`).
    #[test]
    fn a_cell_holding_an_address_names_it() {
        let text = |s: &str| cell_address(&cell(Value::Str(s.into())));
        assert_eq!(
            text("https://example.invalid/p").as_deref(),
            Some("https://example.invalid/p")
        );
        assert_eq!(
            text("a@example.invalid").as_deref(),
            Some("mailto:a@example.invalid")
        );
        assert_eq!(text("www.example.invalid"), None);
        assert_eq!(text("javascript:alert(1)"), None);
        assert_eq!(text("plain words"), None);
        let link = |path: &str| {
            cell_address(&cell(Value::Link(LinkValue {
                path: path.into(),
                display: Some("shown".into()),
            })))
        };
        assert_eq!(
            link("https://example.invalid/f").as_deref(),
            Some("https://example.invalid/f")
        );
        assert_eq!(link("Other"), None);
        assert_eq!(cell_address(&cell(Value::Number(3.))), None);
    }

    #[test]
    fn a_wikilink_reaches_it_as_a_link_or_as_its_own_body() {
        let link = Value::Link(LinkValue {
            path: "rock.png".into(),
            display: None,
        });
        assert!(matches!(
            image_ref(&cell(link), "Note.md", &Vault),
            Some(ImageRef::File(_))
        ));
        assert!(matches!(
            image_ref(&cell(Value::Str("[[rock.png]]".into())), "Note.md", &Vault),
            Some(ImageRef::File(_))
        ));
    }

    #[test]
    fn a_url_is_taken_as_written() {
        let got = image_ref(
            &cell(Value::Str("https://example.com/a.png".into())),
            "Note.md",
            &Vault,
        );
        assert_eq!(
            got,
            Some(ImageRef::Url("https://example.com/a.png".to_string()))
        );
    }

    #[test]
    fn a_list_takes_its_first_resolvable_target() {
        let list = Value::List(vec![
            Value::Str("nosuch.png".into()),
            Value::Str("rock.png".into()),
        ]);
        assert_eq!(
            image_ref(&cell(list), "Note.md", &Vault),
            Some(ImageRef::File(PathBuf::from("/vault/img/rock.png")))
        );
    }

    #[test]
    fn nothing_that_names_no_file_draws_an_image() {
        assert_eq!(image_ref(&cell(Value::Null), "Note.md", &Vault), None);
        assert_eq!(image_ref(&cell(Value::Bool(true)), "Note.md", &Vault), None);
        assert_eq!(
            image_ref(&cell(Value::Str("   ".into())), "Note.md", &Vault),
            None
        );
    }

    #[test]
    fn an_error_is_what_a_cell_with_no_text_draws() {
        let mut c = cell(Value::Null);
        c.error = Some("Cannot find function \"x\"".to_string());
        assert_eq!(cell_text(&c), "Cannot find function \"x\"");
        c.text = "something".to_string();
        assert_eq!(cell_text(&c), "something");
    }

    #[test]
    fn a_group_headings_value_reads_as_obsidians_does() {
        // 2026-12-10 gate day 6, `s30`: `None` for the no-value group, a
        // number plain and without separators, a checkbox with no text, an
        // empty string and an empty list as nothing at all.
        assert_eq!(group_value_text(&Value::Null), "None");
        assert_eq!(group_value_text(&Value::Str("blocked".into())), "blocked");
        assert_eq!(group_value_text(&Value::Number(1234567.891)), "1234567.891");
        assert_eq!(group_value_text(&Value::Number(0.5)), "0.5");
        assert_eq!(group_value_text(&Value::Number(28.)), "28");
        assert_eq!(group_value_text(&Value::Bool(true)), "[x]");
        assert_eq!(group_value_text(&Value::Bool(false)), "[ ]");
        assert_eq!(group_value_text(&Value::Str(String::new())), "");
        assert_eq!(group_value_text(&Value::List(Vec::new())), "");
        // What the socket reports carries the label and no count in it.
        let group = Group {
            key: None,
            value: Value::Null,
            rows: Vec::new(),
        };
        assert_eq!(
            group_json(&group, Some("state"), true),
            serde_json::json!({
                "key": null, "rows": 0, "label": "state", "value": "None", "folded": true,
            })
        );
        // The one group of an ungrouped view has no heading to report.
        assert_eq!(
            group_json(&group, None, false),
            serde_json::json!({
                "key": null, "rows": 0, "label": null, "value": null, "folded": false,
            })
        );
    }

    #[test]
    fn a_folded_group_keeps_its_heading_and_summary_and_loses_its_rows() {
        let row = |name: &str| Row {
            file: std::sync::Arc::new(scoria_bases::FileData {
                name: name.into(),
                path: format!("{name}.md"),
                ..Default::default()
            }),
            cells: Vec::new(),
            image: None,
        };
        let group = |key: &str, rows: Vec<Row>| Group {
            key: Some(key.into()),
            value: Value::Str(key.into()),
            rows,
        };
        let groups = vec![
            group("blocked", vec![row("Item 3"), row("Item 6")]),
            group("done", vec![row("Item 2")]),
        ];
        let table = Table {
            columns: Vec::new(),
            rows: groups.iter().flat_map(|g| g.rows.clone()).collect(),
            groups,
            all_groups: Vec::new(),
            limited: false,
            unknown_kind: None,
        };
        let folded = |g: &Group| g.fold_key() == "String:blocked";
        // `s40` `the foot under a fold`: heading, summary row, no rows.
        assert_eq!(
            lines_for_table(&table, true, true, &folded),
            vec![
                Line::Group(0),
                Line::Summary(0),
                Line::Group(1),
                Line::Summary(1),
                Line::Row {
                    group: Some(1),
                    ix: 0
                },
            ]
        );
        // `s31` `noSummaries`: no summary line without `summaries`.
        assert_eq!(
            lines_for_table(&table, true, false, &folded),
            vec![
                Line::Group(0),
                Line::Group(1),
                Line::Row {
                    group: Some(1),
                    ix: 0
                },
            ]
        );
        // The fold hides rows from the body only: the table still has them.
        assert_eq!(table.rows.len(), 3);
    }
}
