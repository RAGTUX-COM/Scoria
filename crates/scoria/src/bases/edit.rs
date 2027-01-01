//! Editing **through** the table: a cell typed into writes the **note's**
//! frontmatter, not the base.
//!
//! A base's cell is a property of the file the row stands for, so editing one
//! is a frontmatter write against that note —
//! [`scoria_formats::properties::plan`] and [`apply`], the same planner the
//! property editor uses, over the note's own bytes, so its line endings, its
//! BOM and every key the edit did not touch keep their bytes — and the
//! `.base`'s own bytes do not change. Only one of the three column sources
//! can be edited at all: a frontmatter property can, a `file.*` property is
//! the filesystem's and a `formula.*` is computed, so both refuse
//! ([`editable_key`] is the whole rule).
//!
//! Three writes land in the **base** instead, and those go through
//! [`BasesView::edit_view`], which re-resolves the table and schedules the
//! save. Two of them are observed
//! (`tools/obsidian-probe/results/2026-10-25-bases.json`; the prose is in
//! [[Specification#Observed Bases write behavior, Obsidian 1.14.5 (installer build 1.13.7)]]):
//!
//! - the column header's own context menu is *Hide column*, *Summarize...*,
//!   separator, *Sort A → Z*, *Sort Z → A*, (*Clear sort*, once one exists),
//!   separator, *Edit property...* — [`header_menu_rows`];
//! - *Sort Z → A* **prepends** `{property, direction: DESC}` to the view's
//!   `sort` list — [`prepend_sort`];
//! - *Hide column* **removes the property from `order`** — [`hide_column`];
//! - a header drag writes `columnSize` as a px map keyed by the id `order`
//!   carries (`columnSize:` / `  file.name: 232`, and the header then
//!   measures 232), with 88 px the floor — [`BasesView::resize_column`]
//!   through [`scoria_bases::layout::set_column_size`].
//!
//! A cell is edited in place, as in Obsidian: Enter commits, a press outside
//! commits, and Escape discards what was typed, except in a list cell, which
//! keeps it ([`pill_key`]; [[Specification#Observed Bases write behavior,
//! Obsidian 1.14.5 (installer build 1.13.7)]] and the later cell runs beside
//! it). *Summarize...* and *Edit property...* open the toolbar's pages.
//!
//! **Unprobed**, and therefore this build's reading:
//!
//! - whether *Sort A → Z* prepends as its mirror does, whether either row
//!   drops an entry the list already had for the same property, and whether
//!   *Clear sort* clears this column's entries or the whole list. The
//!   readings are below, each on its own function.

use crate::bases::cells::{cell_text, row_of, Line};
use crate::bases::table::HEADER_ROW_KEY;
use crate::bases::table::{ColumnResize, MIN_COLUMN_WIDTH};
use crate::bases::view::BasesView;
use crate::bases::writes::{
    clear_sort, hide_column, prepend_sort, set_group_property, sort_direction, ASC, DESC,
};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::{Theme, FONT_UI_SMALL};
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, Context, Entity, Focusable, Pixels, Point,
    SharedString, Subscription, Window,
};
use scoria_bases::{Column, ColumnSource};
use scoria_formats::config::PropertyTypes;
use scoria_formats::properties::{apply, new_block, plan, Change, PropertyType, Value};
use serde_json::{json, Value as Json};

/// A menu row whose label is this draws a separator line instead, as the
/// canvas's own right-click list does.
pub const SEPARATOR: &str = "---";

// ---------------------------------------------------------------------------
// The column header's context menu
// ---------------------------------------------------------------------------

/// One row of the column header's context menu: the id a pick dispatches on,
/// the label and icon Obsidian draws, and the marks it wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRow {
    pub id: &'static str,
    pub label: &'static str,
    /// The row's Lucide icon; empty for a separator.
    pub icon: &'static str,
    /// `mod-checked`: a check at the row's right.
    pub checked: bool,
    /// `is-warning`: the label in the warning colour.
    pub warning: bool,
    /// `has-submenu`: a chevron at the right, and a second list on hover.
    pub submenu: bool,
}

impl MenuRow {
    const fn plain(id: &'static str, label: &'static str, icon: &'static str) -> MenuRow {
        MenuRow {
            id,
            label,
            icon,
            checked: false,
            warning: false,
            submenu: false,
        }
    }

    const fn separator() -> MenuRow {
        MenuRow::plain("separator", SEPARATOR, "")
    }
}

/// What kind of column a header menu belongs to, which decides its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderKind {
    /// `file.name`: no *Group by this property* and no *Property type*.
    FileName,
    /// Any other `file.*` property.
    File,
    /// A frontmatter property: the whole menu.
    Property,
    /// A `formula.*` column: *Edit formula...* in place of *Edit property...*,
    /// no *Property type*.
    Formula,
}

/// The menu a right-click on a column header opens, in Obsidian's own order
/// and with its own labels and icons — **observed in full**
/// (`tools/obsidian-probe/results/2026-11-01-bases-ui.json`, `s08`
/// `rightClick` and `nameHeaderMenu`, `s24` `formulaHeaderMenu` and
/// `headerMenu:*`): *Hide column* (`eye-off`), *Summarize...*
/// (`calculator`), *Group by this property* (`group`) | *Sort A → Z*
/// (`arrow-down-wide-narrow`, `mod-checked` while the column sorts that way),
/// *Sort Z → A* (`arrow-up-narrow-wide`), *Clear sort* (`eraser`,
/// `is-warning`, only while sorted) | | *Edit property...* (`edit-3`, which is
/// `pen-line`) | *Property type* ▸ (`info`). The `file name` header has no
/// *Group by* and no *Property type*; a formula header has *Edit formula...*
/// and no *Property type*. The two separators before *Edit property...* are
/// Obsidian's own empty section.
///
/// `sort` is the direction the column sorts in, when it does.
pub fn header_menu_rows(kind: HeaderKind, sort: Option<&str>) -> Vec<MenuRow> {
    let mut rows = vec![
        MenuRow::plain("hide-column", "Hide column", "eye-off"),
        MenuRow::plain("summarize", "Summarize...", "calculator"),
    ];
    if kind != HeaderKind::FileName {
        rows.push(MenuRow::plain(
            "group-by",
            "Group by this property",
            "group",
        ));
    }
    rows.push(MenuRow::separator());
    rows.push(MenuRow {
        checked: sort == Some(ASC),
        ..MenuRow::plain("sort-asc", "Sort A → Z", "arrow-down-wide-narrow")
    });
    rows.push(MenuRow {
        checked: sort == Some(DESC),
        ..MenuRow::plain("sort-desc", "Sort Z → A", "arrow-up-narrow-wide")
    });
    if sort.is_some() {
        rows.push(MenuRow {
            warning: true,
            ..MenuRow::plain("clear-sort", "Clear sort", "eraser")
        });
    }
    rows.push(MenuRow::separator());
    rows.push(MenuRow::separator());
    if kind == HeaderKind::Formula {
        rows.push(MenuRow::plain(
            "edit-formula",
            "Edit formula...",
            "pen-line",
        ));
    } else {
        rows.push(MenuRow::plain(
            "edit-property",
            "Edit property...",
            "pen-line",
        ));
    }
    if kind == HeaderKind::Property {
        rows.push(MenuRow::separator());
        rows.push(MenuRow {
            submenu: true,
            ..MenuRow::plain("property-type", "Property type", "info")
        });
    }
    rows
}

/// The *Property type* submenu's rows, observed (`s08` `submenus`): the six
/// types in this order, the column's current one checked.
pub const TYPE_ROWS: [(&str, &str, PropertyType); 6] = [
    ("Checkbox", "square-check", PropertyType::Checkbox),
    ("Date", "calendar", PropertyType::Date),
    ("Date & time", "clock", PropertyType::DateTime),
    ("List", "list", PropertyType::MultiText),
    ("Number", "binary", PropertyType::Number),
    ("Text", "text", PropertyType::Text),
];

/// The open header menu: which column it belongs to, that column's id as
/// `order` carries it, where it was opened and the rows it drew.
///
/// The rows are kept rather than recomputed so the control socket reports
/// exactly what is on screen, *Clear sort* included.
pub struct HeaderMenu {
    pub column: usize,
    pub id: String,
    pub position: Point<Pixels>,
    pub rows: Vec<MenuRow>,
    /// The frontmatter key *Property type* writes for, and the type it has
    /// now; `None` on a header with no such row.
    pub type_key: Option<(String, PropertyType)>,
    /// Whether the *Property type* list is showing beside its row.
    pub submenu: bool,
}

// ---------------------------------------------------------------------------
// What the menu writes into the view
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// What a cell edit writes into the note
// ---------------------------------------------------------------------------

/// The frontmatter key a column names, when the column is one a cell edit can
/// write.
///
/// This is the whole rule for what refuses to be edited: a
/// [`ColumnSource::Property`] is a key of the note's own properties block, a
/// [`ColumnSource::File`] is the filesystem's (`file.name` is the file's name,
/// not a property of it) and a [`ColumnSource::Formula`] is computed from the
/// others. Neither of the last two has bytes in the note to write.
pub fn editable_key(column: &Column) -> Option<&str> {
    match &column.source {
        ColumnSource::Property(name) => Some(name.as_str()),
        ColumnSource::File(_) | ColumnSource::Formula(_) => None,
    }
}

/// The type `types.json` or the reserved keys give `key`, if either does.
fn named_type(key: &str, types: &PropertyTypes) -> Option<PropertyType> {
    types
        .types
        .get(key)
        .and_then(|s| PropertyType::parse(s))
        .or_else(|| scoria_formats::properties::reserved_type(key))
}

/// The type a cell's text is read as when it is written: `held` is the
/// value the note has under `key`, `absent` what the property's values in
/// the other notes make of it.
///
/// Observed on 1.15.1 (`2026-12-25-bases-suggestion-types.json`): a cell is
/// drawn with the widget of **its own value**. Under `mix`, which no
/// `types.json` named, `abc` was a text field with suggestions and `3` a
/// number input with none (`t00`); under `kind`, which `types.json` named
/// text, `3` was still a number input and `true` a checkbox (`t02-cells`).
/// A note that does not hold the key has the property's type, which for a
/// property nothing names is what its other values are: the empty `num`
/// cell beside `3`, `7` and `30` was a number input, and `3` typed there
/// wrote `num: 3` (`t01-numEmpty-typed`, `t01-numNoFrontmatter-typed`),
/// not `num: "3"`.
pub fn cell_type(
    key: &str,
    held: Option<&Value>,
    types: &PropertyTypes,
    absent: PropertyType,
) -> PropertyType {
    let named = named_type(key, types);
    // A list's items are edited as pills whatever one of them is.
    if !named.is_some_and(|ty| ty.is_list()) {
        match held {
            Some(Value::Number(_)) => return PropertyType::Number,
            Some(Value::Checkbox(_)) => return PropertyType::Checkbox,
            _ => {}
        }
    }
    if let Some(named) = named {
        return named;
    }
    match held {
        Some(value) if *value != Value::Empty => value.inferred_type(),
        _ => absent,
    }
}

/// What a cell is edited as: `column` is the kind the column has
/// ([`BasesView::note_kind`]), and the cell's own value overrules it where
/// Obsidian's widget follows the value ([`cell_type`]): a number is a
/// number field and a checkbox a checkbox whatever the column is, and a
/// text under a property nothing names is a text field with its
/// suggestions though the column's other values are numbers (`mix`'s `abc`
/// beside `3`, `t01-mixOverText`). A list column stays a list.
pub fn cell_kind(
    key: &str,
    held: Option<&Value>,
    types: &PropertyTypes,
    column: scoria_bases::rule::PropertyKind,
) -> scoria_bases::rule::PropertyKind {
    use scoria_bases::rule::PropertyKind;
    let named = named_type(key, types);
    let list = named.is_some_and(|ty| ty.is_list())
        || matches!(column, PropertyKind::List | PropertyKind::Tags);
    match held {
        Some(Value::Number(_)) if !list => PropertyKind::Number,
        Some(Value::Checkbox(_)) if !list => PropertyKind::Checkbox,
        Some(Value::Text(_))
            if named.is_none()
                && matches!(column, PropertyKind::Number | PropertyKind::Checkbox) =>
        {
            PropertyKind::Text
        }
        _ => column,
    }
}

/// `value` as a number cell read `typed`, unless that is a whole number of
/// more digits than a float holds: `12345678901234567890` would be written
/// `12345678901234567000` and `9007199254740993` as `…992`, another number
/// than the one typed and nothing to say so. Such digits stay the text they
/// are, as a number that does not parse does ([`Value::parse_as`]).
/// **Unprobed**: Obsidian's number input is a JavaScript number and very
/// likely writes the rounded one; the digits are kept here because an id
/// pasted into a number column is not to be changed without a word.
fn exact(typed: &str, value: Value) -> Value {
    let Value::Number(n) = value else {
        return value;
    };
    let digits = typed.trim();
    let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(digits);
    if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return value;
    }
    let significant = unsigned.trim_start_matches('0');
    let written = Value::Number(n).display();
    if written.trim_start_matches('-')
        == if significant.is_empty() {
            "0"
        } else {
            significant
        }
    {
        value
    } else {
        Value::Text(digits.to_string())
    }
}

/// The note's bytes with `key` set to what was typed, or `None` when nothing
/// would change.
///
/// This is the whole write, and it is the property editor's own path: the
/// block [`scoria_cache::note_properties`] found is planned over the note's
/// own text, so the CRLF a note is written with, a UTF-8 BOM before the
/// opening fence, a comment, a flow list and every key the edit did not name
/// all keep their bytes. The value is read as the key's own type —
/// `types.json`, then the reserved keys, then inference — so a `number`
/// column commits a bare number and a `multitext` column commits a block
/// sequence.
///
/// A note with **no** block gets one, above everything and with no blank line
/// after it, which is what Obsidian does when a property is added to a note
/// without frontmatter; the BOM stays first and an empty value writes nothing
/// at all rather than a block holding one blank key.
///
/// `absent` is the type the property has where this note does not hold it
/// and nothing names one, read as [`cell_type`] reads it.
pub fn write_property(
    text: &str,
    key: &str,
    typed: &str,
    types: &PropertyTypes,
    absent: PropertyType,
) -> Option<String> {
    if let Some(props) = scoria_cache::note_properties(text) {
        let held = props.get(key).map(|p| &p.value);
        let value = exact(
            typed,
            Value::parse_as(typed, cell_type(key, held, types, absent)),
        );
        let edits = plan(
            text,
            &props,
            &[Change::Set {
                key: key.to_string(),
                value,
            }],
        )?;
        return Some(apply(text, &edits));
    }
    let value = exact(
        typed,
        Value::parse_as(typed, cell_type(key, None, types, absent)),
    );
    if value == Value::Empty {
        return None;
    }
    // A BOM is the one thing that may stand before the opening fence.
    let at = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let block = new_block(key, &value, newline);
    let mut out = String::with_capacity(text.len() + block.len());
    out.push_str(&text[..at]);
    out.push_str(&block);
    out.push_str(&text[at..]);
    Some(out)
}

/// The note's bytes with every `(key, value)` set at once, or `None` when
/// nothing would change: what a paste or a Delete over a range writes into
/// one row's note.
///
/// Unlike [`write_property`] the values are written as they are, not read
/// as the key's type: a paste of outside text writes strings into a number
/// or a checkbox column (observed), and a paste of the table's own copy
/// writes the types it copied. An emptied key stays as `key:`, and a note
/// with no block gets one holding every key, empty ones included (observed:
/// Delete over a row with no frontmatter wrote six empty keys).
pub fn write_values(text: &str, values: &[(String, Value)]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    if let Some(props) = scoria_cache::note_properties(text) {
        let changes: Vec<Change> = values
            .iter()
            .map(|(key, value)| Change::Set {
                key: key.clone(),
                value: value.clone(),
            })
            .collect();
        let edits = plan(text, &props, &changes)?;
        return Some(apply(text, &edits));
    }
    let at = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut block = format!("---{newline}");
    for (key, value) in values {
        block.push_str(&scoria_formats::properties::render_entry(
            key, value, newline,
        ));
        block.push_str(newline);
    }
    block.push_str("---");
    block.push_str(newline);
    let mut out = String::with_capacity(text.len() + block.len());
    out.push_str(&text[..at]);
    out.push_str(&block);
    out.push_str(&text[at..]);
    Some(out)
}

// ---------------------------------------------------------------------------
// A list cell's pills
// ---------------------------------------------------------------------------

/// The items a list or tags cell opens with as pills: the note's own stored
/// value, one pill per item. A missing key or an empty one opens with none;
/// a scalar sitting in a list column is one pill, as the properties block
/// shows it. `None` for a value the pills cannot hold without losing it (a
/// nested mapping, a block scalar: [`Value::Other`]), which keeps the old
/// single text field.
///
/// Observed (`2026-11-01` `s24` `cells.tags`): a click on the `tags` cell of
/// `tags:\n  - rock` drew one `multi-select-pill` (`rock`) and an empty
/// `multi-select-input` after it, which took the focus.
pub fn pill_items(stored: Option<&Value>) -> Option<Vec<String>> {
    match stored {
        None | Some(Value::Empty) => Some(Vec::new()),
        Some(Value::List(items)) => Some(items.clone()),
        Some(Value::Other(_)) => None,
        Some(scalar) => {
            let text = scalar.display();
            Some(if text.is_empty() {
                Vec::new()
            } else {
                vec![text]
            })
        }
    }
}

/// The value a pill typed into the input after `items` writes: the list
/// with the typed text appended as **one** item, through the properties
/// block's own [`ListEdit`](crate::properties::ListEdit). `None` when
/// nothing was typed.
///
/// Observed (`s24` `cells.tags.afterEnter`): typing `newtag` and pressing
/// Enter wrote `tags:\n  - rock\n  - newtag` — the block form, every other
/// key as it was — and drew a second pill.
pub fn add_pill(items: &[String], typed: &str) -> Option<Value> {
    if typed.trim().is_empty() {
        return None;
    }
    Some(
        crate::properties::ListEdit {
            items: items.to_vec(),
            index: items.len(),
        }
        .value(typed),
    )
}

/// The value a pill's remove control (or the second Backspace) writes: the
/// list without the item at `index`, and an emptied list as `key:` with no
/// value, which is what the properties block's pills write
/// ([[Specification#The property pills]]). `None` for an index the list
/// does not have.
pub fn remove_pill(items: &[String], index: usize) -> Option<Value> {
    (index < items.len()).then(|| {
        crate::properties::ListEdit {
            items: items.to_vec(),
            index,
        }
        .value("")
    })
}

/// What a Backspace in a list cell's input means, given what is typed there
/// and the pill an earlier press selected: the properties block's own
/// two-press gesture ([`crate::properties::pill_step`]), the first press
/// selecting the last pill and the second removing it.
pub fn pill_backspace(
    items: &[String],
    typed: &str,
    selected: Option<usize>,
) -> crate::properties::PillStep {
    let mut field = crate::properties::Field::item(String::new(), items.to_vec(), items.len());
    field.text = typed.to_string();
    field.cursor = typed.len();
    crate::properties::pill_step(&field, selected)
}

/// Whether a cell of this kind shows the property's other values under it: a
/// number, a date or a checkbox has none to show (`2026-12-24-bases-cell-escape.json`,
/// `s01-number`, empty while open and while typed in).
fn has_suggestions(kind: scoria_bases::rule::PropertyKind) -> bool {
    use scoria_bases::rule::PropertyKind;
    matches!(
        kind,
        PropertyKind::Text | PropertyKind::List | PropertyKind::Tags | PropertyKind::Unknown
    )
}

/// The suggestions a list cell's input shows for what is typed: the values
/// that hold it, the pills left out, the best match first.
///
/// Observed on 1.15.1 (`2026-12-24-bases-cell-escape.json`): `do` listed
/// `done`, `doing`, `todo` (`s03`, a text cell), which is the fuzzy search's
/// own order and not the alphabet's, and a value typed in full is still
/// listed (`s01`, `todo`). The first of them is what Enter and Tab take.
/// With nothing typed the list is every value left, in their order.
pub fn pill_suggestions(values: &[String], typed: &str, taken: &[String]) -> Vec<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return super::toolbar_filter::value_suggestions(values, "", taken);
    }
    let lower = typed.to_lowercase();
    let mut found: Vec<(f64, &String)> = values
        .iter()
        .filter(|v| v.to_lowercase().contains(&lower))
        .filter(|v| !taken.iter().any(|t| t.eq_ignore_ascii_case(v)))
        .map(|v| {
            let score = scoria_search::fuzzy_match(typed, v).map_or(f64::MIN, |m| m.score);
            (score, v)
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, v)| v.clone())
        .collect()
}

/// The suggestions a text cell shows for what it holds: the list cell's
/// ([`pill_suggestions`]) with nothing left out, the value typed in full
/// included and first.
///
/// Observed on 1.15.1 (`2026-12-25-text-cell-enter-unique-link-cursors.json`,
/// `a01`): a cell holding `todo` opens over the one row `todo`, one holding
/// `al` over `al`, `alps`, `alpha`, and `do` typed lists `done`, `doing`,
/// `todo`. The first row is the one Enter takes ([`text_key`]), so the
/// cell's own value has to lead for Enter on an untouched cell to change
/// nothing. That is the value spelled as the cell spells it: where two
/// notes hold `Todo` and `todo`, each one's cell leads with its own, and
/// only a text no value spells exactly falls back to the one that differs
/// by case (`DO` over `do`). Leading with whichever of the two came first
/// rewrote `status: Todo` as `status: todo` on Enter in a cell that was
/// only opened.
pub fn text_suggestions(values: &[String], typed: &str) -> Vec<String> {
    let mut found = pill_suggestions(values, typed, &[]);
    let raw = typed;
    let typed = typed.trim();
    let exact = values
        .iter()
        .find(|v| *v == raw)
        .or_else(|| values.iter().find(|v| *v == typed))
        .or_else(|| values.iter().find(|v| v.eq_ignore_ascii_case(typed)));
    if let Some(exact) = exact {
        found.retain(|v| v != exact);
        found.insert(0, exact.clone());
        found.truncate(MAX_SUGGESTIONS);
    }
    found
}

/// What Enter or Tab does in a text cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextMove {
    /// The highlighted suggestion is written and the cell left, the
    /// table's cursor staying on it.
    Take(String),
    /// What was typed is written and the cell left; Tab goes on to the
    /// next cell.
    Write,
    /// Nothing is written and the cell stays open.
    Stay,
}

/// What Enter and Tab do in a text cell, given the highlighted suggestion
/// and whether the list has rows up.
///
/// Observed on 1.15.1 (`2026-12-25-text-cell-enter-unique-link-cursors.json`,
/// `a01`). The first row is highlighted whenever the cell holds text that
/// lists any, as it opens and as it is typed in, and **both keys take the
/// highlighted row**: `do` and Enter wrote `done`, `do` and Tab wrote `done`
/// too and left the cursor on the cell, an arrow first and either wrote
/// `doing`. With no row (`zz`, or the list closed by Escape) they write the
/// text, and Tab steps right. An empty cell opens with every value listed
/// and none highlighted: Enter there does nothing and the cell stays open,
/// Tab leaves it unwritten. Shift+Tab and a click elsewhere never take a
/// row: `do` was written as `do`.
pub fn text_key(key: PillKey, highlighted: Option<&str>, listed: bool) -> TextMove {
    match (key, highlighted) {
        (PillKey::Enter | PillKey::Tab, Some(pick)) => TextMove::Take(pick.to_string()),
        (PillKey::Enter, None) if listed => TextMove::Stay,
        _ => TextMove::Write,
    }
}

/// What leaving a text or number cell writes: the text in the field, or
/// nothing when it is the text the cell opened with.
///
/// Observed on 1.15.1 (`2026-12-25-text-cell-enter-unique-link-cursors.json`,
/// `a01`): Tab in an empty cell left the note unchanged (`emptyTab`), and so
/// did Enter and Tab in a cell whose value was not touched; a cell emptied
/// with Backspace wrote the empty value (`clearedEnter`, `status:`). Written
/// regardless, the empty text of a cell that was only opened put `stage:`
/// into a note whose properties had no `stage`, on Tab, on Enter in a
/// number cell and on a click elsewhere.
pub fn typed_change<'a>(opened: &str, typed: &'a str) -> Option<&'a str> {
    (typed != opened).then_some(typed)
}

/// What leaving an open cell writes to its note.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CellWrite {
    /// A text or number cell's text, read as the property's type.
    Typed {
        path: String,
        key: String,
        typed: String,
    },
    /// A list cell's items with the one typed after them.
    Value {
        path: String,
        key: String,
        value: Value,
    },
}

/// A key that ends an item in a list cell's input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillKey {
    Enter,
    Tab,
    Escape,
}

/// What such a key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PillMove {
    /// The item is written and the cell stays open for the next.
    AddAndStay(String),
    /// The item is written and the cell left.
    AddAndLeave(String),
    /// Nothing is written and the cell stays open.
    Stay,
    /// Nothing is written and the cell left.
    Leave,
    /// Only the suggestion list goes; the text stays.
    CloseList,
}

/// What Enter, Tab and Escape do in a list cell's input, given what is typed,
/// the highlighted suggestion and whether the list has rows up.
///
/// Observed on 1.15.1 (`2026-12-24-bases-cell-escape.json`, `s01-list*`,
/// `s02`): Enter writes the highlighted value or the typed text and keeps
/// the input, and with neither does nothing; Tab takes a highlighted value
/// and stays, and otherwise writes the text and leaves; Escape first closes
/// a list with rows, then leaves -- **writing** the typed text, which a text
/// or number cell discards.
pub fn pill_key(key: PillKey, typed: &str, highlighted: Option<&str>, listed: bool) -> PillMove {
    let text = (!typed.trim().is_empty()).then(|| typed.to_string());
    match (key, highlighted, text) {
        (PillKey::Escape, _, _) if listed => PillMove::CloseList,
        (PillKey::Enter | PillKey::Tab, Some(pick), _) => PillMove::AddAndStay(pick.to_string()),
        (PillKey::Enter, None, Some(text)) => PillMove::AddAndStay(text),
        (PillKey::Enter, None, None) => PillMove::Stay,
        (PillKey::Tab | PillKey::Escape, _, Some(text)) => PillMove::AddAndLeave(text),
        (PillKey::Tab | PillKey::Escape, _, None) => PillMove::Leave,
    }
}

/// The width a header drag leaves a column at: the pointer, measured from
/// the column's own left edge, floored at [`MIN_COLUMN_WIDTH`].
///
/// Read off the pointer rather than accumulated from deltas, so a drag that
/// outran a frame cannot leave the edge behind the cursor. **Observed**: the
/// drag writes `columnSize` and "the header then measures 232", and 88 px is
/// the floor.
pub fn resized_width(column_left: f32, pointer_x: f32) -> f32 {
    (pointer_x - column_left).max(MIN_COLUMN_WIDTH)
}

// ---------------------------------------------------------------------------
// The state
// ---------------------------------------------------------------------------

/// The cell a field is open over: where it is drawn, and what it writes.
///
/// The line and column place the field; the path and the key are what the
/// write needs, and they are kept beside the indexes because a rebuild — the
/// watcher re-resolving the table under the field — can move a row to another
/// line. [`BasesView::rebuild_table`] drops the edit when the line it opened
/// on no longer stands for the same note.
pub struct CellEdit {
    /// Index into [`crate::bases::table::TableState::lines`].
    pub line: usize,
    /// Index into the table's columns.
    pub column: usize,
    /// The note the row stands for.
    pub path: String,
    /// The frontmatter key the column names.
    pub key: String,
    /// What the cell is edited as ([`cell_type`]): its own value's kind,
    /// which need not be the column's.
    pub kind: scoria_bases::rule::PropertyKind,
}

/// What editing through the table keeps between renders.
///
/// The field is built on the first edit rather than in the constructor: the
/// shell resets this state with [`Default`], which has no `cx` to make an
/// entity with, and a base is usually read without one ever being opened.
#[derive(Default)]
pub struct EditState {
    pub cell: Option<CellEdit>,
    pub menu: Option<HeaderMenu>,
    pub field: Option<Entity<TextInput>>,
    /// Keeps the field's Submit and Cancel coming; dropped with the state.
    pub subscription: Option<Subscription>,
    /// Whether the open field shows its value suggestions. Observed: a text
    /// or list cell opens with a `suggestion-container mod-property-value`
    /// under it, Escape closes the list alone, and a second Escape leaves
    /// the cell. With no row to show, one Escape leaves (1.15.1).
    pub suggestions: bool,
    /// The keyboard-selected suggestion, when one is.
    pub suggest: Option<usize>,
    /// Whether the open field has held text: a text cell emptied lists
    /// nothing, where one opened empty lists every value.
    pub had_text: bool,
    /// The text a text or number cell opened with: left as it was, the
    /// cell writes nothing ([`typed_change`]).
    pub opened: String,
    /// Whether the frame after the cell opened was already asked for: the
    /// suggestion list hangs under the cell's box, which is measured only
    /// once the cell has painted.
    pub frame_asked: bool,
    /// Set while the open cell is a list or tags cell, which edits as pills
    /// with the field as the input after them rather than as one text.
    pub pills: Option<CellPills>,
}

/// A list or tags cell open as pills: the items the note holds, kept here
/// so that each add or remove writes the whole list at once, and the pill a
/// first Backspace selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellPills {
    pub items: Vec<String>,
    pub selected: Option<usize>,
}

/// The anchor key the open cell records its box under, so the suggestion
/// list can hang under it.
pub const CELL_KEY: u64 = 0x4345_4c4c;

/// The anchor key the open cell's suggestion list records its box under: a
/// press in it is not a press outside the cell.
pub const CELL_LIST_KEY: u64 = 0x4345_4c53;

/// How many suggestions the list shows at most. **Unprobed**: Obsidian's
/// own cap, if any; the fixture never had more than six.
pub const MAX_SUGGESTIONS: usize = 20;

impl EditState {
    pub fn state_json(&self) -> Json {
        json!({
            "cell": self.cell.as_ref().map(|cell| json!({
                "line": cell.line,
                "column": cell.column,
                "path": cell.path,
                "key": cell.key,
            })),
            "suggestions": self.suggestions,
            "suggest": self.suggest,
            "pills": self.pills.as_ref().map(|p| json!({
                "items": p.items,
                "selected": p.selected,
            })),
            "menu": self.menu.as_ref().map(|menu| json!({
                "column": menu.column,
                "id": menu.id,
                "x": f32::from(menu.position.x),
                "y": f32::from(menu.position.y),
                "rows": menu.rows.iter().map(|row| json!({
                    "id": row.id,
                    "label": row.label,
                    "icon": row.icon,
                    "checked": row.checked,
                    "warning": row.warning,
                    "submenu": row.submenu,
                })).collect::<Vec<_>>(),
                "submenu": menu.submenu,
                "type": menu.type_key.as_ref().map(|(k, t)| json!({"key": k, "type": t.as_str()})),
            })),
        })
    }
}

/// What [`gpui::StatefulInteractiveElement::on_drag`] carries while a header
/// grip is being dragged: which column's edge is moving.
///
/// It draws nothing. Obsidian's own drag may show a guide line; the run never
/// captured one, and moving the header's own edge is what this build does
/// instead.
#[derive(Clone)]
pub struct ColumnDrag {
    pub column: usize,
}

/// What a drag of the header itself carries: which column is being moved.
/// Observed: a header is draggable, the body wears `is-grabbing`, and a
/// `table-drag-target mod-col` line (0 wide, the table's full height) marks
/// where it would land.
#[derive(Clone)]
pub struct HeaderMove {
    pub column: usize,
}

impl gpui::Render for HeaderMove {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

impl gpui::Render for ColumnDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

// ---------------------------------------------------------------------------
// The view's own methods
// ---------------------------------------------------------------------------

impl BasesView {
    // ----- the header menu ---------------------------------------------------

    /// Opens the column header's context menu at the pointer.
    pub(super) fn open_header_menu(
        &mut self,
        column: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        // Opening a menu is the last moment an open field can be written.
        self.commit_cell_edit(cx);
        let Some(col) = self.table().and_then(|t| t.columns.get(column)).cloned() else {
            return;
        };
        let id = col.id.clone();
        let kind = match &col.source {
            ColumnSource::File(f) if f.eq_ignore_ascii_case("name") => HeaderKind::FileName,
            ColumnSource::File(_) => HeaderKind::File,
            ColumnSource::Formula(_) => HeaderKind::Formula,
            ColumnSource::Property(_) => HeaderKind::Property,
        };
        let sort = self.view().and_then(|v| sort_direction(v, &id));
        let type_key = match &col.source {
            ColumnSource::Property(name) => {
                let key = name.strip_prefix("note.").unwrap_or(name).to_string();
                let ty = self.property_type_of(&key);
                Some((key, ty))
            }
            _ => None,
        };
        self.editing.menu = Some(HeaderMenu {
            column,
            id,
            position,
            rows: header_menu_rows(kind, sort.as_deref()),
            type_key,
            submenu: false,
        });
        cx.notify();
    }

    /// The type a frontmatter key has: `types.json` first, then what its
    /// values infer, which is what the *Property type* submenu checks.
    pub(crate) fn property_type_of(&self, key: &str) -> PropertyType {
        use scoria_bases::rule::PropertyKind;
        match self.note_kind(key) {
            PropertyKind::Number => PropertyType::Number,
            PropertyKind::Checkbox => PropertyType::Checkbox,
            PropertyKind::Date => PropertyType::Date,
            PropertyKind::DateTime => PropertyType::DateTime,
            PropertyKind::List => PropertyType::MultiText,
            PropertyKind::Tags => PropertyType::Tags,
            _ => PropertyType::Text,
        }
    }

    pub(super) fn close_header_menu(&mut self, cx: &mut Context<Self>) {
        if self.editing.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Where a page opened from a column header hangs: under the header
    /// cell, which is where Obsidian put the *Edit* and *Summarize* pages
    /// (observed at y 152 under a header ending at 148).
    pub(super) fn header_page_anchor(&self, column: usize) -> Option<Point<Pixels>> {
        let row = self.anchor(HEADER_ROW_KEY)?;
        let before: f32 = self.table_state.widths.iter().take(column).sum();
        Some(Point::new(
            row.origin.x + px(before),
            row.origin.y + row.size.height + px(4.),
        ))
    }

    /// Opens the properties panel on `page`, hung under column `column`'s
    /// header rather than under the toolbar's button.
    pub(super) fn open_page_under_header(
        &mut self,
        column: usize,
        page: super::toolbar::Page,
        cx: &mut Context<Self>,
    ) {
        self.settle_formula_name(cx);
        self.toolbar.pinned_at = self.header_page_anchor(column);
        self.toolbar.panel = super::toolbar::Panel::Properties;
        self.toolbar.page = page;
        self.toolbar.combo = None;
        self.toolbar.selected = None;
        self.toolbar.editing = None;
        cx.notify();
    }

    /// What a menu row writes. Every one of these goes through
    /// [`BasesView::edit_view`], which re-resolves the table from the parsed
    /// base and schedules the save; the `.base` is never serialized here.
    pub(super) fn header_menu_pick(&mut self, row: &'static str, cx: &mut Context<Self>) {
        let Some(menu) = self.editing.menu.take() else {
            return;
        };
        let id = menu.id;
        let column = menu.column;
        match row {
            "hide-column" => {
                // A view with no `order` shows the columns its rows imply,
                // which is exactly the table's own column list.
                let implied: Vec<String> = self
                    .table()
                    .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
                    .unwrap_or_default();
                self.edit_view(move |view| hide_column(view, &id, &implied), cx);
            }
            "sort-asc" => self.edit_view(move |view| prepend_sort(view, &id, ASC), cx),
            "sort-desc" => self.edit_view(move |view| prepend_sort(view, &id, DESC), cx),
            "clear-sort" => self.edit_view(move |view| clear_sort(view, &id), cx),
            // Observed (`s18` `applied:Group by this property`): the file
            // gained `groupBy: {property: due, direction: ASC}` for the
            // header clicked, the id spelled as `order` spells it.
            "group-by" => self.edit_view(move |view| set_group_property(view, &id), cx),
            "edit-property" => {
                let page = super::toolbar::Page::Property(scoria_bases::layout::qualify(&id));
                self.open_page_under_header(column, page, cx);
            }
            "edit-formula" => {
                let name = id.strip_prefix("formula.").unwrap_or(&id).to_string();
                self.open_page_under_header(column, super::toolbar::Page::Formula(name), cx);
            }
            "summarize" => self.summarize_from_header(column, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The *Property type* submenu's pick: `types.json` is the workspace's
    /// to write, so the view only asks.
    fn header_menu_pick_type(&mut self, ty: PropertyType, cx: &mut Context<Self>) {
        let Some(menu) = self.editing.menu.take() else {
            return;
        };
        if let Some((key, _)) = menu.type_key {
            cx.emit(super::view::BasesEvent::SetPropertyType { key, ty });
        }
        cx.notify();
    }

    /// The menu itself, over everything else: Obsidian's `.menu`, 25 px rows
    /// of a 16 px icon and the label, a separator per section change, a
    /// check on a `mod-checked` row and the warning colour on `is-warning`,
    /// and the *Property type* list beside its row while the pointer rests
    /// on it. A press outside closes it.
    pub(super) fn render_header_menu(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.editing.menu.as_ref()?;
        let mut list = div()
            .id("bases-header-menu")
            .relative()
            .flex()
            .flex_col()
            .min_w(px(192.))
            .py(px(6.))
            .bg(theme.tokens.menu_background)
            .border_1()
            .border_color(theme.tokens.menu_border_color)
            .rounded(px(8.))
            .shadow_lg()
            .text_size(px(FONT_UI_SMALL))
            .text_color(theme.tokens.text_normal)
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_header_menu(cx)));
        let mut type_row_top = px(0.);
        let mut y = px(6.);
        for (ix, row) in menu.rows.iter().enumerate() {
            if row.label == SEPARATOR {
                list = list.child(
                    div()
                        .my(px(6.))
                        .h(px(1.))
                        .bg(theme.tokens.background_modifier_border),
                );
                y += px(13.);
                continue;
            }
            if row.submenu {
                type_row_top = y;
            }
            let id = row.id;
            let submenu = row.submenu;
            let color = if row.warning {
                theme.tokens.text_error
            } else {
                theme.tokens.text_normal
            };
            list = list.child(
                div()
                    .id(("bases-header-item", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .h(px(25.))
                    .mx(px(6.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_color(color)
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if let Some(menu) = this.editing.menu.as_mut() {
                            if *hovered && menu.submenu != submenu {
                                menu.submenu = submenu;
                                cx.notify();
                            }
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if submenu {
                            if let Some(menu) = this.editing.menu.as_mut() {
                                menu.submenu = true;
                                cx.notify();
                            }
                        } else {
                            this.header_menu_pick(id, cx);
                        }
                    }))
                    .child(crate::assets::icon(row.icon, 16., theme.tokens.text_muted))
                    .child(div().flex_1().child(SharedString::from(row.label)))
                    .when(row.checked, |d| {
                        d.child(crate::assets::icon("check", 14., theme.tokens.text_muted))
                    })
                    .when(submenu, |d| {
                        d.child(crate::assets::icon(
                            "chevron-right",
                            14.,
                            theme.tokens.text_muted,
                        ))
                    }),
            );
            y += px(25.);
        }
        if menu.submenu {
            if let Some((_, current)) = menu.type_key.as_ref() {
                let current = *current;
                let mut sub = div()
                    .id("bases-header-type-menu")
                    .absolute()
                    .left(px(188.))
                    .top(type_row_top)
                    .flex()
                    .flex_col()
                    .min_w(px(126.))
                    .py(px(6.))
                    .bg(theme.tokens.menu_background)
                    .border_1()
                    .border_color(theme.tokens.menu_border_color)
                    .rounded(px(8.))
                    .shadow_lg()
                    .occlude();
                for (ix, (label, icon_name, ty)) in TYPE_ROWS.iter().enumerate() {
                    let ty = *ty;
                    sub = sub.child(
                        div()
                            .id(("bases-header-type", ix))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .h(px(25.))
                            .mx(px(6.))
                            .px(px(8.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                            .on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.header_menu_pick_type(ty, cx)
                                }),
                            )
                            .child(crate::assets::icon(icon_name, 16., theme.tokens.text_muted))
                            .child(div().flex_1().child(SharedString::from(*label)))
                            .when(ty == current, |d| {
                                d.child(crate::assets::icon("check", 14., theme.tokens.text_muted))
                            }),
                    );
                }
                list = list.child(sub);
            }
        }
        Some(
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    // ----- the header drag ---------------------------------------------------

    /// A header dragged onto another column: `order` is rewritten.
    pub(super) fn drop_column(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.table_state.drop_at = None;
        let shown: Vec<String> = self
            .table()
            .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default();
        if from == to || from + 1 == to {
            cx.notify();
            return;
        }
        self.edit_view(
            move |view| super::writes::move_column(view, from, to, &shown),
            cx,
        );
    }

    /// Where a dragged header would land, from the pointer's x against the
    /// column edges: the slot whose left edge is nearest.
    pub(super) fn header_drag_over(
        &mut self,
        pointer_x: Pixels,
        table_left: Pixels,
        cx: &mut Context<Self>,
    ) {
        let x = f32::from(pointer_x) - f32::from(table_left);
        let mut edge = 0.;
        let mut slot = 0;
        for (ix, w) in self.table_state.widths.iter().enumerate() {
            if x < edge + w / 2. {
                slot = ix;
                break;
            }
            edge += w;
            slot = ix + 1;
        }
        if self.table_state.drop_at != Some(slot) {
            self.table_state.drop_at = Some(slot);
            cx.notify();
        }
    }

    /// A header grip moved: the column's right edge follows the pointer.
    ///
    /// `table_left` is the left edge of the table itself, which the drag event
    /// carries as its own element's bounds; the column's left edge is that
    /// plus the widths before it, so the width is read off the pointer rather
    /// than accumulated from deltas and cannot drift. 88 px is the floor,
    /// observed: the fixture's shortest label came out 88 px wide.
    ///
    /// Nothing is written while the pointer moves. `columnSize` is one write
    /// at the end of the drag, which is both what the run saw ("lands on disk
    /// within about a second") and what keeps a 20 000-row table from being
    /// re-evaluated on every mouse move.
    pub(super) fn resize_column(
        &mut self,
        column: usize,
        pointer_x: Pixels,
        table_left: Pixels,
        cx: &mut Context<Self>,
    ) {
        let before: f32 = self.table_state.widths.iter().take(column).sum();
        let width = resized_width(f32::from(table_left) + before, f32::from(pointer_x));
        let Some(slot) = self.table_state.widths.get_mut(column) else {
            return;
        };
        if (*slot - width).abs() < 0.5 {
            return;
        }
        *slot = width;
        self.table_state.resize = Some(ColumnResize { column, width });
        cx.notify();
    }

    /// The drag ended: `columnSize` is written as an integer px map keyed by
    /// the id `order` carries.
    pub(super) fn finish_column_resize(&mut self, cx: &mut Context<Self>) {
        let Some(resize) = self.table_state.resize.take() else {
            return;
        };
        let Some(id) = self
            .table()
            .and_then(|t| t.columns.get(resize.column))
            .map(|c| c.id.clone())
        else {
            return;
        };
        let width = resize.width as f64;
        self.edit_view(
            move |view| scoria_bases::layout::set_column_size(view, &id, width),
            cx,
        );
    }

    // ----- the cell field ----------------------------------------------------

    /// The field, built on the first edit and kept for the rest of the
    /// session.
    fn cell_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = self.editing.field.clone() {
            return field;
        }
        let field = cx.new(|cx| TextInput::new("", cx));
        // Enter and Escape reach the field as its own Submit and Cancel, so
        // nothing here has to race an action: the field is focused and the
        // bindings are its key context's. Both hand focus back to the view,
        // whose cursor the next key drives.
        self.editing.subscription = Some(cx.subscribe_in(
            &field,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                // Enter commits the selected suggestion when one is, else
                // what was typed, and leaves the cell with the cursor on it.
                // A list cell stays open for the next item.
                InputEvent::Submit if this.editing.pills.is_some() => {
                    this.list_cell_key(PillKey::Enter, window, cx);
                }
                InputEvent::Submit => {
                    this.text_cell_key(PillKey::Enter, window, cx);
                }
                // Observed: the first Escape closes the suggestion list,
                // the second leaves the cell without writing. On 1.15.1 the
                // cursor stays on the cell, ringed (`2026-11-16` `s01`
                // `escape2`); 1.14.5 had let it go. With no suggestion to
                // show the first one leaves (`2026-12-24` `s01`), and a list
                // cell writes what was typed ([`pill_key`]).
                InputEvent::Cancel if this.editing.pills.is_some() => {
                    this.list_cell_key(PillKey::Escape, window, cx);
                }
                InputEvent::Cancel => {
                    if !this.cell_suggestions(cx).is_empty() {
                        this.editing.suggestions = false;
                        this.editing.suggest = None;
                        cx.notify();
                    } else {
                        this.cancel_cell_edit(cx);
                        this.focus_view(window, cx);
                    }
                }
                InputEvent::Changed => {
                    this.editing.suggestions = this.cell_suggests();
                    // A text cell emptied lists nothing (`a01-clearedEnter`),
                    // where one opened empty lists every value.
                    let empty = this.suggestion_prefix(cx).is_empty();
                    if this.is_text_cell() && empty && this.editing.had_text {
                        this.editing.suggestions = false;
                    }
                    this.editing.had_text |= !empty;
                    // Typing is not the second Backspace: a pill the first
                    // one selected loses the selection.
                    if let Some(pills) = this.editing.pills.as_mut() {
                        pills.selected = None;
                    }
                    this.highlight_first(cx);
                    cx.notify();
                }
                InputEvent::Down => this.move_suggestion(1, cx),
                InputEvent::Up => this.move_suggestion(-1, cx),
            },
        ));
        self.editing.field = Some(field.clone());
        field
    }

    /// Opens the field over one cell, with the property's own value in it.
    ///
    /// The value shown is read from the note rather than from the cell: a
    /// cell's text is what the table *renders* (a list joins with a bare
    /// `,`), and what a field has to commit is what the properties block
    /// holds, which is [`scoria_formats::properties::Value::display`] — the
    /// same text the property editor puts in its own field. The cell's text is
    /// the fallback for a note that cannot be read.
    pub(super) fn start_cell_edit(
        &mut self,
        line: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Opening another cell is the last moment this one can be written.
        self.commit_cell_edit(cx);
        self.editing.menu = None;
        let Some(found) = self.cell_target(line, column) else {
            return;
        };
        let (path, key, fallback) = found;
        use scoria_bases::rule::PropertyKind;
        // `None` when the note cannot be read; `Some(None)` when it can and
        // does not hold the key.
        let stored: Option<Option<Value>> = self.note_text(&path).map(|text| {
            scoria_cache::note_properties(&text)
                .and_then(|props| props.get(&key).map(|p| p.value.clone()))
        });
        // The cell is what its own value is, and the column's kind where
        // the note holds none ([`cell_kind`]).
        let column_kind = self.note_kind(&key);
        let kind = match (self.vault(), &stored) {
            (Some(state), Some(held)) => {
                cell_kind(&key, held.as_ref(), &state.property_types(), column_kind)
            }
            _ => column_kind,
        };
        // A list or tags cell edits as pills, the field being the empty
        // input after them (observed, `s24` `cells.tags.afterClick`: the
        // focus in an empty `multi-select-input`, nothing selected).
        self.editing.pills = match (kind, &stored) {
            (PropertyKind::List | PropertyKind::Tags, Some(stored)) => pill_items(stored.as_ref())
                .map(|items| CellPills {
                    items,
                    selected: None,
                }),
            _ => None,
        };
        let shown = match &self.editing.pills {
            Some(_) => String::new(),
            None => stored
                .flatten()
                .map(|value| value.display())
                .unwrap_or(fallback),
        };
        self.editing.had_text = !shown.is_empty();
        self.editing.opened = shown.clone();
        let field = self.cell_field(window, cx);
        // Observed (`s24` `escapeEdit`): typing `9.9` into a cell holding
        // `2.7` left `9.9`, so the value opens selected and typing replaces
        // it.
        field.update(cx, |input, cx| {
            input.set_text(shown, cx);
            input.select_all(cx);
        });
        window.focus(&field.focus_handle(cx), cx);
        // A text or list cell opens with its suggestions showing; a number
        // or a date has none to show.
        self.editing.suggestions = has_suggestions(kind);
        self.editing.suggest = None;
        self.editing.frame_asked = false;
        self.collapse_selection();
        self.table_state.focused = Some((line, column));
        self.editing.cell = Some(CellEdit {
            line,
            column,
            path,
            key,
            kind,
        });
        self.highlight_first(cx);
        cx.notify();
    }

    // ----- the table's cursor -------------------------------------------------

    /// The lines that are rows, in order: what the cursor moves over.
    fn row_lines(&self) -> Vec<usize> {
        self.table_state
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| matches!(line, Line::Row { .. }))
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Moves the cursor `dl` rows and `dc` columns, clamped to the table.
    pub(super) fn move_cursor(&mut self, dl: i32, dc: i32, cx: &mut Context<Self>) {
        let rows = self.row_lines();
        let columns = self.table().map_or(0, |t| t.columns.len());
        let Some((line, column)) = self.table_state.focused else {
            return;
        };
        if rows.is_empty() || columns == 0 {
            return;
        }
        // A plain arrow drops the range and moves from the cursor (`s01`).
        self.collapse_selection();
        let at = rows.iter().position(|l| *l == line).unwrap_or(0) as i32;
        let next_row = (at + dl).clamp(0, rows.len() as i32 - 1) as usize;
        let next_col = (column as i32 + dc).clamp(0, columns as i32 - 1) as usize;
        self.table_state.focused = Some((rows[next_row], next_col));
        cx.notify();
    }

    /// Tab and Shift+Tab: the next or previous cell, wrapping across rows.
    pub(super) fn step_cursor(&mut self, delta: i32, cx: &mut Context<Self>) {
        let rows = self.row_lines();
        let columns = self.table().map_or(0, |t| t.columns.len());
        let Some((line, column)) = self.table_state.focused else {
            return;
        };
        if rows.is_empty() || columns == 0 {
            return;
        }
        self.collapse_selection();
        let at = rows.iter().position(|l| *l == line).unwrap_or(0);
        let flat = (at * columns + column) as i64 + delta as i64;
        let flat = flat.clamp(0, (rows.len() * columns) as i64 - 1) as usize;
        self.table_state.focused = Some((rows[flat / columns], flat % columns));
        cx.notify();
    }

    /// Enter, Delete and Backspace on the cursor: the cell's editor, a
    /// checkbox flipped, or for a formula the **Edit formula** page
    /// (observed: Enter on a formula cell opened it). The name and the
    /// other `file.*` cells have nothing to open.
    pub(super) fn open_focused_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((line, column)) = self.table_state.focused else {
            return;
        };
        let Some(col) = self.table().and_then(|t| t.columns.get(column)).cloned() else {
            return;
        };
        match &col.source {
            ColumnSource::Formula(name) => {
                let name = name.clone();
                self.open_page_under_header(column, super::toolbar::Page::Formula(name), cx);
            }
            ColumnSource::Property(_) => {
                let checkbox = self
                    .table()
                    .and_then(|t| row_of(t, *self.table_state.lines.get(line)?))
                    .and_then(|row| row.cells.get(column))
                    .is_some_and(|cell| cell.kind == scoria_bases::CellKind::Checkbox);
                if checkbox {
                    self.toggle_checkbox_cell(line, column, cx);
                } else {
                    self.start_cell_edit(line, column, window, cx);
                }
            }
            ColumnSource::File(_) => {}
        }
    }

    /// A printable key on the cursor: the editor opens holding that
    /// character (observed, `s25` `typeOnFocused`: typing `7` on a focused
    /// list cell opened its `multi-select-input`; the Escape after it wrote
    /// the item, as [`pill_key`] has it). The 1.15.1 run of 2026-12-24 saw a
    /// typed key open nothing (`s07`), so this is not settled there.
    pub(super) fn type_into_focused(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((line, column)) = self.table_state.focused else {
            return;
        };
        let editable = self
            .table()
            .and_then(|t| t.columns.get(column))
            .and_then(editable_key)
            .is_some();
        let checkbox = self
            .table()
            .and_then(|t| row_of(t, *self.table_state.lines.get(line)?))
            .and_then(|row| row.cells.get(column))
            .is_some_and(|cell| cell.kind == scoria_bases::CellKind::Checkbox);
        if !editable || checkbox {
            return;
        }
        self.start_cell_edit(line, column, window, cx);
        if let Some(field) = self.editing.field.clone() {
            field.update(cx, |input, cx| input.set_text(text.to_string(), cx));
        }
        self.editing.suggestions = self.cell_suggests();
        self.highlight_first(cx);
        cx.notify();
    }

    // ----- the suggestion list -----------------------------------------------

    /// Whether the open cell is of a kind that lists values under it.
    fn cell_suggests(&self) -> bool {
        self.editing
            .cell
            .as_ref()
            .is_some_and(|cell| has_suggestions(cell.kind))
    }

    /// Whether the open cell is a text property's: one field holding the
    /// whole value, where a list cell has pills.
    fn is_text_cell(&self) -> bool {
        use scoria_bases::rule::PropertyKind;
        self.editing.pills.is_none()
            && self
                .editing
                .cell
                .as_ref()
                .is_some_and(|cell| matches!(cell.kind, PropertyKind::Text | PropertyKind::Unknown))
    }

    /// Highlights the first suggestion when the field holds text that lists
    /// any, and none otherwise: what Enter and Tab then take. Observed for a
    /// list cell (`bl` and Enter wrote `blue`; an empty input highlights
    /// nothing) and for a text cell, as it opens and as it is typed in
    /// ([`text_key`]).
    fn highlight_first(&mut self, cx: &gpui::App) {
        let first = (self.editing.pills.is_some() || self.is_text_cell())
            && !self.suggestion_prefix(cx).is_empty()
            && !self.cell_suggestions(cx).is_empty();
        self.editing.suggest = first.then_some(0);
    }

    /// Enter or Tab in an open text or number cell, answering whether what
    /// was typed was written and the cell left, which is when Tab steps on.
    /// What each does is [`text_key`]'s.
    pub(super) fn text_cell_key(
        &mut self,
        key: PillKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let highlighted = self.selected_suggestion(cx);
        // Only a text cell opens over a list with no row highlighted.
        let listed = self.is_text_cell() && !self.cell_suggestions(cx).is_empty();
        let wrote_typed = match text_key(key, highlighted.as_deref(), listed) {
            TextMove::Stay => return false,
            TextMove::Take(pick) => {
                self.take_suggestion(&pick, cx);
                false
            }
            TextMove::Write => true,
        };
        self.commit_cell_edit(cx);
        self.focus_view(window, cx);
        wrote_typed
    }

    /// The part of the field a suggestion completes: the whole text for a
    /// text property and for a list's pill input, the item after the last
    /// comma for a list edited as text.
    fn suggestion_prefix(&self, cx: &gpui::App) -> String {
        let text = self
            .editing
            .field
            .as_ref()
            .map(|f| f.read(cx).text().to_string())
            .unwrap_or_default();
        if self.editing.pills.is_some() {
            return text.trim().to_string();
        }
        let key = self
            .editing
            .cell
            .as_ref()
            .map(|c| c.key.clone())
            .unwrap_or_default();
        use scoria_bases::rule::PropertyKind;
        if matches!(
            self.note_kind(&key),
            PropertyKind::List | PropertyKind::Tags
        ) {
            text.rsplit(',').next().unwrap_or("").trim().to_string()
        } else {
            text.trim().to_string()
        }
    }

    /// The values the open cell's property holds elsewhere, narrowed by
    /// what is typed and without the typed value itself.
    pub(super) fn cell_suggestions(&self, cx: &gpui::App) -> Vec<String> {
        let Some(cell) = self.editing.cell.as_ref() else {
            return Vec::new();
        };
        if !self.editing.suggestions {
            return Vec::new();
        }
        let prefix = self.suggestion_prefix(cx).to_lowercase();
        let taken: &[String] = self
            .editing
            .pills
            .as_ref()
            .map_or(&[], |p| p.items.as_slice());
        if self.editing.pills.is_some() {
            return pill_suggestions(self.values_of(&cell.key), &prefix, taken);
        }
        if self.is_text_cell() {
            // The text as the field holds it, case and spaces kept: the
            // value spelled that way is the row that leads.
            let typed = self
                .editing
                .field
                .as_ref()
                .map(|f| f.read(cx).text().to_string())
                .unwrap_or_default();
            return text_suggestions(self.texts_of(&cell.key), &typed);
        }
        // The filter's value field narrows the same way, without the
        // pills it has. Observed for the cell (`s24` `cells.tags`): the
        // `tags` cell of a note tagged `rock` listed `glass`, `trip`,
        // `volcanic`, `rock` left out; with `newtag` typed it was gone.
        super::toolbar_filter::value_suggestions(self.values_of(&cell.key), &prefix, taken)
    }

    /// The open cell's field for the control socket: its text and the
    /// suggestions listed under it, `null` with no cell open.
    pub fn cell_field_json(&self, cx: &gpui::App) -> Json {
        let Some(field) = self
            .editing
            .field
            .as_ref()
            .filter(|_| self.editing.cell.is_some())
        else {
            return Json::Null;
        };
        json!({
            "text": field.read(cx).text(),
            "listed": self.cell_suggestions(cx),
        })
    }

    /// The keyboard-selected suggestion.
    fn selected_suggestion(&self, cx: &Context<Self>) -> Option<String> {
        let ix = self.editing.suggest?;
        self.cell_suggestions(cx).into_iter().nth(ix)
    }

    /// Enter, Tab or Escape in an open list cell, answering whether the cell
    /// was left. What each does is [`pill_key`]'s.
    pub(super) fn list_cell_key(
        &mut self,
        key: PillKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let typed = self
            .editing
            .field
            .as_ref()
            .map(|f| f.read(cx).text().to_string())
            .unwrap_or_default();
        let highlighted = self.selected_suggestion(cx);
        let listed = !self.cell_suggestions(cx).is_empty();
        let leave = match pill_key(key, &typed, highlighted.as_deref(), listed) {
            PillMove::AddAndStay(item) => {
                self.add_cell_pill(&item, cx);
                false
            }
            PillMove::AddAndLeave(item) => {
                self.add_cell_pill(&item, cx);
                true
            }
            PillMove::Stay => false,
            PillMove::Leave => true,
            PillMove::CloseList => {
                self.editing.suggestions = false;
                self.editing.suggest = None;
                false
            }
        };
        if leave {
            self.cancel_cell_edit(cx);
            self.focus_view(window, cx);
        }
        cx.notify();
        leave
    }

    /// Writes one more item of the open list cell, at once, and empties the
    /// input for the next.
    fn add_cell_pill(&mut self, item: &str, cx: &mut Context<Self>) {
        let Some((path, key)) = self
            .editing
            .cell
            .as_ref()
            .map(|edit| (edit.path.clone(), edit.key.clone()))
        else {
            return;
        };
        let Some(pills) = self.editing.pills.as_mut() else {
            return;
        };
        let Some(value) = add_pill(&pills.items, item) else {
            return;
        };
        if let Value::List(items) = &value {
            pills.items = items.clone();
        }
        pills.selected = None;
        self.editing.suggestions = true;
        self.editing.suggest = None;
        self.write_cell_value(&path, &key, value, cx);
        if let Some(field) = self.editing.field.clone() {
            field.update(cx, |input, cx| input.set_text(String::new(), cx));
        }
    }

    /// The table was resolved again under an open list cell: its pills are
    /// what the note holds now, so the next item is added to that list and
    /// not to one another program has changed since.
    pub(super) fn refresh_pills(&mut self, path: &str, key: &str) {
        if self.editing.pills.is_none() {
            return;
        }
        let items = self.note_text(path).and_then(|text| {
            let props = scoria_cache::note_properties(&text);
            pill_items(props.as_ref().and_then(|p| p.get(key)).map(|p| &p.value))
        });
        if let (Some(items), Some(pills)) = (items, self.editing.pills.as_mut()) {
            if pills.items != items {
                pills.items = items;
                pills.selected = None;
            }
        }
    }

    fn move_suggestion(&mut self, delta: i32, cx: &mut Context<Self>) {
        let count = self.cell_suggestions(cx).len();
        if count == 0 {
            return;
        }
        self.editing.suggestions = true;
        let next = match self.editing.suggest {
            None if delta > 0 => 0,
            None => count - 1,
            Some(ix) => (ix as i64 + delta as i64).rem_euclid(count as i64) as usize,
        };
        self.editing.suggest = Some(next);
        cx.notify();
    }

    /// Puts a picked suggestion into the field: in place of the whole text
    /// for a text property, in place of the item being typed for a list.
    pub(super) fn take_suggestion(&mut self, pick: &str, cx: &mut Context<Self>) {
        let Some(field) = self.editing.field.clone() else {
            return;
        };
        let key = self
            .editing
            .cell
            .as_ref()
            .map(|c| c.key.clone())
            .unwrap_or_default();
        use scoria_bases::rule::PropertyKind;
        let is_list = matches!(
            self.note_kind(&key),
            PropertyKind::List | PropertyKind::Tags
        );
        let text = field.read(cx).text().to_string();
        let next = if is_list {
            let mut items: Vec<String> = text.split(',').map(|s| s.trim().to_string()).collect();
            if let Some(last) = items.last_mut() {
                *last = pick.to_string();
            } else {
                items.push(pick.to_string());
            }
            items.retain(|s| !s.is_empty());
            items.join(", ")
        } else {
            pick.to_string()
        };
        field.update(cx, |input, cx| input.set_text(next, cx));
        self.editing.suggestions = false;
        self.editing.suggest = None;
    }

    /// A click on a suggestion. Observed on 1.15.1
    /// (`2026-12-24-bases-cell-escape.json`, `s03`): in a list cell the value
    /// becomes a pill, is written, and the cell stays open with the input
    /// focused; in a text cell it is written and the cell is left.
    pub(super) fn pick_suggestion(
        &mut self,
        pick: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.pills.is_some() {
            self.add_cell_pill(&pick, cx);
            if let Some(field) = self.editing.field.clone() {
                window.focus(&field.focus_handle(cx), cx);
            }
            cx.notify();
            return;
        }
        self.take_suggestion(&pick, cx);
        self.commit_cell_edit(cx);
        self.focus_view(window, cx);
    }

    /// The suggestion list under the open cell: Obsidian's
    /// `suggestion-container mod-property-value`, 3 px under the cell
    /// (observed at y 241 under a cell ending at 238), one 29 px row per
    /// value with the keyboard's pick washed.
    pub(super) fn render_cell_suggestions(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.cell_suggestions(cx);
        if shown.is_empty() {
            self.forget_anchor(CELL_LIST_KEY);
            return None;
        }
        let cell = self.anchor(CELL_KEY)?;
        let at = Point::new(cell.origin.x, cell.origin.y + cell.size.height + px(3.));
        let selected = self.editing.suggest;
        let list = div()
            .id("bases-cell-suggestions")
            .relative()
            .child(self.measure(CELL_LIST_KEY))
            .flex()
            .flex_col()
            .min_w(px(66.))
            .max_h(px(300.))
            .p(px(6.))
            // A `.suggestion-container.mod-property-value`.
            .bg(theme.tokens.suggestion_background)
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .rounded(px(8.))
            .shadow_lg()
            .text_size(px(FONT_UI_SMALL))
            .text_color(theme.tokens.text_normal)
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(shown.into_iter().enumerate().map(|(ix, value)| {
                let pick = value.clone();
                div()
                    .id(("bases-cell-suggestion", ix))
                    .h(px(29.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(selected == Some(ix), |d| {
                        d.bg(theme.tokens.background_modifier_hover)
                    })
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.pick_suggestion(pick.clone(), window, cx);
                    }))
                    .child(SharedString::from(value))
            }));
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The note, the key and the cell's own text for one cell, when that cell
    /// is one a frontmatter write can reach.
    fn cell_target(&self, line: usize, column: usize) -> Option<(String, String, String)> {
        let table = self.table()?;
        let row = row_of(table, *self.table_state.lines.get(line)?)?;
        let key = editable_key(table.columns.get(column)?)?.to_string();
        let text = row.cells.get(column).map(cell_text).unwrap_or_default();
        Some((row.file.path.clone(), key, text))
    }

    /// Writes what was typed and closes the cell. Enter in a text or number
    /// cell, a press outside the field and opening another cell all come
    /// here; the keys of a list cell go to [`BasesView::list_cell_key`].
    pub(super) fn commit_cell_edit(&mut self, cx: &mut Context<Self>) {
        match self.take_cell_edit(cx) {
            Some(CellWrite::Typed { path, key, typed }) => self.write_cell(&path, &key, &typed, cx),
            Some(CellWrite::Value { path, key, value }) => {
                self.write_cell_value(&path, &key, value, cx)
            }
            None => {}
        }
    }

    /// Closes the open cell and hands back what it would write, unwritten:
    /// [`BasesView::commit_cell_edit`] for a caller that has to make the
    /// write itself and at once. The workspace does as the app or the vault
    /// goes, when an event from here would be heard after the last save.
    pub(crate) fn take_cell_edit(&mut self, cx: &mut Context<Self>) -> Option<CellWrite> {
        let edit = self.editing.cell.take()?;
        let typed = self.editing.field.as_ref()?.read(cx).text().to_string();
        self.editing.suggestions = false;
        self.editing.suggest = None;
        cx.notify();
        match self.editing.pills.take() {
            // A list cell: what is typed in the input after the pills is one
            // more item, and an empty input writes nothing.
            Some(pills) => add_pill(&pills.items, &typed).map(|value| CellWrite::Value {
                path: edit.path,
                key: edit.key,
                value,
            }),
            None => typed_change(&self.editing.opened, &typed).map(|typed| CellWrite::Typed {
                path: edit.path,
                key: edit.key,
                typed: typed.to_string(),
            }),
        }
    }

    /// The field closes and nothing more is written: Escape in a text or
    /// number cell, and leaving a list cell whose items were each written
    /// as they came or went.
    pub(super) fn cancel_cell_edit(&mut self, cx: &mut Context<Self>) {
        self.editing.suggestions = false;
        self.editing.suggest = None;
        self.editing.pills = None;
        if self.editing.cell.take().is_some() {
            cx.notify();
        }
    }

    /// A pill's remove control: the item goes from the note at once and the
    /// cell stays open on the rest, as the properties block's pill drops at
    /// once ([[Specification#The property pills]]).
    pub(super) fn remove_cell_pill(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.editing.cell.as_ref() else {
            return;
        };
        let (path, key) = (edit.path.clone(), edit.key.clone());
        let Some(pills) = self.editing.pills.as_mut() else {
            return;
        };
        let Some(value) = remove_pill(&pills.items, index) else {
            return;
        };
        pills.items.remove(index);
        pills.selected = None;
        self.write_cell_value(&path, &key, value, cx);
        if let Some(field) = self.editing.field.clone() {
            window.focus(&field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Backspace in a list cell's input, caught before the field's own: in
    /// an empty input the first press selects the last pill and the second
    /// removes it; with text typed it is the field's character delete.
    pub(super) fn pill_backspace_action(
        &mut self,
        _: &crate::text_input::Backspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::properties::PillStep;
        let Some(pills) = self.editing.pills.as_ref() else {
            return;
        };
        let typed = self
            .editing
            .field
            .as_ref()
            .map(|f| f.read(cx).text().to_string())
            .unwrap_or_default();
        match pill_backspace(&pills.items, &typed, pills.selected) {
            PillStep::Text => {}
            PillStep::Select(ix) => {
                if let Some(pills) = self.editing.pills.as_mut() {
                    pills.selected = Some(ix);
                }
                cx.stop_propagation();
                cx.notify();
            }
            PillStep::Remove(ix) => {
                cx.stop_propagation();
                self.remove_cell_pill(ix, window, cx);
            }
            PillStep::Nothing => cx.stop_propagation(),
        }
    }

    /// A click on an editable checkbox cell flips the property.
    ///
    /// **Unprobed**, and against the one observation: Obsidian's own box is
    /// drawn `disabled`. A boolean has no text to type, so a field over one
    /// would be a field holding `true`; flipping it in place is the
    /// conventional reading, and the box is still drawn exactly as the run
    /// captured it.
    pub(super) fn toggle_checkbox_cell(
        &mut self,
        line: usize,
        column: usize,
        cx: &mut Context<Self>,
    ) {
        self.commit_cell_edit(cx);
        let Some((path, key, _)) = self.cell_target(line, column) else {
            return;
        };
        let checked = self
            .table()
            .and_then(|t| row_of(t, *self.table_state.lines.get(line)?))
            .and_then(|row| row.cells.get(column))
            .is_some_and(|cell| matches!(cell.value, scoria_bases::Value::Bool(true)));
        self.write_cell(&path, &key, if checked { "false" } else { "true" }, cx);
        cx.notify();
    }

    /// The note's bytes as they are on disk, for filling the field with the
    /// value the note really holds. A read, not a write.
    fn note_text(&self, path: &str) -> Option<String> {
        let state = self.vault()?;
        let absolute = state.vault().write_path(path).ok()?;
        std::fs::read_to_string(absolute).ok()
    }

    /// The frontmatter write itself, which the **workspace** performs.
    ///
    /// A base's row is another file, and no view in this shell writes a file
    /// it does not hold: the note may be open in a buffer with unsaved edits,
    /// and a write behind that buffer's back would be thrown away by its own
    /// next save. So the cell reports the change it wants —
    /// [`BasesEvent::SetProperty`] — and the workspace reads the note, plans
    /// the change over its own bytes through [`write_property`], guards the
    /// buffer and writes it.
    ///
    /// The row is not patched afterwards either. A base is a view over the
    /// whole vault, so the write lands as a vault change and the table is
    /// resolved again from the index.
    fn write_cell(&mut self, path: &str, key: &str, typed: &str, cx: &mut Context<Self>) {
        let absent = self.property_type_of(key);
        self.set_property(path, key, typed, absent, cx);
    }

    /// The same write with the value already built, for a list cell's
    /// pills: a list read back from joined text would split an item that
    /// holds a comma, so the items go as they are, through
    /// [`write_values`] (the workspace's guard and the table's undo step
    /// are the ones a paste takes).
    fn write_cell_value(&mut self, path: &str, key: &str, value: Value, cx: &mut Context<Self>) {
        cx.emit(super::view::BasesEvent::SetProperties {
            rows: vec![(path.to_string(), vec![(key.to_string(), value)])],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_formats::base::Base;
    use scoria_formats::base::View;

    fn view_of(yaml: &str) -> View {
        Base::from_yaml(yaml)
            .expect("the fixture parses")
            .views
            .remove(0)
    }

    fn ids(view: &View) -> Vec<String> {
        view.order.clone().unwrap_or_default()
    }

    fn sorts(view: &View) -> Vec<(String, Option<String>)> {
        view.sort
            .iter()
            .map(|s| (s.property.clone(), s.direction.clone()))
            .collect()
    }

    // ----- the menu ----------------------------------------------------------

    #[test]
    fn the_header_menu_is_the_observed_one_for_each_kind_of_column() {
        let labels = |kind, sort| -> Vec<&'static str> {
            header_menu_rows(kind, sort)
                .iter()
                .map(|r| r.label)
                .collect()
        };
        // `s08` `rightClick`: a frontmatter property, sorted A -> Z.
        assert_eq!(
            labels(HeaderKind::Property, Some(ASC)),
            vec![
                "Hide column",
                "Summarize...",
                "Group by this property",
                SEPARATOR,
                "Sort A → Z",
                "Sort Z → A",
                "Clear sort",
                SEPARATOR,
                SEPARATOR,
                "Edit property...",
                SEPARATOR,
                "Property type",
            ]
        );
        // `s08` `nameHeaderMenu`: `file name` has no Group by and no type.
        assert_eq!(
            labels(HeaderKind::FileName, Some(ASC)),
            vec![
                "Hide column",
                "Summarize...",
                SEPARATOR,
                "Sort A → Z",
                "Sort Z → A",
                "Clear sort",
                SEPARATOR,
                SEPARATOR,
                "Edit property...",
            ]
        );
        // `s24` `formulaHeaderMenu`: unsorted, Edit formula, no type.
        assert_eq!(
            labels(HeaderKind::Formula, None),
            vec![
                "Hide column",
                "Summarize...",
                "Group by this property",
                SEPARATOR,
                "Sort A → Z",
                "Sort Z → A",
                SEPARATOR,
                SEPARATOR,
                "Edit formula...",
            ]
        );
    }

    #[test]
    fn the_sort_rows_check_the_direction_and_clear_sort_warns() {
        let rows = header_menu_rows(HeaderKind::Property, Some(DESC));
        let by = |id: &str| rows.iter().find(|r| r.id == id).unwrap();
        assert!(!by("sort-asc").checked);
        assert!(by("sort-desc").checked);
        assert!(by("clear-sort").warning);
        assert!(by("property-type").submenu);
        assert_eq!(by("hide-column").icon, "eye-off");
        assert_eq!(by("group-by").icon, "group");
        assert_eq!(by("edit-property").icon, "pen-line");
        let unsorted = header_menu_rows(HeaderKind::File, None);
        assert!(unsorted.iter().all(|r| !r.checked && !r.warning));
        assert!(unsorted
            .iter()
            .all(|r| r.id != "clear-sort" && r.id != "property-type"));
        assert_eq!(
            TYPE_ROWS.iter().map(|(l, _, _)| *l).collect::<Vec<_>>(),
            ["Checkbox", "Date", "Date & time", "List", "Number", "Text"]
        );
    }

    // ----- what the menu writes ---------------------------------------------

    #[test]
    fn sort_z_to_a_prepends_rather_than_appends() {
        let mut view = view_of(
            "views:\n  - type: table\n    name: V\n    sort:\n      - property: file.name\n        direction: ASC\n",
        );
        prepend_sort(&mut view, "status", DESC);
        assert_eq!(
            sorts(&view),
            vec![
                ("status".to_string(), Some("DESC".to_string())),
                ("file.name".to_string(), Some("ASC".to_string())),
            ]
        );
    }

    #[test]
    fn sort_a_to_z_prepends_too_and_writes_asc() {
        let mut view = view_of("views:\n  - type: table\n    name: V\n");
        prepend_sort(&mut view, "status", ASC);
        assert_eq!(
            sorts(&view),
            vec![("status".to_string(), Some("ASC".to_string()))]
        );
    }

    #[test]
    fn sorting_the_same_property_twice_leaves_one_entry() {
        let mut view = view_of("views:\n  - type: table\n    name: V\n");
        prepend_sort(&mut view, "status", ASC);
        // The qualified spelling is the same property as the bare one.
        prepend_sort(&mut view, "note.status", DESC);
        assert_eq!(
            sorts(&view),
            vec![("note.status".to_string(), Some("DESC".to_string()))]
        );
    }

    #[test]
    fn clear_sort_drops_this_columns_entries_only() {
        let mut view = view_of(
            "views:\n  - type: table\n    name: V\n    sort:\n      - property: status\n        direction: DESC\n      - property: file.name\n        direction: ASC\n",
        );
        assert!(crate::bases::writes::is_sorted(&view, "note.status"));
        clear_sort(&mut view, "note.status");
        assert!(!crate::bases::writes::is_sorted(&view, "status"));
        assert_eq!(
            sorts(&view),
            vec![("file.name".to_string(), Some("ASC".to_string()))]
        );
    }

    #[test]
    fn hide_column_drops_exactly_one_id_from_order() {
        let mut view = view_of(
            "views:\n  - type: table\n    name: V\n    order:\n      - file.name\n      - status\n      - formula.ppu\n",
        );
        hide_column(&mut view, "note.status", &[]);
        assert_eq!(ids(&view), vec!["file.name", "formula.ppu"]);
    }

    #[test]
    fn hiding_a_column_of_an_implied_order_materializes_the_rest() {
        let mut view = view_of("views:\n  - type: table\n    name: V\n");
        let implied = vec![
            "file.name".to_string(),
            "status".to_string(),
            "density".to_string(),
        ];
        hide_column(&mut view, "status", &implied);
        assert_eq!(ids(&view), vec!["file.name", "density"]);
    }

    #[test]
    fn hiding_the_last_column_writes_an_empty_order() {
        // Observed (2026-11-01, the properties panel's *Hide all*): an
        // explicit `order: []` is the view with no columns, which an absent
        // key -- every implied column -- is not.
        let mut view =
            view_of("views:\n  - type: table\n    name: V\n    order:\n      - status\n");
        hide_column(&mut view, "status", &[]);
        assert_eq!(view.order, Some(Vec::new()));
        let mut implied_view = view_of("views:\n  - type: table\n    name: V\n");
        hide_column(&mut implied_view, "status", &["status".to_string()]);
        assert_eq!(implied_view.order, Some(Vec::new()));
    }

    // ----- what a cell edit writes ------------------------------------------

    fn column(id: &str) -> Column {
        Column {
            id: id.to_string(),
            display: id.to_string(),
            source: scoria_bases::table::source_of(id),
        }
    }

    #[test]
    fn only_a_frontmatter_property_can_be_edited() {
        assert_eq!(editable_key(&column("status")), Some("status"));
        assert_eq!(editable_key(&column("note.status")), Some("status"));
        assert_eq!(editable_key(&column("file.name")), None);
        assert_eq!(editable_key(&column("formula.ppu")), None);
    }

    // ----- what a header drag writes ----------------------------------------

    #[test]
    fn a_resize_writes_an_integer_px_map_keyed_by_the_id_order_carries() {
        let mut view = view_of(
            "views:\n  - type: table\n    name: V\n    order:\n      - file.name\n      - status\n",
        );
        scoria_bases::layout::set_column_size(&mut view, "file.name", 232.4);
        let layout = scoria_bases::TableLayout::of(&view);
        assert_eq!(layout.column_size.get("file.name"), Some(&232.));
        assert_eq!(layout.width_of("file.name"), Some(232.));
        // And the bytes are the observed ones: the key is a mapping of the
        // bare id to an integer, after every documented key of the view.
        let base = Base::from_yaml("views:\n  - type: table\n    name: V\n").expect("parses");
        let mut written = base.clone();
        scoria_bases::layout::set_column_size(&mut written.views[0], "file.name", 232.);
        assert!(
            written
                .to_yaml()
                .contains("columnSize:\n      file.name: 232"),
            "{}",
            written.to_yaml()
        );
    }

    #[test]
    fn a_drag_measures_from_the_columns_own_left_edge_and_floors_at_eighty_eight() {
        assert_eq!(resized_width(344., 576.), 232.);
        assert_eq!(resized_width(344., 400.), MIN_COLUMN_WIDTH);
        assert_eq!(resized_width(344., 0.), MIN_COLUMN_WIDTH);
    }

    #[test]
    fn a_cell_edit_plans_only_the_entry_it_changes() {
        let types = PropertyTypes::default();
        let text = "---\ntitle: Hi   # kept\nstatus: todo\n---\n# Body\n";
        let out =
            write_property(text, "status", "done", &types, PropertyType::Text).expect("one edit");
        assert_eq!(out, "---\ntitle: Hi   # kept\nstatus: done\n---\n# Body\n");
    }

    #[test]
    fn an_unchanged_value_writes_nothing() {
        let types = PropertyTypes::default();
        let text = "---\nstatus: todo\n---\nbody\n";
        assert_eq!(
            write_property(text, "status", "todo", &types, PropertyType::Text),
            None
        );
    }

    #[test]
    fn a_crlf_note_with_a_bom_keeps_both() {
        let types = PropertyTypes::default();
        let text = "\u{feff}---\r\ntitle: Hi\r\nstatus: todo\r\n---\r\nbody\r\n";
        let out =
            write_property(text, "status", "done", &types, PropertyType::Text).expect("one edit");
        assert_eq!(
            out,
            "\u{feff}---\r\ntitle: Hi\r\nstatus: done\r\n---\r\nbody\r\n"
        );
        assert!(out.starts_with('\u{feff}'), "the BOM is still first");
        assert!(!out.contains("\n\n"), "no line ending was rewritten");
    }

    #[test]
    fn a_new_key_goes_after_the_last_entry() {
        let types = PropertyTypes::default();
        let text = "---\ntitle: Hi\n---\nbody\n";
        let out =
            write_property(text, "status", "todo", &types, PropertyType::Text).expect("one edit");
        assert_eq!(out, "---\ntitle: Hi\nstatus: todo\n---\nbody\n");
    }

    #[test]
    fn a_note_with_no_block_gets_one_above_everything() {
        let types = PropertyTypes::default();
        let out = write_property("# Body\n", "status", "todo", &types, PropertyType::Text)
            .expect("a new block");
        assert_eq!(out, "---\nstatus: todo\n---\n# Body\n");
        // And the BOM of a note that has one still comes first.
        let out = write_property(
            "\u{feff}# Body\r\n",
            "status",
            "todo",
            &types,
            PropertyType::Text,
        )
        .expect("a block");
        assert_eq!(out, "\u{feff}---\r\nstatus: todo\r\n---\r\n# Body\r\n");
    }

    #[test]
    fn an_empty_value_never_invents_a_block() {
        let types = PropertyTypes::default();
        assert_eq!(
            write_property("# Body\n", "status", "", &types, PropertyType::Text),
            None
        );
    }

    #[test]
    fn the_keys_own_type_decides_how_the_value_is_written() {
        let mut types = PropertyTypes::default();
        types
            .types
            .insert("count".to_string(), "number".to_string());
        types.types.insert("tags".to_string(), "tags".to_string());
        let text = "---\ncount: 1\ntags: [a]\n---\nbody\n";
        let out =
            write_property(text, "count", "42", &types, PropertyType::Text).expect("one edit");
        assert!(out.contains("count: 42"), "a number is written bare: {out}");
        let out =
            write_property(text, "tags", "a, b", &types, PropertyType::Text).expect("one edit");
        assert!(
            out.contains("tags:\n  - a\n  - b"),
            "a list is a block sequence: {out}"
        );
    }

    #[test]
    fn a_checkbox_commits_true_and_false() {
        let types = PropertyTypes::default();
        let text = "---\ndone: false\n---\nbody\n";
        let out =
            write_property(text, "done", "true", &types, PropertyType::Text).expect("one edit");
        assert_eq!(out, "---\ndone: true\n---\nbody\n");
    }

    // ----- a range's writes ----------------------------------------------------

    /// A paste of outside text writes strings whatever the column's type,
    /// quoted where YAML would read them back as something else (`s05`
    /// `numberColumn`, `checkboxColumn`: `price: "1e3"`, `done: "true"`).
    #[test]
    fn a_paste_writes_strings_into_typed_keys() {
        let text = "---\nstatus: todo\nprice: 1.5\ndone: false\n---\nAlpha body.\n";
        let out = write_values(
            text,
            &[
                ("price".into(), Value::Text("1e3".into())),
                ("done".into(), Value::Text("true".into())),
            ],
        )
        .expect("two edits");
        assert_eq!(
            out,
            "---\nstatus: todo\nprice: \"1e3\"\ndone: \"true\"\n---\nAlpha body.\n"
        );
    }

    /// Delete over a range keeps each key with no value, and adds the ones
    /// a note lacks after its last entry (`s04` `deleteWholeTable`).
    #[test]
    fn delete_empties_keys_and_adds_missing_ones() {
        let text = "---\nstatus: doing\nprice: 2\n---\nBravo body.\n";
        let out = write_values(
            text,
            &[
                ("status".into(), Value::Empty),
                ("price".into(), Value::Empty),
                ("due".into(), Value::Empty),
            ],
        )
        .expect("edits");
        assert_eq!(out, "---\nstatus:\nprice:\ndue:\n---\nBravo body.\n");
    }

    /// A note with no frontmatter gets a block holding every key, empty
    /// ones too (`s04`: `Echo` came out with six empty keys; `s05`
    /// `tsvIntoNoFrontmatter` with the pasted ones).
    #[test]
    fn a_note_without_a_block_gets_one_with_every_key() {
        let out = write_values(
            "Echo has no frontmatter.\n",
            &[
                ("status".into(), Value::Text("fresh".into())),
                ("price".into(), Value::Empty),
            ],
        )
        .expect("a block");
        assert_eq!(
            out,
            "---\nstatus: fresh\nprice:\n---\nEcho has no frontmatter.\n"
        );
        // A copied list and number keep their types.
        let out = write_values(
            "---\nnote: plain\n---\n",
            &[
                (
                    "note".into(),
                    Value::List(vec!["red".into(), "green".into()]),
                ),
                ("price".into(), Value::Number(1.5)),
            ],
        )
        .expect("edits");
        assert_eq!(out, "---\nnote:\n  - red\n  - green\nprice: 1.5\n---\n");
        assert_eq!(write_values("---\nnote: plain\n---\n", &[]), None);
        assert_eq!(
            write_values(
                "---\nnote: plain\n---\n",
                &[("note".into(), Value::Text("plain".into()))]
            ),
            None,
            "an unchanged value writes nothing"
        );
    }

    // ----- a list cell's pills -------------------------------------------------

    /// The note the 2026-11-01 run edited (`s24` `cells.tags`), byte for byte.
    const ANDESITE: &str = "---\ntitle: Andesite\nrating: 3\ndue: 2026-02-28\ndone: false\nkinds:\n  - intermediate\nrelated: \"[[Basalt]]\"\ntags:\n  - rock\nstatus: doing\ndensity: 2.7\ncover: \"[[red.png]]\"\n---\n\n# Andesite\n\nIntermediate.\n";

    fn pills_of(text: &str, key: &str) -> Option<Vec<String>> {
        let props = scoria_cache::note_properties(text);
        pill_items(props.as_ref().and_then(|p| p.get(key)).map(|p| &p.value))
    }

    /// Typing `newtag` after the `rock` pill and pressing Enter wrote exactly
    /// the file the run read back (`s24` `cells.tags.afterEnter.file`).
    #[test]
    fn a_pill_typed_into_the_tags_cell_writes_the_observed_file() {
        let items = pills_of(ANDESITE, "tags").expect("a list");
        assert_eq!(items, vec!["rock".to_string()]);
        let value = add_pill(&items, "newtag").expect("a pill was typed");
        let out = write_values(ANDESITE, &[("tags".into(), value)]).expect("one edit");
        assert_eq!(
            out,
            "---\ntitle: Andesite\nrating: 3\ndue: 2026-02-28\ndone: false\nkinds:\n  - intermediate\nrelated: \"[[Basalt]]\"\ntags:\n  - rock\n  - newtag\nstatus: doing\ndensity: 2.7\ncover: \"[[red.png]]\"\n---\n\n# Andesite\n\nIntermediate.\n"
        );
    }

    /// Everything outside the edited entry keeps its bytes: a comment, a
    /// flow list in another key, odd spacing, CRLF endings and a BOM.
    #[test]
    fn a_list_cell_edit_leaves_the_rest_of_the_frontmatter_bytes_alone() {
        let head = "\u{feff}---\r\ntitle:   Odd  spacing   # kept\r\naliases: [One, \"Two, with comma\"]\r\n";
        let tail = "status: 'quoted'\r\nnested:\r\n  a: 1\r\n---\r\nBody\r\n";
        let text = format!("{head}tags:\r\n  - rock\r\n{tail}");
        let items = pills_of(&text, "tags").expect("a list");
        let value = add_pill(&items, "glass").expect("typed");
        let out = write_values(&text, &[("tags".into(), value)]).expect("one edit");
        assert_eq!(
            out,
            format!("{head}tags:\r\n  - rock\r\n  - glass\r\n{tail}")
        );
        // And a removal touches the same entry only.
        let items = pills_of(&out, "tags").expect("a list");
        let value = remove_pill(&items, 0).expect("the first pill");
        let out = write_values(&out, &[("tags".into(), value)]).expect("one edit");
        assert_eq!(out, format!("{head}tags:\r\n  - glass\r\n{tail}"));
    }

    /// What is typed is one item, comma or not: a pill never re-splits.
    #[test]
    fn a_typed_pill_is_one_item_and_the_others_keep_theirs() {
        let text = "---\nkinds:\n  - \"a, b\"\n  - c\n---\n";
        let items = pills_of(text, "kinds").expect("a list");
        assert_eq!(items, vec!["a, b".to_string(), "c".to_string()]);
        let value = add_pill(&items, "d, e").expect("typed");
        assert_eq!(
            value,
            Value::List(vec!["a, b".into(), "c".into(), "d, e".into()])
        );
        let out = write_values(text, &[("kinds".into(), value)]).expect("one edit");
        // The edited entry is rewritten whole, in the properties writer's
        // form: a comma needs no quotes in a block sequence item.
        assert_eq!(out, "---\nkinds:\n  - a, b\n  - c\n  - d, e\n---\n");
        assert_eq!(
            pills_of(&out, "kinds"),
            Some(vec!["a, b".into(), "c".into(), "d, e".into()]),
            "and it reads back as the same three items"
        );
    }

    #[test]
    fn an_empty_input_adds_nothing() {
        assert_eq!(add_pill(&["rock".into()], ""), None);
        assert_eq!(add_pill(&["rock".into()], "   "), None);
    }

    /// The last pill removed keeps the key with no value, as the
    /// properties block's pills do (`tags:`, not `tags: []`).
    #[test]
    fn removing_the_last_pill_keeps_the_key_empty() {
        let text = "---\ntags:\n  - rock\nstatus: doing\n---\nbody\n";
        let value = remove_pill(&["rock".into()], 0).expect("the pill");
        assert_eq!(value, Value::Empty);
        let out = write_values(text, &[("tags".into(), value)]).expect("one edit");
        assert_eq!(out, "---\ntags:\nstatus: doing\n---\nbody\n");
        assert_eq!(remove_pill(&["rock".into()], 1), None, "no such pill");
    }

    /// A missing key, an empty one and a scalar open as pills; a value the
    /// pills would lose does not.
    #[test]
    fn what_a_list_cell_opens_with() {
        assert_eq!(pills_of("---\nother: 1\n---\n", "tags"), Some(vec![]));
        assert_eq!(pills_of("---\ntags:\n---\n", "tags"), Some(vec![]));
        assert_eq!(pills_of("---\ntags: []\n---\n", "tags"), Some(vec![]));
        assert_eq!(
            pills_of("---\ntags: rock\n---\n", "tags"),
            Some(vec!["rock".to_string()])
        );
        assert_eq!(pill_items(Some(&Value::Other("a: 1".into()))), None);
        // A key the note lacks is added after its last entry.
        let value = add_pill(&[], "rock").expect("typed");
        let out = write_values("---\nother: 1\n---\n", &[("tags".into(), value)]).expect("edit");
        assert_eq!(out, "---\nother: 1\ntags:\n  - rock\n---\n");
    }

    /// Backspace in the empty input: the first press selects the last pill,
    /// the second removes it; with text typed it is a character delete.
    #[test]
    fn backspace_selects_then_removes_a_pill() {
        use crate::properties::PillStep;
        let items = vec!["rock".to_string(), "glass".to_string()];
        assert_eq!(pill_backspace(&items, "", None), PillStep::Select(1));
        assert_eq!(pill_backspace(&items, "", Some(1)), PillStep::Remove(1));
        assert_eq!(pill_backspace(&items, "gl", None), PillStep::Text);
        assert_eq!(pill_backspace(&[], "", None), PillStep::Nothing);
    }

    /// Enter, Tab and Escape in the input, each case the run pressed
    /// (`2026-12-24-bases-cell-escape.json`, `s01-list`, `s01-listMatching`,
    /// `s02`).
    #[test]
    fn what_each_key_does_in_a_list_cell() {
        use PillKey::*;
        use PillMove::*;
        let add = |s: &str| AddAndStay(s.to_string());
        // `new`, which no value holds.
        assert_eq!(pill_key(Enter, "new", None, false), add("new"));
        assert_eq!(pill_key(Tab, "new", None, false), AddAndLeave("new".into()));
        assert_eq!(
            pill_key(Escape, "new", None, false),
            AddAndLeave("new".into()),
            "Escape keeps what was typed"
        );
        // `bl` with `blue` up: Enter and Tab take it, the first Escape only
        // closes the list, and the second writes `bl`.
        assert_eq!(pill_key(Enter, "bl", Some("blue"), true), add("blue"));
        assert_eq!(pill_key(Tab, "bl", Some("blue"), true), add("blue"));
        assert_eq!(pill_key(Escape, "bl", Some("blue"), true), CloseList);
        assert_eq!(
            pill_key(Escape, "bl", None, false),
            AddAndLeave("bl".into())
        );
        // The empty input, its list up: nothing is highlighted.
        assert_eq!(pill_key(Enter, "", None, true), Stay);
        assert_eq!(pill_key(Tab, "", None, true), Leave);
        assert_eq!(pill_key(Escape, "", None, false), Leave);
    }

    /// The run's own notes, `new` typed and one Escape: the bytes read back
    /// (`s01-list` and `s01-listEmpty`, `escape.note`).
    /// The 2026-12-25 probe's `a01` cases, by what was highlighted and
    /// listed when the key came.
    #[test]
    fn what_enter_and_tab_do_in_a_text_cell() {
        use PillKey::{Enter, Escape, Tab};
        let take = |pick: &str| TextMove::Take(pick.to_string());
        // `do` typed: `done` highlighted, taken by either key.
        assert_eq!(text_key(Enter, Some("done"), true), take("done"));
        assert_eq!(text_key(Tab, Some("done"), true), take("done"));
        // An arrow moved the highlight.
        assert_eq!(text_key(Enter, Some("doing"), true), take("doing"));
        // `zz`, or the list closed by Escape: the text.
        assert_eq!(text_key(Enter, None, false), TextMove::Write);
        assert_eq!(text_key(Tab, None, false), TextMove::Write);
        // An empty cell, every value listed and none highlighted.
        assert_eq!(text_key(Enter, None, true), TextMove::Stay);
        assert_eq!(text_key(Tab, None, true), TextMove::Write);
        // Escape is not this table's.
        assert_eq!(text_key(Escape, Some("done"), true), TextMove::Write);
    }

    /// A cell that was only opened writes nothing when it is left, whatever
    /// key or click leaves it: an empty one adds no empty property to the
    /// note (`a01-emptyTab`), and one emptied or retyped writes what it
    /// holds (`a01-clearedEnter`).
    #[test]
    fn a_cell_left_as_it_opened_writes_nothing() {
        assert_eq!(typed_change("", ""), None);
        assert_eq!(typed_change("todo", "todo"), None);
        assert_eq!(typed_change("12", "12"), None);
        assert_eq!(typed_change("todo", ""), Some(""));
        assert_eq!(typed_change("", "todo"), Some("todo"));
        assert_eq!(typed_change("Todo", "todo"), Some("todo"));
        assert_eq!(typed_change("todo", "todo "), Some("todo "));
    }

    /// `2026-12-25-bases-suggestion-types.json`: the notes' bytes after a
    /// value was typed or a suggestion taken, cell by cell.
    #[test]
    fn a_cell_writes_the_type_its_widget_is() {
        use PropertyType::{Checkbox, Number, Text};
        let types = PropertyTypes::default();
        let charlie = "---\nother: x\n---\nCharlie body.\n";
        let write = |text: &str, key: &str, typed: &str, absent| {
            write_property(text, key, typed, &types, absent)
        };
        // `t01-numEmpty-typed`, `t01-numNoFrontmatter-typed`: `num` is a
        // number in the other notes, so the empty cell is a number field.
        assert_eq!(
            write(charlie, "num", "3", Number).as_deref(),
            Some("---\nother: x\nnum: 3\n---\nCharlie body.\n")
        );
        assert_eq!(
            write("Delta has no frontmatter.\n", "num", "3", Number).as_deref(),
            Some("---\nnum: 3\n---\nDelta has no frontmatter.\n")
        );
        // `t01-quotedEmpty-downEnter` and `-click`: the suggestion `3` of a
        // property whose values are text is text.
        assert_eq!(
            write(charlie, "quoted", "3", Text).as_deref(),
            Some("---\nother: x\nquoted: \"3\"\n---\nCharlie body.\n")
        );
        // `t01-whenEmpty-downEnter`: a date and time is written bare.
        assert_eq!(
            write(charlie, "when", "2026-01-02T08:00:00", Text).as_deref(),
            Some("---\nother: x\nwhen: 2026-01-02T08:00:00\n---\nCharlie body.\n")
        );
        // `t01-mixOverText-typed`: a cell holding text is a text field,
        // whatever the property's other values are.
        assert_eq!(
            write("---\nmix: abc\n---\nAlpha body.\n", "mix", "3", Number).as_deref(),
            Some("---\nmix: \"3\"\n---\nAlpha body.\n")
        );
        // `t01-numOverNumber-typed`, and a cell holding a number under a
        // property whose other values are text (`mix`'s `3`).
        assert_eq!(
            write(
                "---\nnum: 7\nmix: 3\n---\nBravo body.\n",
                "num",
                "3",
                Number
            )
            .as_deref(),
            Some("---\nnum: 3\nmix: 3\n---\nBravo body.\n")
        );
        assert_eq!(
            write("---\nnum: 7\nmix: 3\n---\nBravo body.\n", "mix", "4", Text).as_deref(),
            Some("---\nnum: 7\nmix: 4\n---\nBravo body.\n")
        );
        // A checkbox ticked in a note that does not hold the key.
        assert_eq!(
            write(charlie, "flag", "true", Checkbox).as_deref(),
            Some("---\nother: x\nflag: true\n---\nCharlie body.\n")
        );
        // An empty `num:` is no value: the property's type again.
        assert_eq!(
            write("---\nnum:\n---\nbody\n", "num", "3", Number).as_deref(),
            Some("---\nnum: 3\n---\nbody\n")
        );
        // What the cell already holds writes nothing.
        assert_eq!(write("---\nnum: 3\n---\nbody\n", "num", "3", Number), None);

        // `t02`: `kind` is text by `types.json`. A text cell writes text
        // whatever was typed, and a number it holds stays a number.
        let mut named = PropertyTypes::default();
        named.types.insert("kind".to_string(), "text".to_string());
        let write = |text: &str, typed: &str| write_property(text, "kind", typed, &named, Number);
        assert_eq!(
            write(charlie, "5").as_deref(),
            Some("---\nother: x\nkind: \"5\"\n---\nCharlie body.\n")
        );
        assert_eq!(
            write(charlie, "true").as_deref(),
            Some("---\nother: x\nkind: \"true\"\n---\nCharlie body.\n")
        );
        assert_eq!(
            write(charlie, "2026-12-25").as_deref(),
            Some("---\nother: x\nkind: 2026-12-25\n---\nCharlie body.\n")
        );
        assert_eq!(
            write("---\nkind: 3\n---\nAlpha body.\n", "4").as_deref(),
            Some("---\nkind: 4\n---\nAlpha body.\n")
        );
    }

    /// What a number cell makes of odd digits, in a cell holding a number,
    /// in an empty cell of a number column and in a note with no
    /// properties: the same number written the plain way, or the text as
    /// typed, quoted wherever YAML would read it as another value. Never a
    /// different number.
    #[test]
    fn a_number_cell_never_writes_another_number_than_the_one_typed() {
        let types = PropertyTypes::default();
        for (typed, written) in [
            ("007", "7"),
            ("1e3", "1000"),
            ("-0", "0"),
            (".5", "0.5"),
            ("+5", "5"),
            (" 3 ", "3"),
            ("-12", "-12"),
            ("9007199254740992", "9007199254740992"),
            // Not numbers: kept as typed.
            ("1,5", "1,5"),
            ("1_000", "1_000"),
            ("NaN", "\"NaN\""),
            ("inf", "\"inf\""),
            ("1e400", "\"1e400\""),
            // YAML's own numbers that the field's are not.
            ("0x10", "\"0x10\""),
            ("0o17", "\"0o17\""),
            (".inf", "\".inf\""),
            (".nan", "\".nan\""),
            // More digits than a float holds.
            ("12345678901234567890", "\"12345678901234567890\""),
            ("9007199254740993", "\"9007199254740993\""),
            ("-9007199254740993", "\"-9007199254740993\""),
        ] {
            for (text, absent) in [
                ("---\nk: 1\n---\nb\n", PropertyType::Text),
                ("---\nk:\n---\nb\n", PropertyType::Number),
                ("---\nk: abc\n---\nb\n", PropertyType::Number),
            ] {
                let out = write_property(text, "k", typed, &types, absent).expect("a write");
                // The cell holding text is a text field: digits are text.
                if text.contains("abc") {
                    let back = scoria_cache::note_properties(&out).expect("a block");
                    assert_eq!(
                        back.get("k").map(|p| &p.value),
                        Some(&Value::Text(typed.to_string())),
                        "{typed:?} in a text cell: {out:?}"
                    );
                    continue;
                }
                assert_eq!(out, format!("---\nk: {written}\n---\nb\n"), "{typed:?}");
            }
            let out = write_property("b\n", "k", typed, &types, PropertyType::Number);
            assert_eq!(
                out.as_deref(),
                Some(format!("---\nk: {written}\n---\nb\n").as_str()),
                "{typed:?} in a note with no properties"
            );
        }
    }

    /// `t00` and `t02-cells`: the widget each cell was drawn with.
    #[test]
    fn a_cell_is_edited_as_what_its_own_value_is() {
        use scoria_bases::rule::PropertyKind as Kind;
        let types = PropertyTypes::default();
        let (text, number, checked) = (
            Value::Text("abc".to_string()),
            Value::Number(3.),
            Value::Checkbox(true),
        );
        let kind = |held: Option<&Value>, column| cell_kind("mix", held, &types, column);
        // `mix`: `abc` a text field, `3` a number input, `true` a checkbox,
        // whichever of them the column's kind was read from.
        for column in [Kind::Text, Kind::Number, Kind::Checkbox] {
            assert_eq!(kind(Some(&text), column), Kind::Text);
            assert_eq!(kind(Some(&number), column), Kind::Number);
            assert_eq!(kind(Some(&checked), column), Kind::Checkbox);
            // A note without the key, or with it empty, has the column's.
            assert_eq!(kind(None, column), column);
            assert_eq!(kind(Some(&Value::Empty), column), column);
        }
        // A date column's text is a date still, and a list stays a list.
        assert_eq!(kind(Some(&text), Kind::Date), Kind::Date);
        assert_eq!(kind(Some(&number), Kind::List), Kind::List);
        // `kind`, text by `types.json`: `3` a number input, `true` a
        // checkbox, `abc` and the empty cell text fields.
        let mut named = PropertyTypes::default();
        named.types.insert("kind".to_string(), "text".to_string());
        let kind = |held: Option<&Value>| cell_kind("kind", held, &named, Kind::Text);
        assert_eq!(kind(Some(&number)), Kind::Number);
        assert_eq!(kind(Some(&checked)), Kind::Checkbox);
        assert_eq!(kind(Some(&text)), Kind::Text);
        assert_eq!(kind(None), Kind::Text);
        // Only a number or a checkbox field has no suggestions.
        assert!(has_suggestions(Kind::Text));
        assert!(!has_suggestions(Kind::Number));
        assert!(!has_suggestions(Kind::Checkbox));
    }

    /// What each probed cell listed, the highlighted row first.
    #[test]
    fn a_text_cells_own_value_leads_its_suggestions() {
        let status: Vec<String> = ["doing", "done", "todo"].map(String::from).to_vec();
        assert_eq!(text_suggestions(&status, "todo"), ["todo"]);
        assert_eq!(text_suggestions(&status, "do"), ["done", "doing", "todo"]);
        assert_eq!(text_suggestions(&status, "DO"), ["done", "doing", "todo"]);
        assert_eq!(text_suggestions(&status, "doing"), ["doing"]);
        assert!(text_suggestions(&status, "zz").is_empty());
        // An empty cell lists every value.
        assert_eq!(text_suggestions(&status, ""), ["doing", "done", "todo"]);
        // `al` over `al`, `alpha`, `alps`: Enter on the untouched cell, or
        // with `al` typed over `alpha`, wrote `al`.
        let stage: Vec<String> = ["al", "alpha", "alps"].map(String::from).to_vec();
        assert_eq!(text_suggestions(&stage, "al")[0], "al");
        assert_eq!(text_suggestions(&stage, "al").len(), 3);
        assert_eq!(text_suggestions(&stage, "AL")[0], "al");
        // Two notes spelling one value two ways: each cell leads with its
        // own spelling, whichever the property lists first, so Enter on
        // an untouched cell writes nothing; a spelling neither has takes
        // the first that differs by case alone.
        for values in [["todo", "Todo", "tod"], ["Todo", "todo", "tod"]] {
            let values: Vec<String> = values.map(String::from).to_vec();
            assert_eq!(text_suggestions(&values, "Todo")[0], "Todo");
            assert_eq!(text_suggestions(&values, "todo")[0], "todo");
            assert_eq!(text_suggestions(&values, "tod")[0], "tod");
            assert_eq!(text_suggestions(&values, "TODO")[0], values[0]);
            assert_eq!(text_suggestions(&values, "Todo").len(), 2);
        }
        // Case folded past ASCII, and a value that keeps a space at its end.
        let accents: Vec<String> = ["ärger", "Ärger", " x ", "x"].map(String::from).to_vec();
        assert_eq!(text_suggestions(&accents, "Ärger")[0], "Ärger");
        assert_eq!(text_suggestions(&accents, "ärger")[0], "ärger");
        assert_eq!(text_suggestions(&accents, " x ")[0], " x ");
        assert_eq!(text_suggestions(&accents, "x")[0], "x");
        // The value itself is listed even past the list's length.
        let many: Vec<String> = (0..MAX_SUGGESTIONS + 5)
            .map(|i| format!("a{i:02}x"))
            .chain(["x".to_string()])
            .collect();
        let listed = text_suggestions(&many, "x");
        assert_eq!(listed[0], "x");
        assert_eq!(listed.len(), MAX_SUGGESTIONS);
    }

    #[test]
    fn escape_in_a_list_cell_writes_the_observed_notes() {
        for (before, after) in [
            (
                "---\nstatus: todo\nprice: 1.5\nitems:\n  - red\n  - green\n---\nAlpha body.\n",
                "---\nstatus: todo\nprice: 1.5\nitems:\n  - red\n  - green\n  - new\n---\nAlpha body.\n",
            ),
            (
                "---\nstatus: done\nprice: 30\nitems: []\n---\nCharlie body.\n",
                "---\nstatus: done\nprice: 30\nitems:\n  - new\n---\nCharlie body.\n",
            ),
        ] {
            let items = pills_of(before, "items").expect("a list");
            let PillMove::AddAndLeave(item) = pill_key(PillKey::Escape, "new", None, false) else {
                panic!("Escape writes the item");
            };
            let value = add_pill(&items, &item).expect("an item");
            let out = write_values(before, &[("items".into(), value)]).expect("one edit");
            assert_eq!(out, after);
        }
    }

    /// `do` over the run's three statuses lists them as it did, and a list
    /// of items in the order they come when nothing is typed.
    #[test]
    fn the_best_match_leads_a_list_cells_suggestions() {
        let values: Vec<String> = ["doing", "done", "todo"].map(String::from).into();
        assert_eq!(
            pill_suggestions(&values, "do", &[]),
            ["done", "doing", "todo"]
        );
        assert_eq!(
            pill_suggestions(&values, "", &["done".into()]),
            ["doing", "todo"]
        );
        assert!(pill_suggestions(&values, "new", &[]).is_empty());
        // A value typed in full leads, so Enter never swaps it for a longer
        // one.
        let values: Vec<String> = ["redder", "red"].map(String::from).into();
        assert_eq!(pill_suggestions(&values, "red", &[]), ["red", "redder"]);
    }

    /// The list leaves out the cell's own pills (`s24`: `rock` not listed).
    #[test]
    fn the_suggestions_leave_out_the_pills_the_cell_has() {
        let values: Vec<String> = ["glass", "rock", "trip", "volcanic"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let shown = crate::bases::toolbar_filter::value_suggestions(&values, "", &["rock".into()]);
        assert_eq!(shown, vec!["glass", "trip", "volcanic"]);
        let shown =
            crate::bases::toolbar_filter::value_suggestions(&values, "newtag", &["rock".into()]);
        assert!(shown.is_empty());
    }
}
