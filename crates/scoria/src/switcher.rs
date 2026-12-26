//! The quick switcher (Ctrl+O): fuzzy search over file paths, aliases,
//! bookmarks and the link targets no file resolves to, recent files while
//! the query is empty. A query nothing matches is offered as a note to
//! create. Enter opens the row here, Mod+Enter in a new tab, Mod+Alt+Enter
//! to the right, Mod+Alt+Shift+Enter in a new window; Shift+Enter creates the
//! query, Mod+Shift+Enter in a new tab. Read from Obsidian 1.15.1
//! (`tools/obsidian-probe/switcher-keys.mjs`, 2026-12-24).

use crate::a11y::{Accessible, ListFocus};
use crate::assets::icon;
use crate::keys::OS;
use crate::superseded::Generation;
use crate::text_input::{InputEvent, TextInput};
use crate::theme::Theme;
use crate::workspace::VaultState;
use gpui::{
    actions, div, prelude::*, px, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, HighlightStyle, KeyBinding, MouseButton, ScrollHandle, SharedString,
    StyledText, Subscription, Window,
};
use scoria_cache::frontmatter_aliases;
use scoria_formats::bookmarks::Bookmark;
use scoria_formats::config::SwitcherConfig;
use scoria_formats::FileKind;
use scoria_search::fuzzy_match;
use serde_json::{json, Value};
use std::ops::Range;
use std::sync::Arc;

actions!(
    quick_switcher,
    [
        CreateFromQuery,
        CreateInNewTab,
        OpenHere,
        OpenInNewTab,
        OpenToTheRight,
        OpenInNewWindow
    ]
);

/// Every Enter the switcher answers besides the text field's own plain
/// Enter. The bindings sit in a context of their own above the field, which
/// binds none of them, so without them Shift+Enter reached the field as a
/// typed "\n" (Parity gate day 1, D6). Mod is Obsidian's: Ctrl, and Cmd on
/// macOS. Alt alone changes nothing, and Alt+Shift does not create (`s04`).
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("QuickSwitcher");
    let [create, create_tab, alt, alt_shift, tab, right, window] = enter_keys();
    cx.bind_keys([
        KeyBinding::new(create, CreateFromQuery, ctx),
        KeyBinding::new(create_tab, CreateInNewTab, ctx),
        KeyBinding::new(alt, OpenHere, ctx),
        KeyBinding::new(alt_shift, OpenHere, ctx),
        KeyBinding::new(tab, OpenInNewTab, ctx),
        KeyBinding::new(right, OpenToTheRight, ctx),
        KeyBinding::new(window, OpenInNewWindow, ctx),
    ]);
}

/// The keystrokes [`bind_keys`] binds, in its order.
fn enter_keys() -> [&'static str; 7] {
    if OS.is_mac() {
        [
            "shift-enter",
            "cmd-shift-enter",
            "alt-enter",
            "alt-shift-enter",
            "cmd-enter",
            "cmd-alt-enter",
            "cmd-alt-shift-enter",
        ]
    } else {
        [
            "shift-enter",
            "ctrl-shift-enter",
            "alt-enter",
            "alt-shift-enter",
            "ctrl-enter",
            "ctrl-alt-enter",
            "ctrl-alt-shift-enter",
        ]
    }
}

/// Where a row opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The active tab, replacing its file.
    Here,
    /// A new tab right after the active one, made active.
    NewTab,
    /// A new tab group to the right of the active one, made active.
    Right,
    /// A popout window of its own.
    NewWindow,
}

/// What a key or a click asks of the selected row: open it, or create the
/// query whatever the row is, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Gesture {
    create: bool,
    place: Place,
}

impl Gesture {
    const fn open(place: Place) -> Gesture {
        Gesture {
            create: false,
            place,
        }
    }
}

/// A click on a row, by the modifiers held and the button. Obsidian 1.15.1
/// (`s05`): Mod or the middle button opens in a new tab, Mod+Alt to the
/// right; Shift and Alt change nothing, and no click creates the query (a
/// click on the create row still creates, as Enter on it does).
fn click_gesture(mod_held: bool, alt: bool, middle: bool) -> Gesture {
    Gesture::open(if mod_held && alt {
        Place::Right
    } else if mod_held || middle {
        Place::NewTab
    } else {
        Place::Here
    })
}

/// The name Shift+Enter creates: the query as typed, trimmed; nothing for
/// an empty query.
fn create_target(query: &str) -> Option<String> {
    let name = query.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The empty query's files, most recent first, from the workspace's
/// `lastOpenFiles` (every tab's, as Obsidian's are) and the active file.
///
/// Obsidian puts a file at the top when it is *left*, not when it is
/// opened (`s02b`), so its first row is the file before this one, and the
/// active file sits wherever it was last left. Scoria's list puts a file
/// at the top when it opens; moving the active file down one place gives
/// the same rows whenever the active file was the one left just before the
/// last (A, B, A and A, B, C, B), and not when it was left longer ago
/// (A, B, C, A lists A second where Obsidian lists it last). The active
/// file alone has never been left, and Obsidian then lists nothing (`s01`).
pub fn recent_files(last_open: &[String], active: Option<&str>) -> Vec<String> {
    let mut recent = last_open.to_vec();
    if active.is_some() && active == recent.first().map(String::as_str) {
        if recent.len() == 1 {
            recent.clear();
        } else {
            recent.swap(0, 1);
        }
    }
    recent
}

const MAX_RESULTS: usize = 50;

/// What the empty query shows when no file has been left yet.
const NO_RECENT: &str = "No recent files found. Type to search...";

/// Whether `switcher.json` lets a file of this kind be offered.
///
/// "Show attachments" off hides images, audio, video and PDFs and leaves
/// notes, canvases and bases. "Show all file types" is the switcher's own
/// gate on the kinds Obsidian cannot open, and it sits behind the
/// vault-wide "Show all file types" in Files and links: a file the vault
/// does not list at all cannot be offered here either.
fn offers(kind: FileKind, show_unsupported: bool, switcher: &SwitcherConfig) -> bool {
    match kind {
        FileKind::Other => show_unsupported && switcher.show_all_file_types.unwrap_or(false),
        FileKind::Image | FileKind::Audio | FileKind::Video | FileKind::Pdf => {
            switcher.show_attachments.unwrap_or(false)
        }
        FileKind::Markdown | FileKind::Canvas | FileKind::Base => true,
    }
}

/// Whether the switcher offers link targets no file resolves to, the rows
/// labelled "Not created yet". "Show existing only" hides them.
fn offers_unresolved(switcher: &SwitcherConfig) -> bool {
    !switcher.show_existing_only.unwrap_or(false)
}

/// A path as the switcher shows it: a note without its `.md`, any other
/// file with its extension (`Folder/Beta`, `Board.canvas`).
fn shown_path(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

/// Where a bookmark row goes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BookmarkTarget {
    /// A note, at its `#Heading` or `#^block` when it has one.
    File {
        path: String,
        subpath: Option<String>,
    },
    /// Shown in the Files pane.
    Folder(String),
    /// The Search pane with this query.
    Search(String),
    /// Opened outside.
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ItemKind {
    File,
    Alias,
    /// A link target no file resolves to; opening it creates the note.
    Unresolved,
    Bookmark(BookmarkTarget),
    /// The query itself, offered when nothing matches it.
    Create,
}

#[derive(Debug, Clone)]
struct Candidate {
    /// Vault path, or the link text for an unresolved target.
    path: String,
    /// What is matched and shown: a file's path as [`shown_path`] gives
    /// it, the alias, the link text, the bookmark's title.
    label: String,
    /// Where a file's name starts in `label`: the name is matched before
    /// the path. Zero for the other kinds.
    name_start: usize,
    /// The smaller line under the label: an alias's note, a bookmark's
    /// path, query or address.
    note: Option<String>,
    kind: ItemKind,
    /// Under Excluded files: listed after every other match, in the muted
    /// colour (`mod-downranked`), and left out of the recent files.
    downranked: bool,
}

impl Candidate {
    fn file(path: &str, downranked: bool) -> Candidate {
        let label = shown_path(path).to_string();
        let name_start = label.rfind('/').map_or(0, |i| i + 1);
        Candidate {
            path: path.to_string(),
            label,
            name_start,
            note: None,
            kind: ItemKind::File,
            downranked,
        }
    }
}

/// The bookmarks as rows, depth first: a group's items behind its title
/// and a `/` (`Group one/Gamma`), the group itself not a row. A file
/// bookmark's note is its path and subpath (`Tech Stack#^055971`), a
/// folder's its path, a search's its query, a URL's its address. Graph
/// bookmarks are left out: whether the switcher lists them is not observed.
fn bookmark_candidates(items: &[Bookmark], prefix: &str, out: &mut Vec<Candidate>) {
    for item in items {
        let label = format!("{prefix}{}", item.display_title());
        let (note, target) = match item.kind() {
            "group" => {
                bookmark_candidates(&item.items(), &format!("{label}/"), out);
                continue;
            }
            "file" => {
                let Some(path) = item.path() else { continue };
                let subpath = item.subpath().filter(|s| !s.is_empty());
                (
                    format!("{}{}", shown_path(path), subpath.unwrap_or("")),
                    BookmarkTarget::File {
                        path: path.to_string(),
                        subpath: subpath.map(str::to_string),
                    },
                )
            }
            "folder" => {
                let Some(path) = item.path() else { continue };
                (path.to_string(), BookmarkTarget::Folder(path.to_string()))
            }
            "search" => {
                let Some(query) = item.query() else { continue };
                (query.to_string(), BookmarkTarget::Search(query.to_string()))
            }
            "url" => {
                let Some(url) = item.url() else { continue };
                (url.to_string(), BookmarkTarget::Url(url.to_string()))
            }
            _ => continue,
        };
        out.push(Candidate {
            path: note.clone(),
            label,
            name_start: 0,
            note: Some(note),
            kind: ItemKind::Bookmark(target),
            downranked: false,
        });
    }
}

#[derive(Debug, Clone)]
struct Item {
    candidate: Candidate,
    ranges: Vec<Range<usize>>,
}

/// `c`'s score for a non-empty `query`, after its kind's penalty, and the
/// ranges to light; `None` when it does not match.
fn score(c: &Candidate, query: &str) -> Option<(f64, Vec<Range<usize>>)> {
    let (score, ranges) = if c.kind == ItemKind::File {
        // The name first; the whole shown path at a small penalty, lit
        // where it matched (`Folder/` in `Folder/Beta`). The name ends the
        // path, so a path that does not match has a name that does not
        // either: the path is tried first.
        let path = fuzzy_match(query, &c.label).map(|m| (m.score - 2.0, m.ranges))?;
        let name = fuzzy_match(query, &c.label[c.name_start..]).map(|m| {
            let ranges = m
                .ranges
                .iter()
                .map(|r| r.start + c.name_start..r.end + c.name_start)
                .collect::<Vec<_>>();
            (m.score, ranges)
        });
        match name {
            Some(n) if n.0 >= path.0 => n,
            _ => path,
        }
    } else {
        fuzzy_match(query, &c.label).map(|m| (m.score, m.ranges))?
    };
    let penalty = match c.kind {
        ItemKind::File | ItemKind::Create => 0.0,
        ItemKind::Bookmark(_) => 0.25,
        ItemKind::Alias => 0.5,
        ItemKind::Unresolved => 3.0,
    };
    Some((score - penalty, ranges))
}

/// The rows for `query`: the recent files while it is empty, otherwise
/// every fuzzy match best first, or the query itself as a note to create
/// when nothing matches. Excluded files are not among the recent files and
/// come after every other match, as in Obsidian 1.15.1 (observed
/// 2026-11-16, `excluded-files.mjs` steps s03 and s10).
fn rank(candidates: &[Candidate], recent: &[String], query: &str) -> Vec<Item> {
    let mut items: Vec<(f64, Item)> = Vec::new();
    if query.is_empty() {
        for (ix, path) in recent.iter().enumerate() {
            if let Some(c) = candidates
                .iter()
                .find(|c| c.kind == ItemKind::File && &c.path == path && !c.downranked)
            {
                items.push((
                    -(ix as f64),
                    Item {
                        candidate: c.clone(),
                        ranges: Vec::new(),
                    },
                ));
            }
        }
    } else {
        // The matches are kept as indices; only the MAX_RESULTS best are
        // sorted and cloned.
        let mut hits: Vec<(f64, usize, Vec<Range<usize>>)> = candidates
            .iter()
            .enumerate()
            .filter_map(|(ix, c)| score(c, query).map(|(s, ranges)| (s, ix, ranges)))
            .collect();
        let order = |a: &(f64, usize, Vec<Range<usize>>), b: &(f64, usize, Vec<Range<usize>>)| {
            let (ca, cb) = (&candidates[a.1], &candidates[b.1]);
            ca.downranked
                .cmp(&cb.downranked)
                .then_with(|| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| ca.label.len().cmp(&cb.label.len()))
                .then_with(|| ca.path.cmp(&cb.path))
                // Full ties keep the candidates' order, as a stable sort did.
                .then_with(|| a.1.cmp(&b.1))
        };
        if hits.len() > MAX_RESULTS {
            hits.select_nth_unstable_by(MAX_RESULTS - 1, order);
            hits.truncate(MAX_RESULTS);
        }
        hits.sort_unstable_by(order);
        items.extend(hits.into_iter().map(|(s, ix, ranges)| {
            (
                s,
                Item {
                    candidate: candidates[ix].clone(),
                    ranges,
                },
            )
        }));
        if items.is_empty() {
            items.push((
                0.0,
                Item {
                    candidate: Candidate {
                        path: query.to_string(),
                        label: query.to_string(),
                        name_start: 0,
                        note: None,
                        kind: ItemKind::Create,
                        downranked: false,
                    },
                    ranges: Vec::new(),
                },
            ));
        }
    }
    items
        .into_iter()
        .map(|(_, i)| i)
        .take(MAX_RESULTS)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitcherEvent {
    /// A file, an alias or a file bookmark: the note (at the bookmark's
    /// `#Heading` or `#^block`) in `place`.
    Open {
        path: String,
        subpath: Option<String>,
        place: Place,
    },
    /// A target no file resolves to, the create row, or a Shift+Enter:
    /// the note with that name, opened in `place`. A name that already
    /// resolves opens that note instead (D13).
    Create {
        name: String,
        place: Place,
    },
    /// A folder bookmark: shown in the Files pane.
    Folder(String),
    /// A search bookmark: the Search pane with this query.
    Search(String),
    /// A URL bookmark.
    Url(String),
    Close,
}

/// What `gesture` on the row `c` does, `query` being the field's text.
fn event_for(c: &Candidate, query: &str, gesture: Gesture) -> Option<SwitcherEvent> {
    let place = gesture.place;
    if gesture.create {
        return create_target(query).map(|name| SwitcherEvent::Create { name, place });
    }
    Some(match &c.kind {
        ItemKind::File | ItemKind::Alias => SwitcherEvent::Open {
            path: c.path.clone(),
            subpath: None,
            place,
        },
        ItemKind::Unresolved | ItemKind::Create => SwitcherEvent::Create {
            name: c.path.clone(),
            place,
        },
        ItemKind::Bookmark(BookmarkTarget::File { path, subpath }) => SwitcherEvent::Open {
            path: path.clone(),
            subpath: subpath.clone(),
            place,
        },
        ItemKind::Bookmark(BookmarkTarget::Folder(path)) => SwitcherEvent::Folder(path.clone()),
        ItemKind::Bookmark(BookmarkTarget::Search(query)) => SwitcherEvent::Search(query.clone()),
        ItemKind::Bookmark(BookmarkTarget::Url(url)) => SwitcherEvent::Url(url.clone()),
    })
}

/// The footer, `.prompt-instructions`, in Obsidian 1.15.1's order and
/// words on Linux. The macOS keys are written the way its hotkeys are
/// (not observed there).
fn instructions() -> [(&'static str, &'static str); 3] {
    if OS.is_mac() {
        [
            ("⌘ ↵", "to open in new tab"),
            ("⌘ ⌥ ↵", "to open to the right"),
            ("⇧ ↵", "to create"),
        ]
    } else {
        [
            ("ctrl ↵", "to open in new tab"),
            ("ctrl alt ↵", "to open to the right"),
            ("shift ↵", "to create"),
        ]
    }
}

pub struct QuickSwitcher {
    input: Entity<TextInput>,
    state: Option<Arc<VaultState>>,
    /// Shared with the ranking in flight on the background executor.
    candidates: Arc<Vec<Candidate>>,
    /// The candidates were built from a vault that has changed since
    /// ([`QuickSwitcher::set_state_later`]): [`QuickSwitcher::open`] builds
    /// them again.
    stale: bool,
    recent: Vec<String>,
    items: Vec<Item>,
    /// The query `items` were ranked for, trimmed, against the candidates
    /// as they are now; `None` while a ranking is in flight.
    ranked: Option<String>,
    /// Supersedes a ranking in flight when the query changes again.
    ranking: Generation,
    /// The row a mouse button went down on, and what it showed then: the
    /// release acts on that, though a ranking that arrived while the
    /// button was held has put another row at the same place.
    pressed: Option<(usize, Candidate)>,
    selected: usize,
    scroll: ScrollHandle,
    /// The highlighted row, as the field tells it to assistive technology.
    a11y: ListFocus,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SwitcherEvent> for QuickSwitcher {}

impl Focusable for QuickSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl QuickSwitcher {
    pub fn new(cx: &mut Context<Self>) -> QuickSwitcher {
        let a11y = ListFocus::default();
        let input = cx.new(|cx| TextInput::new("Find or create a note...", cx));
        input.update(cx, |input, _| input.set_a11y_list(a11y.clone()));
        let subscriptions =
            vec![
                cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.refresh(cx),
                    InputEvent::Submit => this.act(Gesture::open(Place::Here), cx),
                    InputEvent::Cancel => cx.emit(SwitcherEvent::Close),
                    InputEvent::Up => {
                        this.catch_up(cx);
                        this.select(this.selected.saturating_sub(1), cx)
                    }
                    InputEvent::Down => {
                        this.catch_up(cx);
                        this.select(this.selected + 1, cx)
                    }
                }),
            ];
        QuickSwitcher {
            input,
            state: None,
            candidates: Arc::new(Vec::new()),
            stale: false,
            recent: Vec::new(),
            items: Vec::new(),
            ranked: None,
            ranking: Generation::default(),
            pressed: None,
            selected: 0,
            scroll: ScrollHandle::new(),
            a11y,
            _subscriptions: subscriptions,
        }
    }

    /// Takes the vault as it is now and ranks the rows again: for a
    /// switcher on screen.
    pub fn set_state(&mut self, state: Arc<VaultState>, cx: &mut Context<Self>) {
        self.state = Some(state);
        self.rebuild();
        self.refresh(cx);
    }

    /// Takes the vault as it is now, and leaves the candidates to be built
    /// when the switcher next opens: for a switcher not on screen, which no
    /// one reads. Building them goes over every file in the vault (about
    /// 14 ms at 10,000 notes), which a note made or renamed with the
    /// switcher closed has no need to wait for.
    pub fn set_state_later(&mut self, state: Arc<VaultState>) {
        self.state = Some(state);
        self.stale = true;
    }

    /// The candidates from the vault the switcher was last given.
    fn rebuild(&mut self) {
        self.stale = false;
        let Some(state) = self.state.clone() else {
            return;
        };
        let mut candidates = Vec::new();
        let show_unsupported = state.app().show_unsupported_files.unwrap_or(false);
        let switcher = state.switcher().clone();
        let vault = state.vault();
        let cache = state.cache();
        for file in vault.files() {
            if !offers(file.kind, show_unsupported, &switcher) {
                continue;
            }
            let downranked = state.is_excluded(&file.path);
            candidates.push(Candidate::file(&file.path, downranked));
            if let Some(meta) = cache.file(&file.path) {
                for alias in frontmatter_aliases(meta) {
                    candidates.push(Candidate {
                        path: file.path.clone(),
                        label: alias,
                        name_start: 0,
                        note: Some(shown_path(&file.path).to_string()),
                        kind: ItemKind::Alias,
                        downranked,
                    });
                }
            }
        }
        let mut unresolved: Vec<String> = if offers_unresolved(&switcher) {
            cache
                .files()
                .map(|(p, _)| p)
                .chain(cache.canvases().map(|(p, _)| p))
                .flat_map(|p| {
                    cache
                        .unresolved_links(p)
                        .map(|m| m.keys().cloned().collect::<Vec<_>>())
                        .unwrap_or_default()
                })
                .filter(|t| !t.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        unresolved.sort();
        unresolved.dedup();
        for target in unresolved {
            candidates.push(Candidate {
                path: target.clone(),
                label: target,
                name_start: 0,
                note: None,
                kind: ItemKind::Unresolved,
                downranked: false,
            });
        }
        drop(vault);
        drop(cache);
        self.candidates = Arc::new(candidates);
        self.reload_bookmarks();
    }

    /// The bookmark rows again: a bookmark added or renamed changes no
    /// file, so nothing else would rebuild them before the next open.
    fn reload_bookmarks(&mut self) {
        let candidates = Arc::make_mut(&mut self.candidates);
        candidates.retain(|c| !matches!(c.kind, ItemKind::Bookmark(_)));
        if let Some(state) = self.state.as_ref().filter(|s| s.bookmarks_enabled()) {
            bookmark_candidates(&state.bookmarks().items, "", candidates);
        }
    }

    /// Shows the switcher with `recent` (most recent first) and focuses the input.
    pub fn open(
        &mut self,
        recent: Vec<String>,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stale {
            self.rebuild();
        } else {
            self.reload_bookmarks();
        }
        self.recent = recent;
        self.input.update(cx, |i, cx| i.set_text(query, cx));
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
        // A query the switcher opens with is ranked before the first frame,
        // which would otherwise show the last session's rows.
        self.catch_up(cx);
    }

    /// Whether the rows shown were ranked for an earlier text than the
    /// field's: a ranking is in flight.
    fn pending(&self, cx: &App) -> bool {
        self.ranked.as_deref() != Some(self.input.read(cx).text().trim())
    }

    /// What the switcher is showing, for the control socket's state dump. The
    /// switcher has no error line, so `error` is always null; it is in the
    /// dump so that every modal reports the same keys. `notes` is the line
    /// under each row (null for none), `empty` the text shown when there
    /// is no row. `pending` is true while the query is being ranked: the
    /// rows are still those of an earlier text, and `empty` is null.
    pub fn describe(&self, rows: usize, cx: &App) -> Value {
        let total = self.items.len();
        let shown: Vec<&Item> = self.items.iter().take(rows).collect();
        let pending = self.pending(cx);
        let empty = (self.items.is_empty() && !pending).then_some(NO_RECENT);
        json!({
            "query": self.input.read(cx).text(),
            "pending": pending,
            "selected": self.selected,
            "rows": shown.iter().map(|i| i.candidate.label.as_str()).collect::<Vec<_>>(),
            "notes": shown.iter().map(|i| i.candidate.note.as_deref()).collect::<Vec<_>>(),
            "rows_total": if total > shown.len() { Some(total) } else { None },
            "empty": empty,
            "instructions": instructions().iter().map(|(k, t)| format!("{k} {t}")).collect::<Vec<_>>(),
            "error": Value::Null,
        })
    }

    /// The rows for the field's text. The empty query's recent files are
    /// listed at once; any other query is ranked against the whole vault
    /// on the background executor, so that a key press does not wait for
    /// it, and the rows already shown stay until the ranking for the
    /// newest text arrives.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        let ticket = self.ranking.next();
        if query.is_empty() {
            let items = rank(&self.candidates, &self.recent, &query);
            self.show(items, query, cx);
            return;
        }
        self.ranked = None;
        let candidates = self.candidates.clone();
        let on_arrival = ticket.clone();
        cx.spawn(async move |this, cx| {
            // A ranking a newer key superseded while it waited for a thread
            // is not started.
            let ranked = cx
                .background_executor()
                .spawn(async move {
                    (!ticket.superseded()).then(|| (rank(&candidates, &[], &query), query))
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some((items, query)) = ranked.filter(|_| !on_arrival.superseded()) {
                    this.show(items, query, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The rows for the field's text as it is now: a gesture acts on
    /// these, never on rows ranked for an earlier text that are still
    /// showing because the newest ranking has not arrived.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        if self.ranked.as_ref() != Some(&query) {
            self.ranking.stop();
            let items = rank(&self.candidates, &self.recent, &query);
            self.show(items, query, cx);
        }
    }

    fn show(&mut self, items: Vec<Item>, query: String, cx: &mut Context<Self>) {
        self.items = items;
        self.ranked = Some(query);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.items.is_empty() {
            return;
        }
        self.selected = ix.min(self.items.len() - 1);
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    /// Carries out `gesture` on the selected row of the rows for the text
    /// as typed.
    fn act(&mut self, gesture: Gesture, cx: &mut Context<Self>) {
        self.catch_up(cx);
        self.act_on_selected(gesture, cx);
    }

    /// Carries out `gesture` on the selected row as it is shown: a click
    /// picks the row it landed on, whatever text it was ranked for.
    fn act_on_selected(&mut self, gesture: Gesture, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let event = match self.items.get(self.selected) {
            Some(item) => event_for(&item.candidate, &query, gesture),
            // No row (an empty query and no recent file): only a create
            // has anything to act on, and the query is empty.
            None => None,
        };
        if let Some(event) = event {
            cx.emit(event);
        }
    }

    /// A click released on row `ix`: carries out `gesture` on what the row
    /// showed when the button went down there.
    fn click(&mut self, ix: usize, gesture: Gesture, cx: &mut Context<Self>) {
        self.selected = ix;
        match self.pressed.take() {
            Some((at, pressed)) if at == ix => {
                let query = self.input.read(cx).text().to_string();
                if let Some(event) = event_for(&pressed, &query, gesture) {
                    cx.emit(event);
                }
            }
            _ => self.act_on_selected(gesture, cx),
        }
    }

    fn press(&mut self, ix: usize) {
        self.pressed = self.items.get(ix).map(|i| (ix, i.candidate.clone()));
    }

    fn create_from_query(&mut self, _: &CreateFromQuery, _: &mut Window, cx: &mut Context<Self>) {
        self.act(
            Gesture {
                create: true,
                place: Place::Here,
            },
            cx,
        );
    }

    fn create_in_new_tab(&mut self, _: &CreateInNewTab, _: &mut Window, cx: &mut Context<Self>) {
        self.act(
            Gesture {
                create: true,
                place: Place::NewTab,
            },
            cx,
        );
    }

    fn open_here(&mut self, _: &OpenHere, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Gesture::open(Place::Here), cx);
    }

    fn open_in_new_tab(&mut self, _: &OpenInNewTab, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Gesture::open(Place::NewTab), cx);
    }

    fn open_to_the_right(&mut self, _: &OpenToTheRight, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Gesture::open(Place::Right), cx);
    }

    fn open_in_new_window(&mut self, _: &OpenInNewWindow, _: &mut Window, cx: &mut Context<Self>) {
        self.act(Gesture::open(Place::NewWindow), cx);
    }

    fn render_row(
        &self,
        ix: usize,
        item: &Item,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let selected = ix == self.selected;
        let c = &item.candidate;
        let highlights: Vec<_> = item
            .ranges
            .iter()
            .map(|r| {
                (
                    r.clone(),
                    HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        ..HighlightStyle::default()
                    },
                )
            })
            .collect();
        let label =
            StyledText::new(SharedString::from(c.label.clone())).with_highlights(highlights);
        // `.suggestion-flair`: the icon on the right, in `--text-muted`.
        let flair = match &c.kind {
            ItemKind::File | ItemKind::Create => None,
            ItemKind::Alias => Some("forward"),
            ItemKind::Unresolved => Some("file-plus"),
            ItemKind::Bookmark(BookmarkTarget::Search(_)) => Some("search"),
            ItemKind::Bookmark(BookmarkTarget::Url(_)) => Some("globe-2"),
            ItemKind::Bookmark(_) => Some("bookmark"),
        };
        let muted = theme.tokens.text_muted;
        div()
            .id(("switcher-row", ix))
            // An option named by its text, the line under it (the path, or
            // what an alias stands for) the description.
            .a11y_option(c.label.clone(), (ix + 1, self.items.len()), selected)
            .when_some(c.note.clone(), |d, note| {
                d.aria_description(crate::a11y::said(note))
            })
            .w_full()
            .px_3()
            .py(px(6.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .rounded_sm()
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.tokens.background_modifier_hover))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| this.press(ix)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, _, _| this.press(ix)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let m = event.modifiers();
                this.click(
                    ix,
                    click_gesture(crate::keys::mod_held(&m), m.alt, false),
                    cx,
                );
            }))
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    this.click(ix, click_gesture(false, false, true), cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(if c.kind == ItemKind::Unresolved || c.downranked {
                                muted
                            } else {
                                theme.tokens.text_normal
                            })
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(label),
                    )
                    .children(c.note.clone().map(|note| {
                        div()
                            .text_size(px(12.))
                            .text_color(muted)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(note)
                    })),
            )
            .children(flair.map(|name| icon(name, 16., muted)))
            .when(c.kind == ItemKind::Create, |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .text_color(muted)
                        .child("Enter to create"),
                )
            })
    }
}

impl Render for QuickSwitcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let count = self.items.len();
        let rows: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(ix, item)| self.render_row(ix, item, &theme, cx))
            .collect();
        let muted = theme.tokens.text_muted;
        div()
            .id("quick-switcher")
            .a11y_dialog(None, None)
            .key_context("QuickSwitcher")
            .on_action(cx.listener(Self::create_from_query))
            .on_action(cx.listener(Self::create_in_new_tab))
            .on_action(cx.listener(Self::open_here))
            .on_action(cx.listener(Self::open_in_new_tab))
            .on_action(cx.listener(Self::open_to_the_right))
            .on_action(cx.listener(Self::open_in_new_window))
            .w(px(700.))
            .flex()
            .flex_col()
            .bg(theme.tokens.prompt_background)
            .border_1()
            .border_color(theme.tokens.prompt_border_color)
            .rounded_lg()
            .shadow_lg()
            .p_2()
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(SwitcherEvent::Close)))
            // Before the field, which is told the list and its row by it.
            .child(self.a11y.probe((count > 0).then(|| {
                (
                    vec!["switcher-list".into()],
                    Some(vec![("switcher-row", self.selected).into()]),
                )
            })))
            .child(self.input.clone())
            .when(count > 0, |d| {
                d.child(
                    div()
                        .id("switcher-list")
                        .a11y_list_box(count)
                        .flex()
                        .flex_col()
                        .max_h(px(420.))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .mt_2()
                        .children(rows),
                )
            })
            // Not while a ranking is in flight: the rows are not yet for
            // the text typed.
            .when(count == 0 && !self.pending(cx), |d| {
                // `.suggestion-empty`.
                d.child(
                    div()
                        .p_3()
                        .text_size(px(12.))
                        .text_color(muted)
                        .child(NO_RECENT),
                )
            })
            .child(
                // `.prompt-instructions`: 12 px in `--text-muted`, each key
                // in weight 600 before its words.
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_4()
                    .px_3()
                    .pt_2()
                    .pb_1()
                    .mt_1()
                    .border_t_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(12.))
                    .text_color(muted)
                    .children(instructions().into_iter().map(|(keys, text)| {
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(keys))
                            .child(text)
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(existing: bool, attachments: bool, all_types: bool) -> SwitcherConfig {
        SwitcherConfig {
            show_existing_only: Some(existing),
            show_attachments: Some(attachments),
            show_all_file_types: Some(all_types),
            ..SwitcherConfig::default()
        }
    }

    /// Shift+Enter creates the query even while the list has matches —
    /// `Gate D1 Scoria` matched three notes on day 1 and still had to make
    /// its own — trimmed, and never an empty name (Parity gate day 1, D6).
    #[test]
    fn shift_enter_creates_the_query_as_typed() {
        assert_eq!(
            create_target("  Gate D1 Scoria ").as_deref(),
            Some("Gate D1 Scoria")
        );
        assert_eq!(create_target("Daily/New").as_deref(), Some("Daily/New"));
        assert_eq!(create_target(""), None);
        assert_eq!(create_target("   "), None);
    }

    /// A vault with no `switcher.json`: notes, canvases, bases and
    /// attachments are offered, unknown extensions are not, and the
    /// not-created-yet targets are.
    #[test]
    fn the_defaults_match_a_vault_with_no_switcher_json() {
        let d = SwitcherConfig::defaults();
        assert!(offers(FileKind::Markdown, false, &d));
        assert!(offers(FileKind::Canvas, false, &d));
        assert!(offers(FileKind::Base, false, &d));
        assert!(offers(FileKind::Image, false, &d));
        assert!(offers(FileKind::Pdf, false, &d));
        assert!(!offers(FileKind::Other, true, &d));
        assert!(offers_unresolved(&d));
    }

    /// A `switcher.json` that lacks a key is read with that option off, as
    /// Obsidian reads it: `{"showExistingOnly": false}` hides attachments
    /// there (Parity gate day 7, D57).
    #[test]
    fn a_key_the_file_lacks_is_off() {
        let f: SwitcherConfig = serde_json::from_str(r#"{"showExistingOnly":false}"#).unwrap();
        assert!(offers(FileKind::Markdown, false, &f));
        assert!(!offers(FileKind::Image, false, &f));
        assert!(!offers(FileKind::Pdf, false, &f));
        assert!(!offers(FileKind::Other, true, &f));
        assert!(offers_unresolved(&f));
    }

    #[test]
    fn show_attachments_off_hides_the_attachment_kinds_only() {
        let c = config(false, false, false);
        for kind in [
            FileKind::Image,
            FileKind::Audio,
            FileKind::Video,
            FileKind::Pdf,
        ] {
            assert!(!offers(kind, true, &c), "{kind:?} was still offered");
        }
        assert!(offers(FileKind::Markdown, true, &c));
        assert!(offers(FileKind::Canvas, true, &c));
    }

    /// The switcher's own "Show all file types" has to be on *and* the
    /// vault has to be listing unsupported files at all.
    #[test]
    fn an_unknown_extension_needs_both_gates() {
        assert!(!offers(FileKind::Other, false, &config(false, true, false)));
        assert!(!offers(FileKind::Other, true, &config(false, true, false)));
        assert!(!offers(FileKind::Other, false, &config(false, true, true)));
        assert!(offers(FileKind::Other, true, &config(false, true, true)));
    }

    fn file(path: &str, downranked: bool) -> Candidate {
        Candidate::file(path, downranked)
    }

    fn paths(items: Vec<Item>) -> Vec<String> {
        items.into_iter().map(|i| i.candidate.path).collect()
    }

    fn labels(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.candidate.label.as_str()).collect()
    }

    /// The probe's `old` and `o` queries: the excluded files are still
    /// offered, after every other match, and the empty query's recent files
    /// leave them out.
    #[test]
    fn excluded_files_come_last_and_are_not_recent() {
        let candidates = vec![
            file("Archive/Old.md", true),
            file("Archive/Older.md", true),
            file("Old twin.md", false),
            file("Other/Archive/Nested.md", false),
            file("Keep.md", false),
        ];
        assert_eq!(
            paths(rank(&candidates, &[], "old")),
            ["Old twin.md", "Archive/Old.md", "Archive/Older.md"]
        );
        let o = paths(rank(&candidates, &[], "o"));
        assert_eq!(&o[o.len() - 2..], ["Archive/Old.md", "Archive/Older.md"]);
        let recent = vec!["Archive/Old.md".to_string(), "Keep.md".to_string()];
        assert_eq!(paths(rank(&candidates, &recent, "")), ["Keep.md"]);
    }

    #[test]
    fn show_existing_only_hides_the_unresolved_targets() {
        assert!(!offers_unresolved(&config(true, true, true)));
        assert!(offers_unresolved(&config(false, true, true)));
    }

    /// A file row is its path without `.md`, the folder in front
    /// (`Folder/Beta`), any other file with its extension; the name is
    /// matched and lit within the whole path, and a query that runs into
    /// the folder lights the folder (Parity gate D12; `s03`).
    #[test]
    fn a_file_row_is_its_path_with_the_name_lit() {
        let candidates = vec![
            file("Folder/Beta.md", false),
            file("Folder/Sub/Gamma.md", false),
            file("Board.canvas", false),
        ];
        let beta = rank(&candidates, &[], "beta");
        assert_eq!(labels(&beta), ["Folder/Beta"]);
        assert_eq!(
            (beta[0].ranges.len(), beta[0].ranges.first()),
            (1, Some(&(7..11)))
        );
        let folder = rank(&candidates, &[], "Folder/");
        assert_eq!(labels(&folder), ["Folder/Beta", "Folder/Sub/Gamma"]);
        assert_eq!(
            (folder[0].ranges.len(), folder[0].ranges.first()),
            (1, Some(&(0..7)))
        );
        assert_eq!(labels(&rank(&candidates, &[], "board")), ["Board.canvas"]);
        // The `.md` is not part of what is matched (`composer-picker-path.mjs`).
        assert_eq!(
            labels(&rank(&candidates, &[], "Folder/Beta.md")),
            ["Folder/Beta.md"]
        );
        assert_eq!(
            rank(&candidates, &[], "Folder/Beta.md")[0].candidate.kind,
            ItemKind::Create
        );
    }

    /// A query nothing matches is offered as a row of its own, "Enter to
    /// create", where Scoria had "No matching files. Enter to create.";
    /// the empty query with nothing recent lists nothing (D12; `s01`, `s03`).
    #[test]
    fn a_query_nothing_matches_is_the_create_row() {
        let candidates = vec![file("Alpha.md", false)];
        let rows = rank(&candidates, &[], "zzzq");
        assert_eq!(labels(&rows), ["zzzq"]);
        assert_eq!(rows[0].candidate.kind, ItemKind::Create);
        assert_eq!(
            event_for(&rows[0].candidate, "zzzq", Gesture::open(Place::NewTab)),
            Some(SwitcherEvent::Create {
                name: "zzzq".into(),
                place: Place::NewTab
            })
        );
        assert!(rank(&candidates, &[], "").is_empty());
        assert_eq!(NO_RECENT, "No recent files found. Type to search...");
    }

    fn bookmarks() -> Vec<Bookmark> {
        vec![
            Bookmark::file("Alpha.md", None, None, 1),
            Bookmark::file("Folder/Beta.md", None, Some("Beta titled"), 2),
            Bookmark::file("Tech Stack.md", Some("#^055971"), None, 3),
            Bookmark::folder("Folder", None, 5),
            Bookmark::search("postgres", None, 6),
            Bookmark::website("https://example.com/", Some("Example site"), 7),
            Bookmark::group(
                Some("Group one"),
                vec![Bookmark::file("Folder/Sub/Gamma.md", None, None, 9)],
                8,
            ),
        ]
    }

    /// Every bookmark but a group is a row: its title (behind its group's),
    /// over its path and subpath, its query or its address, as `s03` read
    /// them (Parity gate D10).
    #[test]
    fn bookmarks_are_rows_with_their_title_over_their_target() {
        let mut out = Vec::new();
        bookmark_candidates(&bookmarks(), "", &mut out);
        let rows: Vec<(&str, Option<&str>)> = out
            .iter()
            .map(|c| (c.label.as_str(), c.note.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Alpha", Some("Alpha")),
                ("Beta titled", Some("Folder/Beta")),
                ("Tech Stack#^055971", Some("Tech Stack#^055971")),
                ("Folder", Some("Folder")),
                ("postgres", Some("postgres")),
                ("Example site", Some("https://example.com/")),
                ("Group one/Gamma", Some("Folder/Sub/Gamma")),
            ]
        );
        let block = &out[2];
        assert_eq!(
            event_for(block, "055971", Gesture::open(Place::Here)),
            Some(SwitcherEvent::Open {
                path: "Tech Stack.md".into(),
                subpath: Some("#^055971".into()),
                place: Place::Here
            })
        );
        assert_eq!(
            event_for(&out[3], "folder", Gesture::open(Place::Here)),
            Some(SwitcherEvent::Folder("Folder".into()))
        );
        assert_eq!(
            event_for(&out[4], "postgres", Gesture::open(Place::Here)),
            Some(SwitcherEvent::Search("postgres".into()))
        );
        assert_eq!(
            event_for(&out[5], "example", Gesture::open(Place::Here)),
            Some(SwitcherEvent::Url("https://example.com/".into()))
        );
    }

    /// The probe's `alp`, `tech` and `folder`: a bookmark ranks with the
    /// files, after a file of the same words, and an empty query lists
    /// recent files only, never a bookmark (`s01`, `s02`, `s03`).
    #[test]
    fn bookmarks_rank_with_the_files_and_are_not_recent() {
        let mut candidates = vec![
            file("Alpha.md", false),
            file("Tech Stack.md", false),
            file("Folder/Beta.md", false),
        ];
        bookmark_candidates(&bookmarks(), "", &mut candidates);
        assert_eq!(labels(&rank(&candidates, &[], "alp")), ["Alpha", "Alpha"]);
        assert_eq!(
            rank(&candidates, &[], "alp")[0].candidate.kind,
            ItemKind::File
        );
        assert_eq!(
            labels(&rank(&candidates, &[], "tech")),
            ["Tech Stack", "Tech Stack#^055971"]
        );
        assert_eq!(labels(&rank(&candidates, &[], "folder"))[0], "Folder");
        let recent = vec!["Alpha.md".to_string()];
        assert_eq!(labels(&rank(&candidates, &recent, "")), ["Alpha"]);
    }

    /// Each Enter on each kind of row, as Obsidian 1.15.1 did it (`s04`):
    /// the row opens where the keys say, a not-created-yet row and the
    /// create row create, and Shift creates the query in place of the row
    /// (the unresolved row's `missing note` made `missing note.md`).
    #[test]
    fn every_enter_on_every_row() {
        let alpha = file("Alpha.md", false);
        let open = |place| {
            Some(SwitcherEvent::Open {
                path: "Alpha.md".into(),
                subpath: None,
                place,
            })
        };
        for place in [Place::Here, Place::NewTab, Place::Right, Place::NewWindow] {
            assert_eq!(event_for(&alpha, "alp", Gesture::open(place)), open(place));
        }
        let create = Gesture {
            create: true,
            place: Place::NewTab,
        };
        assert_eq!(
            event_for(&alpha, "alp", create),
            Some(SwitcherEvent::Create {
                name: "alp".into(),
                place: Place::NewTab
            })
        );
        let missing = Candidate {
            path: "Missing note".into(),
            label: "Missing note".into(),
            name_start: 0,
            note: None,
            kind: ItemKind::Unresolved,
            downranked: false,
        };
        assert_eq!(
            event_for(&missing, "missing note", Gesture::open(Place::Right)),
            Some(SwitcherEvent::Create {
                name: "Missing note".into(),
                place: Place::Right
            })
        );
        assert_eq!(
            event_for(
                &missing,
                "missing note",
                Gesture {
                    create: true,
                    place: Place::Here
                }
            ),
            Some(SwitcherEvent::Create {
                name: "missing note".into(),
                place: Place::Here
            })
        );
    }

    /// Clicks (`s05`): Mod and the middle button open in a new tab, Mod+Alt
    /// to the right, Shift and Alt change nothing and never create.
    #[test]
    fn clicks_with_modifiers() {
        assert_eq!(
            click_gesture(false, false, false),
            Gesture::open(Place::Here)
        );
        assert_eq!(
            click_gesture(true, false, false),
            Gesture::open(Place::NewTab)
        );
        assert_eq!(
            click_gesture(false, false, true),
            Gesture::open(Place::NewTab)
        );
        assert_eq!(
            click_gesture(true, true, false),
            Gesture::open(Place::Right)
        );
        assert_eq!(
            click_gesture(false, true, false),
            Gesture::open(Place::Here)
        );
    }

    /// The empty query starts with the file before this one, as Obsidian's
    /// does (`s02b`), in the orders the approximation gets right.
    #[test]
    fn the_empty_query_starts_with_the_file_left_last() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A, B, A.
        assert_eq!(
            recent_files(&list(&["A.md", "B.md"]), Some("A.md")),
            list(&["B.md", "A.md"])
        );
        // A, B, C, B: Obsidian's C, B, A.
        assert_eq!(
            recent_files(&list(&["B.md", "C.md", "A.md"]), Some("B.md")),
            list(&["C.md", "B.md", "A.md"])
        );
        // The active file not first (a tab switched to): left as it is.
        assert_eq!(
            recent_files(&list(&["G.md", "A.md"]), Some("A.md")),
            list(&["G.md", "A.md"])
        );
        // Only the active file, never left: nothing (`s01`).
        assert!(recent_files(&list(&["A.md"]), Some("A.md")).is_empty());
    }

    /// Every keystroke the switcher binds parses: gpui panics at startup
    /// on one that does not (`secondary-` is a menu spelling only).
    #[test]
    fn every_enter_binding_parses() {
        for key in enter_keys() {
            assert!(gpui::Keystroke::parse(key).is_ok(), "{key}");
        }
    }

    /// The footer's three instructions, in Obsidian's order and words.
    #[test]
    fn the_footer_names_the_three_keys() {
        let words: Vec<&str> = instructions().iter().map(|(_, t)| *t).collect();
        assert_eq!(
            words,
            ["to open in new tab", "to open to the right", "to create"]
        );
        if !OS.is_mac() {
            let keys: Vec<&str> = instructions().iter().map(|(k, _)| *k).collect();
            assert_eq!(keys, ["ctrl ↵", "ctrl alt ↵", "shift ↵"]);
        }
    }

    /// `rank` as it was before it kept only the best rows: every match
    /// cloned, all of them sorted (stably), then cut.
    fn rank_reference(candidates: &[Candidate], query: &str) -> Vec<Item> {
        let mut items: Vec<(f64, Item)> = Vec::new();
        for c in candidates {
            let best = if c.kind == ItemKind::File {
                let name = fuzzy_match(query, &c.label[c.name_start..]).map(|m| {
                    let ranges = m
                        .ranges
                        .iter()
                        .map(|r| r.start + c.name_start..r.end + c.name_start)
                        .collect::<Vec<_>>();
                    (m.score, ranges)
                });
                let path = fuzzy_match(query, &c.label).map(|m| (m.score - 2.0, m.ranges));
                match (name, path) {
                    (Some(n), Some(p)) => Some(if n.0 >= p.0 { n } else { p }),
                    (n, p) => n.or(p),
                }
            } else {
                fuzzy_match(query, &c.label).map(|m| (m.score, m.ranges))
            };
            if let Some((score, ranges)) = best {
                let penalty = match c.kind {
                    ItemKind::File | ItemKind::Create => 0.0,
                    ItemKind::Bookmark(_) => 0.25,
                    ItemKind::Alias => 0.5,
                    ItemKind::Unresolved => 3.0,
                };
                items.push((
                    score - penalty,
                    Item {
                        candidate: c.clone(),
                        ranges,
                    },
                ));
            }
        }
        items.sort_by(|a, b| {
            a.1.candidate
                .downranked
                .cmp(&b.1.candidate.downranked)
                .then_with(|| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.1.candidate.label.len().cmp(&b.1.candidate.label.len()))
                .then_with(|| a.1.candidate.path.cmp(&b.1.candidate.path))
        });
        items
            .into_iter()
            .map(|(_, i)| i)
            .take(MAX_RESULTS)
            .collect()
    }

    /// A row as everything that shows or acts on it.
    fn row(i: &Item) -> String {
        format!("{:?}", (&i.candidate, &i.ranges))
    }

    /// Keeping only the best MAX_RESULTS returns
    /// the rows, ranges and order the full sort did: over files in folders,
    /// excluded files, aliases, unresolved targets and bookmarks, with
    /// queries that match a handful, more than MAX_RESULTS, or nearly all,
    /// and with full ties (the same label, length and path from different
    /// kinds, and exact duplicates) that only the candidates' order breaks.
    #[test]
    fn the_bounded_ranking_matches_the_full_sort() {
        let mut candidates = Vec::new();
        let words = [
            "alpha",
            "Beta",
            "gamma",
            "Delta",
            "épée",
            "İstanbul",
            "proj",
        ];
        for i in 0..400 {
            let w = words[i % words.len()];
            let folder = ["", "Projects/", "Archive/", "Daily/Notes/", "Ünï/"][i % 5];
            let path = format!("{folder}{w} {} note.md", i % 37);
            candidates.push(Candidate::file(&path, i % 11 == 0));
            if i % 3 == 0 {
                candidates.push(Candidate {
                    path: path.clone(),
                    label: format!("{w} alias {}", i % 13),
                    name_start: 0,
                    note: Some(shown_path(&path).to_string()),
                    kind: ItemKind::Alias,
                    downranked: i % 11 == 0,
                });
            }
            if i % 7 == 0 {
                let target = format!("{w} {} note", i % 37);
                candidates.push(Candidate {
                    path: target.clone(),
                    label: target,
                    name_start: 0,
                    note: None,
                    kind: ItemKind::Unresolved,
                    downranked: false,
                });
            }
        }
        // Exact duplicates and a non-file row with a file's label and path.
        candidates.push(Candidate::file("alpha 1 note.md", false));
        candidates.push(Candidate::file("alpha 1 note.md", false));
        candidates.push(Candidate {
            path: "alpha 1 note.md".into(),
            label: "alpha 1 note".into(),
            name_start: 0,
            note: None,
            kind: ItemKind::Unresolved,
            downranked: false,
        });
        bookmark_candidates(&bookmarks(), "", &mut candidates);
        for query in [
            "a",
            "al",
            "alpha",
            "note",
            "1",
            "proj",
            "p n",
            "Projects/",
            "épée",
            "i",
            "istan",
            "alias 1",
            "gamma 3 note",
            "e",
            "Daily/Notes/delta",
            "tech",
            "folder",
        ] {
            let got: Vec<String> = rank(&candidates, &[], query).iter().map(row).collect();
            let want: Vec<String> = rank_reference(&candidates, query).iter().map(row).collect();
            assert!(!want.is_empty(), "{query:?} matched nothing");
            assert_eq!(got, want, "{query:?}");
        }
        assert_eq!(rank(&candidates, &[], "a").len(), MAX_RESULTS);
        assert!(rank_reference(&candidates, "zzzq").is_empty());
        assert_eq!(
            rank(&candidates, &[], "zzzq")[0].candidate.kind,
            ItemKind::Create
        );
    }
}
