//! A view's **layout keys**: the per-layout settings that live beside
//! `type` and `name` in the view's own map.
//!
//! The published documentation calls these unpublished, so every key, widget,
//! range and default here is observed — read two ways that agreed, off each
//! registration's `options()` table (`plugin.getRegistrations()`) and off the
//! file after driving the real "Configure view" page. The table is in
//! [[Specification#Observed Bases write behavior, Obsidian 1.14.5 (installer build 1.13.7)]]:
//!
//! | Layout | Key | Control | Values / range | Default |
//! | --- | --- | --- | --- | --- |
//! | `table` | `rowHeight` | dropdown | `""` Short, `medium`, `tall`, `extra` | `""` (absent) |
//! | `table` | `columnSize` | a header drag | property id to integer px | absent |
//! | `cards` | `cardSize` | slider | 50 to 800 step 10 | 200 |
//! | `cards`, `kanban` | `image` | property picker | a qualified property id | absent |
//! | `cards`, `kanban` | `imageFit` | dropdown | `""` Cover, `contain` | `""` (absent) |
//! | `cards` | `imageAspectRatio` | slider | 0.25 to 2.5 step 0.05 | 1 |
//! | `kanban` | `columnWidth` | slider | 200 to 500 step 10 | 280 |
//! | `kanban` | `imageAspectRatio` | slider | 0.25 to 2.5 step 0.05 | 0.5 |
//! | `list` | `markers` | dropdown | `bullet`, `number`, `none` | `bullet` |
//! | `list` | `separator` | text | any string | `", "` |
//! | `list` | `indentProperties` | toggle | `true`, `false` | `false` (absent) |
//!
//! Two rules decide how this module behaves, and both are observed:
//!
//! - **A layout change keeps the old layout's keys.** Picking Kanban for a
//!   list view rewrote `type` and left `markers: number` and
//!   `separator: "; "` in place, so [`set_kind`] touches nothing but `kind`
//!   and reading a layout ignores every key that is not its own.
//! - **A layout key is a preserved key.** `View::preserved` is written last,
//!   in file order, which is why a layout key the UI wrote lands after a
//!   plugin's unknown key; inserting into that map is therefore all a setter
//!   has to do to match Obsidian's byte order.
//!
//! The reader never clamps and never rejects: a hand-written `cardSize: 4000`
//! is what the file says, and Obsidian's own slider is the only thing that
//! bounds one. The setters clamp to the slider's range, because that is the
//! control whose writes were observed.
//!
//! The list layout's "Indent properties" toggle writes
//! [`INDENT_PROPERTIES_KEY`], `indentProperties`, as a boolean: `true` when
//! turned on and `false` when turned off, the key kept rather than dropped
//! (probe of 2026-11-04, `tools/obsidian-probe/bases-leftovers.mjs` `s02`).

use indexmap::IndexMap;
use scoria_formats::base::{written_id, Base, PropertyConfig, View};
use serde_yaml::{Mapping, Value};

use crate::table::qualified_id;

/// The four layouts Obsidian registers, in the order the Configure view
/// page's Layout combobox offers them: the name, the label and the
/// `lucide-*` icon of each.
pub const LAYOUTS: &[(&str, &str, &str)] = &[
    ("table", "Table", "table"),
    ("cards", "Cards", "layout-grid"),
    ("list", "List", "list"),
    ("kanban", "Kanban", "kanban-square"),
];

/// The key the list layout's "Indent properties" toggle writes.
pub const INDENT_PROPERTIES_KEY: &str = "indentProperties";

/// Obsidian's label for a layout, when it is one of the four registered.
pub fn kind_label(kind: &str) -> Option<&'static str> {
    LAYOUTS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map(|(_, l, _)| *l)
}

/// The `lucide-*` icon of a layout, without the `lucide-` prefix, as
/// [`crate::layout::LAYOUTS`] records it.
pub fn kind_icon(kind: &str) -> Option<&'static str> {
    LAYOUTS.iter().find(|(k, ..)| *k == kind).map(|(.., i)| *i)
}

// ---------------------------------------------------------------------------
// The layouts
// ---------------------------------------------------------------------------

/// A view's layout and the keys that layout reads.
///
/// `Unknown` is a `type` outside the four registered ones. The file still
/// parses and the type is kept; Obsidian draws "Unknown view type: x" and no
/// rows, which is [`scoria_bases::Table::unknown_kind`](crate::Table).
#[derive(Debug, Clone, PartialEq)]
pub enum Layout {
    Table(TableLayout),
    Cards(CardsLayout),
    List(ListLayout),
    Kanban(KanbanLayout),
    Unknown(String),
}

impl Default for Layout {
    fn default() -> Layout {
        Layout::Table(TableLayout::default())
    }
}

impl Layout {
    /// Reads `view`'s layout off its `type` and its own keys.
    pub fn of(view: &View) -> Layout {
        match view.kind.as_str() {
            "table" => Layout::Table(TableLayout::of(view)),
            "cards" => Layout::Cards(CardsLayout::of(view)),
            "list" => Layout::List(ListLayout::of(view)),
            "kanban" => Layout::Kanban(KanbanLayout::of(view)),
            other => Layout::Unknown(other.to_string()),
        }
    }

    /// The `type` this layout was read from.
    pub fn kind(&self) -> &str {
        match self {
            Layout::Table(_) => "table",
            Layout::Cards(_) => "cards",
            Layout::List(_) => "list",
            Layout::Kanban(_) => "kanban",
            Layout::Unknown(k) => k,
        }
    }

    /// Whether this is one of the four layouts Obsidian registers.
    pub fn is_known(&self) -> bool {
        !matches!(self, Layout::Unknown(_))
    }
}

/// How a cell's image is fitted into its box: `""` Cover (the default, and
/// the key is then absent) or `contain`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
}

impl ImageFit {
    /// The string the key carries. Cover is `""`, which is also what an
    /// absent key means.
    pub fn key(self) -> &'static str {
        match self {
            ImageFit::Cover => "",
            ImageFit::Contain => "contain",
        }
    }

    fn of(s: Option<&str>) -> ImageFit {
        match s {
            Some("contain") => ImageFit::Contain,
            _ => ImageFit::Cover,
        }
    }
}

/// `rowHeight`: `""` Short (the default, and the key is then absent),
/// `medium`, `tall` or `extra` (Extra tall).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RowHeight {
    #[default]
    Short,
    Medium,
    Tall,
    Extra,
}

impl RowHeight {
    /// The string the key carries; Short is `""`.
    pub fn key(self) -> &'static str {
        match self {
            RowHeight::Short => "",
            RowHeight::Medium => "medium",
            RowHeight::Tall => "tall",
            RowHeight::Extra => "extra",
        }
    }

    /// The label the Row height dropdown shows.
    pub fn label(self) -> &'static str {
        match self {
            RowHeight::Short => "Short",
            RowHeight::Medium => "Medium",
            RowHeight::Tall => "Tall",
            RowHeight::Extra => "Extra tall",
        }
    }

    /// Every step, in the order the dropdown offers them.
    pub fn all() -> [RowHeight; 4] {
        [
            RowHeight::Short,
            RowHeight::Medium,
            RowHeight::Tall,
            RowHeight::Extra,
        ]
    }

    /// How many times a Short row's height this step is.
    ///
    /// **Unprobed**: `getRowBaseHeight()` and `getRowHeightMult()` are the
    /// functions that answer it and both are Obsidian's own source, which the
    /// run did not read. One step per name is the plain reading.
    pub fn mult(self) -> f32 {
        match self {
            RowHeight::Short => 1.,
            RowHeight::Medium => 2.,
            RowHeight::Tall => 3.,
            RowHeight::Extra => 4.,
        }
    }

    fn of(s: Option<&str>) -> RowHeight {
        match s {
            Some("medium") => RowHeight::Medium,
            Some("tall") => RowHeight::Tall,
            Some("extra") => RowHeight::Extra,
            _ => RowHeight::Short,
        }
    }
}

/// `markers`: the bullet a list layout's row carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Markers {
    #[default]
    Bullet,
    Number,
    None,
}

impl Markers {
    /// The string the key carries. Unlike the other dropdowns there is no
    /// empty value: the default `bullet` is spelled out.
    pub fn key(self) -> &'static str {
        match self {
            Markers::Bullet => "bullet",
            Markers::Number => "number",
            Markers::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Markers::Bullet => "Bullet",
            Markers::Number => "Number",
            Markers::None => "None",
        }
    }

    pub fn all() -> [Markers; 3] {
        [Markers::Bullet, Markers::Number, Markers::None]
    }

    fn of(s: Option<&str>) -> Markers {
        match s {
            Some("number") => Markers::Number,
            Some("none") => Markers::None,
            _ => Markers::Bullet,
        }
    }
}

/// The `table` layout: `rowHeight` and `columnSize`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableLayout {
    pub row_height: RowHeight,
    /// `columnSize`: a property id to its width in px, as a header drag
    /// writes it (`columnSize:` / `  file.name: 232`). The ids are the ones
    /// `order` carries in memory, which is the qualified one; the map is kept
    /// exactly as the file has it, and [`TableLayout::width_of`] answers for
    /// either spelling.
    pub column_size: IndexMap<String, f64>,
}

impl TableLayout {
    pub fn of(view: &View) -> TableLayout {
        TableLayout {
            row_height: RowHeight::of(str_key(view, "rowHeight")),
            column_size: number_map(view, "columnSize"),
        }
    }

    /// The width `columnSize` gives `id`, when it names one above zero.
    ///
    /// `order` may say `status` while `columnSize` says `note.status`: the
    /// writer strips the namespace from `order` and a header drag writes
    /// the qualified id (observed 2026-10-30, see [`qualify`]). So the id is
    /// looked up qualified first and as written second, which also keeps a
    /// bare key a hand or an older Scoria wrote.
    pub fn width_of(&self, id: &str) -> Option<f32> {
        self.column_size
            .get(&qualify(id))
            .or_else(|| self.column_size.get(id))
            .or_else(|| self.column_size.get(written_id(id)))
            .copied()
            .filter(|w| *w > 0.)
            .map(|w| w as f32)
    }
}

/// The `cards` layout.
#[derive(Debug, Clone, PartialEq)]
pub struct CardsLayout {
    /// `cardSize`, 50 to 800 step 10, default 200.
    pub card_size: f64,
    /// `image`: the property whose value is the card's image, written
    /// qualified (`note.cover`, `formula.art`). Absent by default.
    pub image: Option<String>,
    pub image_fit: ImageFit,
    /// `imageAspectRatio`, 0.25 to 2.5 step 0.05, default 1.
    pub image_aspect_ratio: f64,
}

impl Default for CardsLayout {
    fn default() -> CardsLayout {
        CardsLayout {
            card_size: CARD_SIZE_DEFAULT,
            image: None,
            image_fit: ImageFit::default(),
            image_aspect_ratio: CARDS_ASPECT_DEFAULT,
        }
    }
}

impl CardsLayout {
    pub fn of(view: &View) -> CardsLayout {
        CardsLayout {
            card_size: number_key(view, "cardSize").unwrap_or(CARD_SIZE_DEFAULT),
            image: image_key(view),
            image_fit: ImageFit::of(str_key(view, "imageFit")),
            image_aspect_ratio: number_key(view, "imageAspectRatio")
                .unwrap_or(CARDS_ASPECT_DEFAULT),
        }
    }
}

/// The `list` layout.
#[derive(Debug, Clone, PartialEq)]
pub struct ListLayout {
    pub markers: Markers,
    /// `separator`: what joins a row's property values, default `", "`.
    pub separator: String,
    /// The "Indent properties" toggle, [`INDENT_PROPERTIES_KEY`].
    pub indent_properties: bool,
}

impl Default for ListLayout {
    fn default() -> ListLayout {
        ListLayout {
            markers: Markers::default(),
            separator: SEPARATOR_DEFAULT.to_string(),
            indent_properties: false,
        }
    }
}

impl ListLayout {
    pub fn of(view: &View) -> ListLayout {
        ListLayout {
            markers: Markers::of(str_key(view, "markers")),
            // A `separator: ""` is a separator: only an absent key — or one
            // whose value is not a string — falls back to the default.
            separator: str_key(view, "separator")
                .map(str::to_string)
                .unwrap_or_else(|| SEPARATOR_DEFAULT.to_string()),
            indent_properties: view
                .preserved
                .get(INDENT_PROPERTIES_KEY)
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// The `kanban` layout: one column per `groupBy` value.
#[derive(Debug, Clone, PartialEq)]
pub struct KanbanLayout {
    /// `columnWidth`, 200 to 500 step 10, default 280.
    pub column_width: f64,
    pub image: Option<String>,
    pub image_fit: ImageFit,
    /// `imageAspectRatio`, 0.25 to 2.5 step 0.05, default **0.5** — the one
    /// key whose default differs from the cards layout's.
    pub image_aspect_ratio: f64,
}

impl Default for KanbanLayout {
    fn default() -> KanbanLayout {
        KanbanLayout {
            column_width: COLUMN_WIDTH_DEFAULT,
            image: None,
            image_fit: ImageFit::default(),
            image_aspect_ratio: KANBAN_ASPECT_DEFAULT,
        }
    }
}

impl KanbanLayout {
    pub fn of(view: &View) -> KanbanLayout {
        KanbanLayout {
            column_width: number_key(view, "columnWidth").unwrap_or(COLUMN_WIDTH_DEFAULT),
            image: image_key(view),
            image_fit: ImageFit::of(str_key(view, "imageFit")),
            image_aspect_ratio: number_key(view, "imageAspectRatio")
                .unwrap_or(KANBAN_ASPECT_DEFAULT),
        }
    }
}

// ---------------------------------------------------------------------------
// The sliders' own ranges
// ---------------------------------------------------------------------------

pub const CARD_SIZE_RANGE: (f64, f64, f64) = (50., 800., 10.);
pub const CARD_SIZE_DEFAULT: f64 = 200.;
pub const ASPECT_RANGE: (f64, f64, f64) = (0.25, 2.5, 0.05);
pub const CARDS_ASPECT_DEFAULT: f64 = 1.;
pub const KANBAN_ASPECT_DEFAULT: f64 = 0.5;
pub const COLUMN_WIDTH_RANGE: (f64, f64, f64) = (200., 500., 10.);
pub const COLUMN_WIDTH_DEFAULT: f64 = 280.;
pub const SEPARATOR_DEFAULT: &str = ", ";

/// Snaps `v` to a slider's `(min, max, step)`, which is what the control
/// writes: `cardSize: 630` and `imageAspectRatio: 2` are both on their step.
pub fn snap(v: f64, (min, max, step): (f64, f64, f64)) -> f64 {
    let clamped = v.clamp(min, max);
    let steps = ((clamped - min) / step).round();
    let snapped = min + steps * step;
    // 0.25 + 35 * 0.05 is 2.0000000000000004 in binary floating point, and
    // the key is written from this number, so the step's own precision is
    // what comes back.
    let places = if step.fract() == 0. { 0 } else { 2 };
    let scale = 10f64.powi(places);
    (snapped * scale).round() / scale
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Changes a view's layout, which rewrites `type` and **keeps every key the
/// old layout wrote** — observed: a list view with `markers: number` and
/// `separator: "; "` became `type: kanban` with both keys still there.
pub fn set_kind(view: &mut View, kind: &str) {
    view.kind = kind.to_string();
}

/// `rowHeight`. Short is the default and its key is absent, so picking Short
/// removes the key rather than writing `rowHeight: ""`. **Unprobed**: the run
/// never drove the dropdown back to Short.
pub fn set_row_height(view: &mut View, h: RowHeight) {
    match h {
        RowHeight::Short => drop_key(view, "rowHeight"),
        other => set_str(view, "rowHeight", other.key()),
    }
}

/// `columnSize.<id>`, as a header drag writes it: an integer number of px
/// under the **qualified** id — a drag on the column `order` names `status`
/// wrote `note.status: 239`, and updated the fixture's `note.status: 150` in
/// place (Obsidian 1.14.5, 2026-10-30). The map keeps its own key order, and
/// a new id is appended.
pub fn set_column_size(view: &mut View, id: &str, width: f64) {
    let width = width.round().max(1.);
    let mut map = match view.preserved.get("columnSize").and_then(Value::as_mapping) {
        Some(m) => m.clone(),
        None => Mapping::new(),
    };
    map.insert(Value::from(qualify(id)), number(width));
    view.preserved
        .insert("columnSize".to_string(), Value::Mapping(map));
}

/// Drops one id from `columnSize`, and the key with it when it was the last
/// one — an empty mapping is not a shape the UI ever wrote.
pub fn clear_column_size(view: &mut View, id: &str) {
    let Some(map) = view.preserved.get("columnSize").and_then(Value::as_mapping) else {
        return;
    };
    let mut map = map.clone();
    map.remove(Value::from(qualify(id)));
    map.remove(Value::from(id.to_string()));
    map.remove(Value::from(written_id(id).to_string()));
    if map.is_empty() {
        drop_key(view, "columnSize");
    } else {
        view.preserved
            .insert("columnSize".to_string(), Value::Mapping(map));
    }
}

/// `cardSize`, snapped to the slider's 50-to-800 step 10.
pub fn set_card_size(view: &mut View, size: f64) {
    set_number(view, "cardSize", snap(size, CARD_SIZE_RANGE));
}

/// `columnWidth`, snapped to the slider's 200-to-500 step 10.
pub fn set_column_width(view: &mut View, width: f64) {
    set_number(view, "columnWidth", snap(width, COLUMN_WIDTH_RANGE));
}

/// `imageAspectRatio`, snapped to the slider's 0.25-to-2.5 step 0.05. An
/// integral ratio is written bare (`imageAspectRatio: 2` for 2.00).
pub fn set_image_aspect_ratio(view: &mut View, ratio: f64) {
    set_number(view, "imageAspectRatio", snap(ratio, ASPECT_RANGE));
}

/// `image`: the property picker writes a **qualified** id, so a bare one is
/// qualified here the way the picker's own rows are. `None` drops the key,
/// which is its default state.
pub fn set_image(view: &mut View, property: Option<&str>) {
    match property {
        None => drop_key(view, "image"),
        Some(id) => set_str(view, "image", &qualify(id)),
    }
}

/// `imageFit`. Cover is the default and its key is absent.
pub fn set_image_fit(view: &mut View, fit: ImageFit) {
    match fit {
        ImageFit::Cover => drop_key(view, "imageFit"),
        ImageFit::Contain => set_str(view, "imageFit", fit.key()),
    }
}

/// `markers`. Every value is written, the default `bullet` included: unlike
/// the other dropdowns it has no empty value to fall back to.
pub fn set_markers(view: &mut View, markers: Markers) {
    set_str(view, "markers", markers.key());
}

/// `separator`, any string the text field holds.
pub fn set_separator(view: &mut View, separator: &str) {
    set_str(view, "separator", separator);
}

/// "Indent properties": `indentProperties`, written either way. Observed:
/// turning the toggle off writes `false` rather than removing the key.
pub fn set_indent_properties(view: &mut View, on: bool) {
    view.preserved
        .insert(INDENT_PROPERTIES_KEY.to_string(), Value::Bool(on));
}

/// `limit`, which the results panel writes as a bare number; `None` drops it,
/// which is what *Show all* does.
pub fn set_limit(view: &mut View, limit: Option<u64>) {
    view.limit = limit;
}

// ---------------------------------------------------------------------------
// The base's own edits: views, display names, formulas, group order
// ---------------------------------------------------------------------------
//
// What the view switcher, the properties panel and the group panel write
// above the layout keys. Each is observed where its note says so, and the
// rest is the plain reading of the file Obsidian writes
// (`tools/obsidian-probe/results/2026-11-01-bases-ui.json`, 1.14.5).

/// Whether two property ids name the same property: `status` and
/// `note.status` do, case-insensitively, which is how the vault compares
/// every other name.
pub fn same_property(a: &str, b: &str) -> bool {
    qualified_id(a).eq_ignore_ascii_case(&qualified_id(b))
}

/// The view's `name`. Obsidian refuses a file whose view has an empty name,
/// so an empty or blank one is ignored here rather than written. **Unprobed**:
/// what the rename field does with a blank entry.
pub fn rename_view(view: &mut View, name: &str) {
    if !name.trim().is_empty() {
        view.name = name.to_string();
    }
}

/// *Duplicate view*: a clone of the `ix`th view inserted right after it,
/// under the same name — Obsidian allows duplicate names, it calls every
/// added view `View`. Answers the clone's index, or `None` for an `ix` the
/// base has no view at.
pub fn duplicate_view(base: &mut Base, ix: usize) -> Option<usize> {
    let copy = base.views.get(ix)?.clone();
    base.views.insert(ix + 1, copy);
    Some(ix + 1)
}

/// *Delete view*. Deleting the last view leaves a base with none, which
/// [`crate::table::build`] shows as the default table view and Obsidian
/// writes back as one; **unprobed** whether its own menu refuses the last.
pub fn delete_view(base: &mut Base, ix: usize) {
    if ix < base.views.len() {
        base.views.remove(ix);
    }
}

/// Makes the `ix`th view the one the base opens on, which is the first in
/// `views`: the view is moved to index 0 and the rest keep their order.
pub fn make_default_view(base: &mut Base, ix: usize) {
    if ix < base.views.len() && ix != 0 {
        let view = base.views.remove(ix);
        base.views.insert(0, view);
    }
}

/// `properties.<id>.displayName`, which the property page writes
/// (s04-properties-panel). The lookup key is the **qualified** id — see
/// [`crate::table::column`] — but the fixture carried both `status:` and
/// `note.rating:` spellings, so an existing entry for the same property is
/// updated under whichever spelling it has, and a new one is inserted under
/// the qualified id. `None` or an empty name clears it, and a config left
/// with nothing in it is dropped.
pub fn set_display_name(base: &mut Base, id: &str, name: Option<&str>) {
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    let existing = base
        .properties
        .keys()
        .find(|k| same_property(k, id))
        .cloned();
    match (existing, name) {
        (Some(key), Some(name)) => {
            base.properties[&key].display_name = Some(name.to_string());
        }
        (Some(key), None) => {
            let cfg = &mut base.properties[&key];
            cfg.display_name = None;
            if cfg.is_dropped() {
                base.properties.shift_remove(&key);
            }
        }
        (None, Some(name)) => {
            base.properties.insert(
                qualified_id(id),
                PropertyConfig {
                    display_name: Some(name.to_string()),
                    ..PropertyConfig::default()
                },
            );
        }
        (None, None) => {}
    }
}

/// Shows one more column: appends `id` to the view's `order`.
///
/// `shown` is the columns the view resolves to now, which is what a view
/// with no `order` needs: it shows the columns its rows imply, so naming one
/// more has to name those too, or the view would collapse to the one column.
/// The implied ids are materialized first and `id` goes after them.
/// **Unprobed** on a view with no `order`; observed on one with: *Add
/// formula* appended `formula.Untitled` to the end of `order`.
pub fn add_column(view: &mut View, shown: &[String], id: &str) {
    let order = view.order.get_or_insert_with(|| shown.to_vec());
    if !order.iter().any(|o| same_property(o, id)) {
        order.push(id.to_string());
    }
}

/// The name *Add formula* gives a new formula: the first free of `Untitled`,
/// `Untitled 2`, `Untitled 3`, … — there is no `Untitled 1`. Observed on
/// 1.15.1 (`2026-12-10-gate-day6.json`, `s11-formula-cases`, "name
/// untouched, three in a row"). **Unprobed**: whether a name differing only
/// in case counts as taken; here it does, as everywhere else names compare.
pub fn next_formula_name(base: &Base) -> String {
    let taken = |name: &str| base.formulas.keys().any(|k| k.eq_ignore_ascii_case(name));
    if !taken("Untitled") {
        return "Untitled".to_string();
    }
    (2..)
        .map(|n| format!("Untitled {n}"))
        .find(|name| !taken(name))
        .expect("the integers do not run out")
}

/// *Add formula*, observed on s16 and again on 1.15.1 (`s10-formula-page`):
/// the click at once writes `formulas: { Untitled: "" }` and appends
/// `formula.Untitled` to the view's `order`. `shown` is what [`add_column`]
/// needs for a view with no `order`. Answers the name.
pub fn add_formula(base: &mut Base, view_ix: usize, shown: &[String]) -> String {
    let name = next_formula_name(base);
    base.formulas.insert(name.clone(), String::new());
    if let Some(view) = base.views.get_mut(view_ix) {
        add_column(view, shown, &format!("formula.{name}"));
    }
    name
}

/// The *Add formula* page's name field, committed: the formula `old` becomes
/// `new`, its key renamed where it stands in `formulas`, and the `ix`th
/// view's `order` entry `formula.<old>` renamed with it. Observed on 1.15.1
/// (`2026-12-10-gate-day6.json`, `s11-formula-cases`):
///
/// - the name is trimmed (`" pad "` wrote `pad`), and nothing else is done
///   to it: an emptied one is the empty key (`"": score`, order `formula.`);
/// - a name another formula already has replaces that formula — one key is
///   left, holding the new formula's statement — and nothing is taken out of
///   `order`, which then names `formula.<new>` twice;
/// - no `properties` entry is written or moved: a formula just added has
///   none, and an existing formula's page never renames its key (`s12`).
///
/// Not reproduced, on purpose: in `s11` "named, saved, then named again"
/// only the first rename of a visit to the page reached `order`; the second
/// renamed the key and left `formula.first` in `order`, so the column
/// vanished. Here the entry follows the key every time.
///
/// Answers the name written, which is `old` when the base has no such
/// formula. **Unprobed**: where the surviving key stands when the replaced
/// formula came later in `formulas` (the probe had it first); it stays where
/// the renamed one stood.
pub fn rename_formula(base: &mut Base, view_ix: usize, old: &str, new: &str) -> String {
    let new = new.trim();
    if new == old || !base.formulas.contains_key(old) {
        return old.to_string();
    }
    base.formulas = std::mem::take(&mut base.formulas)
        .into_iter()
        .filter(|(key, _)| key != new)
        .map(|(key, statement)| {
            if key == old {
                (new.to_string(), statement)
            } else {
                (key, statement)
            }
        })
        .collect();
    let (from, to) = (format!("formula.{old}"), format!("formula.{new}"));
    if let Some(order) = base.views.get_mut(view_ix).and_then(|v| v.order.as_mut()) {
        for entry in order.iter_mut().filter(|entry| **entry == from) {
            *entry = to.clone();
        }
    }
    new.to_string()
}

/// The formula editor's write: `formulas.<name>`, the statement verbatim. A
/// name the base has no formula for is added.
pub fn set_formula(base: &mut Base, name: &str, statement: &str) {
    base.formulas
        .insert(name.to_string(), statement.to_string());
}

/// Removes a formula and every reference to its `formula.<name>` id: from
/// each view's `order`, `sort`, `groupBy` and `summaries`, and from the
/// base's `properties`. **Unprobed** — the delete row's write was never
/// read; this is what leaves no dangling column behind.
pub fn remove_formula(base: &mut Base, name: &str) {
    base.formulas.shift_remove(name);
    let id = format!("formula.{name}");
    for view in &mut base.views {
        if let Some(order) = view.order.as_mut() {
            order.retain(|o| !same_property(o, &id));
        }
        view.sort.retain(|s| !same_property(&s.property, &id));
        if view
            .group_by
            .as_ref()
            .is_some_and(|g| same_property(&g.property, &id))
        {
            view.group_by = None;
        }
        view.remove_summaries(|k| same_property(k, &id));
    }
    base.properties.retain(|k, _| !same_property(k, &id));
}

/// `groupOrder`: the groups the view shows, in order, a `None` naming the
/// no-value group as an empty entry. `None` removes the key;
/// `Some(vec![])` writes `groupOrder: []`, no group shown, which is what
/// picking *Manual* and *Hide all* write (observed on 1.15.1,
/// `2026-12-24-bases-cell-escape.json`, s05).
pub fn set_group_order(view: &mut View, keys: Option<Vec<Option<String>>>) {
    view.group_order = keys.map(|keys| {
        keys.into_iter()
            .map(|k| match k {
                Some(s) => Value::String(s),
                None => Value::Null,
            })
            .collect()
    });
}

/// The group panel's *Manual*: `groupOrder: []` at once, every group
/// unticked and the table empty, `groupBy` untouched (observed, s05
/// `manualBase`). A view that is manual already keeps its order.
pub fn set_manual_group(view: &mut View) {
    view.group_order.get_or_insert_with(Vec::new);
}

/// The Add summary page's *Delete summary*: the formula leaves the base's
/// own `summaries` and, where the view sets it for `column`, the view's.
///
/// Observed on 1.15.1 (`2026-12-24-bases-cell-escape.json`, s06): both maps
/// stay behind, empty, as `summaries: {}`. **Unprobed**: another column or
/// view set to the same summary, which is left as it is.
pub fn delete_summary(base: &mut Base, view_ix: usize, column: &str, name: &str) {
    if let Some(map) = base.summaries.as_mut() {
        map.shift_remove(name);
    }
    if let Some(map) = base
        .views
        .get_mut(view_ix)
        .and_then(|v| v.summaries.as_mut())
    {
        map.retain(|id, set| !(same_property(id, column) && set == name));
    }
}

/// Whether the group panel's direction reads *Manual*: the state in which
/// `groupOrder` is present. The file keeps `direction: ASC` beside it
/// (observed, s26 `hideColumn`), so the direction field alone cannot say.
/// An empty one counts: a base reopened with `groupOrder: []` still reads
/// *Manual* (observed on 1.15.1, s05 `reopenedPanel`).
pub fn is_manual_group(view: &View) -> bool {
    view.group_order.is_some()
}

/// A number as Obsidian writes one: integral values bare (`cardSize: 630`,
/// `imageAspectRatio: 2` for 2.00), the rest with their decimals.
pub fn number(v: f64) -> Value {
    if v.fract() == 0. && v.abs() < 9_007_199_254_740_992. {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

/// The property id as Obsidian holds it in memory: a bare `status` is
/// `note.status`, and an id that already names a namespace is left alone.
///
/// This is the spelling the model carries and the one `columnSize` and
/// `image` are written with (`note.status: 239` after a header drag,
/// `note.aliases` from the image picker). It is **not** what `order`, `sort`,
/// `groupBy` and a view's `summaries` are written with: the writer strips
/// `note.` from those on the way out (`scoria_formats::base::written_id`), so
/// a file that said `note.price` comes back saying `price`, and a bare
/// `status` stays `status`. Observed on 1.14.5, 2026-10-30
/// (`tools/obsidian-probe/bases-ids.mjs`).
pub fn qualify(id: &str) -> String {
    const NAMESPACES: &[&str] = &["file.", "note.", "formula."];
    if NAMESPACES.iter().any(|n| id.starts_with(n)) {
        id.to_string()
    } else {
        format!("note.{id}")
    }
}

fn set_str(view: &mut View, key: &str, value: &str) {
    view.preserved
        .insert(key.to_string(), Value::from(value.to_string()));
}

fn set_number(view: &mut View, key: &str, value: f64) {
    view.preserved.insert(key.to_string(), number(value));
}

fn drop_key(view: &mut View, key: &str) {
    view.preserved.shift_remove(key);
}

fn str_key<'v>(view: &'v View, key: &str) -> Option<&'v str> {
    view.preserved.get(key).and_then(Value::as_str)
}

fn number_key(view: &View, key: &str) -> Option<f64> {
    view.preserved.get(key).and_then(Value::as_f64)
}

/// `image` is a property id, and an empty string is no image rather than a
/// property with no name.
fn image_key(view: &View) -> Option<String> {
    str_key(view, "image")
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn number_map(view: &View, key: &str) -> IndexMap<String, f64> {
    let mut out = IndexMap::new();
    if let Some(map) = view.preserved.get(key).and_then(Value::as_mapping) {
        for (k, v) in map {
            if let (Some(k), Some(v)) = (k.as_str(), v.as_f64()) {
                out.insert(k.to_string(), v);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_formats::base::Base;

    fn view_of(yaml: &str) -> View {
        Base::from_yaml(yaml).expect("parses").views.remove(0)
    }

    #[test]
    fn a_view_with_no_layout_keys_is_every_default() {
        let v = view_of("views:\n  - type: cards\n    name: V\n");
        let Layout::Cards(cards) = Layout::of(&v) else {
            panic!("cards");
        };
        assert_eq!(cards, CardsLayout::default());
        assert_eq!(cards.card_size, 200.);
        assert_eq!(cards.image_aspect_ratio, 1.);
        assert_eq!(cards.image, None);
        assert_eq!(cards.image_fit, ImageFit::Cover);
    }

    #[test]
    fn the_kanban_aspect_ratio_defaults_lower_than_the_cards_one() {
        let v = view_of("views:\n  - type: kanban\n    name: V\n");
        let Layout::Kanban(k) = Layout::of(&v) else {
            panic!("kanban");
        };
        assert_eq!(k.image_aspect_ratio, 0.5);
        assert_eq!(k.column_width, 280.);
    }

    #[test]
    fn the_keys_are_read_off_the_views_own_map() {
        let v = view_of(
            "views:\n  - type: list\n    name: V\n    markers: number\n    separator: \"; \"\n",
        );
        let Layout::List(l) = Layout::of(&v) else {
            panic!("list");
        };
        assert_eq!(l.markers, Markers::Number);
        assert_eq!(l.separator, "; ");
        assert!(!l.indent_properties);
    }

    #[test]
    fn an_unknown_type_is_kept_as_it_was_written() {
        let v = view_of("views:\n  - type: nonsense\n    name: V\n");
        assert_eq!(Layout::of(&v), Layout::Unknown("nonsense".to_string()));
        assert!(!Layout::of(&v).is_known());
    }

    #[test]
    fn a_layout_reads_none_of_another_layouts_keys() {
        // Observed: picking Kanban for a list view rewrote `type` and left
        // the list keys in place, so a kanban view may carry `markers`.
        let mut v = view_of(
            "views:\n  - type: list\n    name: V\n    markers: number\n    separator: \"; \"\n",
        );
        set_kind(&mut v, "kanban");
        assert_eq!(Layout::of(&v), Layout::Kanban(KanbanLayout::default()));
        assert_eq!(
            v.preserved.get("markers").and_then(Value::as_str),
            Some("number")
        );
    }

    #[test]
    fn a_column_size_is_a_px_map_keyed_by_the_id_the_file_uses() {
        let v = view_of(
            "views:\n  - type: table\n    name: V\n    columnSize:\n      file.name: 232\n",
        );
        let Layout::Table(t) = Layout::of(&v) else {
            panic!("table");
        };
        assert_eq!(t.width_of("file.name"), Some(232.));
        assert_eq!(t.width_of("status"), None);
        assert_eq!(t.row_height, RowHeight::Short);
    }

    #[test]
    fn a_row_height_step_is_the_key_obsidian_writes() {
        let v = view_of("views:\n  - type: table\n    name: V\n    rowHeight: tall\n");
        let Layout::Table(t) = Layout::of(&v) else {
            panic!("table");
        };
        assert_eq!(t.row_height, RowHeight::Tall);
        assert_eq!(t.row_height.mult(), 3.);
        assert_eq!(RowHeight::Short.key(), "");
    }

    #[test]
    fn a_slider_snaps_to_its_own_step() {
        assert_eq!(snap(634., CARD_SIZE_RANGE), 630.);
        assert_eq!(snap(4000., CARD_SIZE_RANGE), 800.);
        assert_eq!(snap(0., CARD_SIZE_RANGE), 50.);
        assert_eq!(snap(2.0, ASPECT_RANGE), 2.);
        assert_eq!(snap(1.02, ASPECT_RANGE), 1.);
        assert_eq!(snap(3., ASPECT_RANGE), 2.5);
        assert_eq!(snap(201., COLUMN_WIDTH_RANGE), 200.);
    }

    #[test]
    fn an_integral_number_is_written_bare() {
        let mut v = view_of("views:\n  - type: cards\n    name: V\n");
        set_card_size(&mut v, 630.);
        set_image_aspect_ratio(&mut v, 2.0);
        let base = Base {
            views: vec![v],
            ..Base::default()
        };
        let yaml = base.to_yaml();
        assert!(yaml.contains("cardSize: 630\n"), "{yaml}");
        assert!(yaml.contains("imageAspectRatio: 2\n"), "{yaml}");
    }

    #[test]
    fn a_fractional_ratio_keeps_its_decimals() {
        let mut v = view_of("views:\n  - type: kanban\n    name: V\n");
        set_image_aspect_ratio(&mut v, 0.75);
        assert_eq!(
            v.preserved.get("imageAspectRatio").and_then(Value::as_f64),
            Some(0.75)
        );
    }

    #[test]
    fn a_default_dropdown_value_drops_its_key() {
        let mut v = view_of(
            "views:\n  - type: table\n    name: V\n    rowHeight: tall\n    imageFit: contain\n",
        );
        set_row_height(&mut v, RowHeight::Short);
        set_image_fit(&mut v, ImageFit::Cover);
        assert!(!v.preserved.contains_key("rowHeight"));
        assert!(!v.preserved.contains_key("imageFit"));
    }

    #[test]
    fn markers_writes_every_value_including_its_default() {
        let mut v = view_of("views:\n  - type: list\n    name: V\n    markers: number\n");
        set_markers(&mut v, Markers::Bullet);
        assert_eq!(
            v.preserved.get("markers").and_then(Value::as_str),
            Some("bullet")
        );
    }

    #[test]
    fn indent_properties_is_written_both_ways_and_never_dropped() {
        let mut v = view_of("views:\n  - type: list\n    name: V\n");
        assert!(!ListLayout::of(&v).indent_properties);
        set_indent_properties(&mut v, true);
        assert_eq!(
            v.preserved.get("indentProperties"),
            Some(&Value::Bool(true))
        );
        assert!(ListLayout::of(&v).indent_properties);
        // Observed: turning it off writes `false`; the key stays.
        set_indent_properties(&mut v, false);
        assert_eq!(
            v.preserved.get("indentProperties"),
            Some(&Value::Bool(false))
        );
        assert!(!ListLayout::of(&v).indent_properties);
    }

    #[test]
    fn the_image_picker_writes_a_qualified_id() {
        let mut v = view_of("views:\n  - type: cards\n    name: V\n");
        set_image(&mut v, Some("cover"));
        assert_eq!(
            v.preserved.get("image").and_then(Value::as_str),
            Some("note.cover")
        );
        set_image(&mut v, Some("formula.art"));
        assert_eq!(
            v.preserved.get("image").and_then(Value::as_str),
            Some("formula.art")
        );
        set_image(&mut v, None);
        assert!(!v.preserved.contains_key("image"));
    }

    #[test]
    fn a_layout_key_is_written_after_every_other_key() {
        // `preserved` is written last and in file order, so a key the UI
        // writes lands after a plugin's unknown key.
        let mut v = view_of(
            "views:\n  - type: table\n    name: V\n    pluginKey: x\n    order:\n      - file.name\n",
        );
        set_row_height(&mut v, RowHeight::Medium);
        let keys = v.key_order();
        assert_eq!(
            keys,
            vec!["type", "name", "order", "pluginKey", "rowHeight"]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_column_size_drops_its_key_with_its_last_entry() {
        let mut v = view_of(
            "views:\n  - type: table\n    name: V\n    columnSize:\n      file.name: 232\n      status: 90\n",
        );
        clear_column_size(&mut v, "file.name");
        assert!(v.preserved.contains_key("columnSize"));
        clear_column_size(&mut v, "status");
        assert!(!v.preserved.contains_key("columnSize"));
    }

    #[test]
    fn a_hand_written_value_is_never_clamped_on_the_way_in() {
        let v = view_of("views:\n  - type: cards\n    name: V\n    cardSize: 4000\n");
        let Layout::Cards(c) = Layout::of(&v) else {
            panic!("cards");
        };
        assert_eq!(c.card_size, 4000.);
    }

    #[test]
    fn the_four_registered_layouts_have_obsidians_labels_and_icons() {
        assert_eq!(kind_label("kanban"), Some("Kanban"));
        assert_eq!(kind_icon("kanban"), Some("kanban-square"));
        assert_eq!(kind_icon("cards"), Some("layout-grid"));
        assert_eq!(kind_label("map"), None);
        assert_eq!(LAYOUTS.len(), 4);
    }

    /// `order` says `status`, `columnSize` says `note.status`, and a drag on
    /// that column writes the qualified key (1.14.5, 2026-10-30).
    #[test]
    fn a_column_width_is_found_under_either_spelling_and_written_qualified() {
        let text = "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - status\n    columnSize:\n      file.name: 120\n      note.status: 150\n      price: 90\n";
        let mut base = Base::from_yaml(text).unwrap();
        let layout = TableLayout::of(&base.views[0]);
        assert_eq!(layout.width_of("status"), Some(150.));
        assert_eq!(layout.width_of("note.status"), Some(150.));
        assert_eq!(layout.width_of("price"), Some(90.));
        assert_eq!(layout.width_of("note.price"), Some(90.));
        assert_eq!(layout.width_of("file.name"), Some(120.));
        assert_eq!(layout.width_of("density"), None);

        set_column_size(&mut base.views[0], "status", 239.);
        let layout = TableLayout::of(&base.views[0]);
        assert_eq!(layout.column_size.get("note.status"), Some(&239.));
        assert_eq!(layout.column_size.len(), 3, "updated in place, not added");
        assert!(base.to_yaml().contains(
            "columnSize:\n      file.name: 120\n      note.status: 239\n      price: 90\n"
        ));

        clear_column_size(&mut base.views[0], "price");
        clear_column_size(&mut base.views[0], "status");
        assert_eq!(TableLayout::of(&base.views[0]).column_size.len(), 1);
    }

    // -----------------------------------------------------------------------
    // The base's own edits
    // -----------------------------------------------------------------------

    const TWO_VIEWS: &str =
        "views:\n  - type: table\n    name: First\n    order:\n      - file.name\n  - type: cards\n    name: Second\n    cardSize: 220\n";

    #[test]
    fn rename_view_writes_the_name_and_ignores_a_blank_one() {
        let mut base = Base::from_yaml(TWO_VIEWS).unwrap();
        rename_view(&mut base.views[1], "Gallery");
        assert!(base
            .to_yaml()
            .contains("  - type: cards\n    name: Gallery\n    cardSize: 220\n"));
        rename_view(&mut base.views[1], "  ");
        assert_eq!(base.views[1].name, "Gallery");
    }

    #[test]
    fn duplicate_view_inserts_a_same_named_clone_right_after() {
        let mut base = Base::from_yaml(TWO_VIEWS).unwrap();
        assert_eq!(duplicate_view(&mut base, 0), Some(1));
        assert_eq!(duplicate_view(&mut base, 9), None);
        assert_eq!(
            base.to_yaml(),
            "views:\n  - type: table\n    name: First\n    order:\n      - file.name\n  - type: table\n    name: First\n    order:\n      - file.name\n  - type: cards\n    name: Second\n    cardSize: 220\n"
        );
    }

    #[test]
    fn delete_view_removes_one_and_tolerates_a_stale_index() {
        let mut base = Base::from_yaml(TWO_VIEWS).unwrap();
        delete_view(&mut base, 0);
        assert_eq!(
            base.to_yaml(),
            "views:\n  - type: cards\n    name: Second\n    cardSize: 220\n"
        );
        delete_view(&mut base, 5);
        assert_eq!(base.views.len(), 1);
        delete_view(&mut base, 0);
        assert!(base.views.is_empty());
    }

    #[test]
    fn make_default_view_moves_it_first_and_keeps_the_rest_in_order() {
        let mut base = Base::from_yaml(
            "views:\n  - type: table\n    name: A\n  - type: table\n    name: B\n  - type: table\n    name: C\n",
        )
        .unwrap();
        make_default_view(&mut base, 2);
        assert_eq!(
            base.to_yaml(),
            "views:\n  - type: table\n    name: C\n  - type: table\n    name: A\n  - type: table\n    name: B\n"
        );
        make_default_view(&mut base, 0);
        make_default_view(&mut base, 7);
        assert_eq!(base.views[0].name, "C");
    }

    #[test]
    fn set_display_name_updates_either_spelling_and_inserts_qualified() {
        // The fixture's own two spellings (s04): `status:` and `note.rating:`.
        let mut base = Base::from_yaml(
            "properties:\n  status:\n    displayName: Status\n  note.rating:\n    displayName: Rating\nviews:\n  - type: table\n    name: V\n",
        )
        .unwrap();
        set_display_name(&mut base, "note.status", Some("State"));
        set_display_name(&mut base, "rating", Some("Stars"));
        set_display_name(&mut base, "due", Some("Due date"));
        set_display_name(&mut base, "formula.ppu", Some("Price per unit"));
        assert_eq!(
            base.to_yaml(),
            "properties:\n  status:\n    displayName: State\n  note.rating:\n    displayName: Stars\n  note.due:\n    displayName: Due date\n  formula.ppu:\n    displayName: Price per unit\nviews:\n  - type: table\n    name: V\n"
        );
    }

    #[test]
    fn clearing_a_display_name_drops_an_empty_config_and_keeps_a_full_one() {
        let mut base = Base::from_yaml(
            "properties:\n  status:\n    unknownPropKey: 1\n    displayName: Status\n  note.rating:\n    displayName: Rating\nviews:\n  - type: table\n    name: V\n",
        )
        .unwrap();
        set_display_name(&mut base, "rating", None);
        set_display_name(&mut base, "status", Some(""));
        set_display_name(&mut base, "nothing", None);
        assert_eq!(
            base.to_yaml(),
            "properties:\n  status:\n    unknownPropKey: 1\nviews:\n  - type: table\n    name: V\n"
        );
        set_display_name(&mut base, "status", None);
        assert!(
            base.properties.contains_key("status"),
            "the unknown key keeps it"
        );
        // The last named config gone, the whole key goes.
        let mut only = Base::from_yaml(
            "properties:\n  note.rating:\n    displayName: Rating\nviews:\n  - type: table\n    name: V\n",
        )
        .unwrap();
        set_display_name(&mut only, "rating", None);
        assert_eq!(only.to_yaml(), "views:\n  - type: table\n    name: V\n");
    }

    #[test]
    fn add_formula_writes_an_empty_untitled_and_appends_its_column() {
        // s16 `fileAfterAddFormula`: `Untitled: ""` under `formulas`, and
        // `formula.Untitled` at the end of the view's `order`.
        let mut base = Base::from_yaml(
            "formulas:\n  score: rating * 2\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n",
        )
        .unwrap();
        assert_eq!(add_formula(&mut base, 0, &[]), "Untitled");
        assert_eq!(
            base.to_yaml(),
            "formulas:\n  score: rating * 2\n  Untitled: \"\"\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n      - formula.Untitled\n"
        );
        // `s11-formula-cases`, "name untouched, three in a row": `Untitled`,
        // `Untitled 2`, `Untitled 3` -- there is no `Untitled 1`.
        assert_eq!(add_formula(&mut base, 0, &[]), "Untitled 2");
        assert_eq!(add_formula(&mut base, 0, &[]), "Untitled 3");
        assert_eq!(
            base.formulas.keys().collect::<Vec<_>>(),
            ["score", "Untitled", "Untitled 2", "Untitled 3"]
        );
        assert_eq!(
            base.views[0].order.as_deref().unwrap().last().unwrap(),
            "formula.Untitled 3"
        );
        // The first free one, not one past the highest.
        base.formulas.shift_remove("Untitled 2");
        assert_eq!(next_formula_name(&base), "Untitled 2");
        base.formulas.shift_remove("Untitled");
        assert_eq!(next_formula_name(&base), "Untitled");
    }

    /// The base every case of `s11-formula-cases` starts from, and the bytes
    /// *Add formula* then a name and the statement `statement` leave.
    const D51_BASE: &str = "filters:\n  and:\n    - file.ext == \"md\"\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n";

    fn named_formula(name: &str, statement: &str) -> String {
        let mut base = Base::from_yaml(D51_BASE).unwrap();
        let key = add_formula(&mut base, 0, &[]);
        let key = rename_formula(&mut base, 0, &key, name);
        set_formula(&mut base, &key, statement);
        base.to_yaml()
    }

    fn d51_bytes(key: &str, statement: &str, entry: &str) -> String {
        format!(
            "filters:\n  and:\n    - file.ext == \"md\"\nformulas:\n  {key}: {statement}\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n      - {entry}\n"
        )
    }

    #[test]
    fn naming_a_new_formula_renames_its_key_and_its_order_entry() {
        // `s11-formula-cases`, "named double": `formulas` between `filters`
        // and `views`, no `properties` block.
        assert_eq!(
            named_formula("double", "score * 2"),
            "filters:\n  and:\n    - file.ext == \"md\"\nformulas:\n  double: score * 2\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n      - formula.double\n"
        );
        // "name only": the rename alone, the statement still empty.
        let mut base = Base::from_yaml(D51_BASE).unwrap();
        add_formula(&mut base, 0, &[]);
        assert_eq!(rename_formula(&mut base, 0, "Untitled", "lonely"), "lonely");
        assert_eq!(
            base.to_yaml(),
            d51_bytes("lonely", "\"\"", "formula.lonely")
        );
        assert!(base.properties.is_empty());
        // The name it has, and a formula the base does not have: no change.
        let before = base.to_yaml();
        assert_eq!(rename_formula(&mut base, 0, "lonely", " lonely "), "lonely");
        assert_eq!(rename_formula(&mut base, 0, "nothing", "other"), "nothing");
        assert_eq!(base.to_yaml(), before);
    }

    #[test]
    fn a_formula_is_renamed_where_it_stands_and_only_in_the_showing_view() {
        let mut base = Base::from_yaml(
            "formulas:\n  a: x\n  Untitled: y\n  b: z\nviews:\n  - type: table\n    name: One\n    order:\n      - formula.a\n      - formula.Untitled\n      - formula.b\n  - type: table\n    name: Two\n    order:\n      - formula.Untitled\n",
        )
        .unwrap();
        rename_formula(&mut base, 0, "Untitled", "mid");
        assert_eq!(
            base.to_yaml(),
            "formulas:\n  a: x\n  mid: y\n  b: z\nviews:\n  - type: table\n    name: One\n    order:\n      - formula.a\n      - formula.mid\n      - formula.b\n  - type: table\n    name: Two\n    order:\n      - formula.Untitled\n"
        );
    }

    #[test]
    fn every_rename_of_a_new_formula_reaches_order() {
        // `s11-formula-cases`, "named, saved, then named again": Obsidian's
        // second rename left `formula.first` in `order`. Not reproduced.
        let mut base = Base::from_yaml(D51_BASE).unwrap();
        let key = add_formula(&mut base, 0, &[]);
        let key = rename_formula(&mut base, 0, &key, "first");
        set_formula(&mut base, &key, "score * 2");
        rename_formula(&mut base, 0, &key, "second");
        assert_eq!(
            base.to_yaml(),
            d51_bytes("second", "score * 2", "formula.second")
        );
    }

    #[test]
    fn a_name_another_formula_has_replaces_that_formula() {
        // `s11-formula-cases`, "a name another formula has": one key, the
        // new formula's statement, and `formula.double` twice in `order`.
        let mut base = Base::from_yaml(
            "filters:\n  and:\n    - file.ext == \"md\"\nformulas:\n  double: score * 2\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n      - formula.double\n",
        )
        .unwrap();
        let key = add_formula(&mut base, 0, &[]);
        let key = rename_formula(&mut base, 0, &key, "double");
        assert_eq!(
            base.to_yaml(),
            "filters:\n  and:\n    - file.ext == \"md\"\nformulas:\n  double: \"\"\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n      - formula.double\n      - formula.double\n"
        );
        set_formula(&mut base, &key, "score * 3");
        assert_eq!(
            base.to_yaml(),
            "filters:\n  and:\n    - file.ext == \"md\"\nformulas:\n  double: score * 3\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - score\n      - formula.double\n      - formula.double\n"
        );
    }

    #[test]
    fn a_formulas_name_is_trimmed_and_quoted_as_obsidian_quotes_it() {
        // `s11-formula-cases`: the name, the key as written under
        // `formulas`, and the entry as written in `order`.
        for (name, key, entry) in [
            ("my total", "my total", "formula.my total"),
            ("a.b", "a.b", "formula.a.b"),
            ("x: y", "\"x: y\"", "\"formula.x: y\""),
            ("# h", "\"# h\"", "formula.# h"),
            ("it's", "it's", "formula.it's"),
            ("\"q\"", "'\"q\"'", "formula.\"q\""),
            (" pad ", "pad", "formula.pad"),
            ("[x]", "\"[x]\"", "formula.[x]"),
            ("1", "\"1\"", "formula.1"),
            ("true", "\"true\"", "formula.true"),
            ("Ünï-code_2", "Ünï-code_2", "formula.Ünï-code_2"),
            ("score", "score", "formula.score"),
            ("file.name", "file.name", "formula.file.name"),
            // "name emptied": the empty key, kept as observed.
            ("", "\"\"", "formula."),
        ] {
            let bytes = named_formula(name, "score");
            assert_eq!(bytes, d51_bytes(key, "score", entry), "{name:?}");
            // ... and the base reads back as it was written.
            let read = Base::from_yaml(&bytes).unwrap();
            assert_eq!(
                read.formulas.get(name.trim()).map(String::as_str),
                Some("score")
            );
            assert_eq!(read.to_yaml(), bytes, "{name:?}");
        }
    }

    #[test]
    fn add_formula_materializes_the_implied_columns_of_a_view_with_no_order() {
        let mut base = Base::from_yaml("views:\n  - type: table\n    name: V\n").unwrap();
        let shown = vec!["note.status".to_string(), "note.density".to_string()];
        add_formula(&mut base, 0, &shown);
        assert_eq!(
            base.to_yaml(),
            "formulas:\n  Untitled: \"\"\nviews:\n  - type: table\n    name: V\n    order:\n      - status\n      - density\n      - formula.Untitled\n"
        );
        // ... and `order: []` is a list to append to, not an absent key.
        let mut hidden =
            Base::from_yaml("views:\n  - type: table\n    name: V\n    order: []\n").unwrap();
        add_formula(&mut hidden, 0, &shown);
        assert_eq!(
            hidden.views[0].order.as_deref().unwrap(),
            ["formula.Untitled"]
        );
        // A view index the base has no view at still adds the formula.
        let mut none = Base::from_yaml("views:\n  - type: table\n    name: V\n").unwrap();
        add_formula(&mut none, 3, &[]);
        assert!(none.formulas.contains_key("Untitled"));
        assert_eq!(none.views[0].order, None);
    }

    #[test]
    fn set_formula_writes_the_statement_verbatim() {
        let mut base =
            Base::from_yaml("formulas:\n  Untitled: \"\"\nviews:\n  - type: table\n    name: V\n")
                .unwrap();
        set_formula(&mut base, "Untitled", "rating * 2 + (d)");
        set_formula(&mut base, "label", "title + \" (\" + status + \")\"");
        assert_eq!(
            base.to_yaml(),
            "formulas:\n  Untitled: rating * 2 + (d)\n  label: title + \" (\" + status + \")\"\nviews:\n  - type: table\n    name: V\n"
        );
    }

    #[test]
    fn remove_formula_drops_it_and_every_reference_to_its_id() {
        let mut base = Base::from_yaml(
            "formulas:\n  score: rating * 2\n  label: title\nproperties:\n  formula.score:\n    displayName: Score\nviews:\n  - type: table\n    name: V\n    groupBy:\n      property: formula.score\n      direction: ASC\n    order:\n      - file.name\n      - formula.score\n      - formula.label\n    sort:\n      - property: formula.score\n        direction: DESC\n      - property: file.name\n    summaries:\n      formula.score: Max\n      rating: Average\n",
        )
        .unwrap();
        remove_formula(&mut base, "score");
        assert_eq!(
            base.to_yaml(),
            "formulas:\n  label: title\nviews:\n  - type: table\n    name: V\n    order:\n      - file.name\n      - formula.label\n    sort:\n      - property: file.name\n    summaries:\n      rating: Average\n"
        );
        remove_formula(&mut base, "nothing");
        assert_eq!(base.formulas.len(), 1);
    }

    #[test]
    fn set_group_order_writes_an_empty_entry_for_the_no_value_group_and_none_drops_it() {
        let mut base = Base::from_yaml(
            "views:\n  - type: kanban\n    name: Board\n    groupBy:\n      property: status\n      direction: ASC\n    order:\n      - file.name\n",
        )
        .unwrap();
        assert!(!is_manual_group(&base.views[0]));
        set_group_order(
            &mut base.views[0],
            Some(vec![
                Some("todo".to_string()),
                None,
                Some("doing".to_string()),
            ]),
        );
        assert!(is_manual_group(&base.views[0]));
        // s26 `hideColumn`: `groupOrder` between `groupBy` and `order`, and
        // the direction stays `ASC`.
        assert_eq!(
            base.to_yaml(),
            "views:\n  - type: kanban\n    name: Board\n    groupBy:\n      property: status\n      direction: ASC\n    groupOrder:\n      - todo\n      - \n      - doing\n    order:\n      - file.name\n"
        );
        set_group_order(&mut base.views[0], None);
        assert!(!is_manual_group(&base.views[0]));
        assert!(!base.to_yaml().contains("groupOrder"));
    }

    /// The probe's own `Grouped.base` through *Manual*, a tick and *Hide
    /// all*, byte for byte (`2026-12-24-bases-cell-escape.json`, s05).
    #[test]
    fn manual_a_tick_and_hide_all_write_the_observed_files() {
        let file = |order: &str| {
            format!(
                "filters:\n  and:\n    - file.inFolder(\"cells\")\nviews:\n  - type: table\n    name: Table\n    groupBy:\n      property: status\n      direction: ASC\n{order}    order:\n      - file.name\n      - status\n      - price\n      - items\n    sort:\n      - property: file.name\n        direction: ASC\n"
            )
        };
        let mut base = Base::from_yaml(&file("")).unwrap();
        set_manual_group(&mut base.views[0]);
        assert_eq!(base.to_yaml(), file("    groupOrder: []\n"));
        assert!(is_manual_group(&base.views[0]));
        set_group_order(&mut base.views[0], Some(vec![Some("doing".into())]));
        assert_eq!(base.to_yaml(), file("    groupOrder:\n      - doing\n"));
        // Manual picked again keeps the order there is.
        set_manual_group(&mut base.views[0]);
        assert_eq!(base.to_yaml(), file("    groupOrder:\n      - doing\n"));
        set_group_order(&mut base.views[0], Some(Vec::new()));
        assert_eq!(base.to_yaml(), file("    groupOrder: []\n"));
        // An edit of another key writes the empty list back.
        set_limit(&mut base.views[0], Some(3));
        assert!(base.to_yaml().contains("    groupOrder: []\n"));
    }

    /// *Delete summary* on the probe's filled page, byte for byte (s06).
    #[test]
    fn delete_summary_leaves_the_observed_empty_maps() {
        let head = "filters:\n  and:\n    - file.inFolder(\"cells\")\n";
        let view = "views:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n      - price\n      - items\n    sort:\n      - property: file.name\n        direction: ASC\n";
        // The page's own write, as the run made it: the file had neither key
        // when it was opened.
        let mut base = Base::from_yaml(&format!("{head}{view}")).unwrap();
        let entry = |k: &str, v: &str| Some([(k.to_string(), v.to_string())].into_iter().collect());
        base.summaries = entry("Doubled", "values.length");
        base.views[0].summaries = entry("price", "Doubled");
        assert_eq!(
            base.to_yaml(),
            format!("{head}summaries:\n  Doubled: values.length\n{view}    summaries:\n      price: Doubled\n")
        );
        delete_summary(&mut base, 0, "note.price", "Doubled");
        assert_eq!(
            base.to_yaml(),
            format!("{head}summaries: {{}}\n{view}    summaries: {{}}\n")
        );
        // The other entries of both maps stay, as does a column set to
        // something else.
        let kept = format!(
            "summaries:\n  Other: values.length\n{head}{view}    summaries:\n      price: Sum\n"
        );
        let mut base = Base::from_yaml(&kept.replace(
            "  Other: values.length\n",
            "  Other: values.length\n  Doubled: values.length\n",
        ))
        .unwrap();
        delete_summary(&mut base, 0, "price", "Doubled");
        assert_eq!(base.to_yaml(), kept);
    }
}
