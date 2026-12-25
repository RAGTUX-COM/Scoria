//! The Search view (Ctrl+Shift+F): Obsidian's `search-row` (the query
//! field with its Match case decorator and clear button, then the Search
//! settings button), the "Explain search terms" block, the three settings
//! toggles, the `search-results-info` bar (result count with its menu, the
//! sort order) and the result list — a title row per file over a card of
//! its matches, each match wrapping with the matched text highlighted.
//!
//! Each change to the query runs the compiled search over every indexed
//! note on the background executor. A newer run, or the pane closing, stops
//! the one in flight between files and drops what it had (a [`Generation`]). Changing the sort order re-sorts the list it has, the
//! way Obsidian's `setSortOrder` does, without running the query again.
//!
//! The six keys Obsidian serialises for the leaf (`query`, `matchingCase`,
//! `explainSearch`, `collapseAll`, `extraContext`, `sortOrder`) live here;
//! the workspace reads and writes them through [`SearchPane::restore`] and
//! [`SearchPane::leaf_state`].

use crate::a11y::{Accessible, ListFocus};
use crate::assets::icon;
use crate::canvas::menu::tooltip;
use crate::explorer::SortOrder;
use crate::superseded::{Generation, Ticket};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::{Theme, FONT_UI_SMALL, FONT_UI_SMALLER, ICON_SIZE};
use crate::workspace::VaultState;
use gpui::{
    anchored, deferred, div, list, prelude::*, px, relative, Anchor, App, ClickEvent, Context,
    Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle, ListAlignment, ListState,
    MouseButton, MouseDownEvent, Pixels, Point, SharedString, StyledText, Subscription, Window,
};
use rayon::prelude::*;
use scoria_cache::{all_tags, CachedMetadata};
use scoria_formats::canvas::{Canvas, NodeType};
use scoria_formats::FileKind;
use scoria_search::{
    context_window, match_lines, natural_cmp, parse, MatchLine, Query, Reads, Search, SearchFile,
    TaskLine,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct FileResult {
    pub path: String,
    pub name: String,
    /// Hit ranges inside `name`, when the query matched the file name.
    pub name_ranges: Vec<Range<usize>>,
    /// A `path:` term's hit ranges inside `path`. With any, the row's title
    /// is the whole path (see [`FileResult::title`]).
    pub path_ranges: Vec<Range<usize>>,
    pub matches: Vec<MatchLine>,
    /// Every hit range in the note's text, for the context a row grows
    /// into when it is asked for more.
    pub hits: Vec<Range<usize>>,
    /// The file's times, for the four time orders.
    pub mtime: u64,
    pub ctime: u64,
    /// For a canvas, the text its matches were found in: its text cards in
    /// file order, one after another with a line break between. `None` for a
    /// note, whose text is the vault's.
    pub text: Option<Arc<String>>,
}

impl FileResult {
    /// What this file contributes to the result count: every highlighted
    /// occurrence, in the text, the name and the path (Obsidian 1.15.1,
    /// `search-counts.mjs`, [[Specification#Search result counts]]): a line
    /// holding `needle` three times is three results, and `line:(react
    /// next)` over a line with each word twice is four. A name hit counts
    /// here but not beside the file. A canvas's card matches count nothing,
    /// and its row has no number (Obsidian 1.15, `canvas-search.mjs`:
    /// `needle` over a canvas of four matching lines and a note of one read
    /// "2 results", the second a canvas's name).
    fn results(&self) -> usize {
        self.content_hits() + self.name_ranges.len() + self.path_hits()
    }

    /// Hits in the text: none for a canvas, whose cards add nothing.
    fn content_hits(&self) -> usize {
        if self.text.is_some() {
            0
        } else {
            self.hits.len()
        }
    }

    /// What a `path:` match adds: its own hits and, once the title is the
    /// path, every name hit a second time. Obsidian copies the name's
    /// ranges into the path's without merging them (`path:echo echo` over
    /// `Echo/Echo echo.md` held five path ranges, two name ranges and one in
    /// the text, and read "8 results" with 6 beside the file).
    fn path_hits(&self) -> usize {
        if self.path_ranges.is_empty() {
            0
        } else {
            self.path_ranges.len() + self.name_ranges.len()
        }
    }

    /// The number beside the file name: its hits in the text and in the
    /// path, never a name hit's; none at all when that is zero (a `file:`
    /// match alone, a canvas, a negation).
    fn flair(&self) -> SharedString {
        match self.content_hits() + self.path_hits() {
            0 => SharedString::default(),
            n => n.to_string().into(),
        }
    }

    /// The row's title and the ranges it highlights: the name, or once a
    /// `path:` term matched the whole path with its extension
    /// (`Folder/Path only.md`), marking the path's hits and the name's.
    fn title(&self) -> (String, Vec<Range<usize>>) {
        if self.path_ranges.is_empty() {
            return (self.name.clone(), self.name_ranges.clone());
        }
        let dir = self.path.rfind('/').map_or(0, |i| i + 1);
        let mut ranges: Vec<Range<usize>> = self.path_ranges.clone();
        ranges.extend(self.name_ranges.iter().map(|r| r.start + dir..r.end + dir));
        ranges.sort_by_key(|r| (r.start, r.end));
        let mut merged: Vec<Range<usize>> = Vec::new();
        for r in ranges {
            match merged.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => merged.push(r),
            }
        }
        (self.path.clone(), merged)
    }

    /// The text the match rows are lines of: the canvas's cards, or the
    /// note's text in `texts`.
    fn text(&self, texts: &HashMap<String, Arc<String>>) -> Option<Arc<String>> {
        self.text.clone().or_else(|| texts.get(&self.path).cloned())
    }

    /// Where a click on a match row goes. A canvas opens as it is, since
    /// its offsets are into the cards, not the file.
    fn open_offset(&self, offset: usize) -> Option<usize> {
        self.text.is_none().then_some(offset)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    File { ix: usize },
    Match { ix: usize, m: usize },
}

impl Row {
    fn file(self) -> usize {
        match self {
            Row::File { ix } | Row::Match { ix, .. } => ix,
        }
    }
}

/// How a row's text is highlighted. `Name` is a file title's (13 px text
/// colour kept), `Match` a context line's; both carry only the background,
/// as Obsidian's `search-result-file-matched-text` does.
#[derive(Clone, Copy)]
enum Highlight {
    Name,
    Match,
}

pub enum SearchEvent {
    /// Open a file at a byte offset.
    Open(String, Option<usize>),
    /// "Bookmark..." from the count's menu: bookmark this query.
    Bookmark(String),
    /// "Copy search results" from the count's menu: open the copy modal
    /// over the listed files, in list order.
    CopyResults(Vec<CopyEntry>),
    /// Escape with nothing left to clear: the keyboard goes back to the
    /// main view.
    Dismiss,
    /// One of the six serialised keys changed; the layout wants saving.
    StateChanged,
    /// A right click on a result: the file menu over the result's file, a
    /// file row's or a match row's (`file_row`), which the workspace draws.
    /// Observed: the click neither focuses nor marks the row.
    ContextMenu {
        path: String,
        file_row: bool,
        position: Point<Pixels>,
    },
}

/// One line of the "Copy search results" modal: a file in the result list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyEntry {
    pub path: String,
    pub name: String,
}

/// `.search-result-container` padding, and the row metrics inside it.
const CONTAINER_PAD: f32 = 12.;
const FILE_ROW_HEIGHT: f32 = 25.;
/// The accent at a third: Obsidian's match-row hover wash.
/// The accent at a tenth: the wash behind an active header button.
const ACTIVE_ALPHA: f32 = 0.1;

pub struct SearchPane {
    input: Entity<TextInput>,
    state: Option<Arc<VaultState>>,
    results: Vec<FileResult>,
    /// `matchingCase`: the Match case decorator in the field.
    matching_case: bool,
    /// `explainSearch`: the block above the settings describing the query.
    explain: bool,
    /// `collapseAll`: every file row starts folded.
    collapse_all: bool,
    /// `extraContext`: a match shows the lines either side of its own.
    extra_context: bool,
    /// `sortOrder`.
    sort: SortOrder,
    /// Whether the settings section is shown (not serialised).
    settings_open: bool,
    /// A non-empty query has run this session: an emptied one then reads
    /// "0 results" rather than nothing, as Obsidian's count does.
    has_run: bool,
    /// Files whose fold differs from `collapse_all`. Keyed by path so a
    /// re-run over a changed vault leaves the user's folds alone.
    toggled: HashSet<String>,
    /// Lines of context a match grew by its chevrons: (before, after),
    /// keyed by file and line offset.
    expanded: HashMap<(String, usize), (usize, usize)>,
    rows: Vec<Row>,
    /// The row the keyboard is on (Obsidian's `has-focus`).
    focused: Option<usize>,
    list: ListState,
    error: Option<SharedString>,
    generation: Generation,
    count_menu_open: bool,
    sort_menu_open: bool,
    menu_at: Point<Pixels>,
    /// The keyboard's row, as the field tells it to assistive technology.
    a11y: ListFocus,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchEvent> for SearchPane {}

impl Focusable for SearchPane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl SearchPane {
    pub fn new(cx: &mut Context<Self>) -> SearchPane {
        let input = cx.new(|cx| {
            let mut input = TextInput::new("Search...", cx);
            // Obsidian's `search-input-container`: the text starts 30 px
            // in, behind the magnifier.
            input.set_pad_left(px(30.));
            input.set_search();
            input
        });
        let a11y = ListFocus::default();
        input.update(cx, |input, _| input.set_a11y_list(a11y.clone()));
        let subscriptions = vec![cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            match event {
                InputEvent::Changed => {
                    // A new query builds a new result list, the way
                    // Obsidian's startSearch empties its own; only a re-run
                    // over the same query keeps the folds.
                    this.toggled.clear();
                    this.expanded.clear();
                    this.focused = None;
                    this.run(cx);
                    cx.emit(SearchEvent::StateChanged);
                }
                InputEvent::Down => this.focus_step(1, cx),
                InputEvent::Up => this.focus_step(-1, cx),
                InputEvent::Submit => this.activate_focused(cx),
                InputEvent::Cancel => {
                    if this.focused.is_some() {
                        this.focused = None;
                        cx.notify();
                    } else {
                        cx.emit(SearchEvent::Dismiss);
                    }
                }
            }
        })];
        SearchPane {
            input,
            a11y,
            state: None,
            results: Vec::new(),
            matching_case: false,
            explain: false,
            collapse_all: false,
            extra_context: false,
            sort: SortOrder::default(),
            settings_open: false,
            has_run: false,
            toggled: HashSet::new(),
            expanded: HashMap::new(),
            rows: Vec::new(),
            focused: None,
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            error: None,
            generation: Generation::default(),
            count_menu_open: false,
            sort_menu_open: false,
            menu_at: Point::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn set_state(&mut self, state: Arc<VaultState>, cx: &mut Context<Self>) {
        self.state = Some(state);
        self.run(cx);
    }

    /// Sets the field's text. The same text again is left alone: the field
    /// would report a change, and a change empties the folds and the focus
    /// and runs the query afresh, which a second Ctrl+Shift+F must not do.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.input.read(cx).text() == query {
            return;
        }
        self.input.update(cx, |i, cx| i.set_text(query, cx));
    }

    pub fn query(&self, cx: &App) -> String {
        self.input.read(cx).text().to_string()
    }

    /// Runs the current query again, after the vault changed.
    pub fn rerun(&mut self, cx: &mut Context<Self>) {
        self.run(cx);
    }

    // ----- leaf state ---------------------------------------------------------

    /// The leaf's `state` from `workspace.json`: the six keys Obsidian
    /// writes, each at its default when missing or unreadable. The query
    /// is set last so the search it starts sees the other five.
    pub fn restore(&mut self, state: &Value, cx: &mut Context<Self>) {
        let flag = |key: &str| state.get(key).and_then(Value::as_bool).unwrap_or(false);
        self.matching_case = flag("matchingCase");
        self.explain = flag("explainSearch");
        self.collapse_all = flag("collapseAll");
        self.extra_context = flag("extraContext");
        self.sort = state
            .get("sortOrder")
            .and_then(Value::as_str)
            .and_then(SortOrder::parse)
            .unwrap_or_default();
        let query = state
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        self.set_query(&query, cx);
        cx.notify();
    }

    /// The six keys, in the order Obsidian emits them.
    pub fn leaf_state(&self, cx: &App) -> Vec<(&'static str, Value)> {
        vec![
            ("query", json!(self.input.read(cx).text())),
            ("matchingCase", json!(self.matching_case)),
            ("explainSearch", json!(self.explain)),
            ("collapseAll", json!(self.collapse_all)),
            ("extraContext", json!(self.extra_context)),
            ("sortOrder", json!(self.sort.as_str())),
        ]
    }

    /// What the pane is showing, for the control socket's state dump: the
    /// count of the summary line and the files behind it, the message a bad
    /// query produced, the settings, the focused row and the result rows
    /// themselves. A collapsed file still reports its matches, since the
    /// count beside its name does too.
    pub fn describe(&self, rows: usize, cx: &App) -> Value {
        let total: usize = self.results.iter().map(FileResult::results).sum();
        // The note text turns a match's byte offset into a line number; it is
        // absent for a file the vault dropped since the search ran.
        let texts = self.state.as_ref().map(|state| state.texts());
        let results: Vec<Value> = self
            .results
            .iter()
            .take(rows)
            .map(|file| {
                let text = texts.as_ref().and_then(|t| file.text(t));
                let hits = file.matches.len();
                let matches: Vec<Value> = file
                    .matches
                    .iter()
                    .take(rows)
                    .map(|m| {
                        json!({
                            "line": text.as_ref().and_then(|t| line_number(t.as_str(), m.offset)),
                            "text": m.snippet,
                        })
                    })
                    .collect();
                // One note can hold more hits than the dump carries, so it
                // says how many it has, the same way every other capped list
                // in the dump does: `null` when nothing was dropped.
                let shown = matches.len();
                json!({
                    "path": file.path,
                    "name": file.name,
                    "title": file.title().0,
                    "flair": file.flair(),
                    "name_match": !file.name_ranges.is_empty(),
                    "collapsed": self.is_collapsed(&file.path),
                    "matches": matches,
                    "matches_total": if hits > shown { Some(hits) } else { None },
                })
            })
            .collect();
        let focused = self
            .focused
            .and_then(|ix| self.rows.get(ix))
            .map(|row| match row {
                Row::File { ix } => json!({"path": self.results[*ix].path, "match": Value::Null}),
                Row::Match { ix, m } => json!({"path": self.results[*ix].path, "match": m}),
            });
        json!({
            "query": self.input.read(cx).text(),
            "error": self.error,
            "files": self.results.len(),
            "matches": total,
            "count": self.count_text(cx),
            "matching_case": self.matching_case,
            "explain": self.explain,
            "collapse_all": self.collapse_all,
            "extra_context": self.extra_context,
            "sort_order": self.sort.as_str(),
            "settings_open": self.settings_open,
            "focused": focused,
            "scroll_top": self.list.logical_scroll_top().item_ix,
            "results": results,
        })
    }

    // ----- running ------------------------------------------------------------

    fn run(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        let ticket = self.generation.next();
        let Some(state) = self.state.clone() else {
            return;
        };
        if query.is_empty() {
            self.results.clear();
            self.error = None;
            self.replace_rows();
            cx.notify();
            return;
        }
        self.has_run = true;
        let tree = parse(&query);
        let tree = if self.matching_case {
            Query::CaseSensitive(Box::new(tree))
        } else {
            tree
        };
        let search = match Search::from_query(tree) {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(e.to_string().into());
                self.results.clear();
                self.replace_rows();
                cx.notify();
                return;
            }
        };
        if search.is_empty() {
            // `(`, `"`, a bare `OR`: the parser read what it could and found
            // no term. Obsidian's startSearch returns before adding a result
            // rather than listing the vault.
            self.results.clear();
            self.error = None;
            self.replace_rows();
            cx.notify();
            return;
        }
        self.error = None;
        let order = self.sort;
        let on_arrival = ticket.clone();
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    let mut results = run_search(&search, &state, &ticket)?;
                    sort_results(&mut results, order);
                    Some(results)
                })
                .await;
            this.update(cx, |pane, cx| {
                let Some(results) = results.filter(|_| !on_arrival.superseded()) else {
                    return;
                };
                pane.results = results;
                pane.replace_rows();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn is_collapsed(&self, path: &str) -> bool {
        self.collapse_all ^ self.toggled.contains(path)
    }

    fn rebuild_rows(&mut self) {
        // A file the new results dropped forgets its fold and its context.
        let live: HashSet<&str> = self.results.iter().map(|f| f.path.as_str()).collect();
        self.toggled.retain(|p| live.contains(p.as_str()));
        self.expanded.retain(|(p, _), _| live.contains(p.as_str()));
        let old = self.rows.len();
        self.rows.clear();
        for (ix, file) in self.results.iter().enumerate() {
            self.rows.push(Row::File { ix });
            if !self.is_collapsed(&file.path) {
                for m in 0..file.matches.len() {
                    self.rows.push(Row::Match { ix, m });
                }
            }
        }
        if self.rows.is_empty() {
            self.focused = None;
        } else if let Some(f) = self.focused.as_mut() {
            *f = (*f).min(self.rows.len() - 1);
        }
        // Replacing the items keeps the scroll position where a reset would
        // not; every row is measured again at the next paint.
        self.list.splice(0..old, self.rows.len());
    }

    /// A new result list: rows rebuilt and the list back at its top.
    fn replace_rows(&mut self) {
        self.rebuild_rows();
        self.list.reset(self.rows.len());
    }

    // ----- folds, focus, settings ---------------------------------------------

    fn toggle(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.toggled.remove(&path) {
            self.toggled.insert(path);
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// Folds or unfolds the focused row's file: Left folds, Right unfolds,
    /// as Obsidian's `onKeyArrowLeftInFocus` and `Right` do. True when the
    /// key did something.
    fn fold_focused(&mut self, collapse: bool, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.focused.and_then(|ix| self.rows.get(ix).copied()) else {
            return false;
        };
        let path = self.results[row.file()].path.clone();
        if self.is_collapsed(&path) == collapse {
            return true;
        }
        // Focus follows the file row, which is the one left on screen.
        if collapse {
            self.focused = self
                .rows
                .iter()
                .position(|r| *r == Row::File { ix: row.file() });
        }
        self.toggle(path, cx);
        true
    }

    fn focus_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let next = match self.focused {
            None if delta > 0 => Some(0),
            None => None,
            Some(ix) => {
                let n = ix as isize + delta;
                if n < 0 {
                    None
                } else {
                    Some((n as usize).min(self.rows.len() - 1))
                }
            }
        };
        self.focused = next;
        if let Some(ix) = next {
            self.list.scroll_to_reveal_item(ix);
        }
        cx.notify();
    }

    /// Enter on a focused row: the file, at the match when it is one, as
    /// `onKeyEnterInFocus` calls `onResultClick`.
    fn activate_focused(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.focused.and_then(|ix| self.rows.get(ix).copied()) else {
            return;
        };
        let file = &self.results[row.file()];
        let offset = match row {
            Row::File { .. } => None,
            Row::Match { m, .. } => file.open_offset(file.matches[m].offset),
        };
        cx.emit(SearchEvent::Open(file.path.clone(), offset));
    }

    fn set_matching_case(&mut self, on: bool, cx: &mut Context<Self>) {
        self.matching_case = on;
        self.run(cx);
        cx.emit(SearchEvent::StateChanged);
        cx.notify();
    }

    fn set_collapse_all(&mut self, on: bool, cx: &mut Context<Self>) {
        self.collapse_all = on;
        self.toggled.clear();
        self.rebuild_rows();
        cx.emit(SearchEvent::StateChanged);
        cx.notify();
    }

    fn set_extra_context(&mut self, on: bool, cx: &mut Context<Self>) {
        self.extra_context = on;
        // Every match's height changes: measure them again.
        self.list.splice(0..self.rows.len(), self.rows.len());
        cx.emit(SearchEvent::StateChanged);
        cx.notify();
    }

    fn set_explain(&mut self, on: bool, cx: &mut Context<Self>) {
        self.explain = on;
        cx.emit(SearchEvent::StateChanged);
        cx.notify();
    }

    /// `setSortOrder`: the list it has, in the new order; the query does
    /// not run again, and the folds and the focused file stay.
    fn set_sort(&mut self, order: SortOrder, cx: &mut Context<Self>) {
        self.sort_menu_open = false;
        if order == self.sort {
            cx.notify();
            return;
        }
        self.sort = order;
        let focused_path = self
            .focused
            .and_then(|ix| self.rows.get(ix))
            .map(|r| self.results[r.file()].path.clone());
        sort_results(&mut self.results, order);
        self.rebuild_rows();
        if let Some(path) = focused_path {
            self.focused = self
                .rows
                .iter()
                .position(|r| matches!(r, Row::File { ix } if self.results[*ix].path == path));
        }
        cx.emit(SearchEvent::StateChanged);
        cx.notify();
    }

    /// One more line of context above or below a match (its chevrons).
    fn grow_context(&mut self, path: String, offset: usize, above: bool, cx: &mut Context<Self>) {
        let entry = self.expanded.entry((path, offset)).or_insert((0, 0));
        if above {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
        self.list.splice(0..self.rows.len(), self.rows.len());
        cx.notify();
    }

    /// Left and Right fold and unfold the focused file before the field
    /// moves its caret; with no row focused they stay the field's. gpui
    /// dispatches a key's action before any key listener sees the key, so
    /// this takes the field's own actions in the capture phase.
    fn capture_left(
        &mut self,
        _: &crate::text_input::Left,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fold_focused(true, cx) {
            cx.stop_propagation();
        }
    }

    fn capture_right(
        &mut self,
        _: &crate::text_input::Right,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fold_focused(false, cx) {
            cx.stop_propagation();
        }
    }

    // ----- text ---------------------------------------------------------------

    /// The text of the count control: Obsidian's `labelResultCount`, "0
    /// results" once a query has run this session, nothing before.
    fn count_text(&self, cx: &App) -> SharedString {
        if let Some(err) = &self.error {
            return err.clone();
        }
        let total: usize = self.results.iter().map(FileResult::results).sum();
        if self.input.read(cx).text().trim().is_empty() && !self.has_run {
            return SharedString::default();
        }
        // The count names no file count; every occurrence counts.
        count_label(total).into()
    }

    /// The files in list order, for "Copy search results".
    fn copy_entries(&self) -> Vec<CopyEntry> {
        self.results
            .iter()
            .map(|f| CopyEntry {
                path: f.path.clone(),
                name: f.name.clone(),
            })
            .collect()
    }

    /// What a match row shows: the windowed line, or whole lines with
    /// context once "Show more context" is on or its chevrons were pressed.
    fn match_text(&self, file: &FileResult, m: &MatchLine) -> MatchLine {
        let grown = self
            .expanded
            .get(&(file.path.clone(), m.offset))
            .copied()
            .unwrap_or((0, 0));
        let extra = usize::from(self.extra_context);
        let (before, after) = (extra + grown.0, extra + grown.1);
        if before == 0 && after == 0 {
            return m.clone();
        }
        let Some(texts) = self.state.as_ref().map(|s| s.texts()) else {
            return m.clone();
        };
        let Some(text) = file.text(&texts) else {
            return m.clone();
        };
        context_window(&text, m.offset, before, after, &file.hits)
    }

    // ----- rendering ----------------------------------------------------------

    fn render_row(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.global::<Theme>().clone();
        let Some(row) = self.rows.get(row_ix).copied() else {
            return div().into_any_element();
        };
        let focused = self.focused == Some(row_ix);
        match row {
            Row::File { ix } => self.render_file_row(ix, row_ix, focused, &theme, cx),
            Row::Match { ix, m } => self.render_match_row(ix, m, row_ix, focused, &theme, cx),
        }
    }

    /// Obsidian's `tree-item-self search-result-file-title`: 13 px text in
    /// a 25 px row with an 8 px radius, padded 24 px at the left where the
    /// collapse chevron sits, the match count as a faint flair at the right.
    fn render_file_row(
        &self,
        ix: usize,
        row_ix: usize,
        focused: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let file = &self.results[ix];
        let collapsed = self.is_collapsed(&file.path);
        let path = file.path.clone();
        let (title, title_ranges) = file.title();
        let name = StyledText::new(SharedString::from(title)).with_highlights(highlights(
            &title_ranges,
            Highlight::Name,
            theme,
        ));
        let count = file.flair();
        div()
            .id(("search-file", row_ix))
            // A file's row: a tree item one level up from its matches,
            // open or folded, the match count its description. The
            // keyboard's row is not claimed here: the keyboard stays in
            // the field, which is not above the rows, and the field names
            // the row instead (`ListFocus`, in `render`).
            .a11y_tree_item(1, Some(!collapsed), false)
            .a11y_tree_row(file.name.clone(), (ix + 1, self.results.len()), false)
            .when(!count.is_empty(), |d| d.aria_description(count.clone()))
            .relative()
            .w_full()
            .h(px(FILE_ROW_HEIGHT))
            .mb(px(2.))
            .pl(px(24.))
            .pr(px(8.))
            .flex()
            .flex_row()
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(theme.tokens.nav_item_background_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focused = Some(row_ix);
                this.toggle(path.clone(), cx)
            }))
            .on_mouse_down(MouseButton::Right, {
                let path = file.path.clone();
                cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(SearchEvent::ContextMenu {
                        path: path.clone(),
                        file_row: true,
                        position: event.position,
                    });
                })
            })
            .child(
                // `tree-item-icon collapse-icon`: 16 px wide in the row's
                // left gutter, the 10 px chevron faint at 85 %.
                div()
                    .absolute()
                    .left(px(4.))
                    .top(px(0.))
                    .w(px(16.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(theme.tokens.icon_opacity)
                    .child(icon(
                        if collapsed {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        10.,
                        theme.tokens.collapse_icon_color,
                    )),
            )
            // `.search-result-file-title`: `--nav-item-color-active`, its
            // flair `--text-faint` (probe of 2026-11-02).
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(FONT_UI_SMALL))
                    .text_color(theme.tokens.nav_item_color_active)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(name),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .pl(px(8.))
                    .text_size(px(FONT_UI_SMALLER))
                    .text_color(theme.tokens.text_faint)
                    .child(count),
            )
            .children(focused.then(|| focus_ring(8., theme)))
            .into_any_element()
    }

    /// One `search-result-file-match` in its file's card
    /// (`search-result-file-matches`: the note's background, a 4 px radius,
    /// 4 px above and 8 px below). The rows are separate list items, so
    /// each paints its share of the card: the first its top corners, the
    /// last its bottom ones and the margin under it, and every row after
    /// the first the hairline above it. Under the pointer the row takes
    /// the accent wash and shows its "Show more context" chevrons.
    fn render_match_row(
        &self,
        ix: usize,
        m: usize,
        row_ix: usize,
        focused: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let file = &self.results[ix];
        let line = &file.matches[m];
        let shown = self.match_text(file, line);
        let path = file.path.clone();
        let offset = line.offset;
        let open_at = file.open_offset(offset);
        let first = m == 0;
        let last = m + 1 == file.matches.len();
        let text = StyledText::new(SharedString::from(shown.snippet.clone()))
            .with_highlights(highlights(&shown.ranges, Highlight::Match, theme));
        // Whether the note goes on above and below this line, which is
        // when a chevron has something to show.
        let (has_above, has_below) = {
            let texts = self.state.as_ref().map(|s| s.texts());
            let text = texts.as_ref().and_then(|t| file.text(t));
            match text {
                Some(t) => {
                    let end = t[offset.min(t.len())..]
                        .find('\n')
                        .map_or(t.len(), |i| offset + i);
                    (offset > 0, end + 1 < t.len())
                }
                None => (false, false),
            }
        };
        // A hovered match: `--text-selection`.
        let wash = theme.tokens.text_selection;
        let chevron_path = path.clone();
        let chevron = move |up: bool, cx: &mut Context<Self>| {
            let path = chevron_path.clone();
            div()
                .id((
                    if up {
                        "search-more-above"
                    } else {
                        "search-more-below"
                    },
                    row_ix,
                ))
                .absolute()
                .right(px(2.))
                .when(up, |d| d.top(px(2.)))
                .when(!up, |d| d.bottom(px(2.)))
                .px(px(3.))
                .py(px(1.))
                .rounded(px(4.))
                .cursor_pointer()
                .invisible()
                .group_hover("search-match", |s| s.visible())
                .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                .tooltip(tooltip("Show more context"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.grow_context(path.clone(), offset, up, cx);
                    cx.stop_propagation();
                }))
                .child(icon(
                    if up { "chevron-up" } else { "chevron-down" },
                    ICON_SIZE,
                    theme.tokens.text_faint,
                ))
        };
        let light = !theme.dark;
        div()
            .id(("search-match", row_ix))
            .a11y_tree_item(2, None, false)
            .a11y_tree_row(shown.snippet.clone(), (m + 1, file.matches.len()), false)
            .group("search-match")
            .relative()
            .w_full()
            // `.search-result-file-matches`: `--search-result-background`,
            // the rows parted by `--background-modifier-border`.
            .bg(theme.tokens.search_result_background)
            .when(first, |d| d.mt(px(4.)).rounded_t(px(4.)))
            .when(last, |d| d.mb(px(8.)).rounded_b(px(4.)))
            // The light theme rings the card with a hairline; the dark one
            // has only the hairlines between rows.
            .when(light, |d| {
                d.border_l_1()
                    .border_r_1()
                    .border_color(theme.tokens.background_modifier_border)
            })
            .when(light && first, |d| d.border_t_1())
            .when(light && last, |d| d.border_b_1())
            .when(!first, |d| {
                d.border_t_1()
                    .border_color(theme.tokens.background_modifier_border)
            })
            .pl(px(12.))
            .pr(px(20.))
            .py(px(8.))
            .cursor_pointer()
            .hover(move |s| s.bg(wash))
            .on_click({
                let path = path.clone();
                cx.listener(move |this, _, _, cx| {
                    this.focused = Some(row_ix);
                    cx.emit(SearchEvent::Open(path.clone(), open_at));
                })
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(SearchEvent::ContextMenu {
                        path: path.clone(),
                        file_row: false,
                        position: event.position,
                    });
                }),
            )
            .child(
                div()
                    .text_size(px(FONT_UI_SMALLER))
                    .line_height(relative(1.3))
                    .text_color(theme.tokens.text_muted)
                    .group_hover("search-match", |s| s.text_color(theme.tokens.text_normal))
                    .child(text),
            )
            .children(has_above.then(|| chevron(true, cx)))
            .children(has_below.then(|| chevron(false, cx)))
            .children(focused.then(|| focus_ring(4., theme)))
            .into_any_element()
    }

    /// `search-row`: the field with its magnifier, Match case decorator and
    /// clear button, then the Search settings button, 4 px apart.
    fn render_search_row(&mut self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let has_text = !self.input.read(cx).text().is_empty();
        // Room for the decorators the field's text must not run under:
        // the clear button only shows with text.
        let pad = if has_text { 60. } else { 32. };
        self.input
            .update(cx, |input, _| input.set_pad_right(px(pad)));
        let matching = self.matching_case;
        let mut active_wash = theme.tokens.interactive_accent;
        active_wash.a = ACTIVE_ALPHA;
        let match_case = div()
            .id("search-match-case")
            .w(px(24.))
            .h(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(matching, |d| d.bg(active_wash))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .tooltip(tooltip("Match case"))
            .on_click(cx.listener(move |this, _, _, cx| this.set_matching_case(!matching, cx)))
            .child(icon(
                "case-sensitive",
                ICON_SIZE,
                if matching {
                    theme.tokens.interactive_accent
                } else {
                    theme.tokens.icon_color
                },
            ));
        let clear = has_text.then(|| {
            div()
                .id("search-clear")
                .w(px(28.))
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .tooltip(tooltip("Clear search"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.set_query("", cx);
                    window.focus(&this.input.focus_handle(cx), cx);
                }))
                .child(
                    // `.search-input-clear-button`: a disc in
                    // `--search-clear-button-color`.
                    div()
                        .size(px(14.))
                        .rounded_full()
                        .bg(theme.tokens.search_clear_button_color)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("x", 9., theme.tokens.background_secondary)),
                )
        });
        let settings_open = self.settings_open;
        let settings = div()
            .id("search-settings")
            .flex_shrink_0()
            .w(px(28.))
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(settings_open, |d| d.bg(active_wash))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .tooltip(tooltip("Search settings"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings_open = !this.settings_open;
                cx.notify();
            }))
            .child(icon(
                "sliders-horizontal",
                ICON_SIZE,
                if settings_open {
                    theme.tokens.interactive_accent
                } else {
                    theme.tokens.icon_color
                },
            ));
        div()
            .flex_shrink_0()
            .mx(px(12.))
            .mt(px(12.))
            .mb(px(8.))
            .h(px(30.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .child(self.input.clone())
                    .child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .top(px(0.))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .child(icon("search", ICON_SIZE, theme.tokens.search_icon_color)),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(2.))
                            .top(px(0.))
                            .h(px(30.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.))
                            .child(match_case)
                            .children(clear),
                    ),
            )
            .child(settings)
    }

    /// `search-info-container`: the query as "Explain search terms" reads
    /// it, one line per node, children indented under their parent.
    fn render_explain(&self, theme: &Theme, cx: &App) -> Option<gpui::Div> {
        if !self.explain {
            return None;
        }
        let query = self.input.read(cx).text().trim().to_string();
        if query.is_empty() {
            return None;
        }
        let tree = parse(&query);
        let tree = if self.matching_case {
            Query::CaseSensitive(Box::new(tree))
        } else {
            tree
        };
        let lines: Vec<gpui::Div> = tree
            .explain()
            .lines()
            .map(|line| {
                let depth = (line.len() - line.trim_start().len()) / 2;
                div()
                    .pl(px(depth as f32 * 12.))
                    .child(SharedString::from(line.trim_start().to_string()))
            })
            .collect();
        Some(
            div()
                .flex_shrink_0()
                .px(px(16.))
                .pt(px(4.))
                .pb(px(8.))
                .flex()
                .flex_col()
                .text_size(px(FONT_UI_SMALLER))
                .line_height(relative(1.3))
                .text_color(theme.tokens.text_muted)
                .children(lines),
        )
    }

    /// `search-params`: the three toggles, 16 px in from the pane's edges.
    fn render_settings(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if !self.settings_open {
            return None;
        }
        let rows = [
            ("Collapse results", self.collapse_all, 0usize),
            ("Show more context", self.extra_context, 1),
            ("Explain search terms", self.explain, 2),
        ];
        Some(
            div()
                .flex_shrink_0()
                .mx(px(16.))
                .mt(px(4.))
                .mb(px(12.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(rows.into_iter().map(|(label, on, which)| {
                    div()
                        .h(px(19.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(FONT_UI_SMALL))
                                .text_color(theme.tokens.setting_item_name_color)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(label),
                        )
                        .child(
                            toggle(("search-toggle", which), on, theme).on_click(cx.listener(
                                move |this, _, _, cx| match which {
                                    0 => this.set_collapse_all(!on, cx),
                                    1 => this.set_extra_context(!on, cx),
                                    _ => this.set_explain(!on, cx),
                                },
                            )),
                        )
                })),
        )
    }

    /// `search-results-info`: the count with its menu at the left, the sort
    /// order at the right, 8 px above the results.
    fn render_results_info(&mut self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let count = self.count_text(cx);
        let count_open = self.count_menu_open;
        let count_control = div()
            .id("search-count")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .py(px(4.))
            .rounded(px(4.))
            .cursor_pointer()
            .text_size(px(FONT_UI_SMALLER))
            .text_color(theme.tokens.text_muted)
            .when(count_open, |d| d.bg(theme.tokens.background_modifier_hover))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .when(count.is_empty(), |d| d.invisible())
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                this.menu_at = event.position();
                this.count_menu_open = !this.count_menu_open;
                this.sort_menu_open = false;
                cx.notify();
            }))
            .child(div().whitespace_nowrap().child(count))
            .child(
                // `more-options-icon`: the ellipsis in a filled disc.
                div()
                    .size(px(14.))
                    .rounded_full()
                    .bg(theme.tokens.text_muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("ellipsis", 10., theme.tokens.background_secondary)),
            );
        let sort_open = self.sort_menu_open;
        let sort_control = div()
            .id("search-sort")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .h(px(24.))
            .pl(px(10.))
            .pr(px(8.))
            .rounded(px(5.))
            .cursor_pointer()
            .text_size(px(FONT_UI_SMALLER))
            .text_color(theme.tokens.text_muted)
            .when(sort_open, |d| d.bg(theme.tokens.background_modifier_hover))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .tooltip(tooltip("Change sort order"))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                this.menu_at = event.position();
                this.sort_menu_open = !this.sort_menu_open;
                this.count_menu_open = false;
                cx.notify();
            }))
            .child(div().whitespace_nowrap().child(self.sort.label()))
            .child(icon("chevrons-up-down", 12., theme.tokens.text_muted));
        div()
            .flex_shrink_0()
            .px(px(12.))
            .pb(px(8.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .relative()
                    .child(count_control)
                    .children(self.render_count_menu(theme, cx)),
            )
            .child(
                div()
                    .relative()
                    .child(sort_control)
                    .children(self.render_sort_menu(theme, cx)),
            )
    }

    /// The count's menu: Copy search results, Bookmark...
    fn render_count_menu(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.count_menu_open {
            return None;
        }
        let items = [
            menu_item(
                "search-count-item",
                0,
                Some("copy"),
                "Copy search results",
                false,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.count_menu_open = false;
                cx.emit(SearchEvent::CopyResults(this.copy_entries()));
                cx.notify();
            })),
            menu_item(
                "search-count-item",
                1,
                Some("bookmark"),
                "Bookmark...",
                false,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.count_menu_open = false;
                let query = this.query(cx);
                cx.emit(SearchEvent::Bookmark(query));
                cx.notify();
            })),
        ];
        let list = menu("search-count-menu", theme)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.count_menu_open = false;
                cx.notify();
            }))
            .children(items);
        Some(
            deferred(
                anchored()
                    .position(self.menu_at)
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The sort control's list: the six orders in three pairs, a check
    /// against the one in force. Obsidian's is a native `<select>`; this
    /// is the nearest thing the shell draws.
    fn render_sort_menu(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.sort_menu_open {
            return None;
        }
        let current = self.sort;
        let mut list =
            menu("search-sort-menu", theme).on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.sort_menu_open = false;
                cx.notify();
            }));
        for (ix, order) in SortOrder::ALL.into_iter().enumerate() {
            if ix > 0 && ix % 2 == 0 {
                list = list.child(
                    div()
                        .my_1()
                        .h(px(1.))
                        .bg(theme.tokens.background_modifier_border),
                );
            }
            list = list.child(
                menu_item(
                    "search-sort-item",
                    ix,
                    None,
                    order.label(),
                    order == current,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_sort(order, cx))),
            );
        }
        Some(
            deferred(
                anchored()
                    .position(self.menu_at)
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

impl Render for SearchPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let search_row = self.render_search_row(&theme, cx);
        let explain = self.render_explain(&theme, cx);
        let settings = self.render_settings(&theme, cx);
        let info = self.render_results_info(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .capture_action(cx.listener(Self::capture_left))
            .capture_action(cx.listener(Self::capture_right))
            // Before the field, which is told the tree and the keyboard's
            // row by it.
            .child(self.a11y.probe(Some((
                vec!["search-results".into()],
                self.focused.and_then(|ix| {
                    let id = match self.rows.get(ix)? {
                        Row::File { .. } => ("search-file", ix),
                        Row::Match { .. } => ("search-match", ix),
                    };
                    Some(vec![id.into()])
                }),
            ))))
            .child(search_row)
            .children(explain)
            .children(settings)
            .child(info)
            .child(
                // `.search-result-container`: 12 px of padding; the list
                // is virtualised since a match wraps to its own height.
                div()
                    .id("search-results")
                    .a11y_tree()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .px(px(CONTAINER_PAD))
                    .pt(px(CONTAINER_PAD))
                    .child(list(self.list.clone(), cx.processor(Self::render_row)).size_full()),
            )
    }
}

/// The keyboard's ring over a row: Obsidian's `has-focus`, 2 px of the
/// focus border inside the row's own radius. Drawn over the row rather
/// than as its border so arriving does not move the text.
fn focus_ring(radius: f32, theme: &Theme) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .border_2()
        .border_color(theme.tokens.background_modifier_border_focus)
}

/// A settings toggle the size of Obsidian's `checkbox-container` in a
/// pane: 34 by 19, the knob 15 in `--toggle-thumb-color`, the track
/// `--background-modifier-border-hover`, `--interactive-accent` when on
/// (probe of 2026-11-02, `settings.toggle`).
pub(crate) fn toggle(
    id: (&'static str, usize),
    on: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .relative()
        .w(px(34.))
        .h(px(19.))
        .rounded_full()
        .bg(if on {
            theme.tokens.interactive_accent
        } else {
            theme.tokens.background_modifier_border_hover
        })
        .cursor_pointer()
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if on { 17. } else { 2. }))
                .size(px(15.))
                .rounded_full()
                .bg(theme.tokens.toggle_thumb_color),
        )
}

/// A menu in the shape of Obsidian's: 8 px radius, a hairline border, 6 px
/// of padding around 13 px rows.
pub(crate) fn menu(id: &'static str, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .min_w(px(172.))
        .p(px(6.))
        .bg(theme.tokens.menu_background)
        .border_1()
        .border_color(theme.tokens.menu_border_color)
        .rounded(px(8.))
        .shadow_lg()
        .text_size(px(FONT_UI_SMALL))
        .text_color(theme.tokens.text_normal)
        // Keeps a click on an item from reaching what is under it.
        .occlude()
}

/// One `menu-item`: a 16 px icon slot, the title, padded 4 by 8 with a 4
/// px radius; `checked` draws a check in the slot instead.
pub(crate) fn menu_item(
    prefix: &'static str,
    ix: usize,
    icon_name: Option<&'static str>,
    title: &'static str,
    checked: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let glyph: Option<gpui::Svg> = if checked {
        Some(icon("check", 14., theme.tokens.text_muted))
    } else {
        icon_name.map(|n| icon(n, ICON_SIZE, theme.tokens.text_muted))
    };
    div()
        .id((prefix, ix))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
        .child(
            div()
                .w(px(16.))
                .h(px(16.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .children(glyph),
        )
        .child(div().whitespace_nowrap().child(title))
}

pub type Inputs = (
    Vec<String>,
    Vec<Range<usize>>,
    Vec<Range<usize>>,
    Vec<TaskLine>,
);

/// Per-file search inputs derived from the cache record: tags, block
/// ranges, section ranges and task lines.
pub fn inputs(meta: &CachedMetadata, text: &str) -> Inputs {
    let all = Reads {
        tags: true,
        blocks: true,
        sections: true,
        tasks: true,
        properties: true,
    };
    inputs_for(meta, text, all)
}

/// [`inputs`], with what the query does not read left empty.
fn inputs_for(meta: &CachedMetadata, text: &str, reads: Reads) -> Inputs {
    let tags: Vec<String> = if reads.tags {
        all_tags(meta)
            .into_iter()
            .map(|t| t.to_lowercase())
            .collect()
    } else {
        Vec::new()
    };
    let blocks: Vec<Range<usize>> = if reads.blocks {
        meta.sections
            .iter()
            .map(|s| s.position.start.offset..s.position.end.offset)
            .collect()
    } else {
        Vec::new()
    };
    let mut sections = Vec::new();
    if reads.sections {
        let mut at = 0;
        for h in &meta.headings {
            let start = h.position.start.offset;
            if start > at {
                sections.push(at..start);
            }
            at = start;
        }
        sections.push(at..text.len());
    }
    let tasks: Vec<TaskLine> = if reads.tasks {
        meta.list_items
            .iter()
            .filter_map(|item| {
                item.task.map(|c| TaskLine {
                    range: item.position.start.offset..item.position.end.offset,
                    done: c != ' ',
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    (tags, blocks, sections, tasks)
}

/// The count's words: "1 result", and "N results" for any other N, "0
/// results" included (Obsidian 1.15.1, `search-counts.mjs`).
pub fn count_label(total: usize) -> String {
    if total == 1 {
        "1 result".into()
    } else {
        format!("{total} results")
    }
}

/// One note as the matcher sees it, taken out of the cache.
/// Its path and text are the snapshot's.
struct Prepared<'a> {
    path: &'a str,
    text: &'a str,
    inputs: Inputs,
    frontmatter: Option<serde_yaml::Value>,
}

/// Runs `search` over every note; results in file name order. `None` when
/// `ticket` was superseded before it was done: each file looks at it first.
pub fn run_search(search: &Search, state: &VaultState, ticket: &Ticket) -> Option<Vec<FileResult>> {
    let times: HashMap<String, (u64, u64)> = state
        .vault()
        .files()
        .iter()
        .map(|f| (f.path.clone(), (f.mtime, f.ctime)))
        .collect();
    // Excluded files are not searched at all, an explicit `path:` included
    // (Obsidian 1.15.1, observed 2026-11-16, `excluded-files.mjs` step s02).
    let excluded = state.excluded().clone();
    // What the matcher needs of each note is taken out of the cache while it
    // is read, and the matching runs on that with no lock held, so a change
    // to the index waits for the first part only.
    let texts = state.texts_snapshot();
    let reads = search.reads();
    let match_one = |file: Prepared<'_>| {
        if ticket.superseded() {
            return None;
        }
        let (path, text) = (file.path, file.text);
        let (tags, blocks, sections, tasks) = &file.inputs;
        let searched = SearchFile {
            path,
            content: text,
            tags,
            frontmatter: file.frontmatter.as_ref(),
            blocks,
            sections,
            tasks,
        };
        let hits = search.matches(&searched)?;
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md");
        let (mtime, ctime) = times.get(path).copied().unwrap_or((0, 0));
        Some(FileResult {
            path: path.to_string(),
            name: name.to_string(),
            name_ranges: clamp(&hits.name, name.len()),
            path_ranges: hits.path,
            matches: match_lines(text, &hits.content),
            hits: hits.content,
            mtime,
            ctime,
            text: None,
        })
    };
    let mut results: Vec<FileResult> = if reads == Reads::default() {
        // A query of the text alone needs nothing of the cache. The texts
        // are the notes the cache holds: the two change together, in
        // `VaultState::index_mut`.
        texts
            .par_iter()
            .filter(|(path, _)| !excluded.is_excluded(path))
            .filter_map(|(path, text)| {
                match_one(Prepared {
                    path,
                    text,
                    inputs: Inputs::default(),
                    frontmatter: None,
                })
            })
            .collect()
    } else {
        let files: Vec<Prepared<'_>> = {
            let cache = state.cache();
            let metas: Vec<(&str, &CachedMetadata)> = cache
                .files()
                .filter(|(path, _)| !excluded.is_excluded(path))
                .collect();
            metas
                .par_iter()
                .filter_map(|&(path, meta)| {
                    if ticket.superseded() {
                        return None;
                    }
                    let (path, text) = texts.get_key_value(path)?;
                    Some(Prepared {
                        path,
                        text,
                        // Each part only for a query that looks at it.
                        inputs: inputs_for(meta, text, reads),
                        frontmatter: meta
                            .frontmatter
                            .as_ref()
                            .filter(|_| reads.properties)
                            .cloned(),
                    })
                })
                .collect()
        };
        files.into_par_iter().filter_map(match_one).collect()
    };
    // Canvases are searched too, card by card (Search's own job, Parity gate
    // day 1, D14). Their text is read from disk: the cache holds notes only.
    let (root, canvases): (std::path::PathBuf, Vec<(String, u64, u64)>) = {
        let vault = state.vault();
        let canvases = vault
            .files()
            .iter()
            .filter(|f| f.kind == FileKind::Canvas && !excluded.is_excluded(&f.path))
            .map(|f| (f.path.clone(), f.mtime, f.ctime))
            .collect();
        (vault.root().to_path_buf(), canvases)
    };
    results.par_extend(canvases.par_iter().filter_map(|(path, mtime, ctime)| {
        if ticket.superseded() {
            return None;
        }
        let json = std::fs::read_to_string(root.join(path)).ok()?;
        canvas_result(search, path, &json, *mtime, *ctime)
    }));
    if ticket.superseded() {
        return None;
    }
    sort_results(&mut results, SortOrder::Alphabetical);
    Some(results)
}

/// Searches one note: its text, tags, frontmatter, blocks, sections and
/// tasks, its name and its path. [`run_search`] prepares its notes in one
/// pass and matches them in another, so only the tests go through this.
#[cfg(test)]
pub fn note_result(
    search: &Search,
    path: &str,
    text: &str,
    meta: &CachedMetadata,
    mtime: u64,
    ctime: u64,
) -> Option<FileResult> {
    let (tags, blocks, sections, tasks) = inputs(meta, text);
    let file = SearchFile {
        path,
        content: text,
        tags: &tags,
        frontmatter: meta.frontmatter.as_ref(),
        blocks: &blocks,
        sections: &sections,
        tasks: &tasks,
    };
    let hits = search.matches(&file)?;
    let name = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".md");
    Some(FileResult {
        path: path.to_string(),
        name: name.to_string(),
        name_ranges: clamp(&hits.name, name.len()),
        path_ranges: hits.path,
        matches: match_lines(text, &hits.content),
        hits: hits.content,
        mtime,
        ctime,
        text: None,
    })
}

/// Searches a canvas the way Obsidian 1.15 does (`canvas-search.mjs`, see
/// [[Specification#Search over canvases]]): the file itself with no content,
/// for its name and path, and then each **text card** on its own, as if it
/// were a note of its own text: a phrase, `line:`, `section:` and `block:`
/// stay inside one card, and two words in two cards do not match. Groups'
/// labels, file and link cards, edges and the JSON are not searched.
pub fn canvas_result(
    search: &Search,
    path: &str,
    json: &str,
    mtime: u64,
    ctime: u64,
) -> Option<FileResult> {
    let cards: Vec<String> = Canvas::from_json(json)
        .map(|canvas| {
            canvas
                .nodes
                .into_iter()
                .filter(|n| n.kind == NodeType::Text)
                .filter_map(|n| n.text)
                .collect()
        })
        .unwrap_or_default();
    let whole = SearchFile {
        path,
        content: "",
        tags: &[],
        frontmatter: None,
        blocks: &[],
        sections: &[],
        tasks: &[],
    };
    let named = search.matches(&whole);
    let mut text = String::new();
    let mut hits: Vec<Range<usize>> = Vec::new();
    let mut any_card = false;
    for card in &cards {
        if !text.is_empty() {
            text.push('\n');
        }
        let base = text.len();
        text.push_str(card);
        let meta = scoria_cache::index_markdown(card);
        let (tags, blocks, sections, tasks) = inputs(&meta, card);
        let file = SearchFile {
            path,
            content: card,
            tags: &tags,
            frontmatter: None,
            blocks: &blocks,
            sections: &sections,
            tasks: &tasks,
        };
        if let Some(found) = search.matches_part(&file) {
            any_card = true;
            hits.extend(found.content.iter().map(|r| r.start + base..r.end + base));
        }
    }
    if named.is_none() && !any_card {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    // The path's hits stand only while no card has a hit to show:
    // `path:canvas` over `Canvas/Needle board.canvas` read 2 with the path
    // for title, `path:canvas needle` 1 (the name) with the name for title.
    let (name_ranges, path_ranges) = match named {
        Some(n) => (
            clamp(&n.name, name.len()),
            if hits.is_empty() { n.path } else { Vec::new() },
        ),
        None => (Vec::new(), Vec::new()),
    };
    Some(FileResult {
        path: path.to_string(),
        name: name.to_string(),
        name_ranges,
        path_ranges,
        matches: match_lines(&text, &hits),
        hits,
        mtime,
        ctime,
        text: Some(Arc::new(text)),
    })
}

/// Puts results in `order`. The name orders are Obsidian's alphabetical
/// collation (numeric, locale-aware) over a file list that is already in
/// full-path-descending order, which is what `getVault().getMarkdownFiles()`
/// returns, so a tie is broken by the path **descending**: a note in a folder
/// sorts ahead of a root note of the same name, and `notes/apple` ahead of
/// `apple.md` (see [[Specification#The search collation tie, explained]]).
/// Z to A swaps the basename groups only — inside a tie the order is
/// unchanged, so the reversal is of the name comparison alone. The time
/// orders sort by the time alone and are stable, so files sharing a time keep
/// the order they had — which is what Obsidian's rows did when the sort was
/// switched.
pub fn sort_results(results: &mut [FileResult], order: SortOrder) {
    let tie = |a: &FileResult, b: &FileResult| b.path.cmp(&a.path);
    match order {
        SortOrder::Alphabetical => {
            results.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| tie(a, b)));
        }
        SortOrder::AlphabeticalReverse => {
            results.sort_by(|a, b| natural_cmp(&b.name, &a.name).then_with(|| tie(a, b)));
        }
        SortOrder::ByModifiedTime => results.sort_by_key(|r| std::cmp::Reverse(r.mtime)),
        SortOrder::ByModifiedTimeReverse => results.sort_by_key(|r| r.mtime),
        SortOrder::ByCreatedTime => results.sort_by_key(|r| std::cmp::Reverse(r.ctime)),
        SortOrder::ByCreatedTimeReverse => results.sort_by_key(|r| r.ctime),
    }
}

/// The matcher reports name hits against the base name with its extension;
/// the row shows the name without it, so a hit reaching into `.md` is cut
/// there and one that lies entirely inside it is dropped.
fn clamp(ranges: &[Range<usize>], len: usize) -> Vec<Range<usize>> {
    ranges
        .iter()
        .filter(|r| r.start < len)
        .map(|r| r.start..r.end.min(len))
        .collect()
}

/// Obsidian's `search-result-file-matched-text`: the highlight behind the
/// text, the weight unchanged; a match row's text brightens to the normal
/// colour under the highlight while the rest of the row stays muted.
fn highlights(
    ranges: &[Range<usize>],
    kind: Highlight,
    theme: &Theme,
) -> Vec<(Range<usize>, HighlightStyle)> {
    ranges
        .iter()
        .map(|r| {
            (
                r.clone(),
                HighlightStyle {
                    background_color: Some(theme.tokens.highlight_background),
                    color: match kind {
                        Highlight::Name => None,
                        Highlight::Match => Some(theme.tokens.text_normal),
                    },
                    ..HighlightStyle::default()
                },
            )
        })
        .collect()
}

/// Zero-based line of a byte offset, like Obsidian's `Pos`. `None` when the
/// offset no longer falls on a character boundary of the text, which a stale
/// result over a changed note can do.
fn line_number(text: &str, offset: usize) -> Option<usize> {
    text.get(..offset)
        .map(|before| before.matches('\n').count())
}

/// The link style of "Copy search results".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkStyle {
    #[default]
    None,
    Wikilink,
    Markdown,
}

impl LinkStyle {
    pub const ALL: [LinkStyle; 3] = [LinkStyle::None, LinkStyle::Wikilink, LinkStyle::Markdown];

    pub fn label(self) -> &'static str {
        match self {
            LinkStyle::None => "None",
            LinkStyle::Wikilink => "Wikilink",
            LinkStyle::Markdown => "Markdown link",
        }
    }
}

/// The list prefix of "Copy search results".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListPrefix {
    #[default]
    None,
    Dash,
    Asterisk,
    Numbered,
}

impl ListPrefix {
    pub const ALL: [ListPrefix; 4] = [
        ListPrefix::None,
        ListPrefix::Dash,
        ListPrefix::Asterisk,
        ListPrefix::Numbered,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ListPrefix::None => "None",
            ListPrefix::Dash => "Dash (-)",
            ListPrefix::Asterisk => "Asterisk (*)",
            ListPrefix::Numbered => "Numbered",
        }
    }
}

/// The text of the "Copy search results" modal: one line per file in list
/// order, joined by `\n` with no trailing newline. The name form is the
/// base name without extension, the path form the vault path with its
/// extension; a Markdown link's text is always the name and its target is
/// not percent-encoded. These are the 24 combinations the spec records.
pub fn copy_text(
    entries: &[CopyEntry],
    show_path: bool,
    link: LinkStyle,
    prefix: ListPrefix,
) -> String {
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let target = if show_path {
                e.path.as_str()
            } else {
                e.name.as_str()
            };
            let body = match link {
                LinkStyle::None => target.to_string(),
                LinkStyle::Wikilink => format!("[[{target}]]"),
                LinkStyle::Markdown => format!("[{}]({target})", e.name),
            };
            match prefix {
                ListPrefix::None => body,
                ListPrefix::Dash => format!("- {body}"),
                ListPrefix::Asterisk => format!("* {body}"),
                ListPrefix::Numbered => format!("{}. {body}", i + 1),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    /// A vault in a tempdir with `app.json` excluding `Archive/`.
    fn excluding_vault() -> (tempfile::TempDir, VaultState) {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        std::fs::create_dir_all(r.join(".obsidian")).unwrap();
        std::fs::create_dir_all(r.join("Archive")).unwrap();
        std::fs::write(
            r.join(".obsidian/app.json"),
            r#"{"userIgnoreFilters":["Archive/"]}"#,
        )
        .unwrap();
        std::fs::write(r.join("Keep.md"), "zebra keep").unwrap();
        std::fs::write(r.join("Archived note.md"), "zebra archived").unwrap();
        std::fs::write(r.join("Archive/Old.md"), "zebra old").unwrap();
        let state = VaultState::load(&r.to_path_buf()).unwrap();
        (dir, state)
    }

    #[test]
    fn excluded_files_are_not_searched_even_by_path() {
        let (_dir, state) = excluding_vault();
        let paths = |q: &str| -> Vec<String> {
            run_search(&Search::new(q).unwrap(), &state, &Ticket::never())
                .unwrap()
                .into_iter()
                .map(|r| r.path)
                .collect()
        };
        assert_eq!(paths("zebra"), ["Archived note.md", "Keep.md"]);
        assert_eq!(paths("path:Archive zebra"), ["Archived note.md"]);
    }

    #[test]
    fn a_superseded_search_or_one_whose_pane_closed_gives_nothing() {
        let (_dir, state) = excluding_vault();
        let search = Search::new("zebra").unwrap();
        let pane = Generation::default();
        let ticket = pane.next();
        assert_eq!(
            run_search(&search, &state, &ticket).map(|r| r.len()),
            Some(2)
        );
        let newer = pane.next();
        assert!(run_search(&search, &state, &ticket).is_none());
        drop(pane);
        assert!(run_search(&search, &state, &newer).is_none());
    }

    fn result(path: &str) -> FileResult {
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md");
        FileResult {
            path: path.to_string(),
            name: name.to_string(),
            name_ranges: Vec::new(),
            path_ranges: Vec::new(),
            matches: Vec::new(),
            hits: Vec::new(),
            mtime: 0,
            ctime: 0,
            text: None,
        }
    }

    #[test]
    fn results_sort_the_way_obsidian_collates() {
        let mut results: Vec<FileResult> = ["Note 10.md", "9 needle.md", "Note 2.md", "_needle.md"]
            .iter()
            .map(|p| result(p))
            .collect();
        sort_results(&mut results, SortOrder::Alphabetical);
        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["_needle", "9 needle", "Note 2", "Note 10"]);
        sort_results(&mut results, SortOrder::AlphabeticalReverse);
        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["Note 10", "Note 2", "9 needle", "_needle"]);
        // Same basename: the tie is the full path descending, so a note in a
        // folder comes ahead of a root note of the same name. This is the
        // probe's own eight-`apple` case and its observed order.
        let paths = [
            "zzz/apple.md",
            "z/apple.md",
            "m/n/apple.md",
            "m/apple.md",
            "apple.md",
            "a/b/c/apple.md",
            "a/apple.md",
            "APPLE.md",
        ];
        let mut same: Vec<FileResult> = paths.iter().map(|p| result(p)).collect();
        same.sort_by(|x, y| x.path.cmp(&y.path));
        sort_results(&mut same, SortOrder::Alphabetical);
        let order: Vec<&str> = same.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(order, paths);
        let mut mixed: Vec<FileResult> = ["notes/b.md", "b.md", "notes/a.md", "a.md"]
            .iter()
            .map(|p| result(p))
            .collect();
        sort_results(&mut mixed, SortOrder::AlphabeticalReverse);
        let order: Vec<&str> = mixed.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(order, vec!["notes/b.md", "b.md", "notes/a.md", "a.md"]);
    }

    #[test]
    fn time_orders_keep_the_order_of_a_tie() {
        // The probe: created time put nine files in one group, and inside
        // it the rows kept the order they had before the switch.
        let mut results: Vec<FileResult> = ["c.md", "a.md", "b.md", "d.md"]
            .iter()
            .map(|p| result(p))
            .collect();
        for (i, r) in results.iter_mut().enumerate() {
            r.mtime = 100 - i as u64;
            r.ctime = if r.name == "d" { 1 } else { 5 };
        }
        sort_results(&mut results, SortOrder::ByModifiedTimeReverse);
        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["d", "b", "a", "c"]);
        sort_results(&mut results, SortOrder::ByCreatedTime);
        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["b", "a", "c", "d"], "the tie keeps its order");
        sort_results(&mut results, SortOrder::ByCreatedTimeReverse);
        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["d", "b", "a", "c"]);
    }

    #[test]
    fn name_hits_are_cut_at_the_extension_and_counted_once() {
        // Ranges are against "Needle.md", the row shows "Needle".
        assert_eq!(clamp(&[0..6], 6), vec![0..6]);
        assert_eq!(clamp(&[4..9], 6), vec![4..6], "a hit over `.md` is cut");
        assert!(
            clamp(&[6..9], 6).is_empty(),
            "a hit inside `.md` is dropped"
        );
        let mut file = result("Needle.md");
        assert_eq!(file.results(), 0);
        file.name_ranges = vec![0..6];
        assert_eq!(file.results(), 1, "a name hit counts as one result");
        assert_eq!(file.flair(), "", "but not beside the file");
        file.hits = vec![0..6];
        assert_eq!(file.results(), 2);
        assert_eq!(file.flair(), "1");
    }

    /// `Board.canvas` of `tools/obsidian-probe/canvas-search.mjs`: three text
    /// cards, a labelled group, a file card, a link card and a labelled edge.
    const BOARD: &str = r##"{"nodes":[
        {"id":"a1","type":"text","text":"First needle card.\n\nSecond line with needle and needle.\n\n## Heading needle\n\nUnder the heading #cardtag","x":0,"y":0,"width":300,"height":200},
        {"id":"a2","type":"text","text":"card two, nothing","x":400,"y":0,"width":250,"height":60},
        {"id":"a3","type":"text","text":"third Needle card","x":0,"y":300,"width":250,"height":60},
        {"id":"g1","type":"group","label":"needle group","x":-50,"y":-50,"width":800,"height":500},
        {"id":"f1","type":"file","file":"Plain.md","x":800,"y":0,"width":250,"height":60},
        {"id":"l1","type":"link","url":"https://example.com/needle","x":800,"y":300,"width":250,"height":60}],
        "edges":[{"id":"e1","fromNode":"a1","fromSide":"bottom","toNode":"a3","toSide":"top","label":"needle edge"}]}"##;

    fn canvas(query: &str, case: bool, path: &str, json: &str) -> Option<FileResult> {
        let mut q = parse(query);
        if case {
            q = Query::CaseSensitive(Box::new(q));
        }
        canvas_result(&Search::from_query(q).unwrap(), path, json, 0, 0)
    }

    fn lines(r: &FileResult) -> Vec<&str> {
        r.matches.iter().map(|m| m.snippet.as_str()).collect()
    }

    #[test]
    fn a_canvas_is_searched_card_by_card_as_obsidian_does() {
        // Every row and count below is what Obsidian 1.15 showed for the
        // same canvas (`canvas-search.mjs`, D14 of the Parity gate's day 1).
        let r = canvas("needle", false, "Board.canvas", BOARD).unwrap();
        assert_eq!(
            lines(&r),
            [
                "First needle card.",
                "Second line with needle and needle.",
                "## Heading needle",
                "third Needle card"
            ]
        );
        assert_eq!(r.matches[1].ranges.len(), 2, "both hits on the line");
        assert_eq!(r.results(), 0, "a canvas's card lines count nothing");
        assert_eq!(r.flair(), "", "and its row has no number");
        assert_eq!(r.name, "Board.canvas");
        assert_eq!(r.open_offset(r.matches[3].offset), None);

        let r = canvas("card", false, "Board.canvas", BOARD).unwrap();
        assert_eq!(
            lines(&r),
            [
                "First needle card.",
                "Under the heading #cardtag",
                "card two, nothing",
                "third Needle card"
            ],
            "cards in file order"
        );
        let one = |q: &str| canvas(q, false, "Board.canvas", BOARD).map(|r| lines(&r).join(" | "));
        assert_eq!(
            one("\"second line\"").unwrap(),
            "Second line with needle and needle."
        );
        assert_eq!(
            one("line:(second needle)").unwrap(),
            "Second line with needle and needle."
        );
        assert_eq!(
            one("section:(heading needle)").unwrap(),
            "## Heading needle | Under the heading #cardtag"
        );
        assert_eq!(
            one("block:(needle card)").unwrap(),
            "First needle card. | third Needle card"
        );
        assert_eq!(one("tag:#cardtag").unwrap(), "Under the heading #cardtag");
        assert_eq!(one("/need\\w+/").unwrap().matches('|').count(), 3);
        assert_eq!(one("file:board two").unwrap(), "card two, nothing");
        // Nothing but text cards is searched, and a query is one card's.
        for q in [
            "example.com",
            "edge",
            "group",
            "Plain",
            "nodes",
            "a1",
            "needle two",
            "task:needle",
        ] {
            assert_eq!(one(q), None, "{q}");
        }
        assert_eq!(
            one("needle OR two").unwrap().matches('|').count(),
            4,
            "five lines, `two` in the second card"
        );
        assert_eq!(one("nothing -needle").unwrap(), "card two, nothing");
        assert_eq!(
            one("-needle").unwrap(),
            "",
            "the file matches; no line does"
        );
    }

    #[test]
    fn a_canvas_name_counts_once_and_an_empty_canvas_still_has_a_name() {
        let named = r#"{"nodes":[{"id":"b1","type":"text","text":"nothing here","x":0,"y":0,"width":250,"height":60}],"edges":[]}"#;
        let r = canvas("needle", false, "Needle board.canvas", named).unwrap();
        assert!(r.matches.is_empty());
        assert_eq!(r.name_ranges, vec![0..6]);
        assert_eq!(r.results(), 1, "a canvas's name hit counts as one");
        let r = canvas("Needle", true, "Needle board.canvas", named).unwrap();
        assert_eq!(r.name_ranges, vec![0..6], "`Needle` with Match case");
        assert_eq!(
            lines(&canvas("Needle", true, "Board.canvas", BOARD).unwrap()),
            ["third Needle card"]
        );
        assert!(canvas("file:needle", false, "Board.canvas", BOARD).is_none());
        assert!(canvas("-needle", false, "Empty.canvas", "{}").is_some());
        assert!(canvas("anything", false, "Empty.canvas", "{}").is_none());
        assert!(canvas("anything", false, "Broken.canvas", "not json").is_none());
    }

    /// The vault of `tools/obsidian-probe/search-counts.mjs`.
    const COUNT_NOTES: &[(&str, &str)] = &[
        (
            "Alpha.md",
            "One needle here.\nTwo needle and needle.\nThree needle needle needle.\nreact with next, then react and next again.\nCodes PZ12 and PZ34 and PZ56.\nTagged #probe and again #probe.\n\n## Section needle\n\nUnder the section, needle once more.\n",
        ),
        ("Needle name.md", "A needle inside the named note.\n"),
        ("Folder/Path only.md", "Nothing to find here.\nSecond line.\n"),
        ("Empty.md", ""),
        ("Echo/Echo echo.md", "One echo in the text.\n"),
        ("Overlap.md", "Codes PZ12PZ34 touch.\nwordword here.\n"),
    ];
    const COUNT_CANVAS: &str = r#"{"nodes":[{"id":"c1","type":"text","text":"needle and needle","x":0,"y":0,"width":250,"height":60}],"edges":[]}"#;

    /// The count text and each row's title and number, as the pane draws
    /// them, for `query` over that vault.
    fn counts(query: &str, case: bool) -> (String, Vec<(String, String)>) {
        let mut q = parse(query);
        if case {
            q = Query::CaseSensitive(Box::new(q));
        }
        let search = Search::from_query(q).unwrap();
        let mut results: Vec<FileResult> = COUNT_NOTES
            .iter()
            .filter_map(|(path, text)| {
                let meta = scoria_cache::index_markdown(text);
                note_result(&search, path, text, &meta, 0, 0)
            })
            .collect();
        results.extend(canvas_result(
            &search,
            "Canvas/Needle board.canvas",
            COUNT_CANVAS,
            0,
            0,
        ));
        sort_results(&mut results, SortOrder::Alphabetical);
        let total: usize = results.iter().map(FileResult::results).sum();
        let rows = results
            .iter()
            .map(|r| (r.title().0, r.flair().to_string()))
            .collect();
        (count_label(total), rows)
    }

    fn rows(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(t, f)| (t.to_string(), f.to_string()))
            .collect()
    }

    /// Every count, title and number below is what Obsidian 1.15.1 showed
    /// for the same vault (`search-counts.mjs`, D9 of the Parity gate's day
    /// 1): every occurrence counts, a name hit in the total only, a `path:`
    /// hit beside the file too, with the whole path for title.
    #[test]
    fn search_counts_every_occurrence_as_obsidian_does() {
        let check = |q: &str, case: bool, total: usize, want: &[(&str, &str)]| {
            let (count, got) = counts(q, case);
            assert_eq!(count, count_label(total), "{q}");
            let mut got = got;
            let mut want = rows(want);
            got.sort();
            want.sort();
            assert_eq!(got, want, "{q}");
        };
        check(
            "needle",
            false,
            11,
            &[
                ("Alpha", "8"),
                ("Needle board.canvas", ""),
                ("Needle name", "1"),
            ],
        );
        check(
            "Needle",
            true,
            2,
            &[("Needle board.canvas", ""), ("Needle name", "")],
        );
        check("\"needle needle\"", false, 1, &[("Alpha", "1")]);
        check("line:(react next)", false, 4, &[("Alpha", "4")]);
        check("react OR next", false, 4, &[("Alpha", "4")]);
        check("section:(section needle)", false, 4, &[("Alpha", "4")]);
        check(
            "content:needle",
            false,
            9,
            &[
                ("Alpha", "8"),
                ("Needle board.canvas", ""),
                ("Needle name", "1"),
            ],
        );
        check("/PZ\\d\\d/", false, 4, &[("Alpha", "3"), ("Overlap", "1")]);
        check("tag:#probe", false, 2, &[("Alpha", "2")]);
        check("#probe", false, 2, &[("Alpha", "2")]);
        check("path:folder", false, 1, &[("Folder/Path only.md", "1")]);
        check("path:alpha", false, 1, &[("Alpha.md", "1")]);
        check("file:path", false, 1, &[("Path only", "")]);
        check(
            "file:needle needle",
            false,
            3,
            &[("Needle board.canvas", ""), ("Needle name", "1")],
        );
        check(
            "path:folder nothing",
            false,
            2,
            &[("Folder/Path only.md", "2")],
        );
        check(
            "-needle",
            false,
            0,
            &[
                ("Echo echo", ""),
                ("Empty", ""),
                ("Overlap", ""),
                ("Path only", ""),
            ],
        );
        check("nothing -needle", false, 1, &[("Path only", "1")]);
        check("name", false, 2, &[("Needle name", "1")]);
        check("echo", false, 3, &[("Echo echo", "1")]);
        check("file:echo", false, 2, &[("Echo echo", "")]);
        check("path:echo", false, 3, &[("Echo/Echo echo.md", "3")]);
        check("path:echo echo", false, 8, &[("Echo/Echo echo.md", "6")]);
        check("needle \"needle needle\"", false, 7, &[("Alpha", "7")]);
        check("/PZ\\d\\d/ touch", false, 2, &[("Overlap", "2")]);
        check("wordword word", false, 1, &[("Overlap", "1")]);
        check(
            "path:canvas",
            false,
            2,
            &[("Canvas/Needle board.canvas", "2")],
        );
        check(
            "path:canvas needle",
            false,
            1,
            &[("Needle board.canvas", "")],
        );
    }

    #[test]
    fn the_count_says_result_for_one() {
        assert_eq!(count_label(0), "0 results");
        assert_eq!(count_label(1), "1 result");
        assert_eq!(count_label(11), "11 results");
    }

    /// A `path:` title marks the path's hits and the name's in one, merged.
    #[test]
    fn a_path_title_marks_the_path_and_the_name() {
        let search = Search::new("path:echo echo").unwrap();
        let text = "One echo in the text.\n";
        let meta = scoria_cache::index_markdown(text);
        let r = note_result(&search, "Echo/Echo echo.md", text, &meta, 0, 0).unwrap();
        let (title, ranges) = r.title();
        assert_eq!(title, "Echo/Echo echo.md");
        assert_eq!(ranges, vec![0..4, 5..9, 10..14]);
    }

    #[test]
    fn copy_text_matches_the_24_observed_forms() {
        let entries = vec![
            CopyEntry {
                path: "apple.md".into(),
                name: "apple".into(),
            },
            CopyEntry {
                path: "Apple Pie.md".into(),
                name: "Apple Pie".into(),
            },
            CopyEntry {
                path: "notes/banana.md".into(),
                name: "banana".into(),
            },
            CopyEntry {
                path: "mango.md".into(),
                name: "mango".into(),
            },
        ];
        let line = |show_path, link, prefix| {
            copy_text(&entries, show_path, link, prefix)
                .lines()
                .nth(2)
                .unwrap()
                .to_string()
        };
        assert_eq!(line(false, LinkStyle::None, ListPrefix::None), "banana");
        assert_eq!(
            line(false, LinkStyle::Wikilink, ListPrefix::None),
            "[[banana]]"
        );
        assert_eq!(
            line(false, LinkStyle::Markdown, ListPrefix::None),
            "[banana](banana)"
        );
        assert_eq!(
            line(true, LinkStyle::None, ListPrefix::None),
            "notes/banana.md"
        );
        assert_eq!(
            line(true, LinkStyle::Wikilink, ListPrefix::None),
            "[[notes/banana.md]]"
        );
        assert_eq!(
            line(true, LinkStyle::Markdown, ListPrefix::None),
            "[banana](notes/banana.md)"
        );
        assert_eq!(line(false, LinkStyle::None, ListPrefix::Dash), "- banana");
        assert_eq!(
            line(false, LinkStyle::None, ListPrefix::Asterisk),
            "* banana"
        );
        assert_eq!(
            copy_text(&entries, true, LinkStyle::Markdown, ListPrefix::Numbered),
            "1. [apple](apple.md)\n2. [Apple Pie](Apple Pie.md)\n3. [banana](notes/banana.md)\n4. [mango](mango.md)",
            "the bytes the probe read off the clipboard"
        );
    }

    /// `run_search` as it was before it let go of the index: one pass over
    /// the cache, holding it and the texts, every input computed. Kept to
    /// check the new one against.
    fn reference_search(search: &Search, state: &VaultState) -> Vec<FileResult> {
        let cache = state.cache();
        let texts = state.texts();
        let times: HashMap<String, (u64, u64)> = state
            .vault()
            .files()
            .iter()
            .map(|f| (f.path.clone(), (f.mtime, f.ctime)))
            .collect();
        let excluded = state.excluded();
        let mut results: Vec<FileResult> = cache
            .files()
            .filter(|(path, _)| !excluded.is_excluded(path))
            .filter_map(|(path, meta)| {
                let text = texts.get(path)?;
                let (tags, blocks, sections, tasks) = inputs(meta, text);
                let file = SearchFile {
                    path,
                    content: text,
                    tags: &tags,
                    frontmatter: meta.frontmatter.as_ref(),
                    blocks: &blocks,
                    sections: &sections,
                    tasks: &tasks,
                };
                let hits = search.matches(&file)?;
                let name = path
                    .rsplit('/')
                    .next()
                    .unwrap_or(path)
                    .trim_end_matches(".md");
                let (mtime, ctime) = times.get(path).copied().unwrap_or((0, 0));
                Some(FileResult {
                    path: path.to_string(),
                    name: name.to_string(),
                    name_ranges: clamp(&hits.name, name.len()),
                    path_ranges: hits.path.clone(),
                    matches: match_lines(text, &hits.content),
                    hits: hits.content.clone(),
                    mtime,
                    ctime,
                    text: None,
                })
            })
            .collect();
        let root = state.vault().root().to_path_buf();
        let canvases: Vec<(String, u64, u64)> = state
            .vault()
            .files()
            .iter()
            .filter(|f| f.kind == FileKind::Canvas && !excluded.is_excluded(&f.path))
            .map(|f| (f.path.clone(), f.mtime, f.ctime))
            .collect();
        results.extend(canvases.iter().filter_map(|(path, mtime, ctime)| {
            let json = std::fs::read_to_string(root.join(path)).ok()?;
            canvas_result(search, path, &json, *mtime, *ctime)
        }));
        sort_results(&mut results, SortOrder::Alphabetical);
        results
    }

    fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    /// The search that takes its inputs out of the cache and lets go, or
    /// reads the texts alone, finds what the one pass under the locks
    /// found, on the corpus and demo vaults, for every kind of term.
    #[test]
    fn a_search_off_the_snapshot_finds_what_the_locked_one_found() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let queries = [
            "the",
            "basalt",
            "-the",
            "\"cinder cone\"",
            "/sc.ria/",
            "match-case:Basalt",
            "file:Basalt",
            "path:Rocks lava",
            "tag:#rock",
            "tag:/^ro/",
            "line:(lava basalt)",
            "block:(lava flow)",
            "section:(basalt)",
            "task:x",
            "task-todo:the",
            "task-done:the",
            "[aliases]",
            "[tags:rock]",
            "[status:done] OR tag:#meeting",
            "[aliases:null]",
            "the -[aliases]",
        ];
        for vault in [
            here.join("../scoria-markdown/tests/corpus/vault"),
            here.join("../../docs/scoria-demo"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            copy_tree(&vault, dir.path());
            let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            let mut found = 0;
            for q in queries {
                let search = Search::new(q).unwrap();
                let new = run_search(&search, &state, &Ticket::never()).unwrap();
                let old = reference_search(&search, &state);
                assert_eq!(
                    format!("{new:?}"),
                    format!("{old:?}"),
                    "{q} in {}",
                    vault.display()
                );
                found += new.len();
            }
            assert!(found > 100, "{}: {found} results", vault.display());
        }
    }
}
