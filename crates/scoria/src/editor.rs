//! Source-mode editor: a [`TextBuffer`] soft-wrapped at the view width,
//! with the decorations of the shared parser.
//!
//! The text itself, its line index, the selections, the undo history and
//! every edit the keys below make live in `scoria-text`, where they can be
//! tested without a window; this view adds the shaping, scrolling,
//! decorations, find panel and properties table around them.
//!
//! Only the lines on screen are shaped and painted each frame. The scroll
//! position is a line plus a pixel offset into it rather than an absolute
//! pixel, so wrapped-row heights are only ever measured for lines near the
//! viewport and a 50k-line note never needs a full layout pass. Decorations
//! come from `scoria_markdown::highlight`, recomputed on a background thread
//! after every edit and swapped in when they arrive, so typing never waits
//! for a parse. Text input goes through GPUI's input handler (so IME and
//! dead keys work) scoped to the cursor's line; everything else is an action
//! bound in [`bind_keys`].
//!
//! The buffer holds `\n` line endings; the file's own ending and BOM are
//! remembered at load and restored by [`Editor::file_contents`], so a save
//! changes nothing but the edited bytes (the round trips in
//! `scoria-text/tests/writer_roundtrip.rs` hold that over the corpus).

use crate::fold::{self, Foldable};
use crate::gutter;
use crate::inline_field::{self, Composing};
use crate::math::SpaceWidths;
use crate::preview::{self, DisplayLine, Piece};
use crate::properties::{self, Field, Part, PillStep, Target};
use crate::reading::model::{
    build_widgets, line_pictures, BuildOptions, Embed, EmbedKind, EmbedSource, InlineStyle,
    LinkTarget, RBlock, Script, Widget,
};
use crate::reading::view::{LinkHandler, Renderer, ToggleHandler};
use crate::reading::view::{
    NoteCell, OpenCell, TableAction, TableAxis, TableDragView, TableHost, TableSelect,
};
use crate::reading::view::{PropertiesHost, PropertyAction};
use crate::rtl::{rtl_row_origin, rtl_rows, RtlRows};
use crate::suggest::{Anchor, SuggestState};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::Theme;
use crate::title_field::TitleRename;
use crate::workspace::VaultState;
use gpui::{
    actions, div, fill, point, prelude::*, px, relative, size, AnyElement, App, AvailableSpace,
    Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    KeyBinding, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PaintQuad, Pixels, Point, ScrollEvent, SharedString, StrikethroughStyle, Style, Subscription,
    Task, TextAlign, TextRun, TextStyle, UTF16Selection, UnderlineStyle, Window, WindowTextSystem,
    WrappedLine,
};
use scoria_formats::config::PropertyTypes;
use scoria_formats::properties::{self as props, PropertiesInDocument};
use scoria_markdown::highlight::{flatten, highlight_lines, HighlightKind, HighlightSpan};
use scoria_markdown::{Block, BlockKind, Document};
use scoria_suggest::blocks::{self, IdInsertion, Placement};
use scoria_suggest::{self as suggest, Accept, BlockId, Suggestion};
use scoria_text::table::{self, CellWrite, TableCommand, TypedCell};
use scoria_text::vim::{self, Vim};
use scoria_text::{
    autopair, find, shifted, wrap, BlockInsert, Cursor, Cursors, EditKind, LinePrefix, LinkSyntax,
    Sel, TextBuffer,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        MoveWordLeft,
        MoveWordRight,
        LineStart,
        LineEnd,
        PageUp,
        PageDown,
        DocumentStart,
        DocumentEnd,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectLineStart,
        SelectLineEnd,
        SelectPageUp,
        SelectPageDown,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToLineStart,
        DeleteToLineEnd,
        Newline,
        NewlinePlain,
        Tab,
        Outdent,
        Undo,
        Redo,
        Copy,
        Cut,
        Paste,
        PastePlain,
        FindNext,
        FindPrevious,
        FindAll,
        CloseFind,
        AddCursorAbove,
        AddCursorBelow,
        FocusOtherField,
    ]
);

mod property_suggest;

/// Binds the editor's navigation and editing keys; call once at startup.
pub fn bind_keys(cx: &mut App) {
    crate::keys::bind(cx, editor_keys());
    // The File properties pane's field: the keys a field takes in the note,
    // bound to the same actions, in the context the pane wears.
    let ctx = Some(PANE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", MoveLeft, ctx),
        KeyBinding::new("right", MoveRight, ctx),
        KeyBinding::new("home", LineStart, ctx),
        KeyBinding::new("end", LineEnd, ctx),
        // The field's suggestion list.
        KeyBinding::new("up", MoveUp, ctx),
        KeyBinding::new("down", MoveDown, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("enter", Newline, ctx),
        KeyBinding::new("tab", Tab, ctx),
        KeyBinding::new("shift-tab", Outdent, ctx),
        KeyBinding::new("escape", CloseFind, ctx),
    ]);
}

/// The editor's keys for every platform (see [`crate::keys`]). They are
/// CodeMirror's standard keymap, which Obsidian's editor is: `mod-` for the
/// clipboard, undo and select all; on Windows and Linux Ctrl+arrow for a
/// word, Home and End for a line, Ctrl+Home and Ctrl+End for the document,
/// Ctrl+Y and Ctrl+Shift+Z to redo; on macOS Option+arrow for a word,
/// Cmd+arrow for a line or the document, Cmd+Shift+Z alone to redo, and the
/// Emacs-style Ctrl keys every Mac text view takes.
pub(crate) fn editor_keys() -> Vec<crate::keys::Key> {
    use crate::keys::key;
    let ctx = Some("Editor");
    let find = Some("FindPanel");
    let vim = Some("VimEditor");
    vec![
        key("left", MoveLeft, ctx),
        key("right", MoveRight, ctx),
        key("up", MoveUp, ctx),
        key("down", MoveDown, ctx),
        key("pc:ctrl-left", MoveWordLeft, ctx),
        key("pc:ctrl-right", MoveWordRight, ctx),
        key("mac:alt-left", MoveWordLeft, ctx),
        key("mac:alt-right", MoveWordRight, ctx),
        key("home", LineStart, ctx),
        key("end", LineEnd, ctx),
        key("mac:cmd-left", LineStart, ctx),
        key("mac:cmd-right", LineEnd, ctx),
        key("pageup", PageUp, ctx),
        key("pagedown", PageDown, ctx),
        key("mod-home", DocumentStart, ctx),
        key("mod-end", DocumentEnd, ctx),
        key("mac:cmd-up", DocumentStart, ctx),
        key("mac:cmd-down", DocumentEnd, ctx),
        key("shift-left", SelectLeft, ctx),
        key("shift-right", SelectRight, ctx),
        key("shift-up", SelectUp, ctx),
        key("shift-down", SelectDown, ctx),
        key("pc:ctrl-shift-left", SelectWordLeft, ctx),
        key("pc:ctrl-shift-right", SelectWordRight, ctx),
        key("mac:alt-shift-left", SelectWordLeft, ctx),
        key("mac:alt-shift-right", SelectWordRight, ctx),
        key("shift-home", SelectLineStart, ctx),
        key("shift-end", SelectLineEnd, ctx),
        key("mac:cmd-shift-left", SelectLineStart, ctx),
        key("mac:cmd-shift-right", SelectLineEnd, ctx),
        key("shift-pageup", SelectPageUp, ctx),
        key("shift-pagedown", SelectPageDown, ctx),
        key("mod-shift-home", SelectDocumentStart, ctx),
        key("mod-shift-end", SelectDocumentEnd, ctx),
        key("mac:cmd-shift-up", SelectDocumentStart, ctx),
        key("mac:cmd-shift-down", SelectDocumentEnd, ctx),
        key("mod-a", SelectAll, ctx),
        key("backspace", Backspace, ctx),
        key("shift-backspace", Backspace, ctx),
        key("delete", Delete, ctx),
        key("pc:ctrl-backspace", DeleteWordLeft, ctx),
        key("pc:ctrl-delete", DeleteWordRight, ctx),
        key("mac:alt-backspace", DeleteWordLeft, ctx),
        key("mac:alt-delete", DeleteWordRight, ctx),
        key("mac:cmd-backspace", DeleteToLineStart, ctx),
        key("mac:cmd-delete", DeleteToLineEnd, ctx),
        // macOS's own Ctrl keys, which Cocoa's text views and CodeMirror on
        // a Mac both take; on the other platforms these chords are Mod's.
        key("mac:ctrl-a", LineStart, ctx),
        key("mac:ctrl-e", LineEnd, ctx),
        key("mac:ctrl-b", MoveLeft, ctx),
        key("mac:ctrl-f", MoveRight, ctx),
        key("mac:ctrl-p", MoveUp, ctx),
        key("mac:ctrl-n", MoveDown, ctx),
        key("mac:ctrl-d", Delete, ctx),
        key("mac:ctrl-h", Backspace, ctx),
        key("mac:ctrl-k", DeleteToLineEnd, ctx),
        key("enter", Newline, ctx),
        key("shift-enter", NewlinePlain, ctx),
        key("tab", Tab, ctx),
        key("shift-tab", Outdent, ctx),
        key("mod-z", Undo, ctx),
        key("mod-shift-z", Redo, ctx),
        key("pc:ctrl-y", Redo, ctx),
        key("mod-c", Copy, ctx),
        key("mod-x", Cut, ctx),
        key("mod-v", Paste, ctx),
        key("mod-shift-v", PastePlain, ctx),
        key("escape", CloseFind, ctx),
        key("shift-enter", FindPrevious, find),
        key("alt-enter", FindAll, find),
        key("escape", CloseFind, find),
        // Vim's normal and visual modes: the context the editor carries
        // then has none of the keys above, so they reach Vim as keystrokes.
        // Escape still goes through `close_find`, which hands it to Vim,
        // and the clipboard and undo chords stay what they are everywhere,
        // but for Ctrl+V on Windows and Linux: there it is Vim's visual
        // block mode, as in Obsidian, whose Vim takes the key before the
        // paste (insert mode, where it has no meaning to Vim, still
        // pastes). On macOS the chords are Cmd's, which leaves Ctrl+V and
        // Ctrl+A to Vim.
        key("escape", CloseFind, vim),
        key("mod-c", Copy, vim),
        key("mod-x", Cut, vim),
        key("mac:cmd-v", Paste, vim),
        key("mod-shift-v", PastePlain, vim),
        key("mod-z", Undo, vim),
        key("mod-shift-z", Redo, vim),
        key("mod-a", SelectAll, vim),
        key("tab", FocusOtherField, find),
        key("shift-tab", FocusOtherField, find),
        // The popup's own keys, in the context the editor only carries
        // while it is open, so Ctrl+N still makes a new note otherwise.
        // Ctrl on every platform, as Obsidian's popup binds them; after the
        // Mac's Ctrl+N and Ctrl+P above, so the popup's win while it is open.
        key("ctrl-n", MoveDown, Some("SuggestPopup")),
        key("ctrl-p", MoveUp, Some("SuggestPopup")),
    ]
}

/// The key context of the File properties pane, which the reading view
/// wears too while its properties block has a field open.
pub const PANE_CONTEXT: &str = "PropertyPane";

/// Where the editor's properties field is drawn and typed into. Every
/// surface edits through the editor that holds the note, so the bytes are
/// Live Preview's whichever one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PropertySurface {
    /// The note's own properties block in Live Preview.
    #[default]
    Note,
    /// The File properties pane.
    Pane,
    /// The reading view's properties block.
    Reading,
}

/// Whether the reading view showing `shown` may edit its properties block
/// through the editor holding `held`: only when the two are one note, so a
/// view built before the editor moved on (or a view with no note) is drawn
/// read-only rather than written through another note's buffer.
pub(crate) fn reading_edits_note(shown: Option<&str>, held: &str) -> bool {
    shown.is_some_and(|path| !path.is_empty() && path == held)
}

/// Hands the keys of the File properties pane, or of the reading view's
/// block, to `editor`'s own handlers -- the ones a field in the note's
/// block takes -- while `surface` has a field or menu open
/// ([`Editor::surface_field_open`]); with neither, the key goes on up.
/// Escape is the surface's own (see [`Editor::escape_surface_field`]), so
/// it is not forwarded here. The element must wear [`PANE_CONTEXT`].
pub fn pane_field_keys<E: InteractiveElement>(
    el: E,
    editor: &Entity<Editor>,
    surface: PropertySurface,
) -> E {
    fn forward<A: gpui::Action, E: InteractiveElement>(
        el: E,
        editor: &Entity<Editor>,
        surface: PropertySurface,
        run: fn(&mut Editor, &A, &mut Window, &mut Context<Editor>),
    ) -> E {
        let editor = editor.clone();
        el.on_action(move |action: &A, window, cx| {
            if !editor.read(cx).surface_field_open(surface) {
                cx.propagate();
                return;
            }
            editor.update(cx, |e, cx| run(e, action, window, cx));
        })
    }
    let el = forward(el, editor, surface, Editor::move_left);
    let el = forward(el, editor, surface, Editor::move_right);
    let el = forward(el, editor, surface, Editor::line_start);
    let el = forward(el, editor, surface, Editor::line_end);
    let el = forward(el, editor, surface, Editor::field_list_up);
    let el = forward(el, editor, surface, Editor::field_list_down);
    let el = forward(el, editor, surface, Editor::field_list_page_up);
    let el = forward(el, editor, surface, Editor::field_list_page_down);
    let el = forward(el, editor, surface, Editor::backspace);
    let el = forward(el, editor, surface, Editor::delete);
    let el = forward(el, editor, surface, Editor::newline);
    let el = forward(el, editor, surface, Editor::outdent);
    forward(el, editor, surface, Editor::tab)
}

/// The dominant line ending of `text`, which is what a write into it uses.
pub(crate) fn newline_of(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    if crlf > 0 && crlf * 2 >= text.matches('\n').count() {
        "\r\n"
    } else {
        "\n"
    }
}

/// Horizontal padding either side of the text.
const GUTTER: f32 = 24.0;
/// Obsidian's readable line length (`--file-line-width`).
const READABLE_WIDTH: f32 = 700.0;
/// Width of the vertical scrollbar's track at the right edge.
const SCROLLBAR_WIDTH: f32 = 12.0;
/// The thumb never shrinks below this, so it can still be grabbed.
const SCROLLBAR_MIN_THUMB: f32 = 24.0;

pub enum EditorEvent {
    /// The buffer changed; the owner schedules a save.
    Edited,
    /// A rendered link was clicked in Live Preview.
    OpenLink(LinkTarget),
    /// A link was Ctrl+clicked, in either editing mode: it opens in a new
    /// tab, as Obsidian's Mod+click does.
    OpenLinkInNewTab(LinkTarget),
    /// A right click on a link in a block Live Preview renders (a table's
    /// cell, a property's value): the reading view's link menu, with `text`
    /// the link as drawn, or `None` for a property's, which has no Copy.
    LinkMenu {
        target: LinkTarget,
        text: Option<String>,
        position: Point<Pixels>,
        /// The table cell the link is in, whose rows go under the link's.
        table: Option<crate::file_menu::TableSpot>,
    },
    /// A right click in a table's cell, off any link: the table's own
    /// rows, under the editor's where the cell's field is open. The caret
    /// stays where it was.
    TableMenu {
        position: Point<Pixels>,
        spot: crate::file_menu::TableSpot,
    },
    /// A right click in the text: the caret has been placed already (a
    /// click inside the selection keeps it), and the workspace turns this
    /// into the editor's context menu. `selection` is the text selected
    /// when the click arrived and `selected` whether it survived — the two
    /// Obsidian builds the Search row and Cut/Copy from, separately
    /// ([`crate::file_menu::EditorClick`]). `link` is whatever the click
    /// landed in, which decides the rows.
    ContextMenu {
        position: Point<Pixels>,
        selection: String,
        selected: bool,
        link: Option<LinkTarget>,
        /// Whether `link` is a reference link's, found through its
        /// definition: its menu has neither Edit link nor Format.
        reference: bool,
        /// The misspelled word clicked, with its corrections.
        spelling: Option<crate::spellcheck::SpellHit>,
        /// What the Format and Paragraph submenus check at the caret.
        checks: crate::file_menu::MenuChecks,
        /// The selection as it stood when the click arrived, the caret for
        /// an empty one: what a plugin's `editor-menu` rows are asked about.
        before: Range<usize>,
    },
    /// The note's inline title was left with another name in it, by Enter or
    /// by losing the keyboard: the file takes it. The workspace owns renames,
    /// and the validator and link rewrite with them.
    RenameTo(TitleRename),
    /// Something the editor could not do, for the status bar.
    Reported(SharedString),
    /// A `/` opened the slash popup: the workspace answers with the
    /// commands it can run here ([`Editor::open_slash`]).
    SlashCommands,
    /// A slash popup row was accepted and its `/query` taken out: the
    /// workspace runs the command, then calls
    /// [`Editor::finish_slash_command`].
    RunCommand(String),
    /// The pointer came onto a link in the text, or left it (`None`):
    /// page preview's editor source.
    Hover(Option<crate::reading::LinkHover>),
    /// A property's type was chosen from its menu; the workspace records it
    /// in the vault's `types.json`.
    PropertyTypeAssigned {
        key: String,
        ty: props::PropertyType,
    },
    /// "Automatic" was chosen: the workspace takes the key out of
    /// `types.json`.
    PropertyTypeCleared { key: String },
    /// Files or an image pasted or dropped into the note: the workspace,
    /// which owns the vault, saves them as attachments and answers with
    /// [`Editor::insert_attachments`].
    Attachments(IncomingAttachments),
}

/// What a paste or a drop brought in to be saved as attachments.
#[derive(Debug, Clone)]
pub struct IncomingAttachments {
    /// Image data on the clipboard, with no file behind it.
    pub image: Option<gpui::Image>,
    /// Files, from a file manager's copy or drag, in the order they came.
    pub paths: Vec<std::path::PathBuf>,
    /// Where a drop landed, as a byte offset; `None` for a paste, which
    /// writes at every cursor.
    pub dropped_at: Option<usize>,
}

/// The bytes "Edit link" or "Edit tag" selects in a link's or a tag's
/// source `t`: all between a wikilink's brackets, its alias included; a
/// Markdown link's destination, without the title or the `<>` it can stand
/// in; a bare address; a tag's name without its `#`.
fn edited_part(kind: HighlightKind, t: &str) -> Option<Range<usize>> {
    match kind {
        HighlightKind::Wikilink | HighlightKind::Embed => {
            let start = t.find("[[")? + 2;
            Some(start..t.strip_suffix("]]")?.len().max(start))
        }
        HighlightKind::Link => {
            let open = t.rfind("](")? + 2;
            let inner = t.strip_suffix(')')?.get(open..)?;
            let start = open + inner.len() - inner.trim_start().len();
            let inner = inner.trim();
            let part = match inner.strip_prefix('<').and_then(|i| i.split_once('>')) {
                Some((dest, _)) => start + 1..start + 1 + dest.len(),
                None => {
                    let dest = inner.split_whitespace().next().unwrap_or("");
                    start..start + dest.len()
                }
            };
            Some(part)
        }
        HighlightKind::Url => {
            let start = usize::from(t.starts_with('<'));
            Some(start..t.strip_suffix('>').unwrap_or(t).len())
        }
        HighlightKind::Tag => Some(t.len() - t.trim_start_matches('#').len()..t.len()),
        _ => None,
    }
}

/// The label a reference link written `t` looks up: `label` of
/// `[text][label]`, and the text itself of the collapsed `[label][]`. `None`
/// for an inline link and for the shortcut `[label]`.
fn reference_label(t: &str) -> Option<&str> {
    let inner = t.strip_prefix('!').unwrap_or(t);
    let (text, label) = inner.strip_suffix(']')?.rsplit_once("][")?;
    let text = text.strip_prefix('[')?;
    Some(if label.is_empty() { text } else { label })
}

/// Where the address stands in `line` when the line is a link reference
/// definition, `[label]: address "title"`, as the parser reads it.
fn definition_address(line: &str) -> Option<Range<usize>> {
    let after = line.find("]:")? + 2;
    if !line.trim_start().starts_with('[') {
        return None;
    }
    let doc = scoria_markdown::parse(line);
    let definition = doc.link_definitions.values().next()?;
    let dest: &str = &definition.destination;
    let start = after + line.get(after..)?.find(dest)?;
    Some(start..start + dest.len())
}

/// Whether the bytes `line` of `doc` hold one of the note's link reference
/// definitions, as the parser reads the whole note. A line that only looks
/// like one is not: `[x]: y` in a code block is code, and after a
/// paragraph's text it is more of the paragraph.
fn defines_a_reference(doc: &str, line: Range<usize>) -> bool {
    scoria_markdown::parse(doc)
        .link_definitions
        .values()
        .any(|d| d.span.start <= line.end && line.start <= d.span.end)
}

/// The address a bare URL or an autolink written `t` goes to: its scheme put
/// in front where the text has none, `https:` before a `www.` name and
/// `mailto:` before a mail address (Obsidian 1.15.1's editor,
/// `link-menu-rows.mjs`; its reading view has `http:` before `www.`).
fn bare_address(t: &str) -> String {
    let t = t.trim_matches(|c| c == '<' || c == '>');
    if scoria_markdown::html::has_scheme(t) {
        t.to_string()
    } else if t.contains('@') {
        format!("mailto:{t}")
    } else {
        format!("https://{t}")
    }
}

/// The commands a slash popup offers: the palette's list as it stands when
/// the `/` was typed, with `command-palette.json`'s pins and the session's
/// recent commands that order it.
#[derive(Debug, Clone, Default)]
pub struct SlashCommands {
    pub entries: Vec<suggest::CommandEntry>,
    pub pinned: Vec<String>,
    pub recent: Vec<String>,
}

/// A table cell being typed into.
struct CellEdit {
    /// The bytes the cell stood for in the document when it opened.
    span: Range<usize>,
    /// Those bytes. A cell in a callout's table is written when it is left,
    /// and nothing is written if they are no longer there.
    was: String,
    field: Field,
    /// The cell in its table, which every key renders again; `None` in a
    /// callout's table.
    typed: Option<TypedCell>,
}

impl CellEdit {
    fn place(&self) -> Option<NoteCell> {
        let typed = self.typed.as_ref()?;
        Some(NoteCell {
            header: typed.header(),
            row: typed.row,
            col: typed.col,
        })
    }
}

/// Results of the last decoration pass, shown in the status bar.
#[derive(Debug, Clone, Copy, Default)]
pub struct ParseStats {
    pub parse_ms: f64,
    pub spans: usize,
    pub bytes: usize,
    /// The note's body, as the status bar counts it
    /// ([`scoria_text::count`]).
    pub words: usize,
    pub chars: usize,
    /// How many properties the note has: the bar's own item.
    pub properties: usize,
}

/// Running totals for the stress run: count, sum and maximum of a duration.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sample {
    pub count: u64,
    pub total_ms: f64,
    pub max_ms: f64,
}

impl Sample {
    fn add(&mut self, ms: f64) {
        self.count += 1;
        self.total_ms += ms;
        if ms > self.max_ms {
            self.max_ms = ms;
        }
    }

    pub fn mean_ms(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.total_ms / self.count as f64
        }
    }
}

/// The find and replace panel: its two fields, the matches of the query
/// over the buffer, and which one is selected.
struct FindState {
    open: bool,
    /// The replace row is shown (Ctrl+H, or the toggle).
    replace_shown: bool,
    query: Entity<TextInput>,
    replacement: Entity<TextInput>,
    /// Match case and regex, both off by default.
    opts: find::Options,
    matches: Vec<Range<usize>>,
    current: Option<usize>,
}

/// Colors and fonts copied from the theme at render time, so shaping
/// outside a frame (clicks, cursor movement) matches what was painted.
#[derive(Clone)]
struct Palette {
    text: Hsla,
    muted: Hsla,
    accent: Hsla,
    link: Hsla,
    tag: Hsla,
    code_bg: Hsla,
    /// The eleven `--code-*` a highlighted run is painted from, in the
    /// order of [`scoria_highlight::Paint`].
    code: [Hsla; 11],
    highlight_bg: Hsla,
    selection: Hsla,
    border: Hsla,
    /// Every match of the find query, and the selected one.
    find_match: Hsla,
    find_current: Hsla,
    /// A task's box: `--checkbox-border-color` while open,
    /// `--checkbox-color` filled when checked, the mark in
    /// `--checkbox-marker-color`, as the reading view draws it.
    checkbox: Hsla,
    checkbox_border: Hsla,
    checkbox_marker: Hsla,
    mono: SharedString,
    /// The line numbers' `--text-faint` in the interface font, and the
    /// indentation guides' two colours.
    faint: Hsla,
    ui_font: SharedString,
    guide: Hsla,
    guide_active: Hsla,
    /// The theme's custom properties, for an inline `style`'s `var(--…)`.
    vars: Arc<crate::theme::value::Table>,
}

impl Palette {
    /// The editor's colours by the tokens Obsidian's editor reads (probe
    /// of 2026-11-02, `cm.*`): `--text-normal` and `--text-muted`, the
    /// interactive accent, `--link-color`, `--tag-color`,
    /// `--code-background`, `--highlight-background`, `--text-selection`
    /// (the accent at 33 percent on the dark theme, 20 on the light) and
    /// `--background-modifier-border`.
    fn from_theme(t: &Theme) -> Palette {
        let k = &t.tokens;
        Palette {
            text: k.text_normal,
            muted: k.text_muted,
            accent: k.interactive_accent,
            link: k.link_color,
            tag: k.tag_color,
            code_bg: k.code_background,
            code: [
                k.code_normal,
                k.code_comment,
                k.code_keyword,
                k.code_string,
                k.code_function,
                k.code_value,
                k.code_operator,
                k.code_punctuation,
                k.code_property,
                k.code_tag,
                k.code_important,
            ],
            highlight_bg: k.highlight_background,
            selection: k.text_selection,
            border: k.background_modifier_border,
            find_match: {
                let mut c = k.highlight_background;
                c.a = 0.3;
                c
            },
            find_current: {
                let mut c = k.highlight_background;
                c.a = 0.75;
                c
            },
            checkbox: k.checkbox_color,
            checkbox_border: k.checkbox_border_color,
            checkbox_marker: k.checkbox_marker_color,
            mono: t.mono_font.clone(),
            faint: k.text_faint,
            ui_font: t.ui_font.clone(),
            guide: k.indentation_guide_color,
            guide_active: k.indentation_guide_color_active,
            vars: t.vars.clone(),
        }
    }
}

impl Default for Palette {
    fn default() -> Palette {
        Palette::from_theme(&Theme::dark())
    }
}

/// A line painted in the last frame: where it sat and how many rows it wrapped to.
#[derive(Debug, Clone)]
struct VisibleLine {
    line: usize,
    /// Top of the line relative to the element's origin.
    top: Pixels,
    rows: usize,
    /// Height of each row's text: the body line height, more for a heading.
    row_height: Pixels,
    /// How much taller than its text a picture made each row
    /// ([`Shaped::lifts`]); empty when none did.
    lifts: Arc<[Pixels]>,
}

impl VisibleLine {
    fn height(&self) -> Pixels {
        row_top(self.row_height, &self.lifts, self.rows)
    }

    /// The top of the text on wrapped row `row`, from the line's top: under
    /// whatever a picture on the row stands over.
    fn text_top(&self, row: usize) -> Pixels {
        row_top(self.row_height, &self.lifts, row) + row_lift(&self.lifts, row)
    }
}

/// How far wrapped row `row` of a line starts below the line's top: every
/// row above it is its text's `height` plus what a picture on it added.
fn row_top(height: Pixels, lifts: &[Pixels], row: usize) -> Pixels {
    lifts
        .iter()
        .take(row)
        .fold(height * row as f32, |top, lift| top + *lift)
}

/// What a picture on wrapped row `row` added to its height.
fn row_lift(lifts: &[Pixels], row: usize) -> Pixels {
    lifts.get(row).copied().unwrap_or_default()
}

/// The wrapped row of a line `rows` rows long that a point `y` below the
/// line's top is on; one past either end is the row at that end.
fn row_at(height: Pixels, lifts: &[Pixels], rows: usize, y: Pixels) -> usize {
    (0..rows)
        .find(|&r| y < row_top(height, lifts, r + 1))
        .unwrap_or(rows.saturating_sub(1))
}

/// A left press on a link in a block Live Preview renders (a table's cell,
/// a callout), from the press to the release that follows the link.
///
/// The rendered text follows its own link when the button is let go on it,
/// but only while it is the element the press landed on. A field that was
/// open is written at the press, and where that changed the note (a
/// property's value above the table) the block is drawn anew from other
/// bytes and the release finds a text that saw no press: the field was
/// written and the link not followed. The editor follows it then, and
/// whichever of the two comes first is the only one.
#[derive(Debug, Clone, PartialEq)]
struct WidgetLinkPress {
    at: Point<Pixels>,
    target: LinkTarget,
    /// Whether writing the open field at the press changed the note.
    moved: bool,
    followed: bool,
}

impl WidgetLinkPress {
    /// A release this close to the press is on the link still.
    fn near(&self, at: Point<Pixels>) -> bool {
        let slack = px(3.);
        (at.x - self.at.x).abs() <= slack && (at.y - self.at.y).abs() <= slack
    }

    /// Whether the button let go at `at` follows the link from here.
    fn release(&mut self, at: Point<Pixels>) -> bool {
        let follows = self.moved && !self.followed && self.near(at);
        self.followed |= follows;
        // One release ends the press, wherever it lands.
        self.moved = false;
        follows
    }

    /// Whether the text's own click, the pointer at `at`, still has the
    /// link to follow.
    fn click(&mut self, at: Point<Pixels>) -> bool {
        let done = self.followed && self.near(at);
        self.followed = true;
        !done
    }
}

/// The painted line a point `y` below the element's top is on, the row of
/// it, and whether the point is on the line at all: one above the first
/// line or below the last still names a row, so the caret has somewhere to
/// go. `None` when nothing was painted, and when the line found is not one
/// of the note's `lines` any more: the layout is the last frame's, and a
/// mouse event can arrive after the note was replaced by a shorter one (or
/// lost lines to an edit) and before the next paint. Shaping a line the
/// buffer does not have is an index out of bounds.
fn hit_row(visible: &[VisibleLine], y: Pixels, lines: usize) -> Option<(VisibleLine, usize, bool)> {
    let first = visible.first()?;
    let hit = match visible
        .iter()
        .find(|v| y >= v.top && y < v.top + v.height())
    {
        Some(v) => (
            v.clone(),
            row_at(v.row_height, &v.lifts, v.rows, y - v.top),
            true,
        ),
        None if y < first.top => (first.clone(), 0, false),
        None => {
            let last = visible.last()?;
            (last.clone(), last.rows.saturating_sub(1), false)
        }
    };
    (hit.0.line < lines).then_some(hit)
}

/// One line shaped for the screen, with the mapping between its source
/// bytes and the display text that was shaped (they differ in Live Preview).
/// How tall Live Preview draws a missing image's box among words: its 14 px
/// message on a line, padded 4 px above and below, as the reading view's.
const MISSING_BOX_HEIGHT: f32 = 30.;

/// One pass of painting a line's text ([`Shaped::text_bands`]): where
/// from, at what line height, clipped to which band.
type TextPass = (Point<Pixels>, Pixels, Option<Bounds<Pixels>>);

/// [`Shaped::text_bands`] for a line at `origin` of `rows` rows, each `rh`
/// tall plus its lift.
fn text_passes(
    origin: Point<Pixels>,
    rh: Pixels,
    lifts: &[Pixels],
    rows: usize,
    gap: Pixels,
) -> Vec<TextPass> {
    if lifts.iter().all(|l| *l <= px(0.)) {
        return vec![(origin, rh, None)];
    }
    let text_top = |r: usize| row_top(rh, lifts, r) + row_lift(lifts, r);
    if rows == 1 {
        return vec![(point(origin.x, origin.y + text_top(0)), rh, None)];
    }
    let height = rh + gap * 2.;
    (0..rows)
        .map(|r| {
            let top = origin.y + text_top(r);
            let band = Bounds::new(
                point(origin.x - px(10_000.), top - gap),
                size(px(20_000.), height),
            );
            (
                point(origin.x, top - gap - height * r as f32),
                height,
                Some(band),
            )
        })
        .collect()
}

struct Shaped {
    display: DisplayLine,
    /// The whole line as gpui shaped it: wrapped at the text's width when
    /// it runs left to right, unwrapped when it runs right to left (and
    /// then only what nothing below reads through `rtl`).
    line: WrappedLine,
    /// The height of a row's text: the line height, a heading's taller
    /// one, grown for a tall formula anywhere on the line.
    row_height: Pixels,
    /// How much taller than its text a picture made each wrapped row, by
    /// row; empty when none did. Only the row a picture is on grows, as
    /// Obsidian grows only that row of a `cm-line`: the row's text stands
    /// at its foot, under the picture's top, and everything drawn on the
    /// text is painted that much lower.
    lifts: Arc<[Pixels]>,
    /// A right-to-left line's rows, broken and laid out here.
    rtl: Option<RtlRows>,
}

impl Shaped {
    /// How far wrapped row `row` starts below the line's top.
    fn row_top(&self, row: usize) -> Pixels {
        row_top(self.row_height, &self.lifts, row)
    }

    /// The top of the text on wrapped row `row`, from the line's top.
    fn text_top(&self, row: usize) -> Pixels {
        self.row_top(row) + row_lift(&self.lifts, row)
    }

    /// The whole height of wrapped row `row`, a picture on it included.
    fn row_h(&self, row: usize) -> Pixels {
        self.row_height + row_lift(&self.lifts, row)
    }

    /// How to paint the text so that each row stands on its own foot,
    /// given where the line is: one pass for the whole line when its rows
    /// are evenly spaced, and otherwise one per row, since gpui paints a
    /// wrapped line's rows one line height apart. Each pass is where to
    /// paint from, the line height to paint with and the band it is
    /// clipped to, which shows only its own row.
    ///
    /// `gap` is room for the glyphs to spill past their row (a stacked
    /// diacritic, a tall fallback glyph): a per-row pass paints with a line
    /// height `2 * gap` taller than the row, gpui centring the text in it,
    /// so the rows its pass did not want stand `2 * gap` clear of its own
    /// and its band can reach `gap` past the row on both sides without
    /// showing any of them. A run's background fills the line height, so
    /// its pass asks for no gap.
    fn text_bands(&self, origin: Point<Pixels>, gap: Pixels) -> Vec<TextPass> {
        text_passes(origin, self.row_height, &self.lifts, self.rows(), gap)
    }

    fn rows(&self) -> usize {
        match &self.rtl {
            Some(rtl) => rtl.rows.len().max(1),
            None => self.line.wrap_boundaries().len() + 1,
        }
    }

    /// Whether the line runs right to left.
    fn is_rtl(&self) -> bool {
        self.rtl.is_some()
    }

    /// The boxes the display bytes `s..e` cover, one per row they touch,
    /// as `(row, left, right)` from the text's left edge; a row in the
    /// middle of the range runs the text's full `width` on a
    /// left-to-right line and the row's own extent on a right-to-left one.
    fn range_boxes(&self, s: usize, e: usize, width: Pixels) -> Vec<(usize, Pixels, Pixels)> {
        if let Some(rtl) = &self.rtl {
            let (rs, re) = (rtl.row_of(s), rtl.row_of(e));
            return (rs..=re)
                .map(|r| {
                    let row = &rtl.rows[r];
                    let a = if r == rs { s } else { row.range.start };
                    let b = if r == re { e } else { row.range.end };
                    let off = rtl.offset(r);
                    let xa = off + px(row.map.caret_x(a.saturating_sub(row.range.start)));
                    let xb = off + px(row.map.caret_x(b.saturating_sub(row.range.start)));
                    (r, xa.min(xb), xa.max(xb))
                })
                .collect();
        }
        let (rs, xs) = self.display_row_and_x(s);
        let (re, xe) = self.display_row_and_x(e);
        (rs..=re)
            .map(|r| {
                let x0 = if r == rs { xs } else { px(0.) };
                let x1 = if r == re { xe } else { width };
                (r, x0, x1)
            })
            .collect()
    }

    fn height(&self) -> Pixels {
        self.row_top(self.rows())
    }

    /// The display byte each wrapped row after the first begins at.
    fn row_starts(&self) -> Vec<usize> {
        if let Some(rtl) = &self.rtl {
            return rtl.rows.iter().skip(1).map(|r| r.range.start).collect();
        }
        let layout = &self.line.unwrapped_layout;
        self.line
            .wrap_boundaries()
            .iter()
            .map(move |b| layout.runs[b.run_ix].glyphs[b.glyph_ix].index)
            .collect()
    }

    /// The wrapped row and x of source byte `col`.
    fn row_and_x(&self, col: usize) -> (usize, Pixels) {
        self.display_row_and_x(self.display.to_display(col))
    }

    /// How far source column `col` stands from the point `x` on `row`:
    /// what picks the nearer edge of a grapheme cluster a click or a
    /// vertical move fell inside. A column on another row (a wrap inside
    /// the cluster) is never nearer than one on the row asked for.
    fn distance(&self, col: usize, row: usize, x: Pixels) -> f32 {
        let (r, cx) = self.row_and_x(col);
        if r == row {
            f32::from(cx - x).abs()
        } else {
            f32::INFINITY
        }
    }

    /// Where display byte `d` stands from the line's top-left corner: the
    /// top of its row's text, which a picture on the row stands over.
    fn display_point(&self, d: usize) -> Point<Pixels> {
        let (row, x) = self.display_row_and_x(d);
        point(x, self.text_top(row))
    }

    /// The wrapped row and x of display byte `d`.
    fn display_row_and_x(&self, d: usize) -> (usize, Pixels) {
        if self.row_height <= px(0.) {
            return (0, px(0.));
        }
        if let Some(rtl) = &self.rtl {
            return rtl.caret(d);
        }
        if self.row_starts().contains(&d) {
            // gpui reports a byte that falls on a wrap point at the right
            // edge of the row before, which strands the caret a row above
            // the text it is in and leaves Home with nowhere for End to go.
            return (wrap::row_of(self.row_starts(), d), px(0.));
        }
        match self.line.position_for_index(d, self.row_height) {
            Some(p) => ((p.y / self.row_height).round() as usize, p.x),
            None => (0, px(0.)),
        }
    }

    /// The display byte nearest `x` on `row`.
    fn display_index_at(&self, x: Pixels, row: usize) -> usize {
        let row = row.min(self.rows() - 1);
        if let Some(rtl) = &self.rtl {
            let Some(r) = rtl.rows.get(row) else {
                return 0;
            };
            return r.range.start + r.map.index_at(f32::from(x - rtl.offset(row)));
        }
        self.line
            .closest_index_for_position(
                point(x.max(px(0.)), self.row_height * row as f32),
                self.row_height,
            )
            .unwrap_or_else(|i| i)
    }

    /// The display byte of the glyph `x` sits inside on `row`, or `None`
    /// when the point is left of the text or past the end of the row.
    ///
    /// A click on a rendered construct asks this rather than
    /// `display_index_at`, which clamps an out-of-range point onto the
    /// nearest character and so would hand a click in the left margin, or
    /// in the blank space after the last glyph, to whatever construct
    /// happens to sit at that end of the line.
    fn glyph_index_at(&self, x: Pixels, row: usize) -> Option<usize> {
        if row >= self.rows() {
            return None;
        }
        if let Some(rtl) = &self.rtl {
            let r = rtl.rows.get(row)?;
            return r
                .map
                .glyph_at(f32::from(x - rtl.offset(row)))
                .map(|b| r.range.start + b);
        }
        self.line
            .index_for_position(point(x, self.row_height * row as f32), self.row_height)
            .ok()
    }

    /// The source byte nearest `x` on `row`.
    fn index_at(&self, x: Pixels, row: usize) -> usize {
        self.to_source(self.display_index_at(x, row))
    }

    /// The source byte display byte `d` stands for.
    fn to_source(&self, d: usize) -> usize {
        source_index(&self.display, d)
    }
}

/// The source byte display byte `d` stands for.
///
/// `DisplayLine::to_source` answers with the piece that spans `d`, and
/// markup hidden at the end of a line is a substitution that displays
/// nothing, so it spans nothing and the end of the display falls back
/// into the copied piece before it — inside the construct that markup
/// closes. The end of the display is the end of the source line instead,
/// which is where a click past the last glyph of `see [[Welcome]]` should
/// put the caret: after the `]]`, not between `Welcome` and it.
fn source_index(display: &DisplayLine, d: usize) -> usize {
    if d < display.text.len() {
        return display.to_source(d);
    }
    display
        .pieces
        .iter()
        .map(|p| match p {
            Piece::Copy { source, len, .. } => source + len,
            Piece::Sub { source, .. } => source.end,
        })
        .max()
        .unwrap_or(0)
}

/// Where a mouse point landed, resolved against the last frame's layout.
struct Hit {
    line: usize,
    shaped: Shaped,
    /// The display byte nearest the point: where a click puts the caret,
    /// clamped onto the line however far outside the point was.
    display: usize,
    /// The display byte of the glyph under the point, when the point was
    /// on one at all. `None` for the margins and for the blank space past
    /// the end of a row, which no construct is drawn in.
    glyph: Option<usize>,
    /// The wrapped row and the x on the line the point names.
    row: usize,
    x: Pixels,
}

/// A Live Preview widget as painted: the lines it stands for and where.
#[derive(Debug, Clone)]
struct WidgetBox {
    lines: Range<usize>,
    bounds: Bounds<Pixels>,
    /// An embed keeps its clicks (links inside it work); a table or math
    /// block opens for editing when clicked.
    embed: bool,
}

/// Geometry recorded at paint time so input handling can map points to text.
#[derive(Clone, Default)]
struct Layout {
    bounds: Bounds<Pixels>,
    /// Widgets painted in the last frame.
    widgets: Vec<WidgetBox>,
    line_height: Pixels,
    font_size: Pixels,
    text_style: Option<TextStyle>,
    wrap_width: Option<Pixels>,
    /// Left edge of the text.
    content_x: Pixels,
    visible: Vec<VisibleLine>,
    cursor_line: Option<Arc<Shaped>>,
    /// Top of the cursor's line in window coordinates.
    cursor_top: Pixels,
    /// The scrollbar's track and thumb, when the note overflows the view.
    scrollbar: Option<Scrollbar>,
    /// Time spent shaping the visible lines in the last frame.
    prepaint_ms: f64,
}

/// Vertical scrollbar geometry in window coordinates. Positions are
/// line-based: the thumb sits at the first visible line's share of the
/// lines the view can start at, and is as tall as the share of lines the
/// last screenful holds, so no full layout pass is ever needed. Both are
/// fixed for a given note and view, so the thumb keeps its size as it
/// moves; the lines on screen at any one scroll position are not (wrapped
/// lines and widgets come and go) and must not drive it.
#[derive(Debug, Clone, Copy)]
struct Scrollbar {
    track: Bounds<Pixels>,
    thumb: Bounds<Pixels>,
    /// Lines the thumb can be dragged across: the last line the view can
    /// start at before the note's end reaches its bottom.
    scrollable_lines: usize,
}

impl Scrollbar {
    /// Lays the thumb out for a view starting `first` lines (fractional,
    /// for the part of a line scrolled off the top) into `count` lines,
    /// where `last_top` is the last line the view can start at; `None`
    /// when everything fits.
    fn layout(
        track: Bounds<Pixels>,
        count: usize,
        first: f32,
        last_top: usize,
        fits: bool,
    ) -> Option<Scrollbar> {
        if fits || last_top == 0 || count <= last_top || track.size.height <= px(0.) {
            return None;
        }
        let track_h = track.size.height;
        let end_lines = count - last_top;
        let thumb_h = (track_h * (end_lines as f32 / count as f32))
            .max(px(SCROLLBAR_MIN_THUMB))
            .min(track_h);
        let scrollable_lines = last_top;
        let frac = (first / scrollable_lines as f32).clamp(0., 1.);
        let top = track.origin.y + (track_h - thumb_h) * frac;
        let inset = px(3.);
        Some(Scrollbar {
            track,
            thumb: Bounds::new(
                point(track.origin.x + inset, top),
                size(track.size.width - inset * 2., thumb_h),
            ),
            scrollable_lines,
        })
    }

    /// The first visible line for a thumb whose top is at `y`.
    fn line_for_thumb_top(&self, y: Pixels) -> usize {
        let room = self.track.size.height - self.thumb.size.height;
        if room <= px(0.) {
            return 0;
        }
        let frac = ((y - self.track.origin.y) / room).clamp(0., 1.);
        (frac * self.scrollable_lines as f32).round() as usize
    }
}

pub struct Editor {
    focus_handle: FocusHandle,
    /// The vault-relative path of the file in the buffer, empty when no
    /// file is behind it. The shell reads it that way: an empty name is
    /// what tells it to paint its empty state instead of this view, and to
    /// save nothing.
    pub name: SharedString,
    /// The text, its line index, the selections and the undo history; the
    /// bytes this view writes back are all decided there.
    buf: TextBuffer,
    /// Vim's state while `vimMode` is on. Its normal and visual modes take
    /// every key; insert mode is this editor's own typing.
    vim: Option<Vim>,
    scroll_line: usize,
    /// Pixels of `scroll_line` scrolled above the top of the view.
    scroll_px: Pixels,
    /// Reveal the cursor in the next frame (set when no window was at hand).
    pending_reveal: bool,
    /// The view was last moved by a scroll of the user's own (the wheel, the
    /// scrollbar, a page key) rather than by a reveal of the cursor. A widget
    /// that turns out taller than its estimate, or a parse that changes the
    /// widgets, re-reveals the cursor only while this is off: the correction
    /// is for a view that was following the cursor, and a view scrolled away
    /// from it would be thrown back to it as each unmeasured widget came in.
    scrolled_away: bool,
    /// The line that was at the top of the view before a scroll upwards the
    /// next frame has yet to draw. The scroll walked up over the widgets
    /// above it at `height_of`'s word, which for one never painted is a row
    /// per source line; the frame that measures them moves the view by what
    /// that was out (`scroll_fix`), so the wheel moves the text by the
    /// distance it asked for whatever came in at the top.
    entered_above: Option<usize>,
    /// The pending reveal puts the cursor's row at the vertical centre of
    /// the view rather than scrolling the least that shows it: what an
    /// Outline row's click does in Obsidian.
    pending_center: bool,
    dragging: bool,
    /// Dragging the scrollbar thumb: the grab point's offset from its top.
    thumb_drag: Option<Pixels>,
    find: FindState,
    _subscriptions: Vec<Subscription>,
    /// The note's misspelled words, from the same parse as the highlights
    /// (empty with the spellchecker off).
    spelling: crate::spellcheck::NoteSpelling,
    /// The caret right after a typed letter: the word ending there is
    /// still being typed and is not checked yet.
    spell_typing: Option<usize>,
    highlights: Arc<Vec<Vec<HighlightSpan>>>,
    /// Syntax highlighting inside fenced blocks, per line, from the same
    /// parse as `highlights`.
    code_runs: Arc<Vec<Vec<CodeRun>>>,
    /// Live Preview's block widgets with the lines each covers, from the
    /// same parse as the highlights.
    widgets: Arc<Vec<(Range<usize>, Widget)>>,
    /// Live Preview's code-block flairs by opening line, from that same
    /// parse. Only Live Preview paints them, which is where Obsidian has
    /// them: source mode showed none at all.
    flairs: Arc<Vec<Flair>>,
    /// Height of each widget as last painted, by first line; an unpainted
    /// one is taken as one row per source line.
    widget_heights: HashMap<usize, Pixels>,
    /// Where each row of a table was last laid out, by the table's first
    /// line: its top under the table's own and its height, the header
    /// first. The caret of a table's cell is on one of them, not on a line
    /// of its own.
    table_rows: HashMap<usize, Vec<(Pixels, Pixels)>>,
    /// The pictures Live Preview draws inside lines of text, by the source
    /// of the span naming each, from the same parse (`line_pictures`).
    pictures: Arc<HashMap<String, Embed>>,
    /// A remote picture's own size once gpui has loaded it, by URL: what a
    /// remote image with no size hint is drawn at. One not loaded yet
    /// shows its source.
    remote_sizes: RefCell<HashMap<String, (f32, f32)>>,
    /// Remote pictures a line wanted and found no size for, asked of
    /// gpui's image cache in the next prepaint.
    remote_wanted: RefCell<Vec<String>>,
    /// Remote pictures gpui failed to load since the note was put in this
    /// editor, which show their alt text: Live Preview does not ask for
    /// one again while the note stays open in it (observed).
    remote_failed: RefCell<HashSet<String>>,
    /// The note now loading was opened into the leaf: once its parse lands,
    /// its remote pictures that failed to load are asked for again.
    remote_opened: bool,
    /// The no-break spaces inline math is shaped as, measured in the text
    /// font at the font size they were measured for; `None` before the
    /// first frame, when nothing has been measured and inline math shows
    /// its source with the dollars hidden.
    spaces: Option<(Pixels, SpaceWidths)>,
    /// What measures a scripted run (`<sup>`, `<sub>`, `<small>`) of an
    /// inline HTML element for its placeholder: the text system and the
    /// body font, caught in the same frame as `spaces`.
    script_measure: Option<(Rc<WindowTextSystem>, Font)>,
    /// Resolves embeds for the widgets; `None` before a vault is open.
    embed_source: Option<Arc<dyn EmbedSource + Send + Sync>>,
    /// The live views behind the note's embedded bases, shared with the
    /// workspace that made them; `None` until it hands them over.
    embed_views: Option<crate::bases::embed::EmbedViews>,
    build_options: BuildOptions,
    /// The vault's `types.json`, for the type each property row shows.
    property_types: PropertyTypes,
    /// `propertiesInDocument`: the table, nothing, or the raw YAML.
    properties_in_document: PropertiesInDocument,
    /// The properties field being typed into, if any. While it is open the
    /// editor's keys go to the field instead of the document, and the
    /// document changes once on commit rather than per keystroke.
    property_field: Option<Field>,
    /// See [`Editor::set_scratch`].
    scratch: bool,
    /// The suggestion list that goes with `property_field` as it stands;
    /// see [`property_suggest`].
    property_suggest: RefCell<Option<property_suggest::PropertySuggest>>,
    /// What the vault's notes hold under each property, read once for as
    /// long as it holds; see [`property_suggest::VaultScan`].
    property_scan: Rc<RefCell<property_suggest::VaultScan>>,
    /// The composition of a field [`Editor::commit_open_fields`] wrote and
    /// closed under the input method.
    left_composition: inline_field::LeftComposition,
    /// The pill a Backspace in the open list field selected, by item index.
    /// Obsidian's Backspace takes two presses — the first moves focus from
    /// the trailing input to the last pill, the second removes it — so the
    /// selection between them lives here. It belongs to `property_field`
    /// and goes with it, and anything but another Backspace clears it.
    selected_pill: Option<usize>,
    /// Whether the properties block is collapsed.
    properties_folded: bool,
    /// Callouts whose fold state the reader flipped, by title id — the same
    /// set the reading view keeps, and with the same caveat: the ids are the
    /// model builder's counters, so they only mean anything for the note
    /// that produced them.
    callout_folds: HashSet<usize>,
    /// The lines that can fold, from the same parse as the highlights.
    foldables: Arc<Vec<Foldable>>,
    /// The heading and list folds of this note, by key; resolved against
    /// `foldables` after every parse.
    folds: fold::Folds,
    /// The hidden line runs the folds come to, `(first, last)` inclusive.
    hidden: Vec<(usize, usize)>,
    /// A record restored from the store before the first parse delivered
    /// the foldables it is resolved against.
    pending_folds: Option<Vec<usize>>,
    /// The line under the pointer, for the fold indicator it reveals.
    hover_line: Option<usize>,
    /// The link page preview was last told the pointer is on: its line and
    /// source range, so a move along the same link reports nothing.
    hovered_link: Option<(usize, Range<usize>)>,
    /// The property whose type menu is open.
    property_menu: Option<String>,
    /// Whether that menu's "Property type" submenu is open.
    property_menu_types: bool,
    /// What the menu's Copy or Cut last put on the clipboard. Paste takes
    /// the clipboard only while it still holds this: Obsidian pastes its
    /// own `obsidian/properties` format and ignores plain text, YAML or not.
    copied_property: Option<String>,
    /// Which surface `property_field`, `selected_pill` and `property_menu`
    /// belong to: the note's own block, the File properties pane, or the
    /// reading view's block. The other two edit through this editor -- the
    /// same field, keys and writer -- and each surface draws the field only
    /// when it is its own, so a field opened in the pane has no twin caret
    /// in Live Preview's block.
    property_surface: PropertySurface,
    /// The table cell being typed into. Like a properties field, the keys
    /// go to it while it is open and the document changes once, on commit.
    table_field: Option<CellEdit>,
    /// Where the context menu was raised, for its Edit link and Edit tag.
    menu_at: usize,
    /// The row or column a handle press selected, and the handle drag in
    /// progress, drawn by the table widget.
    table_select: Option<TableSelect>,
    table_drag: Option<TableDragView>,
    /// The cell a right press has just landed in, and where: the table
    /// widget names it before the press reaches whatever raises a menu.
    table_menu: Option<(Point<Pixels>, (usize, usize, usize))>,
    /// The left press that has just landed on a link in a rendered block
    /// ([`Editor::widget_link_pressed`]).
    widget_link: Option<WidgetLinkPress>,
    /// The note's inline title while it is being edited: Obsidian's
    /// `.inline-title` is a field in its resting state, entered by a click or
    /// by Arrow Up from the first line.
    title_edit: Option<inline_field::Editing>,
    /// Hears the editor lose the keyboard while the title is open. Made in
    /// the window the title was opened in, which for a popout is not the one
    /// the editor was made in.
    title_blur: Option<Subscription>,
    /// Where the open title was last painted, which a click is measured
    /// against, and the box the title occupies while the top of the note is
    /// in view (written at paint, read by the next press).
    title_layout: Rc<RefCell<Option<inline_field::Layout>>>,
    title_hit: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The open autocompletion popup, with the rows it is offering.
    suggest: Option<SuggestState>,
    /// The vault the suggester reads; `None` until one is open.
    suggest_vault: Option<Arc<VaultState>>,
    /// `newLinkFormat` and `useMarkdownLinks`, for the links it writes.
    link_options: suggest::Options,
    /// The Slash commands core plugin is on: `/` offers commands.
    slash_enabled: bool,
    /// The commands a slash popup lists, asked of the workspace when a `/`
    /// opens one ([`EditorEvent::SlashCommands`]) and kept while it is open.
    slash_commands: Option<SlashCommands>,
    /// The undo depth before an accepted row took its `/query` out, until
    /// the workspace has run the command: then the removal and whatever
    /// the command wrote are one undo step, as in Obsidian.
    slash_undo_from: Option<usize>,
    generation: u64,
    pub stats: ParseStats,
    layout: Layout,
    palette: Palette,
    pending_parse: Option<Task<()>>,
    /// An edit arrived while a parse was running; parse again when it lands.
    parse_queued: bool,
    readable_line_length: bool,
    /// Whether a trackpad pinch over the note steps the text size (with
    /// "Quick font size adjustment" on); off for a canvas card's editor,
    /// where the pinch zooms the canvas.
    pinch_font_size: bool,
    /// `showInlineTitle`: the note's name at h1 size above its first line,
    /// in the header the view reserves above line 0 (see `header_height`).
    show_inline_title: bool,
    /// The title a canvas card's editor shows in place of the file's name,
    /// and the title is then no rename field: see [`Editor::set_fixed_title`].
    fixed_title: Option<SharedString>,
    /// Live Preview: markers hidden and constructs rendered in place,
    /// except where the cursor is.
    live_preview: bool,
    /// Enter continues list and quote markers (`smartIndentList`).
    smart_indent_list: bool,
    /// Tab inserts a tab (`useTab`) or `tab_size` spaces.
    use_tab: bool,
    tab_size: u8,
    /// `autoConvertHtml`: a paste of copied rich text writes it as
    /// Markdown rather than as its plain text.
    convert_html: bool,
    /// Files from outside the app being dragged over the editor, until the
    /// release drops them or the pointer leaves.
    drop_hover: Option<Vec<std::path::PathBuf>>,
    /// `showLineNumber`, `showIndentGuide` and `rightToLeft`: what the
    /// editor draws beside its text, and which side.
    chrome: gutter::Chrome,
    /// Shaping time per painted frame since the note was opened.
    pub frame_samples: Sample,
    /// Parse time per completed decoration pass since the note was opened.
    pub parse_samples: Sample,
    /// The spellcheck's share of each pass (inside `parse_samples`).
    pub spell_samples: Sample,
    /// Edit-to-decoration latency, including waiting for the background thread.
    pub parse_latency: Sample,
    /// What the host draws under the note's last line: the backlinks
    /// block (`backlink:toggle-backlinks-in-document`), the last child of
    /// Obsidian's `.cm-sizer`. Built at prepaint, so it reads the host's
    /// state as it is that frame; `None` from the builder draws nothing.
    footer: Option<crate::reading::view::FooterBuilder>,
    /// The footer's height as last laid out. For the scroll maths it
    /// belongs to the last line, the way the header belongs to line 0.
    footer_height: Pixels,
    /// Where the footer was last painted: a press there is the footer's.
    footer_hit: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The footer came out shorter than last frame: the scroll is clamped
    /// to the new end once the frame is laid out.
    footer_shrank: bool,
    /// The caret's blink: the document's bar or Vim's block, and the
    /// caret of whichever field the editor has open (the inline title, a
    /// property, a table cell), which all share the editor's focus.
    caret_blink: crate::caret::CaretBlink,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Editor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Editor {
        let query = cx.new(|cx| TextInput::new("Find", cx));
        let replacement = cx.new(|cx| TextInput::new("Replace", cx));
        let subscriptions =
            vec![
                cx.subscribe_in(&query, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Changed => this.query_changed(cx),
                        InputEvent::Submit => this.find_step(true, cx),
                        InputEvent::Cancel => this.close_find(&CloseFind, window, cx),
                        InputEvent::Up | InputEvent::Down => {}
                    }
                }),
                cx.subscribe_in(
                    &replacement,
                    window,
                    |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::Submit => this.replace_next(cx),
                        InputEvent::Cancel => this.close_find(&CloseFind, window, cx),
                        InputEvent::Changed | InputEvent::Up | InputEvent::Down => {}
                    },
                ),
                // Languages, custom words or the setting changed: recheck.
                cx.observe_global::<crate::spellcheck::Spelling>(|this, cx| this.request_parse(cx)),
            ];
        Editor {
            focus_handle: cx.focus_handle(),
            find: FindState {
                open: false,
                replace_shown: false,
                query,
                replacement,
                opts: find::Options::default(),
                matches: Vec::new(),
                current: None,
            },
            _subscriptions: subscriptions,
            spelling: Default::default(),
            spell_typing: None,
            // A view that has not been given a file yet belongs to none,
            // and a placeholder name here would read as one: the shell
            // would mount this editor on launch over an empty vault and
            // take a whole note's worth of typing that nothing saves.
            name: SharedString::default(),
            buf: TextBuffer::new(),
            scroll_line: 0,
            scroll_px: px(0.),
            pending_reveal: false,
            scrolled_away: false,
            entered_above: None,
            pending_center: false,
            vim: None,
            dragging: false,
            thumb_drag: None,
            highlights: Arc::new(vec![Vec::new()]),
            code_runs: Arc::new(vec![Vec::new()]),
            widgets: Arc::new(Vec::new()),
            flairs: Arc::new(Vec::new()),
            widget_heights: HashMap::new(),
            table_rows: HashMap::new(),
            pictures: Arc::new(HashMap::new()),
            remote_sizes: RefCell::new(HashMap::new()),
            remote_wanted: RefCell::new(Vec::new()),
            remote_failed: RefCell::new(HashSet::new()),
            remote_opened: false,
            spaces: None,
            script_measure: None,
            embed_source: None,
            embed_views: None,
            build_options: BuildOptions::default(),
            property_types: PropertyTypes::default(),
            properties_in_document: PropertiesInDocument::default(),
            property_field: None,
            scratch: false,
            property_suggest: RefCell::new(None),
            property_scan: Rc::default(),
            left_composition: inline_field::LeftComposition::default(),
            selected_pill: None,
            properties_folded: false,
            callout_folds: HashSet::new(),
            foldables: Arc::new(Vec::new()),
            folds: fold::Folds::default(),
            hidden: Vec::new(),
            pending_folds: None,
            hover_line: None,
            hovered_link: None,
            property_menu: None,
            property_menu_types: false,
            copied_property: None,
            property_surface: PropertySurface::Note,
            table_field: None,
            menu_at: 0,
            table_select: None,
            table_drag: None,
            table_menu: None,
            widget_link: None,
            title_edit: None,
            title_blur: None,
            title_layout: Rc::new(RefCell::new(None)),
            title_hit: Rc::new(Cell::new(None)),
            footer: None,
            footer_height: px(0.),
            footer_hit: Rc::new(Cell::new(None)),
            footer_shrank: false,
            caret_blink: crate::caret::CaretBlink::default(),
            suggest: None,
            suggest_vault: None,
            link_options: suggest::Options::default(),
            slash_enabled: false,
            slash_commands: None,
            slash_undo_from: None,
            generation: 0,
            stats: ParseStats::default(),
            layout: Layout::default(),
            palette: Palette::default(),
            pending_parse: None,
            parse_queued: false,
            readable_line_length: true,
            pinch_font_size: true,
            show_inline_title: true,
            fixed_title: None,
            live_preview: false,
            smart_indent_list: true,
            use_tab: true,
            tab_size: 4,
            convert_html: true,
            drop_hover: None,
            chrome: gutter::Chrome::default(),
            frame_samples: Sample::default(),
            parse_samples: Sample::default(),
            spell_samples: Sample::default(),
            parse_latency: Sample::default(),
        }
    }

    /// Replaces the buffer with a file's raw text, remembering its BOM and
    /// line endings; the cursor goes to the start.
    pub fn set_text(&mut self, name: impl Into<SharedString>, raw: String, cx: &mut Context<Self>) {
        let name = name.into();
        if name != self.name {
            // Opening another note is a blur of this one's title, and the
            // rename it asks for is this one's.
            self.blur_title(cx);
        }
        self.name = name;
        self.scratch = false;
        self.buf.load(&raw);
        // A note opens in normal mode.
        if let Some(vim) = self.vim.as_mut() {
            vim.reset();
        }
        self.suggest = None;
        self.table_field = None;
        self.title_edit = None;
        // A properties field names a row of the note that was open: left
        // open, the next commit would write it into this one.
        self.property_field = None;
        self.selected_pill = None;
        self.property_menu = None;
        self.property_surface = PropertySurface::Note;
        // Fold ids are per-note counters, so another note's would collapse
        // whichever callout happened to land on the same number.
        self.callout_folds.clear();
        self.foldables = Arc::new(Vec::new());
        self.folds = fold::Folds::default();
        self.hidden.clear();
        self.pending_folds = None;
        self.hover_line = None;
        self.properties_folded = false;
        self.buf.head = 0;
        self.buf.anchor = 0;
        self.widgets = Arc::new(Vec::new());
        self.pictures = Arc::new(HashMap::new());
        // What failed for the note that was open is gpui's cache's to
        // answer for this one: a picture it still holds as failed shows its
        // alt again without a request.
        self.remote_failed.borrow_mut().clear();
        self.remote_opened = false;
        self.flairs = Arc::new(Vec::new());
        // The spans are byte ranges in the lines of the note that was open:
        // until this one's parse lands its lines are drawn plain rather
        // than in another note's styles.
        self.highlights = Arc::new(vec![Vec::new()]);
        self.code_runs = Arc::new(vec![Vec::new()]);
        self.widget_heights.clear();
        self.table_rows.clear();
        self.sync_embed_views(cx);
        self.scroll_line = 0;
        self.scroll_px = px(0.);
        self.scrolled_away = false;
        self.entered_above = None;
        self.frame_samples = Sample::default();
        self.parse_samples = Sample::default();
        self.spell_samples = Sample::default();
        self.parse_latency = Sample::default();
        // The matches point into the note that was open; drop them rather
        // than let the panel count or step through another note's offsets.
        self.find.matches.clear();
        self.find.current = None;
        self.refresh_matches(cx);
        self.request_parse(cx);
        cx.notify();
    }

    /// The note just handed over with [`Editor::set_text`] was opened into
    /// the leaf: when its parse lands, the remote pictures in its lines and
    /// widgets that failed to load are asked for again, once each, as
    /// Obsidian's Live Preview does when it opens a note and at no other
    /// time ([[Specification#The 2026-12-24 pass: when a failed remote image is asked for again]]).
    pub fn opened_note(&mut self) {
        self.remote_opened = true;
    }

    /// The buffer's file moved: keep the text, remember the new path.
    pub fn set_name(&mut self, name: impl Into<SharedString>) {
        self.name = name.into();
    }

    /// Replaces the buffer after the file changed on disk, keeping the
    /// cursor and scroll position where they were (clamped to the new text).
    pub fn reload(&mut self, raw: String, cx: &mut Context<Self>) {
        // Something being typed keeps its place, which a buffer loaded anew
        // has none of: an input method's next keys would go in beside the
        // half composed text instead of over it, and a table cell's to
        // wherever its offset is now. The autosave leaves the buffer clean
        // in the middle of both.
        if self.buf.marked.is_some() || self.table_field.is_some() {
            if self.table_field.as_ref().is_some_and(|c| c.typed.is_none()) {
                // Its text is in no document yet.
                self.commit_table_field(None, cx, None);
            }
            if self.merge_file(&raw, cx) || self.buf.is_dirty() {
                return;
            }
        }
        let (head, anchor) = (self.buf.head, self.buf.anchor);
        self.suggest = None;
        self.table_field = None;
        self.title_edit = None;
        self.buf.load(&raw);
        (self.buf.anchor, self.buf.head) = self.buf.clamp_sel(anchor, head);
        self.scroll_line = self.scroll_line.min(self.line_count() - 1);
        self.request_parse(cx);
        cx.notify();
    }

    /// Takes bytes the workspace just wrote to this note on another view's
    /// behalf (a Bases cell edit, or its undo) as one step of the note's own
    /// history, the way Obsidian's open editor does, instead of a
    /// [`Editor::reload`] that drops the history. The buffer stays clean.
    pub fn absorb(&mut self, raw: &str, cx: &mut Context<Self>) {
        self.suggest = None;
        self.table_field = None;
        self.title_edit = None;
        self.buf.absorb_file(raw);
        self.scroll_line = self.scroll_line.min(self.line_count() - 1);
        self.request_parse(cx);
        cx.notify();
    }

    /// Whether [`Editor::absorb`] may hand this view the note as another
    /// view of it just saved it: nothing here is unsaved, and nothing open
    /// has a place in the text -- a composition, a table cell. A property
    /// field has none: it is written by its key, into the text there is
    /// when it is left.
    pub fn takes_a_save(&self) -> bool {
        !self.buf.is_dirty() && self.buf.marked.is_none() && self.table_field.is_none()
    }

    /// Takes in what another program wrote to the note beside the unsaved
    /// edits, as one undo step ([`scoria_text::TextBuffer::merge_file`]).
    /// The caret, an open composition, an open table cell and the lines on
    /// screen stay with their text. False, with nothing changed, when the two
    /// are in each other's way.
    pub fn merge_file(&mut self, raw: &str, cx: &mut Context<Self>) -> bool {
        let Some(edits) = self.buf.merge_plan(raw) else {
            return false;
        };
        let (top, cell) = (self.top_after(&edits), self.cell_after(&edits));
        self.buf.merge_file(raw);
        self.took_outside(top, cx);
        self.reopen_cell(cell, cx);
        true
    }

    /// The open table cell once `edits` are made: an offset in it, its text
    /// and the caret there. `None` for a cell whose text is not in the
    /// document until it is left.
    fn cell_after(&self, edits: &[(Range<usize>, String)]) -> Option<(usize, String, usize)> {
        let cell = self.table_field.as_ref()?;
        let at = cell.typed.as_ref()?.text_start();
        let at = scoria_text::merge::moved_offset(self.buf.text(), edits, at);
        Some((at, cell.field.text.clone(), cell.field.cursor))
    }

    fn reopen_cell(&mut self, cell: Option<(usize, String, usize)>, cx: &mut Context<Self>) {
        let Some((at, text, cursor)) = cell else {
            return;
        };
        self.open_cell(at..at, cx);
        // Spaces at the ends of what is typed are padding to the table, so
        // the text is the field's own.
        match self.table_field.as_mut() {
            Some(open) if open.field.text.trim() == text.trim() => {
                (open.field.text, open.field.cursor) = (text, cursor);
                self.sync_table_field(cx);
            }
            _ => {}
        }
    }

    /// Replaces the unsaved edits with the file, as one step undo can take
    /// back ([`scoria_text::TextBuffer::take_file`]).
    pub fn take_file(&mut self, raw: &str, cx: &mut Context<Self>) {
        self.buf.take_file(raw);
        self.took_outside(self.scroll_line, cx);
    }

    /// Makes `edits`, another program's change that the canvas merged for a
    /// card, as one undo step.
    pub fn take_outside(&mut self, edits: Vec<(Range<usize>, String)>, cx: &mut Context<Self>) {
        let (top, cell) = (self.top_after(&edits), self.cell_after(&edits));
        self.buf.take_outside(edits);
        self.took_outside(top, cx);
        self.reopen_cell(cell, cx);
    }

    /// The line at the top of the view once `edits` are made.
    fn top_after(&self, edits: &[(Range<usize>, String)]) -> usize {
        let line = self.scroll_line.min(self.line_count() - 1);
        let start = self.buf.line_starts()[line];
        let to = scoria_text::merge::moved_offset(self.buf.text(), edits, start);
        let after = scoria_text::merge::apply(self.buf.text(), edits);
        after[..to].matches('\n').count()
    }

    fn took_outside(&mut self, top: usize, cx: &mut Context<Self>) {
        // Each names a place in the text as it was.
        self.suggest = None;
        self.table_field = None;
        self.property_field = None;
        self.property_menu = None;
        self.scroll_line = top.min(self.line_count() - 1);
        self.request_parse(cx);
        self.refresh_matches(cx);
        cx.notify();
    }

    /// Whether something is open that holds places in the text or text of
    /// its own: a composition, a property field or its menu, the
    /// autocompletion popup, a cell of a callout's table. A merge would move
    /// the text from under it, and waits until it is done. Any other table
    /// cell is open for as long as the caret is in its table, which can be
    /// hours: a merge opens it again on its text.
    pub fn is_mid_input(&self) -> bool {
        let cell = self.table_field.as_ref();
        self.buf.marked.is_some()
            || cell.is_some_and(|c| c.typed.is_none() || c.field.marked.is_some())
            || self.property_field.is_some()
            || self.property_menu.is_some()
            || self.suggest.is_some()
    }

    /// See [`scoria_text::TextBuffer::is_withheld`].
    pub fn is_withheld(&self) -> bool {
        self.buf.is_withheld()
    }

    /// The text is in the file, whatever undo took out of it before.
    pub fn end_withholding(&mut self) {
        self.buf.end_withholding();
    }

    /// Marks the text just handed over as made up: it is no vault file's,
    /// and is never saved.
    pub fn set_scratch(&mut self) {
        self.scratch = true;
    }

    pub fn is_scratch(&self) -> bool {
        self.scratch
    }

    /// See [`scoria_text::TextBuffer::can_merge`].
    pub fn can_merge(&self, raw: &str) -> bool {
        self.buf.can_merge(raw)
    }

    /// See [`scoria_text::TextBuffer::settle_file`].
    pub fn settle_file(&mut self, raw: &str) {
        self.buf.settle_file(raw);
    }

    /// The edits are given up: the text is not to be saved. The owner loads
    /// something else next.
    pub fn discard_edits(&mut self) {
        self.buf.mark_saved();
    }

    /// The bytes to write back: the buffer with the file's original line
    /// endings and byte order mark.
    pub fn file_contents(&self) -> String {
        self.buf.file_contents()
    }

    pub fn is_dirty(&self) -> bool {
        self.buf.is_dirty()
    }

    /// The buffer's text, `\n`-ended and without the file's byte order
    /// mark. The reading view is rebuilt from this when the workspace
    /// edits the note while the reader, not the editor, is on screen.
    pub fn text(&self) -> &str {
        self.buf.text()
    }

    /// Whether `raw` (a file's bytes) is this buffer, ignoring the BOM and
    /// line endings the buffer normalizes away.
    pub fn matches_file(&self, raw: &str) -> bool {
        self.buf.matches_file(raw)
    }

    /// Whether `raw` is the bytes this note was loaded from or last saved
    /// as. A save that finds anything else has a change it has not seen,
    /// and the vault is the source of truth.
    pub fn disk_unchanged(&self, raw: &str) -> bool {
        self.buf.disk_unchanged(raw)
    }

    pub fn set_readable_line_length(&mut self, on: bool) {
        self.readable_line_length = on;
    }

    /// Leaves a trackpad pinch to whatever is under the editor (a canvas)
    /// instead of stepping the text size. Ctrl+wheel is unaffected.
    pub fn set_pinch_font_size(&mut self, on: bool) {
        self.pinch_font_size = on;
    }

    pub fn set_show_inline_title(&mut self, on: bool) {
        self.show_inline_title = on;
    }

    /// `showLineNumber`, `showIndentGuide` and `rightToLeft`, which take
    /// effect on the next frame.
    pub fn set_chrome(&mut self, chrome: gutter::Chrome, cx: &mut Context<Self>) {
        if self.chrome != chrome {
            self.chrome = chrome;
            cx.notify();
        }
    }

    /// Hands the editor what to draw under the note's last line.
    pub fn set_footer(&mut self, footer: Option<crate::reading::view::FooterBuilder>) {
        if footer.is_none() {
            self.footer_height = px(0.);
            self.footer_hit.set(None);
        }
        self.footer = footer;
    }

    /// The room the footer takes under `line`: its height on the last
    /// line, nothing on any other.
    fn trail_of(&self, line: usize) -> Pixels {
        if self.footer.is_some() && line + 1 >= self.line_count() {
            self.footer_height
        } else {
            px(0.)
        }
    }

    /// The inline title over the text, if the setting and the file give one.
    fn inline_title(&self) -> Option<&str> {
        if let Some(title) = self.fixed_title.as_deref() {
            return (self.show_inline_title && !title.is_empty()).then_some(title);
        }
        crate::reading::view::shown_title(self.show_inline_title, Some(&self.name))
    }

    /// Gives the editor a title of its own, drawn where the inline title is
    /// and not editable: the editor in a canvas file card, whose title is the
    /// note's name or, over one section of the note, that section's heading
    /// (an empty one draws none). A click on it or Arrow Up from the first
    /// line does not open it, so nothing typed there can rename the file.
    pub fn set_fixed_title(&mut self, title: Option<SharedString>) {
        self.fixed_title = title;
        self.title_edit = None;
    }

    /// The header the view reserves above line 0: the top padding, and the
    /// inline title when there is one — the same height the reading view's
    /// header row has, so the first line sits at one y in both modes. For
    /// the scroll maths it belongs to line 0: `height_of(0)` includes it,
    /// and `scroll_px == 0` on line 0 is the very top of the note. Before
    /// the first frame the font size is unknown and the header is nothing.
    fn header_height(&self) -> Pixels {
        px(crate::reading::view::header_height(
            f32::from(self.layout.font_size),
            self.inline_title().is_some(),
        ))
    }

    /// The top of the row `row_px` into `line`, in the line's own scroll
    /// space: line 0's rows sit under the header.
    fn row_top(&self, line: usize, row_px: Pixels) -> Pixels {
        if line == 0 {
            row_px + self.header_height()
        } else {
            row_px
        }
    }

    /// Switches between Live Preview and Source mode. Widgets are only
    /// built for Live Preview, so switching to it parses again.
    pub fn set_live_preview(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.live_preview != on {
            // The fields are Live Preview's: left open they would be typed
            // into unseen, and what they hold written by nothing.
            self.commit_open_fields(cx);
            self.live_preview = on;
            self.pending_reveal = true;
            if on {
                self.request_parse(cx);
            }
            cx.notify();
        }
    }

    /// Where Live Preview's embeds come from, and the vault's rendering
    /// settings; set once a vault is open.
    pub fn set_vault(
        &mut self,
        source: Option<Arc<dyn EmbedSource + Send + Sync>>,
        opts: BuildOptions,
        cx: &mut Context<Self>,
    ) {
        self.embed_source = source;
        self.build_options = opts;
        self.request_parse(cx);
    }

    /// The registry an embedded base's view comes from. The workspace hands
    /// it over once; the editor syncs it on every parse.
    pub fn set_embed_views(&mut self, views: crate::bases::embed::EmbedViews) {
        self.embed_views = Some(views);
    }

    /// Gives the embedded bases of the current widgets their live views:
    /// new ones made, the ones still there kept with their open panels,
    /// the rest dropped. Run after every parse and when the buffer is
    /// let go of.
    fn sync_embed_views(&mut self, cx: &mut Context<Self>) {
        let Some(views) = self.embed_views.clone() else {
            return;
        };
        let embeds =
            crate::bases::embed::embeds_in_each(self.widgets.iter().map(|(_, w)| &w.block));
        views.sync(cx.entity_id(), &embeds, cx);
    }

    /// Live Preview's **Edit this block** over an embedded base: the caret
    /// goes to the widget's first line, which is what a click on any other
    /// widget does (observed: the button put the caret at the embed's line
    /// and opened no surface, `s22-fix-embed` `livePreview.controls`).
    ///
    /// Over a rendered fence the button selects the fence's content instead,
    /// the caret at its start (observed on a plugin's block and a Mermaid
    /// diagram: from the line after the opening fence to the end of the
    /// line before the closing one, `plugin-fences-live.mjs` `s05`).
    fn edit_block(&mut self, line: usize, cx: &mut Context<Self>) {
        let line = line.min(self.line_count() - 1);
        self.buf.collapse_cursors();
        self.buf.head = self.buf.line_starts()[line];
        self.buf.anchor = self.buf.head;
        let fence = self.widgets.iter().find(|(l, w)| {
            l.start == line && (is_mermaid_block(&w.block) || is_processed_block(&w.block))
        });
        if let Some((lines, _)) = fence.filter(|(l, _)| l.len() >= 2 && l.end <= self.line_count())
        {
            let last = lines.end - 2;
            self.buf.head = self.buf.line_starts()[line + 1];
            self.buf.anchor = self.buf.head.max(
                self.buf.line_starts()[last]
                    + self.buf.line_text(last).trim_end_matches('\r').len(),
            );
        }
        self.buf.goal = None;
        self.buf.marked = None;
        cx.notify();
    }

    /// New render options (`strictLineBreaks` changed in Settings); the
    /// widgets are rebuilt with them.
    pub fn set_build_options(&mut self, opts: BuildOptions, cx: &mut Context<Self>) {
        if self.build_options != opts {
            self.build_options = opts;
            self.request_parse(cx);
        }
    }

    /// Builds the widgets again from the text as it is: what draws a code
    /// block has changed.
    #[cfg(feature = "plugins")]
    pub fn redraw(&mut self, cx: &mut Context<Self>) {
        self.request_parse(cx);
    }

    /// The vault's `types.json`, for the properties widget's type glyphs.
    pub fn set_property_types(&mut self, types: PropertyTypes) {
        self.property_types = types;
    }

    /// `propertiesInDocument` from `app.json`.
    pub fn set_properties_in_document(&mut self, mode: PropertiesInDocument) {
        self.properties_in_document = mode;
    }

    /// `propertiesInDocument` as last set.
    pub fn properties_in_document(&self) -> PropertiesInDocument {
        self.properties_in_document
    }

    /// The vault the autocompletion popup offers rows from. The state is
    /// read through its locks on every keystroke, so a file added or
    /// renamed while the note is open is offered without setting it again.
    pub fn set_suggest_vault(&mut self, state: Arc<VaultState>) {
        self.suggest_vault = Some(state);
    }

    /// `newLinkFormat` and `useMarkdownLinks`: the shape of the links an
    /// accepted suggestion writes.
    pub fn set_link_options(&mut self, opts: suggest::Options) {
        self.link_options = opts;
    }

    /// Whether the Slash commands core plugin is on.
    pub fn set_slash_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.slash_enabled != on {
            self.slash_enabled = on;
            if !on && self.slash_commands.is_some() {
                self.close_suggest(cx);
            }
        }
    }

    /// The workspace's answer to [`EditorEvent::SlashCommands`]: what the
    /// palette would list right now, in its order. The popup opens on it if
    /// the `/` is still there.
    pub fn open_slash(&mut self, commands: SlashCommands, cx: &mut Context<Self>) {
        self.slash_commands = Some(commands);
        self.update_suggest(true, cx);
    }

    /// The workspace ran the command an accepted row named: the removal of
    /// the `/query` and the command's own edits become one undo step.
    pub fn finish_slash_command(&mut self) {
        if let Some(depth) = self.slash_undo_from.take() {
            self.buf.merge_undo_from(depth);
        }
    }

    /// Editor settings from `app.json`: smart lists, and tabs or spaces.
    /// `autoConvertHtml` (on unless `app.json` turns it off).
    pub fn set_convert_html(&mut self, on: bool) {
        self.convert_html = on;
    }

    pub fn set_indent_options(&mut self, smart_indent_list: bool, use_tab: bool, tab_size: u8) {
        self.smart_indent_list = smart_indent_list;
        self.use_tab = use_tab;
        self.tab_size = tab_size;
        if let Some(vim) = self.vim.as_mut() {
            vim.use_tab = use_tab;
            vim.tab_size = tab_size;
        }
    }

    /// `vimMode`: Vim key bindings. Turning them on starts in normal mode.
    pub fn set_vim_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.vim.is_some() {
            return;
        }
        self.vim = on.then(|| {
            let mut vim = Vim::new();
            vim.use_tab = self.use_tab;
            vim.tab_size = self.tab_size;
            vim
        });
        if on {
            self.close_suggest(cx);
        }
        cx.notify();
    }

    /// What the caret's blink watches: every caret and selection, the
    /// text's length and undo depth (an edit that leaves the caret where it
    /// was, Delete or an undo, still changes one of them), the composition,
    /// Vim's block, and the caret of whichever field is open. A change to
    /// any of it shows the caret and starts the blink over.
    fn caret_key(&self, block: Option<usize>) -> u64 {
        let buf = &self.buf;
        let extra: Vec<(usize, usize)> = buf.extra.iter().map(|s| (s.anchor, s.head)).collect();
        crate::caret::key((
            (buf.head, buf.anchor, extra, buf.len(), buf.undo_depth()),
            (buf.marked.clone(), block),
            self.title_edit
                .as_ref()
                .map(inline_field::Editing::caret_key),
            self.property_field
                .as_ref()
                .map(|f| (f.cursor, f.text.as_str(), f.marked.clone())),
            self.table_field.as_ref().map(|c| {
                (
                    c.field.cursor,
                    c.field.text.as_str(),
                    c.field.marked.clone(),
                )
            }),
        ))
    }

    /// The inline title, a property or a table cell is being typed into,
    /// and has the keys whatever Vim's mode.
    fn field_open(&self) -> bool {
        self.title_edit.is_some() || self.property_field.is_some() || self.table_field.is_some()
    }

    /// Vim is on and in a mode where keys are commands, not text.
    fn vim_commands(&self) -> bool {
        !self.field_open()
            && self
                .vim
                .as_ref()
                .is_some_and(|v| v.mode() != vim::Mode::Insert)
    }

    /// Vim's mode by name, for the control socket.
    pub fn vim_mode_name(&self) -> Option<&'static str> {
        self.vim.as_ref().map(|v| match v.mode() {
            vim::Mode::Normal => "normal",
            vim::Mode::Insert => "insert",
            vim::Mode::Visual => "visual",
            vim::Mode::VisualLine => "visual-line",
            vim::Mode::VisualBlock => "visual-block",
        })
    }

    /// Gives Vim one key and brings the view up to date with what it did.
    /// False when the key was not Vim's to take.
    fn vim_key(&mut self, key: vim::Key, window: &mut Window, cx: &mut Context<Self>) -> bool {
        struct Clip<'a>(&'a mut App);
        impl vim::Host for Clip<'_> {
            fn clipboard(&mut self) -> Option<String> {
                self.0.read_from_clipboard().and_then(|item| item.text())
            }
            fn set_clipboard(&mut self, text: &str) {
                self.0
                    .write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            }
        }
        if self.field_open() || self.buf.marked.is_some() {
            return false;
        }
        let Some(mut vim) = self.vim.take() else {
            return false;
        };
        let (first, last) = self.visible_line_range();
        vim.page_lines = last.saturating_sub(first).max(2);
        let out = vim.key(&mut self.buf, key, &mut Clip(cx));
        let insert = vim.mode() == vim::Mode::Insert;
        self.vim = Some(vim);
        if !out.handled {
            return false;
        }
        if out.edited {
            self.after_edit(Some(window), cx);
        } else {
            self.buf.forget_planted();
            self.unfold_at_cursor();
            self.reveal_cursor(window);
            cx.notify();
        }
        if !insert {
            // The popup is for text being typed.
            self.close_suggest(cx);
        }
        match out.view {
            Some(vim::View::Center) => {
                self.pending_center = true;
                self.reveal_cursor(window);
            }
            Some(vim::View::ToggleFold) => self.toggle_fold(cx),
            Some(vim::View::FoldAll) => self.fold_all(cx),
            Some(vim::View::UnfoldAll) => self.unfold_all(cx),
            None => {}
        }
        true
    }

    /// A key no binding took. In Vim's normal and visual modes that is
    /// nearly every key, since the editor's own bindings are in a context
    /// it does not carry then; in insert mode only `Ctrl-[` is Vim's
    /// (Escape arrives through `close_find`).
    fn vim_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.vim.as_ref().map(|v| v.mode()) else {
            return;
        };
        let stroke = &ev.keystroke;
        let mods = stroke.modifiers;
        if mods.platform || mods.alt || mods.function {
            return;
        }
        let one = |s: &str| {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(c),
                _ => None,
            }
        };
        let key = if mods.control {
            match one(&stroke.key) {
                Some(c) => vim::Key::Ctrl(c.to_ascii_lowercase()),
                None => return,
            }
        } else {
            match stroke.key.as_str() {
                "escape" => vim::Key::Esc,
                "enter" => vim::Key::Enter,
                "backspace" => vim::Key::Backspace,
                "delete" => vim::Key::Delete,
                "left" => vim::Key::Left,
                "right" => vim::Key::Right,
                "up" => vim::Key::Up,
                "down" => vim::Key::Down,
                "home" => vim::Key::Home,
                "end" => vim::Key::End,
                "space" => vim::Key::Char(' '),
                name => match stroke.key_char.as_deref().and_then(one) {
                    Some(c) => vim::Key::Char(c),
                    None => match one(name) {
                        Some(c) if mods.shift => vim::Key::Char(c.to_ascii_uppercase()),
                        Some(c) => vim::Key::Char(c),
                        None => return,
                    },
                },
            }
        };
        if mode == vim::Mode::Insert && key != vim::Key::Ctrl('[') {
            return;
        }
        if self.vim_key(key, window, cx) {
            cx.stop_propagation();
        }
    }

    /// `autoPairBrackets` and `autoPairMarkdown`, read from the vault's
    /// `app.json` as each character is typed. The Settings window writes
    /// the config through the same lock, so a toggle takes effect on the
    /// next keystroke without the note being reopened.
    fn auto_pair(&self) -> autopair::Options {
        let Some(state) = &self.suggest_vault else {
            return autopair::Options::default();
        };
        let app = state.app();
        autopair::Options {
            brackets: app.auto_pair_brackets.unwrap_or(true),
            markdown: app.auto_pair_markdown.unwrap_or(true),
        }
    }

    /// Whether the cursor is in a table: the table commands are offered
    /// only then, the way Obsidian's check callback hides them.
    /// Whether `cmd` would do anything at the cursor; the palette lists a
    /// table command only when it would.
    pub fn table_command_applies(&self, cmd: TableCommand) -> bool {
        self.buf.table_command_applies(cmd)
    }

    /// Runs one of Obsidian's table commands at the cursor, rewriting the
    /// whole table as Obsidian does. `false` when it does not apply.
    pub fn table_command(
        &mut self,
        cmd: TableCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.commit_table_field(Some(window), cx, None);
        if !self.buf.table_command(cmd) {
            return false;
        }
        self.after_edit(Some(window), cx);
        true
    }

    /// `editor:insert-table`: an empty two-by-two table after the cursor's
    /// line, with the cursor in its first header cell.
    pub fn insert_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.insert_table() {
            self.after_edit(Some(window), cx);
        }
    }

    /// One of Obsidian's formatting toggles: wraps each selection in
    /// `marker`, or takes the marker off when it is already there.
    pub fn toggle_wrap(&mut self, marker: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.toggle_wrap(marker) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:toggle-checklist-status` (Mod+L): a checkbox on every
    /// selected line that has none, or the one it has flipped, writing
    /// the same bytes a click on the rendered checkbox writes.
    pub fn toggle_checklist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.toggle_checklist() {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:cycle-list-checklist`: bullet, `[ ]`, `[x]`, bullet.
    pub fn cycle_checklist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.cycle_checklist() {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:toggle-highlight-<colour>`: a highlight with its colour
    /// emoji after the opening `==`.
    pub fn toggle_highlight(
        &mut self,
        color: Option<scoria_markdown::HighlightColor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.toggle_wrap_colored("==", color) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:clear-formatting`: the markers inside the selection go.
    pub fn clear_formatting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.clear_formatting() {
            self.after_edit(Some(window), cx);
        }
    }

    /// One of the six insert-block commands at the caret.
    pub fn insert_block(&mut self, kind: BlockInsert, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.insert_block(kind) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:set-heading-<n>`: rewrites the selected lines' `#`s.
    pub fn set_heading(&mut self, level: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.set_heading(level) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:toggle-bullet-list`, `-numbered-list` and `-blockquote`.
    pub fn toggle_line_prefix(
        &mut self,
        kind: LinePrefix,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.toggle_line_prefix(kind) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:delete-paragraph`.
    pub fn delete_paragraph(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.delete_paragraph() {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:swap-line-up` and `-down`.
    pub fn swap_lines(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.swap_lines(up) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:insert-link`, `-wikilink` and `-embed`: the link shape
    /// around the selection, with the caret where the target is typed —
    /// which is where `after_edit` opens the autocompletion popup.
    pub fn insert_link(&mut self, kind: LinkSyntax, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.insert_link(kind) {
            self.after_edit(Some(window), cx);
        }
    }

    /// The primary selection's text.
    pub fn selected_text(&self) -> &str {
        self.buf.selected_text()
    }

    /// Every cursor's selected text, which *Add unique internal link*
    /// checks each of its names with.
    pub fn selected_texts(&self) -> Vec<&str> {
        self.buf.selected_texts()
    }

    /// `insert-unique-link`: `[[inner]]` over every selection, each with
    /// its own name.
    pub fn insert_unique_links(
        &mut self,
        inners: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.insert_unique_links(inners) {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:indent-list` and `-unindent-list`: the same step Tab and
    /// Shift+Tab take.
    pub fn indent_list(&mut self, indent: bool, window: &mut Window, cx: &mut Context<Self>) {
        let moved = if indent {
            self.buf
                .indent(self.use_tab, self.tab_size, self.smart_indent_list)
        } else {
            self.buf
                .outdent(self.use_tab, self.tab_size, self.smart_indent_list)
        };
        if moved {
            self.after_edit(Some(window), cx);
        }
    }

    /// `editor:follow-link`: opens the link the cursor is in, the way
    /// Ctrl+click opens the one under the pointer. False when the cursor
    /// is not in a link.
    pub fn follow_link_at_cursor(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.link_target_at_cursor() else {
            return false;
        };
        cx.emit(EditorEvent::OpenLink(target));
        true
    }

    /// The link under the cursor, for a caller that opens it somewhere
    /// other than this editor's own tab.
    pub fn link_target_at_cursor(&self) -> Option<LinkTarget> {
        let cursor = self.cursor();
        // Not `rendered_only`: a cursor inside a link is exactly what
        // makes Live Preview reveal its source.
        self.link_at(cursor.line, cursor.col, false)
    }

    /// Types `text` at the cursor the way a keystroke does, so the
    /// autocompletion popup opens for it. Used by `--type` to put the popup
    /// on screen for a screenshot, and by the control socket, which drives
    /// the app in place of a keyboard: one character at a time through the
    /// same insertion, so the two cannot disagree about auto-pairing.
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.insert(text)) {
            return;
        }
        if let Some(field) = self.active_field() {
            field.insert(text);
            self.sync_table_field(cx);
            return;
        }
        let mut utf8 = [0u8; 4];
        for ch in text.chars() {
            // Vim's mode can change between two characters of one string.
            if self.vim_commands() {
                self.vim_key(vim::Key::Char(ch), window, cx);
                continue;
            }
            self.type_char(ch.encode_utf8(&mut utf8), EditKind::Typing, window, cx);
        }
    }

    /// Writes `text` at every cursor as one undo step, which is how a
    /// template and the two date commands reach the document.
    pub fn insert_at_cursors(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.insert_at_cursors(text) {
            self.after_edit(Some(window), cx);
        }
    }

    /// Replaces `range` of the text with `text` as one undo step, the caret
    /// left after it: what an extraction leaves where the text was, an
    /// empty `text` included (`replacementText: none` simply cuts).
    pub fn replace_range(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cursor = range.start + text.len();
        self.buf.apply_edits(
            vec![(range, text.to_string())],
            Cursors::at(cursor),
            EditKind::Other,
        );
        self.after_edit(Some(window), cx);
    }

    /// Replaces several ranges in one undo step, `edits` in ascending order
    /// and not overlapping. The caret keeps its place in the text around it:
    /// it moves by what the edits before it added or took away, and one
    /// inside a replaced range goes to that range's end.
    pub fn replace_ranges(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() {
            return;
        }
        let head = self.buf.selection().end;
        let mut delta: isize = 0;
        let mut inside = None;
        for (range, text) in &edits {
            if range.end <= head {
                delta += text.len() as isize - range.len() as isize;
            } else {
                if range.start < head {
                    inside = Some((range.start as isize + delta) as usize + text.len());
                }
                break;
            }
        }
        let cursor = inside.unwrap_or((head as isize + delta).max(0) as usize);
        self.buf
            .apply_edits(edits, Cursors::at(cursor), EditKind::Other);
        self.after_edit(Some(window), cx);
    }

    /// Presses keys by name, for `--press`: the popup's accept keys, and
    /// the keys that move between table cells, so a screenshot can show
    /// what a keystroke leaves behind.
    pub fn press_keys(&mut self, keys: &str, window: &mut Window, cx: &mut Context<Self>) {
        for key in keys.split(',') {
            if self.vim_commands() {
                let key = match key.trim() {
                    "down" => vim::Key::Down,
                    "up" => vim::Key::Up,
                    "escape" => vim::Key::Esc,
                    "enter" => vim::Key::Enter,
                    _ => continue,
                };
                self.vim_key(key, window, cx);
                continue;
            }
            match key.trim() {
                "down" => {
                    self.move_down(&MoveDown, window, cx);
                }
                "up" => {
                    self.move_up(&MoveUp, window, cx);
                }
                "tab" => self.tab(&Tab, window, cx),
                "shift-tab" => self.outdent(&Outdent, window, cx),
                "shift-enter" => self.newline_plain(&NewlinePlain, window, cx),
                "escape" => self.close_find(&CloseFind, window, cx),
                _ => self.newline(&Newline, window, cx),
            }
        }
    }

    /// Opens cell `ix` of the first table in the note for editing, for
    /// `--cell`; clicking one is what does it in the app.
    pub fn edit_cell(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        // The open cell is written first: its last space can move the rest.
        self.commit_table_field(Some(window), cx, None);
        let Some(span) = table::tables(self.buf.text())
            .first()
            .and_then(|t| table::table_at(self.buf.text(), t.start))
            .and_then(|at| at.cells.iter().flatten().nth(ix).cloned())
        else {
            return;
        };
        self.table_action(TableAction::Edit { span, cell: None }, cx);
    }

    /// One step of the self-driving stress run: types, breaks lines, pages
    /// and jumps through the document the way a user would, only faster.
    pub fn stress_step(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        match step % 16 {
            0..=5 => self.replace_text_in_range(None, "word ", window, cx),
            6 => self.newline(&Newline, window, cx),
            7 => self.page_down(&PageDown, window, cx),
            8 => self.move_down(&MoveDown, window, cx),
            9 => self.backspace(&Backspace, window, cx),
            10 => {
                let line = (step * 7919) % self.line_count();
                let at = self.buf.line_starts()[line];
                self.move_to(at, false, window, cx);
            }
            11 => self.move_up(&MoveUp, window, cx),
            12 => self.select_line_end(&SelectLineEnd, window, cx),
            13 => self.select_down(&SelectDown, window, cx),
            14 => self.delete(&Delete, window, cx),
            _ => self.undo(&Undo, window, cx),
        }
    }

    /// Summary of the stress run for the terminal.
    pub fn report(&self) -> String {
        format!(
            "frames {}: shape mean {:.2} ms, max {:.2} ms\nparses {}: parse mean {:.1} ms, max {:.1} ms (spellcheck mean {:.1} ms, max {:.1} ms)\nedit-to-decoration latency mean {:.1} ms, max {:.1} ms\n{} lines, {} KB, {} spans",
            self.frame_samples.count,
            self.frame_samples.mean_ms(),
            self.frame_samples.max_ms,
            self.parse_samples.count,
            self.parse_samples.mean_ms(),
            self.parse_samples.max_ms,
            self.spell_samples.mean_ms(),
            self.spell_samples.max_ms,
            self.parse_latency.mean_ms(),
            self.parse_latency.max_ms,
            self.line_count(),
            self.stats.bytes / 1024,
            self.stats.spans
        )
    }

    pub fn cursor(&self) -> Cursor {
        self.buf.cursor()
    }

    /// The primary selection's byte range, empty at the cursor when
    /// nothing is selected.
    pub fn selection(&self) -> Range<usize> {
        self.buf.selection()
    }

    /// How many cursors there are (one unless Find all or Alt+click added more).
    pub fn cursor_count(&self) -> usize {
        self.buf.cursor_count()
    }

    pub fn line_count(&self) -> usize {
        self.buf.line_count()
    }

    /// Milliseconds the last frame spent shaping visible lines.
    pub fn prepaint_ms(&self) -> f64 {
        self.layout.prepaint_ms
    }

    // ----- the control socket ---------------------------------------------------

    /// The `editor` part of the control socket's state dump: what the
    /// buffer holds, where the cursor is, and what the panels are showing.
    ///
    /// Everything here is read back out of the buffer and the last frame's
    /// layout rather than from state kept alongside them, so a dump can
    /// never disagree with what the keystrokes before it left behind.
    pub fn describe(&self, text: bool, cx: &App) -> serde_json::Value {
        let cursor = self.buf.cursor();
        let sel = self.buf.selection();
        let (first, last) = self.visible_line_range();
        let mut out = serde_json::json!({
            "name": self.name.to_string(),
            "live_preview": self.live_preview,
            "dirty": self.buf.is_dirty(),
            "cursor": {"line": cursor.line, "col": cursor.col, "offset": self.buf.head},
            "selection": [sel.start, sel.end],
            "cursors": self.buf.cursor_count(),
            "scroll": {"line": self.scroll_line, "px": f32::from(self.scroll_px)},
            "visible_lines": [first, last],
            "line_count": self.buf.line_count(),
            "folds": self.folds.record(&self.foldables).iter().map(|(from, to)| serde_json::json!({"from": from, "to": to})).collect::<Vec<_>>(),
            "foldable_lines": self.foldables.iter().map(|f| f.line).collect::<Vec<_>>(),
            // Each fenced block's flair in Live Preview: its opening line and
            // the label it shows (empty for a fence with no info string).
            "flairs": self.flairs.iter().map(|f| serde_json::json!({"line": f.line, "label": f.label.to_string()})).collect::<Vec<_>>(),
            // Each Live Preview widget the last frame painted: the lines it
            // stands for and its box in window pixels, where `click` aims.
            "widgets": self.layout.widgets.iter().map(|w| serde_json::json!({
                "lines": [w.lines.start, w.lines.end],
                "x": f32::from(w.bounds.origin.x),
                "y": f32::from(w.bounds.origin.y),
                "width": f32::from(w.bounds.size.width),
                "height": f32::from(w.bounds.size.height),
                "embed": w.embed,
            })).collect::<Vec<_>>(),
            // The squiggled words, as text, in order.
            "misspelled": self.spelling.ranges.iter().filter_map(|r| self.buf.text().get(r.clone())).collect::<Vec<_>>(),
            "field": self.field_kind(),
            // The open properties field, on whichever surface, and the
            // suggestion list under it.
            "property_field": self.describe_property_field(),
            "property_suggest": self.describe_property_suggest(),
            "parsing": self.is_parsing(),
            "find": {
                "open": self.find.open,
                "replace": self.find.replace_shown,
                "query": self.find.query.read(cx).text(),
                "replacement": self.find.replacement.read(cx).text(),
                "matches": self.find.matches.len(),
                "current": self.find.current,
                "case": self.find.opts.match_case,
                "regex": self.find.opts.regex,
            },
            "suggest": self.describe_suggest(),
            "vim": self.vim_mode_name(),
            "vim_prompt": self.vim.as_ref().and_then(|v| v.prompt()),
            "vim_recording": self.vim.as_ref().and_then(|v| v.recording()),
        });
        if text {
            out["text"] = serde_json::Value::String(self.buf.text().to_string());
        }
        out
    }

    /// The open autocompletion popup: what it is completing, the query it
    /// is completing, and the rows it is offering.
    ///
    /// The popup keeps only the rows and the columns accepting one
    /// replaces, so the kind and the query come from asking the trigger
    /// about those columns again -- the same call that opened it. A cursor
    /// that has since left the query answers nothing, and the markers it
    /// replaces name the kind instead.
    fn describe_suggest(&self) -> Option<serde_json::Value> {
        let s = self.suggest.as_ref()?;
        let line = if s.line < self.buf.line_count() {
            self.buf.line_text(s.line)
        } else {
            ""
        };
        let replaced = line.get(s.range.clone()).unwrap_or_default();
        if s.slash {
            let query = suggest::slash_trigger(line, s.range.end.min(line.len()))
                .map(|t| t.query)
                .unwrap_or_default();
            return Some(serde_json::json!({
                "kind": "slash",
                "query": query,
                "selected": s.selected,
                "rows": s.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
            }));
        }
        let t = suggest::trigger(line, s.range.end.min(line.len()));
        let kind = match t.as_ref().map(|t| t.kind) {
            Some(suggest::Kind::Link) => "link",
            Some(suggest::Kind::Embed) => "embed",
            Some(suggest::Kind::Tag) => "tag",
            None if replaced.starts_with("![[") => "embed",
            None if replaced.starts_with("[[") => "link",
            None => "tag",
        };
        Some(serde_json::json!({
            "kind": kind,
            "query": t.map(|t| t.query).unwrap_or_default(),
            "selected": s.selected,
            "rows": s.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        }))
    }

    /// Selects `start..end`, byte offsets clamped to the buffer, and
    /// reveals the cursor: the primary selection a drag over those bytes
    /// would have left, with the other cursors dropped.
    /// Puts the cursor at `offset` and reveals it on the next frame.
    ///
    /// Navigation that starts outside the editor — an outline row, a backlink,
    /// a search hit, a `[[Note#Heading]]` link — has no window at hand, so the
    /// scroll cannot be computed here; `pending_reveal` is the editor's own
    /// way of saying "put the cursor on screen when you next paint".
    pub fn reveal_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.buf.collapse_cursors();
        let offset = self.buf.clamp_offset(offset);
        self.buf.anchor = offset;
        self.buf.head = offset;
        self.buf.goal = None;
        self.buf.marked = None;
        self.update_suggest(false, cx);
        self.pending_reveal = true;
        cx.notify();
    }

    /// [`Editor::reveal_offset`], with the cursor's row scrolled to the
    /// vertical centre of the view.
    pub fn reveal_offset_centered(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.reveal_offset(offset, cx);
        self.pending_center = true;
    }

    /// Puts the caret at the buffer offset under a window point, read
    /// through the last frame's layout; `false` while nothing is laid out.
    pub fn caret_at_point(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(at) = self.offset_at_point(window, position) else {
            return false;
        };
        self.set_selection_range(at, at, window, cx);
        true
    }

    pub fn set_selection_range(
        &mut self,
        start: usize,
        end: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buf.collapse_cursors();
        (self.buf.anchor, self.buf.head) = self.buf.clamp_sel(start, end);
        self.buf.goal = None;
        self.buf.marked = None;
        // Like any other cursor move: refresh a popup that is open, and
        // close it once the cursor has left its query.
        self.update_suggest(false, cx);
        self.reveal_cursor(window);
        cx.notify();
    }

    /// Whether a decoration pass is in flight: one running on the
    /// background thread, or one queued behind it for an edit that landed
    /// while it ran. Nothing waiting on the editor is settled until this
    /// is false.
    pub fn is_parsing(&self) -> bool {
        self.pending_parse.is_some() || self.parse_queued
    }

    /// Which of the find panel's two fields has the keys, when one does.
    /// Both sit in the same key context, so the focus path cannot tell them
    /// apart and the editor, which owns the handles, is asked instead.
    pub fn find_focus(&self, window: &Window, cx: &App) -> Option<&'static str> {
        if self.find.query.focus_handle(cx).is_focused(window) {
            Some("find-query")
        } else if self.find.replacement.focus_handle(cx).is_focused(window) {
            Some("find-replacement")
        } else {
            None
        }
    }

    /// The field the keys are going to while one is open: a property row's
    /// or a table cell's.
    pub fn field_kind(&self) -> Option<&'static str> {
        if self.title_edit.is_some() {
            Some("title")
        } else if self.property_field.is_some() {
            Some("property")
        } else if self.table_field.is_some() {
            Some("cell")
        } else {
            None
        }
    }

    /// First and last line painted in the last frame. Nothing is measured
    /// before the first paint, so the scroll anchor stands in for both.
    pub fn visible_line_range(&self) -> (usize, usize) {
        match (self.layout.visible.first(), self.layout.visible.last()) {
            (Some(first), Some(last)) => (first.line, last.line),
            _ => (self.scroll_line, self.scroll_line),
        }
    }

    /// The focus handle itself, so the workspace can tell whether the
    /// window's focus is this editor's without cloning it.
    pub fn focus_handle_ref(&self) -> &FocusHandle {
        &self.focus_handle
    }

    // ----- shaping outside a frame ----------------------------------------------

    /// The parts of the selections (and cursors) on `line`, line-relative;
    /// Live Preview reveals the source of the constructs they touch.
    fn touches_on_line(&self, line: usize) -> Vec<Range<usize>> {
        let range = self.buf.line_range(line);
        let mut out = Vec::new();
        let primary = Sel {
            anchor: self.buf.anchor,
            head: self.buf.head,
            goal: None,
        };
        for s in std::iter::once(&primary).chain(self.buf.extra.iter()) {
            let sel = s.range();
            if sel.end < range.start || sel.start > range.end {
                continue;
            }
            out.push(
                sel.start.max(range.start) - range.start..sel.end.min(range.end) - range.start,
            );
        }
        out
    }

    /// What `line` shows: its source, or Live Preview's rendering of it.
    /// The picture the span `src` names, as the last parse resolved it, and
    /// its box before the line's width caps it: a vault image at its hint
    /// or its header's size, a remote one at its hint or at the size gpui
    /// loaded it at. `None` for anything else -- a missing image keeps its
    /// source -- and for a remote image not loaded yet, which is asked for
    /// in the next prepaint.
    fn line_picture(&self, src: &str) -> Option<(preview::PictureSource, (f32, f32))> {
        let embed = self.pictures.get(src)?;
        match &embed.kind {
            EmbedKind::Image(path) => Some((
                preview::PictureSource::File(path.clone()),
                embed.image_box()?,
            )),
            // A remote picture that failed to load is its alt text, one line
            // of it in the body colour, as the reading view draws it: both
            // views show Chromium's broken `<img>` there, the broken-image
            // glyph and the alt (observed), and the glyph is left out in
            // both. No alt, no box: the source's brackets are hidden and
            // nothing is left to show.
            EmbedKind::Remote(url) if self.remote_failed.borrow().contains(url) => {
                let (system, font) = self.script_measure.as_ref()?;
                let (size, _) = self.spaces.as_ref()?;
                let run = TextRun {
                    len: embed.alt.len(),
                    font: font.clone(),
                    color: Hsla::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let width = system
                    .shape_line(SharedString::from(embed.alt.clone()), *size, &[run], None)
                    .width;
                Some((
                    preview::PictureSource::Broken(embed.alt.clone()),
                    (f32::from(width), f32::from(self.layout.line_height)),
                ))
            }
            EmbedKind::Remote(url) => {
                let natural = self.remote_sizes.borrow().get(url).copied();
                if natural.is_none() {
                    let mut wanted = self.remote_wanted.borrow_mut();
                    if !wanted.contains(url) {
                        wanted.push(url.clone());
                    }
                }
                let size = crate::reading::model::image_box(embed.width, embed.height, natural)?;
                Some((preview::PictureSource::Url(url.clone()), size))
            }
            // The box a missing image leaves, its message measured in the
            // 14 px it is set in, padded 8 px either side.
            EmbedKind::Missing => {
                let message = format!("\u{201c}{}\u{201d} could not be found.", embed.link);
                let (system, font) = self.script_measure.as_ref()?;
                let run = TextRun {
                    len: message.len(),
                    font: font.clone(),
                    color: Hsla::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let width = system
                    .shape_line(SharedString::from(message.clone()), px(14.), &[run], None)
                    .width;
                Some((
                    preview::PictureSource::Missing(message),
                    (f32::from(width) + 16., MISSING_BOX_HEIGHT),
                ))
            }
            _ => None,
        }
    }

    fn display_for(&self, line: usize) -> DisplayLine {
        let text = self.buf.line_text(line);
        let display = if self.live_preview {
            let spans = self.highlights.get(line).map(Vec::as_slice).unwrap_or(&[]);
            // An inline formula is shaped as a placeholder the width it
            // typesets to, at the body size: a heading's scale is applied
            // to the shaped line, placeholder included.
            let math = |tex: &str, block: bool| -> Option<String> {
                let (size, spaces) = self.spaces.as_ref()?;
                let formula = scoria_math::typeset(tex, block).ok()?;
                Some(spaces.placeholder(crate::math::width_px(&formula, *size)).0)
            };
            // A scripted run of an inline HTML element is shaped as a
            // placeholder its own width at its own size, which a heading's
            // scale then scales with the rest of the line.
            let script = |own: &str, style: InlineStyle, sc: Script| -> Option<String> {
                let (size, spaces) = self.spaces.as_ref()?;
                let (system, font) = self.script_measure.as_ref()?;
                let (scaled, _) = sc.at(f32::from(*size));
                let mut run_font = font.clone();
                if style.bold {
                    run_font.weight = FontWeight::BOLD;
                }
                if style.italic {
                    run_font.style = FontStyle::Italic;
                }
                if style.monospace() {
                    run_font.family = self.palette.mono.clone();
                }
                let run = TextRun {
                    len: own.len(),
                    font: run_font,
                    color: Hsla::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let width = system
                    .shape_line(
                        SharedString::from(own.to_string()),
                        px(scaled),
                        &[run],
                        None,
                    )
                    .width;
                Some(spaces.nearest(width).0)
            };
            // A picture is shaped as a placeholder its own width, divided by
            // a heading's scale, which the shaping multiplies back; it is
            // capped a little inside the text's width so the placeholder
            // never has to be broken across rows.
            let scale = preview::line_block(spans).0;
            let picture = |src: &str| -> Option<(String, preview::LinePicture)> {
                let (_, spaces) = self.spaces.as_ref()?;
                let (picture, (w, h)) = self.line_picture(src)?;
                let room = self
                    .layout
                    .wrap_width
                    .map_or(f32::MAX, |w| (f32::from(w) - 16.).max(16.));
                let (w, h) = crate::reading::model::fit_width((w, h), room);
                Some((
                    spaces.placeholder(px(w / scale)).0,
                    preview::LinePicture {
                        source: picture,
                        width: w,
                        height: h,
                    },
                ))
            };
            let display = preview::display_line_pictured(
                text,
                spans,
                &self.touches_on_line(line),
                &math,
                &script,
                &picture,
            );
            match self.hidden_fence(line) {
                Some(from) => display.hide_fence(from, text.len()),
                None => display,
            }
        } else {
            let spans = self.highlights.get(line).map(Vec::as_slice).unwrap_or(&[]);
            source_display(text, spans)
        };
        // A folded line shows `…` after its text in both editing modes:
        // raw source mode was observed folding exactly like Live Preview.
        if self.folds.is_folded(line) {
            return display.with_fold_placeholder(text.len());
        }
        display
    }

    // ----- folding --------------------------------------------------------------

    /// `foldHeading` and `foldIndent`, read from the vault's `app.json`
    /// as each parse starts; both default to on.
    fn fold_options(&self) -> fold::FoldOptions {
        let Some(state) = &self.suggest_vault else {
            return fold::FoldOptions::default();
        };
        let app = state.app();
        fold::FoldOptions {
            headings: app.fold_heading.unwrap_or(true),
            lists: app.fold_indent.unwrap_or(true),
        }
    }

    /// Settles the folds against the current foldables and recomputes the
    /// hidden lines.
    fn refresh_folds(&mut self) {
        self.hidden = self.folds.resolve(&self.foldables);
        // A fold that closes over the scroll anchor would leave the pane
        // blank (the gate's day 6 saw it: fold-more up to the H1 with the
        // view scrolled to its middle); the view shows the fold's own line
        // instead.
        if let Some(line) = fold::hiding_line(&self.hidden, self.scroll_line) {
            self.scroll_line = line;
            self.scroll_px = px(0.);
        }
    }

    /// A cursor that arrived inside a fold — a link into the section, a
    /// search hit, an edit — opens what hides it, the way a link into a
    /// folded section was observed expanding it. A fold command that closes
    /// around the caret leaves the caret where it is, as CodeMirror's does:
    /// fold-less from inside the folded section still finds that section.
    fn unfold_at_cursor(&mut self) {
        let line = self.buf.cursor_at(self.buf.head).line;
        if fold::is_hidden(&self.hidden, line) && self.folds.unfold_hiding(&self.foldables, line) {
            self.refresh_folds();
        }
    }

    fn line_hidden(&self, line: usize) -> bool {
        fold::is_hidden(&self.hidden, line)
    }

    /// The foldable starting on `line`, if one does.
    fn foldable_at(&self, line: usize) -> Option<&Foldable> {
        self.foldables.iter().find(|f| f.line == line)
    }

    /// `editor:toggle-fold`: folds or unfolds the caret's line. Obsidian's
    /// command reports success on a line that starts no fold and changes
    /// nothing, which is what this does too.
    pub fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        let line = self.buf.cursor_at(self.buf.head).line;
        self.toggle_fold_at(line, cx);
    }

    /// Folds or unfolds the foldable starting on `line`: the command on
    /// the caret's line, or a click on a line's indicator.
    fn toggle_fold_at(&mut self, line: usize, cx: &mut Context<Self>) {
        if self.folds.toggle(&self.foldables, line) {
            self.refresh_folds();
            cx.notify();
        }
    }

    /// `editor:fold-all`.
    pub fn fold_all(&mut self, cx: &mut Context<Self>) {
        self.folds.fold_all(&self.foldables);
        self.refresh_folds();
        cx.notify();
    }

    /// `editor:unfold-all`.
    pub fn unfold_all(&mut self, cx: &mut Context<Self>) {
        self.folds.unfold_all();
        self.refresh_folds();
        cx.notify();
    }

    /// `editor:fold-more` and `editor:fold-less`: one enclosing level out
    /// from the caret's section, or the outermost one back.
    pub fn fold_step(&mut self, more: bool, cx: &mut Context<Self>) {
        let line = self.buf.cursor_at(self.buf.head).line;
        let changed = if more {
            self.folds.fold_more(&self.foldables, line)
        } else {
            self.folds.fold_less(&self.foldables, line)
        };
        if changed {
            self.refresh_folds();
            cx.notify();
        }
    }

    /// The folds by key, for the reading view to take over on a mode
    /// switch.
    pub fn fold_keys(&self) -> Vec<fold::FoldKey> {
        self.folds.keys()
    }

    /// The reading view's folds, on a switch back to editing.
    pub fn set_fold_keys(&mut self, keys: Vec<fold::FoldKey>, cx: &mut Context<Self>) {
        self.folds = fold::Folds::from_keys(keys);
        self.pending_folds = None;
        self.refresh_folds();
        cx.notify();
    }

    /// The note's fold record for the store: the full extents, as the
    /// editor keeps them, plus `{0,0}` for a folded properties block.
    /// `None` while the first parse has not delivered the foldables a
    /// restored record is resolved against, so a note left at once keeps
    /// the record it was opened with.
    pub fn fold_record(&self) -> Option<fold::Record> {
        if self.pending_folds.is_some() {
            return None;
        }
        let mut folds: Vec<fold::FoldRange> = self
            .folds
            .record(&self.foldables)
            .into_iter()
            .map(|(from, to)| fold::FoldRange { from, to })
            .collect();
        if self.properties_folded {
            folds.insert(0, fold::PROPERTIES_RANGE);
        }
        Some(fold::Record {
            folds,
            lines: self.buf.line_count(),
        })
    }

    /// Restores a note's record: each `from` line that starts a fold folds
    /// once the parse has said which lines do.
    pub fn set_fold_record(&mut self, record: &fold::Record, cx: &mut Context<Self>) {
        self.properties_folded = record.folds.contains(&fold::PROPERTIES_RANGE);
        let froms: Vec<usize> = record
            .folds
            .iter()
            .filter(|r| **r != fold::PROPERTIES_RANGE)
            .map(|r| r.from)
            .collect();
        // Before the first parse there is nothing to resolve against: the
        // `from` lines wait for it. (A note with nothing foldable keeps
        // them waiting, which costs nothing.)
        if self.foldables.is_empty() {
            self.pending_folds = Some(froms);
        } else {
            self.folds = fold::Folds::from_record(&self.foldables, froms);
            self.refresh_folds();
        }
        cx.notify();
    }

    pub fn properties_folded(&self) -> bool {
        self.properties_folded
    }

    pub fn set_properties_folded(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.properties_folded != on {
            self.properties_folded = on;
            cx.notify();
        }
    }

    /// The line under window point `position`, from the last frame.
    fn line_at_point(&self, position: Point<Pixels>) -> Option<usize> {
        let layout = &self.layout;
        if !layout.bounds.contains(&position) {
            return None;
        }
        let y = position.y - layout.bounds.origin.y;
        layout
            .visible
            .iter()
            .find(|v| y >= v.top && y < v.top + v.height())
            .map(|v| v.line)
            // The last frame's line may be past a note that has shrunk.
            .filter(|line| *line < self.line_count())
    }

    /// Forgets the link the pointer was last reported on (page preview).
    pub fn clear_hover(&mut self) {
        self.hovered_link = None;
    }

    /// Remembers the hovered line, which is where the fold indicator shows,
    /// and tells page preview when the pointer comes onto a link or leaves
    /// it. `over` is whether the editor's hitbox has the pointer at all: a
    /// popover or a menu drawn over the text takes it.
    fn hover_at(
        &mut self,
        position: Point<Pixels>,
        over: bool,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = if over {
            self.link_under(position, window)
        } else {
            None
        };
        let key = link
            .as_ref()
            .map(|(line, range, _, _)| (*line, range.clone()));
        if key != self.hovered_link {
            self.hovered_link = key;
            cx.emit(EditorEvent::Hover(link.map(|(_, _, target, anchor)| {
                crate::reading::LinkHover {
                    target,
                    anchor,
                    modifiers,
                }
            })));
        }
        let line = if over {
            self.line_at_point(position)
        } else {
            None
        };
        if line != self.hover_line {
            // Only a change that moves an indicator is worth a frame.
            let affects = |l: Option<usize>| l.is_some_and(|l| self.foldable_at(l).is_some());
            let repaint = affects(line) || affects(self.hover_line);
            self.hover_line = line;
            if repaint {
                cx.notify();
            }
        }
    }

    /// The widget covering `line` when Live Preview shows it rendered: no
    /// selection touches its lines, so its source is folded away.
    fn folded_widget(&self, line: usize) -> Option<&(Range<usize>, Widget)> {
        if !self.live_preview {
            return None;
        }
        let ix = self.widgets.partition_point(|(l, _)| l.end <= line);
        let entry = self.widgets.get(ix)?;
        if !entry.0.contains(&line) || entry.0.end > self.line_count() {
            return None;
        }
        self.widget_is_folded(entry).then_some(entry)
    }

    /// Whether the note's properties are drawn as the editable table: Live
    /// Preview with `propertiesInDocument` at its default.
    pub fn draws_properties_table(&self) -> bool {
        self.live_preview && self.properties_in_document == PropertiesInDocument::Visible
    }

    /// A widget that takes no room and draws nothing: the properties block
    /// under `propertiesInDocument: hidden`, where Obsidian shows neither
    /// the table nor the YAML behind it. Folding it to one line's height,
    /// which is what every other widget gets, leaves a band of empty space
    /// where the block used to be.
    fn widget_is_hidden(&self, widget: &Widget) -> bool {
        matches!(widget.block, RBlock::Properties(_))
            && self.properties_in_document == PropertiesInDocument::Hidden
    }

    fn widget_is_folded(&self, entry: &(Range<usize>, Widget)) -> bool {
        // The properties block stays a table wherever the cursor is: it is
        // edited in its own fields, not by revealing the YAML. `Show as
        // source` in `propertiesInDocument` is what reveals it instead.
        if matches!(entry.1.block, RBlock::Properties(_)) {
            return self.properties_in_document != PropertiesInDocument::Source;
        }
        // A table stays a grid wherever the cursor is, the way Obsidian's
        // `table-editor` does: its cells are typed into directly.
        if matches!(entry.1.block, RBlock::Table { .. }) {
            return true;
        }
        let span = self.buf.line_starts()[entry.0.start]..self.buf.line_range(entry.0.end - 1).end;
        !self.selection_touches(&span)
    }

    /// Whether any selection or cursor meets `span`, ends included.
    fn selection_touches(&self, span: &Range<usize>) -> bool {
        let primary = Sel {
            anchor: self.buf.anchor,
            head: self.buf.head,
            goal: None,
        };
        std::iter::once(&primary)
            .chain(self.buf.extra.iter())
            .any(|s| preview::touches(&[s.range()], span))
    }

    /// Where Live Preview hides `line` from: the opening or closing fence of
    /// a fenced block that no cursor or selection is in. A caret on any of
    /// the block's lines reveals both fences, the way Obsidian shows them
    /// while the block is being edited.
    fn hidden_fence(&self, line: usize) -> Option<usize> {
        let (col, flair) = fence_on_line(&self.flairs, line, self.buf.line_text(line))?;
        if flair.last >= self.line_count() {
            return None;
        }
        let span = self.buf.line_starts()[flair.line]..self.buf.line_range(flair.last).end;
        (!self.selection_touches(&span)).then_some(col)
    }

    /// Shapes `line` the way the last frame did (same style and wrap width).
    fn shape(&self, window: &mut Window, line: usize) -> Option<Shaped> {
        let style = self.layout.text_style.as_ref()?;
        let spans = self.highlights.get(line).map(Vec::as_slice).unwrap_or(&[]);
        let code = self.code_runs.get(line).map(Vec::as_slice).unwrap_or(&[]);
        Some(shape_display(
            window,
            style,
            self.layout.font_size,
            self.layout.line_height,
            self.layout.wrap_width,
            self.display_for(line),
            spans,
            code,
            &self.palette,
            self.line_is_rtl(line),
        ))
    }

    /// Whether `line` runs right to left: by its first strong character,
    /// else the nearest line above's, else `rightToLeft`.
    fn line_is_rtl(&self, line: usize) -> bool {
        use scoria_text::bidi::{line_direction, Direction};
        if line >= self.line_count() {
            return false;
        }
        let base = if self.chrome.right_to_left {
            Direction::Rtl
        } else {
            Direction::Ltr
        };
        line_direction(|i| self.buf.line_text(i), line, base, 256) == Direction::Rtl
    }

    fn rows_of(&self, window: &mut Window, line: usize) -> usize {
        self.shape(window, line).map(|l| l.rows()).unwrap_or(1)
    }

    /// Height of `line` on screen: its wrapped rows at its row height. A
    /// folded widget's height sits on its first line; its other lines are
    /// not on screen at all. Line 0 carries the header above it as well.
    fn height_of(&self, window: &mut Window, line: usize) -> Pixels {
        let lead = if line == 0 {
            self.header_height()
        } else {
            px(0.)
        };
        lead + self.own_height_of(window, line) + self.trail_of(line)
    }

    /// `height_of` without the header: the line's own rows.
    fn own_height_of(&self, window: &mut Window, line: usize) -> Pixels {
        if self.line_hidden(line) {
            return px(0.);
        }
        if let Some((lines, widget)) = self.folded_widget(line) {
            if line != lines.start || self.widget_is_hidden(widget) {
                return px(0.);
            }
            return self
                .widget_heights
                .get(&lines.start)
                .copied()
                .unwrap_or(self.layout.line_height * lines.len() as f32);
        }
        self.shape(window, line)
            .map(|l| l.height())
            .unwrap_or(self.layout.line_height)
    }

    fn visible_rows(&self) -> usize {
        let h = self.layout.bounds.size.height;
        let lh = self.layout.line_height;
        if lh > px(0.) {
            ((h / lh).floor() as usize).max(1)
        } else {
            40
        }
    }

    /// The last line the view can start at: scrolled there, the note's end
    /// sits at the bottom of the view (what `clamp_scroll_end` enforces).
    /// Zero when the whole note fits. Walks back from the end over one
    /// screenful of lines, so it costs what the visible lines do.
    fn last_top_line(&self, window: &mut Window) -> usize {
        let h = self.layout.bounds.size.height;
        if h <= px(0.) {
            return 0;
        }
        let mut filled = px(0.);
        let mut line = self.line_count();
        while line > 0 {
            line -= 1;
            filled += self.height_of(window, line);
            if filled >= h {
                return line;
            }
        }
        0
    }

    // ----- scrolling -----------------------------------------------------------

    /// Brings `scroll_px` back inside `scroll_line`'s rows.
    fn normalize_scroll(&mut self, window: &mut Window) {
        let lh = self.layout.line_height;
        if lh <= px(0.) {
            return;
        }
        while self.scroll_px < px(0.) {
            if self.scroll_line == 0 {
                self.scroll_px = px(0.);
                break;
            }
            self.scroll_line -= 1;
            self.scroll_px += self.height_of(window, self.scroll_line);
        }
        loop {
            let height = self.height_of(window, self.scroll_line);
            if self.scroll_px >= height && self.scroll_line + 1 < self.line_count() {
                self.scroll_px -= height;
                self.scroll_line += 1;
            } else {
                if self.scroll_px >= height {
                    self.scroll_px = (height - lh).max(px(0.));
                }
                break;
            }
        }
    }

    /// Keeps the last line from scrolling above the bottom of the view.
    fn clamp_scroll_end(&mut self, window: &mut Window) {
        let lh = self.layout.line_height;
        let h = self.layout.bounds.size.height;
        if lh <= px(0.) || h <= px(0.) {
            return;
        }
        let mut filled = -self.scroll_px;
        let mut line = self.scroll_line;
        while line < self.line_count() && filled < h {
            filled += self.height_of(window, line);
            line += 1;
        }
        if filled < h {
            self.scroll_px -= h - filled;
            self.normalize_scroll(window);
        }
    }

    /// Scrolls the view down by `dy` (up when negative).
    fn scroll_by(&mut self, dy: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        self.scrolled_away = true;
        if dy < px(0.) {
            // Several scrolls can land before a frame: the first one's top
            // is the lowest, and covers what the rest brought in.
            self.entered_above.get_or_insert(self.scroll_line);
        } else {
            self.entered_above = None;
        }
        self.scroll_px += dy;
        self.normalize_scroll(window);
        if dy > px(0.) {
            self.clamp_scroll_end(window);
        }
        cx.notify();
    }

    /// Puts `line` at the top of the view (clamped so the note's end stays
    /// at the bottom), from the scrollbar and from the control socket.
    pub fn scroll_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.scrolled_away = true;
        self.entered_above = None;
        self.scroll_line = line.min(self.line_count() - 1);
        self.scroll_px = px(0.);
        self.clamp_scroll_end(window);
        cx.notify();
    }

    /// Mouse down on the scrollbar: grabs the thumb, or jumps so the thumb
    /// centers on the click. Returns false when the point is off the track.
    fn scrollbar_mouse_down(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(bar) = self.layout.scrollbar else {
            return false;
        };
        if !bar.track.contains(&position) {
            return false;
        }
        if bar.thumb.contains(&position) {
            self.thumb_drag = Some(position.y - bar.thumb.origin.y);
        } else {
            let half = bar.thumb.size.height / 2.;
            self.thumb_drag = Some(half);
            let line = bar.line_for_thumb_top(position.y - half);
            self.scroll_to_line(line, window, cx);
        }
        true
    }

    fn scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(grab), Some(bar)) = (self.thumb_drag, self.layout.scrollbar) else {
            return;
        };
        let line = bar.line_for_thumb_top(position.y - grab);
        if line != self.scroll_line || self.scroll_px != px(0.) {
            self.scroll_to_line(line, window, cx);
        }
    }

    /// Scrolls the least amount that puts the cursor's row on screen.
    fn reveal_cursor(&mut self, window: &mut Window) {
        let lh = self.layout.line_height;
        let h = self.layout.bounds.size.height;
        if lh <= px(0.) || h <= px(0.) {
            self.pending_reveal = true;
            return;
        }
        let c = self.buf.cursor_at(self.buf.head);
        // The line the cursor's row is in, the row's top in that line's
        // scroll space, and its height. A table's lines are folded into its
        // first one, so a cursor in a cell is on the row drawn there; the
        // height of the lines above it in the source says nothing.
        let in_table = self.table_row_at(c.line);
        let (at, row_px, rh) = if let Some((first, top, height)) = in_table {
            (first, self.row_top(first, top), height)
        } else {
            let Some(shaped) = self.shape(window, c.line) else {
                self.pending_reveal = true;
                return;
            };
            let (row, _) = shaped.row_and_x(c.col);
            let rh = shaped.row_h(row);
            // Line 0's first row brings the header above it into view too,
            // so the document start shows the inline title.
            let row_px = if c.line == 0 && row == 0 {
                px(0.)
            } else {
                self.row_top(c.line, shaped.row_top(row))
            };
            (c.line, row_px, rh)
        };
        // From here the view follows the cursor again.
        self.scrolled_away = false;
        self.entered_above = None;
        let center = std::mem::take(&mut self.pending_center);
        if center {
            self.scroll_row_to(at, row_px, ((h - rh) / 2.).max(px(0.)), window);
            return;
        }
        // Where the row is now: above the view, on the walk down from the
        // anchor, or under the view, which ends the walk.
        let top = if at < self.scroll_line {
            -rh
        } else {
            let mut y = -self.scroll_px;
            let mut line = self.scroll_line;
            while line < at && y <= h {
                y += self.height_of(window, line);
                line += 1;
            }
            if line == at {
                y + row_px
            } else {
                h
            }
        };
        if let Some(need) = least_reveal(top, rh, h) {
            if in_table.is_some() && c.line == 0 && need == px(0.) {
                // A table that starts the note brings the inline title into
                // view with its header row, as a line of text does.
                self.scroll_row_to(0, px(0.), need, window);
                return;
            }
            self.scroll_row_to(at, row_px, need, window);
        }
    }

    /// The table row a cursor on `line` is drawn in, when `line` is folded
    /// into a table: the table's first line, and the row's top and height
    /// under the table's own top. A table nothing has laid out yet is taken
    /// at `own_height_of`'s word, a row to a source line.
    fn table_row_at(&self, line: usize) -> Option<(usize, Pixels, Pixels)> {
        let (lines, widget) = self.folded_widget(line)?;
        if !matches!(widget.block, RBlock::Table { html: None, .. }) {
            return None;
        }
        let rows = self.table_rows.get(&lines.start).map(Vec::as_slice);
        let (top, height) = table_row_box(
            rows.unwrap_or_default(),
            line - lines.start,
            self.layout.line_height,
        );
        Some((lines.start, top, height))
    }

    /// Scrolls so the row `row_px` into `line` sits `need` pixels under the
    /// top of the view, walking back over the lines above it. `row_px` is
    /// in the line's scroll space: for line 0, under the header.
    fn scroll_row_to(
        &mut self,
        line: usize,
        row_px: Pixels,
        mut need: Pixels,
        window: &mut Window,
    ) {
        let mut line = line;
        let mut px_in_line = row_px;
        loop {
            if px_in_line >= need {
                self.scroll_line = line;
                self.scroll_px = px_in_line - need;
                break;
            }
            need -= px_in_line;
            if line == 0 {
                self.scroll_line = 0;
                self.scroll_px = px(0.);
                break;
            }
            line -= 1;
            px_in_line = self.height_of(window, line);
        }
    }

    // ----- editing -------------------------------------------------------------

    /// Replaces `range` with `insert` at the primary cursor as one undo
    /// step, then refreshes what the view keeps around the text.
    fn edit(
        &mut self,
        range: Range<usize>,
        insert: &str,
        kind: EditKind,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.buf.edit(range, insert, kind);
        self.after_edit(window, cx);
    }

    /// One replacement per selection as one undo step; see
    /// [`TextBuffer::edit_all`].
    fn edit_all(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        kind: EditKind,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.buf.edit_all(edits, kind) {
            self.after_edit(window, cx);
        }
    }

    /// Inserts `s` at every cursor, replacing what each has selected.
    fn insert_all(&mut self, s: &str, kind: EditKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.insert_all(s, kind) {
            self.after_edit(Some(window), cx);
        }
    }

    /// One typed character: the pair it opens, closes, skips or wraps the
    /// selection in, or a plain insertion when it is none of those. Anything
    /// longer is not a keystroke and is inserted as it stands. True when the
    /// buffer changed.
    fn type_char_in(
        buf: &mut TextBuffer,
        s: &str,
        kind: EditKind,
        opts: autopair::Options,
    ) -> bool {
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if buf.type_pair(c, opts) => true,
            _ => buf.insert_all(s, kind),
        }
    }

    fn type_char(&mut self, s: &str, kind: EditKind, window: &mut Window, cx: &mut Context<Self>) {
        let opts = self.auto_pair();
        if Self::type_char_in(&mut self.buf, s, kind, opts) {
            // A letter extends the word at the caret, which waits to be
            // checked until a space or a move ends it, as Chromium's does.
            self.spell_typing = s
                .chars()
                .all(char::is_alphanumeric)
                .then_some(self.buf.head);
            self.after_edit(Some(window), cx);
        }
    }

    /// Deletes at every cursor: the selection, or what `range` gives for a
    /// collapsed one.
    fn delete_all(
        &mut self,
        range: impl Fn(&TextBuffer, usize) -> Range<usize>,
        kind: EditKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.delete_all(range, kind) {
            self.after_edit(Some(window), cx);
        }
    }

    fn after_edit(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        // An edit never happens out of sight.
        self.unfold_at_cursor();
        self.request_parse(cx);
        self.refresh_matches(cx);
        self.update_suggest(true, cx);
        match window {
            Some(window) => self.reveal_cursor(window),
            None => self.pending_reveal = true,
        }
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    /// Applies several non-overlapping replacements as one undo step and
    /// puts the cursor at `cursor` (a selection when `anchor` is given),
    /// both in post-edit coordinates; other cursors are dropped. Ranges may
    /// come in any order.
    fn edit_many(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        cursor: usize,
        anchor: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.edit_many(edits, cursor, anchor) {
            self.after_edit(Some(window), cx);
        }
    }

    /// Recomputes decorations on the background executor. One parse runs at
    /// a time; edits during a parse queue exactly one more, so fast typing
    /// still sees decorations refresh at the parser's pace instead of
    /// cancelling every pass before it finishes.
    fn request_parse(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        if self.pending_parse.is_some() {
            self.parse_queued = true;
            return;
        }
        self.parse_queued = false;
        let generation = self.generation;
        let text = self.buf.text().to_string();
        let requested_at = Instant::now();
        let widget_source = self
            .live_preview
            .then(|| self.embed_source.clone())
            .flatten();
        let build_options = self.build_options;
        let live = self.live_preview;
        let path = self.name.to_string();
        let fold_options = self.fold_options();
        let speller = crate::spellcheck::active(cx);
        let typing = self.spell_typing.filter(|&t| t == self.buf.head);
        self.pending_parse = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let started = Instant::now();
                    let doc = scoria_markdown::parse(&text);
                    let lines = highlight_lines(&doc);
                    let code = code_highlights(&doc);
                    let foldables = fold::foldables(&doc, &text, fold_options);
                    let spelling = speller
                        .map(|s| crate::spellcheck::NoteSpelling::check(&s, &doc, typing))
                        .unwrap_or_default();
                    let (widgets, pictures) = match &widget_source {
                        Some(source) => {
                            let built = build_widgets(&path, &doc, source.as_ref(), build_options);
                            (
                                widget_lines(&text, built),
                                line_pictures(&path, &doc, source.as_ref(), build_options),
                            )
                        }
                        None => (Vec::new(), HashMap::new()),
                    };
                    let flairs = match live {
                        true => code_flairs(&text, &doc),
                        false => Vec::new(),
                    };
                    let elapsed = started.elapsed();
                    let spans = lines.iter().map(Vec::len).sum();
                    let counts = scoria_text::count::count_note(&text);
                    let (words, chars) = (counts.words, counts.chars);
                    (
                        lines,
                        elapsed,
                        spans,
                        text.len(),
                        words,
                        chars,
                        widgets,
                        flairs,
                        foldables,
                        code,
                        spelling,
                        pictures,
                    )
                })
                .await;
            this.update(cx, |editor, cx| {
                let parse_ms = result.1.as_secs_f64() * 1000.0;
                // A slightly stale decoration set is better than none while typing.
                editor.highlights = Arc::new(result.0);
                editor.code_runs = Arc::new(result.9);
                editor.spelling = result.10;
                if editor.spelling.check_ms > 0. {
                    editor.spell_samples.add(editor.spelling.check_ms);
                }
                let widgets = result.6;
                editor
                    .widget_heights
                    .retain(|first, _| widgets.iter().any(|(l, _)| l.start == *first));
                editor
                    .table_rows
                    .retain(|first, _| widgets.iter().any(|(l, _)| l.start == *first));
                // Widgets change the heights above the cursor: keep it on screen.
                let same_widgets = editor.widgets.len() == widgets.len()
                    && editor
                        .widgets
                        .iter()
                        .zip(&widgets)
                        .all(|((a, _), (b, _))| a == b);
                if !same_widgets && !editor.scrolled_away {
                    editor.pending_reveal = true;
                }
                editor.widgets = Arc::new(widgets);
                // A picture that comes or goes changes its line's height
                // as a widget does.
                let pictures = result.11;
                if !editor.scrolled_away
                    && (pictures.len() != editor.pictures.len()
                        || pictures.keys().any(|k| !editor.pictures.contains_key(k)))
                {
                    editor.pending_reveal = true;
                }
                editor.pictures = Arc::new(pictures);
                if editor.generation == generation && std::mem::take(&mut editor.remote_opened) {
                    let mut urls: Vec<String> = editor
                        .pictures
                        .values()
                        .filter_map(|e| match &e.kind {
                            EmbedKind::Remote(url) => Some(url.clone()),
                            _ => None,
                        })
                        .collect();
                    for (_, w) in editor.widgets.iter() {
                        crate::reading::model::remote_urls(
                            std::slice::from_ref(&w.block),
                            &mut urls,
                        );
                    }
                    editor.remote_failed.borrow_mut().clear();
                    crate::remote::ask_again(urls.iter().map(String::as_str), &mut **cx);
                }
                editor.sync_embed_views(cx);
                editor.flairs = Arc::new(result.7);
                // Unlike the decorations, a stale set of foldables is worse
                // than none: resolving the folds against another text's
                // lines would drop them. Only the parse of the current text
                // settles them, and a record waiting for the first parse
                // waits for that one.
                if editor.generation == generation {
                    editor.foldables = Arc::new(result.8);
                    if let Some(froms) = editor.pending_folds.take() {
                        editor.folds = fold::Folds::from_record(&editor.foldables, froms);
                    }
                    editor.refresh_folds();
                }
                editor.stats = ParseStats {
                    parse_ms,
                    spans: result.2,
                    bytes: result.3,
                    words: result.4,
                    chars: result.5,
                    // The block is a few lines: read here from the text as
                    // it stands rather than carried through the parse.
                    properties: editor.properties().map_or(0, |block| block.entries.len()),
                };
                editor.parse_samples.add(parse_ms);
                if editor.generation == generation {
                    editor
                        .parse_latency
                        .add(requested_at.elapsed().as_secs_f64() * 1000.0);
                }
                editor.pending_parse = None;
                if editor.parse_queued {
                    editor.request_parse(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    // ----- movement ------------------------------------------------------------

    /// Moves the primary cursor to `offset`, extending its selection when
    /// `select`; other cursors are dropped.
    fn move_to(
        &mut self,
        offset: usize,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The field owns the keys only while the caret is in its cell: a
        // move through the document (Home, End, a page, a jump) ends it.
        self.commit_table_field(Some(window), cx, None);
        self.buf.collapse_cursors();
        self.buf.head = self.buf.clamp_offset(offset);
        if !select {
            self.buf.anchor = self.buf.head;
        }
        self.buf.marked = None;
        self.buf.forget_planted();
        // A cursor move refreshes a popup that is open, and closes it once
        // the cursor has left the query.
        self.update_suggest(false, cx);
        self.reveal_cursor(window);
        self.ensure_cell_at_caret(true, cx);
        cx.notify();
    }

    /// Moves every cursor to where `target` sends it (its new head and
    /// goal x), extending the selections when `select`.
    fn move_each(
        &mut self,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        mut target: impl FnMut(&Self, &mut Window, Sel) -> (usize, Option<f32>),
    ) {
        self.commit_table_field(Some(window), cx, None);
        let cursors = self.buf.cursors();
        let mut sels = Vec::with_capacity(cursors.sels.len());
        for s in &cursors.sels {
            let (head, goal) = target(self, window, *s);
            let head = self.buf.clamp_offset(head);
            sels.push(Sel {
                anchor: if select { s.anchor } else { head },
                head,
                goal,
            });
        }
        self.buf.set_cursors(Cursors {
            sels,
            primary: cursors.primary,
        });
        self.buf.marked = None;
        // A cursor move refreshes a popup that is open, and closes it once
        // the cursor has left the query.
        self.update_suggest(false, cx);
        self.reveal_cursor(window);
        self.ensure_cell_at_caret(true, cx);
        cx.notify();
    }

    fn horizontal(
        &mut self,
        left: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_each(select, window, cx, |this, _, s| {
            let sel = s.range();
            // The arrows move the way the text runs on screen: on a
            // right-to-left line Left goes forward and Right back, as in
            // Obsidian (whose caret is visual throughout; Scoria's is by
            // the line's direction, which is the same on a line of one
            // direction).
            let left = left != this.line_is_rtl(this.buf.cursor_at(s.head).line);
            let target = if !select && !s.is_empty() {
                // A plain arrow collapses the selection to its edge.
                if left {
                    sel.start
                } else {
                    sel.end
                }
            } else if left {
                this.buf.prev_char_boundary(s.head)
            } else {
                this.buf.next_char_boundary(s.head)
            };
            (target, None)
        });
    }

    /// Moves `delta` wrapped rows up (negative) or down, keeping the goal x.
    fn vertical(
        &mut self,
        delta: isize,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_each(select, window, cx, |this, window, s| {
            this.vertical_target(window, s.head, s.goal, delta)
        });
    }

    /// Where `delta` rows up or down from `head` lands, and the goal x to
    /// keep for the next vertical move.
    fn vertical_target(
        &self,
        window: &mut Window,
        head: usize,
        goal_x: Option<f32>,
        delta: isize,
    ) -> (usize, Option<f32>) {
        let lh = self.layout.line_height;
        let c = self.buf.cursor_at(head);
        let Some(shaped) = self.shape(window, c.line).filter(|_| lh > px(0.)) else {
            // No layout yet: move by buffer lines.
            let line = (c.line as isize + delta).clamp(0, self.line_count() as isize - 1) as usize;
            let col = self.buf.clamp_col(line, c.col);
            return (self.buf.line_starts()[line] + col, None);
        };
        let (start_row, x) = shaped.row_and_x(c.col);
        let goal = goal_x.map(px).unwrap_or(x);
        let mut line = c.line;
        let mut row = start_row;
        let mut rows = shaped.rows();
        let mut remaining = delta;
        // The lines a fold hides are not on screen, so a vertical step
        // passes over them.
        let above = |l: usize| (0..l).rev().find(|&c| !self.line_hidden(c));
        let below = |l: usize| (l + 1..self.line_count()).find(|&c| !self.line_hidden(c));
        while remaining != 0 {
            if remaining < 0 {
                if row > 0 {
                    row -= 1;
                } else if let Some(prev) = above(line) {
                    line = prev;
                    rows = self.rows_of(window, line);
                    row = rows - 1;
                } else {
                    break;
                }
                remaining += 1;
            } else {
                if row + 1 < rows {
                    row += 1;
                } else if let Some(next) = below(line) {
                    line = next;
                    rows = self.rows_of(window, line);
                    row = 0;
                } else {
                    break;
                }
                remaining -= 1;
            }
        }
        let target = if line == c.line && row == start_row {
            // Nowhere to go: the first row goes to the start, the last to the end.
            if delta < 0 {
                self.buf.line_starts()[line]
            } else {
                self.buf.line_range(line).end
            }
        } else {
            let shaped = if line == c.line {
                shaped
            } else {
                match self.shape(window, line) {
                    Some(s) => s,
                    None => return (head, goal_x),
                }
            };
            // A goal x over the middle of a cluster on this line lands on
            // the cluster's nearer edge, never inside it.
            let mut col = self.buf.snap_col(line, shaped.index_at(goal, row), |c| {
                shaped.distance(c, row, goal)
            });
            // A hidden fence is one replaced range, and a step into it
            // lands on the near edge: observed in Obsidian 1.15.1, a goal
            // within about 16 px of the line's start puts the caret at the
            // start of the fence, anything further at its end, at every
            // font size from 12 to 28 px.
            if let Some(from) = self.hidden_fence(line) {
                if goal < px(FENCE_NEAR_EDGE_PX) {
                    col = from;
                }
            }
            self.buf.line_starts()[line] + col
        };
        (target, Some(f32::from(goal)))
    }

    fn row_boundary(
        &mut self,
        end: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_each(select, window, cx, |this, window, s| {
            let c = this.buf.cursor_at(s.head);
            let target = match this.shape(window, c.line) {
                Some(shaped) if this.layout.line_height > px(0.) => {
                    let (row, _) = shaped.row_and_x(c.col);
                    // The row's logical end, which on a right-to-left line
                    // is its left edge.
                    let x = if end != shaped.is_rtl() {
                        px(f32::MAX / 4.)
                    } else {
                        px(f32::MIN / 4.)
                    };
                    let col = this.buf.clamp_col(c.line, shaped.index_at(x, row));
                    this.buf.line_starts()[c.line] + col
                }
                _ => {
                    if end {
                        this.buf.line_range(c.line).end
                    } else {
                        this.buf.line_starts()[c.line]
                    }
                }
            };
            (target, None)
        });
    }

    /// `editor:add-cursor-above` and `below`: a new cursor one row above
    /// the topmost (or below the bottommost), at the same x.
    pub fn add_cursor(&mut self, above: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cursors = self.buf.cursors();
        let from = if above {
            cursors.sels[0]
        } else {
            cursors.sels[cursors.sels.len() - 1]
        };
        let (head, goal) =
            self.vertical_target(window, from.head, from.goal, if above { -1 } else { 1 });
        if self.buf.cursor_at(head).line == self.buf.cursor_at(from.head).line {
            return;
        }
        let mut sels = cursors.sels;
        sels.push(Sel {
            anchor: head,
            head,
            goal,
        });
        self.buf.set_cursors(Cursors {
            sels,
            primary: cursors.primary,
        });
        self.reveal_cursor(window);
        cx.notify();
    }

    fn add_cursor_above(
        &mut self,
        _: &AddCursorAbove,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_cursor(true, window, cx);
    }

    fn add_cursor_below(
        &mut self,
        _: &AddCursorBelow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_cursor(false, window, cx);
    }

    fn page(&mut self, down: bool, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.visible_rows() as isize;
        let lh = self.layout.line_height;
        let dy = lh * rows as f32;
        self.scroll_by(if down { dy } else { -dy }, window, cx);
        self.vertical(if down { rows } else { -rows }, select, window, cx);
    }

    fn move_left(&mut self, _: &MoveLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step(false, false)) {
            return;
        }
        if let Some(f) = self.active_field() {
            f.left();
            self.sync_table_field(cx);
            return;
        }
        self.horizontal(true, false, window, cx);
    }

    fn move_right(&mut self, _: &MoveRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step(true, false)) {
            return;
        }
        // At the end of the last cell of the last row Arrow Right leaves the
        // table, as Arrow Down does (Obsidian 1.15.0).
        if let Some(cell) = self.table_field.as_ref() {
            if self.property_field.is_none()
                && cell.field.cursor >= cell.field.text.len()
                && self.cell_is_last_of_table()
            {
                self.leave_table(self.open_cell_place(), window, cx);
                return;
            }
        }
        if let Some(f) = self.active_field() {
            f.right();
            self.sync_table_field(cx);
            return;
        }
        self.horizontal(false, false, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step(false, true)) {
            return;
        }
        self.horizontal(true, true, window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step(true, true)) {
            return;
        }
        self.horizontal(false, true, window, cx);
    }

    fn move_up(&mut self, _: &MoveUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.suggest_step(-1, cx) {
            return;
        }
        // Leaving the line forgets the closers auto-pairing planted on it:
        // coming back and typing one writes it (Specification.md,
        // "Observed auto-pair behavior").
        // In the inline title there is nothing above to go to: the caret
        // goes to its start.
        if self.title_apply(cx, |f| f.move_to_edge(false, false)) {
            return;
        }
        // In a table cell the arrows walk the cells, as they walk the source
        // in Obsidian, where there is no separate field to leave open.
        if self.property_field.is_none() && self.table_field.is_some() {
            let place = self.open_cell_place();
            if !self.step_table_cell(0, -1, window, cx) {
                self.leave_table_above(place, window, cx);
            }
            return;
        }
        // Arrow Up from the first line enters the inline title with its text
        // selected, from any column (probe of 2026-11-08).
        if self.table_field.is_none()
            && self.property_field.is_none()
            && self.inline_title().is_some()
            && self.buf.extra.is_empty()
            && self.buf.cursor_at(self.buf.head).line == 0
        {
            let head = self.buf.head;
            let goal = self.buf.goal;
            let (target, _) = self.vertical_target(window, head, goal, -1);
            if target == head && self.enter_title_from_above(window, cx) {
                return;
            }
        }
        self.buf.forget_planted();
        self.vertical(-1, false, window, cx);
    }

    fn move_down(&mut self, _: &MoveDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.suggest_step(1, cx) {
            return;
        }
        // Arrow Down from the inline title goes to the document's first line,
        // a blur of the title.
        if self.title_edit.is_some() {
            self.blur_title(cx);
            self.close_title(window, cx);
            return;
        }
        if self.property_field.is_none() && self.table_field.is_some() {
            let place = self.open_cell_place();
            if !self.step_table_cell(0, 1, window, cx) {
                self.leave_table(place, window, cx);
            }
            return;
        }
        self.buf.forget_planted();
        self.vertical(1, false, window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, true, window, cx);
    }

    fn move_word_left(&mut self, _: &MoveWordLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step_word(false, false)) {
            return;
        }
        self.move_each(false, window, cx, |this, _, s| {
            (this.buf.word_left(s.head), None)
        });
    }

    fn move_word_right(&mut self, _: &MoveWordRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.step_word(true, false)) {
            return;
        }
        self.move_each(false, window, cx, |this, _, s| {
            (this.buf.word_right(s.head), None)
        });
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_apply(cx, |f| f.step_word(false, true)) {
            return;
        }
        self.move_each(true, window, cx, |this, _, s| {
            (this.buf.word_left(s.head), None)
        });
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_apply(cx, |f| f.step_word(true, true)) {
            return;
        }
        self.move_each(true, window, cx, |this, _, s| {
            (this.buf.word_right(s.head), None)
        });
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.property_suggest_page(false, cx) {
            return;
        }
        let page = self.suggest.as_ref().map_or(0, SuggestState::page) as isize;
        if self.suggest_step(-page, cx) {
            return;
        }
        self.page(false, false, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.property_suggest_page(true, cx) {
            return;
        }
        let page = self.suggest.as_ref().map_or(0, SuggestState::page) as isize;
        if self.suggest_step(page, cx) {
            return;
        }
        self.page(true, false, window, cx);
    }

    fn select_page_up(&mut self, _: &SelectPageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.page(false, true, window, cx);
    }

    fn select_page_down(
        &mut self,
        _: &SelectPageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page(true, true, window, cx);
    }

    fn line_start(&mut self, _: &LineStart, window: &mut Window, cx: &mut Context<Self>) {
        if self.suggest_step(isize::MIN, cx) {
            return;
        }
        if self.title_apply(cx, |f| f.move_to_edge(false, false)) {
            return;
        }
        if let Some(f) = self.active_field() {
            f.home();
            self.sync_table_field(cx);
            return;
        }
        self.row_boundary(false, false, window, cx);
    }

    fn line_end(&mut self, _: &LineEnd, window: &mut Window, cx: &mut Context<Self>) {
        if self.suggest_step(isize::MAX, cx) {
            return;
        }
        if self.title_apply(cx, |f| f.move_to_edge(true, false)) {
            return;
        }
        if let Some(f) = self.active_field() {
            f.end();
            self.sync_table_field(cx);
            return;
        }
        self.row_boundary(true, false, window, cx);
    }

    fn select_line_start(
        &mut self,
        _: &SelectLineStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.row_boundary(false, true, window, cx);
    }

    fn select_line_end(&mut self, _: &SelectLineEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.row_boundary(true, true, window, cx);
    }

    fn document_start(&mut self, _: &DocumentStart, window: &mut Window, cx: &mut Context<Self>) {
        self.buf.goal = None;
        self.move_to(0, false, window, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.buf.goal = None;
        self.move_to(self.buf.len(), false, window, cx);
    }

    fn select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buf.goal = None;
        self.move_to(0, true, window, cx);
    }

    fn select_document_end(
        &mut self,
        _: &SelectDocumentEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buf.goal = None;
        self.move_to(self.buf.len(), true, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(cx);
    }

    /// Ctrl+A, and the context menu's "Select all" row.
    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        // The inline title is the one field with a selection to take.
        if self.title_apply(cx, |f| f.select_all()) {
            return;
        }
        // An open field takes the keys the way backspace and delete give
        // them to it. It carries a caret and no selection, so there is
        // nothing for Ctrl+A to take; what it must not do is select the
        // document behind the field, which the next Ctrl+X would delete.
        if self.field_kind().is_some() {
            return;
        }
        self.buf.select_all();
        cx.notify();
    }

    // ----- editing actions -------------------------------------------------------

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        // A properties field has the pill gesture behind it, so it takes the
        // press through its own path.
        if self.title_apply(cx, |f| f.backspace()) {
            return;
        }
        if self.property_field.is_some() {
            self.backspace_property_field(window, cx);
            return;
        }
        if let Some(f) = self.active_field() {
            let _ = f.backspace(None);
            self.sync_table_field(cx);
            return;
        }
        let kind = if self.selection().is_empty() {
            EditKind::Backspace
        } else {
            EditKind::Other
        };
        // Backspace between an empty pair takes both characters.
        let opts = self.auto_pair();
        self.delete_all(
            move |buf, at| autopair::backspace_range(buf.text(), at, opts),
            kind,
            window,
            cx,
        );
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_apply(cx, |f| f.delete()) {
            return;
        }
        if let Some(f) = self.active_field() {
            f.delete();
            self.sync_table_field(cx);
            return;
        }
        let kind = if self.selection().is_empty() {
            EditKind::Delete
        } else {
            EditKind::Other
        };
        self.delete_all(|buf, at| at..buf.next_char_boundary(at), kind, window, cx);
    }

    /// Deletes from the caret of an open table cell to where `to` puts it,
    /// and says whether one is open. The document's caret is in the cell's
    /// source, where the document's own command would take the pipe too.
    fn delete_cell_word(
        &mut self,
        to: impl Fn(&TextBuffer, usize) -> usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.property_field.is_some() {
            return false;
        }
        let Some(cell) = self.table_field.as_mut() else {
            return false;
        };
        let at = cell.field.cursor;
        let end = to(&TextBuffer::from_file(&cell.field.text), at);
        cell.field.text.replace_range(at.min(end)..at.max(end), "");
        cell.field.cursor = at.min(end);
        cell.field.marked = None;
        self.sync_table_field(cx);
        true
    }

    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_apply(cx, |f| f.delete_word_back()) {
            return;
        }
        if self.delete_cell_word(TextBuffer::word_left, cx) {
            return;
        }
        self.delete_all(|buf, at| buf.word_left(at)..at, EditKind::Other, window, cx);
    }

    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.delete_cell_word(TextBuffer::word_right, cx) {
            return;
        }
        self.delete_all(
            |buf, at| at..buf.word_right(at),
            EditKind::Other,
            window,
            cx,
        );
    }

    /// Cmd+Backspace on macOS: the line before the caret, or the line
    /// break before it when the caret is at the start of a line.
    fn delete_to_line_start(
        &mut self,
        _: &DeleteToLineStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field_open() {
            return;
        }
        self.delete_all(
            |buf, at| match buf.line_range(buf.cursor_at(at).line).start {
                start if start < at => start..at,
                _ => buf.prev_char_boundary(at)..at,
            },
            EditKind::Other,
            window,
            cx,
        );
    }

    /// Ctrl+K and Cmd+Delete on macOS: the line after the caret, or the line
    /// break after it when the caret is at the end of a line.
    fn delete_to_line_end(
        &mut self,
        _: &DeleteToLineEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field_open() {
            return;
        }
        self.delete_all(
            |buf, at| match buf.line_range(buf.cursor_at(at).line).end {
                end if end > at => at..end,
                _ => at..buf.next_char_boundary(at),
            },
            EditKind::Other,
            window,
            cx,
        );
    }

    /// Enter: a newline that continues list and quote markers and the
    /// numbering of ordered lists, and clears or outdents an empty item.
    /// With several cursors, or a selection, a plain newline at each.
    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        if self.accept_suggestion(Accept::Whole, window, cx) {
            return;
        }
        // Enter in the inline title takes the name and goes to the document.
        if self.title_edit.is_some() {
            self.commit_title(window, cx);
            return;
        }
        // Enter in a properties field commits it, as Obsidian's does, and in
        // a list's trailing input leaves that input focused for the next
        // item.
        if self.property_field.is_some() {
            self.enter_property_field(window, cx);
            return;
        }
        // In a table cell it commits and drops into the cell below; on the
        // last row it appends a row and drops into the same column of it, as
        // Obsidian's does. Enter never leaves the table: Arrow Down does.
        if self.table_field.is_some() {
            let place = self.open_cell_place();
            if !self.step_table_cell(0, 1, window, cx) {
                self.append_table_row(place, false, cx);
            }
            return;
        }
        if self.buf.newline(self.tab_size, self.smart_indent_list) {
            self.after_edit(Some(window), cx);
        }
    }

    /// Shift+Enter: a plain newline.
    fn newline_plain(&mut self, _: &NewlinePlain, window: &mut Window, cx: &mut Context<Self>) {
        if self.accept_suggestion(Accept::Typed, window, cx) {
            return;
        }
        self.insert_all("\n", EditKind::Other, window, cx);
    }

    /// Tab: indents list items and selected lines by one step (renumbering
    /// the ordered lists it touches), and inserts the step anywhere else.
    fn tab(&mut self, _: &Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.accept_suggestion(Accept::Inside, window, cx) {
            return;
        }
        // Tab leaves the inline title for the document, a blur of the title:
        // a changed name renames the file.
        if self.title_edit.is_some() {
            self.blur_title(cx);
            self.close_title(window, cx);
            return;
        }
        // Tab walks the cells of a table, committing each as it leaves it,
        // and past the last cell appends a row and lands in its first cell.
        if self.table_field.is_some() {
            let place = self.open_cell_place();
            if !self.step_table_cell(1, 0, window, cx) {
                self.append_table_row(place, true, cx);
            }
            return;
        }
        // Tab commits a key field and moves to that property's value, as
        // Obsidian's key input does (`enterkeyhint="next"`). From a value
        // field it just commits, since there is nothing after it.
        match self.tab_property_suggestion() {
            property_suggest::TabPick::None => {}
            property_suggest::TabPick::Entered => {
                self.write_entered_property_field(window, cx);
                return;
            }
            property_suggest::TabPick::Filled => {
                cx.notify();
                return;
            }
        }
        if let Some(field) = self.property_field.clone() {
            // Tab on a new row's empty name does nothing: the row and its
            // list stay (Obsidian 1.15.1, `property-suggestions.mjs`,
            // `tabOnOpening`). Committing it would close the row.
            if properties::unnamed_new_row(&field) {
                return;
            }
            self.commit_property_field(Some(window), cx);
            if field.part == Part::Key {
                self.open_value_of_named_key(&field);
            }
            cx.notify();
            return;
        }
        if self
            .buf
            .indent(self.use_tab, self.tab_size, self.smart_indent_list)
        {
            self.after_edit(Some(window), cx);
        }
    }

    /// Shift+Tab: removes one indentation step from the selected lines,
    /// renumbering the ordered lists it touches.
    fn outdent(&mut self, _: &Outdent, window: &mut Window, cx: &mut Context<Self>) {
        if self.table_field.is_some() {
            self.step_table_cell(-1, 0, window, cx);
            return;
        }
        // Shift+Tab in a properties field writes what was typed and goes to
        // the row's other field, from the value to the name and from the
        // name to the value, as Obsidian 1.15.1 does
        // ([[Specification#Observed leaving an open field, Obsidian 1.15.1]]).
        // It never reaches the text: the caret there is on a line of the
        // block or wherever it was before the field opened, and that line
        // lost a step of its indentation.
        if let Some(field) = self.property_field.clone() {
            // A new row's empty name stays as it is, as under Tab.
            if !properties::unnamed_new_row(&field) {
                self.commit_property_field(Some(window), cx);
                self.property_field = properties::other_part(&field, &self.property_rows());
                cx.notify();
            }
            return;
        }
        if self
            .buf
            .outdent(self.use_tab, self.tab_size, self.smart_indent_list)
        {
            self.after_edit(Some(window), cx);
        }
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        // The cell was opened on bytes the undo is about to change. What was
        // typed in it is a step of the history, and is closed first, so the
        // space it can end in is not re-padded away as a step after a redo.
        if self.open_cell_place().is_some() {
            self.commit_table_field(Some(window), cx, None);
        }
        self.table_field = None;
        if self.buf.undo() {
            self.after_edit(Some(window), cx);
        }
        self.ensure_cell_at_caret(false, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.table_field = None;
        if self.buf.redo() {
            self.after_edit(Some(window), cx);
        }
        self.ensure_cell_at_caret(false, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    /// Ctrl+C, and the context menu's Copy row.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.title_edit.as_ref() {
            let range = edit.field.selection();
            if !range.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    edit.field.text()[range].to_string(),
                ));
            }
            return;
        }
        if self.field_kind().is_some() {
            return;
        }
        let ranges = self.buf.copy_ranges();
        if ranges.iter().any(|r| !r.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(self.buf.clipboard_text(&ranges)));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.cut_selection(window, cx);
    }

    /// Ctrl+X, and the context menu's Cut row.
    pub fn cut_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_edit.is_some() {
            self.copy_selection(cx);
            self.title_apply(cx, |f| f.insert(""));
            return;
        }
        if self.field_kind().is_some() {
            return;
        }
        let ranges = self.buf.copy_ranges();
        if ranges.iter().any(|r| !r.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(self.buf.clipboard_text(&ranges)));
            let edits = ranges.into_iter().map(|r| (r, String::new())).collect();
            self.edit_all(edits, EditKind::Other, Some(window), cx);
        }
    }

    /// Paste at every cursor; a clipboard with one line per cursor gives
    /// each its own line, the way CodeMirror pastes a multi-cursor copy.
    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_clipboard(window, cx);
    }

    /// Ctrl+Shift+V: the clipboard's plain text, whatever else it holds.
    fn paste_plain_action(&mut self, _: &PastePlain, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_plain(window, cx);
    }

    /// Ctrl+V, and the context menu's Paste row. Files a file manager
    /// copied, and an image, are saved as attachments and embedded (the
    /// workspace does the saving); copied rich text is written as Markdown
    /// while `autoConvertHtml` is on; anything else is the plain text, as
    /// Obsidian 1.15.0 does it
    /// ([[Specification#Observed HTML paste and file drops, Obsidian 1.15.0]]).
    pub fn paste_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        let text = item.as_ref().and_then(|item| item.text());
        // An open field takes text only, and drops the newlines a row
        // cannot hold.
        if self.title_edit.is_some() || self.active_field().is_some() {
            if let Some(text) = text {
                self.paste_text(&text, window, cx);
            }
            return;
        }
        let extra = crate::clipboard_extra::read(self.convert_html);
        if !extra.files.is_empty() {
            cx.emit(EditorEvent::Attachments(IncomingAttachments {
                image: None,
                paths: extra.files,
                dropped_at: None,
            }));
            return;
        }
        let image = item.as_ref().and_then(|item| {
            item.entries().iter().find_map(|e| match e {
                gpui::ClipboardEntry::Image(image) => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            cx.emit(EditorEvent::Attachments(IncomingAttachments {
                image: Some(image),
                paths: Vec::new(),
                dropped_at: None,
            }));
            return;
        }
        if self.convert_html {
            if let Some(html) = extra.html {
                let markdown = scoria_paste::to_markdown(&html);
                if !markdown.is_empty() && self.buf.paste(&markdown) {
                    self.after_edit(Some(window), cx);
                }
                return;
            }
        }
        if let Some(text) = text {
            self.paste_text(&text, window, cx);
        }
    }

    /// The context menu's "Paste as plain text" and Ctrl+Shift+V: the
    /// clipboard's `text/plain`, verbatim. A clipboard with only HTML on
    /// it pastes nothing, as in Obsidian.
    pub fn paste_plain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_text(&text, window, cx);
        }
    }

    fn paste_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Into the open field, which drops the newlines a row cannot hold.
        if self.title_apply(cx, |f| f.insert(text)) {
            return;
        }
        if let Some(field) = self.active_field() {
            field.insert(text);
            self.sync_table_field(cx);
            return;
        }
        if self.buf.paste(text) {
            self.after_edit(Some(window), cx);
        }
    }

    /// Files from outside the app dragged over the editor: kept while the
    /// pointer is over it, for the release to drop.
    fn drag_paths_over(
        &mut self,
        event: &gpui::DragMoveEvent<gpui::ExternalPaths>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drop_hover = event
            .bounds
            .contains(&event.event.position)
            .then(|| event.drag(cx).paths().to_vec());
    }

    /// Files dropped on the editor: their paths and the offset under the
    /// pointer, for the workspace to save and embed.
    fn drop_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.title_edit.is_some() {
            return;
        }
        let at = self
            .offset_at_point(window, position)
            .unwrap_or_else(|| self.buf.selection().end);
        window.focus(&self.focus_handle, cx);
        cx.emit(EditorEvent::Attachments(IncomingAttachments {
            image: None,
            paths,
            dropped_at: Some(at),
        }));
    }

    /// The embeds of what a paste or a drop brought in, as one undo step.
    /// A paste writes them at every cursor, over any selection. A drop
    /// writes `at_pointer` (the files copied in) where it landed and
    /// `at_caret` (files already in the vault, linked where they are) at
    /// the caret, which then sits after the dropped text: Obsidian 1.15.0's
    /// drop, both halves.
    pub fn insert_attachments(
        &mut self,
        dropped_at: Option<usize>,
        at_pointer: &str,
        at_caret: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = dropped_at else {
            let parts: Vec<&str> = [at_caret, at_pointer]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect();
            self.insert_at_cursors(&scoria_paste::joined_embeds(&parts), window, cx);
            return;
        };
        let at = at.min(self.buf.text().len());
        let caret = self.buf.selection().end;
        let mut edits = Vec::new();
        if !at_caret.is_empty() {
            edits.push((caret..caret, at_caret.to_string()));
        }
        if !at_pointer.is_empty() {
            edits.push((at..at, at_pointer.to_string()));
        }
        if edits.is_empty() {
            return;
        }
        edits.sort_by_key(|(r, _)| r.start);
        let shift = if !at_caret.is_empty() && caret <= at {
            at_caret.len()
        } else {
            0
        };
        let cursor = at + shift + at_pointer.len();
        self.buf
            .apply_edits(edits, Cursors::at(cursor), EditKind::Other);
        self.after_edit(Some(window), cx);
    }

    // ----- find and replace ------------------------------------------------------

    /// Opens the panel (Ctrl+F, or Ctrl+H with the replace row). The
    /// selection, when it sits on one line, becomes the query; an explicit
    /// `query` wins; otherwise the previous query stays.
    pub fn open_find(
        &mut self,
        query: &str,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.find.open = true;
        if replace {
            self.find.replace_shown = true;
        }
        let sel = self.selection();
        let selected = (sel.start != sel.end && !self.buf.text()[sel.clone()].contains('\n'))
            .then(|| self.buf.text()[sel].to_string());
        let text = if !query.is_empty() {
            Some(query.to_string())
        } else {
            selected
        };
        match text {
            Some(t) => self.find.query.update(cx, |q, cx| q.set_text(t, cx)),
            None => self.refresh_matches(cx),
        }
        // Obsidian's panel opens on the query whichever command opened
        // it; `replace` only decides whether the replacement row shows.
        // The whole query is selected the way a browser input's is, so the
        // first keystroke replaces the last note's query instead of
        // appending to it, and the old query is still there to keep.
        self.find.query.update(cx, |q, cx| q.select_all(cx));
        window.focus(&self.find.query.focus_handle(cx), cx);
        cx.notify();
    }

    /// Tab and Shift+Tab in the find panel move between the query and the
    /// replacement. With two fields each key does the same thing, and
    /// without the replacement row there is nowhere else to go.
    fn focus_other_field(
        &mut self,
        _: &FocusOtherField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.find.replace_shown {
            return;
        }
        let on_query = self.find.query.focus_handle(cx).is_focused(window);
        let field = if on_query {
            &self.find.replacement
        } else {
            &self.find.query
        };
        // Tabbing into a field selects what it holds, as it does between
        // two HTML inputs.
        field.update(cx, |f, cx| f.select_all(cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.notify();
    }

    /// Escape: closes the autocompletion popup first, then writes an open
    /// table cell or abandons an open property field, then drops extra cursors, then closes the panel.
    fn close_find(&mut self, _: &CloseFind, window: &mut Window, cx: &mut Context<Self>) {
        // Vim's normal and visual modes: Escape cancels what is pending.
        if self.vim_commands() && self.vim_key(vim::Key::Esc, window, cx) {
            return;
        }
        if self.title_edit.is_some() {
            // Escape puts the title back and the caret in the document.
            self.close_title(window, cx);
        } else if self.table_select.take().is_some() {
            cx.notify();
        } else if self.suggest.is_some() {
            self.close_suggest(cx);
        } else if self.table_field.is_some() {
            // Obsidian's cell has no field to abandon: what was typed is
            // already in the note, and Escape leaves it there (probe of
            // 2026-11-08). So the cell is written, not thrown away.
            self.commit_table_field(Some(window), cx, None);
            self.ensure_cell_at_caret(false, cx);
        } else if self.close_property_suggest(cx) {
            // The list goes; the field and its text stay.
        } else if self.cancel_property_field(cx) {
        } else if self.vim.is_some() && self.vim_key(vim::Key::Esc, window, cx) {
            // Insert mode, with no popup or field left to close first.
        } else if !self.buf.extra.is_empty() && self.focus_handle.is_focused(window) {
            self.buf.collapse_cursors();
            cx.notify();
        } else if self.find.open {
            self.find.open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    /// Flips match case or regex and searches again.
    fn toggle_find_option(&mut self, regex: bool, cx: &mut Context<Self>) {
        if regex {
            self.find.opts.regex = !self.find.opts.regex;
        } else {
            self.find.opts.match_case = !self.find.opts.match_case;
        }
        self.query_changed(cx);
    }

    /// Recomputes the matches for the current query (after an edit, or
    /// when the query changes); the selected match is kept where it still is.
    fn refresh_matches(&mut self, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        let query = self.find.query.read(cx).text().to_string();
        self.find.matches = find::find_matches(self.buf.text(), &query, self.find.opts);
        let sel = self.selection();
        self.find.current = self.find.matches.iter().position(|m| *m == sel);
    }

    /// Typing in the query selects the first match from the cursor on.
    fn query_changed(&mut self, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        self.refresh_matches(cx);
        let from = self.selection().start;
        if let Some(ix) = find::next_from(&self.find.matches, from) {
            self.select_match(ix, cx);
        } else {
            self.find.current = None;
            cx.notify();
        }
    }

    fn select_match(&mut self, ix: usize, cx: &mut Context<Self>) {
        let m = self.find.matches[ix].clone();
        self.buf.collapse_cursors();
        self.buf.anchor = m.start;
        self.buf.head = m.end;
        self.find.current = Some(ix);
        self.buf.goal = None;
        self.pending_reveal = true;
        cx.notify();
    }

    /// Enter and Shift+Enter in the query: the next or previous match.
    fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let sel = self.selection();
        let ix = if forward {
            let from = if self
                .find
                .current
                .is_some_and(|c| self.find.matches[c] == sel)
            {
                sel.end
            } else {
                sel.start
            };
            find::next_from(&self.find.matches, from)
        } else {
            find::previous_from(&self.find.matches, sel.start)
        };
        match ix {
            Some(ix) => self.select_match(ix, cx),
            None => self.find.current = None,
        }
    }

    fn find_next(&mut self, _: &FindNext, _: &mut Window, cx: &mut Context<Self>) {
        self.find_step(true, cx);
    }

    fn find_previous(&mut self, _: &FindPrevious, _: &mut Window, cx: &mut Context<Self>) {
        self.find_step(false, cx);
    }

    /// Find all (Alt+Enter in the query): every match becomes a selection,
    /// the panel closes and the editor takes focus, so typing edits them
    /// all at once.
    fn find_all(&mut self, _: &FindAll, window: &mut Window, cx: &mut Context<Self>) {
        self.find_all_matches(window, cx);
    }

    /// [`Editor::find_all`] for the command line (`--find-all`).
    pub fn find_all_matches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A query set in the same update has not reported its change yet.
        self.refresh_matches(cx);
        if self.find.matches.is_empty() {
            return;
        }
        let sels: Vec<Sel> = self
            .find
            .matches
            .iter()
            .map(|m| Sel {
                anchor: m.start,
                head: m.end,
                goal: None,
            })
            .collect();
        let primary = self.find.current.unwrap_or(0).min(sels.len() - 1);
        self.buf.set_cursors(Cursors { sels, primary });
        self.find.open = false;
        window.focus(&self.focus_handle, cx);
        self.pending_reveal = true;
        cx.notify();
    }

    /// What replaces the match at `m` under the current options.
    fn replacement_for(&self, m: &Range<usize>, cx: &Context<Self>) -> String {
        let with = self.find.replacement.read(cx).text().to_string();
        let query = self.find.query.read(cx).text();
        match find::compile(query, self.find.opts) {
            Some(re) => find::replacement_for(self.buf.text(), m, &re, self.find.opts, &with),
            None => with,
        }
    }

    /// Replaces the selected match and moves to the next one; with no match
    /// selected, only moves.
    fn replace_next(&mut self, cx: &mut Context<Self>) {
        let sel = self.selection();
        if let Some(ix) = self.find.current.filter(|&c| self.find.matches[c] == sel) {
            let m = self.find.matches[ix].clone();
            let with = self.replacement_for(&m, cx);
            self.edit_many_no_window(vec![(m.clone(), with.clone())], m.start + with.len(), cx);
        }
        self.find_step(true, cx);
    }

    /// Replaces every match in one undo step.
    fn replace_all(&mut self, cx: &mut Context<Self>) {
        if self.find.matches.is_empty() {
            return;
        }
        let edits: Vec<(Range<usize>, String)> = self
            .find
            .matches
            .iter()
            .map(|m| (m.clone(), self.replacement_for(m, cx)))
            .collect();
        // The cursor lands after the last replacement in the new text.
        let last_end = edits.last().map(|(r, _)| r.end).unwrap_or(0);
        let cursor = shifted(last_end, &edits);
        self.edit_many_no_window(edits, cursor, cx);
    }

    /// `edit_many` from a field's event, where no window is at hand: the
    /// cursor is revealed on the next frame.
    fn edit_many_no_window(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        cursor: usize,
        cx: &mut Context<Self>,
    ) {
        self.buf
            .apply_edits(edits, Cursors::at(cursor), EditKind::Other);
        self.after_edit(None, cx);
    }

    // ----- mouse ---------------------------------------------------------------

    /// The visible line under a window point, shaped as painted, and the
    /// display byte nearest the point.
    /// Reopens, refreshes or closes the autocompletion popup for the text
    /// before the cursor.
    ///
    /// `opening` is set after an edit. A bare cursor move only refreshes a
    /// popup that is already open, so clicking into the middle of a link
    /// that is already written does not pop one up.
    fn update_suggest(&mut self, opening: bool, cx: &mut Context<Self>) {
        if !opening && self.suggest.is_none() {
            return;
        }
        // One query, one cursor: a suggestion inserted at several at once
        // would be several different links.
        // A field has none: what a popup accepts goes into the document.
        if self.cursor_count() > 1 || self.property_field.is_some() || self.table_field.is_some() {
            self.close_suggest(cx);
            return;
        }
        let Some(state) = self.suggest_vault.clone() else {
            self.close_suggest(cx);
            return;
        };
        let cursor = self.cursor();
        let line = self.buf.line_text(cursor.line).to_string();
        let Some(t) = suggest::trigger(&line, cursor.col) else {
            self.update_slash(&line, cursor, cx);
            return;
        };
        self.slash_commands = None;
        let items = self.offer(&state, &t);
        if items.is_empty() {
            self.close_suggest(cx);
            return;
        }
        self.suggest = Some(SuggestState {
            line: cursor.line,
            range: t.range.clone(),
            items,
            selected: 0,
            slash: false,
        });
        cx.notify();
    }

    /// The slash popup, when no link or tag query is open: a `/` at a line
    /// start or after whitespace, with the Slash commands plugin on. The
    /// first keystroke asks the workspace for its commands; the rows are
    /// then filtered here on every keystroke, and the popup closes when
    /// none match, as Obsidian's does.
    fn update_slash(&mut self, line: &str, cursor: Cursor, cx: &mut Context<Self>) {
        let t = if self.slash_enabled {
            suggest::slash_trigger(line, cursor.col)
        } else {
            None
        };
        let Some(t) = t else {
            self.close_suggest(cx);
            return;
        };
        let Some(commands) = self.slash_commands.as_ref() else {
            if self.suggest.take().is_some() {
                cx.notify();
            }
            cx.emit(EditorEvent::SlashCommands);
            return;
        };
        let items = suggest::slash_rows(
            &commands.entries,
            &commands.pinned,
            &commands.recent,
            t.query,
        );
        if items.is_empty() {
            self.close_suggest(cx);
            return;
        }
        self.suggest = Some(SuggestState {
            line: cursor.line,
            range: t.range.clone(),
            items,
            selected: 0,
            slash: true,
        });
        cx.notify();
    }

    /// The rows the vault offers for `t`, read under its locks.
    fn offer(&self, state: &Arc<VaultState>, t: &suggest::Triggered<'_>) -> Vec<Suggestion> {
        let vault = state.vault();
        let cache = state.cache();
        let show_unsupported = state.app().show_unsupported_files.unwrap_or(false);
        // Only a `#^` query asks for a note's text, so this costs nothing
        // on the common `[[` keystroke.
        let texts = |path: &str| state.texts().get(path).map(|t| t.to_string());
        suggest::suggestions(
            t,
            &suggest::Vault {
                files: vault.files(),
                cache: &cache,
                source: self.name.as_ref(),
                show_unsupported,
                text: &texts,
                excluded: &state.excluded(),
            },
        )
    }

    pub(crate) fn close_suggest(&mut self, cx: &mut Context<Self>) {
        // The next `/` asks again, for the pins and recent commands as
        // they are then.
        self.slash_commands = None;
        if self.suggest.take().is_some() {
            cx.notify();
        }
    }

    /// Moves the popup's selection, if it is open. Up, down, the page keys
    /// and Home and End all belong to the popup while it is, which is what
    /// Obsidian's popup binds.
    fn suggest_step(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        // A properties field's list takes them first: with a field open the
        // document has no popup of its own.
        if self.property_suggest_step(delta, cx) {
            return true;
        }
        let Some(s) = self.suggest.as_mut() else {
            return false;
        };
        match delta {
            isize::MIN => s.select_first(),
            isize::MAX => s.select_last(),
            delta => s.step(delta),
        }
        cx.notify();
        true
    }

    /// Accepts the selected row, if the popup is open.
    fn accept_suggestion(
        &mut self,
        accept: Accept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((ix, slash)) = self.suggest.as_ref().map(|s| (s.selected, s.slash)) else {
            return false;
        };
        if slash {
            return match accept {
                Accept::Whole => self.accept_suggestion_at(ix, accept, window, cx),
                // Tab does nothing while the slash popup is up, and
                // Shift+Enter is a plain newline that closes it.
                Accept::Inside => true,
                Accept::Typed => {
                    self.close_suggest(cx);
                    false
                }
            };
        }
        self.accept_suggestion_at(ix, accept, window, cx)
    }

    /// Accepting a slash popup row: the `/query` before the caret comes
    /// out, the caret goes where the `/` was, and the workspace is asked to
    /// run the command, after which the two are one undo step.
    fn accept_slash(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((id, at, end)) =
            self.suggest
                .as_ref()
                .and_then(|s| match &s.items.get(ix)?.item {
                    suggest::Item::Command { id, .. } => Some((id.clone(), s.line, s.range.end)),
                    _ => None,
                })
        else {
            return false;
        };
        let line = self.buf.line_text(at).to_string();
        let Some(t) = suggest::slash_trigger(&line, end) else {
            self.close_suggest(cx);
            return false;
        };
        let (range, caret) = suggest::slash_accept_edit(self.buf.line_range(at).start, &t);
        self.close_suggest(cx);
        self.slash_undo_from = Some(self.buf.undo_depth());
        self.edit_many(vec![(range, String::new())], caret, None, window, cx);
        cx.emit(EditorEvent::RunCommand(id));
        true
    }

    /// Writes the row at `ix` into the document and puts the cursor where
    /// the accept key leaves it. The trigger is read from the line again so
    /// the text that is replaced is the text that is there now.
    pub(crate) fn accept_suggestion_at(
        &mut self,
        ix: usize,
        accept: Accept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.suggest.as_ref().is_some_and(|s| s.slash) {
            return self.accept_slash(ix, window, cx);
        }
        let Some(state) = self.suggest_vault.clone() else {
            return false;
        };
        let Some((item, at, end)) = self.suggest.as_ref().and_then(|s| {
            let item = s.items.get(ix).map(|row| row.item.clone())?;
            Some((item, s.line, s.range.end))
        }) else {
            return false;
        };
        // A block with no id of its own cannot be linked until one is
        // written. The id goes in first, into this note or into the other
        // one, and the link is only written if that succeeded.
        let (item, own_note) = match item {
            suggest::Item::Block {
                path,
                id: BlockId::New { end, placement },
            } => match self.write_block_id(&state, &path, end, placement, cx) {
                Some((id, own)) => (
                    suggest::Item::Block {
                        path,
                        id: BlockId::Existing(id),
                    },
                    own,
                ),
                None => {
                    self.close_suggest(cx);
                    return false;
                }
            },
            other => (other, None),
        };
        let line_start = self.buf.line_range(at).start;
        let line = self.buf.line_text(at).to_string();
        let Some(t) = suggest::trigger(&line, end) else {
            self.close_suggest(cx);
            return false;
        };
        let ins = {
            let vault = state.vault();
            let cache = state.cache();
            let show_unsupported = state.app().show_unsupported_files.unwrap_or(false);
            let texts = |path: &str| state.texts().get(path).map(|t| t.to_string());
            suggest::insert(
                &t,
                &item,
                accept,
                &suggest::Vault {
                    files: vault.files(),
                    cache: &cache,
                    source: self.name.as_ref(),
                    show_unsupported,
                    text: &texts,
                    excluded: &state.excluded(),
                },
                &self.link_options,
            )
        };
        let range = line_start + t.range.start..line_start + t.range.end + ins.consume;
        let mut cursor = range.start + ins.cursor;
        self.suggest = None;
        // An id written into this very note is part of the same edit, so
        // one undo takes back the whole accept.
        let mut edits = vec![(range.clone(), ins.text)];
        if let Some(id_ins) = own_note {
            if id_ins.range.start <= range.start {
                let grew = id_ins.text.len() as isize - id_ins.range.len() as isize;
                cursor = (cursor as isize + grew).max(0) as usize;
            }
            edits.push((id_ins.range, id_ins.text));
        }
        // One undo step, and the cursor where the insertion asks for it:
        // after the link for Enter, inside the brackets for Tab, where
        // `after_edit` opens the popup again on what is left to type.
        self.edit_many(edits, cursor, None, window, cx);
        true
    }

    /// Writes an id onto the block a row points at, so the row can be
    /// linked to.
    ///
    /// Returns the id, and the edit to fold into this note's own when the
    /// block is in the note being edited — that case has to go through the
    /// buffer, or the next save would write the id straight back out.
    /// `None` when nothing could be written, and the accept is abandoned.
    fn write_block_id(
        &mut self,
        state: &Arc<VaultState>,
        path: &str,
        end: usize,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Option<(String, Option<IdInsertion>)> {
        let target = if path.is_empty() {
            self.name.to_string()
        } else {
            path.to_string()
        };
        let own = target == self.name.as_ref();
        // The note being edited is planned against the buffer, which is
        // ahead of the disk; another note against its own bytes.
        let text = if own {
            self.buf.text().to_string()
        } else {
            state.texts().get(&target)?.to_string()
        };
        let id = {
            let cache = state.cache();
            let taken = cache.file(&target).map(|m| m.blocks.clone())?;
            blocks::new_id(self.id_seed(), &taken)
        };
        let nl = if self.buf.crlf() && own {
            "\r\n"
        } else {
            newline_of(&text)
        };
        // A block an id cannot be written onto is refused rather than
        // written to, so a link Scoria writes always resolves.
        let Some(insertion) = blocks::plan_id(&text, end, placement, &id, nl) else {
            cx.emit(EditorEvent::Reported(
                format!("No id can be written onto that block in {target}").into(),
            ));
            return None;
        };
        if own {
            return Some((id, Some(insertion)));
        }
        match state.write_block_id(&target, &text, &insertion) {
            Ok(()) => Some((id, None)),
            Err(err) => {
                cx.emit(EditorEvent::Reported(err.into()));
                None
            }
        }
    }

    /// The heading the cursor's line is, as `#Heading` — the subpath
    /// "Bookmark heading under cursor..." records. `None` off a heading.
    pub fn heading_subpath_at_cursor(&self) -> Option<String> {
        let line = self.cursor().line as u32;
        let meta = scoria_cache::index_markdown(self.buf.text());
        meta.headings
            .iter()
            .find(|h| h.position.start.line == line)
            .map(|h| format!("#{}", h.heading.trim()))
    }

    /// What the editor menu's Format and Paragraph rows check at the caret:
    /// the caret line's heading level, and whether the caret sits inside a
    /// strong, an emphasis or a code span, read off the line's highlight
    /// spans (the one parser's).
    pub fn menu_checks(&self) -> crate::file_menu::MenuChecks {
        let cursor = self.cursor();
        let spans = self
            .highlights
            .get(cursor.line)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let inside = |want: fn(&HighlightKind) -> bool| {
            spans
                .iter()
                .any(|s| want(&s.kind) && s.range.start < cursor.col && cursor.col < s.range.end)
        };
        crate::file_menu::MenuChecks {
            heading: self.heading_to_rename().map_or(0, |h| h.level),
            bold: inside(|k| matches!(k, HighlightKind::Strong)),
            italic: inside(|k| matches!(k, HighlightKind::Emphasis)),
            code: inside(|k| matches!(k, HighlightKind::Code)),
        }
    }

    /// The ATX heading the caret's line is, which is when
    /// `editor:rename-heading` is offered: not off a heading, and not on
    /// either line of a setext heading (Obsidian 1.15.0, 2026-11-09).
    pub fn heading_to_rename(&self) -> Option<scoria_cache::AtxHeading> {
        scoria_cache::atx_heading_at(self.buf.text(), self.cursor().line as u32)
    }

    /// Applies a heading rename's edits to the note itself as one undo step.
    /// When the heading line changed the caret ends at the start of that
    /// line, where Obsidian leaves it; otherwise it stays where it was.
    pub fn apply_heading_rename(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        heading: &scoria_cache::AtxHeading,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let renamed = edits.iter().any(|(r, _)| *r == heading.span);
        let at = if renamed {
            heading.line_start
        } else {
            self.buf.head
        };
        // The caret in post-edit coordinates: shifted by every edit before it.
        let shift: isize = edits
            .iter()
            .filter(|(r, _)| r.end <= at)
            .map(|(r, t)| t.len() as isize - r.len() as isize)
            .sum();
        let cursor = (at as isize + shift).max(0) as usize;
        self.edit_many(edits, cursor, None, window, cx);
    }

    /// The id of the block under the cursor, written into the note first
    /// when it has none — what "Bookmark block under cursor..." does. The
    /// buffer, not the disk, is what the cursor is in, so the block is
    /// found in the buffer's own index and the id goes in as one edit the
    /// autosave writes. `None` on a block that takes no id (a list as a
    /// whole, a thematic break, the frontmatter), which is reported.
    pub fn block_id_at_cursor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let line = self.cursor().line as u32;
        let text = self.buf.text().to_string();
        let meta = scoria_cache::index_markdown(&text);
        let section = meta
            .sections
            .iter()
            .rfind(|s| s.position.start.line <= line && line <= s.position.end.line)?;
        if let Some(id) = &section.id {
            return Some(id.clone());
        }
        let Some(placement) = Placement::of(section.kind) else {
            cx.emit(EditorEvent::Reported(
                "That block cannot take a block id".into(),
            ));
            return None;
        };
        let id = blocks::new_id(self.id_seed(), &meta.blocks);
        let nl = if self.buf.crlf() {
            "\r\n"
        } else {
            newline_of(&text)
        };
        let Some(insertion) =
            blocks::plan_id(&text, section.position.end.offset, placement, &id, nl)
        else {
            cx.emit(EditorEvent::Reported(
                "No id can be written onto that block".into(),
            ));
            return None;
        };
        let cursor = self.buf.head;
        self.edit_many(
            vec![(insertion.range.clone(), insertion.text.clone())],
            cursor,
            None,
            window,
            cx,
        );
        Some(id)
    }

    /// A seed for a fresh block id. The clock is the only randomness the
    /// workspace has, and an id only has to be unique within its note.
    fn id_seed(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ (self.buf.head as u64).wrapping_mul(0x9e37_79b9)
    }

    /// Where the popup is drawn: under the start of the query, in the
    /// editor's own coordinates.
    fn suggest_anchor(&self, state: &SuggestState) -> Option<Anchor> {
        let shaped = self.layout.cursor_line.clone()?;
        let (row, x) = shaped.row_and_x(state.range.start.min(state.range.end));
        let rh = shaped.row_height;
        let origin = self.layout.bounds.origin;
        let top = self.layout.cursor_top - origin.y + shaped.text_top(row);
        Some(Anchor {
            x: self.layout.content_x - origin.x + x,
            top,
            bottom: top + rh,
            width: self.layout.bounds.size.width,
            height: self.layout.bounds.size.height,
        })
    }

    /// Resolves a window point against the last frame's layout. `None`
    /// where that frame's line is no longer in the note ([`hit_row`]).
    fn display_hit(&self, window: &mut Window, position: Point<Pixels>) -> Option<Hit> {
        let layout = &self.layout;
        if layout.line_height <= px(0.) || layout.visible.is_empty() {
            return None;
        }
        let y = position.y - layout.bounds.origin.y;
        let x = position.x - layout.content_x;
        // A point above the first line or below the last still names a row,
        // so the caret has somewhere to go, but it is on no line of text:
        // `on_line` carries that down to the glyph.
        let (vl, row, on_line) = hit_row(&layout.visible, y, self.line_count())?;
        let shaped = self.shape(window, vl.line)?;
        let display = shaped.display_index_at(x, row);
        let glyph = if on_line {
            shaped.glyph_index_at(x, row)
        } else {
            None
        };
        Some(Hit {
            line: vl.line,
            shaped,
            display,
            glyph,
            row,
            x,
        })
    }

    /// The buffer offset under a window point, using the last frame's layout.
    fn offset_at_point(&self, window: &mut Window, position: Point<Pixels>) -> Option<usize> {
        let hit = self.display_hit(window, position)?;
        // Never inside a grapheme cluster: a click on an accented letter,
        // a flag or an emoji goes to the edge of it nearer the pointer.
        let col = self
            .buf
            .snap_col(hit.line, hit.shaped.to_source(hit.display), |c| {
                hit.shaped.distance(c, hit.row, hit.x)
            });
        Some(self.buf.line_starts()[hit.line] + col)
    }

    /// The link whose glyphs are under a window point: its line, source
    /// range and target, and the line box of its first glyph in window
    /// coordinates, which is what page preview anchors to. Internal links
    /// only: an external link and a tag preview nothing.
    fn link_under(
        &self,
        position: Point<Pixels>,
        window: &mut Window,
    ) -> Option<(usize, Range<usize>, LinkTarget, Bounds<Pixels>)> {
        let hit = self.display_hit(window, position)?;
        let d = hit.glyph?;
        let col = hit.shaped.to_source(d);
        let (range, target) = self.link_span_at(hit.line, col, false)?;
        if !matches!(target, LinkTarget::Internal(_)) {
            return None;
        }
        let vl = self.layout.visible.iter().find(|v| v.line == hit.line)?;
        let (row, x) = hit.shaped.row_and_x(range.start);
        let top = self.layout.bounds.origin.y + vl.top + vl.text_top(row);
        let anchor = Bounds::new(
            point(self.layout.content_x + x, top),
            size(px(1.), vl.row_height),
        );
        Some((hit.line, range, target, anchor))
    }

    /// The link under source byte `col` of `line`. With `rendered_only`,
    /// only a link Live Preview shows rendered counts (a revealed one is
    /// being edited).
    fn link_at(&self, line: usize, col: usize, rendered_only: bool) -> Option<LinkTarget> {
        self.link_span_at(line, col, rendered_only)
            .map(|(_, target)| target)
    }

    /// [`Editor::link_at`] with the source range of the link's span.
    fn link_span_at(
        &self,
        line: usize,
        col: usize,
        rendered_only: bool,
    ) -> Option<(Range<usize>, LinkTarget)> {
        let spans = self.highlights.get(line)?;
        let touch = self.touches_on_line(line);
        let text = self.buf.line_text(line);
        for s in spans {
            if !(s.range.start <= col && col < s.range.end) {
                continue;
            }
            let revealed = preview::touches(&touch, &s.range);
            if rendered_only && revealed {
                continue;
            }
            let t = text.get(s.range.clone())?;
            let target = match s.kind {
                HighlightKind::Wikilink | HighlightKind::Embed => {
                    let inner = t
                        .trim_start_matches('!')
                        .trim_start_matches("[[")
                        .trim_end_matches("]]");
                    let body = inner.split('|').next().unwrap_or(inner);
                    LinkTarget::Internal(body.to_string())
                }
                HighlightKind::Link if reference_label(t).is_some() => {
                    // `[text][label]` and `[label][]` go where the label's
                    // definition says, a note's name included: Obsidian
                    // hands it over as an address and says it cannot open
                    // it (`link-places.mjs` `p03`).
                    let Some(dest) = self.definition_of(reference_label(t)?) else {
                        continue;
                    };
                    LinkTarget::External(dest)
                }
                HighlightKind::Link => {
                    // `[text](dest "title")`; a shortcut reference (`[label]`)
                    // is not followed, in Obsidian's editor it is text.
                    let Some(dest) = edited_part(s.kind, t).and_then(|part| t.get(part)) else {
                        continue;
                    };
                    if scoria_markdown::html::is_vault_destination(dest) {
                        LinkTarget::Internal(
                            scoria_markdown::html::percent_decode(dest).into_owned(),
                        )
                    } else {
                        LinkTarget::External(dest.to_string())
                    }
                }
                HighlightKind::Url => LinkTarget::External(bare_address(t)),
                HighlightKind::Tag => LinkTarget::Tag(t.trim_start_matches('#').to_string()),
                _ => continue,
            };
            return Some((s.range.clone(), target));
        }
        // The address of a link reference definition is a link where it
        // stands (`[label]: address`), with "Edit link" in its menu.
        let part = self.definition_address_at(line, col)?;
        if rendered_only && preview::touches(&touch, &part) {
            return None;
        }
        let dest = text.get(part.clone())?.to_string();
        Some((part, LinkTarget::External(dest)))
    }

    /// Where the address under `col` stands in `line` when the line is one
    /// of the note's link reference definitions. The line is looked at
    /// first and the note parsed only for a pointer on what reads as an
    /// address, since the pointer asks on every move.
    fn definition_address_at(&self, line: usize, col: usize) -> Option<Range<usize>> {
        let text = self.buf.line_text(line);
        let part = definition_address(text).filter(|part| part.contains(&col))?;
        let start = *self.buf.line_starts().get(line)?;
        defines_a_reference(self.buf.text(), start..start + text.len()).then_some(part)
    }

    /// Whether the link at `line`:`col` is a reference link, written in
    /// full or collapsed, whose label has a definition.
    fn reference_at(&self, line: usize, col: usize) -> bool {
        let text = self.buf.line_text(line);
        self.highlights.get(line).is_some_and(|spans| {
            spans.iter().any(|s| {
                s.kind == HighlightKind::Link
                    && s.range.contains(&col)
                    && text
                        .get(s.range.clone())
                        .and_then(reference_label)
                        .is_some_and(|label| self.definition_of(label).is_some())
            })
        })
    }

    /// The destination `label`'s link reference definition gives, from the
    /// note as it stands. Parsed when asked: only a click or the pointer on
    /// a reference link asks.
    fn definition_of(&self, label: &str) -> Option<String> {
        let text = self.buf.text();
        let doc = scoria_markdown::parse(text);
        doc.link_definitions
            .get(&scoria_markdown::normalize_label(label))
            .map(|d| d.destination.to_string())
    }

    /// "Edit link" and "Edit tag" of the context menu: selects what one
    /// would retype in the link or tag the menu was raised on. Nothing is
    /// written, in this note or another (`edit-link-tag.mjs`, 2026-12-24).
    pub fn select_clicked_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_table_field(Some(window), cx, None);
        window.focus(&self.focus_handle, cx);
        let at = self.buf.cursor_at(self.buf.clamp_offset(self.menu_at));
        let line = self.buf.line_text(at.line);
        let part = self.highlights.get(at.line).and_then(|spans| {
            let hit = spans.iter().filter(|s| s.range.contains(&at.col));
            hit.filter_map(|s| {
                let part = edited_part(s.kind, line.get(s.range.clone())?)?;
                Some(s.range.start + part.start..s.range.start + part.end)
            })
            .next()
        });
        let own = || self.definition_address_at(at.line, at.col);
        let Some(part) = part.or_else(own) else {
            return;
        };
        let start = self.buf.line_starts()[at.line];
        self.buf.collapse_cursors();
        self.buf.goal = None;
        self.buf.marked = None;
        self.buf.anchor = start + part.start;
        self.buf.head = start + part.end;
        self.buf.forget_planted();
        self.reveal_cursor(window);
        cx.notify();
    }

    /// Flips the task marker whose `[` is the byte at `col` on `line`:
    /// `[ ]` becomes `[x]` and anything else becomes `[ ]`, as one undo
    /// step that leaves the selection where it was (the three bytes are
    /// replaced by three, so no offset moves).
    ///
    /// Both rendered views toggle through here — Live Preview from its own
    /// click, the reading view by way of the workspace — so a checkbox
    /// writes the same bytes whichever one was clicked. Returns false, and
    /// writes nothing, when those bytes are not a marker: a reading view
    /// built before the note changed can name a position that has moved.
    pub fn toggle_task_at(
        &mut self,
        line: usize,
        col: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(&start) = self.buf.line_starts().get(line) else {
            return false;
        };
        let checked = match self.buf.line_text(line).as_bytes().get(col..col + 3) {
            Some([b'[', status, b']']) => *status != b' ',
            _ => return false,
        };
        let with = if checked { "[ ]" } else { "[x]" };
        let (head, anchor) = (self.buf.head, self.buf.anchor);
        if self.buf.edit_many(
            vec![(start + col..start + col + 3, with.to_string())],
            head,
            Some(anchor),
        ) {
            self.after_edit(window, cx);
        }
        true
    }

    /// Live Preview clicks on rendered constructs: a checkbox toggles, a
    /// link opens (Ctrl+click opens a link in Source mode too). Returns
    /// true when the click was consumed.
    fn click_rendered(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.click_count != 1 || event.modifiers.shift {
            return false;
        }
        let Some(hit) = self.display_hit(window, event.position) else {
            return false;
        };
        // The left margin, the blank space past the end of a row, and the
        // area above and below the document are on no construct: the click
        // places the caret and nothing more. Only what was drawn under the
        // pointer can be worked.
        let Some(d) = hit.glyph else {
            return false;
        };
        let (line, shaped) = (hit.line, &hit.shaped);
        if self.live_preview {
            if let Some((src, HighlightKind::Task)) = shaped.display.sub_at(d) {
                self.toggle_task_at(line, src.start, Some(window), cx);
                return true;
            }
        }
        // Mod+click: Cmd on macOS, where Ctrl+click is a right click.
        let mod_held = crate::keys::mod_held(&event.modifiers);
        if self.live_preview || mod_held {
            let col = shaped.to_source(d);
            if let Some(target) = self.link_at(line, col, !mod_held) {
                cx.emit(if mod_held {
                    EditorEvent::OpenLinkInNewTab(target)
                } else {
                    EditorEvent::OpenLink(target)
                });
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------- properties

    /// The properties block of the note as it stands, or `None` when it has
    /// none.
    fn properties(&self) -> Option<props::Properties> {
        scoria_cache::note_properties(self.buf.text())
    }

    /// Whether `types.json` names the key whose menu is open.
    fn property_menu_assigned(&self) -> bool {
        self.property_menu
            .as_ref()
            .is_some_and(|key| self.property_types.types.contains_key(key))
    }

    /// The menu's Copy: the property as it is written, key and value, with
    /// a newline (`due: 2026-12-07\n`, a list with its item lines). Says
    /// whether there was such a property.
    fn copy_property(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(text) = self
            .properties()
            .and_then(|block| properties::copied_text(self.buf.text(), &block, key))
        else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.copied_property = Some(text);
        true
    }

    /// The display rows of the block, with each key's assigned type.
    fn property_rows(&self) -> Vec<properties::Row> {
        let Some(block) = self.properties() else {
            return Vec::new();
        };
        let mut next_id = crate::properties::PROPERTY_ID_BASE;
        properties::rows(
            &block.entries,
            |key| {
                let vault = self.vault_types();
                properties::drawn_type(key, &block.entries, &self.property_types, vault.as_ref())
            },
            &mut next_id,
        )
    }

    fn property_type_of(&self, key: &str) -> props::PropertyType {
        match self.properties() {
            Some(block) => props::type_of(key, &block.entries, &self.property_types),
            None => props::PropertyType::Text,
        }
    }

    /// Plans `changes` against the block and applies them as one undo step,
    /// so a field commit is one `Ctrl+Z` away however many lines it moved.
    fn apply_property_changes(
        &mut self,
        changes: &[props::Change],
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let had_block = self.properties().is_some();
        let Some(ranges) = properties::buffer_edits(self.buf.text(), changes) else {
            return;
        };
        if !had_block {
            // No block yet: a new property creates one above the body, at
            // offset zero, since the BOM travels outside the buffer.
            if let Some((range, text)) = ranges.into_iter().next() {
                self.edit(range, &text, EditKind::Other, window, cx);
            }
            return;
        }
        // Keep the cursor where it was, clamped: the block above it may have
        // grown or shrunk, and the caret lives in a field, not the document.
        let head = self.buf.head.min(self.buf.len());
        let after = Cursors {
            sels: vec![Sel::at(head)],
            primary: 0,
        };
        self.buf.apply_edits(ranges, after, EditKind::Other);
        self.after_edit(window, cx);
    }

    /// `markdown:add-metadata-property`: opens an unnamed row at the end of
    /// the block. Obsidian writes nothing to the file until the row is named
    /// (confirmed with a probe: running the command left the note untouched).
    pub fn add_property_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.property_action(PropertyAction::AddRow, window, cx);
    }

    /// `markdown:add-alias`, as Obsidian 1.15.0 runs it (the 2026-11-09
    /// probe, `SCEN=al`): a note with no `aliases` key gets one at once —
    /// the whole block `---\naliases:\n---\n` over a note with none, or
    /// `aliases:` after the last key — and a note that has the key, as `[]`,
    /// a list or a scalar, is left as it is. With `open_field` the caret
    /// then goes into the empty input after the row's pills, where Enter
    /// appends what was typed through [`Editor::enter_property_field`] and
    /// stays there for the next one; that is the same field and the same
    /// writer a click past the last pill uses, and its bytes are the probe's
    /// (`aliases:\n  - foo\n  - NewAlias` from `aliases: foo`). Without
    /// `open_field` only the key is written, which is what Obsidian leaves
    /// behind when the field is left with Escape.
    ///
    /// Returns whether the note changed.
    pub fn add_alias(
        &mut self,
        open_field: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.commit_property_field(Some(window), cx);
        self.property_menu = None;
        self.property_surface = PropertySurface::Note;
        let change = properties::alias_key(&self.property_rows());
        let wrote = change.is_some();
        if let Some(change) = change {
            self.apply_property_changes(&[change], Some(window), cx);
        }
        if open_field {
            // The field has to be on screen to be typed into.
            self.properties_folded = false;
            self.property_field = properties::alias_field(&self.property_rows());
        }
        cx.notify();
        wrote
    }

    // ------------------------------------------- the File properties pane

    /// The host the File properties pane draws this note's properties
    /// with: the field, pill and type menu when they are the pane's, and
    /// every click routed to [`Editor::pane_property_action`]. The pane shows
    /// the rows whatever `propertiesInDocument` says, and no "Properties"
    /// heading (its element is in Obsidian's markup but not drawn: the
    /// 2026-11-15 probe read it `display: none` under every file).
    pub(crate) fn pane_properties_host(editor: &Entity<Editor>, cx: &App) -> PropertiesHost {
        let e = editor.read(cx);
        let own = e.property_surface == PropertySurface::Pane;
        PropertiesHost {
            field: e.property_field.clone().filter(|_| own),
            suggest: e.property_list(PropertySurface::Pane),
            selected_pill: e.selected_pill.filter(|_| own),
            mode: PropertiesInDocument::Visible,
            vault_types: e.vault_types(),
            menu: e.property_menu.clone().filter(|_| own),
            menu_types: e.property_menu_types,
            menu_assigned: e.property_menu_assigned(),
            heading: false,
            edits_rows: true,
            on_action: Rc::new({
                let editor = editor.clone();
                move |action, window, cx| {
                    editor.update(cx, |e, cx| e.pane_property_action(action, window, cx));
                }
            }),
        }
    }

    /// A click in the File properties pane.
    pub fn pane_property_action(
        &mut self,
        action: PropertyAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.surface_property_action(PropertySurface::Pane, action, window, cx);
    }

    /// A click in the File properties pane or the reading view's block: the
    /// same action Live Preview's block raises, through the same handler, so
    /// every surface writes the same bytes. A field open on another surface,
    /// or a table cell open in the note, is written first, as a click
    /// elsewhere would write it.
    pub fn surface_property_action(
        &mut self,
        surface: PropertySurface,
        action: PropertyAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.property_surface != surface {
            self.commit_property_field(Some(window), cx);
            self.property_menu = None;
        }
        if self.table_field.is_some() {
            self.commit_table_field(Some(window), cx, None);
        }
        self.blur_title(cx);
        self.property_surface = surface;
        self.property_action(action, window, cx);
    }

    /// Whether `surface` has a field or a type menu open, which is when the
    /// keys it forwards ([`pane_field_keys`]) act.
    pub fn surface_field_open(&self, surface: PropertySurface) -> bool {
        self.property_surface == surface
            && (self.property_field.is_some() || self.property_menu.is_some())
    }

    /// Whether the pane has a field or a type menu open.
    pub fn pane_field_open(&self) -> bool {
        self.surface_field_open(PropertySurface::Pane)
    }

    /// Which surface the properties field and menu belong to.
    pub fn property_surface(&self) -> PropertySurface {
        self.property_surface
    }

    /// The field `surface` has open, for the state dump.
    pub fn surface_field(&self, surface: PropertySurface) -> Option<&Field> {
        self.property_field
            .as_ref()
            .filter(|_| self.property_surface == surface)
    }

    /// The field the pane has open, for the state dump.
    pub fn pane_field(&self) -> Option<&Field> {
        self.surface_field(PropertySurface::Pane)
    }

    /// The key whose type menu the pane has open.
    pub fn pane_menu(&self) -> Option<&str> {
        self.property_menu
            .as_deref()
            .filter(|_| self.property_surface == PropertySurface::Pane)
    }

    /// `surface` lost the keyboard: its field is written, as a field in the
    /// note is when the caret leaves it, and its menu closes.
    pub fn leave_surface_field(
        &mut self,
        surface: PropertySurface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.property_surface != surface {
            return;
        }
        self.commit_property_field(Some(window), cx);
        self.property_menu = None;
        self.property_surface = PropertySurface::Note;
        cx.notify();
    }

    /// The pane lost the keyboard.
    pub fn leave_pane_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_surface_field(PropertySurface::Pane, window, cx);
    }

    /// Escape in the pane or the reading view's block: the type menu
    /// closes, else the open field is abandoned, as Escape abandons it in
    /// the note's own block. `false` when there was neither, which is the
    /// second Escape Obsidian answers by handing the keyboard back to the
    /// note from the pane (and by doing nothing in reading view).
    pub fn escape_surface_field(
        &mut self,
        surface: PropertySurface,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.property_surface != surface {
            return false;
        }
        if self.property_menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.close_property_suggest(cx) {
            return true;
        }
        self.cancel_property_field(cx)
    }

    /// Escape in the pane.
    pub fn escape_pane_field(&mut self, cx: &mut Context<Self>) -> bool {
        self.escape_surface_field(PropertySurface::Pane, cx)
    }

    /// `markdown:add-alias` with the field on `surface`, which is not the
    /// note's own block: the File properties pane where the note draws no
    /// properties table (Source mode, or `propertiesInDocument` other than
    /// the table: the `file-properties.mjs` probe, `s07`, and the
    /// 2026-11-22 run in reading view), or the reading view's own block
    /// where reading view draws one (`add-alias-reading.mjs`, `s01`). The
    /// key is written exactly as in Live Preview. Returns whether the note
    /// changed.
    pub fn add_alias_on(
        &mut self,
        surface: PropertySurface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.table_field.is_some() {
            self.commit_table_field(Some(window), cx, None);
        }
        self.blur_title(cx);
        let wrote = self.add_alias(true, window, cx);
        self.property_surface = surface;
        wrote
    }

    /// `markdown:add-alias` in the File properties pane.
    pub fn add_alias_in_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.add_alias_on(PropertySurface::Pane, window, cx)
    }

    // ------------------------------------------- the reading view's block

    /// The host the reading view draws its properties block with, which
    /// makes the block the editable widget Obsidian's reading view has
    /// ([[Specification#Observed properties-in-reading-view behavior, Obsidian 1.14.4]]):
    /// a key or value opens a field, the type icon opens its menu, a pill
    /// opens or drops its item, and "Add property" ends the block. The
    /// field, the menu and the pill a Backspace selected are drawn here when
    /// they are the reading view's, and every click goes to
    /// [`Editor::surface_property_action`] with [`PropertySurface::Reading`],
    /// so the reading view writes what Live Preview writes, through the
    /// same planner.
    ///
    /// `None` -- the block drawn read-only -- unless this editor holds the
    /// note the reading view shows (`shown`): an edit is only ever written
    /// through the buffer of the note it was made on.
    pub(crate) fn reading_properties_host(
        editor: &Entity<Editor>,
        shown: Option<&str>,
        cx: &App,
    ) -> Option<PropertiesHost> {
        let e = editor.read(cx);
        if !reading_edits_note(shown, e.name.as_ref()) {
            return None;
        }
        let own = e.property_surface == PropertySurface::Reading;
        Some(PropertiesHost {
            field: e.property_field.clone().filter(|_| own),
            suggest: e.property_list(PropertySurface::Reading),
            selected_pill: e.selected_pill.filter(|_| own),
            // The reading view draws the table under "source" too; under
            // "hidden" its own setting draws nothing.
            mode: PropertiesInDocument::Visible,
            vault_types: e.vault_types(),
            menu: e.property_menu.clone().filter(|_| own),
            menu_types: e.property_menu_types,
            menu_assigned: e.property_menu_assigned(),
            heading: true,
            edits_rows: true,
            on_action: Rc::new({
                let editor = editor.clone();
                move |action, window, cx| {
                    editor.update(cx, |e, cx| {
                        e.surface_property_action(PropertySurface::Reading, action, window, cx)
                    });
                }
            }),
        })
    }

    /// `markdown:clear-metadata-properties`: removes every property, and with
    /// it the fences, as Obsidian does (`---\na: 1\n---\nbody\n` leaves
    /// `body\n`).
    pub fn clear_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.property_field = None;
        self.selected_pill = None;
        let Some(block) = self.properties() else {
            return;
        };
        let changes = properties::clear_all(&block.entries);
        if !changes.is_empty() {
            self.apply_property_changes(&changes, Some(window), cx);
        }
    }

    /// `editor:toggle-fold-properties`.
    pub fn toggle_properties_fold(&mut self, cx: &mut Context<Self>) {
        self.properties_folded = !self.properties_folded;
        cx.notify();
    }

    /// Drops item `index` of the list property `key`, as one undo step.
    ///
    /// Both rendered views remove a pill through here — Live Preview from
    /// its own remove control, the reading view by way of the workspace —
    /// so the pill writes the same bytes whichever one was clicked. Returns
    /// false, and writes nothing, when the row has no such item: a reading
    /// view built before the note changed can name a pill that is gone.
    pub fn remove_property_item(
        &mut self,
        key: &str,
        index: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        // A pill removed in reading view while the block has a field
        // open: the click left the field, which writes what was
        // typed, as a click anywhere else does. The new item goes last, so
        // `index` still names the pill that was clicked.
        let mut window = window;
        if self.property_surface == PropertySurface::Reading {
            self.commit_property_field(window.as_deref_mut(), cx);
            self.property_surface = PropertySurface::Note;
        }
        self.property_field = None;
        let change = self
            .property_rows()
            .into_iter()
            .find(|r| r.key == key)
            .and_then(|row| properties::remove_item(&row, index));
        let Some(change) = change else {
            return false;
        };
        self.apply_property_changes(&[change], window, cx);
        true
    }

    /// What the reader did to a property row.
    fn property_action(
        &mut self,
        action: PropertyAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A click is not a Backspace: whatever pill one selected, it loses
        // the selection.
        self.selected_pill = None;
        match action {
            PropertyAction::PickSuggestion { index } => {
                if self.take_property_suggestion(Some(index)) {
                    self.write_entered_property_field(window, cx);
                }
            }
            PropertyAction::PointSuggestion { index } => {
                self.point_property_suggestion(index, cx);
            }
            PropertyAction::ScrollSuggestions { dy } => {
                self.scroll_property_suggestion(dy, cx);
            }
            PropertyAction::Edit { target, part } => {
                self.property_menu = None;
                self.commit_property_field(Some(window), cx);
                // A value opens through `value_field`, which lands in the
                // empty input after the pills when the row holds a list:
                // opening a list whole would commit it back through the
                // joined-string round trip and split an item at its comma.
                let row = match (&target, part) {
                    (Target::Existing(key), Part::Value) => {
                        self.property_rows().into_iter().find(|r| &r.key == key)
                    }
                    _ => None,
                };
                self.property_field = Some(match row {
                    Some(row) => properties::value_field(&row),
                    None => {
                        let text = match (&target, part) {
                            (Target::Existing(key), Part::Key) => key.clone(),
                            _ => String::new(),
                        };
                        Field::new(target, part, text)
                    }
                });
                cx.notify();
            }
            PropertyAction::EditItem { key, index } => {
                self.property_menu = None;
                self.commit_property_field(Some(window), cx);
                // The commit above may have rewritten the block, so the row
                // the field is built from is read after it, not before.
                if let Some(row) = self.property_rows().into_iter().find(|r| r.key == key) {
                    self.property_field = Some(row.item_field(index.min(row.items.len())));
                }
                cx.notify();
            }
            PropertyAction::RemoveItem { key, index } => {
                self.remove_property_item(&key, index, Some(window), cx);
            }
            PropertyAction::Toggle { key } => {
                let on = self
                    .property_rows()
                    .into_iter()
                    .find(|r| r.key == key)
                    .map(|r| matches!(r.value, properties::Display::Checkbox(true)))
                    .unwrap_or(false);
                self.apply_property_changes(
                    &[props::Change::Set {
                        key,
                        value: props::Value::Checkbox(!on),
                    }],
                    Some(window),
                    cx,
                );
            }
            PropertyAction::Remove { key } => {
                self.property_field = None;
                self.property_menu = None;
                self.apply_property_changes(&[props::Change::Remove { key }], Some(window), cx);
            }
            PropertyAction::Retype { key, ty } => {
                self.property_menu = None;
                if let Some(row) = self.property_rows().into_iter().find(|r| r.key == key) {
                    let change = properties::retype(&row, ty);
                    self.apply_property_changes(&[change], Some(window), cx);
                }
                // The assignment belongs in the vault's `types.json`, which
                // the workspace owns; it writes the file and hands the new
                // table back through `set_property_types`.
                self.property_types
                    .types
                    .insert(key.clone(), ty.as_str().to_string());
                cx.emit(EditorEvent::PropertyTypeAssigned { key, ty });
                cx.notify();
            }
            PropertyAction::AddRow => {
                self.commit_property_field(Some(window), cx);
                self.property_field = Some(Field::new(Target::New, Part::Key, ""));
                cx.notify();
            }
            PropertyAction::OpenTypeMenu { key } => {
                // A second click on the same icon closes the menu.
                self.property_menu = if self.property_menu.as_deref() == Some(key.as_str()) {
                    None
                } else {
                    Some(key)
                };
                self.property_menu_types = false;
                cx.notify();
            }
            PropertyAction::OpenTypeSubmenu => {
                self.property_menu_types = !self.property_menu_types;
                cx.notify();
            }
            // "Automatic" takes the key out of `types.json` and leaves the
            // note alone; the row goes back to the type its value gives.
            PropertyAction::Automatic { key } => {
                self.property_menu = None;
                self.property_types.types.shift_remove(&key);
                cx.emit(EditorEvent::PropertyTypeCleared { key });
                cx.notify();
            }
            PropertyAction::Copy { key } => {
                self.property_menu = None;
                self.copy_property(&key, cx);
                cx.notify();
            }
            PropertyAction::Cut { key } => {
                self.property_menu = None;
                if self.copy_property(&key, cx) {
                    self.property_field = None;
                    self.apply_property_changes(&[props::Change::Remove { key }], Some(window), cx);
                }
                cx.notify();
            }
            PropertyAction::Paste => {
                self.property_menu = None;
                let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
                if let Some(change) =
                    properties::paste_change(self.copied_property.as_deref(), clipboard.as_deref())
                {
                    self.apply_property_changes(&[change], Some(window), cx);
                }
                cx.notify();
            }
        }
    }

    /// Writes the open field into the document and closes it. Returns whether
    /// a field was open.
    /// The field the keys go to while one is open: a property row's, or a
    /// table cell's.
    ///
    /// Taking the field drops a selected pill: the selection is a step in
    /// the two-press Backspace gesture and survives nothing else, so typing
    /// or moving the caret puts focus back in the input. The gates that only
    /// ask whether a field is open go through [`Editor::field_kind`] instead,
    /// to leave the selection alone.
    fn active_field(&mut self) -> Option<&mut Field> {
        self.selected_pill = None;
        match self.property_field.as_mut() {
            Some(f) => Some(f),
            None => self.table_field.as_mut().map(|c| &mut c.field),
        }
    }

    /// The open field as the input method sees it, in the order the keys
    /// find one; `None` when what is typed goes to the document.
    fn composing(&self) -> Option<&dyn Composing> {
        if let Some(edit) = self.title_edit.as_ref() {
            return Some(edit);
        }
        if let Some(field) = self.property_field.as_ref() {
            return Some(field);
        }
        Some(&self.table_field.as_ref()?.field)
    }

    /// [`Editor::composing`] to write to, which drops a selected pill as
    /// any typing does.
    fn composing_mut(&mut self) -> Option<&mut dyn Composing> {
        self.selected_pill = None;
        if let Some(edit) = self.title_edit.as_mut() {
            return Some(edit);
        }
        if let Some(field) = self.property_field.as_mut() {
            return Some(field);
        }
        Some(&mut self.table_field.as_mut()?.field)
    }

    /// Whether text with no field open is the document's. The File
    /// properties pane and the reading view register this editor's input
    /// handler for their fields, and also with only a type menu open: the
    /// document then has no keyboard, and takes nothing.
    fn document_takes_text(&self, window: &Window) -> bool {
        self.property_surface == PropertySurface::Note || self.focus_handle.is_focused(window)
    }

    /// Runs `f` on the open inline title and says whether there was one.
    /// Any edit drops the composition the input method was holding.
    fn title_apply(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut crate::title_field::TitleField),
    ) -> bool {
        match self.title_edit.as_mut() {
            Some(edit) => {
                f(&mut edit.field);
                edit.marked = None;
                cx.notify();
                true
            }
            None => false,
        }
    }

    /// The inline title opened with its text selected, which is where Arrow
    /// Up from the first line leaves it (probe of 2026-11-08), and where a
    /// new note opens (the workspace's `new_note`: Obsidian focuses the new
    /// note's inline title, [[Specification#Which tab a new note opens
    /// in]]). Says whether there was a title to open: none with
    /// `showInlineTitle` off, and none over a fixed title.
    pub fn enter_title_from_above(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(edit) = selected_title_field(
            self.fixed_title.as_deref(),
            self.show_inline_title,
            self.name.as_ref(),
        ) else {
            return false;
        };
        self.open_title(edit, window, cx);
        true
    }

    /// The inline title opened with the caret at its start and nothing
    /// selected, which is where closing the quick switcher leaves a title
    /// that had the keyboard when it opened (Obsidian 1.15.1, `s30`
    /// `blur-by-switcher`). Says whether there was a title to open.
    pub fn enter_title_at_start(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mut edit) = selected_title_field(
            self.fixed_title.as_deref(),
            self.show_inline_title,
            self.name.as_ref(),
        ) else {
            return false;
        };
        edit.field.move_to(0, false);
        self.open_title(edit, window, cx);
        true
    }

    /// The open inline title, for the tooltip the workspace draws under it:
    /// the text typed and the box the title was last painted in.
    pub fn title_typed(&self) -> Option<(&str, Option<Bounds<Pixels>>)> {
        let edit = self.title_edit.as_ref()?;
        Some((edit.field.text(), self.title_hit.get()))
    }

    /// Opens the inline title over `edit`, and listens for the keyboard
    /// leaving the editor while it is open.
    fn open_title(
        &mut self,
        edit: inline_field::Editing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.title_edit = Some(edit);
        let focus = self.focus_handle.clone();
        self.title_blur =
            Some(cx.on_focus_out(&focus, window, |this, _, _, cx| this.blur_title(cx)));
        cx.notify();
    }

    /// Closes the inline title without asking for anything and puts the
    /// caret at the start of the first line: Escape, and what the workspace
    /// calls once the name Enter gave is one the file can take.
    pub fn close_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.title_edit = None;
        self.title_blur = None;
        self.move_to(0, false, window, cx);
    }

    /// The name the open title asks for as it is left, if it asks.
    fn title_rename(&self, entered: bool) -> Option<TitleRename> {
        let typed = self.title_edit.as_ref()?.field.text();
        TitleRename::new(&self.name, self.inline_title()?, typed, entered)
    }

    /// Enter in the inline title: a changed name goes to the workspace, which
    /// closes the field when the file can take it and says why when it
    /// cannot; an unchanged one goes back to the document.
    fn commit_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.title_rename(true) {
            Some(rename) => cx.emit(EditorEvent::RenameTo(rename)),
            None => self.close_title(window, cx),
        }
    }

    /// The inline title lost the keyboard, or the note went from under it:
    /// a changed name is taken as Enter takes it, and the field closes
    /// whatever it held (Obsidian 1.15.1, every way of leaving it probed).
    fn blur_title(&mut self, cx: &mut Context<Self>) {
        let rename = self.title_rename(false);
        self.title_blur = None;
        if self.title_edit.take().is_none() {
            return;
        }
        if let Some(rename) = rename {
            cx.emit(EditorEvent::RenameTo(rename));
        }
        cx.notify();
    }

    /// A press on the inline title: the caret goes where the pointer landed,
    /// a double click takes the word, and a press past the text puts the
    /// caret at its end. The text is shaped here because the title is
    /// painted as a plain line until it is entered.
    fn click_title(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bounds) = self.title_hit.get() else {
            return;
        };
        if self.fixed_title.is_some() {
            return;
        }
        let Some(title) = self.inline_title().map(str::to_string) else {
            return;
        };
        let was_open = self.title_edit.is_some();
        let mut edit = self
            .title_edit
            .take()
            .unwrap_or_else(|| inline_field::Editing::new(title.clone()));
        let text = edit.field.text().to_string();
        // An open title was painted as a field, so its own layout measures the
        // press; a resting one is shaped here.
        let measured = if was_open {
            self.title_layout
                .borrow()
                .as_ref()
                .and_then(|layout| layout.offset_for(event.position, &text))
        } else {
            None
        };
        let at = measured.unwrap_or_else(|| {
            self.shaped_title_offset(window, &text, event.position.x - bounds.origin.x)
        });
        edit.field
            .click(at, event.click_count, event.modifiers.shift);
        self.open_title(edit, window, cx);
    }

    /// The byte offset in `text` nearest `x` (from the title's left edge) when
    /// it is drawn at the title's size and weight.
    fn shaped_title_offset(&self, window: &mut Window, text: &str, x: Pixels) -> usize {
        let Some(style) = self.layout.text_style.as_ref() else {
            return text.len();
        };
        let (scale, weight, _) = crate::theme::heading_style(1);
        let mut run = style.to_run(text.len());
        run.font.weight = FontWeight(weight);
        let line = window.text_system().shape_line(
            SharedString::from(text.to_string()),
            self.layout.font_size * scale,
            &[run],
            None,
        );
        scoria_text::floor_grapheme_boundary(text, line.closest_index_for_x(x))
    }

    /// Opens the cell the caret is in when it has been left in a table's
    /// lines with no field open, so the keys always have somewhere visible
    /// to go (Obsidian's caret is simply in the cell). `first` takes the
    /// row's first cell, which is where an arrow key entering the table
    /// puts it; otherwise it is the cell the caret is in.
    fn ensure_cell_at_caret(&mut self, first: bool, cx: &mut Context<Self>) {
        if !self.live_preview
            || self.table_field.is_some()
            || self.property_field.is_some()
            || self.title_edit.is_some()
            || !self.buf.extra.is_empty()
            || self.buf.anchor != self.buf.head
        {
            return;
        }
        let head = self.buf.head;
        let line = self.buf.cursor_at(head).line;
        let in_table_widget = self
            .widgets
            .iter()
            .any(|(l, w)| l.contains(&line) && matches!(w.block, RBlock::Table { .. }));
        if !in_table_widget {
            return;
        }
        let Some(at) = table::table_at(self.buf.text(), head) else {
            return;
        };
        let col = if first { 0 } else { at.col };
        if let Some(cell) = at.cells.get(at.row).and_then(|r| r.get(col)).cloned() {
            // An arrow key that enters the table pads it as a click does.
            // A command, an undo and Escape leave the caret in a cell
            // whose table is not written again for it.
            match first {
                true => self.open_cell(cell, cx),
                false => self.open_cell_with(cell, false, cx),
            }
        }
    }

    /// A click on a table cell: commit whatever field was open, then take
    /// this cell's text into a new one.
    fn table_action(&mut self, action: TableAction, cx: &mut Context<Self>) {
        let (span, cell) = match action {
            TableAction::Edit { span, cell } => (span, cell),
            // A press on a handle selects its line. The open cell is written
            // first so the bytes the move works on are current.
            TableAction::Select { table, axis, index } => {
                self.commit_property_field(None, cx);
                self.commit_table_field(None, cx, None);
                self.table_select = Some(TableSelect { table, axis, index });
                self.table_drag = None;
                cx.notify();
                return;
            }
            TableAction::DragOver {
                table,
                axis,
                from,
                index,
                after,
            } => {
                let view = TableDragView {
                    table,
                    axis,
                    from,
                    target: Some((index, after)),
                };
                if self.table_drag != Some(view) {
                    self.table_drag = Some(view);
                    cx.notify();
                }
                return;
            }
            TableAction::Append { table, axis } => {
                self.append_table_line(table, axis, cx);
                return;
            }
            // A press on a cell's link is a click away from any open field,
            // which is written, and opens no cell, in a callout's table
            // too ([`Editor::widget_link_pressed`]).
            TableAction::LinkPress => {
                self.table_select = None;
                self.commit_property_field(None, cx);
                self.commit_table_field(None, cx, None);
                cx.notify();
                return;
            }
            TableAction::LinkInNewTab(target) => {
                self.table_select = None;
                self.commit_property_field(None, cx);
                self.commit_table_field(None, cx, None);
                cx.emit(EditorEvent::OpenLinkInNewTab(target));
                cx.notify();
                return;
            }
            TableAction::Menu { cell, position } => {
                self.table_menu = Some((position, cell));
                return;
            }
        };
        // A click on a cell ends a handle's selection.
        self.table_select = None;
        // With no window any reveal waits for the frame, when the caret is
        // in the clicked cell: the view stays where the pointer is.
        self.commit_property_field(None, cx);
        // Another cell of the open cell's table is found by its row and
        // column: the last key can have moved every cell of it since the
        // widget was drawn.
        let same = self
            .open_cell_place()
            .filter(|p| cell.is_some_and(|(first, ..)| p.is_table_of(first)));
        // The click arrives in the coordinates the widget was built from,
        // which the commit may shift.
        let mut span = self
            .commit_table_field(None, cx, Some(span.clone()))
            .unwrap_or(span);
        if let (Some(place), Some((_, row, col))) = (same, cell) {
            let now = table::table_at(self.buf.text(), place.header.start)
                .and_then(|at| at.cells.get(row)?.get(col).cloned());
            span = now.unwrap_or(span);
        }
        self.open_cell(span, cx);
    }

    /// Drops the row or column `from` of the table starting at `table` into
    /// the gap `slot` (counted before the move), which is what letting go of
    /// a handle does. The table is rewritten as the move commands rewrite it,
    /// the moved line stays selected, and the cursor opens its first cell.
    fn move_table_line(
        &mut self,
        table: usize,
        axis: TableAxis,
        from: usize,
        slot: usize,
        cx: &mut Context<Self>,
    ) {
        self.commit_table_field(None, cx, None);
        let Some(at) = table::table_at(self.buf.text(), table) else {
            return;
        };
        let columns = axis == TableAxis::Col;
        let Some(edit) = table::move_line(&at, columns, from, slot) else {
            return;
        };
        let start = at.span.start;
        // Revealed in the next frame, once the cell below is open: the edit
        // leaves the caret at the table's end.
        self.edit(at.span.clone(), &edit.text, EditKind::Other, None, cx);
        let dest = table::move_destination(from, slot);
        self.table_select = Some(TableSelect {
            table,
            axis,
            index: dest,
        });
        if let Some(after) = table::table_at(self.buf.text(), start + edit.cursor) {
            let (row, col) = if columns { (0, dest) } else { (dest, 0) };
            if let Some(cell) = after.cells.get(row).and_then(|r| r.get(col)).cloned() {
                self.open_cell(cell, cx);
            }
        }
    }

    /// A click on a table's "+" bar: the open cell is written, an empty row
    /// is appended under the table (`Row`) or an empty column to its right
    /// (`Col`), the table is re-padded, and the new line's first cell opens
    /// — the new row's first cell, or the new column's header cell, where
    /// Obsidian 1.15.0 puts the cursor (probe of 2026-11-08). The bar is not
    /// a handle, so a line a handle had selected is let go.
    fn append_table_line(&mut self, table: usize, axis: TableAxis, cx: &mut Context<Self>) {
        self.commit_property_field(None, cx);
        self.commit_table_field(None, cx, None);
        self.table_select = None;
        self.table_drag = None;
        let Some(at) = table::table_at(self.buf.text(), table) else {
            cx.notify();
            return;
        };
        let columns = axis == TableAxis::Col;
        let Some(edit) = table::append_line(&at, columns) else {
            cx.notify();
            return;
        };
        let start = at.span.start;
        // Revealed in the next frame, once the cell below is open: the edit
        // leaves the caret at the table's end.
        self.edit(at.span.clone(), &edit.text, EditKind::Other, None, cx);
        if let Some(after) = table::table_at(self.buf.text(), start + edit.cursor) {
            let (row, col) = if columns {
                (0, after.table.columns().saturating_sub(1))
            } else {
                (after.table.rows.len().saturating_sub(1), 0)
            };
            if let Some(cell) = after.cells.get(row).and_then(|r| r.get(col)).cloned() {
                self.open_cell(cell, cx);
            }
        }
    }

    /// Takes the cell's text into a field for typing.
    ///
    /// A ragged table is re-padded first, as one undo step: Obsidian 1.15.0
    /// rewrites the table on the first click into a cell, with nothing
    /// typed, so a table is not left ragged once a caret has been in it
    /// (the `inline-title-and-table-entry` probe of 2026-11-08). The cell
    /// then opens on its padded bytes.
    fn open_cell(&mut self, span: Range<usize>, cx: &mut Context<Self>) {
        self.open_cell_with(span, true, cx)
    }

    /// [`Editor::open_cell`], with `pad` unset leaving a table that is not
    /// padded to its cells as it is ([`TypedCell::open_as_written`]): the
    /// columns Delete row left wide stay wide under the caret, and an
    /// undo is not followed by a step of the editor's own.
    fn open_cell_with(&mut self, span: Range<usize>, pad: bool, cx: &mut Context<Self>) {
        // The widget a click came from can be older than the text: the cell
        // the offset is in now is the one that opens.
        let mut typed = None;
        if !pad {
            typed = TypedCell::open_as_written(&self.buf, span.start);
        } else if let Some((cell, ragged)) = TypedCell::open(&mut self.buf, span.start) {
            if ragged {
                // Nothing is revealed: a clicked cell stays under the
                // pointer, and a key that opens one reveals it itself.
                self.table_rewritten(cx);
            }
            typed = Some(cell);
        }
        let span = match &typed {
            Some(cell) => cell.text_start()..cell.text_start() + cell.text().len(),
            None => span,
        };
        let Some(was) = self.buf.text().get(span.clone()).map(str::to_string) else {
            return;
        };
        // The document's caret goes with the cell, as Obsidian's does: it is
        // in the cell's source, so leaving the cell by any other means finds
        // it where the cell was. The field opens with its caret at the end.
        self.buf.collapse_cursors();
        self.buf.head = span.end;
        self.buf.anchor = span.end;
        self.buf.marked = None;
        self.table_field = Some(CellEdit {
            span,
            field: Field::new(Target::New, Part::Value, was.clone()),
            was,
            typed,
        });
        cx.notify();
    }

    /// Writes what the open cell holds after a key: the table is rendered
    /// again around it, header and delimiter row included, as Obsidian
    /// 1.15.1 does on every key
    /// ([[Specification#Typing into an empty table cell, 2026-12-24]]). The
    /// document's caret goes with the field's. Every change to the field
    /// and every move of its caret ends here.
    ///
    /// A cell in a callout's table is written when it is left.
    fn sync_table_field(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(CellEdit {
            field,
            typed: Some(typed),
            ..
        }) = self.table_field.as_mut()
        else {
            return;
        };
        match typed.write(&mut self.buf, &field.text, field.cursor) {
            CellWrite::Caret => {}
            CellWrite::Table => {
                self.table_rewritten(cx);
                // Typing into a cell the view was scrolled away from.
                if self.scrolled_away {
                    self.pending_reveal = true;
                }
            }
            CellWrite::Lost => {
                self.table_field = None;
                self.ensure_cell_at_caret(false, cx);
            }
        }
    }

    /// What [`Editor::after_edit`] does for the bytes of a table rewritten
    /// under its widget, but for revealing the caret, which is the caller's
    /// to ask for.
    fn table_rewritten(&mut self, cx: &mut Context<Self>) {
        self.request_parse(cx);
        self.refresh_matches(cx);
        self.close_suggest(cx);
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    /// Closes the open cell. What was typed is in the document already, but
    /// for spaces at its ends, which are padding once the cell is left, and
    /// for a cell in a callout's table, which is written here: its own bytes
    /// only. Returns `keep` shifted past the edit, so the cell a click asked
    /// for is still the right bytes afterwards.
    fn commit_table_field(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
        keep: Option<Range<usize>>,
    ) -> Option<Range<usize>> {
        let cell = self.table_field.as_mut()?;
        cx.notify();
        let shifted = |keep: Option<Range<usize>>, end: usize, grew: isize| {
            keep.map(|k| {
                if k.start >= end {
                    (k.start as isize + grew) as usize..(k.end as isize + grew) as usize
                } else {
                    k
                }
            })
        };
        if let Some(typed) = cell.typed.as_ref() {
            let (end, len) = (typed.end(), self.buf.text().len());
            let blank = |c: char| c == ' ' || c == '\t';
            let text = cell.field.text.trim_matches(blank);
            if text.len() != cell.field.text.len() {
                let lead = cell.field.text.len() - cell.field.text.trim_start_matches(blank).len();
                let cursor = cell.field.cursor.saturating_sub(lead).min(text.len());
                cell.field.text = text.to_string();
                cell.field.cursor = cursor;
                cell.field.marked = None;
                self.sync_table_field(cx);
            }
            // Where the view goes is for what ends the cell: a click leaves
            // it where it is, a key reveals the caret it moves.
            self.table_field = None;
            return shifted(keep, end, self.buf.text().len() as isize - len as isize);
        }
        let CellEdit {
            span, was, field, ..
        } = self.table_field.take()?;
        let text = table::cell_text(&field.text);
        if self.buf.text().get(span.clone()) != Some(was.as_str()) || text == was {
            return keep;
        }
        let (range, text) = match span.is_empty() {
            true => table::fill_empty_cell(self.buf.text(), span.start, &text),
            false => (span, text),
        };
        let grew = text.len() as isize - range.len() as isize;
        let end = range.end;
        self.edit(range, &text, EditKind::Other, window, cx);
        shifted(keep, end, grew)
    }

    /// Which cell of which table is open; `None` with none open, and in a
    /// callout's table.
    fn open_cell_place(&self) -> Option<NoteCell> {
        self.table_field.as_ref()?.place()
    }

    /// Whether the open cell is the last cell of the last row of its table,
    /// which is where Arrow Right leaves the table.
    fn cell_is_last_of_table(&self) -> bool {
        let typed = self.table_field.as_ref().and_then(|c| c.typed.as_ref());
        typed.is_some_and(TypedCell::is_last)
    }

    /// Enter on the last row, or Tab past the last cell: appends an empty
    /// row, and opens the cell of it in the same column (`first` false) or
    /// the first (`first` true), as Obsidian 1.15.0 does. `place` is the
    /// cell it was in, taken before stepping out of it: the step has
    /// already committed and closed the field by the time this runs.
    /// Nothing happens when the table cannot be found again.
    fn append_table_row(&mut self, place: Option<NoteCell>, first: bool, cx: &mut Context<Self>) {
        let Some(place) = place else {
            return;
        };
        let Some(mut at) = table::table_at(self.buf.text(), place.header.start) else {
            return;
        };
        at.row = at.table.rows.len() - 1;
        at.col = place.col.min(at.table.columns() - 1);
        let Some(edit) = table::apply(&at, TableCommand::RowAfter) else {
            return;
        };
        let start = at.span.start;
        // Revealed in the next frame, once the cell below is open: the edit
        // leaves the caret at the table's end.
        self.edit(at.span.clone(), &edit.text, EditKind::Other, None, cx);
        let Some(after) = table::table_at(self.buf.text(), start + edit.cursor) else {
            return;
        };
        let want = if first { 0 } else { place.col };
        if let Some(cell) = after.cells.last().and_then(|row| row.get(want)).cloned() {
            self.open_cell(cell, cx);
        }
    }

    /// Arrow Down from the last row, or Arrow Right at the end of its last
    /// cell: the cell is committed and the caret goes to column 0 of the
    /// line after the table — the way out Obsidian 1.15.0 has, since Enter
    /// only appends rows. A table that ends the note without a newline gets
    /// one, so there is a line to go to.
    fn leave_table(
        &mut self,
        place: Option<NoteCell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_table_field(Some(window), cx, None);
        let Some(at) = place.and_then(|p| table::table_at(self.buf.text(), p.header.start)) else {
            return;
        };
        let end = at.span.end;
        let len = self.buf.text().len();
        if end >= len {
            self.edit(len..len, "\n", EditKind::Other, Some(window), cx);
            self.move_to(len + 1, false, window, cx);
        } else {
            // The table's span excludes its newline; the next line starts after it.
            self.move_to(end + 1, false, window, cx);
        }
    }

    /// Arrow Up from the header row: the caret goes to the end of the line
    /// before the table, when there is one.
    fn leave_table_above(
        &mut self,
        place: Option<NoteCell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_table_field(Some(window), cx, None);
        if let Some(start) = place.map(|p| p.header.start).filter(|start| *start > 0) {
            self.move_to(start - 1, false, window, cx);
        }
    }

    /// Opens the next cell in reading order (`dx`) or the cell below
    /// (`dy`), committing the one that is open. `false` when there is no
    /// such cell, so Tab out of the last one falls through to the editor.
    fn step_table_cell(
        &mut self,
        dx: isize,
        dy: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.open_cell_place();
        self.commit_table_field(Some(window), cx, None);
        let Some(NoteCell { header, row, col }) = place else {
            return false;
        };
        let Some(at) = table::table_at(self.buf.text(), header.start) else {
            return false;
        };
        if at.cells.get(row).is_none_or(|cells| cells.len() <= col) {
            return false;
        }
        let next = if dy != 0 {
            row.checked_add_signed(dy)
                .and_then(|row| at.cells.get(row))
                .and_then(|cells| cells.get(col))
                .cloned()
        } else if dx > 0 {
            // Past the last cell of a row, Tab goes on to the next row.
            match at.cells.get(row).map(|c| c.len()) {
                Some(len) if col + 1 < len => at.cells[row].get(col + 1).cloned(),
                _ => at.cells.get(row + 1).and_then(|c| c.first()).cloned(),
            }
        } else {
            match col.checked_sub(1) {
                Some(c) => at.cells[row].get(c).cloned(),
                None => row
                    .checked_sub(1)
                    .and_then(|r| at.cells.get(r))
                    .and_then(|c| c.last())
                    .cloned(),
            }
        };
        let Some(next) = next else {
            return false;
        };
        self.open_cell(next, cx);
        self.reveal_cursor(window);
        self.table_field.is_some()
    }

    /// Enter in a properties field. It commits, and in the trailing input of
    /// a list value Obsidian keeps that input focused so the next item can be
    /// typed straight away — "Enter in the trailing input adds an item", with
    /// the caret still there afterwards. The bytes are the commit's alone: a
    /// freshly opened input writes nothing until it is typed into.
    fn enter_property_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // With the field's suggestion list up, Enter takes its selected row
        // in place of what was typed, and then does what Enter does.
        self.take_property_suggestion(None);
        self.write_entered_property_field(window, cx);
    }

    /// Enter in a properties field once the field holds what is to be
    /// written: what was typed, or the suggestion taken in its place.
    fn write_entered_property_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Enter on a row's name writes the key and goes on to its value, as
        // Tab does: Obsidian's key input moves focus into the row's value
        // field, for a row being added
        // ([[Specification#Observed properties behavior, Obsidian 1.14.4]])
        // and for a rename (Parity gate day 3).
        if let Some(field) = self.property_field.clone() {
            if properties::names_a_row(&field) {
                self.commit_property_field(Some(window), cx);
                self.open_value_of_named_key(&field);
                cx.notify();
                return;
            }
        }
        let again = match self.property_field.as_ref() {
            Some(field) => match (field.key(), field.list.as_ref()) {
                (Some(key), Some(list)) if list.index >= list.items.len() => Some(key.to_string()),
                _ => None,
            },
            None => None,
        };
        self.commit_property_field(Some(window), cx);
        // The row is read after the commit: its list has just grown by the
        // item that was typed, and the new input appends after it.
        if let Some(row) =
            again.and_then(|key| self.property_rows().into_iter().find(|row| row.key == key))
        {
            self.property_field = Some(row.append_field());
        }
        cx.notify();
    }

    /// After a key field is committed: opens the value of the property it
    /// named. The key the commit left behind is what was typed, for both a
    /// rename and a newly named row; an empty one named nothing.
    fn open_value_of_named_key(&mut self, key_field: &Field) {
        let key = key_field.text.trim().to_string();
        if key.is_empty() {
            return;
        }
        // Through `value_field`, as a click on the value opens it: a list
        // lands in the empty input after its pills.
        if let Some(row) = self.property_rows().into_iter().find(|r| r.key == key) {
            self.property_field = Some(properties::value_field(&row));
        }
    }

    /// Backspace in a properties field: Obsidian's two-press pill gesture in
    /// the trailing input of a list value, and a character delete anywhere
    /// else. The first press moves focus to the last pill and writes
    /// nothing, the second removes it through the same change the pill's own
    /// remove control makes, and repeating walks backwards a pill at a time;
    /// with the list empty the input has focus again and the press does
    /// nothing (see [`properties::PillStep`]).
    fn backspace_property_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected_pill;
        let Some(field) = self.property_field.as_mut() else {
            return;
        };
        let key = field.key().map(str::to_string);
        let step = field.backspace(selected);
        self.selected_pill = match step {
            PillStep::Select(ix) => Some(ix),
            _ => None,
        };
        if let (PillStep::Remove(index), Some(key)) = (step, key) {
            let change = self
                .property_rows()
                .into_iter()
                .find(|row| row.key == key)
                .and_then(|row| properties::remove_item(&row, index));
            if let Some(change) = change {
                self.apply_property_changes(&[change], Some(window), cx);
            }
            // The field carries the list as it was before the removal, so it
            // is rebuilt from the row as it now stands: committing the stale
            // snapshot would write the removed item back.
            self.property_field = self
                .property_rows()
                .into_iter()
                .find(|row| row.key == key)
                .map(|row| row.append_field());
        }
        cx.notify();
    }

    /// Writes what the open fields hold into the text, as the keyboard
    /// leaving them does, and closes them: a properties field on whichever
    /// surface has it, with its menu, and a table cell. For whatever is
    /// about to take the text as the note -- the app or the vault going,
    /// the mode changing -- since what is typed into a properties field is
    /// in no text until it is written. Says whether a field was open.
    ///
    /// The inline title is not one of them: leaving it renames the file,
    /// which is the workspace's to do and not something a quit does
    /// ([[Specification#Observed leaving an open field, Obsidian 1.15.1]]).
    ///
    /// A field the input method was composing in is written with the
    /// composition as it stands, once: what the input method sends for it
    /// afterwards has no field to go to and is dropped
    /// ([`inline_field::LeftComposition`]).
    pub fn commit_open_fields(&mut self, cx: &mut Context<Self>) -> bool {
        if self.property_field.is_none() && self.table_field.is_none() {
            return false;
        }
        let composed = self
            .property_field
            .as_ref()
            .or(self.table_field.as_ref().map(|c| &c.field))
            .and_then(|f| f.text.get(f.marked.clone()?))
            .map(str::to_string);
        if self.commit_property_field(None, cx) {
            self.property_menu = None;
            self.property_surface = PropertySurface::Note;
        }
        self.commit_table_field(None, cx, None);
        self.left_composition.leave(composed);
        true
    }

    /// Closes the open fields and writes none of them: "Reload app without
    /// saving" drops what is typed in them with the other unsaved edits.
    pub fn drop_open_fields(&mut self, cx: &mut Context<Self>) {
        if self.cancel_property_field(cx) {
            self.property_menu = None;
            self.property_surface = PropertySurface::Note;
        }
        if self.table_field.take().is_some() {
            cx.notify();
        }
    }

    fn commit_property_field(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.selected_pill = None;
        let Some(field) = self.property_field.take() else {
            return false;
        };
        // A name another row has is written over nothing: see
        // `properties::takes_a_rows_name`.
        if properties::takes_a_rows_name(&field, &self.property_rows()) {
            cx.notify();
            return true;
        }
        let ty = match field.key() {
            Some(key) => self.written_type(key),
            None => props::PropertyType::Text,
        };
        if let Some(change) = properties::commit(&field, ty) {
            self.apply_property_changes(&[change], window, cx);
        }
        cx.notify();
        true
    }

    /// Drops the open field without writing it.
    fn cancel_property_field(&mut self, cx: &mut Context<Self>) -> bool {
        self.selected_pill = None;
        let had = self.property_field.take().is_some();
        if had {
            cx.notify();
        }
        had
    }

    /// A click on a Live Preview widget: an embed and a table keep it
    /// (their links and cells take their own clicks), and a math block
    /// opens for editing at the clicked row. Returns true when the click
    /// was consumed.
    /// Whether `position` is on a table's handle strip: the 14 px above its
    /// header or left of its first column, which the table widget paints
    /// outside its own bounds. The handle takes the press, so the editor
    /// must not also put the caret where it landed.
    fn on_table_handle(&self, position: Point<Pixels>) -> bool {
        if !self.live_preview {
            return false;
        }
        let strip = px(14.);
        self.layout.widgets.iter().any(|w| {
            let b = w.bounds;
            let above = position.x >= b.origin.x
                && position.x < b.origin.x + b.size.width
                && position.y >= b.origin.y - strip
                && position.y < b.origin.y;
            let left = position.y >= b.origin.y
                && position.y < b.origin.y + b.size.height
                && position.x >= b.origin.x - strip
                && position.x < b.origin.x;
            (above || left)
                && self.widgets.iter().any(|(l, widget)| {
                    *l == w.lines && matches!(widget.block, RBlock::Table { .. })
                })
        })
    }

    fn click_widget(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(w) = self
            .layout
            .widgets
            .iter()
            .find(|w| w.bounds.contains(&position))
            .cloned()
        else {
            return false;
        };
        // A press on a link in the block is the link's: the caret stays
        // out of a callout, which stays drawn for the release to land on.
        if w.embed || self.widget_link.as_ref().is_some_and(|p| p.at == position) {
            return true;
        }
        let lh = self.layout.line_height;
        let rows = w.lines.len().max(1);
        let row_h = (w.bounds.size.height / rows as f32).max(lh);
        let row = ((position.y - w.bounds.origin.y) / row_h).floor().max(0.) as usize;
        let line = (w.lines.start + row)
            .min(w.lines.end - 1)
            .min(self.line_count() - 1);
        self.buf.collapse_cursors();
        self.buf.head = self.buf.line_starts()[line];
        self.buf.anchor = self.buf.head;
        // A callout pressed beside its links is selected whole, from its
        // first `>` to the end of its last line, which shows its source
        // (Obsidian 1.15.1, `table-callout-leftovers.mjs` `l01`: the
        // title's words and icon, the body's words, an embed, a table).
        let callout = self.widgets.iter().find_map(|(l, widget)| {
            (*l == w.lines && matches!(widget.block, RBlock::Callout { .. }))
                .then(|| widget.span.clone())
        });
        if let Some(span) = callout.filter(|s| s.end <= self.buf.len()) {
            let len = self.buf.text()[span.clone()]
                .trim_end_matches(['\n', '\r'])
                .len();
            self.buf.anchor = span.start;
            self.buf.head = span.start + len;
        }
        self.buf.goal = None;
        self.buf.marked = None;
        cx.notify();
        true
    }

    /// A left or a middle press has landed on a link in a block Live
    /// Preview renders (a table's cell, a callout, an embed), and nothing
    /// has acted on the press yet. It is a click away from any open
    /// field, which is written. The left press is then the link's: no
    /// cell opens and no caret goes into a callout, and the link is
    /// followed when the button is let go on it. A middle press opens the
    /// link in a new tab, and does nothing on a tag (Obsidian 1.15.1,
    /// `table-callout-leftovers.mjs` `l01`, `l02`).
    fn widget_link_pressed(
        &mut self,
        target: LinkTarget,
        button: MouseButton,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let before = (self.buf.len(), self.buf.undo_depth());
        self.table_select = None;
        self.commit_property_field(None, cx);
        self.commit_table_field(None, cx, None);
        let moved = before != (self.buf.len(), self.buf.undo_depth());
        cx.notify();
        if button == MouseButton::Left {
            self.widget_link = Some(WidgetLinkPress {
                at,
                target,
                moved,
                followed: false,
            });
            return;
        }
        self.widget_link = None;
        if !matches!(target, LinkTarget::Tag(_)) {
            cx.emit(EditorEvent::OpenLinkInNewTab(target));
        }
    }

    /// The left button let go at `at`: the link pressed in a rendered
    /// block is followed from here where its own text no longer can
    /// ([`WidgetLinkPress`]).
    fn widget_link_released(&mut self, at: Point<Pixels>, new_tab: bool, cx: &mut Context<Self>) {
        let Some(press) = self.widget_link.as_mut() else {
            return;
        };
        if !press.release(at) {
            return;
        }
        let target = press.target.clone();
        cx.emit(if new_tab {
            EditorEvent::OpenLinkInNewTab(target)
        } else {
            EditorEvent::OpenLink(target)
        });
    }

    /// The table cell the right press at `position` landed in, as the
    /// table's menu wants it; `None` for a press anywhere else.
    fn take_table_spot(&mut self, position: Point<Pixels>) -> Option<crate::file_menu::TableSpot> {
        let (at, (first, row, col)) = self.table_menu.take()?;
        if at != position {
            return None;
        }
        let mut cell = table::table_at(self.buf.text(), first)?;
        if row >= cell.table.rows.len() || col >= cell.table.columns() {
            return None;
        }
        (cell.row, cell.col) = (row, col);
        let open = self
            .open_cell_place()
            .is_some_and(|p| p.is_table_of(first) && (p.row, p.col) == (row, col));
        Some(crate::file_menu::TableSpot {
            table: first,
            row,
            col,
            row_up: table::applies(&cell, TableCommand::RowUp),
            row_down: table::applies(&cell, TableCommand::RowDown),
            col_left: table::applies(&cell, TableCommand::ColLeft),
            col_right: table::applies(&cell, TableCommand::ColRight),
            open,
        })
    }

    /// A row of a table cell's menu: `cmd` run on the cell the menu was
    /// opened on, as one undo step that puts the caret back where it was.
    /// An open field is written first, and afterwards the cell the caret
    /// is left in is open, but for an alignment, which opens none (Obsidian 1.15.1,
    /// `table-menu.mjs` `t03`, `t04`). `false` when the table is no longer
    /// where the menu found it.
    pub fn table_menu_command(
        &mut self,
        spot: &crate::file_menu::TableSpot,
        cmd: TableCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Writing an open field can move the table: a property's value of
        // the note's own block above it, or a cell of a callout's table,
        // is in the note only now. The table is followed to where it went,
        // or the row would run on whatever stands where it was.
        let block = self.properties().map(|p| p.block);
        let before = self.buf.len();
        let in_note =
            self.property_field.is_some() && self.property_surface == PropertySurface::Note;
        self.commit_property_field(Some(window), cx);
        let mut first = spot.table;
        if in_note {
            first = properties::offset_after_commit(first, block, before, self.buf.len());
        }
        if let Some(moved) = self.commit_table_field(Some(window), cx, Some(first..first)) {
            first = moved.start;
        }
        self.table_select = None;
        let cell = table::table_at(self.buf.text(), first)
            .and_then(|at| at.cells.get(spot.row)?.get(spot.col).cloned());
        let Some(cell) = cell else {
            return false;
        };
        if !self.buf.table_command_at(cell.start, cmd) {
            cx.notify();
            return false;
        }
        self.after_edit(Some(window), cx);
        let aligns = matches!(
            cmd,
            TableCommand::AlignLeft | TableCommand::AlignCenter | TableCommand::AlignRight
        );
        if !aligns {
            self.ensure_cell_at_caret(false, cx);
        }
        true
    }

    /// A right click in the text: it places the caret and raises the
    /// editor's context menu, which is the workspace's to draw.
    ///
    /// Observed (`s01-editor-menu-live`, `s01-editor-menu-source`): the
    /// click places the caret, in both editing modes, unless it lands
    /// inside the selection — then the selection stays. The rows are built
    /// from the selection as it stood when the click arrived, so that text
    /// goes with the event even where the caret has just taken it away.
    fn right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .footer_hit
            .get()
            .is_some_and(|b| b.contains(&event.position))
        {
            return;
        }
        window.focus(&self.focus_handle, cx);
        // In a table's cell the menu is the table's, and the caret stays.
        if let Some(spot) = self.take_table_spot(event.position) {
            let position = event.position;
            cx.emit(EditorEvent::TableMenu { position, spot });
            cx.notify();
            return;
        }
        let Some(at) = self.offset_at_point(window, event.position) else {
            return;
        };
        let before = self.buf.selection();
        let mut selection = self.buf.clipboard_text(std::slice::from_ref(&before));
        let mut keep = crate::file_menu::right_click_caret(&self.buf.selection(), at).is_none();
        // A misspelled word under the pointer is selected, the caret at its
        // end, and the menu leads with its corrections (Chromium's way).
        let spelling = self.misspelling_at(at, cx);
        if let Some(hit) = &spelling {
            self.buf.collapse_cursors();
            self.buf.goal = None;
            self.buf.marked = None;
            self.buf.anchor = hit.range.start;
            self.buf.head = hit.range.end;
            selection = hit.word.clone();
            keep = true;
        } else if !keep {
            self.buf.collapse_cursors();
            self.buf.goal = None;
            self.buf.marked = None;
            self.buf.head = at;
            self.buf.anchor = at;
        }
        // Not `rendered_only`: the caret has just landed in whatever was
        // clicked, which is exactly what reveals a link's source in Live
        // Preview, and the click was on the link either way.
        let cursor = self.buf.cursor_at(at);
        self.menu_at = at;
        let link = self.link_at(cursor.line, cursor.col, false);
        let reference = self.reference_at(cursor.line, cursor.col);
        let checks = self.menu_checks();
        cx.emit(EditorEvent::ContextMenu {
            position: event.position,
            selection,
            selected: keep,
            link,
            reference,
            spelling,
            checks,
            before,
        });
        cx.notify();
    }

    /// `editor:context-menu` ("Show context menu under cursor"): the menu a
    /// right click raises, raised at the caret instead of the pointer. The
    /// caret is inside its own selection, so a selection is kept and is
    /// both the Search row's text and what Cut and Copy act on; the link
    /// under the caret decides the rows as a click's does. Drawn at the
    /// caret, by [`caret_menu_point`], from the last frame's layout; with no
    /// frame laid out yet there is nowhere to draw it and nothing opens.
    pub fn context_menu_at_caret(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(shaped) = self.layout.cursor_line.clone() else {
            return false;
        };
        let cursor = self.cursor();
        let (row, x) = shaped.row_and_x(cursor.col);
        let rh = shaped.row_height;
        let top = self.layout.cursor_top + shaped.text_top(row);
        let (left, top) = caret_menu_point(
            f32::from(self.layout.content_x + x),
            f32::from(top),
            f32::from(top + rh),
        );
        let position = point(px(left), px(top));
        let selection = self.buf.clipboard_text(&[self.buf.selection()]);
        self.menu_at = self.buf.head;
        let link = self.link_at(cursor.line, cursor.col, false);
        let reference = self.reference_at(cursor.line, cursor.col);
        let selected = !selection.is_empty();
        let checks = self.menu_checks();
        cx.emit(EditorEvent::ContextMenu {
            position,
            selection,
            selected,
            link,
            reference,
            spelling: None,
            checks,
            before: self.buf.selection(),
        });
        true
    }

    /// The misspelled word at byte `at`, from the last check, with the
    /// speller's corrections; `None` when the spellchecker is off or the
    /// word has changed since.
    fn misspelling_at(&self, at: usize, cx: &App) -> Option<crate::spellcheck::SpellHit> {
        let speller = crate::spellcheck::active(cx)?;
        let range = self.spelling.at(at)?;
        let word = self.buf.text().get(range.clone())?.to_string();
        if speller.check(&word) {
            return None;
        }
        let suggestions = speller.suggest(&word);
        Some(crate::spellcheck::SpellHit {
            range,
            word,
            suggestions,
        })
    }

    /// A correction picked from the menu: the word replaced, the caret
    /// after it, one undo step. Nothing happens when the text there is no
    /// longer the word the menu was opened on.
    pub fn replace_misspelling(
        &mut self,
        hit: &crate::spellcheck::SpellHit,
        with: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buf.text().get(hit.range.clone()) != Some(hit.word.as_str()) {
            return;
        }
        let end = hit.range.start + with.len();
        self.edit_many(
            vec![(hit.range.clone(), with.to_string())],
            end,
            None,
            window,
            cx,
        );
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A press on the footer is its own rows' and buttons'.
        if self
            .footer_hit
            .get()
            .is_some_and(|b| b.contains(&event.position))
        {
            return;
        }
        window.focus(&self.focus_handle, cx);
        // Only the press a rendered link has just reported is the link's.
        if self
            .widget_link
            .as_ref()
            .is_some_and(|p| p.at != event.position)
        {
            self.widget_link = None;
        }
        // A click shows the caret even where it lands it back in place.
        self.caret_blink.restart();
        cx.notify();
        if self.scrollbar_mouse_down(event.position, window, cx) {
            return;
        }
        // The inline title is a field in its resting state.
        if let Some(bounds) = self.title_hit.get() {
            if bounds.contains(&event.position) && event.button == MouseButton::Left {
                self.commit_table_field(Some(window), cx, None);
                self.click_title(event, window, cx);
                return;
            }
        }
        // A press on a table's row or column handle is the handle's alone.
        if self.on_table_handle(event.position) {
            return;
        }
        // A press anywhere else is a blur of an open title.
        self.blur_title(cx);
        // ...and a selected table row or column.
        if self.table_select.take().is_some() {
            cx.notify();
        }
        if self.click_widget(event.position, cx) {
            return;
        }
        if self.click_rendered(event, window, cx) {
            return;
        }
        let Some(mut at) = self.offset_at_point(window, event.position) else {
            return;
        };
        // A click that is not on a cell ends the open one. Its commit may
        // change the cell's length, so the click's offset moves with it.
        if self.table_field.is_some() {
            if let Some(moved) = self.commit_table_field(None, cx, Some(at..at)) {
                at = moved.start;
            }
        }
        // A click into the text leaves an open properties field of the
        // note's own block, which writes what was typed, as a click away
        // does in the reading view and the pane, and as Obsidian's does
        // (`aut` typed and a click on the body left `aut:`,
        // `property-suggestions.mjs`, `clickAwayTyped`). The field and its
        // list stayed open over a caret in the text until this was here.
        // The block is above the click, so the offset moves by what the
        // commit added.
        if self.property_field.is_some() && self.property_surface == PropertySurface::Note {
            let block = self.properties().map(|p| p.block);
            let before = self.buf.len();
            self.commit_property_field(Some(window), cx);
            at = properties::offset_after_commit(at, block, before, self.buf.len());
        }
        self.buf.goal = None;
        self.buf.marked = None;
        if event.modifiers.alt && event.click_count == 1 {
            // Alt+click adds a cursor (or removes the one it lands on).
            let mut cursors = self.buf.cursors();
            if let Some(ix) = cursors
                .sels
                .iter()
                .position(|s| s.is_empty() && s.head == at)
            {
                if cursors.sels.len() > 1 {
                    cursors.sels.remove(ix);
                    cursors.primary = cursors.primary.min(cursors.sels.len() - 1);
                }
            } else {
                cursors.sels.push(Sel::at(at));
                cursors.primary = cursors.sels.len() - 1;
            }
            self.buf.set_cursors(cursors);
            cx.notify();
            return;
        }
        if !event.modifiers.shift {
            self.buf.collapse_cursors();
        }
        match event.click_count {
            2 => {
                let word = self.buf.word_at(at);
                self.buf.anchor = word.start;
                self.buf.head = word.end;
            }
            n if n >= 3 => {
                let line = self.buf.cursor_at(at).line;
                self.buf.anchor = self.buf.line_starts()[line];
                self.buf.head = self
                    .buf
                    .line_starts()
                    .get(line + 1)
                    .copied()
                    .unwrap_or(self.buf.len());
            }
            _ => {
                self.buf.head = at;
                if !event.modifiers.shift {
                    self.buf.anchor = at;
                }
                self.dragging = true;
            }
        }
        cx.notify();
    }

    fn mouse_drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.thumb_drag.is_some() {
            self.scrollbar_drag(position, window, cx);
            return;
        }
        if !self.dragging {
            return;
        }
        let bounds = self.layout.bounds;
        let lh = self.layout.line_height;
        if position.y < bounds.origin.y {
            self.scroll_by(-lh, window, cx);
        } else if position.y > bounds.bottom_left().y {
            self.scroll_by(lh, window, cx);
        }
        let clamped = point(
            position.x.max(bounds.origin.x).min(bounds.bottom_right().x),
            position
                .y
                .max(bounds.origin.y)
                .min(bounds.bottom_right().y - px(1.)),
        );
        if let Some(at) = self.offset_at_point(window, clamped) {
            self.buf.head = at;
            cx.notify();
        }
    }

    // ----- utf-16 helpers for the input handler (cursor line only) -----------

    fn utf16_to_byte(line: &str, utf16: usize) -> usize {
        let mut units = 0;
        for (i, c) in line.char_indices() {
            if units >= utf16 {
                return i;
            }
            units += c.len_utf16();
        }
        line.len()
    }

    fn byte_to_utf16(line: &str, byte: usize) -> usize {
        line[..byte.min(line.len())]
            .chars()
            .map(char::len_utf16)
            .sum()
    }

    /// A line-relative UTF-16 range on the cursor's line, as an absolute byte range.
    fn line_relative(&self, range_utf16: Range<usize>) -> Range<usize> {
        let c = self.buf.cursor_at(self.buf.head);
        let line_start = self.buf.line_starts()[c.line];
        let line = self.buf.line_text(c.line);
        line_start + Self::utf16_to_byte(line, range_utf16.start)
            ..line_start + Self::utf16_to_byte(line, range_utf16.end)
    }
}

/// Where the caret of a selection with this `head` is drawn, if it has
/// one. `block` is where Vim's block cursor stands, when it shows one, and
/// that is the primary selection's caret (`primary` is its head). Vim's
/// visual block mode (`in_block`) has a selection on every other line of
/// the block too, and those show no cursor: codemirror-vim draws the fat
/// cursor on the moving corner alone (`measureCursor` gives none to a range
/// that is not the primary one while `visualBlock` is set). Drawn at their
/// heads they stood on the character after the block.
fn caret_of(head: usize, primary: usize, block: Option<usize>, in_block: bool) -> Option<usize> {
    match block {
        Some(at) if head == primary => Some(at),
        Some(_) if in_block => None,
        _ => Some(head),
    }
}

/// Whether a widget is a ```mermaid fence drawn as its diagram.
fn is_mermaid_block(block: &RBlock) -> bool {
    matches!(block, RBlock::Code { language, .. } if scoria_mermaid::is_mermaid(language.as_deref()))
}

/// Whether a widget is a fence a plugin's code-block processor renders:
/// what it made of the block, or the block's source under its failure.
fn is_processed_block(block: &RBlock) -> bool {
    matches!(block, RBlock::Processed(_) | RBlock::ProcessorError { .. })
}

/// The display of the bytes before a nested embed on its line -- `- `,
/// `1. `, `- [ ] `, `> `, `  ` -- or `None` for a widget that starts its
/// line. Built from the line's own highlight spans with no cursor on it,
/// so the marker reads exactly as it would on a line of text.
fn nested_prefix(line: &str, len: usize, spans: &[HighlightSpan]) -> Option<DisplayLine> {
    if len == 0 || len > line.len() || !line.is_char_boundary(len) {
        return None;
    }
    let spans: Vec<HighlightSpan> = spans
        .iter()
        .filter(|s| s.range.end <= len)
        .cloned()
        .collect();
    let mut display = preview::display_line_with(&line[..len], &spans, &[], &|_, _| None);
    // The marker has no text to strike: a done task's strikethrough would
    // land on the space after its box and read as a stray `-`.
    display.decor.task_done = false;
    Some(display)
}

/// The Live Preview display of one part of a line, with no cursor on it,
/// and the spans it was built from: the line's own, cut to the part. What
/// stands before an embed that shares its line with words and what stands
/// after it are each shown this way, so a heading's words keep the
/// heading's size and a list item's its bullet. `None` for a part that is
/// not on the line.
fn line_part(
    line: &str,
    part: Range<usize>,
    spans: &[HighlightSpan],
) -> Option<(DisplayLine, Vec<HighlightSpan>)> {
    if part.start > part.end
        || part.end > line.len()
        || !line.is_char_boundary(part.start)
        || !line.is_char_boundary(part.end)
    {
        return None;
    }
    let spans: Vec<HighlightSpan> = spans
        .iter()
        .filter_map(|s| {
            let start = s.range.start.max(part.start);
            let end = s.range.end.min(part.end);
            // A span that only touches the part's edge is not in it; one
            // that is the part's own empty mark stays.
            (start < end || (s.range.is_empty() && part.contains(&s.range.start))).then(|| {
                HighlightSpan {
                    range: start - part.start..end - part.start,
                    kind: s.kind,
                }
            })
        })
        .collect();
    let mut display = preview::display_line_with(&line[part], &spans, &[], &|_, _| None);
    display.decor.task_done = false;
    Some((display, spans))
}

/// Pairs each widget with the lines its span covers in `text`.
fn widget_lines(text: &str, widgets: Vec<Widget>) -> Vec<(Range<usize>, Widget)> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line_of = |offset: usize| match starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i - 1,
    };
    widgets
        .into_iter()
        .map(|w| {
            let first = line_of(w.span.start);
            let last = line_of(w.span.end.saturating_sub(1).max(w.span.start));
            (first..last + 1, w)
        })
        .collect()
}

/// Obsidian's `span.code-block-flair`: the label at the top right of a
/// fence's opening line in Live Preview, which is also that block's copy
/// button -- clicked, it copies the body and raises the "Copied to your
/// clipboard" notice the reading view's own button never raises. Source
/// mode draws none at all, and an indented code block, having no fence
/// line to carry one, gets none either: a note of eight blocks whose only
/// indented one was the fifth showed seven flairs. Observed 2026-10-25,
/// `docs/scoria/Specification.md`.
#[derive(Debug, Clone, PartialEq)]
struct Flair {
    /// The line the opening fence is on.
    line: usize,
    /// The block's last line: its closing fence when it has one, else the
    /// last line of its body.
    last: usize,
    /// The fence's character, `` ` `` or `~`, and how many of it open the
    /// block: what a closing fence must repeat at least as many times.
    marker: u8,
    fence_len: usize,
    /// Whether the block ends in a closing fence. An unclosed block's last
    /// line is body text, whatever it holds.
    closed: bool,
    /// The byte column its container's content starts at on the fence's
    /// lines (a quote's `> `, a list item's indent), where the parser's
    /// "at most three spaces" indent limit is counted from.
    base: usize,
    /// Whether the block is inside a blockquote or a callout, at any depth.
    /// Obsidian leaves those fence lines on screen as plain quote text.
    quoted: bool,
    /// The language's display name, the info string verbatim when there is
    /// no name for it, empty when the fence carries no info string.
    label: SharedString,
    /// What a click writes: the body with `\n` endings and exactly one
    /// trailing newline removed -- the payload the reading view's own
    /// button carries, by the same rule.
    copy: String,
}

/// The word an info string's flair is about: its first token, the leading
/// run of ASCII letters, digits and `_ - + # /` once the leading whitespace
/// is off (a space or a tab, not a no-break or an ideographic space). A space, a dot, a comma, a brace or any other character ends it
/// (`rust,ignore` is `rust`, `vb.net` is `vb`, `js {1,3}` is `js`), and so
/// does a letter outside ASCII. Observed on Obsidian 1.15.1; see
/// [[Specification#The 2026-10-25 pass: a real mouse, and the clipboard read back]].
fn flair_word(info: &str) -> &str {
    let info = info.trim_start_matches([' ', '\t']);
    let end = info
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '#' | '/')))
        .unwrap_or(info.len());
    &info[..end]
}

/// The display name a flair shows for an info string: its first token (see
/// [`flair_word`]) looked up lowercased in [`FLAIR_NAMES`]; a token with no
/// name is shown as written, which is what an unregistered `scoria-made-up`
/// did, and so did `py`, `rs`, `kt` and `md`.
fn language_display_name(info: &str) -> SharedString {
    let word = flair_word(info);
    let key = word.to_ascii_lowercase();
    match FLAIR_NAMES.binary_search_by_key(&key.as_str(), |(word, _)| word) {
        Ok(ix) => FLAIR_NAMES[ix].1.into(),
        Err(_) => SharedString::from(word.to_string()),
    }
}

/// Every fence word Obsidian 1.15.1's Live Preview flair names, with the
/// name, sorted by word: read off notes with one fence per word, 206 that
/// covered the names and aliases `scoria-highlight` resolves and a list of
/// common fence words
/// ([[Specification#The 2026-10-25 pass: a real mouse, and the clipboard read back]],
/// `tools/obsidian-probe/results/2026-12-15-code-flair-names.json`), then
/// the 114 names and aliases of CodeMirror 5's mode table the first run did
/// not hold (`2026-12-18-cm5-words.json`). It is not Prism's table: `bash` is `Shell`, `ini` is `Properties files`, and
/// `py` has no name at all. A word the probe did not cover is shown
/// verbatim. Add a row only with the name a running Obsidian showed.
const FLAIR_NAMES: &[(&str, &str)] = &[
    ("apl", "APL"),
    ("asp", "ASP.NET"),
    ("aspx", "ASP.NET"),
    ("asterisk", "Asterisk"),
    ("bash", "Shell"),
    ("brainfuck", "Brainfuck"),
    ("c", "C"),
    ("c#", "C#"),
    ("c++", "C++"),
    ("clojure", "Clojure"),
    ("clojurescript", "ClojureScript"),
    ("cmake", "CMake"),
    ("cobol", "Cobol"),
    ("coffee", "CoffeeScript"),
    ("coffee-script", "CoffeeScript"),
    ("coffeescript", "CoffeeScript"),
    ("cpp", "C++"),
    ("cql", "CQL"),
    ("crystal", "Crystal"),
    ("cs", "C#"),
    ("csharp", "C#"),
    ("css", "CSS"),
    ("cypher", "Cypher"),
    ("cython", "Cython"),
    ("d", "D"),
    ("dart", "Dart"),
    ("django", "Django"),
    ("dockerfile", "Dockerfile"),
    ("dtd", "DTD"),
    ("dylan", "Dylan"),
    ("ebnf", "EBNF"),
    ("ecl", "ECL"),
    ("ecmascript", "JavaScript"),
    ("eiffel", "Eiffel"),
    ("elm", "Elm"),
    ("erlang", "Erlang"),
    ("esper", "Esper"),
    ("excel", "Spreadsheet"),
    ("f#", "F#"),
    ("factor", "Factor"),
    ("fcl", "FCL"),
    ("formula", "Spreadsheet"),
    ("forth", "Forth"),
    ("fortran", "Fortran"),
    ("fsharp", "F#"),
    ("gas", "Gas"),
    ("gherkin", "Gherkin"),
    ("go", "Go"),
    ("groovy", "Groovy"),
    ("haml", "HAML"),
    ("haskell", "Haskell"),
    ("haxe", "Haxe"),
    ("html", "HTML"),
    ("http", "HTTP"),
    ("hxml", "HXML"),
    ("idl", "IDL"),
    ("ini", "Properties files"),
    ("jade", "Pug"),
    ("java", "Java"),
    ("javascript", "JavaScript"),
    ("jinja2", "Jinja2"),
    ("jl", "Julia"),
    ("jruby", "Ruby"),
    ("js", "JavaScript"),
    ("json", "JSON"),
    ("json-ld", "JSON-LD"),
    ("json5", "JSON"),
    ("jsonld", "JSON-LD"),
    ("jsp", "Java Server Pages"),
    ("jsx", "JSX"),
    ("julia", "Julia"),
    ("kotlin", "Kotlin"),
    ("latex", "LaTeX"),
    ("less", "LESS"),
    ("lisp", "Common Lisp"),
    ("livescript", "LiveScript"),
    ("ls", "LiveScript"),
    ("lua", "Lua"),
    ("macruby", "Ruby"),
    ("markdown", "Markdown"),
    ("mathematica", "Mathematica"),
    ("mirc", "mIRC"),
    ("modelica", "Modelica"),
    ("mumps", "MUMPS"),
    ("mysql", "MySQL"),
    ("nginx", "Nginx"),
    ("node", "JavaScript"),
    ("nsis", "NSIS"),
    ("ntriples", "NTriples"),
    ("objc", "Objective-C"),
    ("objc++", "Objective-C++"),
    ("objective-c", "Objective-C"),
    ("objective-c++", "Objective-C++"),
    ("ocaml", "OCaml"),
    ("octave", "Octave"),
    ("oz", "Oz"),
    ("pascal", "Pascal"),
    ("perl", "Perl"),
    ("pgp", "PGP"),
    ("php", "PHP"),
    ("pig", "Pig"),
    ("plsql", "PLSQL"),
    ("postgresql", "PostgreSQL"),
    ("powershell", "PowerShell"),
    ("properties", "Properties files"),
    ("protobuf", "ProtoBuf"),
    ("pug", "Pug"),
    ("puppet", "Puppet"),
    ("python", "Python"),
    ("q", "Q"),
    ("r", "R"),
    ("rake", "Ruby"),
    ("rb", "Ruby"),
    ("rbx", "Ruby"),
    ("restructuredtext", "reStructuredText"),
    ("rscript", "R"),
    ("rss", "XML"),
    ("rst", "reStructuredText"),
    ("ruby", "Ruby"),
    ("rust", "Rust"),
    ("sas", "SAS"),
    ("sass", "Sass"),
    ("scala", "Scala"),
    ("scheme", "Scheme"),
    ("scss", "SCSS"),
    ("sh", "Shell"),
    ("shell", "Shell"),
    ("sieve", "Sieve"),
    ("slim", "Slim"),
    ("smalltalk", "Smalltalk"),
    ("smarty", "Smarty"),
    ("sml", "SML"),
    ("solr", "Solr"),
    ("soy", "Soy"),
    ("sparql", "SPARQL"),
    ("sparul", "SPARQL"),
    ("spreadsheet", "Spreadsheet"),
    ("sql", "SQL"),
    ("sqlite", "SQLite"),
    ("squirrel", "Squirrel"),
    ("stex", "sTeX"),
    ("stylus", "Stylus"),
    ("swift", "Swift"),
    ("systemverilog", "SystemVerilog"),
    ("tcl", "Tcl"),
    ("tex", "LaTeX"),
    ("textile", "Textile"),
    ("tiddlywiki", "TiddlyWiki"),
    ("toml", "TOML"),
    ("tornado", "Tornado"),
    ("ts", "TypeScript"),
    ("tsx", "TypeScript-JSX"),
    ("ttcn", "TTCN"),
    ("ttcn_cfg", "TTCN_CFG"),
    ("turtle", "Turtle"),
    ("twig", "Twig"),
    ("typescript", "TypeScript"),
    ("typescript-jsx", "TypeScript-JSX"),
    ("vbscript", "VBScript"),
    ("velocity", "Velocity"),
    ("verilog", "Verilog"),
    ("vhdl", "VHDL"),
    ("webassembly", "WebAssembly"),
    ("wsdl", "XML"),
    ("xhtml", "HTML"),
    ("xml", "XML"),
    ("xquery", "XQuery"),
    ("xsd", "XML"),
    ("yacas", "Yacas"),
    ("yaml", "YAML"),
    ("yml", "YAML"),
    ("z80", "Z80"),
    ("zsh", "Shell"),
];

/// Every fenced code block in `doc`, as the flair its opening line carries.
/// Nested blocks count: a fence inside a blockquote or a list item has an
/// opening line of its own.
fn code_flairs(text: &str, doc: &Document<'_>) -> Vec<Flair> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let mut out = Vec::new();
    collect_flairs(&doc.blocks, text, &starts, false, &mut out);
    // The label reads the info string as written. The parser's trims Unicode
    // whitespace and decodes escapes and entities (`c\\+\\+` is `c++` to it),
    // and Obsidian does neither: observed 2026-12-18. What stands before the
    // fence on its line is container markup, so the first fence character
    // starts it.
    for flair in &mut out {
        let from = starts[flair.line];
        let line = text[from..].split('\n').next().unwrap_or("");
        if let Some(open) = line.find(['`', '~']) {
            let marker = line.as_bytes()[open];
            let run = line[open..].bytes().take_while(|&b| b == marker).count();
            flair.label = language_display_name(&line[open + run..]);
        }
    }
    out.sort_by_key(|f| f.line);
    out
}

/// Where a fence of `marker` starts on `text`, one line without its
/// newline, and how long its run is: nothing but container markup and
/// whitespace before it, and no more than three columns of indent past
/// `base`, the way the parser reads a fence (`block.rs`). A tab counts four.
fn fence_run(text: &str, marker: u8, base: usize) -> Option<(usize, usize)> {
    let col = text.find(marker as char)?;
    let before = &text[..col];
    if !before.bytes().all(|b| {
        matches!(
            b,
            b' ' | b'\t' | b'>' | b'-' | b'+' | b'*' | b'.' | b')' | b'0'..=b'9'
        )
    }) {
        return None;
    }
    // Container markup past the container's own column is body text, not
    // indent: `> ```` in a block is no closing fence.
    let past = before.get(base.min(col)..)?;
    if !past.bytes().all(|b| b == b' ' || b == b'\t') {
        return None;
    }
    let indent: usize = past.bytes().map(|b| if b == b'\t' { 4 } else { 1 }).sum();
    let run = text[col..].bytes().take_while(|&b| b == marker).count();
    (indent <= 3).then_some((col, run))
}

/// The fenced block whose opening or closing fence `line` is, and the byte
/// of `text` (that line's) the fence starts at, when Live Preview may hide
/// it: a fence in a blockquote or a callout never hides. Whatever stands
/// before it -- a list item's marker or indent -- holds no fence character. The
/// text is checked as well as the line number, so a parse that has not
/// caught up with an edit yet hides nothing that is no longer a fence; an
/// unclosed block's last line is body, not a fence, and keeps its text.
fn fence_on_line<'f>(flairs: &'f [Flair], line: usize, text: &str) -> Option<(usize, &'f Flair)> {
    let ix = flairs.partition_point(|f| f.line <= line).checked_sub(1)?;
    let flair = &flairs[ix];
    if flair.quoted {
        return None;
    }
    let opens = line == flair.line;
    if !opens && !(flair.closed && line == flair.last) {
        return None;
    }
    let text = text.trim_end_matches(['\r', '\n']);
    let (col, run) = fence_run(text, flair.marker, flair.base)?;
    let rest = &text[col + run..];
    let fits = if opens {
        // A backtick fence's info string holds no backtick: ``a```b`` is
        // inline code, not an opening.
        run >= flair.fence_len && (flair.marker != b'`' || !rest.contains('`'))
    } else {
        run >= flair.fence_len && rest.trim_end_matches([' ', '\t']).is_empty()
    };
    fits.then_some((col, flair))
}

/// How far from a hidden fence line's start, in pixels, a vertical step still
/// lands before the fence rather than after it. Obsidian switches between
/// 15.5 and 17.4 px whatever the font size. This is the top-level value; a
/// fence in a list item switches elsewhere, which is measured in
/// `docs/scoria/Specification.md` but not modelled.
const FENCE_NEAR_EDGE_PX: f32 = 16.;

/// The Source mode display of a line: its text as written, at its
/// heading's size when it is a heading line. Obsidian 1.15.1 sizes
/// `HyperMD-header-<n>` in Source mode as it does in Live Preview, a bare
/// `#` included, and leaves a setext underline at the body size (issue
/// #114). Nothing else of Live Preview's line styling applies.
fn source_display(text: &str, spans: &[HighlightSpan]) -> DisplayLine {
    DisplayLine::verbatim(text, preview::line_block(spans).0, Default::default())
}

/// A run of highlighted code on one line, in that line's own offsets —
/// the same frame `HighlightSpan` uses, so the painter reads both the same
/// way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeRun {
    pub start: usize,
    pub end: usize,
    pub style: scoria_highlight::Style,
}

/// Syntax highlighting for every fenced block, bucketed per line.
///
/// `scoria-highlight` is a port of Prism, which is what Obsidian highlights
/// a *rendered* block with. Obsidian's editor uses CodeMirror's own
/// tokenizer instead, and the two disagree in places — a JSON key is
/// `--code-property` in one and `--code-function` in the other — but both
/// resolve to the same eleven `--code-*` of the theme. One tokenizer is the
/// point of the crate, so Scoria's two views agree with each other and both
/// match Obsidian's rendered block.
///
/// The body the parser hands back has its fence and indentation stripped,
/// so an offset in it is not an offset in the document. The mapping is done
/// a line at a time: a body line is a suffix of the document line it came
/// from, and the difference in length is the prefix the parser removed.
fn code_highlights(doc: &scoria_markdown::Document<'_>) -> Vec<Vec<CodeRun>> {
    let lines = scoria_markdown::LineIndex::new(doc.source);
    let mut out: Vec<Vec<CodeRun>> = vec![Vec::new(); lines.line_count()];
    collect_code_runs(doc.source, &doc.blocks, &lines, &mut out);
    for line in &mut out {
        line.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    }
    out
}

fn collect_code_runs(
    source: &str,
    blocks: &[Block<'_>],
    lines: &scoria_markdown::LineIndex,
    out: &mut Vec<Vec<CodeRun>>,
) {
    for block in blocks {
        match &block.kind {
            BlockKind::CodeBlock {
                fence: Some(_),
                info,
                content,
            } => {
                let runs = scoria_highlight::highlight(content, info.as_deref());
                if runs.is_empty() {
                    continue;
                }
                let first = lines.pos(block.span.start).line as usize;
                let last = lines
                    .pos(block.span.end.saturating_sub(1).max(block.span.start))
                    .line as usize;
                // Each body line, with where it starts in `content`, the
                // document line it came from, and the prefix stripped off it.
                let mut at = 0usize;
                let mut mapped: Vec<(usize, usize, usize, usize)> = Vec::new();
                for (ix, body_line) in content.split_inclusive('\n').enumerate() {
                    let doc_line = first + 1 + ix;
                    let start = at;
                    at += body_line.len();
                    if doc_line > last || doc_line >= lines.line_count() {
                        break;
                    }
                    let ls = lines.line_start(doc_line);
                    let le = if doc_line + 1 < lines.line_count() {
                        lines.line_start(doc_line + 1)
                    } else {
                        source.len()
                    };
                    let doc_text = source[ls..le].trim_end_matches(['\n', '\r']);
                    let body_text = body_line.trim_end_matches(['\n', '\r']);
                    // A body line the parser rebuilt rather than sliced --
                    // a tab expanded, say -- cannot be placed, so it is
                    // left plain rather than placed wrongly.
                    let Some(indent) = doc_text
                        .len()
                        .checked_sub(body_text.len())
                        .filter(|_| doc_text.ends_with(body_text))
                    else {
                        continue;
                    };
                    mapped.push((start, start + body_text.len(), doc_line, indent));
                }
                for run in runs {
                    for (line_start, line_end, doc_line, indent) in &mapped {
                        let from = run.start.max(*line_start);
                        let to = run.end.min(*line_end);
                        if to <= from {
                            continue;
                        }
                        out[*doc_line].push(CodeRun {
                            start: indent + (from - line_start),
                            end: indent + (to - line_start),
                            style: run.style,
                        });
                    }
                }
            }
            BlockKind::CodeBlock { .. } => {}
            BlockKind::BlockQuote { children } | BlockKind::Callout { children, .. } => {
                collect_code_runs(source, children, lines, out)
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_code_runs(source, &item.children, lines, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_flairs(
    blocks: &[Block<'_>],
    text: &str,
    starts: &[usize],
    quoted: bool,
    out: &mut Vec<Flair>,
) {
    let line_of = |offset: usize| match starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i - 1,
    };
    for block in blocks {
        match &block.kind {
            BlockKind::CodeBlock {
                fence: Some(fence),
                info,
                content,
            } => {
                // The same normalization the reading model does: Obsidian
                // renders and copies with `\n` endings whatever the file
                // holds, and drops exactly one trailing newline.
                let body = match content.contains('\r') {
                    true => content.replace("\r\n", "\n"),
                    false => content.to_string(),
                };
                let line = line_of(block.span.start);
                let mut last = line_of(block.span.end.saturating_sub(1).max(block.span.start));
                let line_text = |n: usize| {
                    let to = starts.get(n + 1).map_or(text.len(), |&next| next - 1);
                    text[starts[n]..to].trim_end_matches('\r')
                };
                // Where the container's content starts on the fence's lines:
                // the opening fence's column less its own indent.
                let open = line_text(line);
                let base = open
                    .find(fence.marker as char)
                    .map_or(0, |c| c.saturating_sub(fence.indent));
                let closed = last > line
                    && fence_run(line_text(last), fence.marker, base).is_some_and(|(col, run)| {
                        run >= fence.length
                            && line_text(last)[col + run..]
                                .trim_end_matches([' ', '\t'])
                                .is_empty()
                    });
                // A block that runs to the end of the note holds the blank
                // lines after its body too, the one a new line just opened
                // included: the caret there is in the block.
                if !closed && text[block.span.end.min(text.len())..].trim().is_empty() {
                    last = last.max(line_of(text.len()));
                }
                out.push(Flair {
                    line,
                    last,
                    marker: fence.marker,
                    fence_len: fence.length,
                    closed,
                    base,
                    quoted,
                    label: language_display_name(info.as_deref().unwrap_or("")),
                    copy: body.strip_suffix('\n').unwrap_or(&body).to_string(),
                });
            }
            BlockKind::CodeBlock { .. } => {}
            BlockKind::BlockQuote { children } | BlockKind::Callout { children, .. } => {
                collect_flairs(children, text, starts, true, out)
            }
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_flairs(&item.children, text, starts, quoted, out);
                }
            }
            _ => {}
        }
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        if let Some(field) = self.composing() {
            return inline_field::text_for_range(field, range_utf16, adjusted_range);
        }
        if !self.document_takes_text(window) {
            return None;
        }
        let line = self.buf.line_text(self.cursor().line);
        let start = Self::utf16_to_byte(line, range_utf16.start);
        let end = Self::utf16_to_byte(line, range_utf16.end);
        adjusted_range.replace(Self::byte_to_utf16(line, start)..Self::byte_to_utf16(line, end));
        Some(line[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if let Some(field) = self.composing() {
            return Some(inline_field::selected_text_range(field));
        }
        if !self.document_takes_text(window) {
            return None;
        }
        let c = self.cursor();
        let range = self.buf.line_range(c.line);
        let line = &self.buf.text()[range.clone()];
        let sel = self.selection();
        let (start, end) = if sel.start >= range.start && sel.end <= range.end {
            (sel.start - range.start, sel.end - range.start)
        } else {
            (c.col, c.col)
        };
        Some(UTF16Selection {
            range: Self::byte_to_utf16(line, start)..Self::byte_to_utf16(line, end),
            reversed: self.buf.head < self.buf.anchor,
        })
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if let Some(field) = self.composing() {
            return inline_field::marked_text_range(field);
        }
        if !self.document_takes_text(window) {
            return None;
        }
        let c = self.cursor();
        let range = self.buf.line_range(c.line);
        let marked = self.buf.marked.clone()?;
        if marked.start < range.start || marked.end > range.end {
            return None;
        }
        let line = &self.buf.text()[range.clone()];
        Some(
            Self::byte_to_utf16(line, marked.start - range.start)
                ..Self::byte_to_utf16(line, marked.end - range.start),
        )
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.left_composition.end();
        match self.composing_mut() {
            Some(field) => field.set_marked(None),
            None => self.buf.marked = None,
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The end of a composition whose field was written and closed.
        if self.left_composition.takes(false, new_text) {
            return;
        }
        // An open field takes the keystrokes, and a composition's committed
        // text in the composition's place. The document changes once, when
        // a properties field commits; a table cell's is written on every key.
        if let Some(field) = self.composing_mut() {
            inline_field::replace_text_in_range(field, range_utf16, new_text);
            self.sync_table_field(cx);
            return;
        }
        if !self.document_takes_text(window) {
            return;
        }
        // Text that got here in Vim's normal mode (an input method, a
        // layout's Alt characters) is keys, not text.
        if self.vim_commands() {
            for c in new_text.chars() {
                self.vim_key(vim::Key::Char(c), window, cx);
            }
            return;
        }
        let kind = if new_text.contains('\n') {
            EditKind::Other
        } else {
            EditKind::Typing
        };
        let range = range_utf16
            .map(|r| self.line_relative(r))
            .or_else(|| self.buf.marked.clone());
        match range {
            // A ranged replacement (IME) addresses the primary cursor's line.
            Some(range) => self.edit(range, new_text, kind, Some(window), cx),
            // Auto-pairing is a typed character only: a paste has its own
            // path and an IME commit arrives as a range above.
            None => self.type_char(new_text, kind, window, cx),
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.left_composition.takes(true, new_text) {
            return;
        }
        // Text is composed in the open field, never in the document behind
        // it. A table cell's composition is written as its keys are, all of
        // them one undo step.
        if let Some(field) = self.composing_mut() {
            inline_field::replace_and_mark_text_in_range(
                field,
                range_utf16,
                new_text,
                new_selected_range,
            );
            self.sync_table_field(cx);
            return;
        }
        // Nothing is composed into the text in Vim's normal mode.
        if self.vim_commands() || !self.document_takes_text(window) {
            return;
        }
        let range = range_utf16
            .map(|r| self.line_relative(r))
            .or_else(|| self.buf.marked.clone())
            .unwrap_or_else(|| self.selection());
        self.edit(range.clone(), new_text, EditKind::Typing, Some(window), cx);
        let marked = range.start..range.start + new_text.len();
        if let Some(sel) = new_selected_range {
            let at = marked.start + Self::utf16_to_byte(new_text, sel.end);
            self.buf.head = self.buf.clamp_offset(at);
            self.buf.anchor = self.buf.head;
        }
        self.buf.marked = Some(marked);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The handler covers the whole view; the text is where the title
        // is, or at the caret of the open field, and nowhere before either
        // has been drawn.
        if let Some(edit) = self.title_edit.as_ref() {
            let layout = self.title_layout.borrow();
            let layout = layout.as_ref()?;
            return Some(inline_field::bounds_for_range(
                edit,
                layout,
                range_utf16,
                layout.bounds,
            ));
        }
        if let Some(field) = self
            .property_field
            .as_ref()
            .or(self.table_field.as_ref().map(|c| &c.field))
        {
            return field.caret.get();
        }
        if !self.document_takes_text(window) {
            return None;
        }
        let shaped = self.layout.cursor_line.clone()?;
        let line = self.buf.line_text(self.cursor().line);
        let start = Self::utf16_to_byte(line, range_utf16.start);
        let end = Self::utf16_to_byte(line, range_utf16.end);
        let rh = shaped.row_height;
        let (row, x0) = shaped.row_and_x(start);
        let (_, x1) = shaped.row_and_x(end);
        let y = self.layout.cursor_top + shaped.text_top(row);
        let x = self.layout.content_x;
        Some(Bounds::from_corners(
            point(x + x0, y),
            point(x + x1.max(x0), y + rh),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for Editor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        self.palette = Palette::from_theme(&theme);
        let base = theme.base_font_size;
        let panel = self.find.open.then(|| self.render_find_panel(&theme, cx));
        // Vim's `/`, `?` and `:` line, along the bottom while it is typed,
        // and `recording @a` there while `q` records, as codemirror-vim
        // shows it.
        let prompt = self.vim.as_ref().and_then(|v| {
            v.prompt()
                .or_else(|| v.recording().map(|r| format!("recording @{r}")))
        });
        let prompt = prompt.map(|text| {
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .px_3()
                .py_1()
                .bg(theme.tokens.background_secondary)
                .text_color(theme.tokens.text_normal)
                .font_family(theme.mono_font.clone())
                .text_size(px(base * 0.875))
                .child(text)
        });
        // The popup is drawn over the text, anchored under the query it is
        // offering rows for.
        let popup = self.suggest.take().map(|state| {
            let element = self
                .suggest_anchor(&state)
                .map(|anchor| crate::suggest::render(&state, &anchor, &theme, cx));
            self.suggest = Some(state);
            element
        });
        let editor = div()
            // A second identifier while the popup is up: its own bindings
            // match deeper than the workspace's and so shadow them.
            .key_context(if self.suggest.is_some() {
                "Editor SuggestPopup"
            } else if self.vim_commands() {
                // None of the editor's bindings: the keys are Vim's.
                "VimEditor"
            } else {
                "Editor"
            })
            .on_key_down(cx.listener(Self::vim_key_down))
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(theme.text_font.clone())
            .text_size(px(base))
            .line_height(px(base * 1.5))
            .text_color(theme.tokens.text_normal)
            .on_action(cx.listener(Self::move_left))
            .on_action(cx.listener(Self::move_right))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::move_word_left))
            .on_action(cx.listener(Self::move_word_right))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::line_start))
            .on_action(cx.listener(Self::line_end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_line_start))
            .on_action(cx.listener(Self::select_line_end))
            .on_action(cx.listener(Self::select_page_up))
            .on_action(cx.listener(Self::select_page_down))
            .on_action(cx.listener(Self::select_document_start))
            .on_action(cx.listener(Self::select_document_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::delete_to_line_start))
            .on_action(cx.listener(Self::delete_to_line_end))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::newline_plain))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::paste_plain_action))
            .on_drag_move(cx.listener(Self::drag_paths_over))
            .on_action(cx.listener(Self::close_find))
            .on_action(cx.listener(Self::add_cursor_above))
            .on_action(cx.listener(Self::add_cursor_below))
            .child(EditorElement {
                editor: cx.entity(),
            });
        div()
            .relative()
            .size_full()
            .child(editor)
            .child(crate::theme::fonts::quick_size_layer(self.pinch_font_size))
            .children(panel)
            .children(popup.flatten())
            .children(prompt)
    }
}

impl Editor {
    /// Obsidian's search panel: a floating box at the top right of the
    /// editor with the query, previous and next, the match count, and the
    /// replace row with its field and buttons.
    fn render_find_panel(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.find.matches.len();
        let query_empty = self.find.query.read(cx).text().is_empty();
        let status: SharedString = match (query_empty, self.find.current) {
            (true, _) => String::new(),
            (false, Some(ix)) => format!("{} of {count}", ix + 1),
            (false, None) if count == 0 => "No results".to_string(),
            (false, None) => format!("{count} results"),
        }
        .into();
        let replace_shown = self.find.replace_shown;
        let opts = self.find.opts;
        let button = |id: &'static str, label: &'static str, theme: &Theme| {
            div()
                .id(id)
                .px_2()
                .py_px()
                .rounded_sm()
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(theme.tokens.text_normal)
                .bg(theme.tokens.background_modifier_hover)
                .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                .child(label)
        };
        // A toggle shows its state with the accent color.
        let toggle = |id: &'static str, label: &'static str, on: bool, theme: &Theme| {
            let mut b = button(id, label, theme).border_1();
            b = if on {
                b.border_color(theme.tokens.interactive_accent)
                    .text_color(theme.tokens.interactive_accent)
            } else {
                b.border_color(theme.tokens.background_modifier_hover)
            };
            b
        };
        let find_row =
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().w(px(220.)).child(self.find.query.clone()))
                .child(
                    toggle("find-match-case", "Aa", opts.match_case, theme)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_find_option(false, cx))),
                )
                .child(
                    toggle("find-regex", ".*", opts.regex, theme)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_find_option(true, cx))),
                )
                .child(
                    button("find-prev", "↑", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.find_step(false, cx))),
                )
                .child(
                    button("find-next", "↓", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.find_step(true, cx))),
                )
                .child(button("find-all", "Find all", theme).on_click(
                    cx.listener(|this, _, window, cx| this.find_all(&FindAll, window, cx)),
                ))
                .child(
                    div()
                        .min_w(px(70.))
                        .text_size(px(11.))
                        .text_color(theme.tokens.text_muted)
                        .child(status),
                )
                .child(
                    button(
                        "find-toggle-replace",
                        if replace_shown {
                            "Replace ▴"
                        } else {
                            "Replace ▾"
                        },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.find.replace_shown = !this.find.replace_shown;
                        cx.notify();
                    })),
                )
                .child(button("find-close", "×", theme).on_click(
                    cx.listener(|this, _, window, cx| this.close_find(&CloseFind, window, cx)),
                ));
        let replace_row = replace_shown.then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().w(px(220.)).child(self.find.replacement.clone()))
                .child(
                    button("replace-one", "Replace", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.replace_next(cx))),
                )
                .child(
                    button("replace-all", "Replace all", theme)
                        .on_click(cx.listener(|this, _, _, cx| this.replace_all(cx))),
                )
        });
        div()
            .id("find-panel")
            .key_context("FindPanel")
            .occlude()
            .absolute()
            .top(px(8.))
            .right(px(24.))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(theme.tokens.background_secondary)
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .font_family(theme.ui_font.clone())
            .on_action(cx.listener(Self::find_previous))
            .on_action(cx.listener(Self::find_next))
            .on_action(cx.listener(Self::find_all))
            .on_action(cx.listener(Self::close_find))
            .on_action(cx.listener(Self::focus_other_field))
            .child(find_row)
            .children(replace_row)
    }
}

// ---------------------------------------------------------------------------
// Element

/// Styles one flattened highlight segment on top of the base text style.
/// `done` marks a checked task's line, whose text is muted and struck
/// through; the checkbox glyph keeps its own colour and is left unstruck,
/// since it stands in for Obsidian's `<input>` rather than for text.
fn run_for(
    kinds: &[HighlightKind],
    base: &TextStyle,
    len: usize,
    p: &Palette,
    done: bool,
) -> TextRun {
    let mut font = base.font();
    let mut color: Hsla = base.color;
    let mut background_color = None;
    let mut underline = None;
    let mut strikethrough = None;
    for kind in kinds {
        match kind {
            HighlightKind::Heading(h) => {
                // The setext underline row is the heading's markup: it keeps
                // the heading colour and its own line, but body weight and
                // body size (`line_block`), which is what Obsidian computes
                // for `cm-formatting-header` — 16 px at 400.
                if !h.underline {
                    font.weight = FontWeight::BOLD;
                }
                color = p.accent;
            }
            HighlightKind::Wikilink | HighlightKind::Embed | HighlightKind::Link => {
                color = p.link;
                underline = Some(UnderlineStyle {
                    color: Some(p.link),
                    thickness: px(1.),
                    wavy: false,
                });
            }
            HighlightKind::Url | HighlightKind::Footnote => color = p.link,
            HighlightKind::Tag => color = p.tag,
            HighlightKind::Code | HighlightKind::CodeBlock => {
                font = Font {
                    family: p.mono.clone(),
                    ..font
                };
                background_color = Some(p.code_bg);
            }
            HighlightKind::Emphasis => font.style = FontStyle::Italic,
            HighlightKind::Strong => font.weight = FontWeight::BOLD,
            HighlightKind::Strikethrough => {
                strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(color),
                });
            }
            HighlightKind::Highlight => background_color = Some(p.highlight_bg),
            HighlightKind::Comment
            | HighlightKind::Frontmatter
            | HighlightKind::BlockId
            | HighlightKind::ThematicBreak
            | HighlightKind::QuoteMarker
            | HighlightKind::Html => color = p.muted,
            HighlightKind::Math => color = p.accent,
            HighlightKind::Callout | HighlightKind::ListMarker | HighlightKind::Task => {
                color = p.accent;
            }
        }
    }
    if done && !kinds.contains(&HighlightKind::Task) {
        color = p.muted;
        strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(color),
        });
    }
    TextRun {
        len,
        font,
        color,
        background_color,
        underline,
        strikethrough,
    }
}

/// Builds runs covering the display text: the source's highlighted
/// segments carried through copied pieces, a substitution styled as the
/// construct it stands for.
/// The palette entry a highlighted code run is painted from. The editor's
/// `Palette` is derived from the theme registry, so these are the same
/// `--code-*` the reading view uses.
fn code_colour(paint: scoria_highlight::Paint, p: &Palette) -> Hsla {
    use scoria_highlight::Paint;
    p.code[match paint {
        Paint::Normal => 0,
        Paint::Comment => 1,
        Paint::Keyword => 2,
        Paint::String => 3,
        Paint::Function => 4,
        Paint::Value => 5,
        Paint::Operator => 6,
        Paint::Punctuation => 7,
        Paint::Property => 8,
        Paint::Tag => 9,
        Paint::Important => 10,
    }]
}

fn runs_for_display(
    display: &DisplayLine,
    spans: &[HighlightSpan],
    code: &[CodeRun],
    base: &TextStyle,
    p: &Palette,
) -> Vec<TextRun> {
    let flat = flatten(spans);
    let done = display.decor.task_done;
    let mut runs: Vec<TextRun> = Vec::new();
    let mut push = |run: TextRun| {
        if run.len > 0 {
            runs.push(run);
        }
    };
    for piece in &display.pieces {
        match piece {
            Piece::Copy { source, len, .. } => {
                let (s0, s1) = (*source, source + len);
                let mut at = s0;
                let mut emit = |kinds: &[HighlightKind], from: usize, to: usize| {
                    // Inside a fenced block the code runs decide the colour
                    // and the emphasis; everything else about the run --
                    // the mono family, the block's background -- stays what
                    // the markdown span said.
                    let mut cut = from;
                    for run in code.iter().filter(|r| r.end > from && r.start < to) {
                        let (a, b) = (run.start.max(from), run.end.min(to));
                        if b <= a || a < cut {
                            continue;
                        }
                        if a > cut {
                            push(run_for(kinds, base, a - cut, p, done));
                        }
                        let mut text = run_for(kinds, base, b - a, p, done);
                        text.color = code_colour(run.style.paint, p);
                        if run.style.bold {
                            text.font.weight = FontWeight::BOLD;
                        }
                        if run.style.italic {
                            text.font.style = FontStyle::Italic;
                        }
                        push(text);
                        cut = b;
                    }
                    if cut < to {
                        push(run_for(kinds, base, to - cut, p, done));
                    }
                };
                for (range, kinds) in &flat {
                    let start = range.start.max(s0);
                    let end = range.end.min(s1);
                    if end <= start || start < at {
                        continue;
                    }
                    if start > at {
                        emit(&[], at, start);
                    }
                    emit(kinds, start, end);
                    at = end;
                }
                if at < s1 {
                    emit(&[], at, s1);
                }
            }
            Piece::Sub {
                display: at,
                source,
                len,
                kind,
            } => {
                if *len == 0 {
                    continue;
                }
                let kinds = flat
                    .iter()
                    .find(|(r, _)| r.start <= source.start && source.start < r.end)
                    .map(|(_, k)| k.clone())
                    .unwrap_or_else(|| vec![*kind]);
                // An inline HTML element drawn as itself: the constructs
                // around it (a heading, a `**strong**` it sits in) and then
                // its own tags' styles, never the muted colour of its source.
                let element = (*kind == HighlightKind::Html)
                    .then(|| display.html.iter().find(|h| h.display.start == *at))
                    .flatten();
                match element {
                    Some(element) => {
                        let outer: Vec<HighlightKind> = kinds
                            .into_iter()
                            .filter(|k| *k != HighlightKind::Html)
                            .collect();
                        let mut cut = 0;
                        let mut emit = |to: usize, style: InlineStyle| {
                            if to > cut {
                                let mut run = run_for(&outer, base, to - cut, p, done);
                                style_html_run(&mut run, style, p);
                                push(run);
                                cut = to;
                            }
                        };
                        for (range, style) in &element.runs {
                            emit(range.start, InlineStyle::default());
                            emit(range.end, *style);
                        }
                        emit(*len, InlineStyle::default());
                    }
                    // A picture's placeholder is room, not text: no link
                    // underline, no strikethrough, no wash runs under it.
                    None if display.images.iter().any(|i| i.display.start == *at) => {
                        let mut run = run_for(&kinds, base, *len, p, done);
                        run.underline = None;
                        run.strikethrough = None;
                        run.background_color = None;
                        push(run);
                    }
                    None => push(run_for(&kinds, base, *len, p, done)),
                }
            }
        }
    }
    if runs.is_empty() {
        runs.push(base.to_run(0));
    }
    if done {
        // The gap between a done task's box and its text is not struck: a
        // struck space reads as a stray `-` before the words.
        for task in &display.tasks {
            let rest = &display.text[task.display.end..];
            let gap = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            unstrike(&mut runs, task.display.end..task.display.end + gap);
        }
    }
    runs
}

/// Moves every run's end back onto a character boundary of `text`, and
/// inside it. The spans a line is styled with are the last parse's, and
/// between a change of text and the parse that follows it -- another note
/// loaded into the editor, a key typed -- they are another text's: a span
/// can then end inside a character of this one. The text system on Windows
/// slices the line at each run's end and panics on such a cut (a click on a
/// tab took the app down that way); the frame after the parse draws the
/// line with its own spans.
fn fit_runs(runs: &mut Vec<TextRun>, text: &str) {
    let mut built = 0;
    let mut kept = 0;
    let mut first = runs.first().cloned();
    runs.retain_mut(|run| {
        built += run.len;
        let mut end = built.min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let end = end.max(kept);
        run.len = end - kept;
        kept = end;
        run.len > 0
    });
    if runs.is_empty() {
        if let Some(mut run) = first.take() {
            run.len = 0;
            runs.push(run);
        }
    }
}

/// Clears the strikethrough of the display bytes `range` in `runs`,
/// splitting a run that straddles either end.
fn unstrike(runs: &mut Vec<TextRun>, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut at = 0;
    for run in runs.drain(..) {
        let (start, end) = (at, at + run.len);
        at = end;
        let (a, b) = (range.start.clamp(start, end), range.end.clamp(start, end));
        if a == b || run.strikethrough.is_none() {
            out.push(run);
            continue;
        }
        for (from, to, strike) in [(start, a, true), (a, b, false), (b, end, true)] {
            if to > from {
                let mut piece = run.clone();
                piece.len = to - from;
                if !strike {
                    piece.strikethrough = None;
                }
                out.push(piece);
            }
        }
    }
    *runs = out;
}

/// Lays an inline HTML element's own style over its run, the way the
/// reading view draws the same tags: `<kbd>` wears inline code's box,
/// `<u>` underlines in the text colour, a raw `<a href>` is a link, and an
/// inline `style`'s colour and background apply. `<mark>` is the one that
/// differs: in Live Preview's widget it is the browser's own yellow behind
/// black text, not the theme's highlight (probe of 2026-11-04, again on
/// 1.15.0 on 2026-11-15). `<sup>`, `<sub>` and `<small>` are painted over
/// placeholders at their own size (`InlineHtml::scripts`).
fn style_html_run(run: &mut TextRun, s: InlineStyle, p: &Palette) {
    if s.bold {
        run.font.weight = FontWeight::BOLD;
    }
    if s.italic {
        run.font.style = FontStyle::Italic;
    }
    if s.code || s.kbd {
        run.font = Font {
            family: p.mono.clone(),
            ..run.font.clone()
        };
        run.background_color = Some(p.code_bg);
    }
    if s.mono {
        run.font.family = p.mono.clone();
    }
    if s.highlight {
        run.background_color = Some(gpui::rgb(0xffff00).into());
        run.color = gpui::black();
    }
    if let Some(c) = s.color.and_then(|c| c.resolve(&p.vars)) {
        run.color = crate::reading::view::rgba_hsla(c);
    }
    if let Some(c) = s.background.and_then(|c| c.resolve(&p.vars)) {
        run.background_color = Some(crate::reading::view::rgba_hsla(c));
    }
    if s.strike {
        run.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(run.color),
        });
    }
    if s.underline {
        run.underline = Some(UnderlineStyle {
            color: Some(run.color),
            thickness: px(1.),
            wavy: false,
        });
    }
    if s.link {
        run.color = p.link;
        run.underline = Some(UnderlineStyle {
            color: Some(p.link),
            thickness: px(1.),
            wavy: false,
        });
    }
}

/// Paints each task's box over its placeholder in `shaped`, whose first row
/// starts at `origin`: a rounded square of about an em, at the left of the
/// placeholder and centred on the row, outlined while open and filled with
/// a drawn tick when checked -- the reading view's box, from the same
/// tokens, and nothing a fallback font can turn into an emoji.
fn paint_task_boxes(
    shaped: &Shaped,
    origin: Point<Pixels>,
    em: Pixels,
    p: &Palette,
    window: &mut Window,
) {
    let rh = shaped.row_height;
    for task in &shaped.display.tasks {
        let start = shaped.display_point(task.display.start);
        let end = shaped.display_point(task.display.end);
        let room = if end.y == start.y {
            (end.x - start.x).abs()
        } else {
            em
        };
        // On a right-to-left line the box's start is its right edge.
        let start = if end.y == start.y && end.x < start.x {
            end
        } else {
            start
        };
        let side = (em * 0.9).min(room).max(px(8.));
        let top = origin.y + start.y + (rh - side) / 2.;
        let left = origin.x + start.x + px(1.);
        let bounds = Bounds::new(point(left, top), size(side, side));
        let quad = if task.checked {
            fill(bounds, p.checkbox).border_color(p.checkbox)
        } else {
            fill(bounds, gpui::transparent_black()).border_color(p.checkbox_border)
        };
        window.paint_quad(quad.border_widths(px(1.)).corner_radii(px(3.)));
        if task.checked {
            let at = |x: f32, y: f32| point(left + side * x, top + side * y);
            let mut tick = gpui::PathBuilder::stroke((side * 0.12).max(px(1.5)));
            tick.move_to(at(0.25, 0.52));
            tick.line_to(at(0.43, 0.70));
            tick.line_to(at(0.76, 0.32));
            if let Ok(path) = tick.build() {
                window.paint_path(path, p.checkbox_marker);
            }
        }
    }
}

/// The indentation guides of one painted line, a line `shaped.height()`
/// tall from `top`: one per indent unit of its leading whitespace, each in
/// `--indentation-guide-color`, or the active colour where it is the guide
/// the caret lights.
#[allow(clippy::too_many_arguments)]
fn line_guides(
    shaped: &Shaped,
    source: &str,
    line: usize,
    tab_size: u8,
    live: bool,
    active: Option<&scoria_text::gutter::ActiveGuide>,
    content_x: Pixels,
    top: Pixels,
    font_size: Pixels,
    p: &Palette,
) -> Vec<PaintQuad> {
    let units = scoria_text::gutter::indent_units(source, tab_size);
    if units.is_empty() {
        return Vec::new();
    }
    let code = shaped.display.decor.code_block;
    // Under the parent's marker: Obsidian's Live Preview bullet stands
    // 0.85 em into its unit and its guide with it; Scoria's stands at the
    // start of its marker, a quarter em in, as Source mode's dash does.
    let offset = match (live, code) {
        (true, true) => 0.,
        _ => gutter::GUIDE_SOURCE_EM,
    };
    // A wrapped line's further rows start at the text's edge (Scoria has
    // no hanging indent), so its guides stop with its first row rather
    // than cross them.
    let height = shaped.row_h(0);
    // A code block's text is the monospace `--code-size`, 0.875 em.
    let em = font_size * shaped.display.scale * if code { 0.875 } else { 1. };
    let rtl = shaped.is_rtl();
    units
        .iter()
        .enumerate()
        .map(|(level, &byte)| {
            let (_, x) = shaped.row_and_x(byte);
            let lit = active.is_some_and(|a| a.level == level && a.lines.contains(&line));
            let color = if lit { p.guide_active } else { p.guide };
            gutter::guide(content_x + x, top, height, em, offset, rtl, color)
        })
        .collect()
}

/// Shapes a display line at the editor's font, scaled for a heading.
#[allow(clippy::too_many_arguments)]
fn shape_display(
    window: &mut Window,
    style: &TextStyle,
    font_size: Pixels,
    line_height: Pixels,
    wrap_width: Option<Pixels>,
    display: DisplayLine,
    spans: &[HighlightSpan],
    code: &[CodeRun],
    p: &Palette,
    rtl: bool,
) -> Shaped {
    // A code block's lines run left to right whatever their text (Obsidian
    // 1.15.0 kept them `direction: ltr` under a right-to-left `dir`).
    let rtl = rtl && !display.decor.code_block;
    let mut runs = runs_for_display(&display, spans, code, style, p);
    fit_runs(&mut runs, &display.text);
    let size = font_size * display.scale;
    // Headings keep Obsidian's tighter line height, never below the body's.
    let row_height = if display.scale > 1.0 {
        (size * 1.2).max(line_height)
    } else {
        line_height
    };
    let line = window
        .text_system()
        .shape_text(
            SharedString::from(display.text.clone()),
            size,
            &runs,
            // A right-to-left line is broken into rows below, not by gpui.
            if rtl { None } else { wrap_width },
            None,
        )
        .ok()
        .and_then(|lines| lines.into_iter().next())
        .unwrap_or_default();
    let rtl = rtl.then(|| rtl_rows(window, &display.text, &line, &runs, size, wrap_width));
    // A line with a tall inline formula (a fraction, a sum with limits)
    // grows to hold it, the way CodeMirror's line grows around an inline
    // widget; every wrapped row of the line shares the height.
    let mut row_height = row_height;
    if !display.math.is_empty() {
        let layout = &line.unwrapped_layout;
        let mut extra = px(0.);
        for m in &display.math {
            if let Ok(formula) = scoria_math::typeset(&m.tex, m.block) {
                extra = extra.max(crate::math::inline_overflow(
                    &formula,
                    size,
                    layout.ascent,
                    layout.descent,
                ));
            }
        }
        row_height += extra;
    }
    let mut shaped = Shaped {
        display,
        line,
        row_height,
        lifts: Arc::from([]),
        rtl,
    };
    // A row with a picture on it grows to hold the picture standing on
    // the row's foot, as CodeMirror's line grows around Obsidian's inline
    // image embed (`vertical-align: bottom`): the row is as tall as its
    // tallest picture, its text stands at its foot, and the line's other
    // rows keep their own height.
    if !shaped.display.images.is_empty() {
        let pictures = shaped.display.images.iter().map(|i| {
            let (row, _) = shaped.display_row_and_x(i.display.start);
            (row, i.picture.height)
        });
        let lifts = row_lifts(f32::from(row_height), shaped.rows(), pictures);
        if lifts.iter().any(|l| *l > 0.) {
            shaped.lifts = lifts.into_iter().map(px).collect();
        }
    }
    shaped
}

/// How much taller than its text each wrapped row of a Live Preview line
/// grows for the pictures on it, given each picture's row and height: a
/// row's tallest picture stands on the row's foot, so the row becomes
/// exactly as tall as it, and a picture no taller than the row grows
/// nothing. Obsidian 1.15.1's inline image embed in a `cm-line` is
/// `vertical-align: bottom`: a 60 px picture makes a 24 px row 60 tall,
/// its foot 6 px under the text's baseline, a 10 px one leaves the row 24
/// tall with its foot on the row's foot, and the line's other wrapped rows
/// stay 24 tall ([[Specification#Image embeds in headings, table cells and
/// callout titles, Obsidian 1.15.1]], [[Specification#Embeds beside text,
/// Obsidian 1.15.1]]).
fn row_lifts(
    row_height: f32,
    rows: usize,
    pictures: impl IntoIterator<Item = (usize, f32)>,
) -> Vec<f32> {
    let mut lifts = vec![0f32; rows.max(1)];
    for (row, height) in pictures {
        if let Some(lift) = lifts.get_mut(row) {
            *lift = lift.max(height - row_height);
        }
    }
    lifts
}

/// Runs `f` with the paint clipped to `band` when there is one: one row's
/// text of a line whose rows are not evenly spaced ([`Shaped::text_bands`]).
/// A band wholly outside what is shown is not painted at all: each pass
/// walks every glyph of the line, so a long paragraph with a picture
/// would otherwise cost its rows times its glyphs.
fn in_band(window: &mut Window, band: Option<Bounds<Pixels>>, f: impl FnOnce(&mut Window)) {
    match band {
        Some(bounds) if band_shown(window.content_mask().bounds, bounds) => {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), f)
        }
        Some(_) => {}
        None => f(window),
    }
}

/// Whether a row's band reaches into the part of the window `shown`.
fn band_shown(shown: Bounds<Pixels>, band: Bounds<Pixels>) -> bool {
    band.top() < shown.bottom() && band.bottom() > shown.top()
}

struct EditorElement {
    editor: Entity<Editor>,
}

/// A widget laid out for this frame, ready to paint.
struct WidgetPaint {
    lines: Range<usize>,
    visible: VisibleLine,
    bounds: Bounds<Pixels>,
    embed: bool,
    element: AnyElement,
    /// The list or quote marker in front of a nested embed, shaped as the
    /// line's own text, and where it is painted.
    prefix: Option<(Point<Pixels>, Shaped)>,
    /// The words after an embed on its line, shaped as the line's own
    /// text, and where they are painted: under the embed.
    tail: Option<(Point<Pixels>, Shaped)>,
}

struct Prepaint {
    lines: Vec<(VisibleLine, Shaped)>,
    /// What the mouse listeners ask whether the pointer is really on the
    /// text and not on something painted over it.
    hitbox: Hitbox,
    widgets: Vec<WidgetPaint>,
    /// Live Preview's code-block flairs, painted over the lines.
    flairs: Vec<AnyElement>,
    /// The inline title, when the top of the note is in view.
    header: Option<AnyElement>,
    /// What the host draws under the last line, when the end is reached.
    footer: Option<AnyElement>,
    /// Quote bars, code block bands and rules, behind the text.
    decor: Vec<PaintQuad>,
    /// The line numbers, when `showLineNumber` is on.
    numbers: Vec<gutter::Number>,
    /// The indentation guides, over the runs' backgrounds (a code block's
    /// is one) and under the text.
    guides: Vec<PaintQuad>,
    line_height: Pixels,
    font_size: Pixels,
    text_style: TextStyle,
    wrap_width: Option<Pixels>,
    content_x: Pixels,
    selection: Vec<PaintQuad>,
    cursors: Vec<PaintQuad>,
    cursor_line: Option<Arc<Shaped>>,
    cursor_top: Pixels,
    /// `scroll_px` was past the anchor line's rows; the clamped value.
    scroll_px: Pixels,
    /// How far the view is from where an upward scroll meant to leave it:
    /// what the widgets it passed over measured beyond their estimates.
    scroll_fix: Pixels,
    scrollbar: Option<Scrollbar>,
    thumb_dragging: bool,
    prepaint_ms: f64,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let started = Instant::now();
        // The listeners this element registers are raw window listeners,
        // which fire for any point inside its bounds; a panel over the text
        // — the find panel, a modal — owns its own clicks, and this hitbox
        // is how a listener asks whether one of those took the point first.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let lh = window.line_height();
        let theme = cx.global::<Theme>().clone();
        let entity = self.editor.clone();
        // The editor is leased for the frame so widgets (GPUI elements
        // built from the reading renderer) can be laid out with the app
        // at hand while its lines are read.
        self.editor.update(cx, |editor, cx| {
            // Measured before any line is shaped, so this frame's inline
            // formulas already have placeholders.
            editor.spaces = Some((
                font_size,
                SpaceWidths::measure(window.text_system(), &text_style.font(), font_size),
            ));
            editor.script_measure = Some((window.text_system().clone(), text_style.font()));
            // A cursor sent into a fold from outside (a link, a search hit,
            // an outline row) opens it before anything is laid out.
            if editor.pending_reveal {
                editor.unfold_at_cursor();
            }
            let palette = editor.palette.clone();
            let highlights = editor.highlights.clone();
            let code_runs = editor.code_runs.clone();
            let flairs = editor.flairs.clone();
            let count = editor.line_count();
            let scroll_line = editor.scroll_line.min(count - 1);
            let mut scroll_px = editor.scroll_px;
            // What an upward scroll brought in at the top, and how far the
            // widgets among it were from their estimates.
            let entered_above = editor.entered_above.take();
            let mut scroll_fix = px(0.);
            let cursors = editor.buf.cursors();
            let head = editor.buf.head;
            let focused = editor.focus_handle.is_focused(window);
            // Vim's normal and visual modes draw a block on the character
            // the cursor is on, which is not always where the head is.
            let block = if editor.field_open() {
                None
            } else {
                editor
                    .vim
                    .as_ref()
                    .and_then(|v| v.block_cursor(&editor.buf))
            };
            let in_block = editor
                .vim
                .as_ref()
                .is_some_and(|v| v.mode() == vim::Mode::VisualBlock);
            // The caret blinks while the editor has the keyboard in the
            // active window, and any edit or move shows it again at once.
            let caret_key = editor.caret_key(block);
            let caret_live = focused && window.is_window_active();
            let caret_on = editor.caret_blink.frame(caret_key, caret_live, cx);
            let thumb_dragging = editor.thumb_drag.is_some();

            let available = (bounds.size.width - px(GUTTER * 2.)).max(px(50.));
            let column_width = if editor.readable_line_length {
                available.min(px(READABLE_WIDTH))
            } else {
                available
            };
            let column_x = bounds.origin.x + (bounds.size.width - column_width) / 2.;
            // The line numbers take their column out of the text's, at the
            // start edge; the inline title, the properties block and the
            // footer keep the whole column.
            let chrome = editor.chrome;
            let gutter_width = chrome
                .line_numbers
                .then(|| gutter::gutter_width(window, &palette.ui_font, count));
            let columns =
                gutter::columns(column_x, column_width, gutter_width, chrome.right_to_left);
            let (content_x, content_width) = (columns.text_x, columns.text_width);
            let mut numbers: Vec<gutter::Number> = Vec::new();
            // The guides the caret lights: its list item's depth, on the
            // lines under it.
            let active_guide = if chrome.indent_guides {
                let head_line = editor.buf.cursor_at(head).line;
                scoria_text::gutter::active_guide(
                    |i| (i < count).then(|| editor.buf.line_text(i)),
                    head_line,
                    editor.tab_size,
                )
            } else {
                None
            };
            let wrap_width = Some(content_width);

            let live = editor.live_preview;
            let matches: &[Range<usize>] = if editor.find.open {
                &editor.find.matches
            } else {
                &[]
            };
            let current_match = editor.find.current;
            let on_link: LinkHandler = Rc::new({
                let entity = entity.clone();
                // A link in a widget (an embed, a plugin's block): Mod+click
                // opens it in a new tab, as a link in the text does.
                move |target, window, cx| {
                    let new_tab = crate::keys::mod_held(&window.modifiers());
                    let at = window.mouse_position();
                    entity.update(cx, |e, cx| {
                        // The editor may have followed this press's link
                        // already ([`WidgetLinkPress`]).
                        if e.widget_link.as_mut().is_some_and(|p| !p.click(at)) {
                            return;
                        }
                        cx.emit(if new_tab {
                            EditorEvent::OpenLinkInNewTab(target)
                        } else {
                            EditorEvent::OpenLink(target)
                        })
                    });
                }
            });
            let on_toggle: ToggleHandler = Rc::new({
                let entity = entity.clone();
                move |id, cx| {
                    entity.update(cx, |e, cx| {
                        if id == crate::properties::PROPERTIES_FOLD_ID {
                            e.properties_folded = !e.properties_folded;
                        } else if !e.callout_folds.remove(&id) {
                            e.callout_folds.insert(id);
                        }
                        cx.notify();
                    });
                }
            });
            // The properties block's fold state travels in the toggled set,
            // the same place the reading view keeps callout folds.
            let mut no_toggles = editor.callout_folds.clone();
            if editor.properties_folded {
                no_toggles.insert(crate::properties::PROPERTIES_FOLD_ID);
            }
            let property_types = editor.property_types.clone();
            // Live Preview's properties block is editable: the open field is
            // drawn with its caret, and clicks come back as actions. A field
            // the File properties pane opened is drawn there, not here.
            let own = editor.property_surface == PropertySurface::Note;
            let properties_host = PropertiesHost {
                field: editor.property_field.clone().filter(|_| own),
                suggest: editor.property_list(PropertySurface::Note),
                selected_pill: editor.selected_pill.filter(|_| own),
                mode: editor.properties_in_document,
                vault_types: editor.vault_types(),
                menu: editor.property_menu.clone().filter(|_| own),
                menu_types: editor.property_menu_types,
                menu_assigned: editor.property_menu_assigned(),
                heading: true,
                edits_rows: true,
                on_action: Rc::new({
                    let entity = entity.clone();
                    move |action, window, cx| {
                        entity.update(cx, |e, cx| {
                            e.property_surface = PropertySurface::Note;
                            e.property_action(action, window, cx)
                        });
                    }
                }),
            };
            let table_rows = Rc::new(RefCell::new(Vec::new()));
            let table_host = TableHost {
                cell: editor.table_field.as_ref().map(|c| OpenCell {
                    span: c.span.clone(),
                    place: c.place(),
                    field: c.field.clone(),
                }),
                select: editor.table_select,
                drag: editor.table_drag,
                rows: table_rows.clone(),
                on_action: Rc::new({
                    let entity = entity.clone();
                    move |action, _, cx| {
                        entity.update(cx, |e, cx| e.table_action(action, cx));
                    }
                }),
            };
            let embed_views = editor.embed_views.clone();
            let renderer = Renderer::new(
                &theme,
                window.text_system().clone(),
                f32::from(content_width),
                &no_toggles,
                &property_types,
                Some(&properties_host),
                Some(&table_host),
                on_link,
                on_toggle,
            );
            let renderer = match embed_views.as_ref() {
                Some(views) => renderer.with_embed_views(entity.entity_id(), views),
                None => renderer,
            }
            .with_chrome(chrome)
            .with_media_host(entity.entity_id())
            .with_caret_shown(caret_on)
            .with_widget_menu(Rc::new({
                let entity = entity.clone();
                move |target, text, position, _window, cx| {
                    entity.update(cx, |e, cx| {
                        let table = e.take_table_spot(position);
                        cx.emit(EditorEvent::LinkMenu {
                            target,
                            text,
                            position,
                            table,
                        })
                    });
                }
            }))
            .with_widget_press(Rc::new({
                let entity = entity.clone();
                move |target, button, position, _window, cx| {
                    entity.update(cx, |e, cx| {
                        e.widget_link_pressed(target, button, position, cx)
                    });
                }
            }));
            let mut lines: Vec<(VisibleLine, Shaped)> = Vec::new();
            let mut widgets: Vec<WidgetPaint> = Vec::new();
            let mut measured_rows: Vec<(usize, Vec<(Pixels, Pixels)>)> = Vec::new();
            let mut flair_elements: Vec<AnyElement> = Vec::new();
            let mut decor_quads = Vec::new();
            let mut guide_quads = Vec::new();
            let mut selection_quads = Vec::new();
            let mut cursor_quads = Vec::new();
            let mut cursor_top = px(0.);
            let mut y = bounds.origin.y - scroll_px;
            let mut line = scroll_line;
            // The header above line 0: the top padding and, with
            // `showInlineTitle`, the note's name as an h1 — what the
            // reading view's header row holds, at the same height, so the
            // text does not move on a mode switch. It scrolls with the
            // text as part of line 0, which is why `scroll_px` on that line
            // is measured from the header's top, not the line's.
            let title = editor
                .inline_title()
                .map(|t| SharedString::from(t.to_string()));
            let header_h = px(crate::reading::view::header_height(
                f32::from(font_size),
                title.is_some(),
            ));
            let lead = if scroll_line == 0 { header_h } else { px(0.) };
            let mut header = None;
            editor.title_hit.set(None);
            if scroll_line == 0 {
                if let Some(title) = title {
                    let (scale, weight, line_height) = crate::theme::heading_style(1);
                    let h1 = font_size * scale;
                    let origin = point(column_x, y + px(crate::reading::view::HEADER_TOP));
                    let mut element = match editor.title_edit.clone() {
                        // Entered: the title is a field, painted as a shaped
                        // line with its selection and caret, the way the
                        // view header's is.
                        Some(edit) => {
                            let layout_slot = editor.title_layout.clone();
                            let prev = layout_slot
                                .borrow()
                                .as_ref()
                                .map(|l| l.scroll_x)
                                .unwrap_or(px(0.));
                            let text = SharedString::from(edit.field.text().to_string());
                            let color = palette.text;
                            let mut selection = palette.selection;
                            selection.a = selection.a.max(0.3);
                            let shape_edit = edit.clone();
                            div()
                                .w(column_width)
                                .h(h1 * line_height)
                                .text_size(h1)
                                .font_weight(FontWeight(weight))
                                .text_color(color)
                                .child(
                                    gpui::canvas(
                                        move |bounds, window, _| {
                                            inline_field::shape(
                                                text.clone(),
                                                Some(&shape_edit),
                                                color,
                                                caret_on,
                                                bounds,
                                                prev,
                                                window,
                                            )
                                        },
                                        move |bounds, prepaint, window, cx| {
                                            let layout = inline_field::paint(
                                                prepaint, bounds, selection, color, window, cx,
                                            );
                                            *layout_slot.borrow_mut() = Some(layout);
                                        },
                                    )
                                    .size_full(),
                                )
                                .into_any_element()
                        }
                        None => {
                            *editor.title_layout.borrow_mut() = None;
                            div()
                                .w(column_width)
                                .text_size(h1)
                                .line_height(h1 * line_height)
                                .font_weight(FontWeight(weight))
                                .text_color(palette.text)
                                .child(title)
                                .into_any_element()
                        }
                    };
                    element.layout_as_root(
                        size(
                            AvailableSpace::Definite(column_width),
                            AvailableSpace::MinContent,
                        ),
                        window,
                        cx,
                    );
                    element.prepaint_at(origin, window, cx);
                    editor.title_hit.set(Some(Bounds::new(
                        origin,
                        size(column_width, h1 * line_height),
                    )));
                    header = Some(element);
                }
                y += header_h;
            }
            let hidden = editor.hidden.clone();
            let foldables = editor.foldables.clone();
            let hover_line = editor.hover_line;
            while line < count && y < bounds.bottom_left().y {
                if let Some(end) = fold::hidden_end(&hidden, line) {
                    // Inside a fold: these lines are not on screen at all.
                    line = end + 1;
                    continue;
                }
                if let Some((wlines, widget)) = editor.folded_widget(line) {
                    let wlines = wlines.clone();
                    if line != wlines.start || editor.widget_is_hidden(widget) {
                        // Scrolled into a folded widget: its lines take no
                        // room. A hidden properties block takes none at all.
                        line = wlines.end;
                        continue;
                    }
                    // An embed keeps its clicks so its links work, and a
                    // table keeps them because its cells take their own:
                    // neither ever unfolds to its source. Nor does a
                    // rendered fence: Obsidian follows a link in it and
                    // leaves the caret alone on any other click.
                    let embed = matches!(widget.block, RBlock::Paragraph(_) | RBlock::Table { .. })
                        || is_mermaid_block(&widget.block)
                        || is_processed_block(&widget.block);
                    // An embed alone in a list item or a quote starts after
                    // the line's marker, which is painted beside it the way
                    // the line would show it: `- ` as its bullet, `- [ ] `
                    // as its box, `> ` as nothing (its bar is a decoration).
                    let first_spans = highlights
                        .get(wlines.start)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]);
                    let first_text = editor.buf.line_text(wlines.start);
                    // Saturating: a widget list one parse behind the
                    // buffer can hold a span from before an edit.
                    let first_col = widget
                        .span
                        .start
                        .saturating_sub(editor.buf.line_starts()[wlines.start]);
                    // An embed among words: the words before it are a row
                    // (or rows) of the line above it, the words after it
                    // rows below, each shown as the line would show them.
                    let beside = |part: Range<usize>, window: &mut Window| {
                        line_part(first_text, part, first_spans).map(|(display, spans)| {
                            shape_display(
                                window,
                                &text_style,
                                font_size,
                                lh,
                                Some(content_width),
                                display,
                                &spans,
                                &[],
                                &palette,
                                false,
                            )
                        })
                    };
                    let prefix = if widget.before {
                        beside(0..first_col, window)
                    } else {
                        nested_prefix(first_text, first_col, first_spans).map(|display| {
                            shape_display(
                                window,
                                &text_style,
                                font_size,
                                lh,
                                None,
                                display,
                                first_spans,
                                &[],
                                &palette,
                                false,
                            )
                        })
                    };
                    let tail = widget
                        .after
                        .then(|| {
                            let end = first_col + widget.span.len();
                            let text = first_text.get(end..)?;
                            let end = end + (text.len() - text.trim_start().len());
                            beside(end..first_text.len(), window)
                        })
                        .flatten();
                    let tail_height = tail.as_ref().map_or(px(0.), |t| t.height());
                    // A rendered fence in a list item starts at its
                    // backticks, and what comes before them on the line
                    // stays a line of its own above the widget, which then
                    // takes the full width (observed: the indent as a
                    // `HyperMD-list-line-nobullet` line, `plugin-fences-live.mjs`
                    // `s07`).
                    let lead = if prefix.is_some()
                        && (is_mermaid_block(&widget.block) || is_processed_block(&widget.block))
                    {
                        lh
                    } else if let (true, Some(p)) = (widget.before, prefix.as_ref()) {
                        p.height()
                    } else {
                        px(0.)
                    };
                    let indent = prefix
                        .as_ref()
                        .filter(|_| lead == px(0.))
                        .map(|p| p.line.unwrapped_layout.width)
                        .unwrap_or_default();
                    // The properties block keeps the whole column, gutter
                    // or not, and has no number; every other widget sits
                    // with the text and shows its first line's.
                    let properties = matches!(widget.block, RBlock::Properties(_));
                    let (content_x, content_width) = if properties {
                        (column_x, column_width)
                    } else {
                        (content_x, content_width)
                    };
                    let width = (content_width - indent).max(px(0.));
                    let mut element = if crate::bases::embed::is_base_embed(&widget.block)
                        || is_mermaid_block(&widget.block)
                        || is_processed_block(&widget.block)
                    {
                        // A fence a plugin renders is the same kind of block
                        // in Obsidian, a `cm-preview-code-block` with the
                        // button, so it gets the button at the same place;
                        // that place is Mermaid's measurement, not one made
                        // on a plugin's block.
                        // Obsidian's `embed-action edit-block-button` over
                        // an embedded base: `lucide-code-2` (the current
                        // `code-xml`), 28 by 24, 8 px down and 4 px in from
                        // the embed's top-right, tooltip "Edit this block".
                        // A Mermaid diagram has the same one, at the same
                        // place (observed 1184,232.5 over a block at
                        // 516..1216, 228.5).
                        let first = wlines.start;
                        let entity = entity.clone();
                        div()
                            .w(width)
                            .relative()
                            .child(renderer.block(&widget.block, false))
                            .child(
                                div()
                                    .id(("edit-block", first))
                                    .absolute()
                                    .top(px(8.))
                                    .right(px(4.))
                                    .w(px(28.))
                                    .h(px(24.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    // On the note's own ground: the embed's
                                    // toolbar runs to the same right edge, so
                                    // the button sits over its *New* button
                                    // (observed: 948..976 over New's 919..980).
                                    // The ground is this build's reading.
                                    .bg(theme.tokens.background_primary)
                                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                    // Over the toolbar's New: a press on the
                                    // button must not reach the button under it.
                                    .occlude()
                                    .tooltip(crate::canvas::menu::tooltip("Edit this block"))
                                    .child(crate::assets::icon(
                                        "code-xml",
                                        16.,
                                        theme.tokens.text_muted,
                                    ))
                                    .on_click(move |_, _, cx| {
                                        entity.update(cx, |e, cx| e.edit_block(first, cx));
                                    }),
                            )
                            .into_any_element()
                    } else {
                        // An audio embed stands on its line with nothing
                        // under it but its own 6 px (observed: the lines
                        // around `.audio-embed` touch its 48 px box), so its
                        // paragraph drops the reading view's gap.
                        let tight = crate::media::is_audio_widget(&widget.block);
                        div()
                            .w(width)
                            .child(renderer.block(&widget.block, tight))
                            .into_any_element()
                    };
                    if lead > px(0.) || tail_height > px(0.) {
                        element = div()
                            .w(width)
                            .pt(lead)
                            .pb(tail_height)
                            .child(element)
                            .into_any_element();
                    }
                    let measured = element.layout_as_root(
                        size(AvailableSpace::Definite(width), AvailableSpace::MinContent),
                        window,
                        cx,
                    );
                    let height = measured.height.max(lh);
                    let trail = if wlines.end >= count {
                        editor.trail_of(count - 1)
                    } else {
                        px(0.)
                    };
                    // Scrolled up into this widget from under it: the scroll
                    // stopped so far above its estimated foot, and the view
                    // stays that far above the foot it turns out to have.
                    if line == scroll_line && entered_above.is_some_and(|top| line < top) {
                        let estimate = editor
                            .widget_heights
                            .get(&wlines.start)
                            .copied()
                            .unwrap_or(editor.layout.line_height * wlines.len() as f32);
                        let fixed = (scroll_px + height - estimate).max(px(0.));
                        y -= fixed - scroll_px;
                        scroll_px = fixed;
                    }
                    if line == scroll_line && scroll_px - lead >= height + trail {
                        scroll_px = lead;
                        y = bounds.origin.y;
                    }
                    element.prepaint_at(point(content_x + indent, y), window, cx);
                    if matches!(widget.block, RBlock::Table { html: None, .. }) {
                        let rows: Vec<(Pixels, Pixels)> = table_rows
                            .take()
                            .iter()
                            .map(|b: &Bounds<Pixels>| (b.origin.y - y, b.size.height))
                            .collect();
                        measured_rows.push((wlines.start, rows));
                    }
                    if let (Some(g), false) = (columns.gutter, properties) {
                        numbers.push(gutter::number(
                            window,
                            &palette.ui_font,
                            palette.faint,
                            g,
                            wlines.start,
                            y,
                            lh,
                        ));
                    }
                    // The marker sits at the widget's foot, on the line the
                    // picture stands on, as Obsidian's bullet does; a quote's
                    // bars run the widget's whole height.
                    let prefix = prefix.map(|shaped| {
                        let depth = shaped.display.decor.quote_depth;
                        for level in 0..depth {
                            let x = content_x - px(10.) * (depth - level) as f32;
                            let mut bar = palette.muted;
                            bar.a = 0.6;
                            decor_quads
                                .push(fill(Bounds::new(point(x, y), size(px(2.), height)), bar));
                        }
                        let foot = if lead > px(0.) { y } else { y + height - lh };
                        (point(content_x, foot), shaped)
                    });
                    widgets.push(WidgetPaint {
                        lines: wlines.clone(),
                        visible: VisibleLine {
                            line,
                            top: y - bounds.origin.y,
                            rows: 1,
                            row_height: height,
                            lifts: Arc::from([]),
                        },
                        // The widget's own box: a lead line above it is
                        // the line's, and a click there opens the source.
                        bounds: Bounds::new(
                            point(content_x + indent, y + lead),
                            size(width, (height - lead - tail_height).max(px(0.))),
                        ),
                        embed,
                        element,
                        prefix,
                        tail: tail
                            .map(|shaped| (point(content_x, y + height - tail_height), shaped)),
                    });
                    y += height;
                    line = wlines.end;
                    continue;
                }
                let spans = highlights.get(line).map(Vec::as_slice).unwrap_or(&[]);
                let code = code_runs.get(line).map(Vec::as_slice).unwrap_or(&[]);
                let shaped = shape_display(
                    window,
                    &text_style,
                    font_size,
                    lh,
                    wrap_width,
                    editor.display_for(line),
                    spans,
                    code,
                    &palette,
                    editor.line_is_rtl(line),
                );
                let rows = shaped.rows();
                let rh = shaped.row_height;
                // The first row's whole height, a picture on it included:
                // what the gutter's number, a fold's arrow and a fence's
                // flair centre on.
                let rh0 = shaped.row_h(0);
                let height = shaped.height();
                if line == scroll_line && scroll_px - lead >= height + editor.trail_of(line) {
                    scroll_px = lead + (height - shaped.row_h(rows - 1)).max(px(0.));
                    y = bounds.origin.y - scroll_px + lead;
                }
                // Each picture over its placeholder, its foot on the foot
                // of the row it is on. A click goes through it to
                // the line, landing at one end of its source and revealing
                // it, as a click on inline math does.
                for image in &shaped.display.images {
                    let start = shaped.display_point(image.display.start);
                    let (w, h) = (px(image.picture.width), px(image.picture.height));
                    let (foot, mut element) = match &image.picture.source {
                        preview::PictureSource::File(path) => (
                            y + start.y + rh,
                            gpui::img(path.clone())
                                .w(w)
                                .h(h)
                                .object_fit(gpui::ObjectFit::Contain)
                                .into_any_element(),
                        ),
                        preview::PictureSource::Url(url) => (
                            y + start.y + rh,
                            gpui::img(gpui::SharedUri::from(url.clone()))
                                .w(w)
                                .h(h)
                                .object_fit(gpui::ObjectFit::Fill)
                                .into_any_element(),
                        ),
                        // A failed remote picture's alt, set as a line of
                        // the note's own text on the row's foot.
                        preview::PictureSource::Broken(alt) => (
                            y + start.y + rh,
                            div()
                                .w(w)
                                .h(h)
                                .text_size(font_size)
                                .line_height(h)
                                .text_color(theme.tokens.text_normal)
                                .whitespace_nowrap()
                                .child(SharedString::from(alt.clone()))
                                .into_any_element(),
                        ),
                        // The reading view's `mod-empty-attachment` box.
                        preview::PictureSource::Missing(message) => (
                            y + start.y + rh,
                            div()
                                .w(w)
                                .h(h)
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(8.))
                                .bg(theme.tokens.background_modifier_hover)
                                .text_size(px(14.))
                                .text_color(theme.tokens.text_muted)
                                .child(SharedString::from(message.clone()))
                                .into_any_element(),
                        ),
                    };
                    element.layout_as_root(
                        size(AvailableSpace::Definite(w), AvailableSpace::Definite(h)),
                        window,
                        cx,
                    );
                    element.prepaint_at(point(content_x + start.x, foot - h), window, cx);
                    flair_elements.push(element);
                }
                if live {
                    let d = shaped.display.decor;
                    if d.code_block || d.frontmatter {
                        decor_quads.push(fill(
                            Bounds::new(
                                point(content_x - px(8.), y),
                                size(content_width + px(16.), height),
                            ),
                            palette.code_bg,
                        ));
                    }
                    for level in 0..d.quote_depth {
                        // The bars stand at the line's start edge.
                        let inset = px(10.) * (d.quote_depth - level) as f32;
                        let x = if shaped.is_rtl() {
                            content_x + content_width + inset - px(2.)
                        } else {
                            content_x - inset
                        };
                        let mut bar = palette.muted;
                        bar.a = 0.6;
                        decor_quads.push(fill(Bounds::new(point(x, y), size(px(2.), height)), bar));
                    }
                    if d.rule {
                        decor_quads.push(fill(
                            Bounds::new(point(content_x, y + rh / 2.), size(content_width, px(1.))),
                            palette.border,
                        ));
                    }
                    if let Ok(ix) = flairs.binary_search_by_key(&line, |f| f.line) {
                        let flair = &flairs[ix];
                        let label = flair.label.clone();
                        let payload = flair.copy.clone();
                        let entity = entity.clone();
                        let mut element = div()
                            .id(("code-flair", line))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .font_family(theme.ui_font.clone())
                            .text_size(px(theme.base_font_size * 0.8))
                            .text_color(palette.muted)
                            .cursor(CursorStyle::Arrow)
                            .hover(|s| s.bg(theme.tokens.background_secondary))
                            // The editor's own window listener runs ahead
                            // of this element and would put the caret on
                            // the fence line; Obsidian's flair leaves the
                            // caret where it was, so the mouse stops here.
                            .block_mouse_except_scroll()
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                // An empty fence copies nothing at all, the
                                // same rule the reading view's button
                                // follows -- and with nothing copied there
                                // is nothing to announce.
                                if payload.is_empty() {
                                    return;
                                }
                                cx.write_to_clipboard(ClipboardItem::new_string(payload.clone()));
                                entity.update(cx, |_, cx| {
                                    cx.emit(EditorEvent::Reported(
                                        "Copied to your clipboard".into(),
                                    ))
                                });
                            })
                            .child(label)
                            .into_any_element();
                        let measured = element.layout_as_root(
                            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
                            window,
                            cx,
                        );
                        // Obsidian's rule is `right: 6px; top: 6px` against
                        // a line box with padding of its own, which comes
                        // out very nearly centred on the fence line: its
                        // flair is 26 px tall on a 29 px line. Centring it
                        // here is that picture without the padding.
                        element.prepaint_at(
                            point(
                                content_x + content_width - measured.width - px(6.),
                                y + (rh0 - measured.height).max(px(0.)) / 2.,
                            ),
                            window,
                            cx,
                        );
                        flair_elements.push(element);
                    }
                }
                if let Some(g) = columns.gutter {
                    numbers.push(gutter::number(
                        window,
                        &palette.ui_font,
                        palette.faint,
                        g,
                        line,
                        y,
                        rh0,
                    ));
                }
                if chrome.indent_guides {
                    guide_quads.extend(line_guides(
                        &shaped,
                        editor.buf.line_text(line),
                        line,
                        editor.tab_size,
                        live,
                        active_guide.as_ref(),
                        content_x,
                        y,
                        font_size,
                        &palette,
                    ));
                }
                // The fold indicator: Obsidian's `cm-fold-indicator`, a
                // hover-revealed chevron at `left: -15px` on a heading line
                // and `-10px` on a list line, shown whenever the line is
                // folded. Mouse-down rather than click, blocking the mouse,
                // for the reason the callout chevron gives.
                if let Some(f) = foldables.iter().find(|f| f.line == line) {
                    let folded = editor.folds.is_folded(line);
                    if folded || hover_line == Some(line) {
                        let entity = entity.clone();
                        let offset = match f.kind {
                            fold::FoldKind::Heading(_) => px(15.),
                            fold::FoldKind::List => px(10.),
                        };
                        let glyph = if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        };
                        let mut element = div()
                            .id(("fold-indicator", line))
                            .size(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(CursorStyle::PointingHand)
                            .block_mouse_except_scroll()
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                entity.update(cx, |e, cx| e.toggle_fold_at(line, cx));
                            })
                            .child(crate::assets::icon(glyph, 14., palette.muted))
                            .into_any_element();
                        element.layout_as_root(
                            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
                            window,
                            cx,
                        );
                        // At the line's start edge: the right one on a
                        // right-to-left line (`inset-inline-start`).
                        let centre = if shaped.is_rtl() {
                            content_x + content_width + offset
                        } else {
                            content_x - offset
                        };
                        element.prepaint_at(
                            point(centre - px(8.), y + (rh0 - px(16.)).max(px(0.)) / 2.),
                            window,
                            cx,
                        );
                        flair_elements.push(element);
                    }
                }
                let range = editor.buf.line_range(line);
                if !matches.is_empty() {
                    // Matches touching this line, by binary search on their starts.
                    let first = matches.partition_point(|m| m.end < range.start);
                    for (ix, m) in matches.iter().enumerate().skip(first) {
                        if m.start > range.end {
                            break;
                        }
                        let s = shaped
                            .display
                            .to_display(m.start.max(range.start) - range.start);
                        let e = shaped
                            .display
                            .to_display(m.end.min(range.end) - range.start);
                        let color = if current_match == Some(ix) {
                            palette.find_current
                        } else {
                            palette.find_match
                        };
                        for (r, x0, x1) in shaped.range_boxes(s, e, content_width) {
                            if x1 > x0 {
                                decor_quads.push(fill(
                                    Bounds::new(
                                        point(content_x + x0, y + shaped.row_top(r)),
                                        size(x1 - x0, shaped.row_h(r)),
                                    ),
                                    color,
                                ));
                            }
                        }
                    }
                }
                for sel in &cursors.sels {
                    let selection = sel.range();
                    if selection.start != selection.end
                        && selection.start <= range.end
                        && selection.end > range.start
                    {
                        let s = shaped
                            .display
                            .to_display(selection.start.max(range.start) - range.start);
                        let e = shaped
                            .display
                            .to_display(selection.end.min(range.end) - range.start);
                        let boxes = shaped.range_boxes(s, e, content_width);
                        let last = boxes.last().map(|b| b.0);
                        for (r, mut x0, mut x1) in boxes {
                            // A selection running on past the line shows
                            // the newline it takes, at the line's end edge.
                            if Some(r) == last && selection.end > range.end {
                                if shaped.is_rtl() {
                                    x0 -= font_size * 0.4;
                                } else {
                                    x1 += font_size * 0.4;
                                }
                            }
                            if x1 > x0 {
                                selection_quads.push(fill(
                                    Bounds::new(
                                        point(content_x + x0, y + shaped.row_top(r)),
                                        size(x1 - x0, shaped.row_h(r)),
                                    ),
                                    palette.selection,
                                ));
                            }
                        }
                    }
                    let caret = caret_of(sel.head, head, block, in_block)
                        .filter(|caret| *caret >= range.start && *caret <= range.end);
                    if let Some(caret) = caret {
                        let (row, x) = shaped.row_and_x(caret - range.start);
                        let (x, width, color) = match block {
                            Some(_) => {
                                let next = editor.buf.next_grapheme_boundary(caret).min(range.end);
                                let (next_row, next_x) = shaped.row_and_x(next - range.start);
                                // A right-to-left character runs from the
                                // next caret leftwards.
                                let (x, width) = if next_row == row && next_x > x {
                                    (x, next_x - x)
                                } else if next_row == row && next_x < x {
                                    (next_x, x - next_x)
                                } else {
                                    (x, font_size * 0.5)
                                };
                                (x, width, palette.text.opacity(0.45))
                            }
                            // The bar stands inside the line on the side it
                            // starts from.
                            None if shaped.is_rtl() => (x - px(2.), px(2.), palette.text),
                            None => (x, px(2.), palette.text),
                        };
                        // On a row a picture made taller the caret is the
                        // text's height, at the row's foot where the text is.
                        cursor_quads.push(fill(
                            Bounds::new(
                                point(content_x + x, y + shaped.text_top(row)),
                                size(width, rh),
                            ),
                            color,
                        ));
                        if sel.head == head {
                            cursor_top = y;
                        }
                    }
                }
                lines.push((
                    VisibleLine {
                        line,
                        top: y - bounds.origin.y,
                        rows,
                        row_height: rh,
                        lifts: shaped.lifts.clone(),
                    },
                    shaped,
                ));
                y += height;
                line += 1;
            }
            editor.table_rows.extend(measured_rows);
            for w in &widgets {
                let height = w.visible.row_height;
                let previous = editor.widget_heights.insert(w.lines.start, height);
                // Whatever the reveal that got us here was computed from
                // has to be what the measurement is checked against, or the
                // first jump over a widget never gets its correction: a
                // widget nothing had measured yet was estimated by
                // `height_of` at one line each, and a table or a code fence
                // is nothing like that tall. A widget that grew later -- an
                // image that has just loaded -- is the same case with a real
                // previous height.
                let estimate = previous.unwrap_or(editor.layout.line_height * w.lines.len() as f32);
                if estimate != height && !editor.scrolled_away {
                    editor.pending_reveal = true;
                }
                // One the scroll went right over, on its way to a line
                // above it: the view is out by the whole difference, and is
                // put right once this frame's scroll is written back.
                if w.lines.start != scroll_line
                    && entered_above.is_some_and(|top| w.lines.start < top)
                {
                    scroll_fix += height - estimate;
                }
            }
            // The remote pictures this frame's lines had no size for, asked
            // of gpui's image cache -- the same one `img()` draws from, which
            // fetches a picture the first time and draws this view again
            // when it arrives. One that has arrived is sized, and its line
            // is shaped around it from the next frame.
            let wanted: Vec<String> = editor.remote_wanted.borrow_mut().drain(..).collect();
            let mut settled = false;
            for url in wanted {
                let resource = gpui::Resource::Uri(gpui::SharedUri::from(url.clone()));
                match window.use_asset::<gpui::ImgResourceLoader>(&resource, cx) {
                    Some(Ok(image)) => {
                        let s = image.size(0);
                        editor
                            .remote_sizes
                            .borrow_mut()
                            .insert(url, (s.width.0 as f32, s.height.0 as f32));
                        settled = true;
                    }
                    Some(Err(_)) => {
                        crate::remote::record_failure(&url);
                        editor.remote_failed.borrow_mut().insert(url);
                        settled = true;
                    }
                    None => {}
                }
            }
            if settled {
                cx.notify();
            }
            let cursor_line_ix = editor.cursor().line;
            let cursor_line = lines
                .iter()
                .any(|(v, _)| v.line == cursor_line_ix)
                .then(|| {
                    // The input handler needs the cursor line's layout between
                    // frames; shaping it again hits GPUI's per-frame layout cache.
                    Arc::new(shape_display(
                        window,
                        &text_style,
                        font_size,
                        lh,
                        wrap_width,
                        editor.display_for(cursor_line_ix),
                        highlights
                            .get(cursor_line_ix)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]),
                        code_runs
                            .get(cursor_line_ix)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]),
                        &palette,
                        editor.line_is_rtl(cursor_line_ix),
                    ))
                });
            // The caret is in the inline title while that is open, and a
            // document caret drawn as well would be a second one. In the off
            // half of its blink there is none to draw.
            if !focused || editor.title_edit.is_some() || !caret_on {
                cursor_quads.clear();
            }
            // The footer under the last line: laid out whenever the end of
            // the note was reached, on screen or just under it, so its
            // height is known to the scroll maths before it is scrolled to.
            let mut footer = None;
            editor.footer_hit.set(None);
            if line >= count {
                if let Some(build) = editor.footer.clone() {
                    match build(f32::from(column_width), window, cx) {
                        Some(mut element) => {
                            let measured = element.layout_as_root(
                                size(
                                    AvailableSpace::Definite(column_width),
                                    AvailableSpace::MinContent,
                                ),
                                window,
                                cx,
                            );
                            if measured.height < editor.footer_height {
                                editor.footer_shrank = true;
                            }
                            editor.footer_height = measured.height;
                            element.prepaint_at(point(column_x, y), window, cx);
                            editor
                                .footer_hit
                                .set(Some(Bounds::new(point(column_x, y), measured)));
                            y += measured.height;
                            footer = Some(element);
                        }
                        None => {
                            if editor.footer_height > px(0.) {
                                editor.footer_shrank = true;
                            }
                            editor.footer_height = px(0.);
                        }
                    }
                }
            }
            let fits = scroll_line == 0
                && scroll_px == px(0.)
                && line >= count
                && y <= bounds.bottom_left().y;
            let track = Bounds::new(
                point(
                    bounds.bottom_right().x - px(SCROLLBAR_WIDTH),
                    bounds.origin.y,
                ),
                size(px(SCROLLBAR_WIDTH), bounds.size.height),
            );
            // The part of the first line scrolled off the top moves the
            // thumb between lines, so it does not step. Line 0's extent
            // includes the header.
            let first = lines
                .first()
                .filter(|(v, _)| v.line == scroll_line)
                .map(|(v, _)| v.height() + lead)
                .or_else(|| {
                    widgets
                        .first()
                        .filter(|w| w.visible.line == scroll_line)
                        .map(|w| w.bounds.size.height + lead)
                })
                .filter(|height| *height > px(0.))
                .map_or(scroll_line as f32, |height| {
                    scroll_line as f32 + (scroll_px / height).clamp(0., 1.)
                });
            let last_top = editor.last_top_line(window);
            let scrollbar = Scrollbar::layout(track, count, first, last_top, fits);
            Prepaint {
                lines,
                hitbox,
                widgets,
                flairs: flair_elements,
                header,
                footer,
                decor: decor_quads,
                numbers,
                guides: guide_quads,
                line_height: lh,
                font_size,
                text_style,
                wrap_width,
                content_x,
                selection: selection_quads,
                cursors: cursor_quads,
                cursor_line,
                cursor_top,
                scroll_px,
                scroll_fix,
                scrollbar,
                thumb_dragging,
                prepaint_ms: started.elapsed().as_secs_f64() * 1000.0,
            }
        })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let line_height = prepaint.line_height;
        let content_x = prepaint.content_x;
        let font_size = prepaint.font_size;
        let palette = self.editor.read(cx).palette.clone();
        let text_color = palette.text;
        let text_font = window.text_style().font();
        let spell_lines = self.editor.read(cx).spelling.lines.clone();
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for quad in prepaint.decor.drain(..) {
                window.paint_quad(quad);
            }
            if let Some(header) = prepaint.header.as_mut() {
                header.paint(window, cx);
            }
            gutter::paint_numbers(&prepaint.numbers, window, cx);
            for quad in prepaint.selection.drain(..) {
                window.paint_quad(quad);
            }
            // Run backgrounds (code, highlights) are a pass of their own,
            // under the guides.
            for (visible, shaped) in prepaint.lines.iter() {
                let origin = point(content_x, bounds.origin.y + visible.top);
                if let Some(rtl) = &shaped.rtl {
                    for (r, row) in rtl.rows.iter().enumerate() {
                        let at = rtl_row_origin(origin, rtl, r, shaped.text_top(r));
                        let _ = row.line.paint_background(
                            at,
                            visible.row_height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                    continue;
                }
                for (at, height, band) in shaped.text_bands(origin, px(0.)) {
                    in_band(window, band, |window| {
                        let _ = shaped.line.paint_background(
                            at,
                            height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    });
                }
            }
            for quad in prepaint.guides.drain(..) {
                window.paint_quad(quad);
            }
            for (visible, shaped) in prepaint.lines.iter() {
                // Each row's text is lowered under a picture that made the
                // row taller ([`Shaped::text_top`]): the text, its formulas,
                // scripts, boxes and underlines alike, which place
                // themselves by `display_point` from the line's top.
                let origin = point(content_x, bounds.origin.y + visible.top);
                match &shaped.rtl {
                    Some(rtl) => {
                        for (r, row) in rtl.rows.iter().enumerate() {
                            let at = rtl_row_origin(origin, rtl, r, shaped.text_top(r));
                            let _ = row.line.paint(
                                at,
                                visible.row_height,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                        }
                    }
                    None => {
                        let gap = visible.row_height / 2.;
                        for (at, height, band) in shaped.text_bands(origin, gap) {
                            in_band(window, band, |window| {
                                let _ = shaped.line.paint(
                                    at,
                                    height,
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        }
                    }
                }
                // Inline formulas over their placeholders, on the text
                // baseline and centred in the placeholder's slack, in the
                // text colour: rendered math is not markup.
                for m in &shaped.display.math {
                    let Ok(formula) = scoria_math::typeset(&m.tex, m.block) else {
                        continue;
                    };
                    let em = font_size * shaped.display.scale;
                    let rh = visible.row_height;
                    let layout = &shaped.line.unwrapped_layout;
                    let start = shaped.display_point(m.display.start);
                    let width = crate::math::width_px(&formula, em);
                    let end = shaped.display_point(m.display.end);
                    // On a right-to-left line the placeholder's start is
                    // its right edge.
                    let (start, end_x) = if end.y != start.y {
                        (start, start.x + width)
                    } else if end.x < start.x {
                        (end, start.x)
                    } else {
                        (start, end.x)
                    };
                    let slack = (end_x - start.x - width).max(px(0.));
                    let baseline = point(
                        origin.x + start.x + slack / 2.,
                        origin.y
                            + start.y
                            + (rh - layout.ascent - layout.descent) / 2.
                            + layout.ascent,
                    );
                    crate::math::paint(&formula, baseline, em, text_color, window);
                }
                // Scripted runs of inline HTML over their placeholders, at
                // their own size, raised or lowered from the text baseline.
                for html in &shaped.display.html {
                    for sc in &html.scripts {
                        let at = html.display.start + sc.display.start;
                        let start = shaped.display_point(at);
                        let end = shaped.display_point(html.display.start + sc.display.end);
                        // On a right-to-left line the placeholder's start is
                        // its right edge.
                        let (start, slot) = if end.y != start.y {
                            (start, px(0.))
                        } else if end.x < start.x {
                            (end, start.x - end.x)
                        } else {
                            (start, end.x - start.x)
                        };
                        let em = font_size * shaped.display.scale;
                        let (own, rise) = sc.script.at(f32::from(em));
                        let layout = &shaped.line.unwrapped_layout;
                        let rh = visible.row_height;
                        let baseline = origin.y
                            + start.y
                            + (rh - layout.ascent - layout.descent) / 2.
                            + layout.ascent
                            - px(rise);
                        let mut run = TextRun {
                            len: sc.text.len(),
                            font: text_font.clone(),
                            color: text_color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        if shaped.display.scale > 1.0 {
                            run.font.weight = FontWeight::BOLD;
                            run.color = palette.accent;
                        }
                        style_html_run(&mut run, sc.style, &palette);
                        crate::math::paint_script_run(
                            &SharedString::from(sc.text.clone()),
                            run,
                            px(own),
                            point(origin.x + start.x, baseline),
                            slot,
                            window,
                            cx,
                        );
                    }
                }
                paint_task_boxes(
                    shaped,
                    origin,
                    font_size * shaped.display.scale,
                    &palette,
                    window,
                );
                if let Some(misspelled) = spell_lines.get(visible.line) {
                    let rtl_boxes = |s: usize, e: usize| shaped.range_boxes(s, e, px(0.));
                    crate::spellcheck::paint_line(
                        misspelled,
                        &shaped.display,
                        &shaped.line,
                        shaped
                            .is_rtl()
                            .then_some(&rtl_boxes as &crate::spellcheck::RowBoxes<'_>),
                        origin,
                        visible.row_height,
                        &|row| shaped.text_top(row),
                        window,
                    );
                }
            }
            for w in prepaint.widgets.iter_mut() {
                for (origin, shaped) in w.prefix.iter().chain(w.tail.iter()) {
                    // A heading's words stand on a heading's row.
                    let row = shaped.row_height.max(line_height);
                    let _ = shaped
                        .line
                        .paint(*origin, row, TextAlign::Left, None, window, cx);
                    paint_task_boxes(shaped, *origin, font_size, &palette, window);
                }
                w.element.paint(window, cx);
            }
            if let Some(footer) = prepaint.footer.as_mut() {
                footer.paint(window, cx);
            }
            // Over the lines: a flair sits on its fence line's text.
            for flair in prepaint.flairs.iter_mut() {
                flair.paint(window, cx);
            }
            for cursor in prepaint.cursors.drain(..) {
                window.paint_quad(cursor);
            }
            if let Some(bar) = prepaint.scrollbar {
                let mut color = self.editor.read(cx).palette.muted;
                color.a = if prepaint.thumb_dragging { 0.6 } else { 0.35 };
                window.paint_quad(fill(bar.thumb, color).corner_radii(px(3.)));
            }
        });

        let editor = self.editor.clone();
        let hitbox = prepaint.hitbox.clone();
        let footer_hit = self.editor.read(cx).footer_hit.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                return;
            }
            // The footer's rows take their own presses, right clicks too.
            if footer_hit
                .get()
                .is_some_and(|b| b.contains(&event.position))
            {
                return;
            }
            match event.button {
                MouseButton::Left => {
                    editor.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
                }
                MouseButton::Right => {
                    // The right click is the editor's: a rendered block's
                    // `InteractiveText` takes a mouse down of any button
                    // and would follow its link on the mouse up, which is
                    // not what a right click does anywhere.
                    cx.stop_propagation();
                    editor.update(cx, |editor, cx| editor.right_mouse_down(event, window, cx));
                }
                _ => {}
            }
        });
        let editor = self.editor.clone();
        let hover_box = prepaint.hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            if event.pressed_button == Some(MouseButton::Left) {
                editor.update(cx, |editor, cx| {
                    editor.mouse_drag(event.position, window, cx)
                });
            } else if event.pressed_button.is_none() {
                let over = hover_box.is_hovered(window);
                editor.update(cx, |editor, cx| {
                    editor.hover_at(event.position, over, event.modifiers, window, cx)
                });
            }
        });
        let editor = self.editor.clone();
        let entity_for_drop = self.editor.clone();
        let drop_box = prepaint.hitbox.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            // Files let go over the text. gpui's own `on_drop` asks whether
            // the element is hovered, which it never is after a keystroke
            // (a platform drop does not count as pointer input), so the
            // drop is caught here by the bounds instead.
            if phase == DispatchPhase::Bubble
                && cx.has_active_drag()
                && drop_box.bounds.contains(&event.position)
            {
                let dropped = editor.update(cx, |editor, _| editor.drop_hover.take());
                if let Some(paths) = dropped {
                    cx.stop_active_drag(window);
                    editor.update(cx, |editor, cx| {
                        editor.drop_paths(paths, event.position, window, cx)
                    });
                    cx.stop_propagation();
                    return;
                }
            }
            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                editor.update(cx, |editor, cx| {
                    let new_tab = crate::keys::mod_held(&event.modifiers);
                    editor.widget_link_released(event.position, new_tab, cx);
                    editor.dragging = false;
                    if editor.thumb_drag.take().is_some() {
                        cx.notify();
                    }
                    // A handle let go anywhere ends its drag, and the line moves
                    // to the gap the bar was last on: the release need not be
                    // over the table.
                    if let Some(drag) = editor.table_drag.take() {
                        cx.notify();
                        if let Some((index, after)) = drag.target {
                            let entity = entity_for_drop.clone();
                            window.defer(cx, move |_, cx| {
                                entity.update(cx, |editor, cx| {
                                    editor.move_table_line(
                                        drag.table,
                                        drag.axis,
                                        drag.from,
                                        index + usize::from(after),
                                        cx,
                                    )
                                });
                            });
                        }
                    }
                });
            }
        });
        let editor = self.editor.clone();
        let hitbox = prepaint.hitbox.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            // `should_handle_scroll` rather than `is_hovered`: a wheel event
            // is not an interaction with what is directly under the pointer.
            if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                let delta = event.delta.pixel_delta(line_height).y;
                editor.update(cx, |editor, cx| editor.scroll_by(-delta, window, cx));
            }
        });

        let mut visible: Vec<VisibleLine> = prepaint
            .lines
            .iter()
            .map(|(v, _)| v.clone())
            .chain(prepaint.widgets.iter().map(|w| w.visible.clone()))
            .collect();
        visible.sort_by_key(|v| v.line);
        let layout = Layout {
            bounds,
            widgets: prepaint
                .widgets
                .iter()
                .map(|w| WidgetBox {
                    lines: w.lines.clone(),
                    bounds: w.bounds,
                    embed: w.embed,
                })
                .collect(),
            line_height,
            font_size: prepaint.font_size,
            text_style: Some(prepaint.text_style.clone()),
            wrap_width: prepaint.wrap_width,
            content_x,
            visible,
            cursor_line: prepaint.cursor_line.take(),
            cursor_top: prepaint.cursor_top,
            scrollbar: prepaint.scrollbar,
            prepaint_ms: prepaint.prepaint_ms,
        };
        let scroll_px = prepaint.scroll_px;
        let scroll_fix = prepaint.scroll_fix;
        self.editor.update(cx, |editor, cx| {
            editor.frame_samples.add(layout.prepaint_ms);
            editor.layout = layout;
            editor.scroll_px = scroll_px;
            if scroll_fix != px(0.) {
                editor.scroll_px += scroll_fix;
                editor.normalize_scroll(window);
                let id = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(id));
            }
            if editor.pending_reveal {
                editor.pending_reveal = false;
                editor.reveal_cursor(window);
                // A notify during paint is dropped; ask for the next frame.
                let id = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(id));
            }
            // A footer that shrank or went away can leave the view scrolled
            // past the note's new end: it is pulled back, as a scroll is.
            if std::mem::take(&mut editor.footer_shrank) {
                editor.clamp_scroll_end(window);
                let id = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(id));
            }
        });
    }
}

/// Where `editor:context-menu` puts the menu's top-left corner for a caret
/// at `left` on a line box from `top` to `bottom`. Obsidian 1.15.0 opened
/// it 1 to 2 px right of and below the caret's left and its line's middle
/// (not under the line), which over the five readings of
/// `tools/obsidian-probe/results/2026-11-09-app-window-commands.json` is
/// that point a pixel on, rounded up; 1.15.1's three more readings on
/// 2026-11-16 (`focus-random-menu.mjs`) agree. When the menu has no room
/// below or to the right it turns over this point, which the menu's own
/// drawing sees to (`file_menu::render`).
fn caret_menu_point(left: f32, top: f32, bottom: f32) -> (f32, f32) {
    let middle = (top + bottom) / 2.;
    ((left + 1.).ceil(), (middle + 1.).ceil())
}

/// The inline title of the note `name` opened as a field with all of its
/// text selected, or `None` when there is no title to open: `showInlineTitle`
/// off, a file that is not a note, or a fixed title (a canvas card's, which
/// nothing typed may rename).
fn selected_title_field(
    fixed_title: Option<&str>,
    show_inline_title: bool,
    name: &str,
) -> Option<inline_field::Editing> {
    if fixed_title.is_some() {
        return None;
    }
    crate::reading::view::shown_title(show_inline_title, Some(name))
        .map(inline_field::Editing::selected)
}

/// Where the top of a row now at `top` goes in a view `view` tall for the
/// least scroll that shows it; `None` when it is on screen already. A row
/// taller than the view is, as long as any of it shows.
fn least_reveal(top: Pixels, height: Pixels, view: Pixels) -> Option<Pixels> {
    if height > view {
        (top + height <= px(0.) || top >= view).then_some(px(0.))
    } else if top < px(0.) {
        Some(px(0.))
    } else {
        (top + height > view).then_some(view - height)
    }
}

/// The top and height, under the table's top, of the row that source line
/// `line` of a table is drawn in. `rows` are its rows as last laid out, the
/// header first; the delimiter line is drawn as nothing and counts as the
/// header's. A line past the rows (one just added) is taken for the last;
/// with no rows known, every line is one `line_height`.
fn table_row_box(rows: &[(Pixels, Pixels)], line: usize, line_height: Pixels) -> (Pixels, Pixels) {
    let row = line.saturating_sub(1);
    rows.get(row)
        .or(rows.last())
        .copied()
        .unwrap_or((line_height * line as f32, line_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press on a rendered block's link is followed once: by the text's
    /// own click where the block was not redrawn under the press, and by
    /// the editor's release where writing the open field moved it.
    #[test]
    fn a_widget_link_press_is_followed_once() {
        let at = gpui::point(px(100.), px(50.));
        let press = |moved| WidgetLinkPress {
            at,
            target: LinkTarget::Tag("tag".into()),
            moved,
            followed: false,
        };
        // Nothing was written: the release leaves it to the text's click.
        let mut p = press(false);
        assert!(!p.release(at));
        assert!(p.click(at));
        // The field's write redrew the block: the release follows, and a
        // click that arrives all the same does not follow again.
        let mut p = press(true);
        assert!(p.release(gpui::point(px(102.), px(49.))));
        assert!(!p.click(at));
        assert!(!p.release(at));
        // The text's click first: the release has nothing left.
        let mut p = press(true);
        assert!(p.click(at));
        assert!(!p.release(at));
        // Let go off the link: nothing is followed, then or later.
        let mut p = press(true);
        assert!(!p.release(gpui::point(px(140.), px(50.))));
        assert!(!p.release(at));
    }

    /// A mouse move that arrives after the note was replaced by a shorter
    /// one and before the next paint is resolved against the last frame's
    /// lines: a line the note no longer has is no hit, where shaping it
    /// was an index out of bounds in `TextBuffer::line_range`.
    #[test]
    fn a_point_on_a_line_the_note_no_longer_has_is_no_hit() {
        let line = |line: usize| VisibleLine {
            line,
            top: px(20.) * line as f32,
            rows: 2,
            row_height: px(10.),
            lifts: Arc::from([]),
        };
        let painted: Vec<VisibleLine> = (0..6).map(line).collect();
        // As painted: line 4's second row, and the rows above and below.
        let on =
            |y: f32, lines| hit_row(&painted, px(y), lines).map(|(v, row, on)| (v.line, row, on));
        assert_eq!(on(95., 6), Some((4, 1, true)));
        assert_eq!(on(-5., 6), Some((0, 0, false)));
        assert_eq!(on(500., 6), Some((5, 1, false)));
        // The note is three lines now: its own lines still hit, the lines
        // it lost do not, on them or below them.
        assert_eq!(on(45., 3), Some((2, 0, true)));
        assert_eq!(on(95., 3), None);
        assert_eq!(on(500., 3), None);
        // Nothing painted, and a line painted with no rows.
        assert_eq!(hit_row(&[], px(5.), 3).map(|h| h.1), None);
        let flat = [VisibleLine { rows: 0, ..line(0) }];
        assert_eq!(hit_row(&flat, px(50.), 1).map(|h| h.1), Some(0));
    }

    /// In Vim's visual block mode only the moving corner shows a cursor:
    /// the block's other lines had one each, on the character after the
    /// block.
    #[test]
    fn a_block_shows_one_cursor() {
        // The primary selection's caret is Vim's.
        assert_eq!(caret_of(4, 4, Some(3), true), Some(3));
        assert_eq!(caret_of(4, 4, Some(3), false), Some(3));
        // Another line of the block has none.
        assert_eq!(caret_of(12, 4, Some(3), true), None);
        // Out of block mode every cursor is drawn at its head, as it was.
        assert_eq!(caret_of(12, 4, Some(3), false), Some(12));
        assert_eq!(caret_of(12, 4, None, false), Some(12));
        assert_eq!(caret_of(4, 4, None, false), Some(4));
    }

    /// The selection `edit-link-tag.json` records for each shape (`s02`),
    /// and the ones a destination can be written in.
    #[test]
    fn a_bare_address_gets_the_scheme_obsidian_gives_it() {
        for (text, address) in [
            ("https://e.com/x", "https://e.com/x"),
            ("<https://e.com/x>", "https://e.com/x"),
            ("www.e.com", "https://www.e.com"),
            ("<a@e.com>", "mailto:a@e.com"),
            ("<mailto:a@e.com>", "mailto:a@e.com"),
        ] {
            assert_eq!(bare_address(text), address);
        }
    }

    #[test]
    fn edit_link_and_edit_tag_select_what_one_would_retype() {
        use HighlightKind as K;
        for (kind, source, selected) in [
            (K::Wikilink, "[[Target]]", "Target"),
            (K::Wikilink, "[[Target|shown text]]", "Target|shown text"),
            (K::Wikilink, "[[Target#Part]]", "Target#Part"),
            (K::Embed, "![[Target]]", "Target"),
            (K::Link, "[label](Target.md)", "Target.md"),
            (
                K::Link,
                "[site](https://example.com/)",
                "https://example.com/",
            ),
            (K::Link, "[a](b_(c).md \"title\")", "b_(c).md"),
            (K::Link, "[a](b_(c))", "b_(c)"),
            (K::Link, "[a]( <my é note.md> )", "my é note.md"),
            (K::Link, "[a]()", ""),
            (K::Url, "https://example.com/", "https://example.com/"),
            (K::Url, "<https://example.com/>", "https://example.com/"),
            (K::Tag, "#probe", "probe"),
            (K::Tag, "#area/sub", "area/sub"),
        ] {
            let part = edited_part(kind, source).expect(source);
            assert_eq!(&source[part], selected, "{source}");
        }
        // What a click opens and the menu copies is the same part.
        for (source, dest) in [
            ("[p](https://e.com/a_(b))", "https://e.com/a_(b)"),
            ("[s](<https://e.com/a b>)", "https://e.com/a b"),
            ("[t](https://e.com/t \"A (b) title\")", "https://e.com/t"),
        ] {
            assert_eq!(&source[edited_part(K::Link, source).unwrap()], dest);
        }
        assert_eq!(edited_part(K::Link, "[text][reference]"), None);
        assert_eq!(edited_part(K::Strong, "**bold**"), None);
    }

    /// Which label a reference link looks up, and where a definition's
    /// address stands in its line (`link-places.mjs` `p03`).
    #[test]
    fn a_reference_link_names_its_label_and_a_definition_its_address() {
        assert_eq!(reference_label("[full][r]"), Some("r"));
        assert_eq!(reference_label("[r][]"), Some("r"));
        assert_eq!(reference_label("![alt][pic]"), Some("pic"));
        assert_eq!(reference_label("[r]"), None, "a shortcut is text");
        assert_eq!(reference_label("[a](b)"), None);
        for (line, dest) in [
            (
                "[r]: https://example.invalid/reference \"T\"",
                "https://example.invalid/reference",
            ),
            ("[n]: Other.md", "Other.md"),
            (
                "  [m]: <mailto:a@example.invalid>",
                "mailto:a@example.invalid",
            ),
        ] {
            assert_eq!(&line[definition_address(line).unwrap()], dest);
        }
        assert_eq!(definition_address("[x]: "), None);
        assert_eq!(definition_address("see [x]: y"), None);
        assert_eq!(definition_address("plain"), None);
    }

    /// A line is a definition where the note's own parse says so: one that
    /// only looks like it, in a code block or after a paragraph's text, is
    /// no link, so a click on it opens nothing.
    #[test]
    fn a_line_that_only_looks_like_a_definition_is_no_link() {
        let doc = "Refs [a][r].\n\n```\n[code]: Other.md\n```\n\npara text\n[lazy]: Other.md\n\n[r]: https://example.invalid/r \"T\"\n[n]: Other.md\n";
        let line = |written: &str| {
            let start = doc.find(written).unwrap();
            start..start + written.len()
        };
        for written in ["[r]: https://example.invalid/r \"T\"", "[n]: Other.md"] {
            assert!(defines_a_reference(doc, line(written)), "{written}");
        }
        for written in [
            "[code]: Other.md",
            "[lazy]: Other.md",
            "Refs [a][r].",
            "```",
        ] {
            // Each reads as a definition, or as nothing, on its own.
            assert!(!defines_a_reference(doc, line(written)), "{written}");
        }
        assert!(definition_address("[code]: Other.md").is_some());
    }

    /// A new note opens with its inline title focused and selected for
    /// typing over (Obsidian 1.15.1, [[Specification#Which tab a new note
    /// opens in]]): the basename without `.md`, all of it selected, so the
    /// first key typed replaces `Untitled`. With the inline title off, or
    /// over a canvas card's fixed title, there is nothing to open, and the
    /// workspace goes to the view header's title instead.
    #[test]
    fn a_new_notes_title_opens_with_all_of_its_name_selected() {
        let edit = selected_title_field(None, true, "Notes/Untitled 2.md")
            .expect("a note with the inline title on has a title to open");
        assert_eq!(edit.field.text(), "Untitled 2");
        assert_eq!(edit.field.selection(), 0.."Untitled 2".len());
        assert!(edit.marked.is_none());

        assert!(selected_title_field(None, false, "Untitled.md").is_none());
        assert!(selected_title_field(Some("Untitled"), true, "Untitled.md").is_none());
        assert!(selected_title_field(None, true, "Board.canvas").is_none());
    }

    /// A Live Preview line grows to exactly the height of its tallest
    /// picture, which stands on the row's foot, not to the picture plus the
    /// room under the baseline; a picture shorter than the row grows
    /// nothing. Obsidian 1.15.1: a 60 px picture in a 24 px paragraph line
    /// makes it 60, a 100 x 50 one in an `##` line (28.07 px) makes it 50,
    /// a 20 x 10 one leaves the line 24.
    #[test]
    fn a_live_preview_line_is_as_tall_as_its_tallest_picture() {
        assert_eq!(row_lifts(24., 1, [(0, 60.)]), [36.]);
        assert_eq!(row_lifts(24., 1, [(0, 10.), (0, 60.), (0, 50.)]), [36.]);
        assert_eq!(row_lifts(28., 1, [(0, 50.)]), [22.]);
        assert_eq!(row_lifts(24., 1, [(0, 10.)]), [0.]);
        assert_eq!(row_lifts(24., 1, []), [0.]);
    }

    /// Only the wrapped row a picture is on grows, each to its own tallest
    /// picture; the line's other rows keep the text's height. Obsidian
    /// 1.15.1, a 700 px paragraph line: words, a 120 x 60 picture on the
    /// third row, words, makes rows of 24, 24, 60, 24, 24 and 24 (180 in
    /// all), and a 60 px picture on the first row and a 100 x 50 one
    /// starting the fourth makes 60, 24, 24, 50, 24, 24 (206).
    #[test]
    fn only_the_wrapped_row_a_picture_is_on_grows() {
        let lifts = row_lifts(24., 6, [(2, 60.)]);
        assert_eq!(lifts, [0., 0., 36., 0., 0., 0.]);
        let lifts: Vec<Pixels> = lifts.into_iter().map(px).collect();
        assert_eq!(row_top(px(24.), &lifts, 6), px(180.));
        assert_eq!(row_top(px(24.), &lifts, 2), px(48.));
        assert_eq!(row_top(px(24.), &lifts, 3), px(108.));
        let two: Vec<Pixels> = row_lifts(24., 6, [(0, 60.), (3, 50.)])
            .into_iter()
            .map(px)
            .collect();
        assert_eq!(row_top(px(24.), &two, 6), px(206.));
        // A picture's row past the line's last (a stale layout) grows nothing.
        assert_eq!(row_lifts(24., 2, [(5, 60.)]), [0., 0.]);
        // Where a point falls: the tall row takes all 60 px of itself.
        assert_eq!(row_at(px(24.), &lifts, 6, px(47.)), 1);
        assert_eq!(row_at(px(24.), &lifts, 6, px(48.)), 2);
        assert_eq!(row_at(px(24.), &lifts, 6, px(107.)), 2);
        assert_eq!(row_at(px(24.), &lifts, 6, px(108.)), 3);
        assert_eq!(row_at(px(24.), &lifts, 6, px(500.)), 5);
        // The painted line answers the same: a click on the tall row's
        // picture, above its words, is on that row; the text of the row
        // under it starts 108 px down.
        let painted = [VisibleLine {
            line: 0,
            top: px(0.),
            rows: 6,
            row_height: px(24.),
            lifts: lifts.into(),
        }];
        assert_eq!(painted[0].height(), px(180.));
        // 60 px is the tall row's picture, which a uniform 24 px pitch
        // would put on row 2 as well; 100 px is still its picture (the old
        // pitch put it on row 4) and 175 px is the last row (row 7, past
        // the end, at the old pitch).
        assert_eq!(hit_row(&painted, px(60.), 1).map(|h| h.1), Some(2));
        assert_eq!(hit_row(&painted, px(100.), 1).map(|h| h.1), Some(2));
        assert_eq!(hit_row(&painted, px(110.), 1).map(|h| h.1), Some(3));
        assert_eq!(
            hit_row(&painted, px(175.), 1).map(|h| (h.1, h.2)),
            Some((5, true))
        );
        assert_eq!(painted[0].text_top(2), px(84.));
        assert_eq!(painted[0].text_top(3), px(108.));
    }

    /// A line whose rows differ is painted once per row: each pass from
    /// an origin that puts its own row's text at the row's text top, gpui
    /// spacing the rows `rh + 2 * gap` apart, and clipped to that row's
    /// text plus `gap` either side -- which reaches neither the row above
    /// nor the row below as that pass paints them. Even rows, and a single
    /// row, are one pass with no clip.
    #[test]
    fn a_line_with_a_tall_row_is_painted_one_row_at_a_time() {
        let o = point(px(100.), px(1000.));
        let (rh, gap) = (px(24.), px(12.));
        let lifts = [px(0.), px(0.), px(36.), px(0.)];
        let passes = text_passes(o, rh, &lifts, 4, gap);
        assert_eq!(passes.len(), 4);
        // Text tops: 0, 24, 84 (under the 60 px picture's top at 48), 108.
        for (r, text_top) in [0., 24., 84., 108.].into_iter().enumerate() {
            let (at, height, band) = passes[r];
            let band = band.expect("a band per row");
            assert_eq!(height, px(48.));
            // Row r of the pass is centred in its 48 px: its text's top is
            // `gap` below the row's top in the pass.
            assert_eq!(at.y + height * r as f32 + gap, o.y + px(text_top));
            assert_eq!(band.top(), o.y + px(text_top) - gap);
            assert_eq!(band.bottom(), o.y + px(text_top) + rh + gap);
            // The rows this pass did not want: their text ends `gap` above
            // the band and starts `gap` below it.
            if r > 0 {
                let above = at.y + height * (r - 1) as f32 + gap + rh;
                assert_eq!(band.top() - above, gap);
            }
            let below = at.y + height * (r + 1) as f32 + gap;
            assert_eq!(below - band.bottom(), gap);
        }
        // The background pass asks for no gap: the row's own height.
        let back = text_passes(o, rh, &lifts, 4, px(0.));
        assert_eq!(back[2].1, rh);
        assert_eq!(
            back[2].2.map(|b| (b.top(), b.size.height)),
            Some((px(1084.), rh))
        );
        // Even rows and one row: one pass, unclipped.
        assert_eq!(text_passes(o, rh, &[], 4, gap), vec![(o, rh, None)]);
        assert_eq!(
            text_passes(o, rh, &[px(36.)], 1, gap),
            vec![(point(px(100.), px(1036.)), rh, None)]
        );
        // A band off the screen is not painted.
        let shown = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(1050.)));
        let shown_rows: Vec<bool> = passes
            .iter()
            .map(|p| band_shown(shown, p.2.unwrap()))
            .collect();
        assert_eq!(shown_rows, [true, true, false, false]);
    }

    /// Another text's spans can end inside a character of this line's; the
    /// runs given to the text system never do.
    #[test]
    fn runs_end_on_character_boundaries_inside_the_text() {
        let style = TextStyle::default();
        let text = "a \u{2014} b";
        // The dash is bytes 2..5: one run ends inside it, the last overruns.
        let mut runs = vec![style.to_run(3), style.to_run(1), style.to_run(9)];
        fit_runs(&mut runs, text);
        let lens: Vec<usize> = runs.iter().map(|r| r.len).collect();
        assert_eq!(lens, vec![2, 5]);
        let mut at = 0;
        for len in lens {
            at += len;
            assert!(text.is_char_boundary(at));
        }
        // Runs that fit are left alone, and a line is never left without one.
        let mut runs = vec![style.to_run(2), style.to_run(3), style.to_run(2)];
        fit_runs(&mut runs, text);
        assert_eq!(
            runs.iter().map(|r| r.len).collect::<Vec<_>>(),
            vec![2, 3, 2]
        );
        let mut runs = vec![style.to_run(4)];
        fit_runs(&mut runs, "");
        assert_eq!(runs.iter().map(|r| r.len).collect::<Vec<_>>(), vec![0]);
    }

    /// The probe's five carets (`coordsAtPos` left, top and bottom) and the
    /// menu corner each gave, Live Preview and Source mode alike.
    #[test]
    fn a_row_is_revealed_by_the_least_scroll_and_only_from_off_screen() {
        let at = |top: f32, height: f32| least_reveal(px(top), px(height), px(500.));
        assert_eq!(at(0., 30.), None);
        assert_eq!(at(470., 30.), None);
        assert_eq!(at(471., 30.), Some(px(470.)));
        assert_eq!(at(9000., 30.), Some(px(470.)));
        assert_eq!(at(-1., 30.), Some(px(0.)));
        // Taller than the view: any of it showing is on screen.
        assert_eq!(at(-200., 800.), None);
        assert_eq!(at(499., 800.), None);
        assert_eq!(at(-800., 800.), Some(px(0.)));
        assert_eq!(at(500., 800.), Some(px(0.)));
    }

    /// The caret of a cell in a table taller than the view is on its own
    /// row: taken under the whole table's height, every reveal ended at the
    /// table's foot.
    #[test]
    fn a_caret_in_a_tall_table_is_on_its_row_not_at_the_tables_foot() {
        // A header and 300 rows of 32 px, scrolled 3200 px in, 500 px seen.
        let rows: Vec<(Pixels, Pixels)> = (0..301).map(|i| (px(32. * i as f32), px(32.))).collect();
        let reveal = |line: usize| {
            let (top, height) = table_row_box(&rows, line, px(24.));
            least_reveal(top - px(3200.), height, px(500.))
        };
        // Source lines: 0 the header, 1 the delimiter, 2 the first row.
        assert_eq!(table_row_box(&rows, 0, px(24.)).0, px(0.));
        assert_eq!(table_row_box(&rows, 1, px(24.)).0, px(0.));
        assert_eq!(table_row_box(&rows, 2, px(24.)).0, px(32.));
        assert_eq!(table_row_box(&rows, 301, px(24.)).0, px(9600.));
        assert_eq!(reveal(110), None, "a row on screen stays where it is");
        assert_eq!(reveal(2), Some(px(0.)));
        assert_eq!(reveal(301), Some(px(468.)));
        // A row the last layout has not seen is taken for the last one, and
        // a table never laid out for a row to a line.
        assert_eq!(table_row_box(&rows, 302, px(24.)).0, px(9600.));
        assert_eq!(table_row_box(&[], 10, px(24.)), (px(240.), px(24.)));
    }

    /// A composition in a table cell: every step is written around the cell
    /// and nowhere else, cancelling it leaves the table's bytes as they
    /// were, and one undo takes the whole of it.
    #[test]
    fn a_composition_in_a_table_cell_stays_in_its_cell() {
        let src = "caret\n\n| Á𝒳  | B   |\n| --- | --- |\n| 1   | 2   |\n\nafter\n";
        let mut buf = TextBuffer::from_file(src);
        let (mut cell, _) = TypedCell::open(&mut buf, src.find("Á𝒳").unwrap()).expect("a cell");
        // The re-padding, if there was any, is a step of its own.
        let opened = buf.text().to_string();
        let mut field = Field::new(Target::New, Part::Value, cell.text());
        let mut step = |buf: &mut TextBuffer, field: &Field| {
            cell.write(buf, &field.text, field.cursor);
            let (before, rest) = buf.text().split_once("| ").expect("a table");
            assert_eq!(before, "caret\n\n");
            assert!(rest.ends_with(" 2   |\n\nafter\n"), "{rest}");
        };
        for text in ["n", "ni", "に"] {
            inline_field::replace_and_mark_text_in_range(&mut field, None, text, None);
            step(&mut buf, &field);
            assert!(
                buf.text().contains(&format!("| Á𝒳{text} ")),
                "{}",
                buf.text()
            );
        }
        // `Á𝒳` is three UTF-16 units.
        assert_eq!(inline_field::marked_text_range(&field), Some(3..4));
        // Cancelled, the way the Linux backends do it.
        inline_field::replace_text_in_range(&mut field, Some(3..4), "");
        step(&mut buf, &field);
        assert_eq!(buf.text(), opened);
        inline_field::replace_and_mark_text_in_range(&mut field, None, "kan", None);
        step(&mut buf, &field);
        inline_field::replace_text_in_range(&mut field, None, "漢|字");
        step(&mut buf, &field);
        assert!(buf.text().contains("| Á𝒳漢\\|字 "), "{}", buf.text());
        assert!(buf.undo());
        assert_eq!(buf.text(), opened, "one undo step");
    }

    #[test]
    fn the_caret_menu_opens_a_pixel_past_the_caret_at_its_lines_middle() {
        for (left, top, bottom, corner) in [
            (638.94, 229.5, 251.5, (640., 242.)),
            (685.83, 229.5, 251.5, (687., 242.)),
            (806.75, 229.5, 251.5, (808., 242.)),
            (752.84, 277.5, 299.5, (754., 290.)),
            (638.94, 213.5, 235.5, (640., 226.)),
            // 1.15.1: a scrolled note, and the two whose menus turned over
            // (their normal corner, which became the bottom-left and,
            // with Obsidian's 4 px, the top-right).
            (641.16, 514.45, 536.45, (643., 527.)),
            (622.25, 925.45, 947.45, (624., 938.)),
            (1520.52, 229.45, 251.45, (1522., 242.)),
        ] {
            assert_eq!(caret_menu_point(left, top, bottom), corner, "{left}");
        }
    }

    #[test]
    fn a_done_task_leaves_the_gap_after_its_box_unstruck() {
        let d = display("- [x] done");
        let runs = runs_for_display(&d, &[], &[], &TextStyle::default(), &Palette::default());
        let gap = d.tasks[0].display.end;
        let mut at = 0;
        let mut struck = Vec::new();
        for run in &runs {
            struck.push((at..at + run.len, run.strikethrough.is_some()));
            at += run.len;
        }
        assert_eq!(at, d.text.len(), "the runs cover the text");
        for (range, strike) in struck {
            if range.start > gap {
                assert!(strike, "the words are struck: {range:?}");
            } else if range.start >= gap {
                assert!(!strike, "the space after the box is not: {range:?}");
            }
        }
    }

    #[test]
    fn source_mode_sizes_a_heading_line_and_nothing_else() {
        // Issue #114, observed on Obsidian 1.15.1: Source mode sizes a
        // heading line as Live Preview does, a bare `#` included, and keeps
        // its text as written.
        let lines = |src: &str| {
            let doc = scoria_markdown::parse(src);
            let spans = highlight_lines(&doc);
            src.lines()
                .zip(&spans)
                .map(|(text, spans)| {
                    let d = source_display(text, spans);
                    (d.text, d.scale)
                })
                .collect::<Vec<_>>()
        };
        let h = preview::heading_scale;
        assert_eq!(
            lines("# One\n## Two\n###### Six\n#\nbody\n"),
            vec![
                ("# One".to_string(), h(1)),
                ("## Two".to_string(), h(2)),
                ("###### Six".to_string(), h(6)),
                ("#".to_string(), h(1)),
                ("body".to_string(), 1.0),
            ]
        );
        // A setext title is sized, its underline row is not.
        assert_eq!(
            lines("Setext\n======\n"),
            vec![("Setext".to_string(), h(1)), ("======".to_string(), 1.0)]
        );
        // A tag is no heading, and neither is markup Live Preview would
        // decorate: a quote or a list keeps the body size and its source.
        assert_eq!(
            lines("#a\n> quote\n- item\n"),
            vec![
                ("#a".to_string(), 1.0),
                ("> quote".to_string(), 1.0),
                ("- item".to_string(), 1.0),
            ]
        );
        let quoted = {
            let doc = scoria_markdown::parse("> # In a quote\n");
            source_display("> # In a quote", &highlight_lines(&doc)[0])
        };
        assert_eq!(quoted.text, "> # In a quote");
        assert_eq!(quoted.decor, Default::default(), "no Live Preview decor");
    }

    /// The display line for the first line of `src`, nothing touched.
    fn display(src: &str) -> DisplayLine {
        let doc = scoria_markdown::parse(src);
        let lines = highlight_lines(&doc);
        preview::display_line(src.lines().next().unwrap_or(""), &lines[0], &[])
    }

    /// The marker a nested image widget paints beside itself is the line's
    /// own Live Preview display of the bytes before the embed: a bullet, a
    /// number, a task's box, nothing for a quote but its bar.
    #[test]
    fn a_nested_embed_paints_its_lines_marker() {
        let shown = |src: &str| {
            let doc = scoria_markdown::parse(src);
            let lines = highlight_lines(&doc);
            let line = src.lines().next().unwrap_or("");
            let at = line.find('!').expect("an embed");
            nested_prefix(line, at, &lines[0]).map(|d| (d.text, d.decor.quote_depth))
        };
        assert_eq!(shown("- ![[pic.png]]\n"), Some(("• ".to_string(), 0)));
        assert_eq!(shown("1. ![[pic.png]]\n"), Some(("1. ".to_string(), 0)));
        assert_eq!(
            shown("- [ ] ![[pic.png]]\n"),
            Some((format!("{} ", crate::preview::TASK_BOX), 0))
        );
        assert_eq!(shown("> > ![[pic.png]]\n"), Some((String::new(), 2)));
        assert_eq!(
            shown("![[pic.png]]\n"),
            None,
            "a top-level embed has no marker"
        );
    }

    /// The words before an embed that shares its line and the words after
    /// it are each the line's own Live Preview display, cut to the part: a
    /// heading's marks stay hidden and its words keep the heading, a list
    /// item keeps its bullet, emphasis keeps its run.
    #[test]
    fn the_words_beside_a_shared_line_embed_are_the_lines_own_display() {
        let parts = |src: &str| {
            let doc = scoria_markdown::parse(src);
            let lines = highlight_lines(&doc);
            let line = src.lines().next().unwrap_or("");
            let at = line.find("![[").expect("an embed");
            let end = line.find("]]").expect("its end") + 2;
            let before = line_part(line, 0..at, &lines[0]).expect("before");
            let after = line_part(line, end..line.len(), &lines[0]).expect("after");
            (before, after)
        };
        let (before, after) = parts("## H *it* ![[Other]] tail\n");
        assert_eq!(before.0.text, "H it ");
        assert!(!before.1.is_empty(), "the heading's spans stay with it");
        assert_eq!(after.0.text, " tail");
        // The spans handed back are the part's own, from its start.
        assert!(
            after.1.iter().all(|s| s.range.end <= " tail".len()),
            "{:?}",
            after.1
        );
        let (before, after) = parts("- item ![[Other]]\n");
        assert_eq!(before.0.text, "• item ");
        assert_eq!(after.0.text, "");
        let (before, _) = parts("> quote ![[Other]] x\n");
        assert_eq!(
            (before.0.text.as_str(), before.0.decor.quote_depth),
            ("quote ", 1)
        );
        // A part that is not on the line, or cuts a character, is nothing.
        assert!(line_part("é", 0..1, &[]).is_none());
        assert!(line_part("ab", 1..5, &[]).is_none());
    }

    /// Every code run of `src`, as `(line, start, end, paint)`, which is
    /// the frame the painter reads them in.
    fn code_runs(src: &str) -> Vec<(usize, usize, usize, scoria_highlight::Paint)> {
        let doc = scoria_markdown::parse(src);
        code_highlights(&doc)
            .into_iter()
            .enumerate()
            .flat_map(|(line, runs)| {
                runs.into_iter()
                    .map(move |r| (line, r.start, r.end, r.style.paint))
            })
            .collect()
    }

    /// The editor highlights a fenced block's body, and the runs land on
    /// the document's own lines and columns.
    #[test]
    fn a_fenced_block_is_highlighted_at_its_own_offsets() {
        use scoria_highlight::Paint;
        let src = "# Note\n\n```json\n{ \"a\": 1 }\n```\n";
        let runs = code_runs(src);
        // Line 3 is the body. `{` and `}` punctuation, `"a"` the property,
        // `:` the operator, `1` the value.
        assert_eq!(
            runs,
            vec![
                (3, 0, 1, Paint::Punctuation),
                (3, 2, 5, Paint::Property),
                (3, 5, 6, Paint::Operator),
                (3, 7, 8, Paint::Value),
                (3, 9, 10, Paint::Punctuation),
            ]
        );
        // The fence lines themselves carry none.
        assert!(!runs.iter().any(|(line, ..)| *line == 2 || *line == 4));
    }

    /// A fence inside a list has its indentation stripped from the body the
    /// parser hands back, so an offset in that body is not an offset in the
    /// line. The mapping has to put the runs back where the text is.
    #[test]
    fn an_indented_fence_s_runs_are_moved_back_over_its_indent() {
        use scoria_highlight::Paint;
        let src = "- item\n\n  ```json\n  { \"a\": 1 }\n  ```\n";
        let runs = code_runs(src);
        assert!(!runs.is_empty(), "the indented fence was not highlighted");
        // The same tokens as above, each two columns further along.
        assert_eq!(
            runs,
            vec![
                (3, 2, 3, Paint::Punctuation),
                (3, 4, 7, Paint::Property),
                (3, 7, 8, Paint::Operator),
                (3, 9, 10, Paint::Value),
                (3, 11, 12, Paint::Punctuation),
            ]
        );
    }

    /// A language with no ported grammar, and a fence with no language at
    /// all, leave the body plain — which is what Obsidian does for a name
    /// Prism has no grammar for.
    #[test]
    fn an_unported_language_leaves_the_body_plain() {
        assert!(code_runs("```\nplain\n```\n").is_empty());
        assert!(code_runs("```scoria-made-up\nplain\n```\n").is_empty());
        assert!(code_runs("```c#\nplain\n```\n").is_empty());
        // An indented code block is not a fence and carries no language.
        assert!(code_runs("    plain = 1\n").is_empty());
    }

    /// A multi-line token keeps its colour on every line it covers.
    #[test]
    fn a_token_that_spans_lines_is_cut_at_each_one() {
        use scoria_highlight::Paint;
        let src = "```python\ns = \"\"\"one\ntwo\"\"\"\n```\n";
        let runs = code_runs(src);
        let strings: Vec<_> = runs
            .iter()
            .filter(|(.., paint)| *paint == Paint::String)
            .collect();
        assert_eq!(strings.len(), 2, "{runs:?}");
        assert_eq!(strings[0].0, 1, "the first line of the string");
        assert_eq!(strings[1].0, 2, "and the second");
    }

    /// Every flair in `src`, as `(line, label, copied)`.
    fn flairs(src: &str) -> Vec<(usize, String, String)> {
        let doc = scoria_markdown::parse(src);
        code_flairs(src, &doc)
            .into_iter()
            .map(|f| (f.line, f.label.to_string(), f.copy))
            .collect()
    }

    #[test]
    fn a_flair_per_fence_with_obsidians_label() {
        // Names read out of a running Obsidian, an unregistered info
        // string kept verbatim, and a fence with none at all, whose flair
        // is there with an empty label.
        let src = "```js\nconst CASE_LANG = 1;\n```\n\n```scoria-made-up\nunregistered info\n```\n\n```\nno info string\n```\n";
        assert_eq!(
            flairs(src),
            vec![
                (0, "JavaScript".into(), "const CASE_LANG = 1;".into()),
                (4, "scoria-made-up".into(), "unregistered info".into()),
                (8, String::new(), "no info string".into()),
            ]
        );
        for (info, want) in [
            ("ts", "TypeScript"),
            ("python", "Python"),
            ("rust", "Rust"),
            ("c", "C"),
            ("yaml", "YAML"),
            // Looked up lowercased (`YAML` and `Yaml` are `YAML`), shown verbatim
            // when there is no name (`Kt` stays `Kt`): observed 2026-12-18.
            ("YAML", "YAML"),
            // Issue #109's `bash` block, and the names that are not Prism's.
            ("bash", "Shell"),
            ("sh", "Shell"),
            ("zsh", "Shell"),
            ("ini", "Properties files"),
            ("tsx", "TypeScript-JSX"),
            ("lisp", "Common Lisp"),
            ("json5", "JSON"),
            ("c#", "C#"),
            ("C++", "C++"),
            // Short forms Obsidian leaves verbatim, case kept.
            ("py", "py"),
            ("rs", "rs"),
            ("Kt", "Kt"),
            ("dockerFile", "Dockerfile"),
            ("docker", "docker"),
        ] {
            assert_eq!(language_display_name(info), want, "{info}");
        }
    }

    /// Every (word, flair) pair the probe runs recorded: one fence per word
    /// on Obsidian 1.15.1, the flair text read back.
    fn probed_flairs() -> Vec<(String, String)> {
        fn pairs(json: &str, path: &[&str]) -> Vec<(String, String)> {
            let mut v: serde_json::Value = serde_json::from_str(json).expect("a probe parses");
            for key in path {
                v = v[key].take();
            }
            let words = if v.get("flairs").is_some() {
                v["flairs"].take()
            } else {
                v
            };
            words
                .as_object()
                .expect("a word map")
                .iter()
                .map(|(w, n)| (w.clone(), n.as_str().expect("a name").to_string()))
                .collect()
        }
        let mut all = pairs(
            include_str!("../../../tools/obsidian-probe/results/2026-12-15-code-flair-names.json"),
            &[],
        );
        for (json, path) in [
            (
                include_str!("../../../tools/obsidian-probe/results/2026-12-18-flair-words.json"),
                ["flairWords", "run", "steps", "flairs"],
            ),
            (
                include_str!("../../../tools/obsidian-probe/results/2026-12-18-cm5-words.json"),
                ["cm5Words", "run", "steps", "flairs"],
            ),
            (
                include_str!("../../../tools/obsidian-probe/results/2026-12-18-flair-tokens.json"),
                ["flairTokens", "run", "steps", "flairs"],
            ),
            (
                include_str!("../../../tools/obsidian-probe/results/2026-12-18-flair-chars.json"),
                ["flairChars", "run", "steps", "flairs"],
            ),
        ] {
            all.extend(pairs(json, &path));
        }
        all
    }

    #[test]
    fn the_flair_names_are_sorted_lowercase_and_match_the_probes() {
        assert!(FLAIR_NAMES.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(FLAIR_NAMES
            .iter()
            .all(|(w, _)| *w == w.to_ascii_lowercase()));
        let probed = probed_flairs();
        assert!(probed.len() > 350, "{}", probed.len());
        // Every info string the probes tried shows what Obsidian showed,
        // which holds the table and the first-token rule to the record...
        for (word, name) in &probed {
            assert_eq!(language_display_name(word), name.as_str(), "{word:?}");
        }
        // ...and every row of the table is a word that was probed to get
        // that name.
        for (word, name) in FLAIR_NAMES {
            assert!(
                probed.iter().any(|(w, n)| w == word && n == name),
                "{word} was never probed as {name}"
            );
        }
    }

    #[test]
    fn a_flair_reads_the_info_string_as_written() {
        let label = |src: &str| flairs(src).remove(0).1;
        // Observed 2026-12-18: no escape or entity is decoded, and only
        // spaces and tabs are trimmed off the front.
        assert_eq!(label("```c\\+\\+\nx\n```\n"), "C");
        assert_eq!(label("```c&#43;&#43;\nx\n```\n"), "C");
        assert_eq!(label("```&#106;s\nx\n```\n"), "");
        assert_eq!(label("```\u{a0}js\nx\n```\n"), "");
        assert_eq!(label("```\t js {1,3}\nx\n```\n"), "JavaScript");
        assert_eq!(label("> ```rust,ignore\n> x\n> ```\n"), "Rust");
        assert_eq!(label("- item\n\n  ~~~py\n  x\n  ~~~\n"), "py");
    }

    #[test]
    fn a_flair_names_the_first_token_of_the_info_string() {
        // Observed 2026-12-18: what ends the token, and what does not.
        for (info, word) in [
            ("js {1,3}", "js"),
            ("rust,ignore", "rust"),
            ("python title=a.py", "python"),
            ("vb.net", "vb"),
            ("  js", "js"),
            ("\t js", "js"),
            ("\u{a0}js", ""),
            ("\u{3000}js", ""),
            ("$js", ""),
            ("c\\+\\+", "c"),
            ("&#106;s", ""),
            ("js$x", "js"),
            ("js\u{3b1}", "js"),
            ("c++ x", "c++"),
            ("f#", "f#"),
            ("objective-c", "objective-c"),
            ("js_x", "js_x"),
            ("js/x", "js/x"),
            ("jsé", "js"),
            ("é", ""),
        ] {
            assert_eq!(flair_word(info), word, "{info:?}");
        }
        assert_eq!(language_display_name("x.js"), "x");
        assert_eq!(language_display_name("é"), "");
    }

    #[test]
    fn an_indented_block_has_no_flair_and_a_nested_fence_has_one() {
        // A note of eight blocks whose only indented one was the fifth
        // showed seven flairs, so the fence line is what carries it.
        assert_eq!(flairs("    four space indented\n    second line\n"), vec![]);
        assert_eq!(
            flairs("> ```\n> in a blockquote\n> ```\n"),
            vec![(0, String::new(), "in a blockquote".into())]
        );
        assert_eq!(
            flairs("- item\n\n  ```js\n  in a list\n  ```\n"),
            vec![(2, "JavaScript".into(), "in a list".into())]
        );
        // A CRLF file's block copies as LF, and exactly one trailing
        // newline comes off -- the rule the reading view's button follows.
        assert_eq!(
            flairs("```\r\none\r\ntwo\r\n\r\n```\r\n"),
            vec![(0, String::new(), "one\ntwo\n".into())]
        );
        // An empty fence carries a flair that copies nothing; the click
        // path writes nothing rather than emptying the clipboard.
        assert_eq!(
            flairs("```\n```\n"),
            vec![(0, String::new(), String::new())]
        );
    }

    /// Which lines of `src` are fences Live Preview may hide, as
    /// `(line, column)`.
    fn fences(src: &str) -> Vec<(usize, usize)> {
        let doc = scoria_markdown::parse(src);
        let flairs = code_flairs(src, &doc);
        src.lines()
            .enumerate()
            .filter_map(|(line, text)| fence_on_line(&flairs, line, text).map(|(c, _)| (line, c)))
            .collect()
    }

    #[test]
    fn both_fences_of_a_block_are_found_whatever_its_language() {
        // Issue #109: the fence lines of a ```bash block stayed visible.
        for info in ["bash", "js", "scoria-made-up", ""] {
            let src = format!("before\n```{info}\ncurl x | sh\n```\nafter\n");
            assert_eq!(fences(&src), vec![(1, 0), (3, 0)], "{info:?}");
        }
        // A tilde fence, a longer closing run, a closing fence with
        // trailing spaces, and CRLF.
        assert_eq!(fences("~~~py\nx\n~~~~  \n"), vec![(0, 0), (2, 0)]);
        assert_eq!(fences("```\r\nx\r\n```\r\n"), vec![(0, 0), (2, 0)]);
        // Nested in a list, the fence starts after the item's own markup.
        assert_eq!(
            fences("- item\n\n  ```js\n  x\n  ```\n"),
            vec![(2, 2), (4, 2)]
        );
        // An empty block is its two fences.
        assert_eq!(fences("```\n```\n"), vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn a_fence_in_a_quote_or_a_callout_never_hides() {
        // Observed on 1.15.1 (results/2026-12-21-fence-edge-nested.json):
        // `> ```js` stays on screen as plain quote text.
        for src in [
            "> ```js\n> x\n> ```\n",
            "> > ```js\n> > x\n> > ```\n",
            "> ```js\n> x\n",
            "> ```\n> > ```\n",
            "> [!note] Title\n> ```js\n> x\n> ```\n",
            "> - ```js\n>   x\n>   ```\n",
            "- > ```js\n  > x\n  > ```\n",
        ] {
            let doc = scoria_markdown::parse(src);
            assert_eq!(code_flairs(src, &doc).len(), 1, "a block in {src:?}");
            assert_eq!(fences(src), vec![], "{src:?}");
        }
        // A block after the quote is not in it.
        assert_eq!(
            fences("> ```\n> x\n> ```\n\n```\ny\n```\n"),
            vec![(4, 0), (6, 0)]
        );
    }

    #[test]
    fn an_unclosed_block_hides_only_its_opening_fence() {
        // Its last line is body text, and a body line holding backticks is
        // not a fence either.
        assert_eq!(fences("```js\nlet a = 1;\n``x\n"), vec![(0, 0)]);
        assert_eq!(fences("```\n"), vec![(0, 0)]);
        // An indented block has no fence at all.
        assert_eq!(fences("    code\n"), vec![]);
    }

    #[test]
    fn a_stale_parse_hides_no_line_that_is_no_longer_a_fence() {
        let src = "```js\nx\n```\n";
        let doc = scoria_markdown::parse(src);
        let flairs = code_flairs(src, &doc);
        assert!(fence_on_line(&flairs, 0, "typed over").is_none());
        assert!(fence_on_line(&flairs, 2, "``` and more").is_none());
    }

    #[test]
    fn an_unclosed_blocks_last_line_keeps_its_text_whatever_it_ends_in() {
        // Review of #110: none of these is a closing fence, so only the
        // opening one hides.
        for src in [
            "```\nfoo ```\n",
            "```\nx\n    ```\n",
            "```\nx\n\t```\n",
            "- ```\n  x\n      ```\n",
        ] {
            assert_eq!(
                fences(src),
                vec![(0, if src.starts_with('-') { 2 } else { 0 })],
                "{src:?}"
            );
        }
        // Container markup past the container's own column is body text.
        for (src, open) in [
            ("```\n> ```\n", 0),
            ("```\n- ```\n", 0),
            ("```\n1. ```\n", 0),
            ("- ```\n  - ```\n", 0),
            ("1. ```\n   1. ```\n", 0),
        ] {
            let hidden = fences(src);
            assert_eq!(hidden.len(), 1, "{src:?}");
            assert_eq!(hidden[0].0, open, "{src:?}");
        }
        // Three columns past the container still close it.
        assert_eq!(fences("```\nx\n   ```\n"), vec![(0, 0), (2, 3)]);
        assert_eq!(fences("- ```\n  x\n     ```\n"), vec![(0, 2), (2, 5)]);
    }

    #[test]
    fn an_opening_line_is_checked_for_what_may_open_a_fence() {
        let src = "```js\nx\n```\n";
        let doc = scoria_markdown::parse(src);
        let flairs = code_flairs(src, &doc);
        // A stale parse: the line is inline code now, or prose.
        assert!(fence_on_line(&flairs, 0, "use ```a``` here").is_none());
        assert!(fence_on_line(&flairs, 0, "```a``` here").is_none());
        assert!(fence_on_line(&flairs, 0, "```rust").is_some());
    }

    /// The last line of each flair in `src`.
    fn last_lines(src: &str) -> Vec<usize> {
        let doc = scoria_markdown::parse(src);
        code_flairs(src, &doc).iter().map(|f| f.last).collect()
    }

    #[test]
    fn a_block_to_the_end_of_the_note_covers_the_lines_after_its_body() {
        // Review of #110: the line a new Enter opens is in the block.
        assert_eq!(last_lines("abc\n```js\n"), vec![2]);
        assert_eq!(last_lines("```\nx\n\n\n"), vec![4]);
        assert_eq!(last_lines("```js"), vec![0]);
        // A closed block ends at its closing fence, and an unclosed one
        // that something follows (outside its quote) ends before it.
        assert_eq!(last_lines("```\nx\n```\n"), vec![2]);
        assert_eq!(last_lines("> ```\n> x\n\nafter\n"), vec![1]);
    }

    #[test]
    fn end_of_display_is_the_end_of_the_source_line() {
        // Trailing markup displays nothing, so `to_source` has no piece to
        // match at the end and walks back into the link text; the click
        // path must land after the `]]` instead.
        let d = display("see [[Welcome]]");
        assert_eq!(d.text, "see Welcome");
        assert_eq!(d.to_source(d.text.len()), 13);
        assert_eq!(source_index(&d, d.text.len()), 15);

        let d = display("ab `cd`");
        assert_eq!(d.text, "ab cd");
        assert_eq!(source_index(&d, d.text.len()), 7);

        let d = display("- [ ] task");
        assert_eq!(d.text, format!("{} task", crate::preview::TASK_BOX));
        assert_eq!(source_index(&d, d.text.len()), 10);
    }

    /// The control socket's `type` writes through the same insertion a
    /// keystroke takes, so a string typed one character at a time must
    /// leave what pressing those keys leaves: `*` over a selection wraps
    /// the word rather than replacing it, and the `]]` the editor itself
    /// closed is stepped over rather than doubled.
    #[test]
    fn a_typed_character_pairs_whether_it_arrives_as_a_key_or_in_a_string() {
        let opts = autopair::Options::default();
        let mut buf = TextBuffer::new();
        buf.load("alpha beta gamma");
        buf.anchor = 0;
        buf.head = 5;
        assert!(Editor::type_char_in(&mut buf, "*", EditKind::Typing, opts));
        assert_eq!(buf.text(), "*alpha* beta gamma");
        assert_eq!((buf.anchor, buf.head), (1, 6));

        let mut buf = TextBuffer::new();
        let mut utf8 = [0u8; 4];
        for ch in "[[Welcome]]".chars() {
            Editor::type_char_in(&mut buf, ch.encode_utf8(&mut utf8), EditKind::Typing, opts);
        }
        assert_eq!(buf.text(), "[[Welcome]]");
        assert_eq!(buf.head, 11);

        // A string that is not one character is not a keystroke: it goes
        // in as it stands, the way a paste does.
        let mut buf = TextBuffer::new();
        assert!(Editor::type_char_in(&mut buf, "((", EditKind::Typing, opts));
        assert_eq!(buf.text(), "((");
    }

    #[test]
    fn inside_the_display_still_maps_through_the_pieces() {
        let d = display("see [[Welcome]]");
        for i in 0..d.text.len() {
            assert_eq!(source_index(&d, i), d.to_source(i), "display byte {i}");
        }
        // The last glyph of the link text is still inside the link's span,
        // which is what makes a click on it follow the link.
        assert!(source_index(&d, 10) < 15);

        let d = display("plain line");
        assert_eq!(source_index(&d, 4), 4);
        assert_eq!(source_index(&d, d.text.len()), 10);
    }

    #[test]
    fn the_editor_reserves_the_reading_views_header_above_line_zero() {
        use crate::reading::view::{header_height, HEADER_TOP};
        // The reading view's header row and the editor's lead above line 0
        // come from the same function, so a mode switch leaves the first
        // line where it was: 24 px of padding, and under `showInlineTitle`
        // an h1 line (31.07 px at 16 px) with its 12.944 px margin.
        let base = 16.;
        let with_title = header_height(base, true);
        let without = header_height(base, false);
        assert_eq!(without, HEADER_TOP);
        assert!((with_title - 68.0096).abs() < 0.01, "{with_title}");
        // A scroll position on line 0 is measured from the header's top: the
        // row `r` of the first line starts `header + r * line height` in,
        // and the very top of the note is `scroll_px == 0` whether or not a
        // title is shown, so toggling the setting at the top keeps it there.
        let row_height = base * 1.5;
        let row_top = |header: f32, row: usize| header + row_height * row as f32;
        assert_eq!(row_top(with_title, 0), with_title);
        assert_eq!(row_top(without, 0), HEADER_TOP);
        assert!(row_top(with_title, 1) - row_top(with_title, 0) == row_height);
    }
}
