//! Vault-wide metadata: the per-file records plus the derived indexes
//! Obsidian exposes on `MetadataCache` (`resolvedLinks`, `unresolvedLinks`,
//! backlinks, and the tag index), built once from every note and updated one
//! file at a time.

use crate::{CachedMetadata, CanvasCard, CanvasLinks, LinkCache, LinkResolver};
use scoria_formats::config::PropertyTypes;
use scoria_formats::properties::{reserved_type, PropertyType, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// One tag as the tag pane shows it: merged case-insensitively across inline
/// and frontmatter occurrences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagEntry {
    /// The tag as first written (without `#`), used for display.
    pub name: String,
    /// Total occurrences across the vault.
    pub count: usize,
    /// Files the tag appears in.
    pub files: BTreeSet<String>,
}

/// A link into a file from another file, with the occurrence for context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlink<'a> {
    pub source: &'a str,
    /// The occurrence. A link written in a property has no `LinkCache` of its
    /// own in Obsidian's cache shape, so that one is rebuilt from the
    /// `FrontmatterLinkCache` and owned by the row.
    pub link: Cow<'a, LinkCache>,
    /// Property path (`related`, `aliases.1`) when the link was written in
    /// frontmatter, which Obsidian shows as the row's context.
    pub key: Option<&'a str>,
}

/// A link into a file from a canvas: a file card of it, or a link written
/// in a text card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasBacklink<'a> {
    pub source: &'a str,
    /// The text card's text and the link in it. `None` for a file card,
    /// which Obsidian's Backlinks pane lists with no line under it.
    pub context: Option<(&'a str, &'a LinkCache)>,
}

#[derive(Debug, Default, Clone)]
pub struct MetadataCache {
    resolver: LinkResolver,
    files: BTreeMap<String, CachedMetadata>,
    /// Canvas path -> the cards of it that link somewhere. A canvas is a
    /// source of links and nothing else here: it has no tags, headings or
    /// properties, and [`MetadataCache::files`] does not list it.
    canvases: BTreeMap<String, CanvasLinks>,
    /// Source path -> target path -> count (`metadataCache.resolvedLinks`).
    resolved: HashMap<String, BTreeMap<String, usize>>,
    /// Source path -> raw link text -> count (`metadataCache.unresolvedLinks`).
    unresolved: HashMap<String, BTreeMap<String, usize>>,
    /// Target path -> source paths.
    backlinks: HashMap<String, BTreeSet<String>>,
    /// Lowercased tag -> entry.
    tags: BTreeMap<String, TagEntry>,
    /// See [`MetadataCache::notes_revision`].
    notes_revision: u64,
    /// Paths that came into link resolution or left it since links were
    /// last resolved: what [`MetadataCache::reresolve`] has to catch up on.
    pending: BTreeSet<String>,
    /// A link's key ([`link_stem`], folded) -> the notes and canvases with a
    /// link under it. A set, not a list: a note everything links to has
    /// every note under its key, and each one's re-index takes itself out.
    by_key: HashMap<String, HashSet<Arc<str>>>,
    /// Note or canvas path -> its links' keys, each once. A source's keys
    /// follow from its links and its path alone, so re-resolving it leaves
    /// them be.
    keys_of: HashMap<String, Vec<String>>,
    /// Tests of the incremental pass turn the fall-back to a full one off:
    /// their vaults are small enough to take it every time.
    #[cfg(test)]
    always_incremental: bool,
}

/// What a link's resolution can depend on: the stem of the last segment of
/// its path (`Note` for `Folder/Note.md#Heading`), which [`fold`] makes the
/// link's key. Every file the resolver looks at for the link has a name
/// whose [`file_key`] starts with that key, so a link whose key is not a
/// prefix of a file's resolves the same with or without that file. A path
/// whose last segment is `.` or `..` (or that has none) names a folder by
/// where the source is, and gets the empty key, which is a prefix of every
/// name. A link to the source itself (`[[#Heading]]`) has the source's own
/// stem: it is looked up by the source's path, which a file named as it is
/// in other capitals takes over.
fn link_stem<'a>(target: &'a str, source: &'a str) -> &'a str {
    let raw = match target {
        "" => source,
        target => target,
    };
    match raw.rsplit(['/', '\\']).find(|s| !s.is_empty()) {
        None | Some(".") | Some("..") => "",
        Some(last) => crate::resolver::basename_no_ext(last),
    }
}

/// A file's name, folded as a link's key is.
fn file_key(path: &str) -> String {
    fold(
        path.rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or(""),
    )
}

/// Lowercased a character at a time, with the final sigma as the plain
/// one: two strings equal under the resolver's `to_lowercase` are equal
/// here, and a prefix stays a prefix (the context-dependent final sigma is
/// the one thing `to_lowercase` does that a character-wise lowering does
/// not).
fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ς' { 'σ' } else { c })
        .collect()
}

/// The next [`MetadataCache::notes_revision`]: one counter for every cache,
/// so a cache built anew in another's place never repeats its numbers.
fn next_revision() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl MetadataCache {
    /// Builds the cache from already indexed notes. `resolver` must know
    /// every file in the vault, attachments included.
    pub fn new<I, P>(resolver: LinkResolver, notes: I) -> MetadataCache
    where
        I: IntoIterator<Item = (P, CachedMetadata)>,
        P: Into<String>,
    {
        let mut cache = MetadataCache {
            resolver,
            ..MetadataCache::default()
        };
        for (path, meta) in notes {
            cache.insert_file(path.into(), meta);
        }
        cache
    }

    pub fn resolver(&self) -> &LinkResolver {
        &self.resolver
    }

    pub fn file(&self, path: &str) -> Option<&CachedMetadata> {
        self.files.get(path)
    }

    pub fn files(&self) -> impl Iterator<Item = (&str, &CachedMetadata)> {
        self.files.iter().map(|(p, m)| (p.as_str(), m))
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// A number that is another one after every change to the notes'
    /// records, in this cache or in one that replaced it: what was worked
    /// out from every note ([`known_properties`], [`property_values`]) holds
    /// for as long as this is the same. Zero for a cache no note was put in.
    pub fn notes_revision(&self) -> u64 {
        self.notes_revision
    }

    /// Resolves a link body written in `source_path` to a vault path.
    pub fn resolve(&self, linktext: &str, source_path: &str) -> Option<&str> {
        self.resolver.resolve(linktext, source_path)
    }

    /// Makes a non-note file (an attachment) known to link resolution.
    pub fn add_path(&mut self, path: &str) {
        self.know(path);
    }

    /// Makes `path` known to link resolution, and remembers it for
    /// [`MetadataCache::reresolve`] if it was not.
    fn know(&mut self, path: &str) {
        if self.resolver.insert(path) {
            self.pending.insert(path.to_string());
        }
    }

    /// Replaces (or adds) one note's record and re-derives its edges.
    pub fn insert_file(&mut self, path: String, meta: CachedMetadata) {
        self.remove_file(&path);
        self.know(&path);
        self.link_edges(&path, &meta);
        for tag in all_tags(&meta) {
            let entry = self.tags.entry(tag.to_lowercase()).or_default();
            if entry.name.is_empty() {
                entry.name = tag;
            }
            entry.count += 1;
            entry.files.insert(path.clone());
        }
        self.files.insert(path, meta);
        self.notes_revision = next_revision();
    }

    /// Replaces (or adds) one canvas's links and re-derives its edges.
    pub fn insert_canvas(&mut self, path: String, links: CanvasLinks) {
        self.remove_file(&path);
        self.know(&path);
        self.canvas_edges(&path, &links);
        self.canvases.insert(path, links);
    }

    /// The canvases with a record, by path.
    pub fn canvases(&self) -> impl Iterator<Item = (&str, &CanvasLinks)> {
        self.canvases.iter().map(|(p, l)| (p.as_str(), l))
    }

    /// Every link in a canvas that resolves to `path`: its file cards of
    /// that file, and the links in its text cards, grouped by canvas in
    /// path order and in the canvas's own order within one.
    pub fn canvas_backlinks(&self, path: &str) -> Vec<CanvasBacklink<'_>> {
        let Some(sources) = self.backlinks.get(path) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for source in sources {
            let Some(canvas) = self.canvases.get(source) else {
                continue;
            };
            for card in &canvas.cards {
                match card {
                    CanvasCard::File { link } => {
                        if self.resolver.resolve(link, source) == Some(path) {
                            out.push(CanvasBacklink {
                                source: source.as_str(),
                                context: None,
                            });
                        }
                    }
                    CanvasCard::Text { text, links } => {
                        for link in links {
                            if self.resolver.resolve(&link.link, source) == Some(path) {
                                out.push(CanvasBacklink {
                                    source: source.as_str(),
                                    context: Some((text.as_str(), link)),
                                });
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn link_edges(&mut self, path: &str, meta: &CachedMetadata) {
        self.edges(path, note_links(meta));
    }

    fn canvas_edges(&mut self, path: &str, canvas: &CanvasLinks) {
        self.edges(path, canvas_links(canvas));
    }

    /// Files `path`'s links under what they resolve to. `file_card` marks a
    /// canvas's file card, whose link is a vault path: one that no file
    /// stands behind is kept as Obsidian keeps it, without its `.md`.
    fn edges(&mut self, path: &str, links: Vec<(String, bool)>) {
        let targets = link_paths(&links);
        self.index_keys(path, &targets);
        self.resolve_targets(path, &links, &targets);
    }

    /// Files `path` under its links' keys, for [`MetadataCache::reresolve`].
    /// `targets` are the links' paths ([`link_paths`]).
    fn index_keys(&mut self, path: &str, targets: &[&str]) {
        // Done for every link at load: a key is allocated once per source.
        let mut stems: Vec<&str> = targets.iter().map(|t| link_stem(t, path)).collect();
        stems.sort_unstable();
        stems.dedup();
        let mut keys: Vec<String> = stems.into_iter().map(fold).collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            return;
        }
        let source: Arc<str> = Arc::from(path);
        for key in &keys {
            match self.by_key.get_mut(key.as_str()) {
                Some(sources) => {
                    sources.insert(source.clone());
                }
                None => {
                    self.by_key
                        .insert(key.clone(), HashSet::from([source.clone()]));
                }
            }
        }
        self.keys_of.insert(path.to_string(), keys);
    }

    /// The resolved and unresolved edges of `path`'s links, and the
    /// backlinks they make.
    fn resolve_links(&mut self, path: &str, links: &[(String, bool)]) {
        self.resolve_targets(path, links, &link_paths(links));
    }

    /// [`MetadataCache::resolve_links`] with the links' paths already
    /// taken out of them.
    fn resolve_targets(&mut self, path: &str, links: &[(String, bool)], targets: &[&str]) {
        let mut resolved: BTreeMap<String, usize> = BTreeMap::new();
        let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
        for ((_, file_card), target) in links.iter().zip(targets) {
            match self.resolver.resolve_path(target, path) {
                Some(target) => {
                    let target = target.to_string();
                    self.backlinks
                        .entry(target.clone())
                        .or_default()
                        .insert(path.to_string());
                    *resolved.entry(target).or_default() += 1;
                }
                None => {
                    let target = match target.strip_suffix(".md") {
                        Some(stem) if *file_card => stem,
                        _ => target,
                    };
                    *unresolved.entry(target.to_string()).or_default() += 1;
                }
            }
        }
        if !resolved.is_empty() {
            self.resolved.insert(path.to_string(), resolved);
        }
        if !unresolved.is_empty() {
            self.unresolved.insert(path.to_string(), unresolved);
        }
    }

    fn unlink_edges(&mut self, path: &str) {
        self.unresolve_links(path);
        for key in self.keys_of.remove(path).unwrap_or_default() {
            if let Some(sources) = self.by_key.get_mut(&key) {
                sources.remove(path);
                if sources.is_empty() {
                    self.by_key.remove(&key);
                }
            }
        }
    }

    /// Takes out what [`MetadataCache::resolve_links`] put in for `path`.
    fn unresolve_links(&mut self, path: &str) {
        if let Some(targets) = self.resolved.remove(path) {
            for target in targets.keys() {
                if let Some(sources) = self.backlinks.get_mut(target) {
                    sources.remove(path);
                    if sources.is_empty() {
                        self.backlinks.remove(target);
                    }
                }
            }
        }
        self.unresolved.remove(path);
    }

    /// Brings every link edge up to date after files came or went, when
    /// links elsewhere may resolve differently. Only the notes and canvases
    /// with a link that could have looked at one of those files are
    /// resolved again (see [`link_stem`]): the result is
    /// [`MetadataCache::reresolve_all`]'s.
    ///
    /// Never much dearer than resolving everything: when the sources to
    /// redo come to half of them, or finding them has looked at more
    /// entries than there are sources (a name many keys are prefixes of,
    /// many links ending in `..`, a batch of many files), every link is
    /// resolved again instead.
    pub fn reresolve(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        if pending.is_empty() {
            return;
        }
        let all = self.files.len() + self.canvases.len();
        let mut sources: HashSet<Arc<str>> = HashSet::new();
        let mut looked = pending.len();
        for path in &pending {
            let name = file_key(path);
            let prefixes = name
                .char_indices()
                .map(|(i, _)| i)
                .chain([name.len()])
                .map(|i| &name[..i]);
            for prefix in prefixes {
                if let Some(found) = self.by_key.get(prefix) {
                    looked += found.len();
                    if looked > all && self.may_resolve_everything() {
                        return self.resolve_everything();
                    }
                    sources.extend(found.iter().cloned());
                }
            }
        }
        if sources.len() * 2 > all && self.may_resolve_everything() {
            return self.resolve_everything();
        }
        for source in sources {
            let links = match (self.files.get(&*source), self.canvases.get(&*source)) {
                (Some(meta), _) => note_links(meta),
                (None, Some(canvas)) => canvas_links(canvas),
                (None, None) => continue,
            };
            self.unresolve_links(&source);
            self.resolve_links(&source, &links);
        }
    }

    fn may_resolve_everything(&self) -> bool {
        #[cfg(test)]
        return !self.always_incremental;
        #[cfg(not(test))]
        true
    }

    /// Every note's and canvas's links resolved again, the keys kept.
    fn resolve_everything(&mut self) {
        self.resolved.clear();
        self.unresolved.clear();
        self.backlinks.clear();
        let all: Vec<(String, Vec<(String, bool)>)> = self
            .files
            .iter()
            .map(|(p, m)| (p.clone(), note_links(m)))
            .chain(
                self.canvases
                    .iter()
                    .map(|(p, c)| (p.clone(), canvas_links(c))),
            )
            .collect();
        for (path, links) in &all {
            self.resolve_links(path, links);
        }
    }

    /// Re-derives every link edge from scratch: what
    /// [`MetadataCache::reresolve`] does for the links that need it.
    pub fn reresolve_all(&mut self) {
        self.pending.clear();
        self.resolved.clear();
        self.unresolved.clear();
        self.backlinks.clear();
        self.by_key.clear();
        self.keys_of.clear();
        let files: Vec<(String, CachedMetadata)> = self
            .files
            .iter()
            .map(|(p, m)| (p.clone(), m.clone()))
            .collect();
        for (path, meta) in &files {
            self.link_edges(path, meta);
        }
        let canvases: Vec<(String, CanvasLinks)> = self
            .canvases
            .iter()
            .map(|(p, l)| (p.clone(), l.clone()))
            .collect();
        for (path, links) in &canvases {
            self.canvas_edges(path, links);
        }
    }

    /// Drops one note and every edge it contributed. The file stays known to
    /// the resolver only if `forget_path` is called too.
    pub fn remove_file(&mut self, path: &str) {
        if self.canvases.remove(path).is_some() {
            self.unlink_edges(path);
            return;
        }
        let Some(meta) = self.files.remove(path) else {
            return;
        };
        self.notes_revision = next_revision();
        self.unlink_edges(path);
        for tag in all_tags(&meta) {
            let key = tag.to_lowercase();
            if let Some(entry) = self.tags.get_mut(&key) {
                entry.count -= 1;
                entry.files.remove(path);
                if entry.count == 0 {
                    self.tags.remove(&key);
                }
            }
        }
    }

    /// Removes a path from link resolution (after a delete or rename).
    pub fn forget_path(&mut self, path: &str) {
        self.remove_file(path);
        if self.resolver.remove(path) {
            self.pending.insert(path.to_string());
        }
    }

    /// Resolved outgoing links of `path`: target path -> count.
    pub fn resolved_links(&self, path: &str) -> Option<&BTreeMap<String, usize>> {
        self.resolved.get(path)
    }

    /// Unresolved outgoing links of `path`: link text -> count.
    pub fn unresolved_links(&self, path: &str) -> Option<&BTreeMap<String, usize>> {
        self.unresolved.get(path)
    }

    /// Paths of the notes with at least one resolved link, embed or
    /// frontmatter link to `target`, and of the canvases with a card of it
    /// or a link to it in a card.
    pub fn sources_linking_to(&self, target: &str) -> impl Iterator<Item = &str> {
        self.backlinks
            .get(target)
            .into_iter()
            .flat_map(|s| s.iter().map(String::as_str))
    }

    /// Every link, embed and property link in other notes that resolves to
    /// `path`, grouped by source file in path order.
    pub fn backlinks(&self, path: &str) -> Vec<Backlink<'_>> {
        let Some(sources) = self.backlinks.get(path) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for source in sources {
            let Some(meta) = self.files.get(source) else {
                continue;
            };
            // Properties first, the order they are written in the file.
            for link in &meta.frontmatter_links {
                if self.resolver.resolve(&link.link, source) == Some(path) {
                    out.push(Backlink {
                        source: source.as_str(),
                        link: Cow::Owned(LinkCache {
                            link: link.link.clone(),
                            original: link.original.clone(),
                            display_text: link.display_text.clone(),
                            position: link.position,
                        }),
                        key: Some(link.key.as_str()),
                    });
                }
            }
            for link in meta.links.iter().chain(meta.embeds.iter()) {
                if self.resolver.resolve(&link.link, source) == Some(path) {
                    out.push(Backlink {
                        source: source.as_str(),
                        link: Cow::Borrowed(link),
                        key: None,
                    });
                }
            }
        }
        out
    }

    /// Tags across the vault keyed by lowercased name, in key order.
    pub fn tags(&self) -> &BTreeMap<String, TagEntry> {
        &self.tags
    }

    /// [`MetadataCache::tags`] counted over the notes `skip` leaves, which
    /// is what the Tags pane shows under Excluded files: Obsidian's
    /// `getTags()` does not count an excluded note's tags. A name is as the
    /// first counted note in path order wrote it.
    pub fn tags_without(&self, skip: impl Fn(&str) -> bool) -> BTreeMap<String, TagEntry> {
        let mut tags: BTreeMap<String, TagEntry> = BTreeMap::new();
        for (path, meta) in &self.files {
            if skip(path) {
                continue;
            }
            for tag in all_tags(meta) {
                let entry = tags.entry(tag.to_lowercase()).or_default();
                if entry.name.is_empty() {
                    entry.name = tag;
                }
                entry.count += 1;
                entry.files.insert(path.clone());
            }
        }
        tags
    }
}

/// A note's links, embeds and property links, as [`MetadataCache::edges`]
/// takes them.
fn note_links(meta: &CachedMetadata) -> Vec<(String, bool)> {
    meta.links
        .iter()
        .chain(meta.embeds.iter())
        .map(|l| l.link.as_str())
        .chain(meta.frontmatter_links.iter().map(|l| l.link.as_str()))
        .map(|l| (l.to_string(), false))
        .collect()
}

/// Each link's path: its text less the subpath and the alias.
fn link_paths(links: &[(String, bool)]) -> Vec<&str> {
    links
        .iter()
        .map(|(l, _)| scoria_markdown::parse_linktext(l).path)
        .collect()
}

/// A canvas's links, as [`MetadataCache::edges`] takes them.
fn canvas_links(canvas: &CanvasLinks) -> Vec<(String, bool)> {
    canvas
        .links()
        .map(|(link, card)| (link.to_string(), card))
        .collect()
}

/// One row of the All properties pane: a property key as the vault uses it.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyEntry {
    /// The key as `types.json` spells it, else as the first note (in path
    /// order) wrote it; counts merge casings.
    pub name: String,
    /// Notes whose properties block has the key.
    pub count: usize,
    /// The key's type by Obsidian's precedence (`types.json`, then the
    /// reserved keys, then the first note's value); `None` for a key whose
    /// value is a nested mapping, which Obsidian shows with a question mark
    /// rather than a type.
    pub ty: Option<PropertyType>,
}

/// Every property key in the vault, the way Obsidian's All properties pane
/// lists them (observed 1.14.4): one row per key merged case-insensitively,
/// with the keys `types.json` names listed even when no note uses them
/// (`cssclasses` at 0). Sorted by frequency, high to low, ties by name
/// case-insensitively, which puts digits before letters.
pub fn all_properties(cache: &MetadataCache, types: &PropertyTypes) -> Vec<PropertyEntry> {
    let mut out = known_properties(cache, types);
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// The same keys in the order they became known: those `types.json` names,
/// in the file's order, then the others as the notes are met (in path
/// order). This is the order a property row's name field offers them in
/// (Obsidian 1.15.1, `property-suggestions.mjs`, `s01`): the keys of
/// `metadataTypeManager.getAllProperties()` as it holds them, unsorted.
///
/// A key's type is `types.json`'s, else the one its first value gives. A
/// note holding the key with no value says nothing about the type: `k07:`
/// on the note a name was just picked on, met before the one note where it
/// is a number, would otherwise make it text for the whole vault, and
/// Obsidian's field for it stays a number field.
pub fn known_properties(cache: &MetadataCache, types: &PropertyTypes) -> Vec<PropertyEntry> {
    // Lowercased key -> entry, in first-seen order.
    let mut rows: Vec<PropertyEntry> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    // The entries whose type is still to be given by a value.
    let mut open: HashSet<usize> = HashSet::new();
    let mut insert = |name: &str, ty: Option<PropertyType>, count: usize, valued: bool| {
        let key = name.to_lowercase();
        match index.get(&key) {
            Some(&ix) => {
                rows[ix].count += count;
                if valued && open.remove(&ix) {
                    rows[ix].ty = ty;
                }
            }
            None => {
                if !valued {
                    open.insert(rows.len());
                }
                index.insert(key, rows.len());
                rows.push(PropertyEntry {
                    name: name.to_string(),
                    count,
                    ty,
                });
            }
        }
    };
    for (key, ty) in &types.types {
        insert(key, PropertyType::parse(ty), 0, true);
    }
    for (_, meta) in cache.files() {
        let Some(serde_yaml::Value::Mapping(map)) = &meta.frontmatter else {
            continue;
        };
        for (key, value) in map {
            let Some(key) = key.as_str() else {
                continue;
            };
            let reserved = reserved_type(key);
            let valued = reserved.is_some() || !value.is_null();
            let ty = reserved.map(Some).unwrap_or_else(|| inferred_type(value));
            insert(key, ty, 1, valued);
        }
    }
    rows
}

/// Every distinct value the notes hold under `key` (any case of it), a
/// list's items each a value of their own, sorted without regard to case:
/// what a text or list property's value field offers (Obsidian 1.15.1,
/// `property-suggestions.mjs`, `s07`: `Ada`, `ada`, `Bo`, and `done`,
/// `draft`, `Draft`, `in review`). Values that differ only in case are both
/// kept, in the order the notes are met (in path order). A list nested in a
/// list, a mapping, a checkbox and an empty value give nothing.
pub fn property_values(cache: &MetadataCache, key: &str) -> Vec<String> {
    let wanted = key.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |value: &serde_yaml::Value| {
        if let Some(s) = scalar_string(value) {
            if !s.is_empty() && seen.insert(s.clone()) {
                out.push(s);
            }
        }
    };
    for (_, meta) in cache.files() {
        let Some(serde_yaml::Value::Mapping(map)) = &meta.frontmatter else {
            continue;
        };
        for (k, value) in map {
            if k.as_str().is_none_or(|k| k.to_lowercase() != wanted) {
                continue;
            }
            match value {
                serde_yaml::Value::Sequence(items) => items.iter().for_each(&mut push),
                serde_yaml::Value::Bool(_) => {}
                other => push(other),
            }
        }
    }
    // Stable: values that differ only in case stay in the order met.
    out.sort_by_key(|v| v.to_lowercase());
    out
}

/// What Obsidian infers for a frontmatter value with no assigned type: the
/// rules of [`Value::inferred_type`], and `None` for a nested mapping.
fn inferred_type(value: &serde_yaml::Value) -> Option<PropertyType> {
    let v = match value {
        serde_yaml::Value::Mapping(_) => return None,
        serde_yaml::Value::Null => Value::Empty,
        serde_yaml::Value::Bool(b) => Value::Checkbox(*b),
        serde_yaml::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        serde_yaml::Value::String(s) => Value::Text(s.clone()),
        serde_yaml::Value::Sequence(_) => Value::List(Vec::new()),
        serde_yaml::Value::Tagged(t) => return inferred_type(&t.value),
    };
    Some(v.inferred_type())
}

/// Inline and frontmatter tags of one note, without `#`, in document order
/// (frontmatter first), as Obsidian's `getAllTags` returns them.
pub fn all_tags(meta: &CachedMetadata) -> Vec<String> {
    let mut out = frontmatter_tags(meta);
    out.extend(
        meta.tags
            .iter()
            .map(|t| t.tag.trim_start_matches('#').to_string()),
    );
    out
}

/// Tags declared in the `tags` (or legacy `tag`) property: a list, or a
/// string split on commas and whitespace; a leading `#` is dropped.
pub fn frontmatter_tags(meta: &CachedMetadata) -> Vec<String> {
    frontmatter_strings(meta, &["tags", "tag"])
        .into_iter()
        .map(|t| t.trim_start_matches('#').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

/// Aliases declared in the `aliases` (or legacy `alias`) property.
pub fn frontmatter_aliases(meta: &CachedMetadata) -> Vec<String> {
    frontmatter_strings(meta, &["aliases", "alias"])
}

fn frontmatter_strings(meta: &CachedMetadata, keys: &[&str]) -> Vec<String> {
    let Some(serde_yaml::Value::Mapping(map)) = &meta.frontmatter else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in keys {
        match map.get(serde_yaml::Value::String((*key).to_string())) {
            Some(serde_yaml::Value::Sequence(items)) => {
                for item in items {
                    if let Some(s) = scalar_string(item) {
                        out.push(s);
                    }
                }
            }
            Some(value) => {
                if let Some(s) = scalar_string(value) {
                    out.extend(
                        s.split(|c: char| c == ',' || c.is_whitespace())
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .map(str::to_string),
                    );
                }
            }
            None => {}
        }
    }
    out
}

fn scalar_string(value: &serde_yaml::Value) -> Option<String> {
    match value {
        serde_yaml::Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        serde_yaml::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index_markdown;

    fn cache() -> MetadataCache {
        let notes = [
            (
                "Home.md",
                "---\ntags: [Project, inbox]\naliases: Start\n---\n# Home\n[[Plan]] and [[Plan#Goals]] and [[missing]] #project\n![[pic.png]]",
            ),
            ("Projects/Plan.md", "Back to [[Home|home]]. #Inbox/weekly\n- [[Plan]] self"),
            ("Projects/Notes.md", "[[Projects/Plan]] [[Home]] [[Home]]"),
        ];
        let resolver = LinkResolver::new([
            "Home.md",
            "Projects/Plan.md",
            "Projects/Notes.md",
            "Assets/pic.png",
        ]);
        MetadataCache::new(
            resolver,
            notes.iter().map(|(p, src)| (*p, index_markdown(src))),
        )
    }

    #[test]
    fn resolved_and_unresolved_links_count_occurrences() {
        let c = cache();
        let home = c.resolved_links("Home.md").unwrap();
        assert_eq!(home.get("Projects/Plan.md"), Some(&2));
        assert_eq!(home.get("Assets/pic.png"), Some(&1));
        assert_eq!(
            c.unresolved_links("Home.md").unwrap().get("missing"),
            Some(&1)
        );
        let notes = c.resolved_links("Projects/Notes.md").unwrap();
        assert_eq!(notes.get("Home.md"), Some(&2));
        assert!(c.unresolved_links("Projects/Notes.md").is_none());
    }

    #[test]
    fn backlinks_list_each_occurrence_with_its_position() {
        let c = cache();
        let links = c.backlinks("Home.md");
        let sources: Vec<&str> = links.iter().map(|b| b.source).collect();
        assert_eq!(
            sources,
            vec!["Projects/Notes.md", "Projects/Notes.md", "Projects/Plan.md"]
        );
        assert_eq!(links[2].link.display_text.as_deref(), Some("home"));
        assert_eq!(links[2].link.position.start.line, 0);
        let plan = c.backlinks("Projects/Plan.md");
        assert_eq!(
            plan.len(),
            4,
            "two from Home, one from Notes, one self link"
        );
        assert!(c.backlinks("Assets/pic.png").len() == 1);
        assert!(c.backlinks("nope.md").is_empty());
    }

    /// A canvas's record as Obsidian 1.15.1 keeps it (the probe's canvas,
    /// `gate-day7.mjs` step s42): its file cards and the links in its text
    /// cards are resolved and unresolved links of the canvas, and so
    /// backlinks of what they reach.
    #[test]
    fn a_canvas_is_a_source_of_links() {
        let canvas = r##"{"nodes":[
            {"id":"a1","type":"text","text":"[[No Such Note D7]] and ![[Tech Stack]] and [md](Infrastructure.md) and #d7tag","x":0,"y":0,"width":250,"height":60},
            {"id":"a2","type":"file","file":"Tech Stack.md","subpath":"#Databases","x":0,"y":100,"width":400,"height":400},
            {"id":"a3","type":"file","file":"Gone D7.md","x":0,"y":600,"width":400,"height":400},
            {"id":"a4","type":"group","label":"[[Infrastructure]]","x":-20,"y":-20,"width":500,"height":100}],
            "edges":[{"id":"e1","fromNode":"a1","toNode":"a2","label":"[[Infrastructure]]"}]}"##;
        let mut c = MetadataCache::new(
            LinkResolver::new(["Infrastructure.md", "Tech Stack.md", "Board.canvas"]),
            [
                ("Infrastructure.md", index_markdown("[[Tech Stack]]")),
                ("Tech Stack.md", index_markdown("# Databases\n\n#real")),
            ],
        );
        c.insert_canvas("Board.canvas".into(), crate::index_canvas(canvas));
        let check = |c: &MetadataCache| {
            let resolved = c.resolved_links("Board.canvas").unwrap();
            assert_eq!(resolved.get("Infrastructure.md"), Some(&1));
            assert_eq!(resolved.get("Tech Stack.md"), Some(&2));
            let unresolved = c.unresolved_links("Board.canvas").unwrap();
            assert_eq!(
                unresolved.iter().collect::<Vec<_>>(),
                [
                    (&"Gone D7".to_string(), &1),
                    (&"No Such Note D7".to_string(), &1)
                ]
            );
            let back = c.canvas_backlinks("Tech Stack.md");
            assert_eq!(back.len(), 2);
            assert_eq!(back[0].source, "Board.canvas");
            let (text, link) = back[0].context.unwrap();
            assert_eq!(
                &text[link.position.start.offset..link.position.end.offset],
                "![[Tech Stack]]"
            );
            assert_eq!(back[1].context, None, "the file card");
            assert_eq!(
                c.sources_linking_to("Tech Stack.md").collect::<Vec<_>>(),
                ["Board.canvas", "Infrastructure.md"]
            );
            // The notes' own rows are the notes': a canvas adds none.
            assert_eq!(c.backlinks("Tech Stack.md").len(), 1);
            // And it is no note: no record, no tag.
            assert!(c.file("Board.canvas").is_none());
            assert_eq!(c.files().count(), 2);
            assert!(c.tags().contains_key("real") && !c.tags().contains_key("d7tag"));
        };
        check(&c);
        c.reresolve();
        check(&c);
        // The canvas saved again without its cards, then deleted.
        c.insert_canvas("Board.canvas".into(), crate::index_canvas("{}"));
        assert!(c.resolved_links("Board.canvas").is_none());
        assert!(c.canvas_backlinks("Tech Stack.md").is_empty());
        c.insert_canvas("Board.canvas".into(), crate::index_canvas(canvas));
        c.forget_path("Board.canvas");
        assert!(c.canvas_backlinks("Tech Stack.md").is_empty());
        assert_eq!(c.canvases().count(), 0);
        assert_eq!(
            c.sources_linking_to("Tech Stack.md").collect::<Vec<_>>(),
            ["Infrastructure.md"]
        );
    }

    #[test]
    fn a_link_written_in_a_property_is_a_backlink() {
        let source = "---\ntitle: Source\nrelated: \"[[Target]]\"\n---\nNo link in the body.\n";
        let c = MetadataCache::new(
            LinkResolver::new(["Source.md", "Target.md"]),
            [
                ("Source.md", index_markdown(source)),
                ("Target.md", index_markdown("# Target")),
            ],
        );
        assert_eq!(
            c.resolved_links("Source.md").unwrap().get("Target.md"),
            Some(&1)
        );
        let back = c.backlinks("Target.md");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].source, "Source.md");
        assert_eq!(back[0].key, Some("related"));
        let at = back[0].link.position;
        assert_eq!(at.start.line, 2);
        assert_eq!(&source[at.start.offset..at.end.offset], "[[Target]]");
    }

    #[test]
    fn an_empty_angle_destination_in_a_property_is_the_note_itself() {
        // 1.15.1: `v: "[x](<>)"` is listed with the link `""`, which counts
        // once in the note's own `resolvedLinks` and makes it its own backlink.
        let c = MetadataCache::new(
            LinkResolver::new(["Self.md"]),
            [("Self.md", index_markdown("---\nv: \"[x](<>)\"\n---\n"))],
        );
        assert_eq!(
            c.resolved_links("Self.md").unwrap().get("Self.md"),
            Some(&1)
        );
        assert!(c.unresolved_links("Self.md").is_none());
        let back = c.backlinks("Self.md");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].key, Some("v"));
    }

    #[test]
    fn property_occurrences_come_before_body_ones() {
        let c = MetadataCache::new(
            LinkResolver::new(["Source.md", "Target.md"]),
            [
                (
                    "Source.md",
                    index_markdown(
                        "---\nrelated:\n  - \"[[Target]]\"\n---\nAlso [[Target|here]].\n",
                    ),
                ),
                ("Target.md", index_markdown("# Target")),
            ],
        );
        let back = c.backlinks("Target.md");
        let keys: Vec<Option<&str>> = back.iter().map(|b| b.key).collect();
        assert_eq!(keys, vec![Some("related.0"), None]);
        assert_eq!(back[1].link.display_text.as_deref(), Some("here"));
    }

    /// The order a property row's name field lists the vault's keys in, and
    /// the values a value field lists (Obsidian 1.15.1,
    /// `property-suggestions.mjs`).
    #[test]
    fn known_properties_keep_the_order_met_and_values_sort_without_case() {
        let c = MetadataCache::new(
            LinkResolver::new(["a.md", "b.md", "c.md"]),
            [
                (
                    "a.md",
                    index_markdown(
                        "---\nstatus: draft\nauthor: Ada\ntopics: [rock, ash]\nn: 3\n---\n",
                    ),
                ),
                (
                    "b.md",
                    index_markdown(
                        "---\nSTATUS: done\nzeta: 1\ntopics:\n  - Basalt\n  - ash\n  - [nested]\ndone: true\n---\n",
                    ),
                ),
                (
                    "c.md",
                    index_markdown("---\nstatus: Draft\nauthor: ada\nalpha:\nn: 3\n---\n"),
                ),
            ],
        );
        let mut types = PropertyTypes::default();
        types.types.insert("unused".into(), "number".into());
        types.types.insert("topics".into(), "multitext".into());
        let known = known_properties(&c, &types);
        let names: Vec<&str> = known.iter().map(|e| e.name.as_str()).collect();
        // `types.json` first, in its order; then each key where it is first
        // met, casings merged under the first spelling.
        assert_eq!(
            names,
            ["unused", "topics", "status", "author", "n", "zeta", "done", "alpha"]
        );
        assert_eq!(known[0].ty, Some(PropertyType::Number));
        assert_eq!(known[0].count, 0);
        assert_eq!(known[2].count, 3);
        assert_eq!(known[4].ty, Some(PropertyType::Number));
        // A key with no value where it is first met takes its type from
        // the first note that gives it one, and keeps its place.
        let mut blank_first = MetadataCache::default();
        blank_first.insert_file("a.md".into(), index_markdown("---\nk07:\nwhen:\n---\n"));
        blank_first.insert_file(
            "b.md".into(),
            index_markdown("---\nother: x\nk07: 7\n---\n"),
        );
        blank_first.insert_file("c.md".into(), index_markdown("---\nk07: seven\n---\n"));
        let later = known_properties(&blank_first, &PropertyTypes::default());
        let seen: Vec<_> = later
            .iter()
            .map(|e| (e.name.as_str(), e.ty, e.count))
            .collect();
        assert_eq!(
            seen,
            [
                ("k07", Some(PropertyType::Number), 3),
                ("when", Some(PropertyType::Text), 1),
                ("other", Some(PropertyType::Text), 1),
            ]
        );
        // The pane's order is the same rows by frequency.
        assert_eq!(all_properties(&c, &types).len(), known.len());

        assert_eq!(property_values(&c, "status"), ["done", "draft", "Draft"]);
        assert_eq!(property_values(&c, "author"), ["Ada", "ada"]);
        assert_eq!(property_values(&c, "topics"), ["ash", "Basalt", "rock"]);
        assert_eq!(property_values(&c, "n"), ["3"]);
        assert!(property_values(&c, "done").is_empty());
        assert!(property_values(&c, "alpha").is_empty());
        assert!(property_values(&c, "missing").is_empty());
    }

    /// What is worked out from every note is kept by this number: it moves
    /// with each note put in, replaced or dropped, stays for a file that is
    /// no note, and a cache built in another's place has none of its numbers.
    #[test]
    fn the_notes_revision_moves_with_every_change_to_a_note() {
        let mut c = MetadataCache::default();
        assert_eq!(c.notes_revision(), 0);
        c.insert_file("a.md".into(), index_markdown("---\nk: 1\n---\n"));
        let first = c.notes_revision();
        assert_ne!(first, 0);
        c.add_path("picture.png");
        c.reresolve();
        c.remove_file("not there.md");
        assert_eq!(c.notes_revision(), first);
        c.insert_file("a.md".into(), index_markdown("---\nk: 2\n---\n"));
        let second = c.notes_revision();
        assert_ne!(second, first);
        c.remove_file("a.md");
        let third = c.notes_revision();
        assert!(third != second && third != first);
        let other = MetadataCache::new(
            LinkResolver::new(["a.md"]),
            [("a.md", index_markdown("---\nk: 3\n---\n"))],
        );
        assert!(![0, first, second, third].contains(&other.notes_revision()));
    }

    #[test]
    fn all_properties_merges_casings_lists_typed_keys_and_sorts_by_frequency() {
        let mut c = MetadataCache::default();
        c.insert_file(
            "b/Note B.md".into(),
            index_markdown("---\nstatus: draft\nzebra: 1\n---\n"),
        );
        c.insert_file(
            "a/Note A.md".into(),
            index_markdown(
                "---\nStatus: done\nzebra: 2\ndue: 2026-10-22\ndone: true\nshelf:\n  row: 1\ntags: [x]\n2026-10-20: hi\n---\n",
            ),
        );
        let mut types = PropertyTypes::default();
        types.types.insert("tags".into(), "tags".into());
        types.types.insert("aliases".into(), "aliases".into());
        types.types.insert("cssclasses".into(), "multitext".into());
        types.types.insert("zebra".into(), "datetime".into());
        let rows = all_properties(&c, &types);
        let names: Vec<(&str, usize)> = rows.iter().map(|r| (r.name.as_str(), r.count)).collect();
        assert_eq!(
            names,
            vec![
                ("Status", 2),
                ("zebra", 2),
                ("2026-10-20", 1),
                ("done", 1),
                ("due", 1),
                ("shelf", 1),
                ("tags", 1),
                ("aliases", 0),
                ("cssclasses", 0),
            ]
        );
        let ty = |n: &str| rows.iter().find(|r| r.name == n).unwrap().ty;
        assert_eq!(ty("zebra"), Some(PropertyType::DateTime));
        assert_eq!(ty("Status"), Some(PropertyType::Text));
        assert_eq!(ty("due"), Some(PropertyType::Date));
        assert_eq!(ty("done"), Some(PropertyType::Checkbox));
        assert_eq!(ty("shelf"), None);
        assert_eq!(ty("tags"), Some(PropertyType::Tags));
        assert_eq!(ty("cssclasses"), Some(PropertyType::MultiText));
    }

    #[test]
    fn tags_merge_frontmatter_and_inline_case_insensitively() {
        let c = cache();
        let tags = c.tags();
        let project = tags.get("project").unwrap();
        assert_eq!(project.name, "Project");
        assert_eq!(project.count, 2);
        assert_eq!(project.files.len(), 1);
        let inbox = tags.get("inbox").unwrap();
        assert_eq!(inbox.count, 1);
        assert_eq!(tags.get("inbox/weekly").unwrap().name, "Inbox/weekly");
        assert_eq!(tags.len(), 3);
    }

    #[test]
    fn tags_without_skips_the_notes_it_is_told_to() {
        let c = cache();
        assert_eq!(&c.tags_without(|_| false), c.tags());
        let tags = c.tags_without(|p| p.starts_with("Projects/"));
        let names: Vec<(&str, usize)> = tags.values().map(|t| (t.name.as_str(), t.count)).collect();
        assert_eq!(names, [("inbox", 1), ("Project", 2)]);
        assert!(c.tags_without(|_| true).is_empty());
    }

    #[test]
    fn frontmatter_helpers_accept_lists_and_strings() {
        let meta = index_markdown("---\ntags: \"#a, b  c\"\naliases:\n  - One\n  - Two\n---\n");
        assert_eq!(frontmatter_tags(&meta), vec!["a", "b", "c"]);
        assert_eq!(frontmatter_aliases(&meta), vec!["One", "Two"]);
        let none = index_markdown("plain");
        assert!(frontmatter_tags(&none).is_empty());
    }

    #[test]
    fn removing_a_file_drops_its_edges_and_tags() {
        let mut c = cache();
        c.remove_file("Projects/Notes.md");
        let home = c.backlinks("Home.md");
        assert_eq!(home.len(), 1);
        assert!(c.resolved_links("Projects/Notes.md").is_none());
        c.forget_path("Home.md");
        assert!(c.tags().get("project").is_none());
        assert!(c.resolve("Home", "x.md").is_none());
        // Plan's link to Home is now unresolved after re-indexing Plan.
        let plan = index_markdown("Back to [[Home|home]].");
        c.insert_file("Projects/Plan.md".into(), plan);
        assert_eq!(
            c.unresolved_links("Projects/Plan.md").unwrap().get("Home"),
            Some(&1)
        );
        // Home comes back: re-resolving turns the unresolved link into a backlink.
        c.insert_file("Home.md".into(), index_markdown("# Home"));
        c.reresolve();
        assert!(c.unresolved_links("Projects/Plan.md").is_none());
        assert_eq!(c.backlinks("Home.md").len(), 1);
        c.add_path("Assets/new.png");
        assert_eq!(c.resolve("new.png", "Home.md"), Some("Assets/new.png"));
    }

    /// Fails unless `c`'s edges, once [`MetadataCache::reresolve`] has
    /// caught up, are the ones a full re-resolve derives.
    #[track_caller]
    fn assert_caught_up(c: &mut MetadataCache, step: &str) {
        c.reresolve();
        assert!(c.pending.is_empty());
        let mut full = c.clone();
        full.reresolve_all();
        assert_eq!(c.resolved, full.resolved, "resolved links after {step}");
        assert_eq!(
            c.unresolved, full.unresolved,
            "unresolved links after {step}"
        );
        assert_eq!(c.backlinks, full.backlinks, "backlinks after {step}");
        assert_eq!(c.by_key, full.by_key, "link keys after {step}");
        assert_eq!(c.keys_of, full.keys_of, "link keys after {step}");
    }

    fn target<'a>(c: &'a MetadataCache, source: &str) -> Vec<&'a str> {
        c.resolved_links(source)
            .map(|r| r.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_note_that_shadows_another_takes_its_links_and_gives_them_back() {
        let mut c = MetadataCache::new(
            LinkResolver::new(["Far/Away/Note.md", "Other.md", "Deep/Src.md"]),
            [
                ("Far/Away/Note.md", index_markdown("x")),
                ("Other.md", index_markdown("[[Note]] [[note#H|n]]")),
                ("Deep/Src.md", index_markdown("[[Note]]")),
            ],
        );
        c.always_incremental = true;
        assert_caught_up(&mut c, "load");
        assert_eq!(target(&c, "Other.md"), ["Far/Away/Note.md"]);
        // A shorter path wins.
        c.insert_file("Mid/Note.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "a shorter one");
        assert_eq!(target(&c, "Other.md"), ["Mid/Note.md"]);
        // The source's own folder wins over the shorter one.
        c.insert_file("Deep/NOTE.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "one in the source's folder");
        assert_eq!(target(&c, "Deep/Src.md"), ["Deep/NOTE.md"]);
        assert_eq!(target(&c, "Other.md"), ["Mid/Note.md"]);
        // The root wins over everything.
        c.insert_file("Note.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "one at the root");
        assert_eq!(target(&c, "Other.md"), ["Note.md"]);
        assert_eq!(target(&c, "Deep/Src.md"), ["Note.md"]);
        assert!(c.backlinks("Mid/Note.md").is_empty());
        // And going away un-shadows them again, one at a time.
        c.forget_path("Note.md");
        assert_caught_up(&mut c, "the root one gone");
        assert_eq!(target(&c, "Deep/Src.md"), ["Deep/NOTE.md"]);
        assert_eq!(target(&c, "Other.md"), ["Mid/Note.md"]);
        // A rename out of the shadowing name, and one more out of the way.
        c.forget_path("Mid/Note.md");
        c.insert_file("Mid/Renamed.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "a rename");
        assert_eq!(target(&c, "Other.md"), ["Deep/NOTE.md"]);
        c.forget_path("Deep/NOTE.md");
        c.insert_file("Deep/Other name.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "another rename");
        assert_eq!(target(&c, "Other.md"), ["Far/Away/Note.md"]);
        assert_eq!(c.backlinks("Far/Away/Note.md").len(), 3);
    }

    #[test]
    fn an_unresolved_link_resolves_when_its_note_comes_and_not_when_it_goes() {
        let mut c = MetadataCache::new(
            LinkResolver::new(["A.md", "Sub/B.md"]),
            [
                (
                    "A.md",
                    index_markdown("[[Missing]] [[Sub/Later]] [[../Up]]"),
                ),
                (
                    "Sub/B.md",
                    index_markdown("[[../Up]] [[./Here]] [[/Missing.md]]"),
                ),
            ],
        );
        c.always_incremental = true;
        assert_caught_up(&mut c, "load");
        assert_eq!(c.unresolved_links("A.md").unwrap().len(), 3);
        c.insert_file("Missing.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "Missing made");
        assert_eq!(target(&c, "A.md"), ["Missing.md"]);
        assert_eq!(target(&c, "Sub/B.md"), ["Missing.md"]);
        c.insert_file("Sub/Later.md".into(), index_markdown(""));
        c.insert_file("Up.md".into(), index_markdown(""));
        c.insert_file("Sub/Here.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "three made at once");
        assert_eq!(
            target(&c, "Sub/B.md"),
            ["Missing.md", "Sub/Here.md", "Up.md"]
        );
        assert_eq!(target(&c, "A.md"), ["Missing.md", "Sub/Later.md"]);
        c.forget_path("Missing.md");
        c.insert_file("Found.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "Missing renamed");
        assert_eq!(c.unresolved_links("A.md").unwrap().get("Missing"), Some(&1));
        assert!(c.backlinks("Found.md").is_empty());
    }

    #[test]
    fn attachments_and_canvases_come_and_go_from_link_resolution() {
        let mut c = MetadataCache::new(
            LinkResolver::new(["Home.md"]),
            [(
                "Home.md",
                index_markdown("![[pic.png]] [[pic]] ![[Board.canvas]] [[doc.pdf#page=2]]"),
            )],
        );
        let canvas = r#"{"nodes":[
            {"id":"a","type":"file","file":"Assets/pic.png","x":0,"y":0,"width":1,"height":1},
            {"id":"b","type":"file","file":"Home.md","x":0,"y":0,"width":1,"height":1},
            {"id":"c","type":"text","text":"[[pic]] [[Later]]","x":0,"y":0,"width":1,"height":1}]}"#;
        c.insert_canvas("Board.canvas".into(), crate::index_canvas(canvas));
        c.always_incremental = true;
        assert_caught_up(&mut c, "load");
        assert_eq!(target(&c, "Home.md"), ["Board.canvas"]);
        c.add_path("Assets/pic.png");
        c.add_path("doc.pdf");
        assert_caught_up(&mut c, "attachments added");
        assert_eq!(
            target(&c, "Home.md"),
            ["Assets/pic.png", "Board.canvas", "doc.pdf"]
        );
        assert_eq!(target(&c, "Board.canvas"), ["Assets/pic.png", "Home.md"]);
        // A note of the same name takes the link without an extension.
        c.insert_file("Notes/pic.md".into(), index_markdown("[[Board]]"));
        assert_caught_up(&mut c, "a note named as the picture");
        assert_eq!(c.resolve("pic", "Home.md"), Some("Notes/pic.md"));
        assert_eq!(c.backlinks("Notes/pic.md").len(), 1);
        c.insert_file("Later.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "a note a text card names");
        assert_eq!(c.canvas_backlinks("Later.md").len(), 1);
        c.forget_path("Assets/pic.png");
        c.forget_path("Board.canvas");
        assert_caught_up(&mut c, "the picture and the canvas gone");
        assert_eq!(
            c.unresolved_links("Home.md").unwrap().get("pic.png"),
            Some(&1)
        );
        c.add_path("Assets/PIC.PNG");
        assert_caught_up(&mut c, "the picture back in capitals");
        assert_eq!(c.resolve("pic.png", "Home.md"), Some("Assets/PIC.PNG"));
    }

    #[test]
    fn the_final_sigma_is_folded_as_the_resolver_lowercases() {
        let mut c = MetadataCache::new(
            LinkResolver::new(["A.md"]),
            [("A.md", index_markdown("[[ΟΔΟΣ]] [[Σοφος.md]]"))],
        );
        c.always_incremental = true;
        c.insert_file("Οδος.md".into(), index_markdown(""));
        c.insert_file("Dir/ΣΟΦΟΣ.md".into(), index_markdown(""));
        assert_caught_up(&mut c, "Greek names");
        assert_eq!(target(&c, "A.md"), ["Dir/ΣΟΦΟΣ.md", "Οδος.md"]);
    }

    /// Hundreds of random adds, removes and renames of notes, attachments
    /// and canvases over a few names that shadow one another, a batch at a
    /// time, each checked against a full re-resolve.
    #[test]
    fn incremental_reresolve_matches_a_full_one_over_random_changes() {
        // Folders named as notes are, names equal only without case (the
        // dotted capital I, the final sigma) or not at all (`ß` and `SS`,
        // composed and decomposed é), dotted names.
        const FOLDERS: [&str; 7] = ["", "A", "A/B", "Deep/Nested", "a", "Note", "İx"];
        const NAMES: [&str; 13] = [
            "Note", "note", "Plan", "pic", "v1.2", "Οδος", "ΟΔΟΣ", "İx", "i̇x", "ß", "SS", "\u{e9}",
            "e\u{301}",
        ];
        const EXTS: [&str; 4] = ["md", "md", "png", "canvas"];
        const LINKS: [&str; 30] = [
            "İX",
            "i̇x",
            "ß",
            "ss",
            "\u{e9}",
            "e\u{301}",
            "a.b",
            "Note/Plan",
            "Note/..",
            "İx/Note",
            "v1",
            "Οδοσ",
            "Note",
            "note.md",
            "A/Note",
            "../Note",
            "./Plan",
            "Plan#H",
            "pic.png",
            "pic",
            "Missing",
            "A/..",
            "#Heading",
            "B/Plan",
            "/Note",
            "ΟΔΟΣ",
            "v1.2",
            "Deep/Nested/pic",
            "..",
            "a/b/plan.md",
        ];
        let put = |c: &mut MetadataCache, path: &str, links: &[&str]| {
            if path.ends_with(".md") {
                let body: String = links.iter().map(|l| format!("[[{l}]] ")).collect();
                c.insert_file(path.to_string(), index_markdown(&body));
            } else if path.ends_with(".canvas") {
                let nodes: Vec<String> = links
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        format!(
                            r#"{{"id":"n{i}","type":"text","text":"[[{l}]]","x":0,"y":0,"width":1,"height":1}},{{"id":"f{i}","type":"file","file":"{l}.md","x":0,"y":0,"width":1,"height":1}}"#
                        )
                    })
                    .collect();
                let json = format!(r#"{{"nodes":[{}]}}"#, nodes.join(","));
                c.insert_canvas(path.to_string(), crate::index_canvas(&json));
            } else {
                c.add_path(path);
            }
        };
        for start in [0x5eed_1234_abcd_0042_u64, 1, 2, 3, 0xdead_beef] {
            let mut seed: u64 = start;
            let mut next = move |n: usize| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 33) as usize) % n
            };
            // Half the runs with the fall-back to a full pass, half without.
            let mut c = MetadataCache {
                always_incremental: start % 2 == 0,
                ..MetadataCache::default()
            };
            let mut present: Vec<String> = Vec::new();
            for round in 0..250 {
                for _ in 0..1 + next(3) {
                    let folder = FOLDERS[next(FOLDERS.len())];
                    let stem = match folder {
                        "" => NAMES[next(NAMES.len())].to_string(),
                        f => format!("{f}/{}", NAMES[next(NAMES.len())]),
                    };
                    let path = format!("{stem}.{}", EXTS[next(EXTS.len())]);
                    let links: Vec<&str> = (0..next(5)).map(|_| LINKS[next(LINKS.len())]).collect();
                    match next(6) {
                        // A folder moved: everything in it, in one batch.
                        5 => {
                            let (from, to) = (FOLDERS[next(FOLDERS.len())], folder);
                            if from.is_empty() || from == to {
                                continue;
                            }
                            for ix in 0..present.len() {
                                let Some(rest) = present[ix].strip_prefix(&format!("{from}/"))
                                else {
                                    continue;
                                };
                                let new = match to {
                                    "" => rest.to_string(),
                                    to => format!("{to}/{rest}"),
                                };
                                if present.contains(&new) {
                                    continue;
                                }
                                let old = std::mem::replace(&mut present[ix], new.clone());
                                c.forget_path(&old);
                                put(&mut c, &new, &links);
                            }
                        }
                        // Made and deleted again in one batch.
                        4 if !present.contains(&path) => {
                            put(&mut c, &path, &links);
                            c.forget_path(&path);
                        }
                        0 if !present.is_empty() => {
                            let gone = present.swap_remove(next(present.len()));
                            c.forget_path(&gone);
                        }
                        // A rename to the new stem, keeping the kind.
                        1 if !present.is_empty() => {
                            let ix = next(present.len());
                            let old = present[ix].clone();
                            let ext = old.rsplit_once('.').map_or("md", |(_, e)| e);
                            let new = format!("{stem}.{ext}");
                            if !present.contains(&new) {
                                c.forget_path(&old);
                                put(&mut c, &new, &links);
                                present[ix] = new;
                            }
                        }
                        _ => {
                            put(&mut c, &path, &links);
                            if !present.contains(&path) {
                                present.push(path);
                            }
                        }
                    }
                }
                assert_caught_up(&mut c, &format!("round {round} of run {start:#x}"));
            }
            assert!(c.len() > 3, "the run kept some notes");
        }
    }

    #[test]
    fn a_case_only_rename_from_another_program_keeps_its_links() {
        let mut c = MetadataCache::new(
            LinkResolver::new(["note.md", "Sub/x.md"]),
            [
                ("note.md", index_markdown("[[#H]] [[/note]]")),
                (
                    "Sub/x.md",
                    index_markdown("[[/Note]] [[../note.md]] [[NOTE]]"),
                ),
            ],
        );
        c.always_incremental = true;
        // The watcher's batch, sorted: the new path, then the old one gone.
        c.insert_file("Note.md".into(), index_markdown("[[#H]] [[/note]]"));
        c.forget_path("note.md");
        assert_caught_up(&mut c, "a case-only rename");
        assert_eq!(target(&c, "Sub/x.md"), ["Note.md"]);
        assert_eq!(target(&c, "Note.md"), ["Note.md"]);
        assert_eq!(c.backlinks("Note.md").len(), 5);
    }

    /// The fastest of three runs of `f`, after `setup` each time.
    fn fastest<T>(mut setup: impl FnMut() -> T, mut f: impl FnMut(T)) -> std::time::Duration {
        (0..3)
            .map(|_| {
                let input = setup();
                let t = std::time::Instant::now();
                f(input);
                t.elapsed()
            })
            .min()
            .unwrap()
    }

    /// A note every other note links to: making or renaming a file under
    /// its name, or re-indexing every note, costs about what resolving
    /// everything again does, not that times the number of notes (a list
    /// of sources per key made each re-index walk the hub's whole list).
    #[test]
    fn a_hub_note_keeps_reresolving_within_a_full_pass() {
        const NOTES: usize = 4000;
        let notes: Vec<(String, CachedMetadata)> = (0..NOTES)
            .map(|i| (format!("N{i}.md"), index_markdown("[[Home]] [[Home#Top]]")))
            .chain([("Home.md".to_string(), index_markdown("# Top"))])
            .collect();
        let paths: Vec<&str> = notes.iter().map(|(p, _)| p.as_str()).collect();
        let build = || MetadataCache::new(LinkResolver::new(&paths), notes.clone());
        let hub = build();
        let full = fastest(|| hub.clone(), |mut c| c.reresolve_all());
        let new = fastest(|| (), |_| drop(build()));
        let made = fastest(
            || {
                let mut c = hub.clone();
                c.insert_file("Home 2.md".into(), index_markdown(""));
                c
            },
            |mut c| c.reresolve(),
        );
        let renamed = fastest(
            || hub.clone(),
            |mut c| {
                c.forget_path("Home.md");
                c.insert_file("Homepage.md".into(), index_markdown("# Top"));
                c.reresolve();
            },
        );
        let reindexed = fastest(
            || hub.clone(),
            |mut c| {
                for (path, meta) in &notes {
                    c.insert_file(path.clone(), meta.clone());
                }
            },
        );
        assert!(made <= full * 2, "made {made:?}, a full pass {full:?}");
        assert!(
            renamed <= full * 2,
            "renamed {renamed:?}, a full pass {full:?}"
        );
        assert!(
            reindexed <= new * 3,
            "re-indexed {reindexed:?}, built {new:?}"
        );
        let mut c = hub.clone();
        c.forget_path("Home.md");
        c.insert_file("Homepage.md".into(), index_markdown("# Top"));
        assert_caught_up(&mut c, "the hub renamed");
        assert_eq!(c.unresolved_links("N7.md").unwrap().get("Home"), Some(&2));
    }
}
