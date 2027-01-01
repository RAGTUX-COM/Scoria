//! Vim key bindings over a [`TextBuffer`]: the modes, counts, motions,
//! operators, text objects, registers, search, repeat and macros that
//! `vimMode` in `app.json` turns on.
//!
//! [`Vim`] is a state machine fed one [`Key`] at a time. It owns nothing of
//! the view: the editor translates keystrokes, hands over its buffer, and
//! afterwards reads what happened from the [`Outcome`]. Insert mode is the
//! editor's own typing path untouched (auto-pairing, the suggestion popup,
//! table cells), so the only key Vim takes there is the one that leaves it.
//!
//! The normal-mode cursor sits *on* a character, never past the last one of
//! a line; a visual selection includes the character under the cursor. Both
//! are kept here and written to the buffer as an ordinary selection.
//!
//! Visual block mode (`Ctrl-V`) is the buffer's multiple cursors: one
//! selection a line, between the columns of the block's two corners. A
//! column is a character (a grapheme cluster), as codemirror-vim counts
//! them, not a display cell: a tab or a wide character is one column.

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use regex::RegexBuilder;

use unicode_segmentation::UnicodeSegmentation;

use crate::buffer::{next_grapheme_boundary, prev_grapheme_boundary};
use crate::buffer::{Cursors, Sel};
use crate::{EditKind, TextBuffer};

/// A keystroke, as far as Vim tells keys apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// Control and a letter or `[`, lower case.
    Ctrl(char),
    Esc,
    Enter,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Visual,
    VisualLine,
    /// `Ctrl-V`: a rectangle of text, one selection a line.
    VisualBlock,
}

/// The system clipboard, behind the `+` and `*` registers.
pub trait Host {
    fn clipboard(&mut self) -> Option<String>;
    fn set_clipboard(&mut self, text: &str);
}

/// A host with no clipboard, for tests and headless callers.
pub struct NoClipboard;

impl Host for NoClipboard {
    fn clipboard(&mut self) -> Option<String> {
        None
    }
    fn set_clipboard(&mut self, _: &str) {}
}

/// Something a key asks of the view rather than the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// `zz`: the cursor's row to the middle of the view.
    Center,
    /// `za`: fold or unfold at the cursor.
    ToggleFold,
    /// `zM`
    FoldAll,
    /// `zR`
    UnfoldAll,
}

/// What one key did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// False when the key is not Vim's and should go on to whatever else
    /// handles it (a typed character in insert mode, an unknown chord).
    pub handled: bool,
    /// The text changed.
    pub edited: bool,
    pub view: Option<View>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
    Lower,
    Upper,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    None,
    G,
    Z,
    Find {
        forward: bool,
        till: bool,
    },
    Replace,
    Register,
    Object {
        around: bool,
    },
    /// `m`: the mark's name comes next.
    SetMark,
    /// `'` (linewise) or `` ` ``: the mark to go to comes next.
    GoMark {
        linewise: bool,
    },
    /// `]` or `[`: `` ` `` or `'` comes next, for the next or previous mark.
    Bracket {
        forward: bool,
    },
    /// `q`: the register to record into comes next.
    Record,
    /// `@`: the register to play comes next.
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    Exclusive,
    Inclusive,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mot {
    Left,
    Right,
    Down,
    Up,
    WordFwd(bool),
    WordBack(bool),
    WordEnd(bool),
    WordEndBack(bool),
    LineStart,
    FirstNonBlank,
    LineEnd,
    /// `_`
    LineFirst,
    DocStart,
    DocEnd,
    Find {
        c: char,
        forward: bool,
        till: bool,
        repeat: bool,
    },
    Match,
    ParaFwd,
    ParaBack,
    Search {
        reverse: bool,
    },
    NextLine,
    PrevLine,
    Column,
    Scroll {
        down: bool,
        half: bool,
    },
    /// `` `a `` to the mark itself, `'a` to its line's first non-blank.
    Mark {
        name: char,
        linewise: bool,
    },
    /// `` ]` ``, `` [` ``, `]'` and `['`: the nearest lower-case mark after
    /// or before the cursor.
    MarkJump {
        forward: bool,
        linewise: bool,
    },
}

impl Mot {
    /// The motions codemirror-vim puts on the jump list.
    fn is_jump(self) -> bool {
        matches!(
            self,
            Mot::DocStart
                | Mot::DocEnd
                | Mot::ParaFwd
                | Mot::ParaBack
                | Mot::Match
                | Mot::Search { .. }
                | Mot::Mark { .. }
        )
    }
}

/// What an operator acts on. Charwise: `start..end`. Linewise: every line
/// from the one holding `start` to the one holding `end`.
#[derive(Debug, Clone, Copy)]
struct Target {
    start: usize,
    end: usize,
    linewise: bool,
}

/// How a register's text was taken, which is how `p` puts it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Char,
    Line,
    Block,
}

impl From<bool> for Shape {
    /// The linewise flag the charwise and linewise operators pass.
    fn from(linewise: bool) -> Shape {
        if linewise {
            Shape::Line
        } else {
            Shape::Char
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Register {
    text: String,
    linewise: bool,
    /// Yanked or deleted in visual block mode: the lines of a rectangle,
    /// which `p` puts back as one.
    blockwise: bool,
    /// A recorded macro's insert-mode text, one entry for each key of
    /// `text` that entered insert mode: the keys typed there are not in
    /// `text`, as in codemirror-vim (`insertModeChanges`).
    inserts: Vec<String>,
}

/// The extent of the visual selection a change was made over, which is
/// what `.` selects again from the cursor: codemirror-vim's `lastSel`, the
/// distances between its two ends with their direction dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Extent {
    mode: Mode,
    lines: usize,
    /// Characters between the ends' columns; `usize::MAX` for a block made
    /// ragged by `$`.
    cols: usize,
}

/// How `.` repeats a change made from visual mode, after codemirror-vim's
/// `repeatLastEdit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// An operator: the same extent is selected from the cursor and the
    /// operator runs over it.
    Operator,
    /// `r`, `J` and `p`: actions, which run again as normal mode's.
    Action,
    /// `I` and `A`: only the typed text comes back, at the cursor (on as
    /// many lines as the block had).
    Insert,
}

#[derive(Debug, Clone)]
struct Change {
    keys: Vec<Key>,
    inserted: String,
    visual: Option<Extent>,
    kind: Kind,
    /// `p`, `J` and `r` keep the count they were typed with: a count
    /// before `.` does not reach codemirror-vim's actions.
    fixed: bool,
    /// The count the last `3.` gave, which every later `.` uses too
    /// (codemirror-vim's `repeatOverride`).
    count: Option<usize>,
}

/// A register being played by `@`: its keys, and how far along they are.
#[derive(Debug)]
struct Frame {
    keys: Vec<Key>,
    inserts: Vec<String>,
    at: usize,
    insert: usize,
    /// Times still to play, this one included.
    times: usize,
}

/// The keys one `@` may feed, nested macros and counts included, before
/// the replay is cut off: a macro that calls itself and never fails.
const MACRO_KEYS: usize = 100_000;
/// Registers that may be mid-play at once.
const MACRO_DEPTH: usize = 200;
/// How long one `@` may go on. The keys are fed in one go, with the window
/// waiting, and a macro that grows the text as it runs (`qaP@aq`) gets
/// slower with every round: by the key budget alone it took minutes.
const MACRO_TIME: Duration = Duration::from_secs(3);

#[derive(Debug)]
struct Session {
    /// The undo depth when the command that entered insert mode began.
    depth: usize,
    /// Where typing started, to read back what was typed.
    start: usize,
    /// `3ix<Esc>` types `x` three times.
    repeat: usize,
    /// `o` (false) or `O` (true): a count opens that many lines.
    open: Option<bool>,
    /// The change this insert finishes, for `.`.
    change: Option<Change>,
}

/// A visual selection by line and column, which is how codemirror-vim
/// remembers the one an operator has just changed the text under.
#[derive(Debug, Clone, Copy)]
struct Snapshot {
    mode: Mode,
    anchor: (usize, usize),
    head: (usize, usize),
}

#[derive(Debug)]
struct Prompt {
    kind: char,
    text: String,
}

/// The Vim state of one editor.
#[derive(Debug)]
pub struct Vim {
    mode: Mode,
    count: Option<usize>,
    op: Option<Op>,
    op_count: Option<usize>,
    pending: Pending,
    register: Option<char>,
    register_fresh: bool,
    registers: HashMap<char, Register>,
    unnamed: Register,
    /// The column `j` and `k` aim for, in characters.
    goal: Option<usize>,
    vanchor: usize,
    vhead: usize,
    /// The selection last written to the buffer; a different one there
    /// means the mouse moved it.
    written: (usize, usize),
    /// The block's fixed corner's column, in characters. Its line is
    /// `vanchor`'s; the moving corner is `vhead`, with `goal` for the
    /// column a shorter line cannot hold and for `$`.
    banchor_col: usize,
    /// The goal is this block's own: `j` or `k` made it here, or the
    /// selection the block was made from brought it. Only then does a
    /// corner on a line too short for the goal rest past the line's end; a
    /// goal normal mode left only says where `j` and `k` go next.
    bgoal: bool,
    /// Every selection of the block last written to the buffer.
    written_block: Vec<(usize, usize)>,
    /// The visual selection as the last key left it: its mode and the line
    /// and column of both ends. Leaving visual mode files it for `gv`.
    snapshot: Option<Snapshot>,
    last_find: Option<(char, bool, bool)>,
    search: Option<(String, bool)>,
    /// Where `*` or `#` started, before it stepped to its word's start:
    /// the jump list records the jump from there.
    jump_from: Option<usize>,
    /// `:12` moves without a jump.
    no_jump: bool,
    prompt: Option<Prompt>,
    keys: Vec<Key>,
    depth: usize,
    /// The visual selection the command being typed began with.
    vext: Option<Extent>,
    kind: Kind,
    fixed: bool,
    /// The count `.` puts in place of the one its keys carry.
    count_override: Option<usize>,
    /// The command managed the goal column itself: a motion, which keeps
    /// it or drops it. Every other finished command drops it, as
    /// codemirror-vim's operators and actions clear `lastMotion`.
    keep_goal: bool,
    /// The cursor as the last key left it. Elsewhere now in normal mode,
    /// the mouse or another command moved it and the goal is stale.
    seen: Option<usize>,
    changed: bool,
    edited: bool,
    view: Option<View>,
    replaying: bool,
    last_change: Option<Change>,
    session: Option<Session>,
    /// The register `q` is recording into.
    recording: Option<char>,
    /// The register `@@` plays: the last one recorded or played.
    last_macro: Option<char>,
    frames: Vec<Frame>,
    /// Keys are coming from a register, not the keyboard.
    playing: bool,
    /// A command of the macro being played could not do what it was asked.
    failed: bool,
    /// The last `:` line run, which `@:` runs again.
    last_ex: Option<String>,
    /// How long one `@` may go on before it is cut off.
    pub macro_time: Duration,
    /// Lines a `Ctrl-F` moves; the view sets it.
    pub page_lines: usize,
    /// `useTab` and `tabSize`, for `>` and `<`.
    pub use_tab: bool,
    pub tab_size: u8,
}

impl Default for Vim {
    fn default() -> Vim {
        Vim::new()
    }
}

// ----- text helpers ------------------------------------------------------------

fn ch(text: &str, i: usize) -> Option<char> {
    text.get(i..)?.chars().next()
}

/// One character on, a character being a grapheme cluster: `w`, `e`, `b`
/// and `f` must not stop between a letter and its accent (which `cls`
/// would call punctuation) or inside an emoji.
fn next(text: &str, i: usize) -> usize {
    next_grapheme_boundary(text, i)
}

fn prev(text: &str, i: usize) -> usize {
    prev_grapheme_boundary(text, i)
}

/// 0 blank, 1 word, 2 punctuation; a WORD (`big`) is anything not blank.
fn cls(text: &str, i: usize, big: bool) -> u8 {
    match ch(text, i) {
        None => 0,
        Some(c) if c.is_whitespace() => 0,
        Some(c) if big || c.is_alphanumeric() || c == '_' => 1,
        Some(_) => 2,
    }
}

/// An empty line counts as a word to `w` and `b`.
fn empty_line(text: &str, i: usize) -> bool {
    let b = text.as_bytes();
    b.get(i) == Some(&b'\n') && (i == 0 || b[i - 1] == b'\n')
}

fn word_fwd(text: &str, pos: usize, big: bool) -> usize {
    let len = text.len();
    let mut i = pos;
    if i >= len {
        return len;
    }
    let c0 = cls(text, i, big);
    if c0 != 0 {
        while i < len && cls(text, i, big) == c0 {
            i = next(text, i);
        }
    }
    while i < len && cls(text, i, big) == 0 {
        if i != pos && empty_line(text, i) {
            break;
        }
        i = next(text, i);
    }
    i
}

fn word_back(text: &str, pos: usize, big: bool) -> usize {
    if pos == 0 {
        return 0;
    }
    let mut i = prev(text, pos);
    while i > 0 && cls(text, i, big) == 0 && !empty_line(text, i) {
        i = prev(text, i);
    }
    let c = cls(text, i, big);
    if c == 0 {
        return i;
    }
    while i > 0 && cls(text, prev(text, i), big) == c {
        i = prev(text, i);
    }
    i
}

fn word_end(text: &str, pos: usize, big: bool) -> usize {
    let len = text.len();
    if pos >= len {
        return pos;
    }
    let mut i = next(text, pos);
    while i < len && cls(text, i, big) == 0 {
        i = next(text, i);
    }
    if i >= len {
        return prev(text, len).max(pos);
    }
    let c = cls(text, i, big);
    while next(text, i) < len && cls(text, next(text, i), big) == c {
        i = next(text, i);
    }
    i
}

fn word_end_back(text: &str, pos: usize, big: bool) -> usize {
    let mut i = pos.min(text.len());
    let c0 = cls(text, i, big);
    if c0 != 0 {
        while i > 0 && cls(text, i, big) == c0 {
            i = prev(text, i);
        }
        if cls(text, i, big) == c0 {
            return 0;
        }
    } else if i > 0 {
        i = prev(text, i);
    }
    while i > 0 && cls(text, i, big) == 0 && !empty_line(text, i) {
        i = prev(text, i);
    }
    i
}

/// Where `cw` stops: the end of the word under the cursor, not the start
/// of the next one.
fn change_word_end(text: &str, from: usize, big: bool, count: usize) -> usize {
    let len = text.len();
    let mut i = from;
    for k in 0..count {
        if k > 0 {
            while i < len && cls(text, i, big) == 0 {
                i = next(text, i);
            }
        }
        let c = cls(text, i, big);
        if c == 0 {
            break;
        }
        while i < len && cls(text, i, big) == c {
            i = next(text, i);
        }
    }
    i
}

fn line_of(buf: &TextBuffer, pos: usize) -> usize {
    buf.cursor_at(pos.min(buf.len())).line
}

fn first_nonblank(buf: &TextBuffer, line: usize) -> usize {
    let t = buf.line_text(line);
    buf.line_range(line).start + (t.len() - t.trim_start().len())
}

fn last_char(buf: &TextBuffer, line: usize) -> usize {
    let r = buf.line_range(line);
    if r.is_empty() {
        r.start
    } else {
        buf.prev_grapheme_boundary(r.end).max(r.start)
    }
}

/// The nearest place a normal-mode cursor can be.
fn clamp(buf: &TextBuffer, pos: usize) -> usize {
    let pos = buf.clamp_offset(pos.min(buf.len()));
    pos.min(last_char(buf, line_of(buf, pos)))
}

/// The goal column `j` and `k` keep, counted in grapheme clusters, so a
/// line of accents or emoji above does not land the caret inside one below.
fn col_of(buf: &TextBuffer, pos: usize) -> usize {
    let start = buf.line_range(line_of(buf, pos)).start;
    buf.text()[start..pos].graphemes(true).count()
}

/// How many characters a line has.
fn line_cols(buf: &TextBuffer, line: usize) -> usize {
    buf.line_text(line).graphemes(true).count()
}

fn at_col(buf: &TextBuffer, line: usize, col: usize) -> usize {
    let r = buf.line_range(line);
    match buf.line_text(line).grapheme_indices(true).nth(col) {
        Some((i, _)) if col != usize::MAX => r.start + i,
        _ => r.end,
    }
}

/// The end of an inclusive range whose last character starts at `last`:
/// one character on, but never over the line's newline.
fn inclusive_end(buf: &TextBuffer, last: usize) -> usize {
    let end = buf.line_range(line_of(buf, last)).end;
    if last >= end {
        end
    } else {
        buf.next_grapheme_boundary(last)
    }
}

fn find_pattern(text: &str, pattern: &str, from: usize, forward: bool) -> Option<usize> {
    let build = |p: &str| {
        RegexBuilder::new(p)
            .case_insensitive(!pattern.chars().any(char::is_uppercase))
            .multi_line(true)
            .build()
    };
    let re = build(pattern)
        .or_else(|_| build(&regex::escape(pattern)))
        .ok()?;
    if forward {
        let start = next(text, from.min(text.len()));
        let hit = if start <= text.len() {
            re.find_at(text, start)
        } else {
            None
        };
        hit.or_else(|| re.find(text)).map(|m| m.start())
    } else {
        let mut before = None;
        let mut last = None;
        for m in re.find_iter(text) {
            if m.start() < from {
                before = Some(m.start());
            }
            last = Some(m.start());
        }
        before.or(last)
    }
}

fn toggle_case(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_uppercase() {
                c.to_lowercase().collect::<Vec<_>>()
            } else {
                c.to_uppercase().collect::<Vec<_>>()
            }
        })
        .collect()
}

impl Vim {
    pub fn new() -> Vim {
        Vim {
            mode: Mode::Normal,
            count: None,
            op: None,
            op_count: None,
            pending: Pending::None,
            register: None,
            register_fresh: false,
            registers: HashMap::new(),
            unnamed: Register::default(),
            goal: None,
            vanchor: 0,
            vhead: 0,
            written: (0, 0),
            banchor_col: 0,
            bgoal: false,
            written_block: Vec::new(),
            snapshot: None,
            last_find: None,
            search: None,
            jump_from: None,
            no_jump: false,
            prompt: None,
            keys: Vec::new(),
            depth: 0,
            vext: None,
            kind: Kind::Operator,
            fixed: false,
            count_override: None,
            keep_goal: false,
            seen: None,
            changed: false,
            edited: false,
            view: None,
            replaying: false,
            last_change: None,
            session: None,
            recording: None,
            last_macro: None,
            frames: Vec::new(),
            playing: false,
            failed: false,
            last_ex: None,
            macro_time: MACRO_TIME,
            page_lines: 20,
            use_tab: true,
            tab_size: 4,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Back to normal mode with nothing pending, as for a newly opened
    /// file. Registers, the last search and the last change are kept.
    pub fn reset(&mut self) {
        self.clear();
        self.mode = Mode::Normal;
        if self.session.take().is_some() {
            // The insert a recorded key began has no Escape to end it.
            self.log_insert("");
        }
        self.snapshot = None;
        self.keys.clear();
        self.changed = false;
        self.goal = None;
        self.seen = None;
        self.frames.clear();
    }

    /// The register `q` is recording into, which codemirror-vim shows as
    /// `recording @a` along the bottom. A recording goes on over `reset`:
    /// it ends with `q` and nothing else.
    pub fn recording(&self) -> Option<char> {
        self.recording
    }

    /// The `/`, `?` or `:` line being typed, with its leading character.
    pub fn prompt(&self) -> Option<String> {
        self.prompt
            .as_ref()
            .map(|p| format!("{}{}", p.kind, p.text))
    }

    /// Where the block cursor is drawn; none in insert mode, which keeps
    /// the editor's bar.
    pub fn block_cursor(&self, buf: &TextBuffer) -> Option<usize> {
        match self.mode {
            Mode::Insert => None,
            Mode::Normal => Some(clamp(buf, buf.head)),
            Mode::Visual | Mode::VisualLine => {
                if (buf.anchor, buf.head) == self.written {
                    Some(clamp(buf, self.vhead))
                } else {
                    Some(clamp(buf, buf.head))
                }
            }
            Mode::VisualBlock => {
                if buf.cursors().positions() == self.written_block {
                    Some(clamp(buf, self.vhead))
                } else {
                    Some(clamp(buf, buf.head))
                }
            }
        }
    }

    /// Feeds one key.
    pub fn key(&mut self, buf: &mut TextBuffer, key: Key, host: &mut dyn Host) -> Outcome {
        self.edited = false;
        self.view = None;
        self.failed = false;
        let handled = if self.mode == Mode::Insert {
            match key {
                Key::Esc | Key::Ctrl('[') => {
                    self.leave_insert(buf);
                    true
                }
                _ => false,
            }
        } else {
            let handled = self.feed(buf, key, host);
            self.drain(buf, host);
            handled
        };
        Outcome {
            handled,
            edited: self.edited,
            view: self.view.take(),
        }
    }

    fn feed(&mut self, buf: &mut TextBuffer, key: Key, host: &mut dyn Host) -> bool {
        self.sync_from_buffer(buf);
        if self.recording.is_some() && !self.replaying {
            // `q` as a command ends the recording; as the character `f`,
            // `r` or a search is waiting for it is recorded like any other.
            if key == Key::Char('q') && self.prompt.is_none() && self.pending == Pending::None {
                self.recording = None;
                self.clear();
                self.keys.clear();
                self.changed = false;
                self.goal = None;
                return true;
            }
            if !self.playing {
                let text = key_text(key, self.prompt.is_some());
                self.log_key(&text);
            }
        }
        if self.keys.is_empty() {
            self.depth = buf.undo_depth();
            self.vext = self.visual().then(|| self.extent(buf));
            self.kind = Kind::Operator;
            self.fixed = false;
        }
        self.keys.push(key);
        self.register_fresh = false;
        let handled = self.command(buf, key, host);
        self.finish(buf);
        self.seen = Some(buf.head);
        handled
    }

    /// Takes in what the mouse or another command did to the selection
    /// since the last key.
    fn sync_from_buffer(&mut self, buf: &mut TextBuffer) {
        if self.mode == Mode::VisualBlock {
            if buf.cursors().positions() == self.written_block {
                return;
            }
            // The block is no longer what was written: what is there now
            // is the mouse's, and an ordinary selection or none.
            self.mode = Mode::Visual;
            self.written = (usize::MAX, usize::MAX);
        }
        if !buf.extra.is_empty() {
            buf.collapse_cursors();
        }
        let sel = buf.selection();
        match self.mode {
            Mode::Normal => {
                if self.seen != Some(buf.head) {
                    self.goal = None;
                }
                if sel.is_empty() {
                    let p = clamp(buf, buf.head);
                    if p != buf.head {
                        buf.set_cursor(p, None);
                    }
                } else {
                    self.adopt_selection(buf);
                }
            }
            Mode::Visual | Mode::VisualLine => {
                if (buf.anchor, buf.head) == self.written {
                } else if sel.is_empty() {
                    self.mode = Mode::Normal;
                    self.goal = None;
                    let p = clamp(buf, buf.head);
                    buf.set_cursor(p, None);
                } else {
                    self.adopt_selection(buf);
                }
            }
            Mode::Insert | Mode::VisualBlock => {}
        }
    }

    /// A selection made outside Vim becomes a visual one.
    fn adopt_selection(&mut self, buf: &mut TextBuffer) {
        let sel = buf.selection();
        let last = buf.prev_grapheme_boundary(sel.end).max(sel.start);
        if buf.head < buf.anchor {
            self.vanchor = last;
            self.vhead = sel.start;
        } else {
            self.vanchor = sel.start;
            self.vhead = last;
        }
        self.mode = Mode::Visual;
        self.goal = None;
        self.written = (buf.anchor, buf.head);
        self.set_visual_marks(buf);
    }

    /// Every change to a visual selection, the mouse's included, sets `<`
    /// and `>` to its ends, as codemirror-vim's motions do.
    fn set_visual_marks(&self, buf: &mut TextBuffer) {
        let (a, b) = (self.vanchor.min(self.vhead), self.vanchor.max(self.vhead));
        buf.marks.set('<', a);
        buf.marks.set('>', b);
    }

    fn finish(&mut self, buf: &mut TextBuffer) {
        if self.visual() {
            self.write_visual(buf);
            self.set_visual_marks(buf);
            self.snapshot = Some(self.snap(buf));
        } else if let Some(left) = self.snapshot.take() {
            // Visual mode is over: the selection it had is `gv`'s, by line
            // and column in the text as the key left it.
            Self::file_selection(buf, left);
        }
        let idle = self.op.is_none()
            && self.pending == Pending::None
            && self.count.is_none()
            && self.op_count.is_none()
            && self.prompt.is_none()
            && !self.register_fresh;
        if !idle {
            return;
        }
        self.register = None;
        if !std::mem::take(&mut self.keep_goal) {
            self.goal = None;
        }
        let keys = std::mem::take(&mut self.keys);
        let record = std::mem::take(&mut self.changed) && !self.replaying;
        let change = record.then(|| Change {
            keys,
            inserted: String::new(),
            visual: self.vext,
            kind: self.kind,
            fixed: self.fixed,
            count: None,
        });
        if self.mode == Mode::Insert {
            if let (Some(change), Some(session)) = (change, self.session.as_mut()) {
                session.change = Some(change);
            }
        } else {
            if buf.undo_depth() > self.depth {
                buf.merge_undo_from(self.depth);
                // A redo comes back to where the command left the cursor.
                buf.redo_to_cursor();
            }
            if change.is_some() {
                self.last_change = change;
            }
        }
    }

    /// The visual selection's extent, for `.`.
    fn extent(&self, buf: &TextBuffer) -> Extent {
        let (al, hl) = (line_of(buf, self.vanchor), line_of(buf, self.vhead));
        let cols = if self.mode == Mode::VisualBlock {
            match self.block_head_col(buf) {
                usize::MAX => usize::MAX,
                hc => hc.abs_diff(self.banchor_col),
            }
        } else {
            col_of(buf, self.vanchor).abs_diff(col_of(buf, self.vhead))
        };
        Extent {
            mode: self.mode,
            lines: al.abs_diff(hl),
            cols,
        }
    }

    /// Selects `ext` again with the cursor as its start, the way
    /// codemirror-vim replays a visual operator: a line-wise selection and
    /// a block keep their height (and the block its width), a selection
    /// within one line its length, and one over several lines ends in the
    /// cursor's column of its last line.
    fn select_extent(&mut self, buf: &mut TextBuffer, ext: Extent) {
        let pos = buf.head;
        let (line, col) = (line_of(buf, pos), col_of(buf, pos));
        let last = (line + ext.lines).min(buf.line_count() - 1);
        self.mode = ext.mode;
        self.goal = None;
        self.bgoal = false;
        if ext.mode == Mode::VisualBlock {
            // The cursor is the moving corner, so the far corner's column
            // is free of the length of its line.
            self.vhead = pos;
            self.vanchor = clamp(buf, buf.line_range(last).start);
            if ext.cols == usize::MAX {
                self.banchor_col = col;
                self.goal = Some(usize::MAX);
                self.bgoal = true;
            } else {
                self.banchor_col = col + ext.cols;
            }
        } else {
            self.vanchor = pos;
            let to = if ext.mode == Mode::Visual && ext.lines == 0 {
                col + ext.cols
            } else {
                col
            };
            self.vhead = clamp(buf, at_col(buf, last, to));
        }
        self.write_visual(buf);
        self.snapshot = Some(self.snap(buf));
    }

    fn snap(&self, buf: &TextBuffer) -> Snapshot {
        let spot = |at: usize| (line_of(buf, at), col_of(buf, at));
        let mut anchor = spot(self.vanchor);
        if self.mode == Mode::VisualBlock {
            anchor.1 = self.banchor_col;
        }
        Snapshot {
            mode: self.mode,
            anchor,
            head: spot(self.vhead),
        }
    }

    fn file_selection(buf: &mut TextBuffer, s: Snapshot) {
        let at = |(line, col): (usize, usize)| {
            let line = line.min(buf.line_count() - 1);
            clamp(buf, at_col(buf, line, col))
        };
        let kind = match s.mode {
            Mode::VisualLine => 1,
            Mode::VisualBlock => 2,
            _ => 0,
        };
        let (anchor, head) = (at(s.anchor), at(s.head));
        buf.marks.set_last_selection(anchor, head, kind);
    }

    /// `gv`: the visual selection last left, in its mode. In visual mode
    /// the current one takes its place, so a second `gv` comes back.
    fn reselect(&mut self, buf: &mut TextBuffer) {
        self.take_count();
        let Some((anchor, head, kind)) = buf.marks.last_selection() else {
            return;
        };
        if self.visual() {
            let now = self.snap(buf);
            Self::file_selection(buf, now);
        }
        self.mode = match kind {
            1 => Mode::VisualLine,
            2 => Mode::VisualBlock,
            _ => Mode::Visual,
        };
        self.vanchor = clamp(buf, anchor);
        self.vhead = clamp(buf, head);
        self.banchor_col = col_of(buf, self.vanchor);
        self.goal = None;
    }

    // ----- the block -----------------------------------------------------------

    /// The moving corner's column. A line too short for the column `j` and
    /// `k` are keeping holds the corner at its end, one past the last
    /// character, as codemirror-vim's visual mode does; after `$` the
    /// column is every line's end (`usize::MAX`).
    fn block_head_col(&self, buf: &TextBuffer) -> usize {
        let len = line_cols(buf, line_of(buf, self.vhead));
        match self.goal {
            Some(usize::MAX) => usize::MAX,
            Some(goal) if goal >= len && self.bgoal => len,
            _ => col_of(buf, self.vhead),
        }
    }

    /// The block's first and last line and its first and last column, all
    /// inclusive.
    fn block(&self, buf: &TextBuffer) -> (usize, usize, usize, usize) {
        let (a, h) = (line_of(buf, self.vanchor), line_of(buf, self.vhead));
        let (ac, hc) = (self.banchor_col, self.block_head_col(buf));
        (a.min(h), a.max(h), ac.min(hc), ac.max(hc))
    }

    /// What the block covers of each of its lines, top to bottom: empty at
    /// the end of a line that stops short of the block. `to_eol` is `D`,
    /// `C` and `Y`, which run from the block's left edge to each line's end.
    fn block_ranges(&self, buf: &TextBuffer, to_eol: bool) -> Vec<Range<usize>> {
        let (top, bottom, left, right) = self.block(buf);
        (top..=bottom)
            .map(|line| {
                let end = if to_eol {
                    usize::MAX
                } else {
                    right.saturating_add(1)
                };
                at_col(buf, line, left)..at_col(buf, line, end)
            })
            .collect()
    }

    /// `Ctrl-V`: into block mode, from another visual mode with the
    /// selection's two ends as corners, or out of it.
    fn toggle_block(&mut self, buf: &mut TextBuffer) {
        self.take_count();
        match self.mode {
            Mode::VisualBlock => self.exit_visual(buf),
            Mode::Visual | Mode::VisualLine => {
                self.mode = Mode::VisualBlock;
                self.banchor_col = col_of(buf, self.vanchor);
                self.bgoal = true;
                self.settle_goal(buf);
                self.keep_goal = true;
            }
            _ => {
                let pos = buf.head;
                self.vanchor = pos;
                self.vhead = pos;
                self.banchor_col = col_of(buf, pos);
                self.mode = Mode::VisualBlock;
                self.bgoal = false;
                self.settle_goal(buf);
                self.keep_goal = true;
            }
        }
    }

    /// Drops a goal that is not the new block's moving corner's: one an
    /// edit, a click or another note left behind (`$`, `dd`, `Ctrl-V` made
    /// the whole next line the block). A goal that is still good has either
    /// put the corner on its own column, where dropping it changes nothing,
    /// or left it on the last character of its line, and only there is it
    /// kept.
    fn settle_goal(&mut self, buf: &TextBuffer) {
        if self.vhead != last_char(buf, line_of(buf, self.vhead)) {
            self.goal = None;
        }
    }

    /// The length of the moving corner's line when the corner rests one
    /// past its last character, held there by a `j`/`k` column the line is
    /// too short for (not by `$`).
    fn block_head_past_end(&self, buf: &TextBuffer) -> Option<usize> {
        let len = line_cols(buf, line_of(buf, self.vhead));
        match self.goal {
            Some(goal) if self.bgoal && goal != usize::MAX && goal >= len && len > 0 => Some(len),
            _ => None,
        }
    }

    /// `o` in a block: the corners change places. `O` (`same_line`) moves
    /// the moving corner along its line to the other side.
    fn swap_corners(&mut self, buf: &mut TextBuffer, same_line: bool) {
        let (al, hl) = (line_of(buf, self.vanchor), line_of(buf, self.vhead));
        let (ac, hc) = (self.banchor_col, self.block_head_col(buf));
        self.goal = None;
        if same_line {
            self.banchor_col = hc.min(line_cols(buf, al));
            self.vanchor = clamp(buf, at_col(buf, al, self.banchor_col));
            self.vhead = clamp(buf, at_col(buf, hl, ac));
        } else {
            self.banchor_col = hc.min(line_cols(buf, hl));
            self.vanchor = clamp(buf, at_col(buf, hl, self.banchor_col));
            self.vhead = clamp(buf, at_col(buf, al, ac));
        }
    }

    fn write_visual(&mut self, buf: &mut TextBuffer) {
        self.vanchor = clamp(buf, self.vanchor);
        self.vhead = clamp(buf, self.vhead);
        if self.mode == Mode::VisualBlock {
            let (top, ..) = self.block(buf);
            // codemirror-vim's ranges: the anchor at the fixed corner's
            // side, which is the right one when the corners share a column.
            let reversed = self.block_head_col(buf) <= self.banchor_col;
            let sels = self
                .block_ranges(buf, false)
                .into_iter()
                .map(|r| Sel {
                    anchor: if reversed { r.end } else { r.start },
                    head: if reversed { r.start } else { r.end },
                    goal: None,
                })
                .collect();
            let primary = line_of(buf, self.vhead) - top;
            buf.set_cursors(Cursors { sels, primary });
            buf.goal = None;
            buf.marked = None;
            self.written = (buf.anchor, buf.head);
            self.written_block = buf.cursors().positions();
            return;
        }
        let (a, b) = (self.vanchor.min(self.vhead), self.vanchor.max(self.vhead));
        let (start, end) = if self.mode == Mode::VisualLine {
            let last = line_of(buf, b);
            let end = match buf.line_starts().get(last + 1) {
                Some(&next) => next,
                None => buf.len(),
            };
            (buf.line_range(line_of(buf, a)).start, end)
        } else {
            (a, buf.next_grapheme_boundary(b))
        };
        if self.vhead >= self.vanchor {
            buf.set_cursor(end, Some(start));
        } else {
            buf.set_cursor(start, Some(end));
        }
        self.written = (buf.anchor, buf.head);
    }

    /// A command that could not be done: nothing is left pending, and a
    /// macro being played stops there.
    fn fail(&mut self) {
        self.failed = true;
        self.clear();
    }

    fn clear(&mut self) {
        self.count = None;
        self.op = None;
        self.op_count = None;
        self.pending = Pending::None;
        self.register = None;
        self.register_fresh = false;
        self.prompt = None;
    }

    fn pos(&self, buf: &TextBuffer) -> usize {
        if self.visual() {
            self.vhead
        } else {
            buf.head
        }
    }

    fn visual(&self) -> bool {
        matches!(
            self.mode,
            Mode::Visual | Mode::VisualLine | Mode::VisualBlock
        )
    }

    fn take_count(&mut self) -> (usize, bool) {
        let a = self.op_count.take();
        let b = self.count.take();
        if let Some(n) = self.count_override.take() {
            return (n, true);
        }
        (
            (a.unwrap_or(1).saturating_mul(b.unwrap_or(1))).min(100_000),
            a.is_some() || b.is_some(),
        )
    }

    fn move_to(&mut self, buf: &mut TextBuffer, to: usize) {
        let p = clamp(buf, to);
        if self.visual() {
            self.vhead = p;
        } else {
            buf.set_cursor(p, None);
        }
    }

    fn exit_visual(&mut self, buf: &mut TextBuffer) {
        if self.visual() {
            self.mode = Mode::Normal;
            let p = clamp(buf, self.vhead);
            buf.set_cursor(p, None);
        }
    }

    fn edit(&mut self, buf: &mut TextBuffer, range: Range<usize>, insert: &str) {
        if range.is_empty() && insert.is_empty() {
            return;
        }
        buf.edit(range, insert, EditKind::Other);
        self.edited = true;
        self.changed = true;
    }

    /// Several replacements, in the text as it stands, as one change.
    fn edit_lines(&mut self, buf: &mut TextBuffer, edits: Vec<(Range<usize>, String)>) {
        let edits: Vec<_> = edits
            .into_iter()
            .filter(|(r, new)| buf.text()[r.clone()] != *new)
            .collect();
        // The caller places the cursor.
        if buf.edit_many(edits, 0, None) {
            self.edited = true;
            self.changed = true;
        }
    }

    // ----- dispatch ------------------------------------------------------------

    fn command(&mut self, buf: &mut TextBuffer, key: Key, host: &mut dyn Host) -> bool {
        if self.prompt.is_some() {
            self.prompt_key(buf, key, host);
            return true;
        }
        if matches!(key, Key::Esc | Key::Ctrl('[')) {
            self.clear();
            self.exit_visual(buf);
            self.keep_goal = true;
            return true;
        }
        match std::mem::replace(&mut self.pending, Pending::None) {
            Pending::None => {}
            Pending::Replace => {
                match key {
                    Key::Char(c) => self.replace(buf, c),
                    _ => self.clear(),
                }
                return true;
            }
            Pending::Register => {
                match key {
                    Key::Char(c) => {
                        self.register = Some(c);
                        self.register_fresh = true;
                    }
                    _ => self.clear(),
                }
                return true;
            }
            Pending::Find { forward, till } => {
                match key {
                    Key::Char(c) => {
                        self.last_find = Some((c, forward, till));
                        let m = Mot::Find {
                            c,
                            forward,
                            till,
                            repeat: false,
                        };
                        self.run_motion(buf, m, host);
                    }
                    _ => self.clear(),
                }
                return true;
            }
            Pending::Object { around } => {
                let target = match key {
                    Key::Char(c) => self.object(buf, c, around),
                    _ => None,
                };
                match target {
                    Some(t) => self.run_object(buf, t, host),
                    None => self.fail(),
                }
                return true;
            }
            Pending::Record => {
                self.clear();
                // codemirror-vim empties the register whatever the case of
                // its name: `qA` does not append.
                if let Key::Char(c) = key {
                    if c.is_ascii_alphanumeric() {
                        let name = c.to_ascii_lowercase();
                        self.registers.insert(name, Register::default());
                        self.recording = Some(name);
                        self.last_macro = Some(name);
                    }
                }
                return true;
            }
            Pending::Play => {
                match key {
                    Key::Char(c) => self.play(buf, c, host),
                    _ => self.clear(),
                }
                return true;
            }
            Pending::G => {
                self.g_key(buf, key, host);
                return true;
            }
            Pending::SetMark => {
                self.take_count();
                if let Key::Char(c) = key {
                    let at = self.pos(buf);
                    buf.marks.set(c, at);
                }
                self.clear();
                return true;
            }
            Pending::GoMark { linewise } => {
                match key {
                    Key::Char(name) => self.run_motion(buf, Mot::Mark { name, linewise }, host),
                    _ => self.clear(),
                }
                return true;
            }
            Pending::Bracket { forward } => {
                match key {
                    Key::Char(c @ ('`' | '\'')) => {
                        let m = Mot::MarkJump {
                            forward,
                            linewise: c == '\'',
                        };
                        self.run_motion(buf, m, host);
                    }
                    _ => self.clear(),
                }
                return true;
            }
            Pending::Z => {
                self.view = match key {
                    Key::Char('z') | Key::Char('.') => Some(View::Center),
                    Key::Char('a') | Key::Char('o') | Key::Char('c') => Some(View::ToggleFold),
                    Key::Char('M') => Some(View::FoldAll),
                    Key::Char('R') => Some(View::UnfoldAll),
                    _ => None,
                };
                self.clear();
                return true;
            }
        }
        if let Key::Char(d) = key {
            if d.is_ascii_digit() && (d != '0' || self.count.is_some()) {
                let n = self.count.unwrap_or(0);
                self.count = Some((n.saturating_mul(10) + d as usize - '0' as usize).min(100_000));
                return true;
            }
        }
        if let Some(m) = self.motion_for(key) {
            if matches!(m, Mot::Scroll { .. }) && self.op.is_some() {
                self.clear();
            } else {
                self.run_motion(buf, m, host);
            }
            return true;
        }
        let c = match key {
            Key::Char(c) => c,
            Key::Delete => 'x',
            Key::Ctrl('r') => {
                self.clear();
                self.undo(buf, true);
                return true;
            }
            Key::Ctrl(c @ ('o' | 'i')) => {
                if self.op.is_some() {
                    self.clear();
                } else {
                    self.walk_jumps(buf, c == 'i');
                }
                return true;
            }
            // `Ctrl-Q` is codemirror-vim's other key for it. It only gets
            // here on macOS: elsewhere it is the app's Quit.
            Key::Ctrl('v' | 'q') => {
                if self.op.is_some() {
                    self.clear();
                } else {
                    self.toggle_block(buf);
                }
                return true;
            }
            Key::Ctrl(_) => {
                return false;
            }
            _ => {
                self.clear();
                return true;
            }
        };
        self.char_command(buf, c, host);
        true
    }

    fn motion_for(&self, key: Key) -> Option<Mot> {
        let find = |reverse: bool| {
            self.last_find.map(|(c, forward, till)| Mot::Find {
                c,
                forward: forward != reverse,
                till,
                repeat: true,
            })
        };
        Some(match key {
            Key::Char('h') | Key::Left | Key::Backspace => Mot::Left,
            Key::Char('l') | Key::Right | Key::Char(' ') => Mot::Right,
            Key::Char('j') | Key::Down => Mot::Down,
            Key::Char('k') | Key::Up => Mot::Up,
            Key::Char('w') => Mot::WordFwd(false),
            Key::Char('W') => Mot::WordFwd(true),
            Key::Char('b') => Mot::WordBack(false),
            Key::Char('B') => Mot::WordBack(true),
            Key::Char('e') => Mot::WordEnd(false),
            Key::Char('E') => Mot::WordEnd(true),
            Key::Char('0') | Key::Home => Mot::LineStart,
            Key::Char('^') => Mot::FirstNonBlank,
            Key::Char('$') | Key::End => Mot::LineEnd,
            Key::Char('_') => Mot::LineFirst,
            Key::Char('G') => Mot::DocEnd,
            Key::Char(';') => find(false)?,
            Key::Char(',') => find(true)?,
            Key::Char('%') => Mot::Match,
            Key::Char('}') => Mot::ParaFwd,
            Key::Char('{') => Mot::ParaBack,
            Key::Char('n') => Mot::Search { reverse: false },
            Key::Char('N') => Mot::Search { reverse: true },
            Key::Char('+') | Key::Enter => Mot::NextLine,
            Key::Char('-') => Mot::PrevLine,
            Key::Char('|') => Mot::Column,
            Key::Ctrl('d') => Mot::Scroll {
                down: true,
                half: true,
            },
            Key::Ctrl('u') => Mot::Scroll {
                down: false,
                half: true,
            },
            Key::Ctrl('f') => Mot::Scroll {
                down: true,
                half: false,
            },
            Key::Ctrl('b') => Mot::Scroll {
                down: false,
                half: false,
            },
            _ => return None,
        })
    }

    fn char_command(&mut self, buf: &mut TextBuffer, c: char, host: &mut dyn Host) {
        // Operators, alone, doubled, or over a visual selection.
        let op = match c {
            'd' => Some(Op::Delete),
            'c' => Some(Op::Change),
            'y' => Some(Op::Yank),
            '>' => Some(Op::Indent),
            '<' => Some(Op::Outdent),
            _ => None,
        };
        let doubled = match (self.op, c) {
            (Some(Op::Lower), 'u') | (Some(Op::Upper), 'U') | (Some(Op::Toggle), '~') => self.op,
            (Some(a), _) if Some(a) == op => self.op,
            _ => None,
        };
        if let Some(op) = doubled {
            self.op = None;
            self.lines_op(buf, op, host);
            return;
        }
        if self.op.is_some() {
            match c {
                'i' | 'a' => self.pending = Pending::Object { around: c == 'a' },
                'f' | 'F' | 't' | 'T' => self.pending = find_pending(c),
                'g' => self.pending = Pending::G,
                '/' | '?' => self.open_prompt(c),
                '*' | '#' => self.word_search(buf, c == '*', host),
                '\'' | '`' => self.pending = mark_pending(c),
                '[' | ']' => self.pending = Pending::Bracket { forward: c == ']' },
                _ => self.clear(),
            }
            return;
        }
        if let Some(op) = op {
            if self.visual() {
                self.visual_op(buf, op, false, host);
            } else {
                self.op = Some(op);
                self.op_count = self.count.take();
            }
            return;
        }
        match c {
            'f' | 'F' | 't' | 'T' => self.pending = find_pending(c),
            'g' => self.pending = Pending::G,
            'z' => self.pending = Pending::Z,
            '"' => self.pending = Pending::Register,
            'm' => self.pending = Pending::SetMark,
            '\'' | '`' => self.pending = mark_pending(c),
            '[' | ']' => self.pending = Pending::Bracket { forward: c == ']' },
            '/' | '?' | ':' => self.open_prompt(c),
            '*' | '#' => self.word_search(buf, c == '*', host),
            'q' => self.pending = Pending::Record,
            '@' => self.pending = Pending::Play,
            _ if self.visual() => self.visual_command(buf, c, host),
            _ => self.normal_command(buf, c, host),
        }
    }

    fn normal_command(&mut self, buf: &mut TextBuffer, c: char, host: &mut dyn Host) {
        let pos = buf.head;
        let line = line_of(buf, pos);
        let range = buf.line_range(line);
        match c {
            'x' => {
                self.op = Some(Op::Delete);
                self.run_motion(buf, Mot::Right, host);
            }
            'X' => {
                self.op = Some(Op::Delete);
                self.run_motion(buf, Mot::Left, host);
            }
            's' => {
                self.op = Some(Op::Change);
                self.run_motion(buf, Mot::Right, host);
                if self.mode != Mode::Insert {
                    // An empty line has nothing to take, and still opens.
                    self.enter_insert(buf, pos, 1);
                }
            }
            'D' | 'C' => {
                self.take_count();
                let op = if c == 'D' { Op::Delete } else { Op::Change };
                let target = Target {
                    start: pos,
                    end: range.end,
                    linewise: false,
                };
                self.apply(buf, op, target, pos, host);
            }
            'S' => self.lines_op(buf, Op::Change, host),
            'Y' => self.lines_op(buf, Op::Yank, host),
            'p' | 'P' => self.paste(buf, c == 'P', host),
            'r' => self.pending = Pending::Replace,
            'J' => {
                let (n, _) = self.take_count();
                self.fixed = true;
                let last = (line + n.max(2) - 1).min(buf.line_count() - 1);
                self.join(buf, line, last);
            }
            '~' => {
                let (n, _) = self.take_count();
                let mut end = pos;
                for _ in 0..n {
                    if end < range.end {
                        end = buf.next_grapheme_boundary(end);
                    }
                }
                let new = toggle_case(&buf.text()[pos..end]);
                self.edit(buf, pos..end, &new);
                let p = clamp(buf, pos + new.len());
                buf.set_cursor(p, None);
            }
            'u' => self.undo(buf, false),
            '.' => self.repeat(buf, host),
            'i' | 'a' | 'I' | 'A' => {
                let (n, _) = self.take_count();
                let at = match c {
                    'i' => pos,
                    'a' if pos < range.end => buf.next_grapheme_boundary(pos),
                    'a' => pos,
                    'I' => first_nonblank(buf, line),
                    _ => range.end,
                };
                self.changed = true;
                self.enter_insert(buf, at, n);
            }
            'o' | 'O' => {
                let (n, _) = self.take_count();
                let at = self.open_line(buf, c == 'O');
                self.changed = true;
                self.enter_insert(buf, at, n);
                if let Some(session) = self.session.as_mut() {
                    session.open = Some(c == 'O');
                }
            }
            'v' | 'V' => {
                self.take_count();
                self.vanchor = pos;
                self.vhead = pos;
                self.mode = if c == 'v' {
                    Mode::Visual
                } else {
                    Mode::VisualLine
                };
            }
            _ => self.fail(),
        }
    }

    /// `o` and `O`: an empty line under or over the cursor's, with its
    /// indentation. Gives where typing starts.
    fn open_line(&mut self, buf: &mut TextBuffer, above: bool) -> usize {
        let line = line_of(buf, buf.head);
        let range = buf.line_range(line);
        let text = buf.line_text(line);
        let indent = text[..text.len() - text.trim_start().len()].to_string();
        if above {
            self.edit(buf, range.start..range.start, &format!("{indent}\n"));
            range.start + indent.len()
        } else {
            self.edit(buf, range.end..range.end, &format!("\n{indent}"));
            range.end + 1 + indent.len()
        }
    }

    fn visual_command(&mut self, buf: &mut TextBuffer, c: char, host: &mut dyn Host) {
        let block = self.mode == Mode::VisualBlock;
        match c {
            'x' => self.visual_op(buf, Op::Delete, false, host),
            'X' | 'D' => self.visual_op(buf, Op::Delete, true, host),
            's' => self.visual_op(buf, Op::Change, false, host),
            'S' | 'R' if block => {
                // The block's whole lines, as from linewise visual mode.
                self.mode = Mode::VisualLine;
                self.visual_op(buf, Op::Change, true, host);
            }
            'S' | 'C' | 'R' => self.visual_op(buf, Op::Change, true, host),
            'Y' => self.visual_op(buf, Op::Yank, true, host),
            'u' => self.visual_op(buf, Op::Lower, false, host),
            'U' => self.visual_op(buf, Op::Upper, false, host),
            '~' => self.visual_op(buf, Op::Toggle, false, host),
            'J' => {
                // The selection says which lines, not a count: left
                // waiting, it kept the command unfinished.
                self.take_count();
                let (a, b) = (self.vanchor.min(self.vhead), self.vanchor.max(self.vhead));
                let (first, last) = (line_of(buf, a), line_of(buf, b));
                self.mode = Mode::Normal;
                self.kind = Kind::Action;
                buf.set_cursor(a, None);
                self.join(buf, first, last.max(first + 1).min(buf.line_count() - 1));
            }
            'p' | 'P' => {
                self.kind = Kind::Action;
                self.visual_paste(buf, host);
            }
            'r' => self.pending = Pending::Replace,
            'o' | 'O' if block => self.swap_corners(buf, c == 'O'),
            'o' | 'O' => std::mem::swap(&mut self.vanchor, &mut self.vhead),
            'i' | 'a' => self.pending = Pending::Object { around: c == 'a' },
            'v' | 'V' => {
                let mode = if c == 'v' {
                    Mode::Visual
                } else {
                    Mode::VisualLine
                };
                if self.mode == mode {
                    self.exit_visual(buf);
                } else {
                    self.mode = mode;
                }
            }
            'I' | 'A' if block => {
                // A cursor on every line of the block, before its first
                // column or after its last (each line's end after `$`). A
                // line that stops short takes the text at its end.
                self.take_count();
                let (top, bottom, left, right) = self.block(buf);
                let col = if c == 'I' {
                    left
                } else {
                    right.saturating_add(1)
                };
                let ats = (top..=bottom).map(|l| at_col(buf, l, col)).collect();
                self.changed = true;
                self.kind = Kind::Insert;
                self.enter_insert_all(buf, ats);
            }
            'I' | 'A' => {
                self.take_count();
                let (a, b) = (self.vanchor.min(self.vhead), self.vanchor.max(self.vhead));
                let at = if c == 'I' { a } else { inclusive_end(buf, b) };
                self.mode = Mode::Normal;
                self.changed = true;
                self.kind = Kind::Insert;
                self.enter_insert(buf, at, 1);
            }
            _ => self.clear(),
        }
    }

    fn g_key(&mut self, buf: &mut TextBuffer, key: Key, host: &mut dyn Host) {
        let Key::Char(c) = key else {
            self.clear();
            return;
        };
        let case = match c {
            'u' => Some(Op::Lower),
            'U' => Some(Op::Upper),
            '~' => Some(Op::Toggle),
            _ => None,
        };
        match c {
            'g' => self.run_motion(buf, Mot::DocStart, host),
            'v' if self.op.is_none() => self.reselect(buf),
            'e' => self.run_motion(buf, Mot::WordEndBack(false), host),
            'E' => self.run_motion(buf, Mot::WordEndBack(true), host),
            'j' => self.run_motion(buf, Mot::Down, host),
            'k' => self.run_motion(buf, Mot::Up, host),
            _ if case.is_some() && self.visual() => {
                self.visual_op(buf, case.unwrap(), false, host);
            }
            _ if case.is_some() && self.op.is_none() => {
                self.op = case;
                self.op_count = self.count.take();
            }
            // `gugu` is `guu`.
            _ if case.is_some() && self.op == case => {
                self.op = None;
                self.lines_op(buf, case.unwrap(), host);
            }
            _ => self.clear(),
        }
    }

    // ----- the prompt ----------------------------------------------------------

    fn open_prompt(&mut self, kind: char) {
        if kind == ':' {
            self.count = None;
        }
        self.prompt = Some(Prompt {
            kind,
            text: String::new(),
        });
    }

    fn prompt_key(&mut self, buf: &mut TextBuffer, key: Key, host: &mut dyn Host) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        match key {
            Key::Char(c) => prompt.text.push(c),
            Key::Backspace => {
                // Backspace on an empty prompt closes it, as in Vim.
                let was_empty = prompt.text.pop().is_none();
                if was_empty {
                    self.clear();
                }
            }
            Key::Enter => {
                let Prompt { kind, text } = self.prompt.take().expect("checked");
                if kind == ':' {
                    let line = text.trim();
                    if !line.is_empty() {
                        self.last_ex = Some(line.to_string());
                    }
                    self.ex(buf, line, host);
                } else {
                    if !text.is_empty() {
                        self.search = Some((text, kind == '/'));
                    }
                    self.run_motion(buf, Mot::Search { reverse: false }, host);
                }
            }
            Key::Esc | Key::Ctrl('[') => self.clear(),
            // The prompt is a text field in codemirror-vim, where the paste
            // chord pastes: the clipboard's first line.
            Key::Ctrl('v') => {
                if let Some(text) = host.clipboard() {
                    prompt
                        .text
                        .push_str(text.lines().next().unwrap_or_default());
                }
            }
            _ => {}
        }
    }

    /// The command line knows line numbers and little else; a file is
    /// saved by the app, not by `:w`.
    fn ex(&mut self, buf: &mut TextBuffer, line: &str, host: &mut dyn Host) {
        self.clear();
        let word = line.len()
            - line
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .len();
        let (name, args) = line.split_at(word);
        if let Ok(n) = line.parse::<usize>() {
            self.count = Some(n.max(1));
            self.no_jump = true;
            self.run_motion(buf, Mot::DocEnd, host);
            self.no_jump = false;
        } else if line == "$" {
            self.no_jump = true;
            self.run_motion(buf, Mot::DocEnd, host);
            self.no_jump = false;
        } else if line == "noh" || line == "nohlsearch" {
            self.search = None;
        } else if name.len() >= 4 && "delmarks".starts_with(name) {
            delete_marks(buf, args);
        }
    }

    /// `Ctrl-O` and `Ctrl-I`: back and forward along the jump list. Visual
    /// mode keeps its selection, as codemirror-vim's does.
    fn walk_jumps(&mut self, buf: &mut TextBuffer, forward: bool) {
        let (n, _) = self.take_count();
        if self.visual() {
            return;
        }
        let n = n as isize;
        let at = buf
            .marks
            .move_jump(if forward { n } else { -n }, buf.head)
            .flatten()
            .unwrap_or(buf.head);
        self.goal = None;
        let p = clamp(buf, at);
        buf.set_cursor(p, None);
    }

    fn word_search(&mut self, buf: &mut TextBuffer, forward: bool, host: &mut dyn Host) {
        let pos = self.pos(buf);
        let text = buf.text();
        let end = buf.line_range(line_of(buf, pos)).end;
        let mut s = pos;
        while s < end && cls(text, s, false) != 1 {
            s = next(text, s);
        }
        if s >= end {
            self.clear();
            return;
        }
        while s > 0 && cls(text, prev(text, s), false) == 1 {
            s = prev(text, s);
        }
        let mut e = s;
        while e < end && cls(text, e, false) == 1 {
            e = next(text, e);
        }
        let pattern = format!(r"\b{}\b", regex::escape(&text[s..e]));
        self.search = Some((pattern, forward));
        self.jump_from = Some(pos);
        // From the word's start, so `#` does not find the word it is on.
        if !forward {
            self.move_to(buf, s);
        }
        self.run_motion(buf, Mot::Search { reverse: false }, host);
    }

    // ----- motions -------------------------------------------------------------

    fn run_motion(&mut self, buf: &mut TextBuffer, m: Mot, host: &mut dyn Host) {
        let (mut count, had) = self.take_count();
        let from = self.pos(buf);
        let op = self.op.take();
        // A motion keeps the goal column or drops it, below.
        self.keep_goal = op.is_none();
        if self.mode == Mode::VisualBlock && op.is_none() {
            // codemirror-vim's head can be one past a line's last character
            // in visual mode (`clipCursorToContent`), and `h` and `l` count
            // from there (`moveByCharacters`). Here that place is the last
            // character with a goal past it.
            match (m, self.block_head_past_end(buf), self.goal) {
                // The first step back is onto the last character.
                (Mot::Left, Some(_), _) => count = count.saturating_sub(1),
                // Nowhere to go, and the column `j` and `k` keep is now
                // this one.
                (Mot::Right, Some(len), _) => {
                    self.goal = Some(len);
                    return;
                }
                // After `$` the block stays ragged.
                (Mot::Right, None, Some(usize::MAX)) => return,
                _ => {}
            }
        }
        if !matches!(m, Mot::Down | Mot::Up | Mot::Scroll { .. }) {
            self.goal = None;
        }
        // `cw` on a word changes to its end, leaving the blank after it.
        if let (Some(Op::Change), Mot::WordFwd(big)) = (op, m) {
            if cls(buf.text(), from, big) != 0 {
                let end = change_word_end(buf.text(), from, big, count);
                let target = Target {
                    start: from,
                    end,
                    linewise: false,
                };
                self.apply(buf, Op::Change, target, from, host);
                return;
            }
        }
        let jump_from = self.jump_from.take().unwrap_or(from);
        let Some((to, span)) = self.motion(buf, from, m, count, had, op.is_some()) else {
            self.fail();
            return;
        };
        // Nowhere to go: `h` at a line's start, `w` at the text's end, `x`
        // on an empty line. Nothing else comes of it but a macro's end.
        let stepping = matches!(
            m,
            Mot::Left
                | Mot::Right
                | Mot::WordFwd(_)
                | Mot::WordBack(_)
                | Mot::WordEnd(_)
                | Mot::WordEndBack(_)
        );
        if to == from && stepping && op != Some(Op::Change) {
            self.failed = true;
        }
        if m == Mot::Column && op.is_none() && self.mode != Mode::VisualBlock {
            // `5|` then `j` aims for column 5 whatever this line's length,
            // as codemirror-vim's `moveToColumn` sets `lastHPos`.
            self.goal = Some(count - 1);
        }
        if m.is_jump() && !self.no_jump {
            buf.marks.add_jump(jump_from, to);
        }
        let Some(op) = op else {
            self.move_to(buf, to);
            // The goal a block's `j` or `k` used is the block's from here.
            self.bgoal |= matches!(m, Mot::Down | Mot::Up | Mot::Scroll { .. });
            return;
        };
        let (s, mut e) = (from.min(to), from.max(to));
        let target = match span {
            Span::Line => Target {
                start: s,
                end: e,
                linewise: true,
            },
            Span::Inclusive => Target {
                start: s,
                end: inclusive_end(buf, e),
                linewise: false,
            },
            Span::Exclusive => {
                let mut linewise = false;
                let (ls, le) = (line_of(buf, s), line_of(buf, e));
                if le > ls {
                    let line_start = buf.line_range(le).start;
                    if matches!(m, Mot::WordFwd(_)) {
                        // The last word moved over ends its line: stop there.
                        if buf.text()[line_start..e].trim().is_empty() {
                            let back = buf.line_range(le - 1).end;
                            if back > s {
                                e = back;
                            }
                        }
                    } else if e == line_start && !matches!(m, Mot::Mark { .. }) {
                        // Vim's rule for an exclusive motion that ends a
                        // line early; codemirror-vim's marks keep the range
                        // as it is.
                        e = buf.line_range(le - 1).end;
                        linewise = s <= first_nonblank(buf, ls);
                    }
                }
                Target {
                    start: s,
                    end: e,
                    linewise,
                }
            }
        };
        self.apply(buf, op, target, from, host);
    }

    fn motion(
        &mut self,
        buf: &TextBuffer,
        from: usize,
        m: Mot,
        n: usize,
        had: bool,
        op: bool,
    ) -> Option<(usize, Span)> {
        let text = buf.text();
        let line = line_of(buf, from);
        let range = buf.line_range(line);
        let last_line = buf.line_count() - 1;
        let vertical = |this: &mut Vim, to: usize| {
            if to == line {
                return None;
            }
            let col = *this.goal.get_or_insert_with(|| col_of(buf, from));
            Some((at_col(buf, to, col), Span::Line))
        };
        Some(match m {
            Mot::Left => {
                let mut p = from;
                for _ in 0..n {
                    if p > range.start {
                        p = buf.prev_grapheme_boundary(p).max(range.start);
                    }
                }
                (p, Span::Exclusive)
            }
            Mot::Right => {
                let limit = if op { range.end } else { last_char(buf, line) };
                let mut p = from;
                for _ in 0..n {
                    if p < limit {
                        p = buf.next_grapheme_boundary(p).min(limit);
                    }
                }
                (p, Span::Exclusive)
            }
            Mot::Down => vertical(self, line.saturating_add(n).min(last_line))?,
            Mot::Up => vertical(self, line.saturating_sub(n))?,
            Mot::Scroll { down, half } => {
                let page = self.page_lines.max(2);
                let step = if half { page / 2 } else { page }.saturating_mul(n);
                let to = if down {
                    line.saturating_add(step).min(last_line)
                } else {
                    line.saturating_sub(step)
                };
                vertical(self, to)?
            }
            Mot::WordFwd(big) => {
                let mut p = from;
                for _ in 0..n {
                    p = word_fwd(text, p, big);
                }
                (p, Span::Exclusive)
            }
            Mot::WordBack(big) => {
                let mut p = from;
                for _ in 0..n {
                    p = word_back(text, p, big);
                }
                (p, Span::Exclusive)
            }
            Mot::WordEnd(big) => {
                let mut p = from;
                for _ in 0..n {
                    p = word_end(text, p, big);
                }
                (p, Span::Inclusive)
            }
            Mot::WordEndBack(big) => {
                let mut p = from;
                for _ in 0..n {
                    p = word_end_back(text, p, big);
                }
                (p, Span::Inclusive)
            }
            Mot::LineStart => (range.start, Span::Exclusive),
            Mot::FirstNonBlank => (first_nonblank(buf, line), Span::Exclusive),
            Mot::LineEnd => {
                let to = (line + n - 1).min(last_line);
                self.goal = Some(usize::MAX);
                (last_char(buf, to), Span::Inclusive)
            }
            Mot::LineFirst => {
                let to = (line + n - 1).min(last_line);
                (first_nonblank(buf, to), Span::Line)
            }
            Mot::DocStart => {
                let to = if had { (n - 1).min(last_line) } else { 0 };
                (first_nonblank(buf, to), Span::Line)
            }
            Mot::DocEnd => {
                let to = if had {
                    (n - 1).min(last_line)
                } else {
                    last_line
                };
                (first_nonblank(buf, to), Span::Line)
            }
            Mot::NextLine => {
                if line == last_line {
                    return None;
                }
                let to = line.saturating_add(n).min(last_line);
                (first_nonblank(buf, to), Span::Line)
            }
            Mot::PrevLine => {
                if line == 0 {
                    return None;
                }
                (first_nonblank(buf, line.saturating_sub(n)), Span::Line)
            }
            Mot::Column => (at_col(buf, line, n - 1), Span::Exclusive),
            Mot::Find {
                c,
                forward,
                till,
                repeat,
            } => {
                if forward {
                    let mut start = next(text, from);
                    if repeat && till {
                        start = next(text, start);
                    }
                    if start > range.end {
                        return None;
                    }
                    let (i, _) = text[start..range.end]
                        .char_indices()
                        .filter(|&(_, x)| x == c)
                        .nth(n - 1)?;
                    let hit = start + i;
                    (if till { prev(text, hit) } else { hit }, Span::Inclusive)
                } else {
                    let mut end = from;
                    if repeat && till && end > range.start {
                        end = prev(text, end);
                    }
                    let (i, x) = text[range.start..end]
                        .char_indices()
                        .rev()
                        .filter(|&(_, x)| x == c)
                        .nth(n - 1)?;
                    let hit = range.start + i;
                    (if till { hit + x.len_utf8() } else { hit }, Span::Exclusive)
                }
            }
            Mot::Match => (match_bracket(text, from, range.end)?, Span::Inclusive),
            Mot::ParaFwd => {
                let empty = |l: usize| buf.line_range(l).is_empty();
                let mut l = line;
                for _ in 0..n {
                    while l < last_line && empty(l) {
                        l += 1;
                    }
                    while l < last_line && !empty(l) {
                        l += 1;
                    }
                }
                if empty(l) {
                    (buf.line_range(l).start, Span::Exclusive)
                } else if op {
                    (buf.line_range(l).end, Span::Exclusive)
                } else {
                    (last_char(buf, l), Span::Inclusive)
                }
            }
            Mot::ParaBack => {
                let empty = |l: usize| buf.line_range(l).is_empty();
                let mut l = line;
                for _ in 0..n {
                    while l > 0 && empty(l) {
                        l -= 1;
                    }
                    while l > 0 && !empty(l) {
                        l -= 1;
                    }
                }
                (buf.line_range(l).start, Span::Exclusive)
            }
            Mot::Search { reverse } => {
                let (pattern, forward) = self.search.clone()?;
                let mut p = from;
                for _ in 0..n {
                    p = find_pattern(text, &pattern, p, forward != reverse)?;
                }
                (p, Span::Exclusive)
            }
            Mot::Mark { name, linewise } => {
                let at = match name {
                    // The jump list's last entry, or the start when there
                    // is none.
                    '\'' | '`' => buf.marks.find_jump(-1, from).unwrap_or(0),
                    '.' => buf.marks.last_edit_end(),
                    _ => buf.marks.get(name)?,
                }
                .min(buf.len());
                if linewise {
                    (first_nonblank(buf, line_of(buf, at)), Span::Line)
                } else {
                    (at, Span::Exclusive)
                }
            }
            Mot::MarkJump { forward, linewise } => {
                // codemirror-vim's search, over the marks by name: a mark
                // on the cursor's line is skipped linewise, and the nearest
                // one past the cursor wins.
                let mut best = from;
                for _ in 0..n {
                    let cursor = best;
                    for mark in buf.marks.lower() {
                        let wrong = if forward {
                            mark < cursor
                        } else {
                            cursor < mark
                        };
                        if wrong || (linewise && line_of(buf, mark) == line_of(buf, cursor)) {
                            continue;
                        }
                        let between = if forward {
                            cursor < mark && mark < best
                        } else {
                            best < mark && mark < cursor
                        };
                        if cursor == best || between {
                            best = mark;
                        }
                    }
                }
                if linewise {
                    (first_nonblank(buf, line_of(buf, best)), Span::Line)
                } else {
                    (best, Span::Exclusive)
                }
            }
        })
    }

    // ----- text objects --------------------------------------------------------

    fn object(&self, buf: &TextBuffer, c: char, around: bool) -> Option<Target> {
        let pos = self.pos(buf);
        match c {
            'w' => word_object(buf, pos, around, false),
            'W' => word_object(buf, pos, around, true),
            '"' | '\'' | '`' => quote_object(buf, pos, c, around),
            '(' | ')' | 'b' => bracket_object(buf, pos, '(', ')', around),
            '[' | ']' => bracket_object(buf, pos, '[', ']', around),
            '{' | '}' | 'B' => bracket_object(buf, pos, '{', '}', around),
            '<' | '>' => bracket_object(buf, pos, '<', '>', around),
            'p' => Some(paragraph_object(buf, pos, around)),
            _ => None,
        }
    }

    fn run_object(&mut self, buf: &mut TextBuffer, t: Target, host: &mut dyn Host) {
        self.take_count();
        if let Some(op) = self.op.take() {
            let from = self.pos(buf);
            self.apply(buf, op, t, from, host);
        } else if self.visual() {
            self.goal = None;
            if t.linewise {
                self.mode = Mode::VisualLine;
                self.vanchor = t.start;
                self.vhead = t.end;
            } else if t.end > t.start {
                self.vanchor = t.start;
                self.vhead = buf.prev_grapheme_boundary(t.end).max(t.start);
                // A block's fixed corner is a column of its own.
                self.banchor_col = col_of(buf, self.vanchor);
            }
        }
    }

    // ----- operators -----------------------------------------------------------

    /// `dd`, `cc`, `yy`, `>>` and the rest: the operator over `count` lines.
    fn lines_op(&mut self, buf: &mut TextBuffer, op: Op, host: &mut dyn Host) {
        let (n, _) = self.take_count();
        let from = buf.head;
        let line = line_of(buf, from);
        let last = (line + n - 1).min(buf.line_count() - 1);
        let target = Target {
            start: from,
            end: buf.line_range(last).start,
            linewise: true,
        };
        self.apply(buf, op, target, from, host);
    }

    fn visual_target(&self, buf: &TextBuffer, linewise: bool) -> Target {
        let (a, b) = (self.vanchor.min(self.vhead), self.vanchor.max(self.vhead));
        if linewise || self.mode == Mode::VisualLine {
            Target {
                start: a,
                end: b,
                linewise: true,
            }
        } else {
            Target {
                start: a,
                end: buf.next_grapheme_boundary(b),
                linewise: false,
            }
        }
    }

    fn visual_op(&mut self, buf: &mut TextBuffer, op: Op, linewise: bool, host: &mut dyn Host) {
        if self.mode == Mode::VisualBlock {
            self.block_op(buf, op, linewise, host);
            return;
        }
        self.take_count();
        let target = self.visual_target(buf, linewise);
        self.mode = Mode::Normal;
        buf.set_cursor(target.start, None);
        self.apply(buf, op, target, target.start, host);
        if op == Op::Yank {
            let p = if target.linewise {
                buf.line_range(line_of(buf, target.start)).start
            } else {
                target.start
            };
            let p = clamp(buf, p);
            buf.set_cursor(p, None);
        }
    }

    /// An operator over the block: every line's part of it, as one change.
    /// The cursor ends at the block's top left corner.
    fn block_op(&mut self, buf: &mut TextBuffer, op: Op, to_eol: bool, host: &mut dyn Host) {
        let (n, _) = self.take_count();
        let (top_line, bottom, left, _) = self.block(buf);
        let ranges = self.block_ranges(buf, to_eol);
        let top = ranges[0].start;
        let parts: Vec<&str> = ranges.iter().map(|r| &buf.text()[r.clone()]).collect();
        let text = parts.join("\n");
        self.mode = Mode::Normal;
        buf.set_cursor(top, None);
        match op {
            Op::Yank => self.store(host, text, Shape::Block, true),
            Op::Delete | Op::Change => {
                self.store(host, text, Shape::Block, false);
                let edits = ranges.iter().map(|r| (r.clone(), String::new())).collect();
                self.edit_lines(buf, edits);
                if op == Op::Change {
                    let ats = (top_line..=bottom).map(|l| at_col(buf, l, left)).collect();
                    self.changed = true;
                    self.enter_insert_all(buf, ats);
                    return;
                }
            }
            Op::Lower | Op::Upper | Op::Toggle => {
                let edits = ranges
                    .iter()
                    .map(|r| {
                        let old = &buf.text()[r.clone()];
                        let new = match op {
                            Op::Lower => old.to_lowercase(),
                            Op::Upper => old.to_uppercase(),
                            _ => toggle_case(old),
                        };
                        (r.clone(), new)
                    })
                    .collect();
                self.edit_lines(buf, edits);
            }
            Op::Indent | Op::Outdent => {
                // From the block's left edge, not the line's start, and a
                // count shifts that many times.
                let unit = if self.use_tab {
                    "\t".to_string()
                } else {
                    " ".repeat(self.tab_size.max(1) as usize)
                };
                let edits = ranges
                    .iter()
                    .map(|r| {
                        if op == Op::Indent {
                            return (r.start..r.start, unit.repeat(n));
                        }
                        // Each time a tab, or as many blanks as the unit
                        // is long.
                        let rest = &buf.text().as_bytes()[r.start..];
                        let mut end = 0;
                        for _ in 0..n {
                            match rest.get(end) {
                                Some(b'\t') => end += 1,
                                Some(b' ') => {
                                    end += 1;
                                    for _ in 1..unit.len() {
                                        if rest.get(end) != Some(&b' ') {
                                            break;
                                        }
                                        end += 1;
                                    }
                                }
                                _ => break,
                            }
                        }
                        (r.start..r.start + end, String::new())
                    })
                    .collect();
                self.edit_lines(buf, edits);
            }
        }
        let p = clamp(buf, top);
        buf.set_cursor(p, None);
    }

    fn apply(&mut self, buf: &mut TextBuffer, op: Op, t: Target, from: usize, host: &mut dyn Host) {
        let (l0, l1) = (line_of(buf, t.start), line_of(buf, t.end));
        // A linewise target as bytes: the lines without the last newline.
        let (s, e) = if t.linewise {
            (buf.line_range(l0).start, buf.line_range(l1).end)
        } else {
            (t.start, t.end)
        };
        match op {
            Op::Yank => {
                let mut text = buf.text()[s..e].to_string();
                if t.linewise {
                    text.push('\n');
                }
                self.store(host, text, t.linewise, true);
                let p = if !t.linewise {
                    s
                } else if l0 < line_of(buf, from) {
                    at_col(buf, l0, col_of(buf, from))
                } else {
                    from
                };
                let p = clamp(buf, p);
                buf.set_cursor(p, None);
            }
            Op::Delete if t.linewise => {
                let text = format!("{}\n", &buf.text()[s..e]);
                self.store(host, text, true, false);
                let range = if l1 + 1 < buf.line_count() {
                    s..e + 1
                } else if s > 0 {
                    s - 1..e
                } else {
                    s..e
                };
                self.edit(buf, range, "");
                let line = l0.min(buf.line_count() - 1);
                let p = clamp(buf, first_nonblank(buf, line));
                buf.set_cursor(p, None);
            }
            Op::Change if t.linewise => {
                let text = format!("{}\n", &buf.text()[s..e]);
                self.store(host, text, true, false);
                // The first line keeps its indentation.
                let s = first_nonblank(buf, l0).min(e);
                self.edit(buf, s..e, "");
                self.changed = true;
                self.enter_insert(buf, s, 1);
            }
            Op::Delete | Op::Change => {
                if e > s {
                    let text = buf.text()[s..e].to_string();
                    self.store(host, text, false, false);
                    self.edit(buf, s..e, "");
                } else {
                    self.register = None;
                }
                if op == Op::Change {
                    self.changed = true;
                    self.enter_insert(buf, s, 1);
                } else {
                    let p = clamp(buf, s);
                    buf.set_cursor(p, None);
                }
            }
            Op::Indent | Op::Outdent => {
                let unit = if self.use_tab {
                    "\t".to_string()
                } else {
                    " ".repeat(self.tab_size.max(1) as usize)
                };
                let width = self.tab_size.max(1) as usize;
                // Each line's indentation alone, so marks further along a
                // line keep their place.
                let edits = (l0..=l1)
                    .filter_map(|l| {
                        let (start, line) = (buf.line_range(l).start, buf.line_text(l));
                        if op == Op::Indent {
                            return (!line.is_empty()).then(|| (start..start, unit.clone()));
                        }
                        let n = if line.starts_with('\t') {
                            1
                        } else {
                            (line.len() - line.trim_start_matches(' ').len()).min(width)
                        };
                        (n > 0).then(|| (start..start + n, String::new()))
                    })
                    .collect();
                self.edit_lines(buf, edits);
                let p = clamp(buf, first_nonblank(buf, l0));
                buf.set_cursor(p, None);
            }
            Op::Lower | Op::Upper | Op::Toggle => {
                let old = &buf.text()[s..e];
                let new = match op {
                    Op::Lower => old.to_lowercase(),
                    Op::Upper => old.to_uppercase(),
                    _ => toggle_case(old),
                };
                if new != old {
                    self.edit(buf, s..e, &new);
                }
                let p = clamp(buf, s);
                buf.set_cursor(p, None);
            }
        }
    }

    fn store(&mut self, host: &mut dyn Host, text: String, shape: impl Into<Shape>, yank: bool) {
        let shape = shape.into();
        let mut reg = Register {
            text,
            linewise: shape == Shape::Line,
            blockwise: shape == Shape::Block,
            inserts: Vec::new(),
        };
        match self.register.take() {
            Some('_') => return,
            Some('+') | Some('*') => host.set_clipboard(&reg.text),
            // An upper-case name adds to the register, which is line-wise
            // from the first line-wise text it is given (codemirror-vim's
            // `pushText`); the unnamed register takes the whole of it.
            Some(c) if c.is_ascii_uppercase() => {
                let old = self.registers.entry(c.to_ascii_lowercase()).or_default();
                if reg.linewise && !old.linewise {
                    old.text.push('\n');
                    old.linewise = true;
                }
                old.text.push_str(&reg.text);
                reg = Register {
                    inserts: Vec::new(),
                    ..old.clone()
                };
            }
            Some(c) if c.is_ascii_alphabetic() => {
                self.registers.insert(c, reg.clone());
            }
            _ => {}
        }
        if yank {
            self.registers.insert('0', reg.clone());
        }
        self.unnamed = reg;
    }

    fn fetch(&mut self, host: &mut dyn Host) -> Option<Register> {
        match self.register.take() {
            Some('+') | Some('*') => host.clipboard().map(|text| Register {
                linewise: text.ends_with('\n'),
                blockwise: false,
                text,
                inserts: Vec::new(),
            }),
            Some(c) => self.registers.get(&c.to_ascii_lowercase()).cloned(),
            None => Some(self.unnamed.clone()),
        }
    }

    fn paste(&mut self, buf: &mut TextBuffer, before: bool, host: &mut dyn Host) {
        let (n, _) = self.take_count();
        self.fixed = true;
        let Some(reg) = self.fetch(host).filter(|r| !r.text.is_empty()) else {
            self.failed = true;
            return;
        };
        let pos = buf.head;
        let line = line_of(buf, pos);
        let range = buf.line_range(line);
        if reg.blockwise {
            let col = (col_of(buf, pos) + usize::from(!before)).min(line_cols(buf, line));
            self.paste_block(buf, &reg.text, n, line, col);
            return;
        }
        if reg.linewise {
            let body = reg.text.strip_suffix('\n').unwrap_or(&reg.text);
            let block = format!("{body}\n").repeat(n);
            let at = if before {
                self.edit(buf, range.start..range.start, &block);
                range.start
            } else if line + 1 < buf.line_count() {
                self.edit(buf, range.end + 1..range.end + 1, &block);
                range.end + 1
            } else {
                let block = format!("\n{}", &block[..block.len() - 1]);
                self.edit(buf, range.end..range.end, &block);
                range.end + 1
            };
            let p = clamp(buf, first_nonblank(buf, line_of(buf, at)));
            buf.set_cursor(p, None);
        } else {
            let text = reg.text.repeat(n);
            let at = if before || range.is_empty() {
                pos
            } else {
                buf.next_grapheme_boundary(pos)
            };
            self.edit(buf, at..at, &text);
            let p = if text.contains('\n') {
                at
            } else {
                buf.prev_grapheme_boundary(at + text.len())
            };
            let p = clamp(buf, p);
            buf.set_cursor(p, None);
        }
    }

    /// A block-wise register put as a block: its lines at column `col` of
    /// `line` and of the lines under it, each `n` times. A line too short
    /// is filled out with blanks, a line the text does not have is added,
    /// and an empty line of the register is one blank, as codemirror-vim
    /// pastes it. The cursor ends where the first line went in.
    fn paste_block(&mut self, buf: &mut TextBuffer, text: &str, n: usize, line: usize, col: usize) {
        let count = buf.line_count();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        let mut tail = String::new();
        for (i, part) in text.split('\n').enumerate() {
            let part = if part.is_empty() { " " } else { part }.repeat(n);
            let l = line + i;
            if l < count {
                let at = at_col(buf, l, col);
                let pad = " ".repeat(col.saturating_sub(line_cols(buf, l)));
                edits.push((at..at, format!("{pad}{part}")));
            } else {
                tail.push('\n');
                tail.push_str(&" ".repeat(col));
                tail.push_str(&part);
            }
        }
        if !tail.is_empty() {
            let end = buf.len();
            match edits.last_mut() {
                Some((r, new)) if r.start == end => new.push_str(&tail),
                _ => edits.push((end..end, tail)),
            }
        }
        self.edit_lines(buf, edits);
        let p = clamp(buf, at_col(buf, line, col));
        buf.set_cursor(p, None);
    }

    /// `p` over a block, or of a block-wise register over any selection:
    /// the selection goes, and the register is put where it began.
    fn visual_paste_block(&mut self, buf: &mut TextBuffer, reg: Register) {
        let ranges = if self.mode == Mode::VisualBlock {
            self.block_ranges(buf, false)
        } else {
            let t = self.visual_target(buf, false);
            let whole = if t.linewise {
                let s = buf.line_range(line_of(buf, t.start)).start;
                s..buf.line_range(line_of(buf, t.end)).end
            } else {
                t.start..t.end
            };
            std::iter::once(whole).collect()
        };
        let top = ranges[0].start;
        let (line, col) = (line_of(buf, top), col_of(buf, top));
        let parts: Vec<&str> = ranges.iter().map(|r| &buf.text()[r.clone()]).collect();
        let old = parts.join("\n");
        self.mode = Mode::Normal;
        buf.set_cursor(top, None);
        let edits = ranges.iter().map(|r| (r.clone(), String::new())).collect();
        self.edit_lines(buf, edits);
        if reg.blockwise {
            self.paste_block(buf, &reg.text, 1, line, col);
        } else {
            let body = reg.text.strip_suffix('\n').unwrap_or(&reg.text);
            let (new, at) = if reg.linewise {
                (format!("\n{body}\n"), buf.line_range(line).start)
            } else {
                (reg.text.clone(), top)
            };
            self.edit(buf, top..top, &new);
            let p = clamp(buf, at);
            buf.set_cursor(p, None);
        }
        self.unnamed = Register {
            text: old,
            linewise: false,
            blockwise: false,
            inserts: Vec::new(),
        };
    }

    /// `p` over a selection: the register replaces it, and what it
    /// replaced becomes the unnamed register.
    fn visual_paste(&mut self, buf: &mut TextBuffer, host: &mut dyn Host) {
        self.take_count();
        let Some(reg) = self.fetch(host) else {
            return;
        };
        if self.mode == Mode::VisualBlock || reg.blockwise {
            self.visual_paste_block(buf, reg);
            return;
        }
        let t = self.visual_target(buf, false);
        self.mode = Mode::Normal;
        let (s, e) = if t.linewise {
            (
                buf.line_range(line_of(buf, t.start)).start,
                buf.line_range(line_of(buf, t.end)).end,
            )
        } else {
            (t.start, t.end)
        };
        let mut old = buf.text()[s..e].to_string();
        if t.linewise {
            old.push('\n');
        }
        let body = reg.text.strip_suffix('\n').unwrap_or(&reg.text);
        let new = match (t.linewise, reg.linewise) {
            (false, true) => format!("\n{body}\n"),
            (true, _) => body.to_string(),
            (false, false) => reg.text.clone(),
        };
        self.edit(buf, s..e, &new);
        let p = if t.linewise || reg.linewise || new.is_empty() {
            s
        } else {
            buf.prev_grapheme_boundary(s + new.len())
        };
        let p = clamp(buf, p);
        buf.set_cursor(p, None);
        self.unnamed = Register {
            text: old,
            linewise: t.linewise,
            blockwise: false,
            inserts: Vec::new(),
        };
    }

    fn replace(&mut self, buf: &mut TextBuffer, c: char) {
        let (n, _) = self.take_count();
        if self.mode == Mode::VisualBlock {
            // A tab is split into the blanks it stands for first, as
            // codemirror-vim splits it.
            let width = self.tab_size.max(1) as usize;
            let ranges = self.block_ranges(buf, false);
            let top = ranges[0].start;
            let edits = ranges
                .iter()
                .map(|r| {
                    let new = buf.text()[r.clone()]
                        .chars()
                        .flat_map(|x| std::iter::repeat_n(c, if x == '\t' { width } else { 1 }))
                        .collect();
                    (r.clone(), new)
                })
                .collect();
            self.mode = Mode::Normal;
            self.kind = Kind::Action;
            buf.set_cursor(top, None);
            self.edit_lines(buf, edits);
            let p = clamp(buf, top);
            buf.set_cursor(p, None);
            return;
        }
        if self.visual() {
            self.kind = Kind::Action;
            let t = self.visual_target(buf, false);
            let (s, e) = if t.linewise {
                (
                    buf.line_range(line_of(buf, t.start)).start,
                    buf.line_range(line_of(buf, t.end)).end,
                )
            } else {
                (t.start, t.end)
            };
            let new: String = buf.text()[s..e]
                .chars()
                .map(|x| if x == '\n' { x } else { c })
                .collect();
            self.mode = Mode::Normal;
            self.edit(buf, s..e, &new);
            let p = clamp(buf, s);
            buf.set_cursor(p, None);
            return;
        }
        self.fixed = true;
        let pos = buf.head;
        let end = buf.line_range(line_of(buf, pos)).end;
        let mut e = pos;
        for _ in 0..n {
            if e >= end {
                // Fewer characters than the count: nothing is replaced.
                self.failed = true;
                return;
            }
            e = buf.next_grapheme_boundary(e);
        }
        let new = c.to_string().repeat(n);
        self.edit(buf, pos..e, &new);
        let p = pos + new.len() - c.len_utf8();
        buf.set_cursor(p, None);
    }

    fn join(&mut self, buf: &mut TextBuffer, first: usize, last: usize) {
        if last <= first {
            return;
        }
        let s = buf.line_range(first).start;
        let mut out = buf.line_text(first).to_string();
        let mut at = 0;
        // One edit per joint, the newline and the indentation after it, so
        // the marks in the joined lines move with their text.
        let mut edits = Vec::new();
        for l in first + 1..=last {
            let line = buf.line_text(l);
            let rest = line.trim_start();
            at = out.len();
            let mut joint = String::new();
            if !rest.is_empty() {
                if !out.is_empty() && !out.ends_with(char::is_whitespace) && !rest.starts_with(')')
                {
                    joint.push(' ');
                }
                out.push_str(&joint);
                out.push_str(rest);
            }
            let start = buf.line_range(l).start;
            edits.push((start - 1..start + line.len() - rest.len(), joint));
        }
        self.edit_lines(buf, edits);
        let p = clamp(buf, s + at);
        buf.set_cursor(p, None);
    }

    fn undo(&mut self, buf: &mut TextBuffer, redo: bool) {
        let (n, _) = self.take_count();
        for _ in 0..n {
            let done = if redo { buf.redo() } else { buf.undo() };
            if !done {
                break;
            }
            self.edited = true;
        }
        let p = clamp(buf, buf.selection().start);
        buf.set_cursor(p, None);
    }

    // ----- insert mode and repeat ----------------------------------------------

    fn enter_insert(&mut self, buf: &mut TextBuffer, at: usize, repeat: usize) {
        buf.set_cursor(at, None);
        self.mode = Mode::Insert;
        self.session = Some(Session {
            depth: self.depth,
            start: buf.head,
            repeat,
            open: None,
            change: None,
        });
    }

    /// Insert mode with a cursor at each of `ats`, top to bottom: what is
    /// typed goes in at all of them as it is typed, the way codemirror-vim
    /// shows a block's `I`, `A` and `c`. Escape keeps the first.
    fn enter_insert_all(&mut self, buf: &mut TextBuffer, ats: Vec<usize>) {
        let sels = ats.into_iter().map(Sel::at).collect();
        buf.set_cursors(Cursors { sels, primary: 0 });
        buf.goal = None;
        buf.marked = None;
        self.mode = Mode::Insert;
        self.session = Some(Session {
            depth: self.depth,
            start: buf.head,
            repeat: 1,
            open: None,
            change: None,
        });
    }

    fn leave_insert(&mut self, buf: &mut TextBuffer) {
        self.mode = Mode::Normal;
        self.clear();
        self.goal = None;
        let Some(session) = self.session.take() else {
            return;
        };
        buf.collapse_cursors();
        let head = buf.head;
        let inserted = if head >= session.start && buf.text().is_char_boundary(session.start) {
            buf.text()[session.start..head].to_string()
        } else {
            String::new()
        };
        if !inserted.is_empty() || session.open.is_some() {
            for _ in 1..session.repeat {
                // `3o`: a line for each, as codemirror-vim interlaces them.
                let at = match session.open {
                    Some(above) => {
                        let at = self.open_line(buf, above);
                        buf.set_cursor(at, None);
                        at
                    }
                    None => buf.head,
                };
                buf.edit(at..at, &inserted, EditKind::Other);
                self.edited = true;
            }
        }
        self.changed = false;
        self.log_insert(&inserted);
        buf.merge_undo_from(session.depth);
        let start = buf.line_range(line_of(buf, buf.head)).start;
        let p = if buf.head > start {
            buf.prev_grapheme_boundary(buf.head)
        } else {
            buf.head
        };
        buf.set_cursor(p, None);
        self.seen = Some(p);
        if let (false, Some(mut change)) = (self.replaying, session.change) {
            change.inserted = inserted;
            self.last_change = Some(change);
        }
    }

    /// `.`: the last change's keys again, and the text typed after them.
    /// A count takes the place of the change's own and stays for the `.`
    /// after it; a change made from visual mode is made over the same
    /// extent from the cursor.
    fn repeat(&mut self, buf: &mut TextBuffer, host: &mut dyn Host) {
        let (n, had) = self.take_count();
        // Nothing to repeat, or a `.` among the keys being repeated: the
        // key is spent either way, and is no part of a change itself (as
        // one it would repeat itself without end).
        let Some(change) = self.last_change.as_mut().filter(|_| !self.replaying) else {
            self.fail();
            self.keys.clear();
            self.changed = false;
            return;
        };
        let actions = change.fixed || (change.visual.is_some() && change.kind == Kind::Action);
        if had && !actions {
            change.count = Some(n);
        }
        let change = change.clone();
        self.clear();
        self.keys.clear();
        self.replaying = true;
        let depth = buf.undo_depth();
        match (change.visual, change.kind) {
            (Some(ext), Kind::Insert) => self.retype(buf, ext, &change),
            (visual, kind) => {
                if let (Some(ext), Kind::Operator) = (visual, kind) {
                    self.select_extent(buf, ext);
                }
                for &key in &change.keys {
                    if !actions {
                        self.count_override = change.count;
                    }
                    self.feed(buf, key, host);
                }
                self.count_override = None;
            }
        }
        if self.mode == Mode::Insert {
            if let Some(session) = self.session.as_mut() {
                session.depth = depth;
            }
            if !change.inserted.is_empty() {
                buf.insert_all(&change.inserted, EditKind::Other);
                self.edited = true;
            }
            self.leave_insert(buf);
        }
        self.replaying = false;
        self.depth = depth;
        self.keys.clear();
        self.changed = false;
    }

    /// `.` after a visual `I` or `A`: codemirror-vim does not go back to
    /// the selection, it types the text again at the cursor, on as many
    /// lines down from it as the block was high (`repeatInsertModeChanges`).
    /// Outside a block a count types it that many times.
    fn retype(&mut self, buf: &mut TextBuffer, ext: Extent, change: &Change) {
        if change.inserted.is_empty() {
            return;
        }
        let pos = buf.head;
        let (line, col) = (line_of(buf, pos), col_of(buf, pos));
        if ext.mode == Mode::VisualBlock {
            let last = (line + ext.lines).min(buf.line_count() - 1);
            let edits = (line..=last)
                .map(|l| {
                    let at = at_col(buf, l, col);
                    (at..at, change.inserted.clone())
                })
                .collect();
            self.edit_lines(buf, edits);
            let p = clamp(buf, at_col(buf, line, col + 1));
            buf.set_cursor(p, None);
        } else {
            let text = change.inserted.repeat(change.count.unwrap_or(1));
            self.edit(buf, pos..pos, &text);
            let p = clamp(buf, pos + text.len());
            buf.set_cursor(p, None);
        }
    }

    // ----- macros --------------------------------------------------------------

    /// A key typed while `q` records, in the register as text.
    fn log_key(&mut self, text: &str) {
        if let Some(reg) = self.recording.and_then(|r| self.registers.get_mut(&r)) {
            reg.text.push_str(text);
        }
    }

    /// What an insert typed, for the recording, unless the insert was a
    /// replay's own.
    fn log_insert(&mut self, text: &str) {
        if self.playing || self.replaying {
            return;
        }
        if let Some(reg) = self.recording.and_then(|r| self.registers.get_mut(&r)) {
            reg.inserts.push(text.to_string());
        }
    }

    /// `@a`: register `a`'s text as keys, `count` times; `@@` the register
    /// last played or recorded. The keys are queued here and fed by
    /// `drain`, so a macro that plays a macro does not nest calls.
    fn play(&mut self, buf: &mut TextBuffer, name: char, host: &mut dyn Host) {
        let (times, _) = self.take_count();
        self.clear();
        let name = match name {
            '@' => self.last_macro,
            c => Some(c.to_ascii_lowercase()),
        };
        let Some(name) = name else {
            self.failed = true;
            return;
        };
        self.last_macro = Some(name);
        if name == ':' {
            // codemirror-vim's read-only register of the last `:` line,
            // which `@:` runs again, a count's times.
            let Some(line) = self.last_ex.clone() else {
                self.failed = true;
                return;
            };
            let until = Instant::now() + self.macro_time;
            for _ in 0..times {
                self.ex(buf, &line, host);
                if Instant::now() >= until {
                    break;
                }
            }
            return;
        }
        // The register being recorded plays as empty, so a macro can be
        // recorded calling itself.
        if self.recording == Some(name) {
            return;
        }
        let reg = match name {
            '"' => Some(self.unnamed.clone()),
            '+' | '*' => host.clipboard().map(|text| Register {
                text,
                ..Register::default()
            }),
            c => self.registers.get(&c).cloned(),
        };
        let keys = reg
            .as_ref()
            .map(|r| parse_keys(&r.text))
            .unwrap_or_default();
        if keys.is_empty() {
            return;
        }
        // A frame with nothing left is done: a macro whose last key plays
        // another (or itself) does not pile them up.
        while self
            .frames
            .last()
            .is_some_and(|f| f.at == f.keys.len() && f.times <= 1)
        {
            self.frames.pop();
        }
        if self.frames.len() >= MACRO_DEPTH {
            self.failed = true;
            return;
        }
        self.frames.push(Frame {
            keys,
            inserts: reg.map(|r| r.inserts).unwrap_or_default(),
            at: 0,
            insert: 0,
            times,
        });
    }

    /// Feeds the keys `play` queued. A key that enters insert mode is
    /// followed by the text recorded for it and an Escape, as
    /// codemirror-vim replays `insertModeChanges`; a register with no
    /// recorded text (one that was yanked into) has its keys up to `<Esc>`
    /// typed instead. Each command is its own undo step, as when typed.
    /// A command that fails ends the replay, every count and outer macro
    /// with it, and so does the key budget.
    fn drain(&mut self, buf: &mut TextBuffer, host: &mut dyn Host) {
        if self.frames.is_empty() {
            return;
        }
        let mut budget = MACRO_KEYS;
        let until = Instant::now() + self.macro_time;
        self.playing = true;
        self.failed = false;
        while let Some(frame) = self.frames.last_mut() {
            if frame.at == frame.keys.len() {
                if frame.times > 1 {
                    frame.times -= 1;
                    frame.at = 0;
                    frame.insert = 0;
                } else {
                    self.frames.pop();
                }
                continue;
            }
            if budget == 0 || Instant::now() >= until {
                break;
            }
            budget -= 1;
            let key = frame.keys[frame.at];
            frame.at += 1;
            let index = self.frames.len() - 1;
            self.feed(buf, key, host);
            if self.mode == Mode::Insert {
                let mut text = String::new();
                if let Some(frame) = self.frames.get_mut(index) {
                    if let Some(recorded) = frame.inserts.get(frame.insert) {
                        text.clone_from(recorded);
                        frame.insert += 1;
                    } else {
                        while let Some(&key) = frame.keys.get(frame.at) {
                            frame.at += 1;
                            match key {
                                Key::Char(c) => text.push(c),
                                Key::Enter => text.push('\n'),
                                _ => break,
                            }
                        }
                    }
                }
                if !text.is_empty() {
                    buf.insert_all(&text, EditKind::Other);
                    self.edited = true;
                }
                self.leave_insert(buf);
            }
            if self.failed {
                break;
            }
        }
        self.frames.clear();
        self.playing = false;
        // A macro that ends part-way through a command leaves nothing
        // waiting for the keyboard.
        if !self.keys.is_empty() {
            self.clear();
            self.keys.clear();
            self.changed = false;
        }
    }
}

/// A key as a register holds it: codemirror-vim's names, a character as
/// itself. A blank is `<Space>` as a command and itself in the `/`, `?` or
/// `:` line.
fn key_text(key: Key, prompt: bool) -> String {
    match key {
        Key::Char(' ') if !prompt => "<Space>".into(),
        Key::Char(c) => c.to_string(),
        Key::Ctrl(c) => format!("<C-{c}>"),
        Key::Esc => "<Esc>".into(),
        Key::Enter => "<CR>".into(),
        Key::Backspace => "<BS>".into(),
        Key::Delete => "<Del>".into(),
        Key::Left => "<Left>".into(),
        Key::Right => "<Right>".into(),
        Key::Up => "<Up>".into(),
        Key::Down => "<Down>".into(),
        Key::Home => "<Home>".into(),
        Key::End => "<End>".into(),
    }
}

/// A register's text as keys: `<Esc>`, `<CR>`, `<C-v>` and the other names
/// `key_text` writes, any case, and every other character as itself. A
/// line break is no key, as in codemirror-vim, so a yanked line plays.
fn parse_keys(text: &str) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let named = rest
            .strip_prefix('<')
            // No name is longer than `Return`.
            .and_then(|r| r.char_indices().take(7).find(|&(_, c)| c == '>'))
            .map(|(end, _)| &rest[1..=end])
            .and_then(|name| {
                let key = match name.to_ascii_lowercase().as_str() {
                    "esc" => Key::Esc,
                    "cr" | "enter" | "return" => Key::Enter,
                    "bs" => Key::Backspace,
                    "del" => Key::Delete,
                    "left" => Key::Left,
                    "right" => Key::Right,
                    "up" => Key::Up,
                    "down" => Key::Down,
                    "home" => Key::Home,
                    "end" => Key::End,
                    "space" => Key::Char(' '),
                    "lt" => Key::Char('<'),
                    lower => {
                        let mut chars = lower.strip_prefix("c-")?.chars();
                        match (chars.next(), chars.next()) {
                            (Some(c), None) => Key::Ctrl(c),
                            _ => return None,
                        }
                    }
                };
                Some((key, name.len() + 2))
            });
        match named {
            Some((key, len)) => {
                keys.push(key);
                rest = &rest[len..];
            }
            None => {
                if c != '\n' {
                    keys.push(Key::Char(c));
                }
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    keys
}

fn mark_pending(c: char) -> Pending {
    Pending::GoMark {
        linewise: c == '\'',
    }
}

/// `:delmarks a b-d`: letters and same-case ranges of them, stopping at
/// the first argument that is neither, as codemirror-vim does.
fn delete_marks(buf: &mut TextBuffer, args: &str) {
    let mut rest = args.trim().chars().peekable();
    while let Some(&c) = rest.peek() {
        if c.is_whitespace() {
            rest.next();
            continue;
        }
        if !c.is_ascii_alphabetic() {
            return;
        }
        rest.next();
        if rest.peek() == Some(&'-') {
            rest.next();
            match rest.next() {
                Some(end)
                    if end.is_ascii_alphabetic()
                        && end.is_ascii_lowercase() == c.is_ascii_lowercase()
                        && c < end =>
                {
                    (c..=end).for_each(|m| buf.marks.remove(m));
                }
                _ => return,
            }
        } else {
            buf.marks.remove(c);
        }
    }
}

fn find_pending(c: char) -> Pending {
    Pending::Find {
        forward: c == 'f' || c == 't',
        till: c == 't' || c == 'T',
    }
}

/// `%`: from the first bracket at or after `from` on its line to its match.
fn match_bracket(text: &str, from: usize, line_end: usize) -> Option<usize> {
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let (i, c) = text[from..line_end]
        .char_indices()
        .find(|&(_, c)| PAIRS.iter().any(|&(o, cl)| c == o || c == cl))?;
    let at = from + i;
    let &(open, close) = PAIRS.iter().find(|&&(o, cl)| c == o || c == cl)?;
    let mut depth = 0usize;
    if c == open {
        for (j, x) in text[at..].char_indices() {
            if x == open {
                depth += 1;
            } else if x == close {
                depth -= 1;
                if depth == 0 {
                    return Some(at + j);
                }
            }
        }
    } else {
        for (j, x) in text[..=at].char_indices().rev() {
            if x == close {
                depth += 1;
            } else if x == open {
                depth -= 1;
                if depth == 0 {
                    return Some(j);
                }
            }
        }
    }
    None
}

fn word_object(buf: &TextBuffer, pos: usize, around: bool, big: bool) -> Option<Target> {
    let text = buf.text();
    let r = buf.line_range(line_of(buf, pos));
    if r.is_empty() {
        return None;
    }
    let c = cls(text, pos, big);
    let mut s = pos;
    while s > r.start && cls(text, prev(text, s), big) == c {
        s = prev(text, s);
    }
    let mut e = pos;
    while e < r.end && cls(text, e, big) == c {
        e = next(text, e);
    }
    if around {
        if c == 0 {
            let c2 = cls(text, e, big);
            while e < r.end && cls(text, e, big) == c2 {
                e = next(text, e);
            }
        } else {
            let e0 = e;
            while e < r.end && cls(text, e, big) == 0 {
                e = next(text, e);
            }
            if e == e0 {
                while s > r.start && cls(text, prev(text, s), big) == 0 {
                    s = prev(text, s);
                }
            }
        }
    }
    Some(Target {
        start: s,
        end: e,
        linewise: false,
    })
}

fn quote_object(buf: &TextBuffer, pos: usize, q: char, around: bool) -> Option<Target> {
    let text = buf.text();
    let r = buf.line_range(line_of(buf, pos));
    let line = &text[r.clone()];
    let mut quotes = Vec::new();
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if c == q && !escaped {
            quotes.push(r.start + i);
        }
        escaped = c == '\\' && !escaped;
    }
    let pairs = || quotes.as_chunks::<2>().0.iter().map(|&[a, b]| (a, b));
    let (a, b) = pairs()
        .find(|&(a, b)| a <= pos && pos <= b)
        .or_else(|| pairs().find(|&(a, _)| a > pos))?;
    if !around {
        return Some(Target {
            start: a + 1,
            end: b,
            linewise: false,
        });
    }
    let (mut s, mut e) = (a, b + 1);
    let e0 = e;
    while e < r.end && cls(text, e, false) == 0 {
        e = next(text, e);
    }
    if e == e0 {
        while s > r.start && cls(text, prev(text, s), false) == 0 {
            s = prev(text, s);
        }
    }
    Some(Target {
        start: s,
        end: e,
        linewise: false,
    })
}

fn bracket_object(
    buf: &TextBuffer,
    pos: usize,
    open: char,
    close: char,
    around: bool,
) -> Option<Target> {
    let text = buf.text();
    if pos >= text.len() {
        return None;
    }
    let here = next(text, pos);
    let mut depth = 0usize;
    let mut start = None;
    for (i, c) in text[..here].char_indices().rev() {
        if c == close && i != pos {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                start = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let s = start?;
    let inner = s + open.len_utf8();
    let mut depth = 0usize;
    let mut end = None;
    for (i, c) in text[inner..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                end = Some(inner + i);
                break;
            }
            depth -= 1;
        }
    }
    let e = end?;
    Some(if around {
        Target {
            start: s,
            end: e + close.len_utf8(),
            linewise: false,
        }
    } else {
        Target {
            start: inner,
            end: e,
            linewise: false,
        }
    })
}

fn paragraph_object(buf: &TextBuffer, pos: usize, around: bool) -> Target {
    let empty = |l: usize| buf.line_range(l).is_empty();
    let last = buf.line_count() - 1;
    let line = line_of(buf, pos);
    let kind = empty(line);
    let (mut l0, mut l1) = (line, line);
    while l0 > 0 && empty(l0 - 1) == kind {
        l0 -= 1;
    }
    while l1 < last && empty(l1 + 1) == kind {
        l1 += 1;
    }
    if around {
        let before = l1;
        while l1 < last && empty(l1 + 1) != kind {
            l1 += 1;
        }
        if l1 == before && !kind {
            while l0 > 0 && empty(l0 - 1) {
                l0 -= 1;
            }
        }
    }
    Target {
        start: buf.line_range(l0).start,
        end: buf.line_range(l1).start,
        linewise: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `keys` over `text` with the cursor at `|`, and gives the text
    /// back with the cursor marked the same way. `<Esc>`, `<CR>`, `<BS>`
    /// and `<C-x>` name the keys that are not characters; in insert mode
    /// characters are typed into the buffer the way the editor would.
    fn run_with(vim: &mut Vim, buf: &mut TextBuffer, keys: &str) {
        let mut rest = keys;
        while let Some(c) = rest.chars().next() {
            let key = if c == '<' && rest.contains('>') && rest.len() > 2 {
                let end = rest.find('>').unwrap();
                let name = &rest[1..end];
                let key = match name {
                    "Esc" => Some(Key::Esc),
                    "CR" => Some(Key::Enter),
                    "BS" => Some(Key::Backspace),
                    _ if name.starts_with("C-") => Some(Key::Ctrl(name.chars().nth(2).unwrap())),
                    _ => None,
                };
                match key {
                    Some(key) => {
                        rest = &rest[end + 1..];
                        key
                    }
                    None => {
                        rest = &rest[1..];
                        Key::Char(c)
                    }
                }
            } else {
                rest = &rest[c.len_utf8()..];
                Key::Char(c)
            };
            let out = vim.key(buf, key, &mut NoClipboard);
            if !out.handled {
                match key {
                    Key::Char(c) => {
                        buf.insert_all(&c.to_string(), EditKind::Typing);
                    }
                    Key::Enter => {
                        buf.insert_all("\n", EditKind::Other);
                    }
                    Key::Backspace => {
                        buf.backspace();
                    }
                    _ => {}
                }
            }
        }
    }

    fn load(text: &str) -> TextBuffer {
        let at = text.find('|').expect("a cursor");
        let mut buf = TextBuffer::from_file(&text.replace('|', ""));
        buf.set_cursor(at, None);
        buf
    }

    fn show(vim: &Vim, buf: &TextBuffer) -> String {
        // Every cursor, last first so the offsets before it stay good: a
        // block is one selection a line, its insert a cursor a line.
        let mut out = buf.text().to_string();
        for sel in buf.cursors().sels.iter().rev() {
            if vim.visual() {
                out.insert(sel.range().end, ']');
                out.insert(sel.range().start, '[');
            } else {
                out.insert(sel.head, '|');
            }
        }
        out
    }

    fn run(text: &str, keys: &str) -> String {
        let mut vim = Vim::new();
        let mut buf = load(text);
        run_with(&mut vim, &mut buf, keys);
        show(&vim, &buf)
    }

    /// `j` and `k` keep their column in grapheme clusters, so a family
    /// emoji, a flag or an accent below counts as one column and the caret
    /// lands after it, not inside it (counting code points did).
    #[test]
    fn j_and_k_count_columns_in_grapheme_clusters() {
        let family = "\u{1f468}\u{200d}\u{1f469}";
        let flag = "\u{1f1eb}\u{1f1f7}";
        let accent = "e\u{301}";
        for c in [
            family,
            flag,
            accent,
            "\u{1100}\u{1161}\u{11a8}",
            "1\u{fe0f}\u{20e3}",
        ] {
            assert_eq!(
                run("ab|c\nx{C}yz".replace("{C}", c).as_str(), "j"),
                "abc\nx{C}|yz".replace("{C}", c),
                "{c:?}"
            );
            assert_eq!(
                run("abc\nx{C}|yz".replace("{C}", c).as_str(), "k"),
                "ab|c\nx{C}yz".replace("{C}", c),
                "{c:?}"
            );
            // A goal past the shorter line's end lands on its last
            // cluster's start, a cluster at the line's end included.
            assert_eq!(
                run("abc|d\nx{C}".replace("{C}", c).as_str(), "j"),
                "abcd\nx|{C}".replace("{C}", c),
                "{c:?}"
            );
            // And from a line starting with the cluster.
            assert_eq!(
                run("{C}|a\nxyz".replace("{C}", c).as_str(), "j"),
                "{C}a\nx|yz".replace("{C}", c),
                "{c:?}"
            );
        }
    }

    /// `w`, `e` and `b` treat an accented letter as one letter of its word
    /// and an emoji as one character: stepping by code point stopped on
    /// the combining mark, which `cls` calls punctuation.
    #[test]
    fn word_motions_step_over_grapheme_clusters() {
        assert_eq!(run("|cafe\u{301}! x", "w"), "cafe\u{301}|! x");
        assert_eq!(run("|cafe\u{301} x", "e"), "caf|e\u{301} x");
        assert_eq!(run("cafe\u{301} |x", "b"), "|cafe\u{301} x");
        assert_eq!(run("cafe\u{301}|! x", "b"), "|cafe\u{301}! x");
        let flag = "\u{1f1eb}\u{1f1f7}";
        assert_eq!(
            run(&format!("|{flag}{flag} x"), "w"),
            format!("{flag}{flag} |x")
        );
        assert_eq!(
            run(&format!("|{flag}{flag} x"), "e"),
            format!("{flag}|{flag} x")
        );
    }

    #[test]
    fn hjkl_stay_on_characters() {
        assert_eq!(run("|abc\nde", "l"), "a|bc\nde");
        assert_eq!(run("|abc\nde", "5l"), "ab|c\nde");
        assert_eq!(run("ab|c\nde", "j"), "abc\nd|e");
        assert_eq!(run("ab|c\nd\nxyz", "jj"), "abc\nd\nxy|z");
        assert_eq!(run("abc\nd|e", "kh"), "|abc\nde");
        assert_eq!(run("a|bc\n\nxyz", "$jj"), "abc\n\nxy|z");
    }

    #[test]
    fn word_motions() {
        assert_eq!(run("|foo bar.baz", "w"), "foo |bar.baz");
        assert_eq!(run("|foo bar.baz", "ww"), "foo bar|.baz");
        assert_eq!(run("|foo bar.baz", "2W"), "foo bar.ba|z");
        assert_eq!(run("foo bar.ba|z", "b"), "foo bar.|baz");
        assert_eq!(run("foo bar.ba|z", "B"), "foo |bar.baz");
        assert_eq!(run("|foo bar", "e"), "fo|o bar");
        assert_eq!(run("fo|o bar", "e"), "foo ba|r");
        assert_eq!(run("foo b|ar", "ge"), "fo|o bar");
        assert_eq!(run("|foo\n\nbar", "w"), "foo\n|\nbar");
        assert_eq!(run("foo\n\n|bar", "b"), "foo\n|\nbar");
    }

    #[test]
    fn line_and_document_motions() {
        assert_eq!(run("  a|bc", "0"), "|  abc");
        assert_eq!(run("  ab|c", "^"), "  |abc");
        assert_eq!(run("|abc", "$"), "ab|c");
        assert_eq!(run("|a\nb\n  c", "G"), "a\nb\n  |c");
        assert_eq!(run("a\nb\n  |c", "gg"), "|a\nb\n  c");
        assert_eq!(run("|a\nb\nc", "2G"), "a\n|b\nc");
        assert_eq!(run("|a\nb\nc", ":3<CR>"), "a\nb\n|c");
    }

    #[test]
    fn find_and_repeat() {
        assert_eq!(run("|a,b,c,d", "f,"), "a|,b,c,d");
        assert_eq!(run("|a,b,c,d", "f,;"), "a,b|,c,d");
        assert_eq!(run("|a,b,c,d", "2f,"), "a,b|,c,d");
        assert_eq!(run("|a,b,c,d", "t,;"), "a,|b,c,d");
        assert_eq!(run("a,b,c,|d", "F,,"), "a,b,c|,d");
        assert_eq!(run("a,b,c,|d", "T,"), "a,b,c,|d");
        assert_eq!(run("a,b,c|,d", "Tb"), "a,b|,c,d");
    }

    #[test]
    fn bracket_match_and_paragraphs() {
        assert_eq!(run("|f(a[1], b)", "%"), "f(a[1], b|)");
        assert_eq!(run("f(a[1], b|)", "%"), "f|(a[1], b)");
        assert_eq!(run("|a\nb\n\nc", "}"), "a\nb\n|\nc");
        assert_eq!(run("a\nb\n\n|c", "{"), "a\nb\n|\nc");
    }

    #[test]
    fn delete_with_motions() {
        assert_eq!(run("|foo bar", "dw"), "|bar");
        assert_eq!(run("foo |bar\nbaz", "dw"), "foo| \nbaz");
        assert_eq!(run("|foo bar baz", "d2w"), "|baz");
        assert_eq!(run("|foo bar baz", "2dw"), "|baz");
        assert_eq!(run("foo b|ar", "d$"), "foo |b");
        assert_eq!(run("foo b|ar", "D"), "foo |b");
        assert_eq!(run("foo b|ar", "d0"), "|ar");
        assert_eq!(run("a|bcd", "x"), "a|cd");
        assert_eq!(run("abc|d", "x"), "ab|c");
        assert_eq!(run("a|bcd", "3x"), "|a");
        assert_eq!(run("ab|cd", "X"), "a|cd");
        assert_eq!(run("|a,b", "df,"), "|b");
        assert_eq!(run("|a,b", "dt,"), "|,b");
        assert_eq!(run("|", "x"), "|");
        assert_eq!(run("a\n|\nb", "D"), "a\n|\nb");
    }

    #[test]
    fn delete_lines() {
        assert_eq!(run("a\n|b\nc", "dd"), "a\n|c");
        assert_eq!(run("a\nb\n|c", "dd"), "a\n|b");
        assert_eq!(run("|a", "dd"), "|");
        assert_eq!(run("|a\nb\nc", "2dd"), "|c");
        assert_eq!(run("|a\nb\nc", "dj"), "|c");
        assert_eq!(run("a\nb\n|c", "dk"), "|a");
        assert_eq!(run("a\n|b\nc", "dG"), "|a");
        assert_eq!(run("a\n|b\nc", "dgg"), "|c");
        assert_eq!(run("|a\nb\n\nc", "d}"), "|\nc");
    }

    #[test]
    fn change_and_insert() {
        assert_eq!(run("|foo bar", "cwxy<Esc>"), "x|y bar");
        assert_eq!(run("foo |bar baz", "cexy<Esc>"), "foo x|y baz");
        assert_eq!(run("  |foo\nbar", "ccx<Esc>"), "  |x\nbar");
        assert_eq!(run("a|bc", "sx<Esc>"), "a|xc");
        assert_eq!(run("a|bc", "Cx<Esc>"), "a|x");
        assert_eq!(run("a|bc", "ix<Esc>"), "a|xbc");
        assert_eq!(run("a|bc", "ax<Esc>"), "ab|xc");
        assert_eq!(run("  a|bc", "Ix<Esc>"), "  |xabc");
        assert_eq!(run("a|bc", "Ax<Esc>"), "abc|x");
        assert_eq!(run("  a|bc\nd", "ox<Esc>"), "  abc\n  |x\nd");
        assert_eq!(run("  a|bc\nd", "Ox<Esc>"), "  |x\n  abc\nd");
        assert_eq!(run("|a", "3ix<Esc>"), "xx|xa");
        assert_eq!(run("|", "ihello<Esc>"), "hell|o");
    }

    #[test]
    fn text_objects() {
        assert_eq!(run("foo b|ar baz", "diw"), "foo | baz");
        assert_eq!(run("foo b|ar baz", "daw"), "foo |baz");
        assert_eq!(run("foo ba|r", "daw"), "fo|o");
        assert_eq!(run("say \"he|llo\" now", "di\""), "say \"|\" now");
        assert_eq!(run("say \"he|llo\" now", "da\""), "say |now");
        assert_eq!(run("|say \"hello\"", "ci\"x<Esc>"), "say \"|x\"");
        assert_eq!(run("f(a, (b|), c)", "di("), "f(a, (|), c)");
        assert_eq!(run("f(a, (b|), c)", "da("), "f(a, |, c)");
        assert_eq!(run("f(a, (b), |c)", "dib"), "f(|)");
        assert_eq!(run("[[No|te]]", "ci[x<Esc>"), "[[|x]]");
        assert_eq!(run("a\n\nb|\nc\n\nd", "dip"), "a\n\n|\nd");
        assert_eq!(run("a\n\nb|\nc\n\nd", "dap"), "a\n\n|d");
    }

    #[test]
    fn yank_and_put() {
        assert_eq!(run("|foo bar", "yiwwP"), "foo fo|obar");
        assert_eq!(run("|foo bar", "yiwwp"), "foo bfo|oar");
        assert_eq!(run("|a\nb", "yyp"), "a\n|a\nb");
        assert_eq!(run("a\n|b", "yyp"), "a\nb\n|b");
        assert_eq!(run("a\n|b", "yyP"), "a\n|b\nb");
        assert_eq!(run("|a\nb", "ddp"), "b\n|a");
        assert_eq!(run("|ab", "xp"), "b|a");
        assert_eq!(run("|a\nb", "yy2p"), "a\n|a\na\nb");
        assert_eq!(run("|a b", "\"ayiww\"byiw0\"ap\"bp"), "aa|b b");
        // A yank survives a delete in register 0.
        assert_eq!(run("|a b", "yiwwdiw\"0P"), "a|a ");
        // The black hole register keeps the unnamed one.
        assert_eq!(run("|a b", "yiww\"_diwP"), "a|a ");
    }

    #[test]
    fn visual_modes() {
        assert_eq!(run("a|bcd", "vl"), "a[bc]d");
        assert_eq!(run("a|bcd", "vld"), "a|d");
        assert_eq!(run("ab|cd", "vhhd"), "|d");
        assert_eq!(run("a\n|b\nc", "Vd"), "a\n|c");
        assert_eq!(run("|a\nb\nc", "Vjd"), "|c");
        assert_eq!(run("|foo bar", "viwcx<Esc>"), "|x bar");
        assert_eq!(run("|foo bar", "veU"), "|FOO bar");
        assert_eq!(run("|foo bar", "wviwyP"), "foo ba|rbar");
        assert_eq!(run("|foo bar", "yiwwviwp"), "foo fo|o");
        assert_eq!(run("a|bcd", "vlo"), "a[bc]d");
        assert_eq!(run("a|bcd", "vloh"), "[abc]d");
        assert_eq!(run("a|bcd", "v<Esc>"), "a|bcd");
        assert_eq!(run("a|bc\nd", "vlrx"), "a|xx\nd");
        assert_eq!(run("a\n|b\nc", "Vj>"), "a\n\t|b\n\tc");
    }

    #[test]
    fn a_mouse_selection_is_a_visual_one() {
        let mut vim = Vim::new();
        let mut buf = TextBuffer::from_file("hello world");
        buf.set_cursor(5, Some(0));
        run_with(&mut vim, &mut buf, "d");
        assert_eq!(show(&vim, &buf), "| world");
    }

    #[test]
    fn replace_join_case_indent() {
        assert_eq!(run("a|bc", "rx"), "a|xc");
        assert_eq!(run("a|bcd", "2rx"), "ax|xd");
        assert_eq!(run("ab|c", "2rx"), "ab|c");
        assert_eq!(run("|a\n  b\nc", "J"), "a| b\nc");
        assert_eq!(run("|a\n  b\nc", "3J"), "a b| c");
        assert_eq!(run("|aBc", "~~"), "Ab|c");
        assert_eq!(run("|foo bar", "gUiw"), "|FOO bar");
        assert_eq!(run("FOO |BAR", "guu"), "|foo bar");
        assert_eq!(run("|a\nb", ">>"), "\t|a\nb");
        assert_eq!(run("|a\nb", ">j"), "\t|a\n\tb");
        assert_eq!(run("\t|a", "<<"), "|a");
        let mut vim = Vim::new();
        vim.use_tab = false;
        vim.tab_size = 2;
        let mut buf = load("|a");
        run_with(&mut vim, &mut buf, ">>");
        assert_eq!(show(&vim, &buf), "  |a");
    }

    #[test]
    fn undo_takes_a_whole_command() {
        assert_eq!(run("|foo bar", "cwxyz<Esc>u"), "|foo bar");
        assert_eq!(run("|foo bar", "dwu"), "|foo bar");
        assert_eq!(run("|a\nb", "ox<Esc>u"), "|a\nb");
        assert_eq!(run("|foo bar", "dwu<C-r>"), "|bar");
        assert_eq!(run("|a b c", "dwdwuu"), "|a b c");
        assert_eq!(run("|a", "3ix<Esc>u"), "|a");
    }

    #[test]
    fn dot_repeats_the_last_change() {
        assert_eq!(run("|a b c d", "dw."), "|c d");
        assert_eq!(run("|a b c", "cwx<Esc>w."), "x |x c");
        assert_eq!(run("|a\nb\nc", "dd."), "|c");
        assert_eq!(run("|a\nb", "A!<Esc>j."), "a!\nb|!");
        assert_eq!(run("|abc", "x.."), "|");
        assert_eq!(run("|a\nb", "ox<Esc>."), "a\nx\n|x\nb");
        // One undo step for one repeat.
        assert_eq!(run("|a b c", "cwx<Esc>w.u"), "x |b c");
        // A motion in between is not a change.
        assert_eq!(run("|a b c d", "dww."), "b |d");
    }

    #[test]
    fn search() {
        assert_eq!(run("|one two one two", "/two<CR>"), "one |two one two");
        assert_eq!(run("|one two one two", "/two<CR>n"), "one two one |two");
        assert_eq!(run("|one two one two", "/two<CR>nn"), "one |two one two");
        assert_eq!(run("|one two one two", "/two<CR>nN"), "one |two one two");
        assert_eq!(run("one two one |two", "?one<CR>"), "one two |one two");
        assert_eq!(run("|one Two", "/two<CR>"), "one |Two");
        assert_eq!(run("|one two", "/Two<CR>"), "|one two");
        assert_eq!(run("|one two one", "*"), "one two |one");
        assert_eq!(run("one two |one", "#"), "|one two one");
        assert_eq!(run("|a b c", "d/c<CR>"), "|c");
        assert_eq!(run("|one two", "/tx<BS>wo<CR>"), "one |two");
        assert_eq!(run("|one two", "/two<Esc>x"), "|ne two");
        // An invalid pattern is searched for as it stands.
        assert_eq!(run("|a (b", "/(b<CR>"), "a |(b");
    }

    #[test]
    fn escape_cancels_what_is_pending() {
        assert_eq!(run("|a b", "d<Esc>w"), "a |b");
        assert_eq!(run("|a b", "2<Esc>x"), "| b");
        assert_eq!(run("|abc", "dzx"), "|bc");
    }

    #[test]
    fn views() {
        let mut vim = Vim::new();
        let mut buf = load("|a");
        let mut out = Outcome::default();
        for c in "zz".chars() {
            out = vim.key(&mut buf, Key::Char(c), &mut NoClipboard);
        }
        assert_eq!(out.view, Some(View::Center));
        assert!(!out.edited);
        let out = vim.key(&mut buf, Key::Char('x'), &mut NoClipboard);
        assert!(out.edited && out.handled);
        vim.key(&mut buf, Key::Char('i'), &mut NoClipboard);
        let out = vim.key(&mut buf, Key::Char('q'), &mut NoClipboard);
        assert!(!out.handled, "insert mode leaves typing to the editor");
        assert_eq!(vim.mode(), Mode::Insert);
    }

    #[test]
    fn multibyte_text() {
        assert_eq!(run("|é日本 x", "x"), "|日本 x");
        assert_eq!(run("|é日本 x", "dw"), "|x");
        assert_eq!(run("|é日本 x", "$"), "é日本 |x");
        assert_eq!(run("é日|本", "ix<Esc>"), "é日|x本");
        assert_eq!(run("|äb", "~"), "Ä|b");
    }

    #[test]
    fn the_clipboard_registers() {
        struct Clip(String);
        impl Host for Clip {
            fn clipboard(&mut self) -> Option<String> {
                Some(self.0.clone())
            }
            fn set_clipboard(&mut self, text: &str) {
                self.0 = text.to_string();
            }
        }
        let mut clip = Clip("zz".to_string());
        let mut vim = Vim::new();
        let mut buf = load("|foo bar");
        for c in "\"+p".chars() {
            vim.key(&mut buf, Key::Char(c), &mut clip);
        }
        assert_eq!(show(&vim, &buf), "fz|zoo bar");
        for c in "\"+yy".chars() {
            vim.key(&mut buf, Key::Char(c), &mut clip);
        }
        assert_eq!(clip.0, "fzzoo bar\n");
    }

    #[test]
    fn marks_set_and_jump() {
        assert_eq!(run("  ab|c\nx\ny", "maG`a"), "  ab|c\nx\ny");
        assert_eq!(run("  ab|c\nx\ny", "maG'a"), "  |abc\nx\ny");
        // A count does nothing to either.
        assert_eq!(run("  ab|c\nx\ny", "maG3`a"), "  ab|c\nx\ny");
        // An unset mark goes nowhere, and takes its operator with it.
        assert_eq!(run("|abc\nd", "j`b"), "abc\n|d");
        assert_eq!(run("|abc\nd", "d'bx"), "|bc\nd");
        // Upper case, digits and `_` are marks too; other names are not.
        assert_eq!(run("a|bc\nd", "mAjm1m_k0`A"), "a|bc\nd");
        assert_eq!(run("a|bc\nd", "m1j`1"), "a|bc\nd");
        assert_eq!(run("a|bc\nd", "m_j`_"), "a|bc\nd");
        assert_eq!(run("a|bc\nd", "m\"j`\""), "abc\n|d");
        // Setting a mark again moves it.
        assert_eq!(run("|abc", "mallma0`a"), "ab|c");
        assert_eq!(run("é|日本", "ma0`a"), "é|日本");
    }

    #[test]
    fn marks_as_motions_for_operators() {
        assert_eq!(run("a\n|b\nc\nd", "majjd'a"), "|a");
        assert_eq!(run("a\n|b\nc\nd", "jmakd'a"), "a\n|d");
        assert_eq!(run("|foo bar baz", "wwmaggd`a"), "|baz");
        assert_eq!(run("foo |bar baz", "mawy`aP"), "foo bar| bar baz");
        assert_eq!(run("foo |bar baz", "mawc`ax<Esc>"), "foo |xbaz");
        assert_eq!(run("|foo bar", "wma0gU`a"), "|FOO bar");
        // codemirror-vim keeps `` ` `` exclusive to the very character,
        // even when it is the start of a line.
        assert_eq!(run("|ab\ncd", "jmakd`a"), "|cd");
        // A mark at the start of the lines deleted stays at their place,
        // and a repeat goes to it again.
        assert_eq!(run("|a\nb\nc\nd", "majd'aj."), "|");
        // One the deletion spans is gone, and the repeat with it.
        assert_eq!(run("a\nb\n|c\nd\ne", "maGd'akk."), "|a\nb");
    }

    #[test]
    fn marks_in_visual_mode() {
        assert_eq!(run("|abc def", "wmabv`ad"), "|ef");
        assert_eq!(run("a\nb\n|c", "maggV'ad"), "|");
        // `m` in visual mode marks the moving end.
        assert_eq!(run("a|bc", "vlma<Esc>0`a"), "ab|c");
    }

    #[test]
    fn the_visual_marks() {
        assert_eq!(run("a|bcdef", "vll<Esc>0`>"), "abc|def");
        assert_eq!(run("a|bcdef", "vll<Esc>$`<"), "a|bcdef");
        // Backwards: still the start and the end.
        assert_eq!(run("abc|def", "vhh<Esc>0`>"), "abc|def");
        assert_eq!(run("a\nb|c\nd", "Vj<Esc>gg`>"), "a\nbc\n|d");
        assert_eq!(run("  a\nb|c\nd", "Vk<Esc>G'<"), "  |a\nbc\nd");
        // A mouse selection sets them as well.
        let mut vim = Vim::new();
        let mut buf = TextBuffer::from_file("hello world");
        buf.set_cursor(5, Some(1));
        run_with(&mut vim, &mut buf, "<Esc>`<");
        assert_eq!(show(&vim, &buf), "h|ello world");
        run_with(&mut vim, &mut buf, "`>");
        assert_eq!(show(&vim, &buf), "hell|o world");
        // Before any selection there are none.
        assert_eq!(run("a|b", "`<"), "a|b");
    }

    #[test]
    fn the_previous_jump_position() {
        assert_eq!(run("a|b\nc\nd", "G``"), "a|b\nc\nd");
        assert_eq!(run("  a|b\nc\nd", "G''"), "  |ab\nc\nd");
        // Back and forth.
        assert_eq!(run("a|b\nc\nd", "G````"), "ab\nc\n|d");
        assert_eq!(run("a|b\nc\nd", "G``````"), "a|b\nc\nd");
        // With no jump yet, the start of the note.
        assert_eq!(run("a\nb|c", "``"), "|a\nbc");
        // Plain motions are not jumps; searches, `%`, `{`, `}` and marks are.
        assert_eq!(run("a\n|b\nc", "j``"), "|a\nb\nc");
        assert_eq!(run("|one two\nthree", "/three<CR>``"), "|one two\nthree");
        assert_eq!(run("|(a)", "%``"), "|(a)");
        assert_eq!(run("|a\nb\n\nc", "}``"), "|a\nb\n\nc");
        assert_eq!(run("a|b\nc", "jmagg`a``"), "|ab\nc");
        // `*` jumps from where it was, not from its word's start.
        assert_eq!(run("o|ne two one", "*``"), "o|ne two one");
        // `:3` is not a jump.
        assert_eq!(run("a\n|b\nc", ":3<CR>``"), "|a\nb\nc");
        // As an operator's motion.
        assert_eq!(run("a\n|b\nc", "Gd''"), "|a");
    }

    #[test]
    fn the_jump_list() {
        assert_eq!(run("|a\nb\nc", "G<C-o>"), "|a\nb\nc");
        assert_eq!(run("|a\nb\nc", "G<C-o><C-i>"), "a\nb\n|c");
        assert_eq!(run("|a\nb\nc\n\nd", "}G<C-o><C-o>"), "|a\nb\nc\n\nd");
        assert_eq!(run("|a\nb\nc\n\nd", "}G2<C-o>"), "|a\nb\nc\n\nd");
        assert_eq!(run("|a\nb\nc\n\nd", "}G2<C-o><C-i>"), "a\nb\nc\n|\nd");
        // Nothing to go back to.
        assert_eq!(run("a\n|b", "<C-o>"), "a\n|b");
        // Visual mode keeps its selection.
        assert_eq!(run("|ab\nc", "Gvgg<C-o>"), "[ab\nc]");
        // A jump whose text was deleted is passed over.
        assert_eq!(run("|abc d\nef", "lG<C-o>0dw<C-o>"), "|d\nef");
        assert_eq!(run("|abc d\nef", "lG<C-o>0dw<C-o><C-i>"), "d\n|ef");
    }

    #[test]
    fn the_last_change_mark() {
        assert_eq!(run("abc\nde|f", "xgg`."), "abc\nd|e");
        assert_eq!(run("|abc\nd", "Axy<Esc>G`."), "abcx|y\nd");
        assert_eq!(run("|abc\nd", "Axy<Esc>G'."), "|abcxy\nd");
        // An undo is a change too.
        assert_eq!(run("ab|c\nd", "xGu`."), "ab|c\nd");
        // Before any change, the start.
        assert_eq!(run("a\n|b", "`."), "|a\nb");
        assert_eq!(run("a\n|b", "m.gg`."), "|a\nb");
    }

    #[test]
    fn marks_move_with_the_text() {
        // Text typed before a mark moves it; after it, does not.
        assert_eq!(run("ab|c\nd", "maggIxy<Esc>`a"), "xyab|c\nd");
        assert_eq!(run("ab|c\nd", "maGAxy<Esc>`a"), "ab|c\ndxy");
        assert_eq!(run("a\nb|c", "maggOx<Esc>`a"), "x\na\nb|c");
        // Text typed at the mark goes after it, as a CodeMirror bookmark.
        assert_eq!(run("ab|c", "maixy<Esc>`a"), "ab|xyc");
        // A paste and a join move it too.
        assert_eq!(run("|a\nb\ncd", "G$maggyyP`a"), "a\na\nb\nc|d");
        assert_eq!(run("|a\nbc", "jlmaggJ`a"), "a b|c");
        assert_eq!(run("|a\nbc", "jlmagg>j`a"), "\ta\n\tb|c");
        assert_eq!(run("|\ta\n\tbc", "jllmagg<j`a"), "a\nb|c");
        // An undo moves it back.
        assert_eq!(run("ab|c", "ma0ixy<Esc>u$`a"), "ab|c");
    }

    #[test]
    fn a_deleted_mark_is_gone() {
        // A deletion that spans the mark takes it.
        assert_eq!(run("a|bc d", "ma0dw`a"), "|d");
        assert_eq!(run("a|bc d", "ma0dwx`a"), "|");
        assert_eq!(run("a\nb|c\nd", "maddgg`a"), "|a\nd");
        // Undo brings the text back, not the mark.
        assert_eq!(run("a|bc d", "ma0dwu$`a"), "abc |d");
        // One at the deletion's start stays there; one at its end moves up.
        assert_eq!(run("|abc de f", "madw$`a"), "|de f");
        assert_eq!(run("abc |def", "ma0dw$`a"), "|def");
        assert_eq!(run("a\n|b\nc", "maddk`a"), "a\n|c");
        // Setting it again brings it back.
        assert_eq!(run("a|bc d", "ma0dwma$`a"), "|d");
    }

    #[test]
    fn next_and_previous_mark() {
        assert_eq!(run("|a b c d", "wmawwmb0]`"), "a |b c d");
        assert_eq!(run("|a b c d", "wmawwmb0]`]`"), "a b c |d");
        assert_eq!(run("|a b c d", "wmawwmb02]`"), "a b c |d");
        assert_eq!(run("|a b c d", "wmawwmb$[`"), "a |b c d");
        assert_eq!(run("|a b c d", "wmawwmb0]`]`]`"), "a b c |d");
        // Only lower-case marks count.
        assert_eq!(run("|a b c d", "wmAwwmb0]`"), "a b c |d");
        // Linewise: the next line with a mark, at its first non-blank.
        assert_eq!(run("|x\n  y\nz", "jmajmbgg]'"), "x\n  |y\nz");
        assert_eq!(run("|x\n  y\nz", "jmajmbgg]']'"), "x\n  y\n|z");
        assert_eq!(run("x\n  y\n|z", "majjmbG['"), "x\n  y\n|z");
        assert_eq!(run("|x\n  y\nz", "jmaG['"), "x\n  |y\nz");
        // With none, the line's first non-blank.
        assert_eq!(run("  a|b", "]'"), "  |ab");
        assert_eq!(run("a|b", "]`"), "a|b");
        // As a motion for an operator.
        assert_eq!(run("|a b c", "wwma0d]`"), "|c");
        assert_eq!(run("|x\ny\nz", "jjmaggd]'"), "|");
    }

    #[test]
    fn delmarks() {
        assert_eq!(run("|ab", "ma$:delm a<CR>`a"), "a|b");
        assert_eq!(run("|ab", "ma$:delmarks a<CR>`a"), "a|b");
        assert_eq!(run("|abc", "malmb$:delm a-b<CR>`a`b"), "ab|c");
        assert_eq!(run("|abc", "malmb$:delm ab<CR>`b"), "ab|c");
        // Arguments stop at the first that is not a letter or a range.
        assert_eq!(run("|abc", "ma$:delm 1 a<CR>`a"), "|abc");
        assert_eq!(run("|abc", "ma$:delm b-a<CR>`a"), "|abc");
        assert_eq!(run("|abc", "ma$:delm a-B<CR>`a"), "|abc");
        // `:del` is not enough of the name.
        assert_eq!(run("|abc", "ma$:del a<CR>`a"), "|abc");
    }

    #[test]
    fn marks_belong_to_the_buffer() {
        let mut vim = Vim::new();
        let mut one = load("a|bc");
        let mut two = load("|xyz");
        run_with(&mut vim, &mut one, "ma0");
        run_with(&mut vim, &mut two, "`a");
        assert_eq!(show(&vim, &two), "|xyz");
        run_with(&mut vim, &mut two, "llma0");
        run_with(&mut vim, &mut one, "`a");
        assert_eq!(show(&vim, &one), "a|bc");
        run_with(&mut vim, &mut two, "`a");
        assert_eq!(show(&vim, &two), "xy|z");
        // Another file loaded into the buffer starts with none.
        one.load("abc");
        one.set_cursor(0, None);
        vim.reset();
        run_with(&mut vim, &mut one, "l`a");
        assert_eq!(show(&vim, &one), "a|bc");
        run_with(&mut vim, &mut one, "``");
        assert_eq!(show(&vim, &one), "|abc");
    }

    #[test]
    fn marks_follow_edits_vim_did_not_make() {
        let mut vim = Vim::new();
        let mut buf = load("abc d|ef");
        run_with(&mut vim, &mut buf, "ma0");
        // The app's own commands, and the file changing on disk.
        buf.edit(0..0, "> ", EditKind::Other);
        buf.edit_many(vec![(2..3, String::new())], 0, None);
        assert!(buf.absorb_file("# t\n> bc def"));
        run_with(&mut vim, &mut buf, "`a");
        assert_eq!(show(&vim, &buf), "# t\n> bc d|ef");
        assert!(buf.absorb_file("# t\n> bc g"));
        run_with(&mut vim, &mut buf, "0`a");
        assert_eq!(show(&vim, &buf), "# t\n|> bc g");
    }

    // ----- visual block mode ---------------------------------------------------
    //
    // The cases with digits and `hello world` are codemirror-vim's own
    // (`test/vim_test.js`), with its results.

    #[test]
    fn ctrl_v_starts_and_leaves_a_block() {
        assert_eq!(run("a|bcd\nefgh", "<C-v>"), "a[b]cd\nefgh");
        assert_eq!(run("a|bcd\nefgh", "<C-q>"), "a[b]cd\nefgh");
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl"), "a[bc]d\ne[fg]h");
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<C-v>"), "abcd\nef|gh");
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<Esc>"), "abcd\nef|gh");
        assert_eq!(run("|123456", "<C-v>3l<Esc>"), "123|456");
        let mut vim = Vim::new();
        let mut buf = load("a|bcd\nefgh");
        run_with(&mut vim, &mut buf, "<C-v>j");
        assert_eq!(vim.mode(), Mode::VisualBlock);
        assert_eq!(buf.cursor_count(), 2);
        // The block cursor is on the moving corner, and the view follows it.
        assert_eq!(vim.block_cursor(&buf), Some(6));
        assert_eq!(line_of(&buf, buf.head), 1);
        run_with(&mut vim, &mut buf, "<Esc>");
        assert_eq!(vim.mode(), Mode::Normal);
        assert_eq!(buf.cursor_count(), 1);
        // An operator waiting for its motion is cancelled, not given one.
        assert_eq!(run("a|bcd\nefgh", "d<C-v>"), "a|bcd\nefgh");
    }

    #[test]
    fn a_block_switches_with_the_other_visual_modes() {
        let text = "12345\n6|7891\nabcde";
        assert_eq!(run(text, "<C-v>jlv"), "12345\n6[7891\nabc]de");
        assert_eq!(run(text, "<C-v>jlv<C-v>"), "12345\n6[78]91\na[bc]de");
        assert_eq!(run(text, "<C-v>jlV"), "12345\n[67891\nabcde]");
        assert_eq!(run(text, "vjl<C-v>"), "12345\n6[78]91\na[bc]de");
        assert_eq!(run(text, "Vjl<C-v>"), "12345\n6[78]91\na[bc]de");
        assert_eq!(run(text, "<C-v>jlvv"), "12345\n67891\nab|cde");
        let mut vim = Vim::new();
        let mut buf = load(text);
        run_with(&mut vim, &mut buf, "<C-v>jlv");
        assert_eq!((vim.mode(), buf.cursor_count()), (Mode::Visual, 1));
    }

    #[test]
    fn a_block_follows_the_motions() {
        // Around the fixed corner.
        let text = "12345\n67|891\nabcde";
        assert_eq!(run(text, "<C-v>2lk"), "12[345]\n67[891]\nabcde");
        assert_eq!(run(text, "<C-v>2lk4h"), "[123]45\n[678]91\nabcde");
        assert_eq!(run(text, "<C-v>2lk4hjj"), "12345\n[678]91\n[abc]de");
        assert_eq!(run(text, "<C-v>2lk4hjj4l"), "12345\n67[891]\nab[cde]");
        // Counts.
        assert_eq!(
            run("|abcd\nefgh\nijkl\nmnop", "<C-v>2j3l"),
            "[abcd]\n[efgh]\n[ijkl]\nmnop"
        );
        // Words.
        let text = "|one two\nthree four\nfive six";
        assert_eq!(run(text, "<C-v>jw"), "[one two]\n[three f]our\nfive six");
        assert_eq!(run(text, "<C-v>je"), "[one t]wo\n[three] four\nfive six");
        assert_eq!(run(text, "<C-v>jwb"), "[o]ne two\n[t]hree four\nfive six");
        assert_eq!(run(text, "<C-v>j2e"), "[one two]\n[three four]\nfive six");
        // The line's ends and the note's.
        let text = "  ab|cd\n  efgh\n  ijkl";
        assert_eq!(run(text, "<C-v>j0"), "[  abc]d\n[  efg]h\n  ijkl");
        assert_eq!(run(text, "<C-v>j^"), "  [abc]d\n  [efg]h\n  ijkl");
        assert_eq!(run(text, "<C-v>G"), "  [abc]d\n  [efg]h\n  [ijk]l");
        assert_eq!(
            run("  abcd\n  efgh\n  ij|kl", "<C-v>gg"),
            "  [abc]d\n  [efg]h\n  [ijk]l"
        );
        assert_eq!(run(text, "<C-v>2G"), "  [abc]d\n  [efg]h\n  ijkl");
    }

    #[test]
    fn dollar_makes_the_block_ragged() {
        assert_eq!(run("|123\n45\n6", "<C-v>G$"), "[123]\n[45]\n[6]");
        assert_eq!(run("a|bc\ndefgh\nij", "<C-v>$jj"), "a[bc]\nd[efgh]\ni[j]");
        assert_eq!(run("a|bc\ndefgh\nij", "<C-v>jj$"), "a[bc]\nd[efgh]\ni[j]");
        // A motion along the line from there is a column again.
        assert_eq!(run("|123\n45\n6", "<C-v>G$2kb"), "[1]23\n45\n6");
        assert_eq!(run("a|bc\ndefgh\nij", "<C-v>$jh"), "a[bc]\nd[efg]h\nij");
        // `d` takes each line to its end, and `A` writes at each end.
        assert_eq!(run("a|bc\ndefgh\nij", "<C-v>jj$d"), "|a\nd\ni");
        assert_eq!(
            run("a|bc\ndefgh\nij", "<C-v>jj$A!<Esc>"),
            "abc|!\ndefgh!\nij!"
        );
    }

    #[test]
    fn a_block_over_short_lines() {
        // A line that stops short of the block has nothing selected, and
        // the column comes back below it.
        let text = "123|456\n78\nabcdefg\nfoobar\n}\n";
        assert_eq!(
            run(text, "<C-v>jjj"),
            "123[4]56\n78[]\nabc[d]efg\nfoo[b]ar\n}\n"
        );
        assert_eq!(
            run(text, "<C-v>jjj3k"),
            "123[4]56\n78\nabcdefg\nfoobar\n}\n"
        );
        // The corner on a short line is at its end.
        assert_eq!(
            run(text, "<C-v>jjj3k5jk"),
            "1[234]56\n7[8]\na[bcd]efg\nf[oob]ar\n}[]\n"
        );
        let text = "12|3456\n78\nabcdefg\nfoobar";
        assert_eq!(run(text, "<C-v>2j3l"), "12[3456]\n78[]\nab[cdef]g\nfoobar");
        assert_eq!(
            run(text, "<C-v>2j3l4h"),
            "1[23]456\n7[8]\na[bc]defg\nfoobar"
        );
        assert_eq!(
            run(text, "<C-v>2j3l4h2l"),
            "12[34]56\n78[]\nab[cd]efg\nfoobar"
        );
        assert_eq!(
            run("hello world\n{\nthis is\nspar|ta!", "<C-v>lkkd"),
            "hello world\n|{\ntis\nsa!"
        );
        assert_eq!(run("|1234\n5678\nabcdefg", "<C-v>ljj6ld"), "|\n\n");
        // An empty line in the middle.
        assert_eq!(run("a|bc\n\ndef", "<C-v>jjd"), "a|c\n\ndf");
    }

    #[test]
    fn o_and_capital_o_move_the_blocks_corners() {
        let text = "a|bcd\nefgh\nijkl\nmnop";
        // `o`: the opposite corner, so `h` now widens it at the top left.
        assert_eq!(run(text, "<C-v>3jllo"), "a[bcd]\ne[fgh]\ni[jkl]\nm[nop]");
        assert_eq!(run(text, "<C-v>3jlloh"), "[abcd]\n[efgh]\n[ijkl]\n[mnop]");
        assert_eq!(run(text, "<C-v>3jlloj"), "abcd\ne[fgh]\ni[jkl]\nm[nop]");
        // `O`: the other corner of the same line.
        assert_eq!(run(text, "<C-v>3jllOl"), "ab[cd]\nef[gh]\nij[kl]\nmn[op]");
        assert_eq!(run(text, "<C-v>3jllOk"), "a[bcd]\ne[fgh]\ni[jkl]\nmnop");
        assert_eq!(run(text, "<C-v>3jllOoj"), "abcd\ne[fgh]\ni[jkl]\nm[nop]");
        assert_eq!(run(text, "<C-v>3jllOol"), "a[bcd]\ne[fgh]\ni[jkl]\nm[nop]");
        assert_eq!(run(text, "<C-v>3jllOo3h"), "[ab]cd\n[ef]gh\n[ij]kl\n[mn]op");
        let mut vim = Vim::new();
        let mut buf = load(text);
        run_with(&mut vim, &mut buf, "<C-v>3jllo");
        assert_eq!(vim.block_cursor(&buf), Some(1));
        run_with(&mut vim, &mut buf, "O");
        assert_eq!(vim.block_cursor(&buf), Some(3));
        run_with(&mut vim, &mut buf, "o");
        assert_eq!(vim.block_cursor(&buf), Some(16));
    }

    #[test]
    fn delete_and_yank_a_block() {
        assert_eq!(run("1|234\n5678\nabcdefg", "<C-v>2jllld"), "|1\n5\nafg");
        assert_eq!(run("1|234\n5678\nabcdefg", "<C-v>2jlllx"), "|1\n5\nafg");
        assert_eq!(run("1|234\n5678\nabcdefg", "<C-v>2jld"), "1|4\n58\nadefg");
        // `D` and `X` take the lines from the block's left edge on.
        assert_eq!(run("1|234\n5678\nabcdefg", "<C-v>2jlD"), "|1\n5\na");
        assert_eq!(run("1|234\n5678\nabcdefg", "<C-v>2jlX"), "|1\n5\na");
        assert_eq!(
            run("|live\nme\nsome\nsugar", "<C-v>jx"),
            "|ive\ne\nsome\nsugar"
        );
        // `J` joins the block's lines.
        assert_eq!(run("a|b\ncd\nef", "<C-v>jJ"), "ab| cd\nef");
        // `y` leaves the cursor at the top left corner.
        assert_eq!(
            run("12345\n67|891\nabcde", "<C-v>2lky"),
            "12|345\n67891\nabcde"
        );
        assert_eq!(
            run("12345\n67|891\nabcde", "<C-v>hjy"),
            "12345\n6|7891\nabcde"
        );
    }

    #[test]
    fn change_a_block() {
        // What is typed shows on every line while it is typed.
        let text = "1|234\n5678\nabcdefg";
        assert_eq!(run(text, "<C-v>2jlllchello"), "1hello|\n5hello|\nahello|fg");
        assert_eq!(run(text, "<C-v>2jlllshello"), "1hello|\n5hello|\nahello|fg");
        // Escape leaves the first line's cursor, on its last character.
        assert_eq!(
            run(text, "<C-v>2jlllchello<Esc>"),
            "1hell|o\n5hello\nahellofg"
        );
        assert_eq!(run(text, "<C-v>2jlcfo<Esc>"), "1f|o4\n5fo8\nafodefg");
        // `C` changes to each line's end.
        assert_eq!(
            run("1hello\n5hello\nahe|llofg", "<C-v>2khCworld"),
            "1hworld|\n5hworld|\nahworld|"
        );
        // `S` and `R` change the block's lines whole.
        assert_eq!(run("1|234\n5678\nabc", "<C-v>jlSx<Esc>"), "|x\nabc");
        assert_eq!(run("1|234\n5678\nabc", "<C-v>jlRx<Esc>"), "|x\nabc");
        // A line that stops short of the block is typed into at its end.
        assert_eq!(run("ab|cd\nx\nefgh", "<C-v>jjcZ<Esc>"), "ab|Zd\nxZ\nefZh");
        // Backspace takes from every line too.
        assert_eq!(run("a|b\ncd", "<C-v>jcxy<BS>"), "ax|\ncx|");
    }

    #[test]
    fn replace_and_case_over_a_block() {
        assert_eq!(
            run("1234\n5678\nabc|defg", "<C-v>kkhhrl"),
            "1|lll\n5lll\nalllefg"
        );
        assert_eq!(
            run("1|lll\n5lll\nalllefg", "<C-v>ljr "),
            "1|  l\n5  l\nalllefg"
        );
        // A tab is replaced as the blanks it stands for.
        assert_eq!(run("|\t\tx", "<C-v>lrr"), "|rrrrrrrrx");
        assert_eq!(
            run("hello\nw|Orld\nabcde", "<C-v>llj~"),
            "hello\nw|oRLd\naBCDe"
        );
        assert_eq!(
            run("abcdef\nghijkl\nm|nopq\nfoo", "<C-v>kkhU"),
            "|ABcdef\nGHijkl\nMNopq\nfoo"
        );
        assert_eq!(run("AB|CD\nEFGH", "<C-v>jlu"), "AB|cd\nEFgh");
        assert_eq!(run("ab|cd\nefgh", "<C-v>jlgU"), "ab|CD\nefGH");
        assert_eq!(run("AB|CD\nEFGH", "<C-v>jlgu"), "AB|cd\nEFgh");
        assert_eq!(run("aB|cD\nEfGh", "<C-v>jlg~"), "aB|Cd\nEfgH");
        // A short line has nothing under the block.
        assert_eq!(run("ab|cd\nx\nefgh", "<C-v>jjlU"), "ab|CD\nx\nefGH");
    }

    #[test]
    fn indent_and_outdent_from_the_blocks_left_edge() {
        assert_eq!(run("a|bc\ndef", "<C-v>j>"), "a|\tbc\nd\tef");
        assert_eq!(run("a|bc\ndef", "<C-v>j2>"), "a|\t\tbc\nd\t\tef");
        assert_eq!(run("a|\tbc\nd\tef", "<C-v>j<"), "a|bc\ndef");
        assert_eq!(run("a|\t\tbc\nd\tef", "<C-v>j2<"), "a|bc\ndef");
        // Text at the edge stays.
        assert_eq!(run("a|bc\nd\tef", "<C-v>j<"), "a|bc\ndef");
        let mut vim = Vim::new();
        vim.use_tab = false;
        vim.tab_size = 2;
        let mut buf = load("a|bc\ndef");
        run_with(&mut vim, &mut buf, "<C-v>j>");
        assert_eq!(show(&vim, &buf), "a|  bc\nd  ef");
        // A whole unit of blanks, or what there is of one.
        let mut buf = load("a|   bc\nd ef");
        run_with(&mut vim, &mut buf, "<C-v>j<");
        assert_eq!(show(&vim, &buf), "a| bc\ndef");
    }

    #[test]
    fn insert_and_append_on_every_line_of_a_block() {
        let text = "|test\nme\nplease";
        assert_eq!(
            run(text, "<C-v>2jllIhello"),
            "hello|test\nhello|me\nhello|please"
        );
        assert_eq!(
            run(text, "<C-v>2jllIhello<Esc>"),
            "hell|otest\nhellome\nhelloplease"
        );
        // `A` after the block's last column, and at the end of a line that
        // stops before it: codemirror-vim fills nothing out.
        let text = "t|est\nme\nplease";
        assert_eq!(
            run(text, "<C-v>2jllAhello"),
            "testhello|\nmehello|\npleahello|se"
        );
        assert_eq!(
            run(text, "<C-v>2jllAhello<Esc>"),
            "testhell|o\nmehello\npleahellose"
        );
        // `I` on a line shorter than the block's left edge writes at its
        // end too.
        assert_eq!(run("ab|cd\nx\nefgh", "<C-v>jjIZ<Esc>"), "ab|Zcd\nxZ\nefZgh");
        // From a block made right to left.
        assert_eq!(
            run("012|34 l\n56789 l\nabcdefg", "<C-v>2j2hAA<Esc>"),
            "0123|A4 l\n5678A9 l\nabcdAefg"
        );
        assert_eq!(run("a|b\ncd", "<C-v>jIx<CR>y"), "ax\ny|b\ncx\ny|d");
    }

    #[test]
    fn a_block_register_is_put_as_a_block() {
        let text = "|hello\nworld\nfoo\nbar";
        assert_eq!(run(text, "<C-v>3jlyllp"), "hel|helo\nworwold\nfoofo\nbarba");
        assert_eq!(run(text, "<C-v>3jlyllP"), "he|hello\nwoworld\nfofoo\nbabar");
        // Lines too short are filled out with blanks.
        assert_eq!(
            run("|hello\nfoo\nbar", "<C-v>jjylllp"),
            "hell|ho\nfoo f\nbar b"
        );
        // A cut put back.
        assert_eq!(
            run("|cut\nand\npaste\nme", "<C-v>2jxP"),
            "|cut\nand\npaste\nme"
        );
        // A named register keeps the block.
        assert_eq!(
            run("|foobar\nhello\nworld", "<C-v>2j\"aylll\"ap"),
            "foob|far\nhellho\nworlwd"
        );
        // Past the last line the note grows.
        assert_eq!(
            run("|cut\nand\npaste\nme", "<C-v>2jlyGp"),
            "cut\nand\npaste\nm|cue\n an\n pa"
        );
        assert_eq!(run("|ab\ncd\n", "<C-v>jyGp"), "ab\ncd\n|a\nc");
        // A count repeats each line.
        assert_eq!(run("|ab\ncd", "<C-v>jy2P"), "|aaab\ncccd");
        // A line the block had nothing of is one blank.
        assert_eq!(run("ab|c\nd\nefg", "<C-v>jjy0P"), "|cabc\n d\ngefg");
        // `Y` yanks from the block's left edge to each line's end.
        assert_eq!(run("a|bc\nde", "<C-v>jYP"), "a|bcbc\ndee");
        // A delete is a block too, and register 0 keeps the yank.
        assert_eq!(run("|ab\ncd", "<C-v>jdp"), "b|a\ndc");
        assert_eq!(run("|ab\ncd", "<C-v>jyl<C-v>jd\"0P"), "|aa\ncc");
        // Another yank is put its own way again.
        assert_eq!(run("|ab\ncd", "<C-v>jyyyp"), "ab\n|ab\ncd");
        assert_eq!(run("|ab cd\nef", "<C-v>jyyiwP"), "a|bab cd\nef");
    }

    #[test]
    fn p_over_a_block_and_a_block_over_a_selection() {
        // Any register over a block: the block goes and the text is put
        // at its top left corner.
        assert_eq!(
            run("|hello\nworld\nfoo\nbar", "v4ly<C-v>3jp"),
            "|helloello\norld\noo\nar"
        );
        assert_eq!(run("|ab\ncd\nxy", "jjyyggl<C-v>jp"), "|a\nxy\n\nc\nxy");
        // A block over a block.
        assert_eq!(run("|abcd\nefgh", "<C-v>jyll<C-v>jlp"), "ab|a\nefe");
        // A block over a charwise and a linewise selection.
        assert_eq!(run("|abcd\nefgh", "<C-v>jyllvlp"), "ab|a\nefegh");
        assert_eq!(run("|ab\ncd\nxyz\n12", "<C-v>jyjjVp"), "ab\ncd\n|a\nc12");
        // What was there is the unnamed register's now.
        assert_eq!(run("|abcd\nefgh", "<C-v>jyll<C-v>jlp$p"), "aba|cd\ngh\nefe");
    }

    #[test]
    fn gv_selects_the_last_selection_again() {
        // In its mode: a block is a block again.
        let text = "123456\nfo|o\nbar";
        assert_eq!(run(text, "<C-v>kh<C-v>jjvlgv"), "1[23]456\nf[oo]\nbar");
        // From visual mode the two change places.
        assert_eq!(run(text, "<C-v>kh<C-v>jjvlgvgv"), "123456\nfoo\nb[ar]");
        assert_eq!(run("a|bcd\nefgh", "vl<Esc>gv"), "a[bc]d\nefgh");
        assert_eq!(run("a|bcd\nefgh", "Vj<Esc>gggv"), "[abcd\nefgh]");
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<Esc>gggv"), "a[bc]d\ne[fg]h");
        // After an operator: the same lines and columns of the new text.
        assert_eq!(run("123456\nf|oo\nbar", "v<C-v>jdgv"), "123456\nf[o]\nb[r]");
        assert_eq!(
            run(
                "012|34 line 1\n56789 line 2\nabcdefg line 3\nline 4",
                "<C-v>2j2hAA<Esc>gvxgv"
            ),
            "0[A4 ]line 1\n5[A9 ]line 2\na[Aef]g line 3\nline 4"
        );
        // The ends move with the text typed since.
        assert_eq!(
            run("12|34\n5678\nabcdefg\nxyz", "<C-v>2jlI+-<Esc>jjjgv"),
            "12[+-34]\n56[+-78]\nab[+-cd]efg\nxyz"
        );
        // None yet, or its text gone: nothing happens.
        assert_eq!(run("a|bcd", "gv"), "a|bcd");
        assert_eq!(run("ab\nc|d\nef", "vl<Esc>ggdGgv"), "|");
        // It is the selection's corners, not the `<` and `>` marks.
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<Esc>ggm<gv"), "a[bc]d\ne[fg]h");
    }

    #[test]
    fn a_block_counts_characters_not_cells() {
        // A tab, a wide character and an emoji sequence are one column
        // each, as in codemirror-vim, where a column is a character.
        assert_eq!(run("|a\tb\nxyz", "<C-v>jl"), "[a\t]b\n[xy]z");
        assert_eq!(run("|日本語\nabc", "<C-v>jl"), "[日本]語\n[ab]c");
        assert_eq!(run("|日本語\nabc", "<C-v>jld"), "|語\nc");
        let family = "\u{1f468}\u{200d}\u{1f469}";
        assert_eq!(
            run(&format!("|x{family}y\nabc"), "<C-v>jl"),
            format!("[x{family}]y\n[ab]c")
        );
        // `r` writes a character for each code point, as it does in
        // codemirror-vim.
        assert_eq!(run(&format!("abc\nx|{family}y"), "<C-v>krz"), "a|zc\nxzzzy");
        assert_eq!(run("a|e\u{301}c\nxyz", "<C-v>jd"), "a|c\nxz");
    }

    #[test]
    fn a_block_operation_is_one_undo_step() {
        let text = "a|bcd\nefgh\nijkl";
        for keys in [
            "<C-v>jld",
            "<C-v>jlD",
            "<C-v>jlcxy<Esc>",
            "<C-v>jlCxy<Esc>",
            "<C-v>jlIxy<Esc>",
            "<C-v>jlAxy<Esc>",
            "<C-v>jlrz",
            "<C-v>jlU",
            "<C-v>jl~",
            "<C-v>jl>",
            "<C-v>jly$p",
            "<C-v>jlyGp",
            "<C-v>jlyjj<C-v>lp",
        ] {
            let mut vim = Vim::new();
            let mut buf = load(text);
            run_with(&mut vim, &mut buf, keys);
            assert_ne!(buf.text(), "abcd\nefgh\nijkl", "{keys}");
            run_with(&mut vim, &mut buf, "u");
            assert_eq!(buf.text(), "abcd\nefgh\nijkl", "{keys}");
            assert_eq!(buf.cursor_count(), 1, "{keys}");
            assert!(!buf.can_undo(), "{keys}");
            run_with(&mut vim, &mut buf, "<C-r>u");
            assert_eq!(buf.text(), "abcd\nefgh\nijkl", "{keys}");
        }
        assert_eq!(run(text, "<C-v>jldu"), "a|bcd\nefgh\nijkl");
        assert_eq!(run(text, "x<C-v>jldu"), "a|cd\nefgh\nijkl");
    }

    #[test]
    fn a_block_sets_the_visual_marks() {
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<Esc>gg`<"), "a|bcd\nefgh");
        assert_eq!(run("a|bcd\nefgh", "<C-v>jl<Esc>gg`>"), "abcd\nef|gh");
    }

    #[test]
    fn the_mouse_ends_a_block() {
        let mut vim = Vim::new();
        let mut buf = load("a|bcd\nefgh");
        run_with(&mut vim, &mut buf, "<C-v>jl");
        // A click.
        buf.set_cursor(8, None);
        assert_eq!(vim.block_cursor(&buf), Some(8));
        run_with(&mut vim, &mut buf, "x");
        assert_eq!(show(&vim, &buf), "abcd\nef|g");
        // A drag is a charwise selection.
        run_with(&mut vim, &mut buf, "gg<C-v>jl");
        buf.set_cursor(3, Some(0));
        run_with(&mut vim, &mut buf, "d");
        assert_eq!(show(&vim, &buf), "|d\nefg");
    }

    #[test]
    fn a_text_object_moves_both_corners_of_a_block() {
        // codemirror-vim's `textObjectManipulation` gives visual mode a new
        // anchor and head; the fixed corner's column has to follow.
        assert_eq!(run("foo b|ar baz", "<C-v>iw"), "foo [bar] baz");
        assert_eq!(run("foo b|ar baz", "<C-v>aw"), "foo [bar ]baz");
        assert_eq!(
            run("foo b|ar baz\nfoo bar baz", "<C-v>iwj"),
            "foo [bar] baz\nfoo [bar] baz"
        );
        assert_eq!(
            run("foo b|ar baz\nxxxxxxxxxxx", "<C-v>iwjd"),
            "foo | baz\nxxxxxxxx"
        );
        assert_eq!(run("a (b|c) d", "<C-v>i("), "a ([bc]) d");
    }

    #[test]
    fn a_block_does_not_start_from_a_stale_goal() {
        // `j` and `$` leave a goal that `dd` clears, as every operator
        // does: the block is one character, and `j` keeps `dd`'s column.
        assert_eq!(
            run("abcde|f\nab\nxyz\nabcdef", "jddj"),
            "abcdef\nxyz\n|abcdef"
        );
        assert_eq!(run("abcde|f\nab\nxyz", "jdd<C-v>"), "abcdef\n[x]yz");
        assert_eq!(run("abcde|f\nab\nxyz", "jdd<C-v>d"), "abcdef\n|yz");
        assert_eq!(run("abcde|f\nab\nxyz", "$jdd<C-v>"), "abcdef\n[x]yz");
        assert_eq!(run("abcde|f\nab\nxyz", "jddv<C-v>"), "abcdef\n[x]yz");
        // A good one is kept: `k` goes back to the column, and `$` then
        // `Ctrl-V` then `j` is ragged, as in codemirror-vim, whose `j`
        // reads `lastHPos`.
        assert_eq!(run("abcde|f\nab", "j<C-v>"), "abcdef\na[b]");
        assert_eq!(run("abcde|f\nab", "j<C-v>h"), "abcdef\n[ab]");
        assert_eq!(run("abcde|f\nab", "j<C-v>k"), "a[bcdef]\na[b]");
        assert_eq!(run("a|bc\ndefgh", "$<C-v>j"), "ab[c]\nde[fgh]");
        assert_eq!(run("a|bc\ndefgh", "v$<C-v>j"), "a[bc]\nd[efgh]");
    }

    #[test]
    fn h_and_l_from_a_corner_past_a_short_lines_end() {
        // codemirror-vim's corner is one past the last character there
        // (`clipCursorToContent` in visual mode), and `moveByCharacters`
        // counts from it: `h` steps onto the last character.
        let text = "abcd|ef\nab\nabcdef";
        assert_eq!(run(text, "<C-v>j"), "ab[cde]f\nab[]\nabcdef");
        assert_eq!(run(text, "<C-v>jh"), "a[bcde]f\na[b]\nabcdef");
        assert_eq!(run(text, "<C-v>j2h"), "[abcde]f\n[ab]\nabcdef");
        assert_eq!(run(text, "<C-v>j9h"), "[abcde]f\n[ab]\nabcdef");
        assert_eq!(run(text, "<C-v>jhj"), "a[bcde]f\na[b]\na[bcde]f");
        // `l` has nowhere to go, and the column `j` keeps is that one.
        assert_eq!(run(text, "<C-v>jl"), "ab[cde]f\nab[]\nabcdef");
        assert_eq!(run(text, "<C-v>jlj"), "ab[cde]f\nab[]\nab[cde]f");
        let text = "|abcdef\nab\nabcdef";
        assert_eq!(run(text, "<C-v>3lj"), "[abc]def\n[ab]\nabcdef");
        assert_eq!(run(text, "<C-v>3ljl"), "[abc]def\n[ab]\nabcdef");
        assert_eq!(run(text, "<C-v>3ljlj"), "[abc]def\n[ab]\n[abc]def");
        assert_eq!(run(text, "<C-v>3ljh"), "[ab]cdef\n[ab]\nabcdef");
        // After `$` it stays ragged.
        assert_eq!(run("a|bc\ndefgh\nij", "<C-v>$jjl"), "a[bc]\nd[efgh]\ni[j]");
    }

    #[test]
    fn the_paste_chord_pastes_into_the_prompt() {
        struct Clip;
        impl Host for Clip {
            fn clipboard(&mut self) -> Option<String> {
                Some("two\nthree".to_string())
            }
            fn set_clipboard(&mut self, _: &str) {}
        }
        let mut vim = Vim::new();
        let mut buf = load("|one two three");
        for key in [Key::Char('/'), Key::Ctrl('v')] {
            assert!(vim.key(&mut buf, key, &mut Clip).handled);
        }
        assert_eq!(vim.prompt().as_deref(), Some("/two"));
        assert_eq!(buf.text(), "one two three");
        vim.key(&mut buf, Key::Enter, &mut Clip);
        assert_eq!(show(&vim, &buf), "one |two three");
    }

    // ----- the goal column -------------------------------------------------

    #[test]
    fn a_command_that_is_not_a_motion_drops_the_goal_column() {
        // codemirror-vim's `j` and `k` read `lastHPos` only when the last
        // thing done was a vertical motion, `$` or `|`: an operator or an
        // action in between clears `lastMotion`, and they start again from
        // the cursor's column.
        let text = "abcde|f\nab\nabcdef";
        assert_eq!(run(text, "jj"), "abcdef\nab\nabcde|f");
        // Operators, a yank included.
        assert_eq!(run(text, "jxj"), "abcdef\na\n|abcdef");
        assert_eq!(run(text, "jyyj"), "abcdef\nab\na|bcdef");
        assert_eq!(run(text, "j>>j"), "abcdef\n\tab\na|bcdef");
        assert_eq!(run(text, "j~j"), "abcdef\naB\na|bcdef");
        assert_eq!(run(text, "$jyyj"), "abcdef\nab\na|bcdef");
        // Put, undo and redo, join, replace, repeat.
        assert_eq!(run(text, "yyjpj"), "abcdef\nab\nabcdef\n|abcdef");
        assert_eq!(run(text, "jxuj"), "abcdef\nab\na|bcdef");
        assert_eq!(run(text, "jxu<C-r>j"), "abcdef\na\n|abcdef");
        assert_eq!(
            run("abcde|f\nab\ncd\nabcdefgh", "jJj"),
            "abcdef\nab cd\nab|cdefgh"
        );
        assert_eq!(run(text, "jrxj"), "abcdef\nax\na|bcdef");
        assert_eq!(
            run("abcde|f\nab\nab\nabcdef", "xjj.j"),
            "abcde\nab\na\n|abcdef"
        );
        // Insert mode, however it was entered, and leaving it.
        assert_eq!(run(text, "jix<Esc>j"), "abcdef\naxb\na|bcdef");
        assert_eq!(run(text, "ji<Esc>j"), "abcdef\nab\n|abcdef");
        assert_eq!(run(text, "jox<Esc>j"), "abcdef\nab\nx\n|abcdef");
        // A mark being set, a visual mode starting.
        assert_eq!(run(text, "jmaj"), "abcdef\nab\na|bcdef");
        assert_eq!(run(text, "jvj"), "abcdef\na[b\nab]cdef");
        assert_eq!(run(text, "jVjd"), "|abcdef");
        // Motions that are not vertical always did.
        assert_eq!(
            run("abcde|f\nab\nxbcdef\nabcdef", "j/x<CR>j"),
            "abcdef\nab\nxbcdef\n|abcdef"
        );
        assert_eq!(run("abcde|f\nab\nabcdef", "jmak`aj"), "abcdef\nab\na|bcdef");
        // Escape and a count are not commands.
        assert_eq!(run(text, "j<Esc>j"), "abcdef\nab\nabcde|f");
        assert_eq!(run(text, "j1j"), "abcdef\nab\nabcde|f");
        // `|` sets the goal to its column, past the line's end too
        // (`moveToColumn`).
        assert_eq!(run("|ab\nabcdef", "5|j"), "ab\nabcd|ef");
    }

    #[test]
    fn a_cursor_moved_from_outside_drops_the_goal_column() {
        // A click: codemirror-vim resets `lastHPos` when the selection
        // changes outside a Vim command.
        let mut vim = Vim::new();
        let mut buf = load("abcde|f\nab\nabcdef\nabcdef");
        run_with(&mut vim, &mut buf, "j");
        assert_eq!(show(&vim, &buf), "abcdef\na|b\nabcdef\nabcdef");
        buf.set_cursor(7, None);
        run_with(&mut vim, &mut buf, "j");
        assert_eq!(show(&vim, &buf), "abcdef\nab\n|abcdef\nabcdef");
        // A macro's keys are Vim's own.
        let mut buf = load("abcde|f\nab\nabcdef\nab\nabcdef");
        run_with(&mut vim, &mut buf, "qajjq@a");
        assert_eq!(show(&vim, &buf), "abcdef\nab\nabcdef\nab\nabcde|f");
        // And a file opened in the same editor.
        let mut buf = load("abcde|f\nab\nabcdef");
        run_with(&mut vim, &mut buf, "j");
        vim.reset();
        run_with(&mut vim, &mut buf, "j");
        assert_eq!(show(&vim, &buf), "abcdef\nab\na|bcdef");
    }

    // ----- `.` ---------------------------------------------------------------

    #[test]
    fn dot_repeats_a_visual_operator_over_the_same_extent() {
        // Within one line: as many characters from the cursor
        // (codemirror-vim's `changeCase_visual`).
        assert_eq!(run("|abcdef", "vllUlll."), "ABC|DEF");
        assert_eq!(run("|abcdefgh", "vld."), "|efgh");
        // Backwards is forwards again: only the distance is kept.
        assert_eq!(run("ab|cdefgh", "vhd."), "a|fgh");
        // Past the line's end is its end.
        assert_eq!(run("|abcdefg", "vlldlll."), "de|f");
        // Several lines: as many lines, ending in the cursor's column.
        assert_eq!(run("|abc\ndef\nghi\njkl", "vjd."), "|hi\njkl");
        assert_eq!(run("a|bc\ndef\nghi\njkl", "vjd."), "a|i\njkl");
        // Line-wise: as many lines.
        assert_eq!(run("|a\nb\nc\nd\ne", "Vjd."), "|e");
        assert_eq!(run("|a\nb\nc", "Vjd."), "|");
        // `._visual_>`.
        assert_eq!(run("|1\n2\n3\n4", "Vj>jj."), "\t1\n\t2\n\t|3\n\t4");
        assert_eq!(run("\t|1\n\t2\n\t3\n\t4", "Vj<jj."), "1\n2\n|3\n4");
        assert_eq!(run("|ab\ncd\nef", "V~j."), "AB\n|CD\nef");
        assert_eq!(run("|ab\ncd\nef", "vjUjj."), "AB\nCd\n|Ef");
        assert_eq!(run("|ab cd ef", "vegUw."), "AB |CD ef");
        // A register named before the operator is named again.
        let mut vim = Vim::new();
        let mut buf = load("|abcdef");
        run_with(&mut vim, &mut buf, "vl\"ad.");
        assert_eq!(show(&vim, &buf), "|ef");
        assert_eq!(vim.registers[&'a'].text, "cd");
        // One undo step for one repeat.
        assert_eq!(run("|abcdefgh", "vld.u"), "|cdefgh");
    }

    #[test]
    fn dot_repeats_a_visual_change_with_its_text() {
        assert_eq!(run("|abc abc abc", "vlcXY<Esc>w."), "XYc X|Yc abc");
        assert_eq!(run("|abc abc abc", "vlsXY<Esc>w.w."), "XYc XYc X|Yc");
        assert_eq!(run("|a\nb\nc\nd", "VjcX<Esc>j."), "X\n|X");
        // codemirror-vim's `R_visual`.
        let mut vim = Vim::new();
        let mut buf = load("|a11\na22\nb33\nc44\nc55");
        run_with(&mut vim, &mut buf, "<C-v>jR0<Esc>");
        assert_eq!(buf.text(), "0\nb33\nc44\nc55");
        run_with(&mut vim, &mut buf, "2j.");
        assert_eq!(buf.text(), "0\nb33\n0");
        run_with(&mut vim, &mut buf, "kvR1<Esc>");
        assert_eq!(buf.text(), "0\n1\n0");
        run_with(&mut vim, &mut buf, "k.");
        assert_eq!(buf.text(), "1\n1\n0");
        run_with(&mut vim, &mut buf, "p");
        assert_eq!(buf.text(), "1\n0\n1\n0");
    }

    #[test]
    fn dot_repeats_a_block_operator_over_a_block_of_the_same_size() {
        // `._swapCase_visualBlock`.
        assert_eq!(
            run("|hEllo\nwOrlD\naBcDe", "<C-v>jjl~3l."),
            "Hel|LO\nWorLd\nAbcdE"
        );
        // `._delete_visualBlock`.
        let mut vim = Vim::new();
        let mut buf = load("|give\nme\nsome\nsugar");
        run_with(&mut vim, &mut buf, "<C-v>jx");
        assert_eq!(buf.text(), "ive\ne\nsome\nsugar");
        run_with(&mut vim, &mut buf, ".");
        assert_eq!(buf.text(), "ve\n\nsome\nsugar");
        run_with(&mut vim, &mut buf, "jj.");
        assert_eq!(show(&vim, &buf), "ve\n\n|ome\nugar");
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.text(), "ve\n\nsome\nsugar");
        run_with(&mut vim, &mut buf, "<C-r>");
        assert_eq!(show(&vim, &buf), "ve\n\n|ome\nugar");
        run_with(&mut vim, &mut buf, ".");
        assert_eq!(show(&vim, &buf), "ve\n\n|me\ngar");
        // `changeCase_visual_block`, its last repeat over a block the text
        // has not the lines for.
        let mut buf = load("abcdef\nghijkl\nm|nopq\nfoo");
        run_with(&mut vim, &mut buf, "<C-v>kkhU");
        assert_eq!(buf.text(), "ABcdef\nGHijkl\nMNopq\nfoo");
        run_with(&mut vim, &mut buf, "ll.");
        assert_eq!(buf.text(), "ABCDef\nGHIJkl\nMNOPq\nfoo");
        run_with(&mut vim, &mut buf, "jj.");
        assert_eq!(show(&vim, &buf), "ABCDef\nGHIJkl\nMN|OPq\nfoO");
        // The width is kept where the block's last line is too short for it.
        assert_eq!(
            run("a|bcd\nabcd\nabcdef\nx", "<C-v>jlldjjl."),
            "a\na\na|ef\nx"
        );
        // A ragged block is ragged again.
        assert_eq!(run("a|bc\ndefgh\nxyz\nxy", "<C-v>j$djj."), "a\nd\n|\n");
        // Indenting from the block's left edge, a count's worth.
        assert_eq!(
            run("a|b\ncd\nef\ngh", "<C-v>j>jj."),
            "a\tb\nc\td\ne|\tf\ng\th"
        );
        // `r` is an action, not an operator: it comes back as normal
        // mode's `r`, one character.
        assert_eq!(run("|abcd\nabcd", "<C-v>jlrxll."), "xx|xd\nxxcd");
    }

    #[test]
    fn dot_repeats_a_block_change_and_a_block_insert() {
        // `c_visual_block_replay`.
        let mut vim = Vim::new();
        let mut buf = load("1|234\n5678\nabcdefg");
        run_with(&mut vim, &mut buf, "<C-v>2jlcfo<Esc>");
        assert_eq!(buf.text(), "1fo4\n5fo8\nafodefg");
        run_with(&mut vim, &mut buf, "0.");
        assert_eq!(buf.text(), "foo4\nfoo8\nfoodefg");
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.text(), "1fo4\n5fo8\nafodefg");
        // `I_visual_block_replay`: the text again, at the cursor's column
        // on as many lines down from it, wherever the block was.
        let mut buf = load("12|34\n5678\nabcdefg\nxyz");
        run_with(&mut vim, &mut buf, "<C-v>2jlI+-<Esc>");
        assert_eq!(buf.text(), "12+-34\n56+-78\nab+-cdefg\nxyz");
        run_with(&mut vim, &mut buf, "j0l.");
        assert_eq!(show(&vim, &buf), "12+-34\n5+|-6+-78\na+-b+-cdefg\nx+-yz");
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.text(), "12+-34\n56+-78\nab+-cdefg\nxyz");
        // `A` likewise, at the cursor and not after a block's width
        // (the case codemirror-vim's `A_visual_block` leaves as a TODO).
        let mut buf = load("t|est\nme\nplease");
        run_with(&mut vim, &mut buf, "<C-v>2jllAhello<Esc>");
        assert_eq!(buf.text(), "testhello\nmehello\npleahellose");
        run_with(&mut vim, &mut buf, "0.");
        assert_eq!(buf.text(), "hellotesthello\nhellomehello\nhellopleahellose");
        // Fewer lines under the cursor than the block had.
        let mut buf = load("|ab\ncd\nef");
        run_with(&mut vim, &mut buf, "<C-v>jIx<Esc>jj.");
        assert_eq!(buf.text(), "xab\nxcd\nxef");
        // Outside a block the text is typed at the cursor, a count's times.
        assert_eq!(run("|abc def", "vlIx<Esc>w."), "xabc x|def");
        assert_eq!(run("|abc def", "vlAx<Esc>w2."), "abxc xx|def");
    }

    #[test]
    fn dot_after_the_visual_actions_is_normal_modes() {
        // `r`, `J` and `p` are actions in codemirror-vim, which keeps no
        // selection for them: `.` is `rx`, `J` and `p` at the cursor.
        assert_eq!(run("|abcdef", "vllrx3l."), "xxx|xef");
        assert_eq!(run("|a\nb\nc\nd\ne", "VjjJ."), "a b c| d\ne");
        assert_eq!(run("|ab cd", "yiwwviwp0."), "ac|db ab");
    }

    #[test]
    fn a_count_before_dot_replaces_the_changes_own() {
        // `._repeat`.
        assert_eq!(run("|1 2 3 4 5 6", "2dw3."), "|6");
        // And stays for the next `.` (`repeatOverride`).
        assert_eq!(run("|a b c d e f g", "dw2.."), "|f g");
        assert_eq!(run("|a b c d e f g h", "d2w1.."), "|e f g h");
        // `._insert_repeat`, `._repeat_insert`.
        assert_eq!(run("|", "itest<Esc>2."), "testesttes|tt");
        assert_eq!(run("|", "3ite<Esc>."), "tetettetet|ee");
        assert_eq!(run("|", "3ite<Esc>1."), "tetett|ee");
        // `._insert_o_repeat`: a line each.
        assert_eq!(run("|", "oz<Esc>2."), "\nz\nz\n|z");
        assert_eq!(run("|a", "3ox<Esc>"), "a\nx\nx\n|x");
        assert_eq!(run("|a", "2Ox<Esc>"), "|x\nx\na");
        assert_eq!(run("|a", "3ox<Esc>u"), "|a");
        // `._insert_cw_repeat`: the count is the motion's, the text is
        // typed once.
        assert_eq!(run("|word1 word2 word3", "cwtest<Esc>ll2."), "test tes|t");
        assert_eq!(run("|abcdefgh", "x3."), "|efgh");
        assert_eq!(run("|a\nb\nc\nd\ne", "dd2."), "|d\ne");
        // The actions keep the count they were typed with.
        assert_eq!(run("|abcdef", "rxl3."), "x|xcdef");
        assert_eq!(run("|ab", "ylp3."), "aa|ab");
        assert_eq!(run("|a\nb\nc\nd\ne", "J3."), "a b| c\nd\ne");
        // A visual operator takes it as the count it had.
        assert_eq!(
            run("a|b\ncd\nef\ngh", "<C-v>j>jj2."),
            "a\tb\nc\td\ne|\t\tf\ng\t\th"
        );
    }

    // ----- macros ------------------------------------------------------------

    /// Where the cursor is, as codemirror-vim's tests give it.
    fn at(buf: &TextBuffer) -> (usize, usize) {
        (line_of(buf, buf.head), col_of(buf, buf.head))
    }

    #[test]
    fn q_records_and_at_plays() {
        // codemirror-vim's `qq@q` and `@@`.
        let mut vim = Vim::new();
        let mut buf = load("|            ");
        run_with(&mut vim, &mut buf, "qq");
        assert_eq!(vim.recording(), Some('q'));
        run_with(&mut vim, &mut buf, "llq");
        assert_eq!(vim.recording(), None);
        assert_eq!(at(&buf), (0, 2));
        run_with(&mut vim, &mut buf, "@q");
        assert_eq!(at(&buf), (0, 4));
        run_with(&mut vim, &mut buf, "@@");
        assert_eq!(at(&buf), (0, 6));
        // A count plays it that often.
        run_with(&mut vim, &mut buf, "2@q");
        assert_eq!(at(&buf), (0, 10));
        assert_eq!(run("|abcdef", "qaxq3@a"), "|ef");
        assert_eq!(run("|abcdefgh", "qaxq2@a@@"), "|efgh");
        // `macro_space`.
        let mut buf = load("|one line of text.");
        run_with(&mut vim, &mut buf, "  qa  q");
        assert_eq!(at(&buf), (0, 4));
        run_with(&mut vim, &mut buf, "@a@a");
        assert_eq!(at(&buf), (0, 8));
        assert_eq!(vim.registers[&'a'].text, "<Space><Space>");
        // `macro_yank_tick`: `'` names no register, so nothing is recorded
        // and the keys after it are themselves.
        assert_eq!(run("|the ex parrot", "q'ylp"), "t|the ex parrot");
        // An operator waiting for its motion is not `q`'s to start from.
        let mut buf = load("|abc");
        run_with(&mut vim, &mut buf, "dqa");
        assert_eq!((vim.recording(), vim.mode()), (None, Mode::Insert));
        run_with(&mut vim, &mut buf, "<Esc>");
        // In visual mode too, and the selection stays.
        let mut buf = load("|abc def");
        run_with(&mut vim, &mut buf, "vqaeq");
        assert_eq!(show(&vim, &buf), "[abc] def");
        assert_eq!(vim.registers[&'a'].text, "e");
    }

    #[test]
    fn a_macro_records_what_insert_mode_typed() {
        // `macro_insert`.
        assert_eq!(run("|", "qa0ifoo<Esc>q@a"), "fo|ofoo");
        // `macro_insert_repeat`: `.` afterwards is the macro's last change.
        assert_eq!(
            run("|", "qa$alarry.<Esc>acurly.<Esc>qamoe.<Esc>@a."),
            "larry.curly.moe.larry.curly.curly|."
        );
        // `macro_parens`, `macro_overwrite`.
        assert_eq!(
            run("|see spot run", "qzi(<Esc>ea)<Esc>qw@zw@z"),
            "(see) (spot) (run|)"
        );
        assert_eq!(
            run("|see spot run", "qz0iI <Esc>qeqza.<Esc>qe@ze@z"),
            "I see. spot. run|."
        );
        // `macro_last_run_macro`: `@@` is the macro last played, not the
        // one last recorded.
        assert_eq!(run("|", "qaCa<Esc>qqbCb<Esc>q@add@@"), "|a");
        // `macro_register`: the register holds the keys, the typed text
        // apart from them, and `q` in insert mode is a letter.
        let mut vim = Vim::new();
        let mut buf = load("|");
        run_with(&mut vim, &mut buf, "qaiquiet<Esc>");
        assert_eq!(vim.recording(), Some('a'));
        run_with(&mut vim, &mut buf, "qqbostyle<Esc>q");
        assert_eq!(buf.text(), "quiet\nstyle");
        assert_eq!(vim.registers[&'a'].text, "i");
        assert_eq!(vim.registers[&'a'].inserts, ["quiet"]);
        assert_eq!(vim.registers[&'b'].text, "o");
        // A count before the insert, and one before the macro.
        assert_eq!(run("|", "qa2ix<Esc>q2@a"), "xxx|xxx");
        // An insert that typed nothing still has its place in the list.
        assert_eq!(run("|ab", "qai<Esc>ax<Esc>q@a"), "a|xxb");
        // A block's insert.
        assert_eq!(
            run("|ab\ncd\nef\ngh", "qa<C-v>jIx<Esc>qjj@a"),
            "xab\nxcd\n|xef\nxgh"
        );
    }

    #[test]
    fn a_macro_records_searches_and_the_command_line() {
        // `macro_t_search`, `macro_f_search`.
        let mut vim = Vim::new();
        let mut buf = load("|one line of text.");
        run_with(&mut vim, &mut buf, "qateq");
        assert_eq!(at(&buf), (0, 1));
        run_with(&mut vim, &mut buf, "l@a");
        assert_eq!(at(&buf), (0, 6));
        run_with(&mut vim, &mut buf, "l;");
        assert_eq!(at(&buf), (0, 12));
        let mut buf = load("|one line of text.");
        run_with(&mut vim, &mut buf, "qbfeq");
        assert_eq!(at(&buf), (0, 2));
        run_with(&mut vim, &mut buf, "@b");
        assert_eq!(at(&buf), (0, 7));
        run_with(&mut vim, &mut buf, ";");
        assert_eq!(at(&buf), (0, 13));
        // `macro_slash_search`, `macro_multislash_search`.
        let mut buf = load("|one line of text.");
        run_with(&mut vim, &mut buf, "qc/e<CR>q");
        assert_eq!(at(&buf), (0, 2));
        run_with(&mut vim, &mut buf, "@c");
        assert_eq!(at(&buf), (0, 7));
        run_with(&mut vim, &mut buf, "n");
        assert_eq!(at(&buf), (0, 13));
        assert_eq!(vim.registers[&'c'].text, "/e<CR>");
        let mut buf = load("|one line of text to rule them all.");
        run_with(&mut vim, &mut buf, "qd/e<CR>/t<CR>q");
        assert_eq!(at(&buf), (0, 12));
        run_with(&mut vim, &mut buf, "@d");
        assert_eq!(at(&buf), (0, 15));
        // `macro_search_f`, `macro_search_2f`: `q` ends the recording and
        // `0` is a key again.
        let mut buf = load("|The quick brown fox jumped over the lazy dog.");
        run_with(&mut vim, &mut buf, "qaf q0");
        assert_eq!(at(&buf), (0, 0));
        run_with(&mut vim, &mut buf, "@a");
        assert_eq!(at(&buf), (0, 3));
        run_with(&mut vim, &mut buf, "0qa2f q0@a");
        assert_eq!(at(&buf), (0, 9));
        // The `:` line, a `q` typed into a line, and a `q` that `f` or `r`
        // was waiting for.
        let mut buf = load("|a\nb\nc\nq x q");
        run_with(&mut vim, &mut buf, "qa:3<CR>q");
        assert_eq!(vim.registers[&'a'].text, ":3<CR>");
        run_with(&mut vim, &mut buf, "gg@a");
        assert_eq!(at(&buf), (2, 0));
        run_with(&mut vim, &mut buf, "ggqa/q x<CR>fqrzq");
        assert_eq!(vim.recording(), None);
        assert_eq!(buf.text(), "a\nb\nc\nq x z");
        assert_eq!(vim.registers[&'a'].text, "/q x<CR>fqrz");
        // Escape and Backspace, and a blank that is a motion.
        let mut buf = load("|abc abc");
        run_with(&mut vim, &mut buf, "qad<Esc>/x<BS>c<CR> q");
        assert_eq!(vim.registers[&'a'].text, "d<Esc>/x<BS>c<CR><Space>");
        assert_eq!(at(&buf), (0, 3));
        run_with(&mut vim, &mut buf, "0@a");
        assert_eq!(at(&buf), (0, 3));
    }

    #[test]
    fn a_macro_is_a_register() {
        // `"ap` puts the recorded keys.
        assert_eq!(run("|abc", "qallq\"ap"), "abcl|l");
        // And text yanked into a register plays as keys; the line break a
        // line-wise yank ends in is no key.
        assert_eq!(run("|dw\nfoo bar baz", "\"ayyj@a"), "dw\n|bar baz");
        assert_eq!(run("|3x\nabcdef", "\"ayiwj@a"), "3x\n|def");
        // Typed text has no recording behind it there: the keys up to
        // `<Esc>` are the text.
        assert_eq!(
            run("|A, hello<Esc>0\nfoo", "\"ayyj@a"),
            "A, hello<Esc>0\n|foo, hello"
        );
        assert_eq!(run("|<C-v>jd\nabc\nabc", "\"ay$j@a"), "<C-v>jd\n|bc\nbc");
        // `@"` is the unnamed register.
        assert_eq!(run("|x\nabc", "yyj@\""), "x\n|bc");
        // A register that is empty or not there plays nothing.
        assert_eq!(run("|abc", "@z@@x"), "|bc");
        // `qA` starts the register again, as in codemirror-vim, whose
        // `enterMacroRecordMode` clears it whatever the case.
        assert_eq!(run("|abcdefgh", "qaxqqAlq@a"), "bc|defgh");
        // An upper-case name on a yank or a delete appends
        // (`yank_append_*`).
        let mut vim = Vim::new();
        let mut buf = load("|foo\nbar");
        run_with(&mut vim, &mut buf, "\"ayyj\"Ayy");
        assert_eq!(vim.registers[&'a'].text, "foo\nbar\n");
        assert!(vim.registers[&'a'].linewise);
        assert_eq!(vim.unnamed.text, "foo\nbar\n");
        run_with(&mut vim, &mut buf, "gg\"aywj\"Ayw");
        assert_eq!(vim.registers[&'a'].text, "foobar");
        assert!(!vim.registers[&'a'].linewise);
        run_with(&mut vim, &mut buf, "gg\"aywj\"Ayy");
        assert_eq!(vim.registers[&'a'].text, "foo\nbar\n");
        assert!(vim.registers[&'a'].linewise);
        run_with(&mut vim, &mut buf, "gg\"ayyj\"Ayw");
        assert_eq!(vim.registers[&'a'].text, "foo\nbar");
        assert!(vim.registers[&'a'].linewise);
        run_with(&mut vim, &mut buf, "\"ap");
        assert_eq!(buf.text(), "foo\nbar\nfoo\nbar");
    }

    #[test]
    fn a_macro_stops_at_a_command_that_fails() {
        // Vim's rule, which codemirror-vim does not have: `j` on the last
        // line ends the replay, the counts left with it.
        assert_eq!(run("|a\nb\nc", "qaA;<Esc>jq10@a"), "a;\nb;\nc|;");
        // A search with no match, a find with no character, `l` at the
        // line's end, `x` on an empty line.
        assert_eq!(run("|ab ab cd", "qa/ab<CR>xq5@a"), "|b b cd");
        assert_eq!(run("|a,b,c d", "qaf,r;q9@a"), "a;b|;c d");
        assert_eq!(run("|abc", "qalrxq9@a"), "ax|x");
        assert_eq!(run("|ab\n\ncd", "qaxjq9@a"), "b\n|\ncd");
        // What the failing command's macro did before it stays, and the
        // macro that called it stops too.
        assert_eq!(run("|a\nb", "qbjqggqaA;<Esc>@bA!<Esc>q@a"), "a;\nb!|;");
        // Typed, a failing command is only itself.
        assert_eq!(run("|abc", "hx"), "|bc");
    }

    #[test]
    fn a_macro_that_plays_itself_ends() {
        // Recorded over itself, the register plays as empty while it is
        // being recorded; played, it goes on until a command fails.
        assert_eq!(run("|a\nb\nc\nd", "qaA;<Esc>j@aqgg@a"), "a;;\nb;\nc;\nd|;");
        // One that never fails is cut off after `MACRO_KEYS` keys.
        let mut vim = Vim::new();
        let mut buf = load("ab|c");
        run_with(&mut vim, &mut buf, "qa0@aq@a");
        assert_eq!(show(&vim, &buf), "|abc");
        assert!(vim.frames.is_empty() && !vim.playing);
        run_with(&mut vim, &mut buf, "x");
        assert_eq!(show(&vim, &buf), "|bc");
        // Two that play each other.
        let mut buf = load("|abc");
        run_with(&mut vim, &mut buf, "qa0@bqqb0@aq@a");
        assert_eq!(show(&vim, &buf), "|abc");
        // A macro that ends inside a command leaves nothing pending.
        let mut buf = load("|abc def");
        run_with(&mut vim, &mut buf, "qadq@aw");
        assert_eq!(show(&vim, &buf), "abc |def");
    }

    #[test]
    fn a_macro_that_never_fails_is_cut_off_in_time() {
        // `P` and itself again: every round a longer text, so the 100,000
        // keys took minutes with the window waiting. The clock ends it.
        let mut vim = Vim::new();
        vim.macro_time = Duration::from_millis(30);
        let mut buf = load("|abc\n");
        run_with(&mut vim, &mut buf, "yyqaP@aq");
        let began = Instant::now();
        run_with(&mut vim, &mut buf, "@a");
        assert!(began.elapsed() < Duration::from_secs(20));
        let lines = buf.line_count();
        assert!(lines > 3 && lines < MACRO_KEYS / 2, "{lines}");
        assert!(vim.frames.is_empty() && !vim.playing);
        // What it did is there to undo, a round at a time, and Vim goes on.
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.line_count(), lines - 1);
        run_with(&mut vim, &mut buf, "dd");
        assert_eq!(buf.line_count(), lines - 2);
    }

    #[test]
    fn at_colon_runs_the_last_command_line_again() {
        // codemirror-vim's `:` register (`macro_last_ex_command_register`).
        let mut vim = Vim::new();
        let mut buf = load("|a\nb\nc\nd");
        run_with(&mut vim, &mut buf, "@:");
        assert_eq!(at(&buf), (0, 0));
        run_with(&mut vim, &mut buf, ":3<CR>gg@:");
        assert_eq!(at(&buf), (2, 0));
        run_with(&mut vim, &mut buf, "gg2@:");
        assert_eq!(at(&buf), (2, 0));
        // And is what `@@` then plays (`latestRegister`).
        run_with(&mut vim, &mut buf, "qajqgg@a@:gg@@");
        assert_eq!(at(&buf), (2, 0));
        // An empty line leaves the last one be.
        run_with(&mut vim, &mut buf, ":<CR>gg@:");
        assert_eq!(at(&buf), (2, 0));
    }

    #[test]
    fn a_dot_with_nothing_to_repeat_is_no_change() {
        // A visual `J` left its count waiting, so the `.` after it, with no
        // change yet to repeat, became part of the change: `1J.`, which the
        // next `.` repeated into itself until the stack ran out.
        assert_eq!(run("a\n|b\nc\nd\ne", "v1J.."), "a\nb c d| e");
        // The count typed is `.`'s too, as normal mode's `3J`.
        assert_eq!(run("a\n|b\nc\nd\ne\nf", "v3J.j"), "a\nb c d e\n|f");
        assert_eq!(run("|abc", "3.x"), "|bc");
        assert_eq!(run("|abc def", "v2Ix<Esc>w."), "xabc x|def");
        let mut vim = Vim::new();
        let mut buf = load("|abc");
        run_with(&mut vim, &mut buf, "2.");
        assert!(vim.last_change.is_none() && vim.keys.is_empty());
    }

    #[test]
    fn a_replayed_macro_undoes_a_change_at_a_time() {
        // codemirror-vim hands each replayed key to the editor as its own
        // transaction, as when it was typed: `u` takes back the macro's
        // last change, not the macro.
        assert_eq!(run("|abcdef", "qaxxq@au"), "|def");
        assert_eq!(run("|abcdef", "qaxxq@auu"), "|cdef");
        let mut vim = Vim::new();
        let mut buf = load("|ab");
        run_with(&mut vim, &mut buf, "qaix<Esc>ay<Esc>q@a");
        assert_eq!(buf.text(), "xxyyab");
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.text(), "xxyab");
        run_with(&mut vim, &mut buf, "u");
        assert_eq!(buf.text(), "xyab");
        // And `.` after it is its last change.
        assert_eq!(run("|abcdef", "qaxlq@a."), "bd|f");
    }

    #[test]
    fn a_recording_and_the_modes() {
        // codemirror-vim's `changeCase_visual`: a macro through visual mode.
        assert_eq!(
            run("|abcdef\nghijkl\nmnopq", "qavjUqj@a"),
            "ABCDEF\n|GHIJKL\nMnopq"
        );
        // `.` inside a recording is recorded as `.`.
        let mut vim = Vim::new();
        let mut buf = load("|abcdef");
        run_with(&mut vim, &mut buf, "rqqal.q");
        assert_eq!(vim.registers[&'a'].text, "l.");
        assert_eq!(buf.text(), "qqcdef");
        run_with(&mut vim, &mut buf, "@a");
        assert_eq!(buf.text(), "qqqdef");
        // A recording goes on over a file opened in the same editor, and
        // an insert the file cut short keeps its place.
        let mut buf = load("|ab");
        run_with(&mut vim, &mut buf, "qaix");
        vim.reset();
        assert_eq!(vim.recording(), Some('a'));
        assert_eq!(vim.mode(), Mode::Normal);
        run_with(&mut vim, &mut buf, "Ay<Esc>q");
        assert_eq!(vim.registers[&'a'].text, "iA");
        assert_eq!(vim.registers[&'a'].inserts, ["", "y"]);
        // Playing a macro while recording another records the `@`, not
        // the keys it plays.
        let mut buf = load("|abcdef");
        run_with(&mut vim, &mut buf, "qaxqqb@alq");
        assert_eq!(vim.registers[&'b'].text, "@al");
        run_with(&mut vim, &mut buf, "@b");
        assert_eq!(show(&vim, &buf), "ce|f");
    }

    #[test]
    fn keys_as_register_text() {
        let keys = [
            Key::Char('d'),
            Key::Esc,
            Key::Enter,
            Key::Backspace,
            Key::Delete,
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::Home,
            Key::End,
            Key::Ctrl('v'),
            Key::Ctrl('['),
            Key::Char(' '),
            Key::Char('<'),
            Key::Char('é'),
        ];
        let text: String = keys.iter().map(|&k| key_text(k, false)).collect();
        assert_eq!(
            text,
            "d<Esc><CR><BS><Del><Left><Right><Up><Down><Home><End><C-v><C-[><Space><é"
        );
        assert_eq!(parse_keys(&text), keys);
        // Names in any case; what is no name is its characters.
        assert_eq!(
            parse_keys("<esc><ESC><c-V>"),
            [Key::Esc, Key::Esc, Key::Ctrl('v')]
        );
        let plain = |s: &str| s.chars().map(Key::Char).collect::<Vec<_>>();
        assert_eq!(parse_keys("<<>>"), plain("<<>>"));
        assert_eq!(parse_keys("<a>d<Escape>"), plain("<a>d<Escape>"));
        assert_eq!(parse_keys("a\nb"), plain("ab"));
        assert_eq!(parse_keys("<lt>Esc>"), plain("<Esc>"));
    }

    /// Random keys, `.`, `q` and `@` among them, over small texts: nothing
    /// panics, the cursor stays in the text, no command is left half typed,
    /// undoing everything gives the text back and redoing it the text the
    /// keys made.
    #[test]
    fn random_keys_leave_a_text_undo_restores() {
        const KEYS: &[&str] = &[
            "h", "j", "k", "l", "w", "b", "e", "0", "$", "G", "gg", "fa", ";", "/b<CR>", "n", "x",
            "dd", "dw", "cw", "D", "yy", "yl", "p", "P", "J", "~", "rz", ">>", "u", "<C-r>", ".",
            ".", "3.", "2", "v", "V", "<C-v>", "d", "c", "y", "U", "I", "A", "o", "O", "i", "a",
            "<Esc>", "<Esc>", "q", "qa", "qb", "q", "@a", "@b", "@@", "2@a", "\"a", "\"A", "gv",
            "iw", "<BS>", "<CR>", "z", " ", "ma", "`a", "1", "3", "$j", "$A", "jI", "r日", "é",
            "\t", ":2<CR>", "@:", "@\"", "\"b", "\"B", "qA", "5|", "R", "s", "C", "gJ", "gU",
            "a\"", "?a<CR>",
        ];
        const TEXTS: &[&str] = &[
            "|",
            "|abc",
            "ab|c def\nghi\n\n  jk lm",
            "a\n|b\nc\nd\ne\nf",
            "|\n",
            "a\r\n|bc\r\n\r\nd e\r\n",
            "日本|語 のテ\n\té\u{301}ü x\n👨\u{200d}👩\u{200d}👧 y",
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for round in 0..400 {
            let text = TEXTS[round % TEXTS.len()];
            let mut vim = Vim::new();
            // A macro that never fails is not what this test waits for.
            vim.macro_time = Duration::from_millis(20);
            let mut buf = load(text);
            let before = buf.text().to_string();
            let keys: String = (0..40).map(|_| KEYS[next(KEYS.len())]).collect();
            run_with(&mut vim, &mut buf, &keys);
            run_with(&mut vim, &mut buf, "<Esc><Esc>");
            assert_eq!(vim.mode(), Mode::Normal, "{keys}");
            assert!(buf.head <= buf.len() && buf.text().is_char_boundary(buf.head));
            assert!(vim.frames.is_empty() && !vim.playing && !vim.replaying);
            assert!(
                vim.keys.is_empty() && vim.count.is_none() && !vim.changed,
                "{keys}"
            );
            let after = buf.text().to_string();
            let mut steps = 0;
            while buf.undo() {
                steps += 1;
            }
            assert_eq!(buf.text(), before, "{keys}");
            for _ in 0..steps {
                assert!(buf.redo(), "{keys}");
                assert!(buf.head <= buf.len() && buf.text().is_char_boundary(buf.head));
            }
            assert_eq!(buf.text(), after, "{keys}");
        }
    }
}
