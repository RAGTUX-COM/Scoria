//! The properties block as both surfaces show it.
//!
//! `scoria-formats::properties` owns the model, the serializer and the edit
//! planner; this module turns a parsed block into display rows (type icon,
//! key, value) and back into [`Change`]s when a field commits. The reading
//! view draws the rows read-only; Live Preview draws the same rows as an
//! interactive widget.
//!
//! A value is not markdown: Obsidian linkifies a wikilink and a tag inside a
//! property value but does not render emphasis or code there, so [`value_text`]
//! looks for those two constructs only.

use crate::reading::model::{InlineStyle, LinkTarget, RichText};
use scoria_formats::config::PropertyTypes;
use scoria_formats::properties::{Change, PropertyType, Value};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Fold id of the properties block, in the same space as the callout title
/// ids the views keep fold state under. Those are small counters from the
/// model builder, so a sentinel at the top of the range cannot collide.
pub const PROPERTIES_FOLD_ID: usize = usize::MAX;

/// First `RichText` id a property value may use. Property rows are built at
/// render time, after the model's own ids, so they start past any note's
/// counter instead of colliding with a paragraph's runs.
pub const PROPERTY_ID_BASE: usize = 1 << 40;

/// One row of the properties table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Index of the row in the block, for GPUI element ids.
    pub id: usize,
    pub key: String,
    pub ty: PropertyType,
    pub value: Display,
    /// The value as editable text, which is what a scalar field shows and
    /// commits. A list joins with `, ` here only to be *shown*; a list is
    /// edited through [`Row::item_field`], one item at a time.
    pub edit_text: String,
    /// The items behind [`Display::Pills`], as they are stored and in the
    /// same order. A pill may show something else — a wikilink shows its
    /// label — so the raw item is what an item field edits.
    pub items: Vec<String>,
    /// The value does not fit its type (a `number` holding `abc`): Obsidian
    /// keeps what was typed and marks the row.
    pub mismatched: bool,
}

/// How a row draws its value.
#[derive(Debug, Clone, PartialEq)]
pub enum Display {
    /// Text, number, date or date-time: one line, links and tags clickable.
    Scalar(RichText),
    /// A list, tags or aliases: one pill per item.
    Pills(Vec<RichText>),
    Checkbox(bool),
    /// No value yet; the field shows its placeholder.
    Empty,
}

/// The type the vault's notes give a key, for a row to be drawn by: what
/// the editor holding the note hands the three places its block is drawn
/// (`Editor::vault_types`). Asked with `types.json` as the drawer has it.
pub type VaultTypes = Rc<dyn Fn(&str, &PropertyTypes) -> Option<PropertyType>>;

/// The type `key`'s row is drawn as among `entries`: the note's own
/// (`types.json`, the reserved keys, then its value), but for a key with no
/// value and no assigned type, which is drawn as the vault's other notes
/// have it (`vault`; see `scoria_suggest::property::drawn_type`). That is
/// the type a value typed into it is written as.
pub fn drawn_type(
    key: &str,
    entries: &[scoria_formats::properties::Property],
    types: &PropertyTypes,
    vault: Option<&VaultTypes>,
) -> PropertyType {
    let own = scoria_formats::properties::type_of(key, entries, types);
    let unvalued = entries
        .iter()
        .find(|p| p.key == key)
        .is_some_and(|p| matches!(p.value, Value::Empty));
    let assigned =
        types.types.contains_key(key) || scoria_formats::properties::reserved_type(key).is_some();
    let vault = match vault {
        Some(vault) if unvalued && !assigned => vault(key, types),
        _ => None,
    };
    scoria_suggest::property::drawn_type(own, vault, assigned, unvalued)
}

/// Builds the display rows for a parsed block. `type_of` gives each key its
/// type, so the caller decides how `types.json` and inference combine.
pub fn rows(
    entries: &[scoria_formats::properties::Property],
    mut type_of: impl FnMut(&str) -> PropertyType,
    next_id: &mut usize,
) -> Vec<Row> {
    entries
        .iter()
        .enumerate()
        .map(|(ix, p)| row(ix, &p.key, &p.value, type_of(&p.key), next_id))
        .collect()
}

fn row(id: usize, key: &str, value: &Value, ty: PropertyType, next_id: &mut usize) -> Row {
    let edit_text = value.display();
    let mismatched = is_mismatched(value, ty);
    let mut items = Vec::new();
    let display = match (ty, value) {
        (_, Value::Empty) => Display::Empty,
        (PropertyType::Checkbox, Value::Checkbox(b)) => Display::Checkbox(*b),
        (ty, Value::List(stored)) if ty.is_list() || !stored.is_empty() => {
            items = stored.clone();
            Display::Pills(
                items
                    .iter()
                    .map(|item| value_text(item, ty, next_id))
                    .collect(),
            )
        }
        // A list type holding a scalar shows the scalar as one pill, which is
        // how `tags: a` reads.
        (ty, Value::Text(s)) if ty.is_list() => {
            items = vec![s.clone()];
            Display::Pills(vec![value_text(s, ty, next_id)])
        }
        (ty, value) => Display::Scalar(value_text(&value.display(), ty, next_id)),
    };
    Row {
        id,
        key: key.to_string(),
        ty,
        value: display,
        edit_text,
        items,
        mismatched,
    }
}

/// Whether the stored value disagrees with the row's type.
fn is_mismatched(value: &Value, ty: PropertyType) -> bool {
    match (ty, value) {
        (_, Value::Empty) => false,
        (PropertyType::Number, Value::Number(_)) => false,
        (PropertyType::Number, _) => true,
        (PropertyType::Checkbox, Value::Checkbox(_)) => false,
        (PropertyType::Checkbox, _) => true,
        (PropertyType::Date, Value::Text(s)) => !is_date_text(s),
        (PropertyType::DateTime, Value::Text(_)) => false,
        (ty, Value::List(_)) if ty.is_list() => false,
        (ty, _) if ty.is_list() => false,
        (_, Value::Other(_)) => true,
        _ => false,
    }
}

fn is_date_text(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().filter(|c| c.is_ascii_digit()).count() == 8
}

/// A property value as rich text: a whole-value wikilink or `#tag` becomes
/// clickable, and a `tags` or `aliases` item is styled as a tag. Anything else
/// is plain — property values are not markdown.
pub fn value_text(text: &str, ty: PropertyType, next_id: &mut usize) -> RichText {
    let id = *next_id;
    *next_id += 1;
    let mut runs: Vec<(Range<usize>, InlineStyle)> = Vec::new();
    let mut links: Vec<(Range<usize>, LinkTarget)> = Vec::new();

    if let Some(body) = wikilink_body(text) {
        // `[[A]]` and `[[A|alias]]` render as the link, not as the brackets,
        // the way Obsidian shows a frontmatter link: the alias when there is
        // one, else the target without its subpath.
        let shown = wikilink_label(body);
        let whole = 0..shown.len();
        runs.push((
            whole.clone(),
            InlineStyle {
                link: true,
                ..Default::default()
            },
        ));
        links.push((whole, LinkTarget::Internal(body.to_string())));
        return RichText {
            id,
            text: shown,
            runs,
            links,
            images: Vec::new(),
        };
    }
    if matches!(ty, PropertyType::Text | PropertyType::MultiText) {
        if let Some((shown, target)) = address_link(text) {
            let whole = 0..shown.len();
            runs.push((
                whole.clone(),
                InlineStyle {
                    link: true,
                    ..Default::default()
                },
            ));
            links.push((whole, target));
            return RichText {
                id,
                text: shown,
                runs,
                links,
                images: Vec::new(),
            };
        }
    }
    if ty == PropertyType::Tags {
        // Every item of `tags` is a tag whether or not it is written with `#`.
        let whole = 0..text.len();
        runs.push((
            whole.clone(),
            InlineStyle {
                tag: true,
                ..Default::default()
            },
        ));
        links.push((
            whole,
            LinkTarget::Tag(text.trim_start_matches('#').to_string()),
        ));
    } else if let Some(tag) = text.strip_prefix('#') {
        let whole = 0..text.len();
        runs.push((
            whole.clone(),
            InlineStyle {
                tag: true,
                ..Default::default()
            },
        ));
        links.push((whole, LinkTarget::Tag(tag.to_string())));
    }
    RichText {
        id,
        text: text.to_string(),
        runs,
        links,
        images: Vec::new(),
    }
}

/// The link a text value or a list's item is when the whole of it is an
/// address, with the words it shows, as Obsidian 1.15.1 draws it
/// (`link-places.mjs` `p04`, 2026-12-25): anything with a scheme and
/// something after it (`https://…`, `mailto:…`, `tel:…`, `foo:bar`,
/// `C:\x`), a mail address (which goes to `mailto:`), and a Markdown link,
/// which shows its text. Not a value with a space in it, one that only
/// holds an address among other words, `www.…`, a bare domain, nor
/// `javascript:`, `vbscript:` and `data:`.
pub fn address_link(text: &str) -> Option<(String, LinkTarget)> {
    if let Some((shown, dest)) = markdown_link(text) {
        let target = if is_address(dest) {
            LinkTarget::External(dest.to_string())
        } else if scoria_markdown::html::is_vault_destination(dest) {
            LinkTarget::Internal(scoria_markdown::html::percent_decode(dest).into_owned())
        } else {
            return None;
        };
        return Some((shown.to_string(), target));
    }
    if is_address(text) {
        return Some((text.to_string(), LinkTarget::External(text.to_string())));
    }
    is_mail_address(text).then(|| {
        (
            text.to_string(),
            LinkTarget::External(format!("mailto:{text}")),
        )
    })
}

/// What a left press on a value's link does, by Shift and the press's place
/// in a multiple click: `Some(true)` follows the link, `Some(false)` is the
/// link's and does nothing, `None` leaves the press to the cell around it.
///
/// A double click on the link opened it once in Obsidian and opened no
/// field (`link-places.mjs` `p04`, `p05`), so only a click's first press
/// follows: the second would open the address again, and where the first
/// raised the question it would land beside the question and dismiss it.
/// With Shift the press is the cell's, as before.
pub fn link_press(shift: bool, click_count: usize) -> Option<bool> {
    (!shift).then_some(click_count <= 1)
}

/// `[text](destination)` and nothing else.
fn markdown_link(text: &str) -> Option<(&str, &str)> {
    let (shown, dest) = text
        .strip_prefix('[')?
        .strip_suffix(')')?
        .split_once("](")?;
    let plain = |s: &str| !s.is_empty() && !s.contains(['[', ']', '(', ')']);
    (plain(shown) && plain(dest) && !dest.contains(char::is_whitespace)).then_some((shown, dest))
}

/// A scheme, a colon and something after it, with no space anywhere; the
/// three schemes Obsidian leaves as text are not addresses here.
fn is_address(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let named = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    let refused = ["javascript", "vbscript", "data"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s));
    named && !refused && !rest.is_empty() && !text.contains(char::is_whitespace)
}

/// `name@host.tld`: one `@`, and a dot inside what follows it.
fn is_mail_address(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let dotted = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    !name.is_empty()
        && dotted
        && !host.contains('@')
        && !text.contains(|c: char| c.is_whitespace() || c == ':' || c == '/')
}

/// What a wikilink value shows: its alias, or the target without a subpath.
fn wikilink_label(body: &str) -> String {
    if let Some((_, alias)) = body.split_once('|') {
        return alias.to_string();
    }
    body.split_once('#')
        .map(|(target, _)| target)
        .filter(|target| !target.is_empty())
        .unwrap_or(body)
        .to_string()
}

/// The link body of a value that is exactly one wikilink.
fn wikilink_body(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("[[")?.strip_suffix("]]")?;
    if inner.is_empty() || inner.contains("[[") || inner.contains("]]") {
        return None;
    }
    Some(inner)
}

// --------------------------------------------------------------- editing

/// Which half of a row a field edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Key,
    Value,
}

/// The row a field belongs to: one already in the block, or the empty row
/// `markdown:add-metadata-property` opens. Obsidian writes nothing for a new
/// row until it is named, which is why `New` carries no key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Existing(String),
    New,
}

/// The list a value field is editing one item of.
///
/// Obsidian edits a list property as pills, one editable item each, so a
/// field holds a single item and the rest of the list rides along with it. A
/// commit then puts the typed text back in its place instead of re-splitting
/// a joined string, which is the only way an item that contains a comma
/// survives the round trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEdit {
    /// The list as stored, before this edit.
    pub items: Vec<String>,
    /// Which item the field holds. `items.len()` is a fresh item being
    /// appended, which is what a click past the last pill opens.
    pub index: usize,
}

impl ListEdit {
    /// The list with `text` back in the place of the item being edited. An
    /// item typed empty is dropped, the way a pill's remove control drops it;
    /// removing the last item leaves the key with an empty value rather than
    /// a list, which is what Obsidian writes for the gesture (see
    /// [[Specification#Property pills, four open gestures]]):
    /// `tags:\n  - one\n` emptied a pill at a time ends as `tags:\n`, not
    /// `tags: []`, and the key is not deleted. The flow `[]` stays the form
    /// [`render_entry`] gives a value that *is* an empty list, which is how a
    /// vault's own `k: []` survives an edit to another row.
    ///
    /// A Bases list cell writes through this too
    /// ([`crate::bases::edit::add_pill`], [`crate::bases::edit::remove_pill`]):
    /// its pills are the same `multi-select-container` widget.
    pub fn value(&self, text: &str) -> Value {
        let mut items = self.items.clone();
        let typed = text.trim();
        if typed.is_empty() {
            if self.index < items.len() {
                items.remove(self.index);
            }
        } else if let Some(slot) = items.get_mut(self.index) {
            *slot = typed.to_string();
        } else {
            items.push(typed.to_string());
        }
        if items.is_empty() {
            return Value::Empty;
        }
        Value::List(items)
    }
}

/// Where a field's caret was last drawn, in window coordinates. Every clone
/// of the field shares it, so what the renderer's copy records is what the
/// input method is told, whichever surface drew the field.
#[derive(Debug, Clone, Default)]
pub struct CaretBox(Rc<Cell<Option<gpui::Bounds<gpui::Pixels>>>>);

impl CaretBox {
    pub fn get(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.0.get()
    }

    pub fn set(&self, bounds: gpui::Bounds<gpui::Pixels>) {
        self.0.set(Some(bounds));
    }
}

/// Two fields are the same whatever was drawn.
impl PartialEq for CaretBox {
    fn eq(&self, _: &CaretBox) -> bool {
        true
    }
}

/// One properties field being typed into. The editor owns the text while a
/// field is open and turns it into a [`Change`] on commit, so the document
/// only changes once per field rather than on every keystroke.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub target: Target,
    pub part: Part,
    pub text: String,
    /// Byte offset of the caret in `text`.
    pub cursor: usize,
    /// The bytes an open composition of the input method will replace with
    /// its committed text. Any other edit or caret move drops it.
    pub marked: Option<Range<usize>>,
    /// Where the caret was last drawn.
    pub caret: CaretBox,
    /// The text the field opened with. A value nobody typed into writes
    /// nothing: re-reading it would serialize the value again, and
    /// `aliases: [One, "Two, with comma"]` does not survive that round trip.
    was: String,
    /// Set when the field holds one item of a list-shaped value: `text` is
    /// then that item alone, never the whole value.
    pub list: Option<ListEdit>,
}

impl Field {
    pub fn new(target: Target, part: Part, text: impl Into<String>) -> Field {
        let text = text.into();
        let cursor = text.len();
        Field {
            target,
            part,
            was: text.clone(),
            text,
            cursor,
            marked: None,
            caret: CaretBox::default(),
            list: None,
        }
    }

    /// Puts `text` in the field in place of what it holds, the caret after
    /// it: a suggestion taken.
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.cursor = self.text.len();
        self.marked = None;
    }

    /// The text the field opened with: the value as the note holds it.
    pub fn opened_with(&self) -> &str {
        &self.was
    }

    pub fn key(&self) -> Option<&str> {
        match &self.target {
            Target::Existing(k) => Some(k),
            Target::New => None,
        }
    }

    pub fn insert(&mut self, s: &str) {
        self.replace(self.cursor..self.cursor, s);
        self.marked = None;
    }

    /// Puts `s` in the place of `range` with the caret behind it, and says
    /// how many bytes landed.
    fn replace(&mut self, range: Range<usize>, s: &str) -> usize {
        // A newline would break the row; property fields are single line.
        let clean: String = s.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        self.cursor = range.start + clean.len();
        self.text.replace_range(range, &clean);
        clean.len()
    }

    /// Backspace. In the trailing input of a list value this is not a
    /// character delete at all but the first or second half of Obsidian's
    /// two-press pill gesture, so the press reports what it meant and the
    /// caller — which owns the selected pill and can write the file — acts
    /// on it. Everywhere else it takes the character before the caret and
    /// reports [`PillStep::Text`]. `selected` is the pill an earlier press
    /// selected, if any.
    ///
    /// See [`pill_step`] for the gesture itself.
    #[must_use]
    pub fn backspace(&mut self, selected: Option<usize>) -> PillStep {
        self.marked = None;
        match pill_step(self, selected) {
            PillStep::Text => {
                if let Some(prev) = self.prev_boundary() {
                    self.text.replace_range(prev..self.cursor, "");
                    self.cursor = prev;
                }
                PillStep::Text
            }
            step => step,
        }
    }

    pub fn delete(&mut self) {
        self.marked = None;
        if let Some(next) = self.next_boundary() {
            self.text.replace_range(self.cursor..next, "");
        }
    }

    pub fn left(&mut self) {
        self.marked = None;
        if let Some(prev) = self.prev_boundary() {
            self.cursor = prev;
        }
    }

    pub fn right(&mut self) {
        self.marked = None;
        if let Some(next) = self.next_boundary() {
            self.cursor = next;
        }
    }

    pub fn home(&mut self) {
        self.marked = None;
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.marked = None;
        self.cursor = self.text.len();
    }

    fn prev_boundary(&self) -> Option<usize> {
        if self.cursor == 0 {
            return None;
        }
        Some(
            self.text[..self.cursor]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0),
        )
    }

    fn next_boundary(&self) -> Option<usize> {
        if self.cursor >= self.text.len() {
            return None;
        }
        let rest = &self.text[self.cursor..];
        rest.char_indices()
            .nth(1)
            .map(|(i, _)| self.cursor + i)
            .or(Some(self.text.len()))
    }
}

// ------------------------------------------------------------ list items
//
// Obsidian edits a list property one pill at a time, which is the only way an
// item containing a comma survives: a value click lands in the empty input
// after the pills ([`value_field`]) and what is typed there becomes one more
// item, while a click on a pill opens that item alone and its own remove
// control ([`remove_item`]) drops it.

impl crate::inline_field::Composing for Field {
    fn text(&self) -> &str {
        &self.text
    }

    /// These fields have no selection, only a caret.
    fn selection(&self) -> Range<usize> {
        self.cursor..self.cursor
    }

    fn reversed(&self) -> bool {
        false
    }

    fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    fn set_marked(&mut self, marked: Option<Range<usize>>) {
        self.marked = marked;
    }

    fn replace(&mut self, range: Range<usize>, insert: &str) -> usize {
        Field::replace(self, range, insert)
    }

    fn move_to(&mut self, to: usize) {
        let mut to = to.min(self.text.len());
        while !self.text.is_char_boundary(to) {
            to -= 1;
        }
        self.cursor = to;
    }
}

impl Field {
    /// A field on one item of a list-shaped value. An `index` past the last
    /// item opens an empty field that appends.
    pub fn item(key: impl Into<String>, items: Vec<String>, index: usize) -> Field {
        let text = items.get(index).cloned().unwrap_or_default();
        let cursor = text.len();
        Field {
            target: Target::Existing(key.into()),
            part: Part::Value,
            was: text.clone(),
            text,
            cursor,
            marked: None,
            caret: CaretBox::default(),
            list: Some(ListEdit { items, index }),
        }
    }

    /// Which item of a list-shaped value this field holds, if it holds one.
    pub fn item_index(&self) -> Option<usize> {
        self.list.as_ref().map(|list| list.index)
    }
}

impl Field {
    /// The item of `row`'s list this field is typing into, if it is typing
    /// into one of them. The value cell draws the field in that item's
    /// place, so a field on another row, on a key, or on a whole value
    /// belongs nowhere among these pills.
    pub fn item_of(&self, row: &Row) -> Option<usize> {
        if self.part != Part::Value || self.key() != Some(row.key.as_str()) {
            return None;
        }
        self.item_index()
    }
}

impl Row {
    /// Whether the value is edited one item at a time: a list type, or any
    /// type whose stored value is a sequence.
    pub fn is_list_valued(&self) -> bool {
        self.ty.is_list() || matches!(self.value, Display::Pills(_))
    }

    /// Whether the value cell has nothing of its own to draw. An explicitly
    /// empty list (`aliases: []`) is the same state as a key with no value
    /// at all, and the cell draws the one placeholder for both: a cell
    /// holding nothing is a cell with no height, and a cell with no height
    /// takes no click, so the first item could never be typed.
    pub fn is_blank(&self) -> bool {
        match &self.value {
            Display::Empty => true,
            Display::Pills(items) => items.is_empty(),
            _ => false,
        }
    }

    /// A field on the item at `index`, or on a fresh item at the end when
    /// `index` is past the last one.
    pub fn item_field(&self, index: usize) -> Field {
        Field::item(self.key.clone(), self.items.clone(), index)
    }

    /// A field on a fresh item at the end, which is where a click on the
    /// value of a list row lands: Obsidian keeps an empty input after the
    /// pills and focuses that one.
    pub fn append_field(&self) -> Field {
        self.item_field(self.items.len())
    }
}

/// The field a click on a row's value opens: the empty input after the pills
/// for a list-shaped row, the whole value for a scalar. Obsidian puts the
/// caret in that input, and what is typed there is one item however many
/// commas it holds.
pub fn value_field(row: &Row) -> Field {
    if row.is_list_valued() {
        row.append_field()
    } else {
        Field::new(
            Target::Existing(row.key.clone()),
            Part::Value,
            row.edit_text.clone(),
        )
    }
}

/// What a Backspace in a list value means.
///
/// Obsidian takes **two** presses to remove a pill: with the trailing input
/// focused and empty the first moves focus to the last pill and changes
/// nothing, and the second removes that pill and writes the file (see
/// [[Specification#The property pills]]). Repeating walks backwards a pill at
/// a time, and once the list is empty focus is back in the input and further
/// presses do nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillStep {
    /// Not the gesture: the press belongs to the field's own text, and
    /// [`Field::backspace`] has taken the character before the caret.
    Text,
    /// Focus moves to the pill at this index. Nothing is written — this is
    /// the first of the two presses.
    Select(usize),
    /// The selected pill goes, through the same [`remove_item`] change its
    /// own remove control makes. This is the second press.
    Remove(usize),
    /// Nothing left to select: the list is empty and the input has focus, so
    /// the press does nothing at all.
    Nothing,
}

/// What a Backspace means for `field`, given the pill an earlier press
/// selected. The gesture belongs to the trailing input alone: a caret with
/// text before it, and a field opened on an existing pill rather than on the
/// input after them, both take the character.
pub fn pill_step(field: &Field, selected: Option<usize>) -> PillStep {
    let Some(list) = field.list.as_ref() else {
        return PillStep::Text;
    };
    // The trailing input is the item past the last one, and it has to be
    // empty: a half-typed item's Backspace is a character delete, and so is
    // one inside a pill the reader opened to edit.
    if field.cursor > 0 || !field.text.is_empty() || list.index < list.items.len() {
        return PillStep::Text;
    }
    match selected {
        // A pill is already selected, so this is the second press.
        Some(ix) if ix < list.items.len() => PillStep::Remove(ix),
        // The first press selects the last pill, if there is one.
        _ => match list.items.len().checked_sub(1) {
            Some(last) => PillStep::Select(last),
            None => PillStep::Nothing,
        },
    }
}

/// The change a pill's remove control makes: the row's list without the item
/// at `index`. `None` when the row has no such item.
pub fn remove_item(row: &Row, index: usize) -> Option<Change> {
    (index < row.items.len()).then(|| Change::Set {
        key: row.key.clone(),
        value: ListEdit {
            items: row.items.clone(),
            index,
        }
        .value(""),
    })
}

/// What the property menu's Copy puts on the clipboard: the entry as the
/// note writes it and a newline, which is what Obsidian's text flavour holds
/// (`due: 2026-12-07\n`, `list:\n  - a\n  - b\n`).
pub fn copied_text(
    text: &str,
    block: &scoria_formats::properties::Properties,
    key: &str,
) -> Option<String> {
    let entry = block.entries.iter().find(|e| e.key == key)?;
    Some(format!("{}\n", &text[entry.span.clone()]))
}

/// The change the menu's Paste makes: the copied property set, which puts a
/// new key after the last entry. Only a clipboard still holding what Copy or
/// Cut put there is taken: Obsidian pastes its own clipboard format and
/// does nothing with plain text, a line of YAML included.
pub fn paste_change(copied: Option<&str>, clipboard: Option<&str>) -> Option<Change> {
    let copied = copied?;
    if clipboard != Some(copied) {
        return None;
    }
    let note = format!("---\n{copied}---\n");
    let entry = scoria_cache::note_properties(&note)?
        .entries
        .into_iter()
        .next()?;
    Some(Change::Set {
        key: entry.key,
        value: entry.value,
    })
}

/// Whether the field is a row's name with a name in it, new or renamed:
/// the field whose Enter goes on to the row's value, as Obsidian's does.
pub fn names_a_row(field: &Field) -> bool {
    field.part == Part::Key && !field.text.trim().is_empty()
}

/// Where a click at byte `at` of the note lands once a field's commit has
/// changed the properties block: the block was `block` (none on a note
/// without one, where the commit put a new block at the start) and the note
/// went from `before` bytes to `after`. A click past the block moves by
/// what the block grew or shrank; one inside it stays, within the note.
pub fn offset_after_commit(
    at: usize,
    block: Option<Range<usize>>,
    before: usize,
    after: usize,
) -> usize {
    let past = block.is_none_or(|b| at >= b.end);
    let moved = if !past {
        at
    } else if after >= before {
        at + (after - before)
    } else {
        at.saturating_sub(before - after)
    };
    moved.min(after)
}

/// Whether the field is the name of a row being added with nothing in it
/// yet: the field Tab leaves as it is, where Obsidian's Tab does nothing.
pub fn unnamed_new_row(field: &Field) -> bool {
    field.target == Target::New && field.part == Part::Key && field.text.trim().is_empty()
}

/// The field Shift+Tab opens once `field` has been written: the row's other
/// field, the name from a value and the value from the name, which is where
/// Obsidian 1.15.1's focus goes, back and forth for as long as the key is
/// pressed (`open-field-leave.mjs`, `s01`). `rows` are the block's after
/// the write. A value is found by the name its field left, as typed; `None`
/// when no row has it, a name typed empty having removed the row.
pub fn other_part(field: &Field, rows: &[Row]) -> Option<Field> {
    match field.part {
        Part::Key => {
            let key = field.text.trim();
            rows.iter().find(|r| r.key == key).map(value_field)
        }
        Part::Value => {
            let key = field.key()?;
            rows.iter()
                .find(|r| r.key == key)
                .map(|r| Field::new(Target::Existing(r.key.clone()), Part::Key, r.key.clone()))
        }
    }
}

/// Whether writing `field` would give its row the name another row of the
/// note already has, letter for letter: a new row named `status` beside
/// `status`, or `rating` renamed to it. Such a field is left unwritten.
/// Written, the new row's empty value took the place of the other row's
/// (`status: draft` became `status:`), and the rename left two `status`
/// keys, which is a block Obsidian reads no property from ("Map keys must
/// be unique"). A name in another case is another key and is written.
pub fn takes_a_rows_name(field: &Field, rows: &[Row]) -> bool {
    if field.part != Part::Key {
        return false;
    }
    let name = field.text.trim();
    let own = match &field.target {
        Target::New => None,
        Target::Existing(key) => Some(key.as_str()),
    };
    own != Some(name) && rows.iter().any(|r| r.key == name)
}

/// The change a committed field makes, or `None` when it makes none.
///
/// An existing key typed empty removes the property, which is how Obsidian's
/// key field behaves; a new row typed empty is simply abandoned, because
/// nothing was written for it in the first place.
pub fn commit(field: &Field, ty: PropertyType) -> Option<Change> {
    match (&field.target, field.part) {
        (Target::New, _) => {
            let key = field.text.trim();
            (!key.is_empty()).then(|| Change::Set {
                key: key.to_string(),
                value: Value::Empty,
            })
        }
        (Target::Existing(key), Part::Key) => {
            let to = field.text.trim();
            if to.is_empty() {
                Some(Change::Remove { key: key.clone() })
            } else if to == key {
                None
            } else {
                Some(Change::Rename {
                    from: key.clone(),
                    to: to.to_string(),
                })
            }
        }
        // Opening a value and leaving it is not an edit. The round trip
        // through `display`/`parse_as` is lossy for a list -- it splits an
        // item that contains a comma in two -- so an untouched field must not
        // take it.
        (Target::Existing(_), Part::Value) if field.text == field.was => None,
        (Target::Existing(key), Part::Value) => match &field.list {
            // A fresh item left untyped writes nothing, so that opening the
            // value of `tags: a` and clicking away does not rewrite it as a
            // sequence.
            Some(list) if list.index >= list.items.len() && field.text.trim().is_empty() => None,
            // The text is one item, so it goes back whole. Reading it as `ty`
            // would split an item that contains a comma in two.
            Some(list) => Some(Change::Set {
                key: key.clone(),
                value: list.value(&field.text),
            }),
            None => Some(Change::Set {
                key: key.clone(),
                value: Value::parse_as(&field.text, ty),
            }),
        },
    }
}

/// Changing a row's type keeps the text the user already wrote and reads it
/// as the new type, so `3` typed as text becomes the number 3 and a list
/// becomes `a, b` as text.
pub fn retype(row: &Row, ty: PropertyType) -> Change {
    // Between two list types the items carry over as they are; reading the
    // joined text back would split an item that contains a comma.
    let value = if ty.is_list() && !row.items.is_empty() {
        Value::List(row.items.clone())
    } else {
        Value::parse_as(&row.edit_text, ty)
    };
    Change::Set {
        key: row.key.clone(),
        value,
    }
}

/// The key `markdown:add-alias` writes and edits.
pub const ALIASES: &str = "aliases";

/// What `markdown:add-alias` writes before anything is typed: the `aliases`
/// key with no value, when the note has none. A note that has the key --
/// `[]`, a list, a scalar, between other keys -- is left as it is
/// (Obsidian 1.15.0, the 2026-11-09 probe).
pub fn alias_key(rows: &[Row]) -> Option<Change> {
    (!rows.iter().any(|row| row.key == ALIASES)).then(|| Change::Set {
        key: ALIASES.to_string(),
        value: Value::Empty,
    })
}

/// The field `markdown:add-alias` puts the caret in: the empty input after
/// the `aliases` row's pills, where what is typed is appended.
pub fn alias_field(rows: &[Row]) -> Option<Field> {
    rows.iter()
        .find(|row| row.key == ALIASES)
        .map(Row::append_field)
}

/// The buffer edits `changes` make to a note, which is the one write every
/// properties surface ends in -- Live Preview's block, the File properties
/// pane and the reading view's block all commit through the editor, and the
/// editor applies these. Outside the bytes the planner rewrites nothing
/// moves: comments, key order, quoting and indentation stay as they were.
///
/// `text` is an editor buffer's text, `\n`-ended and without the BOM (the
/// buffer puts the file's own line endings and BOM back when it is saved),
/// so a block made for a note with none is written with `\n` whatever the
/// file uses. Writing the file's `\r\n` here would come back on save as
/// `\r\r\n`.
pub fn buffer_edits(text: &str, changes: &[Change]) -> Option<Vec<(Range<usize>, String)>> {
    match scoria_cache::note_properties(text) {
        // No block yet: a new property creates one above the body.
        None => match changes.first() {
            Some(Change::Set { key, value }) => Some(vec![(
                0..0,
                scoria_formats::properties::new_block(key, value, "\n"),
            )]),
            _ => None,
        },
        Some(block) => scoria_formats::properties::plan(text, &block, changes).map(|edits| {
            edits
                .into_iter()
                .map(|e| (e.start..e.end, e.text))
                .collect()
        }),
    }
}

/// Every property of the block removed, for `markdown:clear-metadata-properties`.
/// [`plan`](scoria_formats::properties::plan) turns a full set of removals into
/// one edit that takes the fences with it.
pub fn clear_all(entries: &[scoria_formats::properties::Property]) -> Vec<Change> {
    entries
        .iter()
        .map(|p| Change::Remove { key: p.key.clone() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_formats::properties::{type_of, Property};

    fn prop(key: &str, value: Value) -> Property {
        Property {
            key: key.to_string(),
            value,
            span: 0..0,
            key_span: 0..0,
        }
    }

    /// A click into the note's text commits the open field first, and the
    /// click then lands on the character it was aimed at: `aut` typed into
    /// a new row and a click on the body wrote `aut:` and left the caret in
    /// the body (Obsidian 1.15.1, `clickAwayTyped`).
    #[test]
    fn a_click_past_the_block_moves_with_what_a_commit_wrote() {
        let before = "---\nstatus: draft\n---\nBody line\n";
        let block = scoria_cache::note_properties(before).unwrap().block;
        let at = before.find("line").unwrap();
        let change = commit(
            &Field::new(Target::New, Part::Key, "aut"),
            PropertyType::Text,
        );
        let mut after = before.to_string();
        for (range, text) in buffer_edits(before, &[change.unwrap()]).unwrap() {
            after.replace_range(range, &text);
        }
        assert_eq!(after, "---\nstatus: draft\naut:\n---\nBody line\n");
        let moved = offset_after_commit(at, Some(block.clone()), before.len(), after.len());
        assert_eq!(&after[moved..moved + 4], "line");
        // A commit that wrote nothing moves nothing.
        assert_eq!(
            offset_after_commit(at, Some(block.clone()), before.len(), before.len()),
            at
        );
        // A key removed shrinks the block.
        assert_eq!(
            offset_after_commit(at, Some(block.clone()), before.len(), before.len() - 14),
            at - 14
        );
        // A note with no block gets one above the click.
        assert_eq!(offset_after_commit(2, None, 10, 24), 16);
        // Inside the block (the source drawn under "source") it stays, in
        // the note.
        assert_eq!(
            offset_after_commit(5, Some(block), before.len(), after.len()),
            5
        );
        assert_eq!(offset_after_commit(9, Some(0..20), 30, 4), 4);
    }

    /// Tab on the empty name of a row being added leaves it be
    /// (`tabOnOpening`); a name, a rename emptied and a value are Tab's.
    #[test]
    fn only_a_new_rows_empty_name_is_unnamed() {
        assert!(unnamed_new_row(&Field::new(Target::New, Part::Key, "")));
        assert!(unnamed_new_row(&Field::new(Target::New, Part::Key, "  ")));
        assert!(!unnamed_new_row(&Field::new(Target::New, Part::Key, "a")));
        let key = Target::Existing("status".into());
        assert!(!unnamed_new_row(&Field::new(key.clone(), Part::Key, "")));
        assert!(!unnamed_new_row(&Field::new(key, Part::Value, "")));
    }

    #[test]
    fn a_scalar_row_carries_its_edit_text() {
        let mut id = 0;
        let rows = rows(
            &[prop("title", Value::Text("Hi".into()))],
            |_| PropertyType::Text,
            &mut id,
        );
        assert_eq!(rows[0].key, "title");
        assert_eq!(rows[0].edit_text, "Hi");
        assert!(!rows[0].mismatched);
        assert!(matches!(&rows[0].value, Display::Scalar(t) if t.text == "Hi"));
    }

    #[test]
    fn a_list_row_becomes_one_pill_per_item() {
        let mut id = 0;
        let rows = rows(
            &[prop("tags", Value::List(vec!["one".into(), "two".into()]))],
            |_| PropertyType::Tags,
            &mut id,
        );
        let Display::Pills(pills) = &rows[0].value else {
            panic!("expected pills, got {:?}", rows[0].value);
        };
        assert_eq!(pills.len(), 2);
        assert_eq!(pills[0].text, "one");
        // Every tag item is clickable even written without `#`.
        assert_eq!(pills[0].links[0].1, LinkTarget::Tag("one".into()));
        // The items ride along as stored, which is what an item field edits.
        assert_eq!(rows[0].items, ["one", "two"]);
        // The edit field joins them the way a field shows a list.
        assert_eq!(rows[0].edit_text, "one, two");
    }

    #[test]
    fn a_hash_in_a_tag_item_is_not_doubled() {
        let mut id = 0;
        let t = value_text("#a/b", PropertyType::Tags, &mut id);
        assert_eq!(t.links[0].1, LinkTarget::Tag("a/b".into()));
    }

    #[test]
    fn a_wikilink_value_shows_the_link_not_the_brackets() {
        let mut id = 0;
        let t = value_text("[[Target]]", PropertyType::Text, &mut id);
        assert_eq!(t.text, "Target");
        assert_eq!(t.links.len(), 1);
        assert_eq!(t.links[0].1, LinkTarget::Internal("Target".into()));
        assert_eq!(t.links[0].0, 0..t.text.len());
        assert!(t.runs[0].1.link);
    }

    /// Which values Obsidian 1.15.1 draws as a link (`link-places.mjs`
    /// `p04`), and where each goes.
    #[test]
    fn a_value_that_is_an_address_is_a_link() {
        let external = |s: &str| Some((s.to_string(), LinkTarget::External(s.to_string())));
        for address in [
            "https://example.invalid/p",
            "http://example.invalid/",
            "HTTPS://example.invalid/UP",
            "mailto:a@example.invalid",
            "foo:bar",
            "file:///tmp/nothing",
            "obsidian://open?file=Other",
            "tel:+123",
            "about:blank",
            "C:\\x.exe",
            "key:value",
            "a:b",
        ] {
            assert_eq!(address_link(address), external(address), "{address}");
        }
        for text in [
            "www.example.invalid",
            "example.invalid",
            "see https://example.invalid/in here",
            "https://example.invalid/a b",
            " https://example.invalid/lead",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "vbscript:x",
            "data:text/plain,hi",
            "1foo:bar",
            "http:",
            "a@b",
            "plain words",
            "",
        ] {
            assert_eq!(address_link(text), None, "{text}");
        }
        assert_eq!(
            address_link("a@example.invalid"),
            Some((
                "a@example.invalid".into(),
                LinkTarget::External("mailto:a@example.invalid".into())
            ))
        );
        // A Markdown link shows its text.
        assert_eq!(
            address_link("[t](https://example.invalid/md)"),
            Some((
                "t".into(),
                LinkTarget::External("https://example.invalid/md".into())
            ))
        );
        assert_eq!(
            address_link("[t](My%20note.md)"),
            Some(("t".into(), LinkTarget::Internal("My note.md".into())))
        );

        let mut id = PROPERTY_ID_BASE;
        let t = value_text("https://example.invalid/p", PropertyType::Text, &mut id);
        assert_eq!(t.links.len(), 1);
        assert!(t.runs[0].1.link);
        let pill = value_text("mailto:a@example.invalid", PropertyType::MultiText, &mut id);
        assert_eq!(pill.links.len(), 1);
        // A number or a date is a field, and a tag stays a tag.
        assert!(value_text("a:b", PropertyType::Number, &mut id)
            .links
            .is_empty());
        let tag = value_text("a:b", PropertyType::Tags, &mut id);
        assert_eq!(tag.links[0].1, LinkTarget::Tag("a:b".into()));
    }

    /// A double click on a value's link follows it once: its second press
    /// is taken and does nothing, and a Shift press is the cell's.
    #[test]
    fn only_the_first_press_of_a_click_follows_a_values_link() {
        assert_eq!(link_press(false, 1), Some(true));
        assert_eq!(link_press(false, 2), Some(false));
        assert_eq!(link_press(false, 3), Some(false));
        assert_eq!(link_press(true, 1), None);
        assert_eq!(link_press(true, 2), None);
    }

    #[test]
    fn a_wikilink_shows_its_alias_and_drops_a_subpath() {
        let mut id = 0;
        let aliased = value_text("[[Target|shown]]", PropertyType::Text, &mut id);
        assert_eq!(aliased.text, "shown");
        // The whole body still resolves the link, subpath included.
        assert_eq!(
            aliased.links[0].1,
            LinkTarget::Internal("Target|shown".into())
        );
        let heading = value_text("[[Target#Section]]", PropertyType::Text, &mut id);
        assert_eq!(heading.text, "Target");
        assert_eq!(
            heading.links[0].1,
            LinkTarget::Internal("Target#Section".into())
        );
        // A self link to a heading keeps its text, having no target.
        let own = value_text("[[#Section]]", PropertyType::Text, &mut id);
        assert_eq!(own.text, "#Section");
    }

    #[test]
    fn a_plain_value_has_no_runs() {
        let mut id = 0;
        // Emphasis is not rendered in a property value.
        let t = value_text("*not italic* and `not code`", PropertyType::Text, &mut id);
        assert!(t.runs.is_empty());
        assert!(t.links.is_empty());
    }

    #[test]
    fn a_tag_in_a_text_value_is_still_clickable() {
        let mut id = 0;
        let t = value_text("#project", PropertyType::Text, &mut id);
        assert_eq!(t.links[0].1, LinkTarget::Tag("project".into()));
    }

    #[test]
    fn a_checkbox_row_draws_a_box_and_an_empty_value_draws_nothing() {
        let mut id = 0;
        let rows = rows(
            &[
                prop("done", Value::Checkbox(true)),
                prop("blank", Value::Empty),
            ],
            |k| {
                if k == "done" {
                    PropertyType::Checkbox
                } else {
                    PropertyType::Text
                }
            },
            &mut id,
        );
        assert_eq!(rows[0].value, Display::Checkbox(true));
        assert_eq!(rows[1].value, Display::Empty);
        assert_eq!(rows[1].edit_text, "");
    }

    #[test]
    fn a_value_that_does_not_fit_its_type_is_marked() {
        let mut id = 0;
        let rows = rows(
            &[prop("count", Value::Text("abc".into()))],
            |_| PropertyType::Number,
            &mut id,
        );
        assert!(rows[0].mismatched);
        // The text is kept as typed rather than thrown away.
        assert_eq!(rows[0].edit_text, "abc");
    }

    #[test]
    fn a_nested_mapping_is_shown_but_marked() {
        let mut id = 0;
        let rows = rows(
            &[prop("nested", Value::Other("nested:\n  k: v".into()))],
            |_| PropertyType::Text,
            &mut id,
        );
        assert!(rows[0].mismatched);
    }

    #[test]
    fn every_rich_text_gets_a_distinct_id() {
        let mut id = 0;
        let rows = rows(
            &[
                prop("a", Value::Text("x".into())),
                prop("b", Value::List(vec!["p".into(), "q".into()])),
            ],
            |k| {
                if k == "b" {
                    PropertyType::MultiText
                } else {
                    PropertyType::Text
                }
            },
            &mut id,
        );
        let mut seen = Vec::new();
        for r in &rows {
            match &r.value {
                Display::Scalar(t) => seen.push(t.id),
                Display::Pills(ps) => seen.extend(ps.iter().map(|p| p.id)),
                _ => {}
            }
        }
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), seen.len(), "ids repeated: {seen:?}");
    }

    // ------------------------------------------------------------ editing

    #[test]
    fn a_field_types_moves_and_deletes_by_character() {
        let mut f = Field::new(Target::Existing("k".into()), Part::Value, "ab");
        assert_eq!(f.cursor, 2);
        f.insert("c");
        assert_eq!((f.text.as_str(), f.cursor), ("abc", 3));
        f.left();
        f.insert("X");
        assert_eq!((f.text.as_str(), f.cursor), ("abXc", 3));
        assert_eq!(f.backspace(None), PillStep::Text);
        assert_eq!((f.text.as_str(), f.cursor), ("abc", 2));
        f.delete();
        assert_eq!((f.text.as_str(), f.cursor), ("ab", 2));
        f.home();
        assert_eq!(f.cursor, 0);
        // A scalar value has no pills behind it, so there is nothing for the
        // caret to step out into: the press is still a character delete, and
        // with nothing before the caret it takes nothing.
        assert_eq!(f.backspace(None), PillStep::Text);
        assert_eq!(
            f.text, "ab",
            "backspace at the start of a scalar field does nothing"
        );
        f.end();
        f.delete();
        assert_eq!(f.text, "ab", "delete at the end does nothing");
    }

    #[test]
    fn a_field_steps_over_whole_characters() {
        let mut f = Field::new(Target::New, Part::Key, "Ä✓");
        f.left();
        assert_eq!(f.cursor, 2, "caret sits before the ✓, not inside it");
        assert_eq!(f.backspace(None), PillStep::Text);
        assert_eq!(f.text, "✓");
    }

    #[test]
    fn a_field_never_takes_a_newline() {
        let mut f = Field::new(Target::New, Part::Key, "");
        f.insert("a\nb\r\nc");
        assert_eq!(f.text, "abc");
    }

    #[test]
    fn committing_a_value_reads_it_as_the_rows_type() {
        // Each field is typed into: a value nobody changed commits nothing.
        let mut f = Field::new(Target::Existing("n".into()), Part::Value, "4");
        f.insert("2");
        assert_eq!(
            commit(&f, PropertyType::Number),
            Some(Change::Set {
                key: "n".into(),
                value: Value::Number(42.0)
            })
        );
        assert_eq!(
            commit(&f, PropertyType::Text),
            Some(Change::Set {
                key: "n".into(),
                value: Value::Text("42".into())
            })
        );
        let mut list = Field::new(Target::Existing("tags".into()), Part::Value, "a,");
        list.insert(" b");
        assert_eq!(
            commit(&list, PropertyType::Tags),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["a".into(), "b".into()])
            })
        );
    }

    #[test]
    fn committing_a_key_renames_and_an_empty_key_removes() {
        let same = Field::new(Target::Existing("k".into()), Part::Key, "k");
        assert_eq!(commit(&same, PropertyType::Text), None);
        let renamed = Field::new(Target::Existing("k".into()), Part::Key, " new ");
        assert_eq!(
            commit(&renamed, PropertyType::Text),
            Some(Change::Rename {
                from: "k".into(),
                to: "new".into()
            })
        );
        let cleared = Field::new(Target::Existing("k".into()), Part::Key, "   ");
        assert_eq!(
            commit(&cleared, PropertyType::Text),
            Some(Change::Remove { key: "k".into() })
        );
    }

    #[test]
    fn a_new_row_writes_nothing_until_it_is_named() {
        let blank = Field::new(Target::New, Part::Key, "");
        assert_eq!(commit(&blank, PropertyType::Text), None);
        let named = Field::new(Target::New, Part::Key, "fresh");
        assert_eq!(
            commit(&named, PropertyType::Text),
            Some(Change::Set {
                key: "fresh".into(),
                value: Value::Empty
            })
        );
    }

    #[test]
    fn retyping_rereads_the_text_the_row_already_shows() {
        let mut id = 0;
        let scalar = rows(
            &[prop("n", Value::Text("3".into()))],
            |_| PropertyType::Text,
            &mut id,
        );
        assert_eq!(
            retype(&scalar[0], PropertyType::Number),
            Change::Set {
                key: "n".into(),
                value: Value::Number(3.0)
            }
        );
        let mut id = 0;
        let listed = rows(
            &[prop("l", Value::List(vec!["a".into(), "b".into()]))],
            |_| PropertyType::MultiText,
            &mut id,
        );
        assert_eq!(
            retype(&listed[0], PropertyType::Text),
            Change::Set {
                key: "l".into(),
                value: Value::Text("a, b".into())
            }
        );
    }

    #[test]
    fn clearing_removes_every_property() {
        let entries = [
            prop("a", Value::Number(1.0)),
            prop("b", Value::Text("x".into())),
        ];
        assert_eq!(
            clear_all(&entries),
            vec![
                Change::Remove { key: "a".into() },
                Change::Remove { key: "b".into() }
            ]
        );
    }

    // -------------------------------------------------------- list items

    /// The ranges `scoria_markdown::extract_frontmatter` would report for a
    /// note that starts with a properties block.
    fn block_ranges(text: &str) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let close = text.find("\n---\n").expect("closing fence");
        (4..close + 1, 0..close + 5)
    }

    fn parse_block(text: &str) -> scoria_formats::properties::Properties {
        let (yaml, block) = block_ranges(text);
        scoria_formats::properties::parse(text, yaml, block)
    }

    fn list_row(text: &str, ty: PropertyType) -> Row {
        let mut id = 0;
        rows(&parse_block(text).entries, |_| ty, &mut id)
            .pop()
            .expect("one row")
    }

    #[test]
    fn an_item_field_holds_one_item_and_puts_it_back_whole() {
        let row = list_row(
            "---\naliases:\n  - One\n  - Smith, John\n---\n\nbody\n",
            PropertyType::Aliases,
        );
        assert!(row.is_list_valued());
        let mut f = row.item_field(1);
        assert_eq!(f.text, "Smith, John", "the field holds the item alone");
        assert_eq!(f.item_index(), Some(1));
        f.insert(" Jr.");
        assert_eq!(
            commit(&f, PropertyType::Aliases),
            Some(Change::Set {
                key: "aliases".into(),
                // The comma stays inside the item instead of splitting it.
                value: Value::List(vec!["One".into(), "Smith, John Jr.".into()])
            })
        );
    }

    #[test]
    fn an_item_field_belongs_to_the_value_cell_of_its_own_row() {
        let row = list_row(
            "---\naliases:\n  - One\n  - Two\ntags:\n  - a\n---\n\nbody\n",
            PropertyType::Aliases,
        );
        assert_eq!(row.key, "tags", "the last row of the block");
        // The pill the field stands in for, and the empty input after the
        // last pill, are the two places the value cell draws it.
        assert_eq!(row.item_field(0).item_of(&row), Some(0));
        assert_eq!(row.append_field().item_of(&row), Some(1));
        // A field on another row, on a key, or on the whole value belongs
        // nowhere among these pills.
        let other = Field::item("aliases", vec!["One".into()], 0);
        assert_eq!(other.item_of(&row), None);
        let key = Field::new(Target::Existing("tags".into()), Part::Key, "tags");
        assert_eq!(key.item_of(&row), None);
        let whole = Field::new(Target::Existing("tags".into()), Part::Value, "a");
        assert_eq!(whole.item_of(&row), None);
        assert_eq!(Field::new(Target::New, Part::Key, "").item_of(&row), None);
    }

    #[test]
    fn a_typed_comma_survives_the_write_and_reads_back_as_one_item() {
        let text = "---\naliases:\n  - One\n---\n\nbody\n";
        let props = parse_block(text);
        let mut id = 0;
        let row = rows(&props.entries, |_| PropertyType::Aliases, &mut id)
            .pop()
            .unwrap();
        let mut f = row.append_field();
        f.insert("Smith, John");
        let change = commit(&f, PropertyType::Aliases).expect("a change");
        let edits = scoria_formats::properties::plan(text, &props, &[change]).expect("edits");
        let out = scoria_formats::properties::apply(text, &edits);
        assert_eq!(
            out,
            "---\naliases:\n  - One\n  - Smith, John\n---\n\nbody\n"
        );
        // What the writer wrote reads back as the one item that was typed.
        assert_eq!(
            parse_block(&out).entries[0].value,
            Value::List(vec!["One".into(), "Smith, John".into()])
        );
    }

    #[test]
    fn an_item_typed_empty_is_dropped_and_an_untyped_one_writes_nothing() {
        let row = list_row(
            "---\ntags:\n  - one\n  - two\n---\n\nbody\n",
            PropertyType::Tags,
        );
        let mut f = row.item_field(0);
        f.home();
        for _ in 0..3 {
            f.delete();
        }
        assert_eq!(
            commit(&f, PropertyType::Tags),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["two".into()])
            })
        );
        // Opening the empty input after the pills and leaving it is not an
        // edit, so a scalar `tags: a` is not rewritten as a sequence.
        let scalar = list_row("---\ntags: a\n---\n\nbody\n", PropertyType::Tags);
        assert_eq!(scalar.items, ["a"]);
        assert_eq!(commit(&scalar.append_field(), PropertyType::Tags), None);
    }

    #[test]
    fn a_pills_remove_control_drops_that_item_only() {
        let row = list_row(
            "---\ntags:\n  - one\n  - Smith, John\n  - three\n---\n\nbody\n",
            PropertyType::Tags,
        );
        assert_eq!(
            remove_item(&row, 1),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["one".into(), "three".into()])
            })
        );
        // The last item removed leaves the key with an empty value, which is
        // what Obsidian writes for this gesture -- `tags:`, not `tags: []`.
        let single = list_row("---\ntags:\n  - one\n---\n\nbody\n", PropertyType::Tags);
        assert_eq!(
            remove_item(&single, 0),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::Empty
            })
        );
        assert_eq!(remove_item(&single, 1), None);
    }

    /// The reading view's remove control reaches the editor by way of the
    /// workspace and plans [`remove_item`] against the note as it stands,
    /// with the vault's assigned types: the bytes written are the item's
    /// line and nothing else, so a BOM and CRLF endings come through
    /// untouched and the other properties are not rewritten.
    #[test]
    fn a_pill_removed_in_the_reading_view_rewrites_only_its_line() {
        let text =
            "\u{feff}---\r\ntitle: Hi\r\ntags:\r\n  - one\r\n  - two\r\n  - three\r\n---\r\nbody\r\n";
        let props = scoria_cache::note_properties(text).expect("a block");
        let types = PropertyTypes::default();
        let mut id = 0;
        let rows = rows(
            &props.entries,
            |key| type_of(key, &props.entries, &types),
            &mut id,
        );
        let row = rows.iter().find(|r| r.key == "tags").expect("the tags row");
        let change = remove_item(row, 1).expect("the second pill");
        let mut edits = scoria_formats::properties::plan(text, &props, &[change]).expect("a plan");
        edits.sort_by_key(|e| e.start);
        let mut out = text.to_string();
        for e in edits.into_iter().rev() {
            out.replace_range(e.start..e.end, &e.text);
        }
        assert_eq!(
            out,
            "\u{feff}---\r\ntitle: Hi\r\ntags:\r\n  - one\r\n  - three\r\n---\r\nbody\r\n"
        );
    }

    /// `changes` planned against the note and applied to its bytes, which is
    /// what the editor does with a committed field or a removed pill.
    fn apply(text: &mut String, changes: &[Change]) {
        let block = parse_block(text);
        let mut edits = scoria_formats::properties::plan(text, &block, changes).expect("a plan");
        edits.sort_by_key(|e| e.start);
        for e in edits.into_iter().rev() {
            text.replace_range(e.start..e.end, &e.text);
        }
    }

    /// One Backspace in the trailing input of `ty`'s list, driven the way the
    /// editor drives it: the step decides, a removal goes through
    /// [`remove_item`] and the planner, and the input is rebuilt from the row
    /// as it then stands — the old field's snapshot of the items is stale
    /// and committing it would write the removed item back.
    fn press_backspace(
        text: &mut String,
        ty: PropertyType,
        selected: &mut Option<usize>,
    ) -> PillStep {
        let row = list_row(text, ty);
        let mut field = row.append_field();
        let step = field.backspace(*selected);
        match step {
            PillStep::Select(ix) => *selected = Some(ix),
            PillStep::Remove(ix) => {
                *selected = None;
                let change = remove_item(&row, ix).expect("the selected pill is in the list");
                apply(text, &[change]);
            }
            PillStep::Text | PillStep::Nothing => *selected = None,
        }
        step
    }

    /// Obsidian's two-press Backspace: the first press selects the last pill
    /// and writes nothing, the second removes it, and repeating walks
    /// backwards a pill at a time.
    #[test]
    fn a_backspace_in_the_input_selects_a_pill_before_it_removes_it() {
        let start = "---\ntags:\n  - one\n  - two\n---\n\nbody\n";
        let mut text = start.to_string();
        let mut selected = None;

        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Select(1),
            "the first press takes the last pill"
        );
        assert_eq!(selected, Some(1));
        assert_eq!(text, start, "and changes nothing in the file");

        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Remove(1),
            "the second press removes the selected pill"
        );
        assert_eq!(text, "---\ntags:\n  - one\n---\n\nbody\n");
        assert_eq!(selected, None, "focus is back in the input");

        // Walking backwards: the same two presses take the pill before it.
        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Select(0)
        );
        assert_eq!(text, "---\ntags:\n  - one\n---\n\nbody\n");
        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Remove(0)
        );
    }

    /// The end of the walk: the key stays, with an empty value — `tags:`,
    /// not `tags: []` and not a removed key — and further presses do
    /// nothing at all.
    #[test]
    fn the_last_pill_removed_leaves_the_key_with_an_empty_value() {
        let mut text = "---\ntags:\n  - one\n---\n\nbody\n".to_string();
        let mut selected = None;
        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Select(0)
        );
        assert_eq!(
            press_backspace(&mut text, PropertyType::Tags, &mut selected),
            PillStep::Remove(0)
        );
        assert_eq!(text, "---\ntags:\n---\n\nbody\n");
        let block = parse_block(&text);
        assert_eq!(block.entries.len(), 1, "the key is not deleted");
        assert_eq!(block.entries[0].key, "tags");
        assert_eq!(block.entries[0].value, Value::Empty);

        // The list is empty, so the input keeps focus and the press does
        // nothing however often it is pressed.
        for _ in 0..3 {
            assert_eq!(
                press_backspace(&mut text, PropertyType::Tags, &mut selected),
                PillStep::Nothing
            );
            assert_eq!(selected, None);
            assert_eq!(text, "---\ntags:\n---\n\nbody\n");
        }
    }

    /// The gesture belongs to the empty trailing input alone: with something
    /// typed into it, and inside a pill opened for editing, Backspace is the
    /// character delete it always was.
    #[test]
    fn a_backspace_with_text_in_hand_is_still_a_character_delete() {
        let row = list_row("---\ntags:\n  - one\n---\n\nbody\n", PropertyType::Tags);

        let mut typed = row.append_field();
        typed.insert("two");
        assert_eq!(typed.backspace(None), PillStep::Text);
        assert_eq!(typed.text, "tw");
        assert_eq!(pill_step(&typed, None), PillStep::Text);

        // A pill the reader opened holds its item, and emptying it is not
        // the input's gesture: the spec settles the input only.
        let mut pill = row.item_field(0);
        for _ in 0..3 {
            assert_eq!(pill.backspace(None), PillStep::Text);
        }
        assert_eq!(pill.text, "");
        assert_eq!(pill.backspace(None), PillStep::Text);
    }

    #[test]
    fn a_whole_value_field_still_reads_a_list_as_typed() {
        // Without an item, a value field is the scalar path it always was.
        let mut f = Field::new(Target::Existing("tags".into()), Part::Value, "a");
        assert_eq!(f.item_index(), None);
        f.insert(", b");
        assert_eq!(
            commit(&f, PropertyType::Tags),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["a".into(), "b".into()])
            })
        );
    }

    #[test]
    fn a_value_click_on_a_list_opens_the_input_after_the_pills() {
        let row = list_row(
            "---\naliases:\n  - One\n  - Two\n---\n\nbody\n",
            PropertyType::Aliases,
        );
        let mut f = value_field(&row);
        assert_eq!(
            f.text, "",
            "the caret lands in the empty input, not in the pills"
        );
        assert_eq!(f.item_index(), Some(2));
        f.insert("Smith, John");
        assert_eq!(
            commit(&f, PropertyType::Aliases),
            Some(Change::Set {
                key: "aliases".into(),
                value: Value::List(vec!["One".into(), "Two".into(), "Smith, John".into()])
            })
        );
        // A scalar row opens on its whole value, as it always did.
        let scalar = list_row("---\ntitle: Hi\n---\n\nbody\n", PropertyType::Text);
        let s = value_field(&scalar);
        assert_eq!(s.text, "Hi");
        assert_eq!(s.item_index(), None);
    }

    /// A list row with nothing in it yet is still edited one item at a
    /// time: the cell has no pills to click, so Live Preview opens the
    /// input that follows them and the first thing typed becomes item 0,
    /// commas and all.
    #[test]
    fn an_empty_list_row_opens_an_item_field_not_a_whole_value() {
        let row = list_row("---\ntags:\n---\n\nbody\n", PropertyType::Tags);
        assert!(row.items.is_empty());
        assert!(matches!(row.value, Display::Empty));
        assert!(
            row.is_list_valued(),
            "a list type with no items is still edited as a list"
        );
        let mut f = value_field(&row);
        assert_eq!(f.item_index(), Some(0));
        f.insert("Smith, John");
        assert_eq!(
            commit(&f, PropertyType::Tags),
            Some(Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["Smith, John".into()])
            })
        );
    }

    /// `k: []` is the form Obsidian writes for a list with no items, and it
    /// reads as blank: the cell draws the placeholder a missing value draws,
    /// which is what gives it the height a click needs, and the click opens
    /// the field for item 0.
    #[test]
    fn an_explicitly_empty_list_is_blank_and_takes_a_first_item() {
        for text in [
            "---\naliases: []\n---\n\nbody\n",
            "---\naliases:\n---\n\nbody\n",
        ] {
            let row = list_row(text, PropertyType::Aliases);
            assert!(row.items.is_empty());
            assert!(row.is_blank(), "{text:?} draws no value of its own");
            assert!(row.is_list_valued());
            let mut f = value_field(&row);
            assert_eq!(f.item_index(), Some(0));
            f.insert("Zed");
            assert_eq!(
                commit(&f, PropertyType::Aliases),
                Some(Change::Set {
                    key: "aliases".into(),
                    value: Value::List(vec!["Zed".into()])
                })
            );
        }
        // A key with no type of its own infers `MultiText` from `[]`, so it
        // is the same blank list rather than an empty scalar.
        let mut id = 0;
        let entries = parse_block("---\nstuff: []\n---\n\nbody\n").entries;
        let row = rows(
            &entries,
            |k| type_of(k, &entries, &PropertyTypes::default()),
            &mut id,
        )
        .pop()
        .expect("one row");
        assert_eq!(row.ty, PropertyType::MultiText);
        assert!(row.is_blank());
    }

    /// A list that does hold something is not blank, however little that is:
    /// its pills are the click targets, and the cell draws them.
    #[test]
    fn a_list_holding_an_empty_item_is_not_blank() {
        for text in [
            "---\naliases: [\"\"]\n---\n\nbody\n",
            "---\naliases:\n  - One\n---\n\nbody\n",
        ] {
            let row = list_row(text, PropertyType::Aliases);
            assert_eq!(row.items.len(), 1, "{text:?}");
            assert!(!row.is_blank(), "{text:?} has a pill to draw");
        }
        let scalar = list_row("---\ntitle: Hi\n---\n\nbody\n", PropertyType::Text);
        assert!(!scalar.is_blank());
    }

    #[test]
    fn a_value_field_nobody_typed_into_writes_nothing() {
        // Opening this value and closing it used to rewrite the file as
        // `- One` / `- Two` / `- with comma`.
        let row = list_row(
            "---\naliases:\n  - One\n  - \"Two, with comma\"\n---\n\nbody\n",
            PropertyType::Aliases,
        );
        assert_eq!(row.items, ["One", "Two, with comma"]);
        assert_eq!(row.edit_text, "One, Two, with comma");
        let whole = Field::new(
            Target::Existing(row.key.clone()),
            Part::Value,
            row.edit_text.clone(),
        );
        assert_eq!(commit(&whole, PropertyType::Aliases), None);
        // Nor does opening one pill, or the input after them, and leaving.
        assert_eq!(commit(&row.item_field(1), PropertyType::Aliases), None);
        assert_eq!(commit(&value_field(&row), PropertyType::Aliases), None);
        // A scalar whose stored form is not its display form is just as
        // untouchable: the vault is the source of truth.
        let nested = {
            let mut id = 0;
            rows(
                &[prop("nested", Value::Other("nested:\n  k: v".into()))],
                |_| PropertyType::Text,
                &mut id,
            )
            .pop()
            .unwrap()
        };
        assert_eq!(commit(&value_field(&nested), PropertyType::Text), None);
    }

    #[test]
    fn retyping_between_two_list_types_keeps_an_item_whole() {
        let row = list_row(
            "---\ntags:\n  - Smith, John\n---\n\nbody\n",
            PropertyType::Tags,
        );
        assert_eq!(
            retype(&row, PropertyType::MultiText),
            Change::Set {
                key: "tags".into(),
                value: Value::List(vec!["Smith, John".into()])
            }
        );
        // To a scalar it is still the joined text the row shows.
        assert_eq!(
            retype(&row, PropertyType::Text),
            Change::Set {
                key: "tags".into(),
                value: Value::Text("Smith, John".into())
            }
        );
    }

    // ------------------------------------------------- markdown:add-alias
    //
    // The bytes are the 2026-11-09 probe's (`panes-workspaces-headings.json`,
    // key `al`): the seed, the file right after the command, and the file
    // after `NewAlias` and Enter. The steps are the editor's own: the key
    // change through `alias_key`, the field from `alias_field`, the commit
    // through `commit`, each written the way `apply_property_changes` writes
    // it (a new block above a note with none, `plan` otherwise).

    fn note_rows(text: &str) -> Vec<Row> {
        let Some(block) = scoria_cache::note_properties(text) else {
            return Vec::new();
        };
        let mut id = 0;
        rows(
            &block.entries,
            |k| type_of(k, &block.entries, &PropertyTypes::default()),
            &mut id,
        )
    }

    fn write(text: &str, change: &Change) -> String {
        match scoria_cache::note_properties(text) {
            None => match change {
                Change::Set { key, value } => format!(
                    "{}{text}",
                    scoria_formats::properties::new_block(key, value, "\n")
                ),
                _ => text.to_string(),
            },
            Some(block) => {
                match scoria_formats::properties::plan(text, &block, std::slice::from_ref(change)) {
                    Some(edits) => scoria_formats::properties::apply(text, &edits),
                    None => text.to_string(),
                }
            }
        }
    }

    /// The note after the command, and after `typed` and Enter.
    fn add_alias(seed: &str, typed: &str) -> (String, String) {
        let after_run = match alias_key(&note_rows(seed)) {
            Some(change) => write(seed, &change),
            None => seed.to_string(),
        };
        let mut field = alias_field(&note_rows(&after_run)).expect("the aliases row");
        assert_eq!(field.text, "", "the caret is in the empty input");
        field.insert(typed);
        let after_enter = match commit(&field, PropertyType::Aliases) {
            Some(change) => write(&after_run, &change),
            None => after_run.clone(),
        };
        (after_run, after_enter)
    }

    #[test]
    fn add_alias_writes_the_whole_block_over_a_note_with_none() {
        let (run, enter) = add_alias("Body only.\n", "NewAlias");
        assert_eq!(run, "---\naliases:\n---\nBody only.\n");
        assert_eq!(enter, "---\naliases:\n  - NewAlias\n---\nBody only.\n");
    }

    #[test]
    fn add_alias_appends_the_key_after_the_last_existing_key() {
        let (run, enter) = add_alias("---\ntitle: T\ntags: x\n---\nBody.\n", "NewAlias");
        assert_eq!(run, "---\ntitle: T\ntags: x\naliases:\n---\nBody.\n");
        assert_eq!(
            enter,
            "---\ntitle: T\ntags: x\naliases:\n  - NewAlias\n---\nBody.\n"
        );
    }

    #[test]
    fn add_alias_writes_nothing_before_a_value_where_the_key_exists() {
        for seed in [
            "---\naliases: []\n---\nBody.\n",
            "---\naliases:\n  - one\n  - two\n---\nBody.\n",
            "---\naliases: foo\n---\nBody.\n",
            "---\ntitle: T\naliases:\n  - one\ntags: x\n---\nBody.\n",
        ] {
            assert_eq!(alias_key(&note_rows(seed)), None, "{seed:?}");
            assert_eq!(add_alias(seed, "NewAlias").0, seed);
        }
    }

    #[test]
    fn add_alias_turns_an_empty_flow_list_into_a_block_list() {
        let (_, enter) = add_alias("---\naliases: []\n---\nBody.\n", "NewAlias");
        assert_eq!(enter, "---\naliases:\n  - NewAlias\n---\nBody.\n");
    }

    #[test]
    fn add_alias_appends_to_a_block_list() {
        let (_, enter) = add_alias("---\naliases:\n  - one\n  - two\n---\nBody.\n", "NewAlias");
        assert_eq!(
            enter,
            "---\naliases:\n  - one\n  - two\n  - NewAlias\n---\nBody.\n"
        );
    }

    #[test]
    fn add_alias_turns_a_scalar_into_a_block_list() {
        let (_, enter) = add_alias("---\naliases: foo\n---\nBody.\n", "NewAlias");
        assert_eq!(enter, "---\naliases:\n  - foo\n  - NewAlias\n---\nBody.\n");
    }

    #[test]
    fn add_alias_keeps_a_list_between_other_keys_in_its_place() {
        let (_, enter) = add_alias(
            "---\ntitle: T\naliases:\n  - one\ntags: x\n---\nBody.\n",
            "NewAlias",
        );
        assert_eq!(
            enter,
            "---\ntitle: T\naliases:\n  - one\n  - NewAlias\ntags: x\n---\nBody.\n"
        );
    }

    /// After Enter the caret stays in the input, now empty, after the new
    /// pill: the field `enter_property_field` reopens is this one.
    #[test]
    fn add_alias_leaves_the_caret_in_an_empty_input_after_enter() {
        let (_, enter) = add_alias("Body only.\n", "NewAlias");
        let field = alias_field(&note_rows(&enter)).unwrap();
        assert_eq!(field.text, "");
        assert_eq!(field.item_index(), Some(1));
        let (_, twice) = {
            let mut f = field;
            f.insert("Second");
            let change = commit(&f, PropertyType::Aliases).unwrap();
            (enter.clone(), write(&enter, &change))
        };
        assert_eq!(
            twice,
            "---\naliases:\n  - NewAlias\n  - Second\n---\nBody only.\n"
        );
    }

    /// Escape with nothing typed leaves the empty key on disk.
    #[test]
    fn add_alias_left_with_nothing_typed_keeps_the_empty_key() {
        let (run, enter) = add_alias("Body only.\n", "");
        assert_eq!(run, "---\naliases:\n---\nBody only.\n");
        assert_eq!(enter, run);
    }

    // ------------------------------------------- the File properties pane
    //
    // The pane edits through the editor's own fields, so its bytes are these
    // steps' bytes. The seed and every expected file are the 2026-11-15
    // probe's (`file-properties.json`, `s08-edit-in-pane`), typed into the
    // pane of Obsidian 1.15.1.

    const PANE_SEED: &str =
        "---\ntitle: Old title\ntags:\n  - one\nrelated: \"[[Target]]\"\n---\nBody.\n";

    fn row<'a>(rows: &'a [Row], key: &str) -> &'a Row {
        rows.iter().find(|r| r.key == key).expect("the row")
    }

    /// A text value selected whole, retyped and committed with Enter.
    #[test]
    fn pane_retyping_a_text_value_writes_obsidians_bytes() {
        let rows = note_rows(PANE_SEED);
        let mut field = value_field(row(&rows, "title"));
        assert_eq!(field.text, "Old title");
        field.home();
        for _ in 0.."Old title".len() {
            field.delete();
        }
        field.insert("New title");
        let change = commit(&field, row(&rows, "title").ty).unwrap();
        assert_eq!(
            write(PANE_SEED, &change),
            "---\ntitle: New title\ntags:\n  - one\nrelated: \"[[Target]]\"\n---\nBody.\n"
        );
    }

    /// A tag typed into the input after the pills, and Enter.
    #[test]
    fn pane_appending_a_tag_writes_obsidians_bytes() {
        let rows = note_rows(PANE_SEED);
        let mut field = value_field(row(&rows, "tags"));
        assert_eq!(field.text, "", "the input after the pills");
        field.insert("two");
        let change = commit(&field, row(&rows, "tags").ty).unwrap();
        assert_eq!(
            write(PANE_SEED, &change),
            "---\ntitle: Old title\ntags:\n  - one\n  - two\nrelated: \"[[Target]]\"\n---\nBody.\n"
        );
    }

    /// Add property: the key, then Tab, which writes the bare key at once
    /// (`status:` was on disk before the value was typed), then the value
    /// and Enter.
    #[test]
    fn pane_add_property_writes_the_key_on_tab_then_the_value() {
        let mut key = Field::new(Target::New, Part::Key, "");
        key.insert("status");
        let change = commit(&key, PropertyType::Text).unwrap();
        let after_key = write(PANE_SEED, &change);
        assert_eq!(
            after_key,
            "---\ntitle: Old title\ntags:\n  - one\nrelated: \"[[Target]]\"\nstatus:\n---\nBody.\n"
        );
        // Tab moves to the value of the row just named, as the editor's
        // `tab` opens it.
        let rows = note_rows(&after_key);
        let status = row(&rows, "status");
        let mut value = Field::new(
            Target::Existing("status".into()),
            Part::Value,
            status.edit_text.clone(),
        );
        value.insert("done");
        let change = commit(&value, status.ty).unwrap();
        assert_eq!(
            write(&after_key, &change),
            "---\ntitle: Old title\ntags:\n  - one\nrelated: \"[[Target]]\"\nstatus: done\n---\nBody.\n"
        );
    }

    /// Enter moves on to the value from a row's name: Obsidian wrote
    /// `demo:` and focused the new row's value, and after a rename the
    /// value was focused too (Parity gate day 3). A value's Enter, and a
    /// row left unnamed, end there.
    #[test]
    fn enter_goes_on_to_the_value_from_a_rows_name() {
        let mut named = Field::new(Target::New, Part::Key, "");
        named.insert("demo");
        assert!(names_a_row(&named));
        assert!(!names_a_row(&Field::new(Target::New, Part::Key, "  ")));
        let rename = Field::new(Target::Existing("title".into()), Part::Key, "title");
        assert!(names_a_row(&rename));
        let value = Field::new(Target::Existing("title".into()), Part::Value, "Old");
        assert!(!names_a_row(&value));
    }

    /// A row with no value is drawn as the vault has its key, where
    /// `types.json` says nothing: `k07`, a number on its one other note, is
    /// a number field on the note it was just added to (Obsidian 1.15.1,
    /// `property-suggestions.mjs`, `s04`). The vault is asked for no other
    /// row.
    #[test]
    fn a_row_with_no_value_is_drawn_by_the_vaults_type() {
        let block = scoria_cache::note_properties(
            "---\nk07:\nwhen:\nflag:\nitems:\nnowhere:\nrating:\ntags:\nstatus: one\n---\n",
        )
        .expect("a block");
        let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
        let vault: VaultTypes = Rc::new({
            let asked = asked.clone();
            move |key, _| {
                asked.borrow_mut().push(key.to_string());
                match key {
                    "k07" | "status" | "rating" => Some(PropertyType::Number),
                    "when" => Some(PropertyType::Date),
                    "flag" => Some(PropertyType::Checkbox),
                    "items" | "tags" => Some(PropertyType::MultiText),
                    _ => None,
                }
            }
        });
        let mut types = PropertyTypes::default();
        types.types.insert("rating".into(), "text".into());
        let drawn =
            |key: &str, vault: Option<&VaultTypes>| drawn_type(key, &block.entries, &types, vault);
        assert_eq!(drawn("k07", Some(&vault)), PropertyType::Number);
        assert_eq!(drawn("when", Some(&vault)), PropertyType::Date);
        assert_eq!(drawn("flag", Some(&vault)), PropertyType::Checkbox);
        // A list by other notes only: the field holds one scalar.
        assert_eq!(drawn("items", Some(&vault)), PropertyType::Text);
        assert_eq!(drawn("nowhere", Some(&vault)), PropertyType::Text);
        assert_eq!(*asked.borrow(), ["k07", "when", "flag", "items", "nowhere"]);
        // Assigned, reserved or holding a value: the note's own.
        assert_eq!(drawn("rating", Some(&vault)), PropertyType::Text);
        assert_eq!(drawn("tags", Some(&vault)), PropertyType::Tags);
        assert_eq!(drawn("status", Some(&vault)), PropertyType::Text);
        assert_eq!(asked.borrow().len(), 5);
        // With no vault to ask, as before.
        assert_eq!(drawn("k07", None), PropertyType::Text);
        let rows = rows(&block.entries, |key| drawn(key, Some(&vault)), &mut 0);
        assert_eq!(row(&rows, "k07").ty, PropertyType::Number);
        assert!(row(&rows, "k07").is_blank() && !row(&rows, "k07").mismatched);
    }

    /// Shift+Tab goes between a row's name and its value and nowhere else
    /// (Obsidian 1.15.1, `open-field-leave.mjs`, `s01`): from `rating`'s
    /// value to its name and back, a list's input to its name, a name just
    /// typed to that row's value.
    #[test]
    fn shift_tab_goes_to_the_rows_other_field() {
        let rows = note_rows("---\nstatus: draft\nrating: 3\ntopics:\n  - rock\n---\n");
        let value = value_field(row(&rows, "rating"));
        let name = other_part(&value, &rows).expect("the name");
        assert_eq!(
            (name.part, name.key(), name.text.as_str()),
            (Part::Key, Some("rating"), "rating")
        );
        let back = other_part(&name, &rows).expect("the value");
        assert_eq!(
            (back.part, back.key(), back.text.as_str()),
            (Part::Value, Some("rating"), "3")
        );
        // A list's input: its name; and from the name, the input after the
        // pills again, not the list as one text.
        let input = value_field(row(&rows, "topics"));
        assert_eq!(input.item_index(), Some(1));
        let name = other_part(&input, &rows).expect("the name");
        assert_eq!((name.part, name.text.as_str()), (Part::Key, "topics"));
        assert_eq!(
            other_part(&name, &rows).expect("the input").item_index(),
            Some(1)
        );
        // A name retyped is written first, and the value is the renamed
        // row's; a new row's name the same.
        let mut renamed = Field::new(Target::Existing("state".into()), Part::Key, "state");
        renamed.set_text("status ");
        assert_eq!(
            other_part(&renamed, &rows).expect("the value").key(),
            Some("status")
        );
        let mut new = Field::new(Target::New, Part::Key, "");
        new.insert("rating");
        assert_eq!(other_part(&new, &rows).expect("the value").text, "3");
        // A name typed empty removed its row: there is no field to go to.
        let mut emptied = Field::new(Target::Existing("gone".into()), Part::Key, "gone");
        emptied.set_text("");
        assert_eq!(other_part(&emptied, &rows), None);
        let orphan = Field::new(Target::Existing("gone".into()), Part::Value, "x");
        assert_eq!(other_part(&orphan, &rows), None);
    }

    /// A name another row has is not written, on a new row or by a rename:
    /// the other row would lose its value, or the block hold the key twice.
    #[test]
    fn a_name_another_row_has_is_not_written() {
        let rows = note_rows("---\nstatus: draft\nrating: 3\n---\n");
        let mut new = Field::new(Target::New, Part::Key, "");
        new.insert(" status ");
        assert!(takes_a_rows_name(&new, &rows));
        let mut renamed = Field::new(Target::Existing("rating".into()), Part::Key, "rating");
        renamed.set_text("status");
        assert!(takes_a_rows_name(&renamed, &rows));
        // Its own name, a name no row has, another case, and a value that
        // reads as a name.
        renamed.set_text("rating");
        assert!(!takes_a_rows_name(&renamed, &rows));
        renamed.set_text("Status");
        assert!(!takes_a_rows_name(&renamed, &rows));
        new.set_text("other");
        assert!(!takes_a_rows_name(&new, &rows));
        new.set_text("");
        assert!(!takes_a_rows_name(&new, &rows));
        let mut value = value_field(row(&rows, "rating"));
        value.set_text("status");
        assert!(!takes_a_rows_name(&value, &rows));
    }

    /// The menu's Copy, Cut and Paste as `tools/obsidian-probe/property-menu.mjs`
    /// read them: Copy holds the entry and a newline, Paste appends it after
    /// the last entry, and a clipboard that is not the copy pastes nothing.
    #[test]
    fn the_menu_copies_an_entry_and_pastes_it_at_the_end() {
        let note =
            "---\ntitle: Some title\ndone: true\ndue: 2026-12-07\nlist:\n  - a\n  - b\n---\nbody\n";
        let block = scoria_cache::note_properties(note).unwrap();
        assert_eq!(
            copied_text(note, &block, "due").unwrap(),
            "due: 2026-12-07\n"
        );
        assert_eq!(
            copied_text(note, &block, "list").unwrap(),
            "list:\n  - a\n  - b\n"
        );
        assert_eq!(copied_text(note, &block, "none"), None);

        // Cut `done`, then Paste.
        let copied = copied_text(note, &block, "done").unwrap();
        let cut = write(note, &Change::Remove { key: "done".into() });
        assert_eq!(
            cut,
            "---\ntitle: Some title\ndue: 2026-12-07\nlist:\n  - a\n  - b\n---\nbody\n"
        );
        let paste = paste_change(Some(&copied), Some(&copied)).unwrap();
        assert_eq!(
            write(&cut, &paste),
            "---\ntitle: Some title\ndue: 2026-12-07\nlist:\n  - a\n  - b\ndone: true\n---\nbody\n"
        );
        assert_eq!(paste_change(Some(&copied), Some("just words")), None);
        assert_eq!(paste_change(Some(&copied), Some("extra: 5\n")), None);
        assert_eq!(paste_change(None, Some("done: true\n")), None);
        assert_eq!(paste_change(Some(&copied), None), None);
    }

    /// `markdown:add-alias` from Source mode, with the pane's leaf open or
    /// made by the command: the same key, then `Al2` and Enter (`s07`).
    #[test]
    fn pane_add_alias_writes_what_live_preview_writes() {
        let (run, enter) = add_alias("Body only.\n", "Al2");
        assert_eq!(run, "---\naliases:\n---\nBody only.\n");
        assert_eq!(enter, "---\naliases:\n  - Al2\n---\nBody only.\n");
    }

    // ------------------------------------------- Add alias in reading view
    //
    // Reading view's block edits through the same field, so these are the
    // steps above against what Obsidian 1.15.0 wrote from reading view
    // (`add-alias-reading.mjs`, 2026-11-22): the key at once, nothing on
    // the keystrokes, the alias on Enter or when the field is left.

    /// `s01`: over no frontmatter, a list and other keys, Live Preview's
    /// bytes, with the pane open or not (`s02`) and the block folded (`s04`).
    #[test]
    fn reading_add_alias_writes_what_live_preview_writes() {
        for (seed, run_bytes, enter_bytes) in [
            (
                "Body only.\n",
                "---\naliases:\n---\nBody only.\n",
                "---\naliases:\n  - NewAlias\n---\nBody only.\n",
            ),
            (
                "---\naliases:\n  - one\n  - two\n---\nBody.\n",
                "---\naliases:\n  - one\n  - two\n---\nBody.\n",
                "---\naliases:\n  - one\n  - two\n  - NewAlias\n---\nBody.\n",
            ),
            (
                "---\ntitle: T\ntags: x\n---\nBody.\n",
                "---\ntitle: T\ntags: x\naliases:\n---\nBody.\n",
                "---\ntitle: T\ntags: x\naliases:\n  - NewAlias\n---\nBody.\n",
            ),
        ] {
            let (run, enter) = add_alias(seed, "NewAlias");
            assert_eq!(run, run_bytes, "{seed:?} after the command");
            assert_eq!(enter, enter_bytes, "{seed:?} after Enter");
        }
    }

    /// `s05`: an alias typed and left by a click in the note's body is
    /// written as Enter writes it.
    #[test]
    fn reading_alias_left_by_a_click_is_written() {
        let (_, left) = add_alias("---\naliases:\n  - one\n  - two\n---\nBody.\n", "Blurred");
        assert_eq!(
            left,
            "---\naliases:\n  - one\n  - two\n  - Blurred\n---\nBody.\n"
        );
        let (_, left) = add_alias("Body only.\n", "Blurred");
        assert_eq!(left, "---\naliases:\n  - Blurred\n---\nBody only.\n");
    }

    /// `s06`: Enter, or a click away, with nothing typed writes nothing
    /// more: a list stays as it was, and a note that had no key keeps the
    /// bare one the command wrote.
    #[test]
    fn reading_alias_enter_with_nothing_typed_writes_nothing() {
        let seed = "---\naliases:\n  - one\n  - two\n---\nBody.\n";
        let field = alias_field(&note_rows(seed)).expect("the aliases row");
        assert_eq!(commit(&field, PropertyType::Aliases), None);
        let (run, enter) = add_alias("Body only.\n", "");
        assert_eq!(enter, run);
    }

    // ------------------------------------- editing in reading view
    //
    // The reading view's block commits through the editor holding the note,
    // so a reading-view edit is: the file loaded into the editor's buffer
    // (which takes the BOM and `\r\n` off), the rows built from that text,
    // a field typed and committed, `buffer_edits` applied to the buffer,
    // and the buffer's file contents written. These run exactly that and
    // check that the frontmatter's other bytes do not move.

    use scoria_text::{Cursors, EditKind, TextBuffer};

    /// A block with a comment, keys out of order, three quoting styles, a
    /// checkbox and a block list (`link` quoted, as the CDP run seeded it).
    const SEED: &str = "---\n# kept comment\nzebra: alpha-note\nStatus: draft\nlink: \"[[Note B]]\"\nquoted: 'single'\ncount: 3\ndone: true\ntags:\n  - one\n  - two\n---\nBody.\n";

    /// `lf` as a file: with or without a BOM, `\n` or `\r\n`.
    fn as_file(lf: &str, bom: bool, crlf: bool) -> String {
        let text = if crlf {
            lf.replace('\n', "\r\n")
        } else {
            lf.to_string()
        };
        if bom {
            format!("\u{feff}{text}")
        } else {
            text
        }
    }

    /// The file after one reading-view edit, through the editor's buffer.
    fn reading_edit(raw: &str, edit: impl Fn(&[Row]) -> Option<Change>) -> String {
        let mut buf = TextBuffer::from_file(raw);
        let Some(change) = edit(&note_rows(buf.text())) else {
            return buf.file_contents();
        };
        let edits = buffer_edits(buf.text(), &[change]).expect("an edit");
        buf.apply_edits(edits, Cursors::at(0), EditKind::Other);
        buf.file_contents()
    }

    /// A field with the caret sent to the end, `typed` typed, and the field
    /// committed, as a click away commits it.
    fn type_into(mut field: Field, typed: &str, ty: PropertyType) -> Option<Change> {
        field.end();
        field.insert(typed);
        commit(&field, ty)
    }

    /// The same edit over every encoding of the seed: the file must be the
    /// seed with `from` replaced by `to`, in the seed's own BOM and line
    /// endings, and nothing else.
    fn check_every_encoding(from: &str, to: &str, edit: impl Fn(&[Row]) -> Option<Change>) {
        assert!(SEED.contains(from), "{from:?} is in the seed");
        let want = SEED.replacen(from, to, 1);
        for bom in [false, true] {
            for crlf in [false, true] {
                let raw = as_file(SEED, bom, crlf);
                assert_eq!(
                    reading_edit(&raw, &edit),
                    as_file(&want, bom, crlf),
                    "bom {bom}, crlf {crlf}"
                );
            }
        }
    }

    /// A value typed into and left (the CDP run: `zebra: alpha-note
    /// edited`, one line changed, `link`'s double quotes kept).
    #[test]
    fn reading_value_edit_moves_no_other_byte() {
        check_every_encoding(
            "zebra: alpha-note\n",
            "zebra: alpha-note edited\n",
            |rows| {
                type_into(
                    value_field(row(rows, "zebra")),
                    " edited",
                    PropertyType::Text,
                )
            },
        );
    }

    /// A key renamed in place, value and position kept (the CDP run:
    /// `count: 3` to `count9: 3` on the same line).
    #[test]
    fn reading_key_rename_stays_in_place() {
        check_every_encoding("count: 3\n", "count9: 3\n", |rows| {
            let r = row(rows, "count");
            type_into(
                Field::new(Target::Existing(r.key.clone()), Part::Key, r.key.clone()),
                "9",
                r.ty,
            )
        });
    }

    /// The type icon's menu: a text value retyped as a list keeps its text
    /// as the one item, and only its own entry becomes the list.
    #[test]
    fn reading_retype_rewrites_only_its_entry() {
        check_every_encoding("Status: draft\n", "Status:\n  - draft\n", |rows| {
            Some(retype(row(rows, "Status"), PropertyType::MultiText))
        });
    }

    /// A checkbox flipped from the block.
    #[test]
    fn reading_checkbox_toggle_rewrites_only_its_value() {
        check_every_encoding("done: true\n", "done: false\n", |_| {
            Some(Change::Set {
                key: "done".into(),
                value: Value::Checkbox(false),
            })
        });
    }

    /// Add property: the row named `demo` is written as a bare `demo:` at
    /// the end of the block, then its value `hello` on the same line (the
    /// CDP run's bytes); an unnamed row left empty writes nothing.
    #[test]
    fn reading_add_property_writes_a_bare_key_then_its_value() {
        let named = |_: &[Row]| {
            type_into(
                Field::new(Target::New, Part::Key, ""),
                "demo",
                PropertyType::Text,
            )
        };
        check_every_encoding("  - two\n---\n", "  - two\ndemo:\n---\n", named);
        for bom in [false, true] {
            for crlf in [false, true] {
                let raw = as_file(SEED, bom, crlf);
                let added = reading_edit(&raw, named);
                let valued = reading_edit(&added, |rows| {
                    type_into(value_field(row(rows, "demo")), "hello", PropertyType::Text)
                });
                assert_eq!(
                    valued,
                    as_file(
                        &SEED.replacen("  - two\n---\n", "  - two\ndemo: hello\n---\n", 1),
                        bom,
                        crlf
                    ),
                    "bom {bom}, crlf {crlf}"
                );
                let abandoned = reading_edit(&raw, |_| {
                    commit(&Field::new(Target::New, Part::Key, ""), PropertyType::Text)
                });
                assert_eq!(abandoned, raw, "an unnamed row writes nothing");
            }
        }
    }

    /// A pill's remove control: the list stays in block form.
    #[test]
    fn reading_pill_removal_keeps_block_form() {
        check_every_encoding("tags:\n  - one\n  - two\n", "tags:\n  - two\n", |rows| {
            remove_item(row(rows, "tags"), 0)
        });
    }

    /// The menu's Remove takes the entry's own line and nothing else.
    #[test]
    fn reading_remove_takes_only_its_line() {
        check_every_encoding("quoted: 'single'\n", "", |_| {
            Some(Change::Remove {
                key: "quoted".into(),
            })
        });
    }

    /// A value opened and left untouched writes nothing at all.
    #[test]
    fn reading_untouched_field_writes_nothing() {
        for bom in [false, true] {
            for crlf in [false, true] {
                let raw = as_file(SEED, bom, crlf);
                let out = reading_edit(&raw, |rows| {
                    commit(&value_field(row(rows, "link")), PropertyType::Text)
                });
                assert_eq!(out, raw);
            }
        }
    }

    /// A property added to a note with no block (Add alias from reading
    /// view, or Add file property) makes one in the file's own line
    /// endings: the buffer is `\n`-ended, so the block is written with `\n`
    /// and the save turns each into `\r\n`. Written with `\r\n` it came back
    /// as `\r\r\n`.
    #[test]
    fn a_new_block_takes_the_files_line_endings() {
        for bom in [false, true] {
            for crlf in [false, true] {
                let raw = as_file("Body only.\n", bom, crlf);
                let out = reading_edit(&raw, alias_key);
                assert_eq!(
                    out,
                    as_file("---\naliases:\n---\nBody only.\n", bom, crlf),
                    "bom {bom}, crlf {crlf}"
                );
            }
        }
    }
}
