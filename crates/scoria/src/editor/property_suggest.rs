//! The suggestion list of the open properties field: the vault's property
//! names under a row's name, its values under a text, list or tags value.
//!
//! What is listed, in what order and for which query is
//! `scoria_suggest::property`, and the list itself is drawn by
//! [`crate::suggest::render_property_list`] under the field, on whichever
//! surface has it: Live Preview's block, the reading view's, or the File
//! properties pane. This module is the part in between: the list that goes
//! with the field as it stands, and what the keys and the pointer do to it,
//! as Obsidian 1.15.1 was seen to do
//! ([[Specification#Observed property suggestions, Obsidian 1.15.1]]).
//!
//! The list is worked out from the field when it is asked for and kept
//! until the field differs, so nothing that types into a field, moves
//! between fields or closes one has to remember it.

use super::*;
use crate::properties::ListEdit;
use crate::suggest::{PropertyList, PROPERTY_PAGE};
use scoria_cache::MetadataCache;
use scoria_suggest::property::{self, PropertyRow};
use std::rc::Rc;

/// What the vault's notes hold under their properties, read from the index
/// once and kept for as long as it holds: until a note's record changes
/// ([`MetadataCache::notes_revision`]) or `types.json` does. Each part is a
/// walk over every note, made when it is first asked for. They were made
/// again on every key typed into a field -- the names or the values for the
/// list, and the names twice more for the type the value is read and
/// written as -- which on 5,000 notes was 38 to 49 ms a key in a debug
/// build.
///
/// The names and their types stay while they hold, since a row with no
/// value is drawn by them on every frame ([`properties::drawn_type`]). The
/// values and the tags are an open field's, and go when it closes.
#[derive(Default)]
pub(super) struct VaultScan {
    /// What was read: the index's revision and `types.json`.
    of: Option<(u64, PropertyTypes)>,
    /// [`scoria_cache::known_properties`], each name and its type.
    known: Option<Known>,
    /// The same types by lowercased name.
    types: HashMap<String, Option<props::PropertyType>>,
    /// [`scoria_cache::property_values`] by lowercased key.
    values: HashMap<String, Rc<Vec<String>>>,
    tags: Option<Rc<Vec<String>>>,
    /// How many times every note was gone over.
    walks: usize,
}

/// The vault's property names, each with the type its notes give it.
type Known = Rc<Vec<(String, Option<props::PropertyType>)>>;

impl VaultScan {
    /// Drops what was read from another state of the index or of
    /// `types.json`.
    fn refresh(&mut self, cache: &MetadataCache, types: &PropertyTypes) {
        let revision = cache.notes_revision();
        if self
            .of
            .as_ref()
            .is_some_and(|(r, t)| *r == revision && t == types)
        {
            return;
        }
        *self = VaultScan {
            of: Some((revision, types.clone())),
            walks: self.walks,
            ..VaultScan::default()
        };
    }

    /// The vault's property names in the order a name field lists them.
    fn known(&mut self, cache: &MetadataCache, types: &PropertyTypes) -> Known {
        self.refresh(cache, types);
        if let Some(known) = &self.known {
            return known.clone();
        }
        self.walks += 1;
        let known: Vec<_> = scoria_cache::known_properties(cache, types)
            .into_iter()
            .map(|e| (e.name, e.ty))
            .collect();
        self.types = known
            .iter()
            .map(|(name, ty)| (name.to_lowercase(), *ty))
            .collect();
        let known = Rc::new(known);
        self.known = Some(known.clone());
        known
    }

    /// The type the vault gives `key`, any case of it: `types.json`'s, else
    /// the one its values have on the notes. `None` for a key no note has.
    fn type_of(
        &mut self,
        cache: &MetadataCache,
        types: &PropertyTypes,
        key: &str,
    ) -> Option<props::PropertyType> {
        self.known(cache, types);
        self.types.get(&key.to_lowercase()).copied().flatten()
    }

    /// The values the notes hold under `key`.
    fn values(
        &mut self,
        cache: &MetadataCache,
        types: &PropertyTypes,
        key: &str,
    ) -> Rc<Vec<String>> {
        self.refresh(cache, types);
        let lower = key.to_lowercase();
        if let Some(values) = self.values.get(&lower) {
            return values.clone();
        }
        self.walks += 1;
        let values = Rc::new(scoria_cache::property_values(cache, key));
        self.values.insert(lower, values.clone());
        values
    }

    /// The vault's tags as a tags field lists them.
    fn tags(&mut self, cache: &MetadataCache, types: &PropertyTypes) -> Rc<Vec<String>> {
        self.refresh(cache, types);
        if let Some(tags) = &self.tags {
            return tags.clone();
        }
        self.walks += 1;
        let tags = Rc::new(tag_values(cache));
        self.tags = Some(tags.clone());
        tags
    }

    /// The field closed: its lists go with it.
    fn field_closed(&mut self) {
        self.values.clear();
        self.tags = None;
    }
}

/// The field a list was worked out for.
#[derive(Clone, PartialEq)]
struct Signature {
    surface: PropertySurface,
    target: Target,
    part: Part,
    text: String,
    list: Option<ListEdit>,
}

impl Signature {
    /// The same field of the same row, whatever it holds.
    fn same_field(&self, other: &Signature) -> bool {
        self.surface == other.surface
            && self.target == other.target
            && self.part == other.part
            && self.list == other.list
    }
}

/// The open field's list.
pub(super) struct PropertySuggest {
    signature: Signature,
    list: PropertyList,
    /// Escape closed it: it stays away until the field's text changes.
    closed: bool,
}

/// What the Tab key does with the selected row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TabPick {
    /// Nothing was taken: Tab does what it does without a list.
    None,
    /// The row is in the field and is written as Enter writes it.
    Entered,
    /// The row is in the field and nothing else happens.
    Filled,
}

impl Editor {
    /// Brings the kept list in step with the open field.
    fn sync_property_suggest(&self) {
        let mut slot = self.property_suggest.borrow_mut();
        let Some(field) = self.property_field.as_ref() else {
            if slot.take().is_some() {
                self.property_scan.borrow_mut().field_closed();
            }
            return;
        };
        let signature = Signature {
            surface: self.property_surface,
            target: field.target.clone(),
            part: field.part,
            text: field.text.clone(),
            list: field.list.clone(),
        };
        if slot.as_ref().is_some_and(|s| s.signature == signature) {
            return;
        }
        // The same field holding other text has been typed into.
        let typed = slot
            .as_ref()
            .is_some_and(|s| s.signature.same_field(&signature));
        let names = field.part == Part::Key;
        let rows = self.property_suggest_rows(field);
        // A name list opens with its first row selected. A value list
        // opens with none where the field is empty (Enter then takes
        // nothing) and with the first once there is text to match, typed
        // or already there.
        let selected =
            (!rows.is_empty() && (names || typed || !field.text.is_empty())).then_some(0);
        *slot = Some(PropertySuggest {
            signature,
            list: PropertyList::new(rows, selected, names),
            closed: false,
        });
    }

    /// Reads the vault through the kept scan; `None` with no vault.
    fn with_vault_scan<R>(
        &self,
        read: impl FnOnce(&mut VaultScan, &MetadataCache, &PropertyTypes) -> R,
    ) -> Option<R> {
        let state = self.suggest_vault.as_ref()?;
        let cache = state.cache();
        let mut scan = self.property_scan.borrow_mut();
        Some(read(&mut scan, &cache, &self.property_types))
    }

    /// The type the vault's notes give `key`; see [`VaultScan::type_of`].
    fn vault_type(&self, key: &str) -> Option<props::PropertyType> {
        self.with_vault_scan(|scan, cache, types| scan.type_of(cache, types, key))
            .flatten()
    }

    /// The vault's type for a key, for whatever draws this note's block:
    /// the kept scan, read when a row with no value asks
    /// ([`properties::drawn_type`]). `None` with no vault.
    pub(crate) fn vault_types(&self) -> Option<properties::VaultTypes> {
        let state = self.suggest_vault.clone()?;
        let scan = self.property_scan.clone();
        Some(Rc::new(move |key, types| {
            scan.borrow_mut().type_of(&state.cache(), types, key)
        }))
    }

    /// The rows for `field` as it stands.
    fn property_suggest_rows(&self, field: &Field) -> Vec<PropertyRow> {
        match field.part {
            Part::Key => {
                let known = self.with_vault_scan(|scan, cache, types| scan.known(cache, types));
                let known = known.unwrap_or_else(|| {
                    let types = self.property_types.types.iter();
                    Rc::new(
                        types
                            .map(|(k, t)| (k.clone(), props::PropertyType::parse(t)))
                            .collect(),
                    )
                });
                let mut known = std::borrow::Cow::Borrowed(known.as_slice());
                let rows = self.property_rows();
                let own = match &field.target {
                    Target::Existing(key) => Some(key.as_str()),
                    Target::New => None,
                };
                // A row being renamed lists its own name, also where the
                // index has not read the note since the name was written.
                if let Some(own) = own {
                    if !known.iter().any(|(k, _)| k.eq_ignore_ascii_case(own)) {
                        let ty = rows.iter().find(|r| r.key == own).map(|r| r.ty);
                        known.to_mut().push((own.to_string(), ty));
                    }
                }
                let on_note: Vec<String> = rows.into_iter().map(|r| r.key).collect();
                property::key_rows(&known, &on_note, own, &field.text)
            }
            Part::Value => {
                let Some(key) = field.key() else {
                    return Vec::new();
                };
                let ty = self.suggested_type(key);
                if !property::suggests_values(ty) {
                    return Vec::new();
                }
                let values = self.with_vault_scan(|scan, cache, types| match ty {
                    props::PropertyType::Tags => scan.tags(cache, types),
                    _ => scan.values(cache, types, key),
                });
                let Some(values) = values else {
                    return Vec::new();
                };
                // A list leaves out the items the note has, but for the one
                // the field is holding. Only a tag is the same with and
                // without its `#`: a list's `#item` is an item of that name.
                let tags = ty == props::PropertyType::Tags;
                let taken: Vec<String> = match field.list.as_ref() {
                    Some(list) => list
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(ix, _)| *ix != list.index)
                        .map(|(_, item)| property::taken_item(item, tags).to_string())
                        .collect(),
                    None => Vec::new(),
                };
                let query = match ty {
                    props::PropertyType::Tags => field.text.trim_start_matches('#'),
                    _ => field.text.as_str(),
                };
                match (ty, field.list.is_some()) {
                    // The note's own value is listed whether or not the
                    // index has read it yet.
                    (props::PropertyType::Text, false) => {
                        property::text_value_rows(&values, field.opened_with(), query)
                    }
                    _ => property::value_rows(&values, &taken, query),
                }
            }
        }
    }

    /// The type that decides whether `key`'s value field suggests. It is
    /// the row's own, but for a row with no value and no type assigned,
    /// which goes by what the vault's other notes hold under the key: a
    /// name picked for a key whose values are numbers opened a number field
    /// with no list (`s12`, `k07`), where this note's empty value alone
    /// would read as text.
    fn suggested_type(&self, key: &str) -> props::PropertyType {
        let ty = self.property_type_of(key);
        let assigned =
            self.property_types.types.contains_key(key) || props::reserved_type(key).is_some();
        let blank = self
            .property_rows()
            .iter()
            .find(|r| r.key == key)
            .is_some_and(|r| r.is_blank());
        if assigned || !blank {
            return ty;
        }
        self.vault_type(key).unwrap_or(ty)
    }

    /// The type a value typed into `key`'s field is written as: the row's
    /// own, but for the row [`Editor::suggested_type`] reads by the vault,
    /// whose value is written as the vault's type too. `k07`, a number on
    /// its one other note, chosen and given `5`, is `k07: 5` in Obsidian
    /// 1.15.1, whose field for it is a number field (`s12`); as the text
    /// this note's empty value reads as it was `k07: "5"`.
    pub(super) fn written_type(&self, key: &str) -> props::PropertyType {
        let own = self.property_type_of(key);
        if self.suggest_vault.is_none() {
            return own;
        }
        property::written_type(own, self.suggested_type(key))
    }

    /// The list to draw under the field `surface` has open: none when the
    /// field is another surface's, when nothing matches, and after Escape.
    pub(crate) fn property_list(&self, surface: PropertySurface) -> Option<PropertyList> {
        if self.property_surface != surface {
            return None;
        }
        self.sync_property_suggest();
        let slot = self.property_suggest.borrow();
        let s = slot.as_ref()?;
        (!s.closed && !s.list.rows.is_empty()).then(|| s.list.clone())
    }

    /// Whether a list is up, on any surface.
    fn property_list_open(&self) -> bool {
        self.property_list(self.property_surface).is_some()
    }

    /// The arrows, the page keys, Home and End while a list is up: they
    /// move its selection and not the field's caret. `false` with no list.
    pub(super) fn property_suggest_step(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        if !self.property_list_open() {
            return false;
        }
        if let Some(s) = self.property_suggest.borrow_mut().as_mut() {
            s.list.step(delta);
        }
        cx.notify();
        true
    }

    /// A page of the list: nine rows, as far as PageDown moved Obsidian's.
    pub(super) fn property_suggest_page(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let page = PROPERTY_PAGE as isize;
        self.property_suggest_step(if down { page } else { -page }, cx)
    }

    /// Arrow Up from the File properties pane or the reading view's block,
    /// which have no document under the field for the key to move in.
    pub(super) fn field_list_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.property_suggest_step(-1, cx);
    }

    pub(super) fn field_list_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.property_suggest_step(1, cx);
    }

    pub(super) fn field_list_page_up(
        &mut self,
        _: &PageUp,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.property_suggest_page(false, cx);
    }

    pub(super) fn field_list_page_down(
        &mut self,
        _: &PageDown,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.property_suggest_page(true, cx);
    }

    /// The pointer moved onto row `index`.
    pub(super) fn point_property_suggestion(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.property_list_open() {
            return;
        }
        if let Some(s) = self.property_suggest.borrow_mut().as_mut() {
            if s.list.point(index) {
                cx.notify();
            }
        }
    }

    /// The wheel turned over the list by `dy` pixels, down being negative:
    /// the rows move under the pointer and the selection stays where it is.
    pub(super) fn scroll_property_suggestion(&mut self, dy: f32, cx: &mut Context<Self>) {
        if !self.property_list_open() {
            return;
        }
        if let Some(s) = self.property_suggest.borrow_mut().as_mut() {
            if s.list.wheel(dy) {
                cx.notify();
            }
        }
    }

    /// Escape with a list up closes the list and leaves the field open,
    /// text and all; typing brings it back. `false` with no list, which is
    /// the Escape that abandons the field.
    pub(super) fn close_property_suggest(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.property_list_open() {
            return false;
        }
        if let Some(s) = self.property_suggest.borrow_mut().as_mut() {
            s.closed = true;
        }
        cx.notify();
        true
    }

    /// Puts row `index` of the list, or the selected row, into the field in
    /// place of what was typed. `false`, and the field as it was, with no
    /// list or no row selected. What is then done with the field is the
    /// caller's: Enter writes it.
    pub(super) fn take_property_suggestion(&mut self, index: Option<usize>) -> bool {
        if !self.property_list_open() {
            return false;
        }
        let row = {
            let slot = self.property_suggest.borrow();
            slot.as_ref().and_then(|s| {
                let ix = index.or(s.list.selected)?;
                s.list.rows.get(ix).cloned()
            })
        };
        let (Some(row), Some(field)) = (row, self.property_field.as_mut()) else {
            return false;
        };
        field.set_text(&row.value);
        true
    }

    /// Tab with a list up. A name's list is not taken from: Tab writes the
    /// name as typed (`aut` with `author` selected wrote `aut`). A text
    /// value's selected row is taken and written, a list's too, and a tags
    /// field only has it put in its input (`fie` became `field`, and the
    /// note stayed as it was).
    pub(super) fn tab_property_suggestion(&mut self) -> TabPick {
        let Some(field) = self.property_field.as_ref() else {
            return TabPick::None;
        };
        if field.part == Part::Key {
            return TabPick::None;
        }
        let tags = field
            .key()
            .is_some_and(|key| self.property_type_of(key) == props::PropertyType::Tags);
        if !self.take_property_suggestion(None) {
            return TabPick::None;
        }
        if tags {
            TabPick::Filled
        } else {
            TabPick::Entered
        }
    }

    /// The list for the state dump: which kind, the selected row, and each
    /// row's text, lit pieces and icon.
    pub(super) fn describe_property_suggest(&self) -> serde_json::Value {
        let Some(list) = self.property_list(self.property_surface) else {
            return serde_json::Value::Null;
        };
        serde_json::json!({
            "kind": if list.names { "key" } else { "value" },
            "selected": list.selected,
            "count": list.rows.len(),
            "rows": list.rows.iter().map(|row| serde_json::json!({
                "label": row.label,
                "value": row.value,
                "icon": if list.names {
                    Some(crate::panes::property_icon(row.ty))
                } else {
                    row.link.then_some("link")
                },
                "lit": row.ranges.iter().filter_map(|r| row.label.get(r.clone())).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The open properties field for the state dump, whichever surface has
    /// it.
    pub(super) fn describe_property_field(&self) -> serde_json::Value {
        let Some(field) = self.property_field.as_ref() else {
            return serde_json::Value::Null;
        };
        serde_json::json!({
            "surface": match self.property_surface {
                PropertySurface::Note => "note",
                PropertySurface::Pane => "pane",
                PropertySurface::Reading => "reading",
            },
            "key": field.key(),
            "part": match field.part {
                Part::Key => "key",
                Part::Value => "value",
            },
            "text": field.text,
            "item": field.item_index(),
        })
    }
}

/// The vault's tags as a tags field lists them: every tag once, without its
/// `#`, sorted without regard to case.
fn tag_values(cache: &scoria_cache::MetadataCache) -> Vec<String> {
    let mut tags: Vec<String> = cache.tags().values().map(|t| t.name.clone()).collect();
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_cache::{index_markdown, LinkResolver};

    fn note(path: &str, text: &str) -> (String, scoria_cache::CachedMetadata) {
        (path.to_string(), index_markdown(text))
    }

    /// The notes are gone over once for each thing asked, however many keys
    /// are typed, and again only when a note's record or `types.json`
    /// changes.
    #[test]
    fn the_vault_is_read_once_until_it_changes() {
        let mut cache = MetadataCache::new(
            LinkResolver::new(["a.md", "b.md"]),
            [
                note("a.md", "---\nstatus: draft\nk07:\ntags: [geo]\n---\n"),
                note("b.md", "---\nStatus: done\nk07: 7\n---\n#field\n"),
            ],
        );
        let mut types = PropertyTypes::default();
        let mut scan = VaultScan::default();
        for _ in 0..40 {
            assert_eq!(scan.known(&cache, &types).len(), 3);
            assert_eq!(
                scan.type_of(&cache, &types, "K07"),
                Some(props::PropertyType::Number)
            );
            assert_eq!(scan.type_of(&cache, &types, "missing"), None);
            assert_eq!(*scan.values(&cache, &types, "status"), ["done", "draft"]);
            assert_eq!(*scan.values(&cache, &types, "STATUS"), ["done", "draft"]);
            assert_eq!(*scan.tags(&cache, &types), ["field", "geo"]);
        }
        assert_eq!(scan.walks, 3, "the names, one key's values, the tags");

        // The field closes: its lists go, the names stay for the rows.
        scan.field_closed();
        scan.type_of(&cache, &types, "k07");
        assert_eq!(scan.walks, 3);
        scan.values(&cache, &types, "status");
        assert_eq!(scan.walks, 4);

        // A note changes: everything is read again, when asked.
        cache.insert_file(
            "c.md".into(),
            index_markdown("---\nstatus: new\nextra: 1\n---\n"),
        );
        assert_eq!(
            *scan.values(&cache, &types, "status"),
            ["done", "draft", "new"]
        );
        assert_eq!(scan.known(&cache, &types).len(), 4);
        assert_eq!(scan.walks, 6);
        scan.known(&cache, &types);
        assert_eq!(scan.walks, 6);

        // `types.json` changes: the names carry its types.
        types.types.insert("k07".into(), "text".into());
        assert_eq!(
            scan.type_of(&cache, &types, "k07"),
            Some(props::PropertyType::Text)
        );
        assert_eq!(scan.walks, 7);
        // A file that is no note changes nothing that was read.
        cache.add_path("picture.png");
        scan.known(&cache, &types);
        assert_eq!(scan.walks, 7);
    }
}
