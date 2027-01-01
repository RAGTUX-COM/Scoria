//! The file context menu: the list Obsidian opens on a right click over
//! anything that stands for a file or folder, drawn once here for every view
//! that raises it.
//!
//! The Files view raises it on its rows and on the empty space below them;
//! the Backlinks and Outgoing links panes raise it on every row that stands
//! for a file. The lists differ by what was clicked ([`Target`]), so the
//! model is a [`Target`] and the [`Item`]s it offers, each in Obsidian's
//! `data-section`, with a separator drawn wherever the section changes.
//! The views keep their own state and their own handlers: a menu here reports
//! a [`Pick`] and the path it was opened on, and nothing else. The look was
//! captured against Obsidian's on 2026-10-28 and is the one the Files view
//! had; a change here moves every menu at once, which is the point.
//!
//! The editor raises it too, on a right click in the text
//! ([`Target::Editor`]): Obsidian's editor menu is the same list widget,
//! with the clipboard rows and — over a wikilink — the whole file menu
//! wrapped around them
//! ([[Specification#Observed editor context menu and view header actions, Obsidian 1.14.5 (installer build 1.13.7)]]).
//! Three of its rows open **submenus** — Format, Paragraph and Insert —
//! read on Obsidian 1.15.1 (2026-11-16, `focus-random-menu.mjs`): every row
//! is the editor command of its name, run by id, each pairing checked byte
//! for byte against the command run on its own, and Format's Highlight has
//! a submenu of its own, the six colours and Default. On a wikilink "Copy
//! path" has one too, the three rows every file menu's Copy path opens. The
//! reading view has no text menu at all: a right click there raises the
//! file menu on a link and nothing anywhere else, which is what Obsidian
//! does.
//!
//! "Show in system explorer" is also here, as the command lines that select
//! a file in the desktop's file manager, so the one platform table has a test
//! beside it.

use crate::reading::LinkTarget;
use crate::theme::Theme;
use gpui::{
    actions, anchored, deferred, div, prelude::*, px, relative, Anchor, AnyElement, App, Context,
    FocusHandle, KeyBinding, Pixels, Point, SharedString, Stateful, Window,
};
use scoria_markdown::{
    html::{has_scheme, percent_decode},
    parse_linktext,
};
use serde_json::{json, Value};
use std::cell::Cell;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

actions!(menu, [CloseMenu]);

/// Escape closes an open menu: observed, and what every probe run relies
/// on to take one menu down before raising the next. The binding lives in
/// the `Menu` key context, which every menu drawn through [`menu_box`]
/// wears while it holds the keyboard.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseMenu, Some("Menu"))]);
}

/// The keyboard a host hands to its menus: the focus handle the open menu
/// tracks, and where focus was before, so closing the menu -- by Escape,
/// a pick or a press outside -- puts it back.
///
/// The host calls [`MenuFocus::sync`] from its render with whether a menu
/// is open: the first render with one open takes focus (remembering the
/// previous handle), the first render with none restores it. Routing it
/// through the render means every way a menu closes restores focus the
/// same way, with no window needed at the close site.
pub struct MenuFocus {
    pub handle: FocusHandle,
    restore: Option<FocusHandle>,
}

impl MenuFocus {
    pub fn new(cx: &mut App) -> MenuFocus {
        MenuFocus {
            handle: cx.focus_handle(),
            restore: None,
        }
    }

    pub fn sync(&mut self, open: bool, window: &mut Window, cx: &mut App) {
        match (open, self.restore.is_some()) {
            (true, false) => {
                self.restore = Some(window.focused(cx).unwrap_or_else(|| self.handle.clone()));
                window.focus(&self.handle, cx);
            }
            (false, true) => {
                if let Some(previous) = self.restore.take() {
                    if self.handle.is_focused(window) {
                        window.focus(&previous, cx);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Makes a list box a menu: it tracks `focus` under the `Menu` key context,
/// so Escape runs `on_close`, and a press outside it runs `on_close` too.
/// `occlude` keeps a click on a row from reaching what is under it.
pub fn menu_box<V: 'static>(
    list: Stateful<gpui::Div>,
    focus: &FocusHandle,
    cx: &mut Context<V>,
    on_close: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<gpui::Div> {
    menu_box_with_submenu(list, focus, cx, on_close, Rc::new(Cell::new(false)))
}

thread_local! {
    /// Whether the pointer rests on an open submenu. It outlives a frame
    /// because gpui reports a hover only when it *changes*: a flag made
    /// afresh in each render would read `false` again after the re-render
    /// the submenu's own opening causes, and never see the hover again.
    static OVER_SUBMENU: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    /// The same for a submenu's own submenu (Format > Highlight), which
    /// stands outside the first submenu's bounds as that one stands outside
    /// the menu's.
    static OVER_NESTED: Rc<Cell<bool>> = Rc::new(Cell::new(false));
}

/// [`menu_box`] for a menu with a submenu drawn beside the list.
/// gpui decides "outside" from the list's own bounds, and a submenu stands
/// beside them, so a press on one of its rows would close the menu on the
/// way down, before the click that picks the row ever lands. `over_submenu`
/// is set while the pointer rests on the submenu, and a press then is not
/// outside.
pub fn menu_box_with_submenu<V: 'static>(
    list: Stateful<gpui::Div>,
    focus: &FocusHandle,
    cx: &mut Context<V>,
    on_close: impl Fn(&mut V, &mut Context<V>) + 'static,
    over_submenu: Rc<Cell<bool>>,
) -> Stateful<gpui::Div> {
    let on_close = Rc::new(on_close);
    list.track_focus(focus)
        .key_context("Menu")
        .occlude()
        .on_action(cx.listener({
            let on_close = on_close.clone();
            move |this, _: &CloseMenu, _, cx| on_close(this, cx)
        }))
        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
            if !over_submenu.get() && !OVER_NESTED.with(|c| c.get()) {
                on_close(this, cx)
            }
        }))
}

/// Obsidian's `data-section` on a menu item. Items are grouped by it in the
/// order below, and a separator is drawn wherever the section changes — which
/// is how the captured menus get their separators without any being written
/// down one at a time ([[Specification#The file explorer's context menus]]).
/// [`Section::Danger`] takes **two**: Obsidian emits an empty section before
/// it, and both explorer menus were captured with the two consecutive
/// separators that leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// `correction`: a misspelled word's suggestions, first in the editor
    /// menu.
    Correction,
    /// `spellcheck`: "Add to dictionary".
    Spellcheck,
    /// `close`: the tab header menu's Close, Close others and Close all.
    Close,
    /// `pane`: the tab header menu's Pin.
    Pane,
    /// `find`: a markdown tab's Find... and Replace....
    Find,
    /// The folder row's and the empty space's creation items.
    ActionPrimary,
    /// The file row's "Open in..." items.
    Open,
    /// `selection-link`: the editor menu's two link-making rows, which
    /// Obsidian draws whether or not anything is selected.
    SelectionLink,
    /// `selection`: the editor menu's rows built from what is selected,
    /// and the Format / Edit link / Edit tag row that sits with them.
    Selection,
    /// `clipboard`: the editor menu's Cut, Copy, Paste, Paste as plain text
    /// and Select all.
    Clipboard,
    /// `info`: an external link's Copy URL.
    Info,
    Action,
    /// Obsidian leaves "Copy path" with no section at all.
    Unsectioned,
    /// `view`: the view header's "Open linked view" (Obsidian's "Open
    /// version history" and "Start presentation" share it).
    View,
    System,
    Danger,
    /// The All properties row's "Delete property": one separator before it,
    /// not the danger pair.
    Remove,
    /// A submenu's groups, which Obsidian draws a line between: the editor
    /// menu's Format, Paragraph and Insert are two or three groups each.
    Group(u8),
    /// A community plugin's rows with no section: a group of their own
    /// between `system` and `danger` ([`with_plugin_rows`]).
    Bare,
    /// A section a community plugin named that this menu draws no row of,
    /// by its place in the menu ([`with_plugin_rows`]).
    Plugin(u8),
    /// `table`: the Row and Column rows of a table cell's menu.
    Table,
    /// `table-sort`: its two sort rows.
    TableSort,
}

impl Section {
    /// The section's `data-section`, which a plugin's `setSection` names to
    /// put its row among the menu's own. **Copy path** has none, but stands
    /// where `info` goes, and an `info` row stands above it in one group.
    fn name(self) -> &'static str {
        match self {
            Section::Correction => "correction",
            Section::Spellcheck => "spellcheck",
            Section::Close => "close",
            Section::Pane => "pane",
            Section::Find => "find",
            Section::ActionPrimary => "action-primary",
            Section::Open => "open",
            Section::SelectionLink => "selection-link",
            Section::Selection => "selection",
            Section::Clipboard => "clipboard",
            Section::Action => "action",
            Section::Info | Section::Unsectioned => "info",
            Section::View => "view",
            Section::System => "system",
            Section::Danger => "danger",
            Section::Table => "table",
            Section::TableSort => "table-sort",
            Section::Bare | Section::Remove | Section::Group(_) | Section::Plugin(_) => "",
        }
    }
}

/// What a clicked row asks for. The path it acts on is the menu's
/// [`Target`], so a menu can never act on the wrong row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    // ----- the tab header's own rows ------------------------------------------
    /// "Close": the right-clicked tab, pinned or not.
    CloseTab,
    /// "Close others": every other tab of its group but the pinned ones.
    CloseOthers,
    /// "Close tabs after": the tabs to its right but the pinned ones.
    CloseAfter,
    /// "Close all": every tab of its group but the pinned ones.
    CloseAll,
    /// "Pin" / "Unpin": `workspace:toggle-pin` on the tab.
    TogglePin,
    /// "Link with tab...": the pick of the tab to link with begins.
    LinkWithTab,
    /// "Unlink tab": the tab taken out of its link.
    UnlinkTab,
    /// "Move to new window": `workspace:move-to-new-window` on the tab.
    MoveToNewWindow,
    /// "Backlinks in document": `backlink:toggle-backlinks-in-document` on
    /// the active markdown leaf.
    ToggleBacklinksInDocument,
    /// A markdown tab's "Add file property", "Find..." and "Replace...":
    /// `markdown:add-metadata-property`, `editor:open-search` and
    /// `editor:open-search-replace`.
    AddFileProperty,
    Find,
    Replace,
    OpenInNewTab,
    OpenToRight,
    /// "Open in new window": the file in a popout window of its own
    /// (`workspace:open-in-new-window` on the view header's menu, where
    /// it copies the leaf; a fresh tab on the row's file everywhere else).
    OpenInNewWindow,
    /// The view header's "Split right" and "Split down":
    /// `workspace:split-vertical` and `split-horizontal` on the leaf's
    /// own group.
    SplitRight,
    SplitDown,
    /// "Copy screenshot" on the graph's and the local graph's menus: the
    /// view as drawn, a PNG, on the clipboard
    /// (`graph-screenshot-ribbon-drag.mjs`, `s01`).
    CopyScreenshot,
    /// "Make a copy".
    Duplicate,
    Move,
    Bookmark,
    /// "Merge entire file with...": `note-composer:merge-file` on the
    /// menu's file.
    MergeWith,
    /// The editor menu's "Extract current selection...":
    /// `note-composer:split-file`.
    ExtractSelection,
    /// "Copy path": the parent of its submenu ([`copy_path_row`]), which
    /// never picks; as a flat row, the vault-relative path, extension and
    /// all, only on a Bases row's menu, whose Copy path no probe has opened.
    CopyPath,
    /// A row of **Copy path**'s submenu ([`copy_path_row`]).
    CopyPathAs(CopyAs),
    /// "Open linked view": the parent of its submenu
    /// ([`linked_view_row`]), which never picks.
    OpenLinkedView,
    /// A row of **Open linked view**'s submenu: that view, linked to the
    /// menu's leaf, in a split of the main area.
    LinkedView(LinkedRow),
    OpenInDefaultApp,
    ShowInSystemExplorer,
    /// "Reveal file in navigation": the Files view scrolled to the row.
    RevealInNavigation,
    Rename,
    Delete,
    /// The creation items, in the target folder.
    NewNote,
    NewFolder,
    NewCanvas,
    NewBase,
    SearchInFolder,
    // ----- the editor menu's rows ------------------------------------------
    /// One of a misspelled word's corrections, by its place in the menu:
    /// the word replaced by it.
    Correction(u8),
    /// "Add to dictionary": the word into the custom dictionary.
    AddToDictionary,
    /// A row of the editor menu's Format, Paragraph and Insert submenus:
    /// the command it is named after, run by id. Each pairing was checked
    /// byte for byte in Obsidian 1.15.1 (`focus-random-menu.mjs` `s04`
    /// against `s06`): the row and the command wrote the same note, caret
    /// and selection.
    Command(&'static str),
    /// "Add link": the wikilink shape around the selection
    /// (`editor:insert-wikilink`). Obsidian's own label for that command is
    /// "Add internal link", and the row wears `lucide-link`, so the pairing
    /// is read off the icon and the label rather than observed directly.
    AddLink,
    /// "Add external link": the Markdown link shape (`editor:insert-link`),
    /// the row Obsidian wears `lucide-external-link` on.
    AddExternalLink,
    /// "Edit link" and "Edit tag": selects what one would retype in the
    /// link or tag clicked, and writes nothing.
    EditLink,
    /// "Open link in default browser": the menu's link, the way a click on
    /// it opens it.
    OpenLinkInBrowser,
    /// "Copy URL": the menu's address on the clipboard.
    CopyUrl,
    /// "Copy" on a rendered link: the link's words as drawn, on the
    /// clipboard ([`Target::Rendered`]).
    CopyLinkText,
    /// A row Obsidian's menu has and Scoria does not carry out: drawn
    /// greyed with [`crate::canvas::menu::NOT_YET`] in its tooltip, and a
    /// click on it neither closes the menu nor does anything, as the canvas
    /// menus draw theirs.
    NotBuilt,
    /// "Create this file": the note the menu's dangling link names, where a
    /// click on the link makes it.
    CreateFile,
    /// Search for “<selection>”: the Search pane, the selected text as its
    /// query, the way a folder row's "Search in folder" opens it.
    SearchForSelection,
    Cut,
    Copy,
    Paste,
    /// "Paste as plain text". Scoria's clipboard is read as text and pasted
    /// verbatim, with no HTML or Markdown conversion on the way in, so this
    /// is the same paste — which is what the row promises.
    PastePlain,
    SelectAll,
    // ----- the All properties row's menu ------------------------------------
    /// "Rename": the key renamed in every note that carries it.
    RenameProperty,
    /// "Delete property": the key removed from every note that carries it.
    DeleteProperty,
    /// "Property type" ▸ one of the six: `types.json`.
    SetPropertyType(scoria_formats::properties::PropertyType),
    // ----- the Bookmarks pane's rows ------------------------------------------
    /// "Edit...": the "Edit bookmark" modal on the row's item.
    EditBookmark,
    /// "Remove": the item out of `bookmarks.json`, the note left alone.
    RemoveBookmark,
    /// A group's "Bookmark the active tab...", into that group.
    BookmarkActiveTab,
    /// "New group": in the group right-clicked, or at the top level from
    /// the pane's empty space.
    NewBookmarkGroup,
    // ----- a community plugin's rows -----------------------------------------
    /// The menu's [`PluginRow`] of that index: the plugin is told of it.
    Plugin(u16),
    // ----- a table cell's rows -------------------------------------------------
    /// A row of the Row and Column submenus, or one of the two sorts: the
    /// table command of that name, run on the cell the menu was opened on
    /// ([`Target::Table`]).
    Table(scoria_text::table::TableCommand),
}

/// A row a community plugin added to a menu as it opened (its
/// `file-menu` or `editor-menu` handler, Scoria's `menus` export): drawn
/// with the menu's own, and told back to the plugin by `plugin` and `id`
/// when it is clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRow {
    pub plugin: String,
    pub id: String,
    pub title: SharedString,
    /// A bundled Lucide icon, or `""` for none: a name the app does not
    /// bundle draws no icon, as `setIcon` with an unknown name does.
    pub icon: &'static str,
    /// `setSection`'s name, `""` for none.
    pub section: String,
    pub disabled: bool,
    pub checked: bool,
}

/// The order a menu's sections stand in, `""` being a row with none, read
/// off Obsidian 1.15.1 with a plugin adding a row to each
/// (`tools/obsidian-probe/results/2026-12-24-plugin-menu-rows.json`). A
/// name that is not in a menu's list goes to that menu's very end, even
/// when another menu has it: `title` leads a tab's menu and trails **More
/// options**. The lists are the probed menus'; the rest of the file menus
/// (a link's, a search result's, a Bases row's) take the Files view's.
fn section_order(target: &Target) -> &'static [&'static str] {
    match target {
        Target::Rendered { on, .. } => section_order(on),
        // A cell's menu: what it is on, with the table's two sections after
        // the link's or the text's own rows. Where a plugin's rows land in
        // it was not probed.
        Target::Table { under, .. } => match under.as_deref().map(Target::unwrapped) {
            Some(Target::Editor(_)) => &[
                "title",
                "correction",
                "spellcheck",
                "open",
                "selection-link",
                "selection",
                "selection.format",
                "clipboard",
                "info",
                "table",
                "table-sort",
                "action",
                "view",
                "",
                "danger",
                "system",
            ],
            _ => &[
                "title",
                "open",
                "action-primary",
                "action",
                "clipboard",
                "info",
                "table",
                "table-sort",
                "view",
                "system",
                "",
                "danger",
            ],
        },
        Target::Editor(_) => &[
            "title",
            "correction",
            "spellcheck",
            "open",
            "selection-link",
            "selection",
            "selection.format",
            "clipboard",
            "info",
            "action",
            "view",
            "",
            "danger",
            "system",
        ],
        Target::View(_) | Target::Note { .. } | Target::Leaf { .. } => &[
            "pane", "open", "action", "find", "info", "view", "system", "", "danger",
        ],
        Target::Tab { .. } | Target::SideTab { .. } => &[
            "title", "close", "pane", "open", "action", "find", "info", "view", "system", "",
            "danger",
        ],
        _ => &[
            "title",
            "open",
            "action-primary",
            "action",
            "info",
            "view",
            "system",
            "",
            "danger",
        ],
    }
}

/// Whether a plugin's rows of the section `name` go above `item` rather
/// than after their section's last row. Obsidian adds some of a menu's rows
/// after it has asked the plugins (*Add file property* and what follows it,
/// *Open linked view*), and those stay below theirs; Copy path is below the
/// `info` rows; and the editor's Format, Paragraph and Insert trail the
/// `selection` ones, `selection.format` coming after Format.
fn goes_above(name: &str, item: &Item) -> bool {
    match name {
        "info" => item.section == Section::Unsectioned,
        "action" => item.pick == Pick::AddFileProperty,
        "view" => item.pick == Pick::OpenLinkedView,
        "selection" => {
            item.section == Section::Selection
                && matches!(item.label.as_ref(), "Format" | "Paragraph")
        }
        "selection.format" => {
            item.section == Section::Selection && item.label.as_ref() == "Paragraph"
        }
        _ => false,
    }
}

/// `items`, a menu's own rows on `target`, with the plugins' among them
/// where Obsidian puts them ([[Specification#Where a plugin's menu rows
/// land, 2026-12-24]]): in a section the menu draws, after that section's
/// rows ([`goes_above`] has the exceptions); in one it knows but does not
/// draw, or with no section, in a group of its own at the section's place
/// ([`section_order`]); and with any other name, at the very end, a group
/// for each name. The rows of one section keep the order they came in, and
/// the menu's own rows are never moved.
pub fn with_plugin_rows(target: &Target, mut items: Vec<Item>, rows: &[PluginRow]) -> Vec<Item> {
    let order = section_order(target);
    let mut unknown: Vec<&str> = Vec::new();
    for (ix, row) in rows.iter().enumerate() {
        let name = row.section.as_str();
        let rank = order.iter().position(|n| *n == name).unwrap_or_else(|| {
            let known = unknown.iter().position(|n| *n == name);
            let at = known.unwrap_or_else(|| {
                unknown.push(name);
                unknown.len() - 1
            });
            order.len() + at
        });
        let rank_of = |item: &Item| match item.section {
            Section::Plugin(rank) => rank as usize,
            section => (order.iter().position(|n| *n == section.name())).unwrap_or(0),
        };
        // After the plugins' rows of this section already placed, else
        // among the menu's own of it, else a group at its place.
        let placed = items
            .iter()
            .rposition(|i| matches!(i.pick, Pick::Plugin(at) if rows[at as usize].section == name));
        let above = || items.iter().position(|i| goes_above(name, i));
        let drawn = || items.iter().rposition(|i| rank_of(i) == rank);
        let (at, section) = if let Some(last) = placed {
            (last + 1, items[last].section)
        } else if let Some(first) = above() {
            (first, items[first].section)
        } else if let Some(last) = drawn() {
            (last + 1, items[last].section)
        } else {
            let after = items.iter().position(|i| rank_of(i) > rank);
            let section = match name {
                "" => Section::Bare,
                _ => Section::Plugin(rank.min(u8::MAX as usize) as u8),
            };
            (after.unwrap_or(items.len()), section)
        };
        let item = Item {
            label: row.title.clone(),
            icon: row.icon,
            section,
            pick: Pick::Plugin(ix as u16),
            disabled: row.disabled,
            warning: false,
            checked: row.checked,
            submenu: Vec::new(),
            swatch: None,
        };
        items.insert(at, item);
    }
    items
}

/// One row of a context menu: what Obsidian draws, and what a click reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: SharedString,
    pub icon: &'static str,
    pub section: Section,
    pub pick: Pick,
    /// Drawn greyed and inert, the way Obsidian draws Cut and Copy with
    /// nothing selected (`is-disabled` on the row).
    pub disabled: bool,
    /// `is-warning`: the label in the warning colour.
    pub warning: bool,
    /// `mod-checked`: a check at the row's right.
    pub checked: bool,
    /// `has-submenu`: the rows a hover opens beside this one.
    pub submenu: Vec<Item>,
    /// A highlight colour row's swatch, drawn where the icon goes
    /// (`div.highlight-swatch[data-highlight=red]` in Obsidian).
    pub swatch: Option<scoria_markdown::HighlightColor>,
}

/// What was right-clicked. Paths are vault-relative, folders without a
/// trailing slash (`""` is the vault root).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A file row of the Files view.
    File(String),
    /// A folder row of the Files view; `""` is the vault root.
    Folder(String),
    /// The empty space below the Files view's last row, which Obsidian gives
    /// the four `action-primary` items alone, rooted at the vault.
    Blank,
    /// A row standing for a file somewhere other than the Files view: a
    /// Links row or a mentions group of the Backlinks and Outgoing links
    /// panes. Obsidian's menu there is the file menu without "Make a copy",
    /// "Delete" and the version history, with Rename moved up beside Move
    /// and "Reveal file in navigation" added at the end
    /// ([[Specification#Observed outgoing links pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
    Linked(String),
    /// A right click on an external link in the reading view, its address as
    /// the link has it: "Open link in default browser" and "Copy URL"
    /// (Obsidian 1.15.1, `link-menu-rows.mjs` `s04`, 2026-12-25). Its
    /// "Copy" row, the reading view's own on every link, is left out as it
    /// is on [`Target::Linked`].
    External(String),
    /// The same on a link to a note that is not there, its text without the
    /// alias: "Create this file".
    Dangling(String),
    /// A right click on a link drawn as the reading view draws it: in the
    /// reading view, and in a block Live Preview renders (a table's cell).
    /// The menu is `on`'s ([`Target::Linked`], [`Target::External`] or
    /// [`Target::Dangling`]) with **Copy** (`lucide-copy`, `clipboard`)
    /// after the `open` and `action` rows, which copies `text`, the link's
    /// words as drawn, whatever else is selected (Obsidian 1.15.1,
    /// `link-places.mjs` `p01`, `p02`, 2026-12-25). In a table's cell
    /// Obsidian puts the table's own rows (Row, Column, the two sorts)
    /// after Copy ([`Target::Table`]).
    Rendered { on: Box<Target>, text: String },
    /// A right click in a cell of a table Live Preview edits (Obsidian
    /// 1.15.1, `table-menu.mjs` `t01`, `t02`, 2026-12-25): **Row** and
    /// **Column**, each a submenu, and the two sorts ([`table_rows`]).
    /// `under` is what the click was on besides: nothing in a cell whose
    /// field is shut, where the table's rows are the whole menu, on plain
    /// words, bold text, a tag and an embed alike; a link
    /// ([`Target::Rendered`]), whose rows stand above the table's, with
    /// **Copy path** and the system rows of a link to a file below them;
    /// or the text of the cell's open field ([`Target::Editor`]), whose
    /// rows stand above the table's too. The reading view and Source mode
    /// have no such rows.
    Table {
        spot: TableSpot,
        under: Option<Box<Target>>,
    },
    /// A right click in the editor's text, in either editing mode: the
    /// probe raised the same rows in Live Preview and in Source mode.
    Editor(EditorClick),
    /// The view header's **More options** over a base leaf
    /// (`tools/obsidian-probe/results/2026-11-01-bases-ui.json`, `s02`
    /// `moreOptions`): the file menu with the leaf's two splits in place
    /// of the open-in rows, Rename beside Move and Bookmark, and "Delete
    /// file" alone in the danger pair. The path is the leaf's file.
    ///
    /// Obsidian 1.15.1 draws the same menu over a PDF, an image, an audio
    /// file and a video, and a canvas's adds **Export as image** after
    /// Bookmark... (`tools/obsidian-probe/results/2026-12-12-interface-tab.json`,
    /// `s05`).
    View(String),
    /// **More options** over a leaf with no file: the graph view
    /// (`graph`), a local graph's tab (`local_graph`) and the empty tab.
    /// Obsidian 1.15.1's are Split right and Split down, and the graph's
    /// adds Copy screenshot and Bookmark... after a separator
    /// (`2026-12-12-interface-tab.json`, `s05`); a linked local graph's
    /// adds Copy screenshot alone ([[Specification#Menus and controls]]).
    Leaf { graph: bool, local_graph: bool },
    /// **More options** over a markdown leaf: [`Target::View`]'s rows under
    /// a first row, "Backlinks in document", checked while the leaf shows
    /// the block (`tools/obsidian-probe/results/2026-11-09-panes-workspaces-headings.json`,
    /// `bl` `moreMenu`). Its two view-mode rows are left out, as the tab
    /// header's are.
    Note { path: String, backlinks: bool },
    /// A right click on a Search pane result: a file row (`file_row`) or
    /// one of its match rows, both standing for the file
    /// (`tools/obsidian-probe/results/2026-11-16-bases-cells-search-menu.json`,
    /// `s07`). The two menus are the same but for "Delete file", which only
    /// the file row draws; a match row's rows act on the file, never on the
    /// line.
    Search { path: String, file_row: bool },
    /// A right click on a Bases row's name, a card or a list line's link
    /// (`s24` `linkMenu`, 2026-11-01): the file menu with the two open-in
    /// rows, Rename beside Move and Bookmark, and "Delete file".
    Row(String),
    /// A right click on an All properties row
    /// ([[Specification#Observed all properties pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]]):
    /// Rename, Property type ▸, a separator, Delete property. `ty` is the
    /// type the key has now, which the submenu checks.
    Property {
        name: String,
        ty: Option<scoria_formats::properties::PropertyType>,
    },
    /// A row of the Bookmarks pane, or the pane's empty space when `kind`
    /// is [`BookmarkKind::Blank`]
    /// (`tools/obsidian-probe/results/2026-11-07-bookmarks-pane.json`,
    /// `s06`). `path` is the file or folder a `file` or `folder` item
    /// points at, which "Reveal file in navigation" acts on.
    Bookmark { kind: BookmarkKind, path: String },
    /// A right click on a tab header
    /// (`tools/obsidian-probe/results/2026-11-09-tab-header-menu.json`):
    /// the close rows, Pin, the leaf's window and split rows, then the
    /// view header's file rows. A right click does not make the tab
    /// active, and an inactive tab's menu stops after Move to new window.
    /// `group` and `ix` name the tab; `path` is its file, empty for a tab
    /// with none; `tabs` is how many its group holds, since Close others
    /// and Close all are drawn only beside another tab, and Close tabs
    /// after only with one to its right; `pinned` names the Pin row.
    /// `backlinks` is whether the active markdown tab shows its backlinks
    /// block, `None` for any other tab, which has no such row. `linked`
    /// names the row after Pin: "Unlink tab" on a tab with a link, "Link
    /// with tab..." on one without.
    Tab {
        group: u64,
        ix: usize,
        path: String,
        tabs: usize,
        pinned: bool,
        active: bool,
        backlinks: Option<bool>,
        linked: bool,
    },
    /// A right click on a sidebar tab (`kind` is its view type), with
    /// Obsidian 1.15.1's rows for that pane
    /// (`tools/obsidian-probe/results/2026-12-25-side-tab-menu.json`, `t01`;
    /// [`side_tab_items`]). `shown` is whether the tab is the one its dock
    /// shows, which is when the two splits are listed; `pinned` names the
    /// Pin row and `linked` the row after it.
    SideTab {
        kind: &'static str,
        shown: bool,
        pinned: bool,
        linked: bool,
    },
}

/// What a Bookmarks pane row stands for, as far as its menu is concerned:
/// a heading, a block and an attachment are all `file` items and take the
/// file's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkKind {
    File,
    Folder,
    Search,
    Url,
    Graph,
    Group,
    Blank,
}

/// The cell a table's menu was opened on, and which of its rows have
/// somewhere to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSpot {
    /// Where the table's first cell starts, which names the table.
    pub table: usize,
    /// The cell's row, the header being 0, and its column.
    pub row: usize,
    pub col: usize,
    /// Whether the row can move up and down and the column left and right.
    /// A row that cannot is left out, not greyed: **Move row up** in the
    /// header, **Move row down** in the last row, the column's two at the
    /// table's sides.
    pub row_up: bool,
    pub row_down: bool,
    pub col_left: bool,
    pub col_right: bool,
    /// Whether the cell's field is open, the right click inside it.
    pub open: bool,
}

/// A right click in the editor: what it landed on, and the selection as it
/// stood when it arrived.
///
/// The two selection fields are not one field twice. Obsidian built the
/// Search row from the selection **as it was at the click** and left Cut and
/// Copy to the selection that **survived** it: a right click outside a
/// selection moves the caret, which takes the selection away, and the menu
/// it raised still carried "Search for “…”" while Cut and Copy were drawn
/// disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorClick {
    pub spot: Spot,
    /// The text selected when the click arrived, empty with no selection.
    /// It is what names the Search row.
    pub selection: String,
    /// Whether a selection survived the click: a click inside one keeps it,
    /// a click anywhere else collapses it. Cut and Copy follow this.
    pub selected: bool,
    /// A misspelled word under the click: its corrections lead the menu.
    pub spelling: Option<crate::spellcheck::SpellHit>,
    /// What the Format and Paragraph submenus check at the caret.
    pub checks: MenuChecks,
}

/// The checks the editor menu's Format and Paragraph submenus draw for the
/// caret (Obsidian 1.15.1, `focus-random-menu.mjs` `s07`): Paragraph checks
/// **Heading N** on an ATX heading of level N and **Body** on every other
/// line, a list item, a task and a quote included; Format checks **Bold**,
/// **Italic** and **Code** with the caret inside that span. Inside a
/// highlight, a comment or inline math nothing was checked; strikethrough
/// was not tried.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuChecks {
    /// The caret line's ATX heading level, 0 off a heading.
    pub heading: u8,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

/// What a right click in the editor landed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    /// Plain text — and a task checkbox in Live Preview, which raised the
    /// plain menu too.
    Text,
    /// An external link or a bare address, by its address as Obsidian
    /// copies it ([`address`]): the text rows, with "Edit link" where Format
    /// does, between "Open link in default browser" and "Copy URL".
    External(String),
    /// A link to a file that is not there yet, its text without the alias:
    /// the same text rows under "Create this file".
    Dangling(String),
    /// A reference link written in full (`[text][label]`) or collapsed
    /// (`[label][]`), by its definition's address ([`address`] of it, or the
    /// destination as written when it has no scheme): an external link's
    /// rows with neither "Edit link" nor Format (Obsidian 1.15.1,
    /// `link-menu-rows.mjs` `s05`, `link-places.mjs` `p03`). A shortcut
    /// (`[label]`) is text there, and so here.
    Reference(String),
    /// Any other link, one to a missing heading of its own note say: the
    /// text rows alone, with "Edit link".
    OtherLink,
    /// A tag: "Edit tag" stands where the plain menu's Format row does.
    Tag(String),
    /// A wikilink that resolves to this vault file: the file menu's rows
    /// wrap the text rows.
    Link(String),
}

impl Target {
    /// The target a rendered link's menu wraps, and any other as it is.
    pub fn unwrapped(&self) -> &Target {
        match self {
            Target::Rendered { on, .. } => on,
            Target::Table {
                under: Some(under), ..
            } => under.unwrapped(),
            other => other,
        }
    }

    /// The path every item of the menu acts on; the vault root for
    /// [`Target::Blank`], and nothing for an editor click that is not on a
    /// link to a file.
    pub fn path(&self) -> &str {
        match self {
            Target::File(p)
            | Target::Folder(p)
            | Target::Linked(p)
            | Target::View(p)
            | Target::Row(p) => p,
            Target::Bookmark { path, .. }
            | Target::Tab { path, .. }
            | Target::Note { path, .. }
            | Target::Search { path, .. } => path,
            Target::Rendered { on, .. } => on.path(),
            Target::Table { under, .. } => under.as_deref().map_or("", Target::path),
            Target::Blank
            | Target::External(_)
            | Target::Dangling(_)
            | Target::Property { .. }
            | Target::SideTab { .. }
            | Target::Leaf { .. } => "",
            Target::Editor(click) => match &click.spot {
                Spot::Link(path) => path,
                _ => "",
            },
        }
    }

    /// The link a menu on one that names no file was opened on: an address,
    /// or the text of a dangling link.
    pub fn link(&self) -> Option<&str> {
        match self {
            Target::External(link) | Target::Dangling(link) => Some(link),
            Target::Rendered { on, .. } => on.link(),
            Target::Table { under, .. } => under.as_deref().and_then(Target::link),
            Target::Editor(click) => match &click.spot {
                Spot::External(link) | Spot::Dangling(link) | Spot::Reference(link) => Some(link),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a right click on `link` can raise the reading view's link
    /// menu at all: an address or a link to a file, there or not. A tag, a
    /// footnote's number and an address with no scheme raise none
    /// ([`Target::of_reading`]), so in a block Live Preview renders that
    /// right click is left to the editor, whose menu it was before the
    /// rendered links had one.
    pub fn has_reading_menu(link: &LinkTarget) -> bool {
        match link {
            LinkTarget::External(url) => has_scheme(url),
            LinkTarget::Internal(_) => true,
            LinkTarget::Tag(_) | LinkTarget::Footnote(_) => false,
        }
    }

    /// What a right click on `link` in the reading view opens a menu on, or
    /// `None` for a link that raises none. `resolve` finds a link's file and
    /// `text` is the link as drawn, for its Copy row; a property's link has
    /// no such row and passes `None`.
    pub fn of_reading(
        link: LinkTarget,
        text: Option<&str>,
        resolve: impl Fn(&str) -> Option<String>,
    ) -> Option<Target> {
        let on = match link {
            LinkTarget::External(url) => has_scheme(&url).then_some(Target::External(url)),
            LinkTarget::Internal(_) => match Spot::of_link(Some(link), resolve) {
                Spot::Link(path) => Some(Target::Linked(path)),
                Spot::Dangling(link) => Some(Target::Dangling(link)),
                _ => None,
            },
            _ => None,
        }?;
        Some(match text {
            Some(text) => Target::Rendered {
                on: Box::new(on),
                text: text.to_string(),
            },
            None => on,
        })
    }
}

impl Spot {
    /// The spot a click on a reference link hit, by its definition's
    /// destination: an address is the one [`address`] makes of it, and
    /// anything else stays as written (`[n]: Other.md` offers "Other.md").
    pub fn of_reference(destination: &str) -> Spot {
        if has_scheme(destination) {
            Spot::Reference(address(destination))
        } else {
            Spot::Reference(destination.to_string())
        }
    }

    /// The spot a right click in the editor hit, by the link under it.
    /// `resolve` finds the vault file a link's text names.
    pub fn of_link(link: Option<LinkTarget>, resolve: impl Fn(&str) -> Option<String>) -> Spot {
        let to_file = |link: &str| match resolve(link) {
            Some(path) => Spot::Link(path),
            None if parse_linktext(link).path.trim().is_empty() => Spot::OtherLink,
            None => Spot::Dangling(link.to_string()),
        };
        match link {
            Some(LinkTarget::Internal(link)) => to_file(&link),
            Some(LinkTarget::External(url)) if has_scheme(&url) => Spot::External(address(&url)),
            // `[x](/a/b)` is the vault's `a/b` there, not the disk's.
            Some(LinkTarget::External(dest))
                if dest.starts_with('/') && !dest.starts_with("//") =>
            {
                to_file(percent_decode(&dest).trim_start_matches('/'))
            }
            Some(LinkTarget::External(_)) => Spot::OtherLink,
            Some(LinkTarget::Tag(tag)) => Spot::Tag(tag),
            // A footnote reference was not probed; it reads as text.
            Some(LinkTarget::Footnote(_)) | None => Spot::Text,
        }
    }
}

/// `url` as a browser writes it, which is what the editor's two link rows
/// open and copy in Obsidian: `https://e.com` with its closing slash, a
/// space as `%20`, `é` as `%C3%A9`. One no browser could read is left as it
/// is.
fn address(url: &str) -> String {
    gpui::http_client::Url::parse(url).map_or_else(|_| url.to_string(), |url| url.to_string())
}

/// Where a right click in the editor leaves the caret: `None` to keep the
/// selection as it is, `Some(at)` to collapse the caret onto the click.
///
/// Observed: with the caret at the document start a right click on a word
/// moved it to that word; a right click *inside* a selection kept the
/// selection; a right click *outside* one moved the caret to the click.
/// A click exactly on either end of the selection was not probed — it is
/// taken as inside, the way a pointer landing on the edge of the painted
/// highlight reads (OBSERVE).
pub fn right_click_caret(selection: &Range<usize>, at: usize) -> Option<usize> {
    if !selection.is_empty() && selection.start <= at && at <= selection.end {
        None
    } else {
        Some(at)
    }
}

/// The menu for a target, in Obsidian's order.
///
/// One of the captured items is left out rather than drawn dead, because
/// Scoria has no command behind it: **Open version history** (no file
/// history). **Merge entire file with...** was a second until the Note
/// composer landed (2026-11-09), and is drawn on notes only. Listing a row
/// that cannot run is what the command palette refuses to do, and the menu
/// refuses it too; the gaps are entries in `docs/scoria/UI parity
/// backlog.md`. Dropping the only item of a section drops its separator
/// with it; the `view` section keeps its own with **Open linked view**
/// ([`linked_view_row`], since 2026-11-22). **Open in new window** was a third until the popout
/// windows landed (2026-11-09); it wears `lucide-picture-in-picture-2`
/// in every capture.
///
/// Obsidian's file row has no creation items at all — Scoria's menu used to
/// offer "New note" and "New folder" on a file, which is the one thing here
/// that was wrong rather than missing.
pub fn items(target: &Target) -> Vec<Item> {
    use Pick as P;
    use Section as S;
    match target {
        Target::File(_) => vec![
            item("Open in new tab", "file-plus", S::Open, P::OpenInNewTab),
            item(
                "Open to the right",
                "separator-vertical",
                S::Open,
                P::OpenToRight,
            ),
            item(
                "Open in new window",
                "picture-in-picture-2",
                S::Open,
                P::OpenInNewWindow,
            ),
            item("Make a copy", "files", S::Action, P::Duplicate),
            item("Move file to...", "folder-tree", S::Action, P::Move),
            item("Bookmark...", "bookmark", S::Action, P::Bookmark),
        ]
        .into_iter()
        .chain(merge_row(target.path()))
        .chain([
            copy_path_row(false),
            item(
                "Open in default app",
                "arrow-up-right",
                S::System,
                P::OpenInDefaultApp,
            ),
            item(
                "Show in system explorer",
                "arrow-up-right",
                S::System,
                P::ShowInSystemExplorer,
            ),
            item("Rename...", "pen-line", S::Danger, P::Rename),
            item("Delete", "trash-2", S::Danger, P::Delete),
        ])
        .collect(),
        Target::Folder(_) => vec![
            // Obsidian draws `lucide-edit` here, which is the current
            // `square-pen`; `lucide-edit-3` on Rename is `pen-line`. Both
            // renames come from Lucide's own alias data, not a guess.
            item("New note", "square-pen", S::ActionPrimary, P::NewNote),
            item("New folder", "folder-open", S::ActionPrimary, P::NewFolder),
            item(
                "New canvas",
                "layout-dashboard",
                S::ActionPrimary,
                P::NewCanvas,
            ),
            item("New base", "layout-list", S::ActionPrimary, P::NewBase),
            item("Make a copy", "files", S::Action, P::Duplicate),
            item("Move folder to...", "folder-tree", S::Action, P::Move),
            item(
                "Search in folder",
                "folder-search",
                S::Action,
                P::SearchInFolder,
            ),
            item("Bookmark...", "bookmark", S::Action, P::Bookmark),
            copy_path_row(true),
            item(
                "Show in system explorer",
                "arrow-up-right",
                S::System,
                P::ShowInSystemExplorer,
            ),
            item("Rename...", "pen-line", S::Danger, P::Rename),
            item("Delete", "trash-2", S::Danger, P::Delete),
        ],
        Target::Blank => vec![
            item("New note", "square-pen", S::ActionPrimary, P::NewNote),
            item("New folder", "folder-open", S::ActionPrimary, P::NewFolder),
            item(
                "New canvas",
                "layout-dashboard",
                S::ActionPrimary,
                P::NewCanvas,
            ),
            item("New base", "layout-list", S::ActionPrimary, P::NewBase),
        ],
        // The 2026-10-22 probe read this menu's labels and separators off a
        // Links row but not its icons, so these are the explorer's for the
        // same labels. "Reveal file in navigation" has no explorer twin;
        // `folder-open` is a guess marked OBSERVE until a probe reads it.
        // Copy path opens its submenu of three on a Backlinks row and on a
        // reading-view link alike (1.15.1, `search-copy-path.mjs` `s05`,
        // `s06`).
        Target::Linked(_) => vec![
            item("Open in new tab", "file-plus", S::Open, P::OpenInNewTab),
            item(
                "Open to the right",
                "separator-vertical",
                S::Open,
                P::OpenToRight,
            ),
            item(
                "Open in new window",
                "picture-in-picture-2",
                S::Open,
                P::OpenInNewWindow,
            ),
            item("Rename...", "pen-line", S::Action, P::Rename),
            item("Move file to...", "folder-tree", S::Action, P::Move),
            item("Bookmark...", "bookmark", S::Action, P::Bookmark),
            copy_path_row(false),
            item(
                "Open in default app",
                "arrow-up-right",
                S::System,
                P::OpenInDefaultApp,
            ),
            item(
                "Show in system explorer",
                "arrow-up-right",
                S::System,
                P::ShowInSystemExplorer,
            ),
            item(
                "Reveal file in navigation",
                "folder-open",
                S::System,
                P::RevealInNavigation,
            ),
        ],
        Target::External(_) => vec![open_link_row(), copy_url_row()],
        Target::Dangling(_) => vec![create_file_row()],
        Target::Rendered { on, .. } => {
            let mut rows = items(on);
            let at = rows
                .iter()
                .position(|row| !matches!(row.section, S::Open | S::Action))
                .unwrap_or(rows.len());
            rows.insert(at, item("Copy", "copy", S::Clipboard, P::CopyLinkText));
            rows
        }
        Target::Table { spot, under } => {
            let mut rows = match under.as_deref() {
                // The open field is a field of its own, not the note's
                // text, and the editor's rows do not act on it: they are
                // listed where Obsidian has them, and not carried out.
                Some(Target::Editor(click)) => editor_items(click)
                    .into_iter()
                    .map(|row| Item {
                        pick: P::NotBuilt,
                        disabled: true,
                        submenu: Vec::new(),
                        ..row
                    })
                    .collect(),
                Some(on) => items(on),
                None => Vec::new(),
            };
            // Above Copy path and the system rows, below everything else.
            let at = rows
                .iter()
                .position(|row| matches!(row.section, S::Unsectioned | S::System | S::Danger))
                .unwrap_or(rows.len());
            rows.splice(at..at, table_rows(spot));
            rows
        }
        Target::Editor(click) => editor_items(click),
        // Observed on Obsidian 1.15.1 by real right clicks (`s07`), in the
        // order drawn: the three open rows, Rename / Move / Bookmark in
        // `action` (Rename's `lucide-edit-3` is `pen-line`), the three
        // `system` rows with Reveal's `lucide-folder-open`, the danger pair
        // with "Delete file" on a file row only, and "Copy path" last,
        // unsectioned, opening its submenu of three ([`copy_path_row`]).
        Target::Search { file_row, .. } => {
            let mut rows = vec![
                item("Open in new tab", "file-plus", S::Open, P::OpenInNewTab),
                item(
                    "Open to the right",
                    "separator-vertical",
                    S::Open,
                    P::OpenToRight,
                ),
                item(
                    "Open in new window",
                    "picture-in-picture-2",
                    S::Open,
                    P::OpenInNewWindow,
                ),
                item("Rename...", "pen-line", S::Action, P::Rename),
                item("Move file to...", "folder-tree", S::Action, P::Move),
                item("Bookmark...", "bookmark", S::Action, P::Bookmark),
                item(
                    "Open in default app",
                    "arrow-up-right",
                    S::System,
                    P::OpenInDefaultApp,
                ),
                item(
                    "Show in system explorer",
                    "arrow-up-right",
                    S::System,
                    P::ShowInSystemExplorer,
                ),
                item(
                    "Reveal file in navigation",
                    "folder-open",
                    S::System,
                    P::RevealInNavigation,
                ),
            ];
            if *file_row {
                rows.push(Item {
                    warning: true,
                    ..item("Delete file", "trash-2", S::Danger, P::Delete)
                });
            }
            rows.push(copy_path_row(false));
            rows
        }
        // Observed through a CDP right click on a property row: Rename
        // (`lucide-edit-3`, which is `pen-line`), Property type (`lucide-menu`,
        // a submenu of the six types), a separator, Delete property
        // (`is-warning`, `lucide-trash-2`). On `tags`, `aliases` and
        // `cssclasses` Rename and Delete property are `is-disabled`
        // (2026-11-04 probe); Property type stays live.
        Target::Bookmark { kind, .. } => {
            // Observed per kind (2026-11-07, `s06`): the open rows on what
            // opens in a leaf, Rename and Edit... on every item, Reveal on
            // what is in the Files view, Remove in the danger pair. "Open in
            // new window" rides with them since the popouts landed, and a
            // group takes the header's two actions in place of Edit....
            use BookmarkKind as K;
            let open = [
                item("Open in new tab", "file-plus", S::Open, P::OpenInNewTab),
                item(
                    "Open to the right",
                    "separator-vertical",
                    S::Open,
                    P::OpenToRight,
                ),
                item(
                    "Open in new window",
                    "picture-in-picture-2",
                    S::Open,
                    P::OpenInNewWindow,
                ),
            ];
            let rename = item("Rename", "pencil", S::Action, P::Rename);
            let edit = item("Edit...", "wrench", S::Action, P::EditBookmark);
            let reveal = item(
                "Reveal file in navigation",
                "folder-open",
                S::System,
                P::RevealInNavigation,
            );
            let remove = item("Remove", "trash-2", S::Danger, P::RemoveBookmark);
            match kind {
                K::File => [&open[..], &[rename, edit, reveal, remove]].concat(),
                K::Folder => vec![rename, edit, reveal, remove],
                K::Search | K::Url => vec![rename, edit, remove],
                K::Graph => [&open[..], &[rename, edit, remove]].concat(),
                K::Group => [
                    &open[..],
                    &[
                        rename,
                        item(
                            "Bookmark the active tab...",
                            "bookmark-plus",
                            S::Action,
                            P::BookmarkActiveTab,
                        ),
                        item("New group", "folder-plus", S::Action, P::NewBookmarkGroup),
                        remove,
                    ],
                ]
                .concat(),
                K::Blank => vec![item(
                    "New group",
                    "folder-plus",
                    S::ActionPrimary,
                    P::NewBookmarkGroup,
                )],
            }
        }
        Target::Property { name, ty } => {
            let reserved = ["tags", "aliases", "cssclasses"]
                .iter()
                .any(|k| name.eq_ignore_ascii_case(k));
            use scoria_formats::properties::PropertyType as T;
            let types = [
                ("Checkbox", "square-check", T::Checkbox),
                ("Date", "calendar", T::Date),
                ("Date & time", "clock", T::DateTime),
                ("List", "list", T::MultiText),
                ("Number", "binary", T::Number),
                ("Text", "text", T::Text),
            ];
            let mut type_row = item(
                "Property type",
                "menu",
                S::Action,
                P::SetPropertyType(T::Text),
            );
            type_row.submenu = types
                .iter()
                .map(|(label, icon, t)| Item {
                    checked: *ty == Some(*t),
                    ..item(label, icon, S::Action, P::SetPropertyType(*t))
                })
                .collect();
            vec![
                Item {
                    disabled: reserved,
                    ..item("Rename", "pen-line", S::Action, P::RenameProperty)
                },
                type_row,
                Item {
                    warning: true,
                    disabled: reserved,
                    ..item("Delete property", "trash-2", S::Remove, P::DeleteProperty)
                },
            ]
        }
        // Observed on a base leaf; "Open version history" and the "Open
        // linked view" submenu are left out, as the file row's are, and
        // dropping the two `view` rows drops their separator. "Copy path" opens
        // its submenu of three ([`copy_path_row`]). Obsidian draws `lucide-edit-3` on Rename, which is
        // `pen-line`.
        // The Bases row's menu is the view header's with the open-in rows
        // in place of the splits; the same three rows are left out.
        Target::Row(_) => vec![
            item("Open in new tab", "file-plus", S::Open, P::OpenInNewTab),
            item(
                "Open to the right",
                "separator-vertical",
                S::Open,
                P::OpenToRight,
            ),
            item(
                "Open in new window",
                "picture-in-picture-2",
                S::Open,
                P::OpenInNewWindow,
            ),
            item("Rename...", "pen-line", S::Action, P::Rename),
            item("Move file to...", "folder-tree", S::Action, P::Move),
            item("Bookmark...", "bookmark", S::Action, P::Bookmark),
            item("Copy path", "clipboard", S::Unsectioned, P::CopyPath),
            item(
                "Open in default app",
                "arrow-up-right",
                S::System,
                P::OpenInDefaultApp,
            ),
            item(
                "Show in system explorer",
                "arrow-up-right",
                S::System,
                P::ShowInSystemExplorer,
            ),
            item(
                "Reveal file in navigation",
                "folder-open",
                S::System,
                P::RevealInNavigation,
            ),
            item("Delete file", "trash-2", S::Danger, P::Delete),
        ],
        Target::Tab {
            ix,
            path,
            tabs,
            pinned,
            active,
            backlinks,
            linked,
            ..
        } => tab_items(path, *ix, *tabs, *pinned, *active, *backlinks, *linked),
        Target::SideTab {
            kind,
            shown,
            pinned,
            linked,
        } => side_tab_items(kind, *shown, *pinned, *linked),
        Target::Note { path, backlinks } => note_items(path, *backlinks),
        Target::Leaf { graph, local_graph } => {
            let mut rows = vec![
                item("Split right", "separator-vertical", S::Open, P::SplitRight),
                item("Split down", "separator-horizontal", S::Open, P::SplitDown),
            ];
            if *graph || *local_graph {
                rows.push(copy_screenshot_row());
            }
            if *graph {
                // The graph's own bookmark: what `bookmark-current-view`
                // makes of a graph leaf.
                rows.push(item(
                    "Bookmark...",
                    "bookmark",
                    S::Action,
                    P::Command("bookmarks:bookmark-current-view"),
                ));
            }
            rows
        }
        Target::View(_) => vec![
            item("Split right", "separator-vertical", S::Open, P::SplitRight),
            item("Split down", "separator-horizontal", S::Open, P::SplitDown),
            item(
                "Open in new window",
                "picture-in-picture-2",
                S::Open,
                P::OpenInNewWindow,
            ),
            item("Rename...", "pen-line", S::Action, P::Rename),
            item("Move file to...", "folder-tree", S::Action, P::Move),
            item("Bookmark...", "bookmark", S::Action, P::Bookmark),
        ]
        .into_iter()
        .chain(merge_row(target.path()))
        .chain(export_image_row(target.path()))
        .chain([
            copy_path_row(false),
            linked_view_row(target.path()),
            item(
                "Open in default app",
                "arrow-up-right",
                S::System,
                P::OpenInDefaultApp,
            ),
            item(
                "Show in system explorer",
                "arrow-up-right",
                S::System,
                P::ShowInSystemExplorer,
            ),
            item(
                "Reveal file in navigation",
                "folder-open",
                S::System,
                P::RevealInNavigation,
            ),
            item("Delete file", "trash-2", S::Danger, P::Delete),
        ])
        .collect(),
    }
}

/// **More options** on a markdown leaf's view header, as the 1.14.5 probe
/// drew it while editing ([[Specification#Observed editor context menu and
/// view header actions, Obsidian 1.14.5 (installer build 1.13.7)]]):
/// "Backlinks in document" first, then the view's rows
/// with Add file property and Export to PDF... after Merge entire file
/// with..., and Find... and Replace... before Copy path. Left out for want
/// of anything behind them or of an observed string: the two view-mode
/// rows (their labels in Source mode were not captured), **Publish current
/// file** (Publish is a paid service), **Start presentation** (no
/// `lucide-monitor` cut yet) and **Open version history**.
fn note_items(path: &str, backlinks: bool) -> Vec<Item> {
    use Pick as P;
    use Section as S;
    let mut out = vec![backlinks_row(backlinks)];
    for row in items(&Target::View(path.to_string())) {
        let after_merge = row.pick == P::MergeWith;
        if row.pick == P::CopyPath {
            out.push(item("Find...", "file-search", S::Find, P::Find));
            out.push(item("Replace...", "file-search", S::Find, P::Replace));
        }
        out.push(row);
        if after_merge {
            out.push(item(
                "Add file property",
                "circle-plus",
                S::Action,
                P::AddFileProperty,
            ));
            out.push(item(
                "Export to PDF...",
                "file-down",
                S::Action,
                P::Command("workspace:export-pdf"),
            ));
        }
    }
    out
}

/// "Merge entire file with..." (`lucide-git-merge`, `action`, after
/// Bookmark...), on a note only: an image card's menu has none, and the
/// command it runs wants a Markdown note.
fn merge_row(path: &str) -> Option<Item> {
    path.to_ascii_lowercase().ends_with(".md").then(|| {
        item(
            "Merge entire file with...",
            "git-merge",
            Section::Action,
            Pick::MergeWith,
        )
    })
}

/// "Export as image" (`lucide-image`, `action`, after Bookmark...), on a
/// canvas's view header (2026-12-12, `s05`) and on its tab's menu, which
/// takes the header's rows (`2026-11-09-tab-header-menu.json`): the
/// command it runs exports the active canvas.
fn export_image_row(path: &str) -> Option<Item> {
    path.to_ascii_lowercase().ends_with(".canvas").then(|| {
        item(
            "Export as image",
            "image",
            Section::Action,
            Pick::Command("canvas:export-as-image"),
        )
    })
}

/// The tab header's menu, as the 2026-11-09 probe drew it, with **Link
/// with tab...** or **Unlink tab** after Pin (`lucide-link` either way,
/// 2026-11-22, `link-with-tab.mjs`). Left out for want of anything behind
/// them: a markdown tab's two
/// view-mode rows (their labels in the other modes were not captured),
/// **Export to PDF...** and **Open version history**. A canvas's **Export
/// as image** after Bookmark... is the view header's row, which that probe
/// recorded here too. Copy path opens its submenu of three and Open linked view its
/// own, the view header's rows ([`copy_path_row`], [`linked_view_row`]).
/// A sidebar tab's menu (Obsidian 1.15.1, `side-tab-menu.mjs` `t01`).
///
/// Files, Search and Tags have Close alone, in every state. Bookmarks,
/// Backlinks, Outgoing links, All properties, Outline, File properties and
/// Footnotes have Close, ---, Pin, Link with tab..., ---, Move to new
/// window, and on the tab their dock shows Split right, which Obsidian
/// draws disabled, and Split down; the local graph's then Copy screenshot.
///
/// Close is run for every pane. Pin is run where a pin is only the flag and
/// the icon, on Bookmarks and All properties, and on the four panes that
/// follow a note, Backlinks, Outgoing links, Outline and File properties,
/// which then keep the note they had; those four run Link with tab... too,
/// and read Unlink tab while `linked` (`side-pane-own-note.mjs`). Footnotes
/// and the local graph show the active note only, and a link on Bookmarks
/// or All properties would be a key with nothing to follow. A dock pane
/// cannot leave for a window of its own or share its dock with a second
/// group either. Those rows are listed and marked [`Pick::NotBuilt`]. The
/// local graph's tab has the same rows and Copy screenshot after them
/// (probe of the local graph, [[Specification#Menus and controls]]).
fn side_tab_items(kind: &str, shown: bool, pinned: bool, linked: bool) -> Vec<Item> {
    use Pick as P;
    use Section as S;
    let mut out = vec![item("Close", "x", S::Close, P::CloseTab)];
    if matches!(kind, "file-explorer" | "search" | "tag") {
        return out;
    }
    let not_built = |mut row: Item| {
        row.pick = P::NotBuilt;
        row.disabled = true;
        row
    };
    let pin = item(
        if pinned { "Unpin" } else { "Pin" },
        "pin",
        S::Pane,
        P::TogglePin,
    );
    let follows_a_note = matches!(
        kind,
        "backlink" | "outgoing-link" | "outline" | "file-properties"
    );
    let pin_runs = follows_a_note || matches!(kind, "bookmarks" | "all-properties");
    out.push(if pin_runs { pin } else { not_built(pin) });
    let link = if linked {
        item("Unlink tab", "link", S::Pane, P::UnlinkTab)
    } else {
        item("Link with tab...", "link", S::Pane, P::LinkWithTab)
    };
    out.push(if follows_a_note {
        link
    } else {
        not_built(link)
    });
    out.push(not_built(item(
        "Move to new window",
        "picture-in-picture",
        S::Open,
        P::MoveToNewWindow,
    )));
    if shown {
        // Disabled in Obsidian too: a click on it did nothing (`t05`).
        let mut right = item("Split right", "separator-vertical", S::Open, P::SplitRight);
        right.disabled = true;
        out.push(right);
        out.push(not_built(item(
            "Split down",
            "separator-horizontal",
            S::Open,
            P::SplitDown,
        )));
        // A pane in a collapsed dock or behind another tab has no picture.
        if kind == "localgraph" {
            out.push(copy_screenshot_row());
        }
    }
    out
}

/// "Copy screenshot", `lucide-image`, after the splits' separator.
fn copy_screenshot_row() -> Item {
    item(
        "Copy screenshot",
        "image",
        Section::Action,
        Pick::CopyScreenshot,
    )
}

fn tab_items(
    path: &str,
    ix: usize,
    tabs: usize,
    pinned: bool,
    active: bool,
    backlinks: Option<bool>,
    linked: bool,
) -> Vec<Item> {
    use Pick as P;
    use Section as S;
    let mut out = vec![item("Close", "x", S::Close, P::CloseTab)];
    if tabs > 1 {
        out.push(item("Close others", "x", S::Close, P::CloseOthers));
        if ix + 1 < tabs {
            out.push(item("Close tabs after", "x", S::Close, P::CloseAfter));
        }
        out.push(item("Close all", "x", S::Close, P::CloseAll));
    }
    out.push(item(
        if pinned { "Unpin" } else { "Pin" },
        "pin",
        S::Pane,
        P::TogglePin,
    ));
    out.push(if linked {
        item("Unlink tab", "link", S::Pane, P::UnlinkTab)
    } else {
        item("Link with tab...", "link", S::Pane, P::LinkWithTab)
    });
    // After Pin and Link with tab..., on the active markdown
    // tab only: the inactive tab's menu in the probe had no such row.
    if let Some(on) = backlinks.filter(|_| active) {
        out.push(backlinks_row(on));
    }
    out.push(item(
        "Move to new window",
        "picture-in-picture",
        S::Open,
        P::MoveToNewWindow,
    ));
    if !active {
        return out;
    }
    out.push(item(
        "Split right",
        "separator-vertical",
        S::Open,
        P::SplitRight,
    ));
    out.push(item(
        "Split down",
        "separator-horizontal",
        S::Open,
        P::SplitDown,
    ));
    if path.is_empty() {
        return out;
    }
    let markdown = path.to_ascii_lowercase().ends_with(".md");
    for row in items(&Target::View(path.to_string())) {
        if row.pick == P::SplitRight || row.pick == P::SplitDown {
            continue;
        }
        // Add file property follows Merge entire file with..., which a
        // markdown tab always has.
        let after_bookmark = row.pick == P::MergeWith;
        let before_copy = row.pick == P::CopyPath;
        if markdown && before_copy {
            out.push(item("Find...", "file-search", S::Find, P::Find));
            out.push(item("Replace...", "file-search", S::Find, P::Replace));
        }
        out.push(row);
        if markdown && after_bookmark {
            out.push(item(
                "Add file property",
                "circle-plus",
                S::Action,
                P::AddFileProperty,
            ));
        }
    }
    out
}

/// "Backlinks in document", `links-coming-in`, in the `pane` section; its
/// label never changes, and the check says whether the block shows.
fn backlinks_row(on: bool) -> Item {
    Item {
        checked: on,
        ..item(
            "Backlinks in document",
            "links-coming-in",
            Section::Pane,
            Pick::ToggleBacklinksInDocument,
        )
    }
}

/// A row of **Open linked view**'s submenu, in the order Obsidian 1.15.1
/// draws them (`open-linked-view.mjs` `s01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedRow {
    /// "Open local graph" (`lucide-git-fork`): `graph:open-local`.
    LocalGraph,
    /// "Open backlinks" (`links-coming-in`): `backlink:open-backlinks`.
    Backlinks,
    /// "Open outgoing links" (`links-going-out`):
    /// `outgoing-links:open-for-current`.
    OutgoingLinks,
    /// "Open file properties" (`lucide-info`). Obsidian's
    /// `properties:open-local` reveals the dock's leaf instead, so the row
    /// has no command of its own.
    FileProperties,
    /// "Open outline" (`lucide-list`): `outline:open-for-current`.
    Outline,
}

impl LinkedRow {
    pub const ALL: [LinkedRow; 5] = [
        LinkedRow::LocalGraph,
        LinkedRow::Backlinks,
        LinkedRow::OutgoingLinks,
        LinkedRow::FileProperties,
        LinkedRow::Outline,
    ];

    /// The row's label and its Lucide icon.
    pub fn label_icon(self) -> (&'static str, &'static str) {
        match self {
            LinkedRow::LocalGraph => ("Open local graph", "git-fork"),
            LinkedRow::Backlinks => ("Open backlinks", "links-coming-in"),
            LinkedRow::OutgoingLinks => ("Open outgoing links", "links-going-out"),
            LinkedRow::FileProperties => ("Open file properties", "info"),
            LinkedRow::Outline => ("Open outline", "list"),
        }
    }
}

/// **Open linked view** with its submenu: `lucide-link` in the `view`
/// section, its rows in one `linked` group. A note has all five rows; a
/// canvas, a PDF, an image or a base has Open backlinks alone (observed
/// on each, from the view header's More options and from the tab's menu
/// alike, `s01`).
pub fn linked_view_row(path: &str) -> Item {
    let markdown = path.to_ascii_lowercase().ends_with(".md");
    let mut row = item(
        "Open linked view",
        "link",
        Section::View,
        Pick::OpenLinkedView,
    );
    row.submenu = LinkedRow::ALL
        .into_iter()
        .filter(|r| markdown || *r == LinkedRow::Backlinks)
        .map(|r| {
            let (label, icon) = r.label_icon();
            item(label, icon, Section::Group(0), Pick::LinkedView(r))
        })
        .collect();
    row
}

/// What a row of Copy path's submenu puts on the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyAs {
    /// "as Obsidian URL": `obsidian://open?vault=…&file=…`, the URL
    /// `workspace:copy-url` writes ([`crate::uri::open_url`]).
    ObsidianUrl,
    /// "from vault folder": the vault path with its `.md` dropped
    /// ([`vault_folder_text`]).
    VaultFolder,
    /// "from system root": the absolute path, extension kept, the string
    /// `workspace:copy-full-path` writes.
    SystemRoot,
}

/// **Copy path** with its submenu: no section of its own,
/// `lucide-clipboard`, and its rows in one `copy` group — *as Obsidian URL*
/// (`lucide-link`), *from vault folder* (Obsidian's own `vault` icon, drawn
/// as Lucide's of that name) and *from system root* (`lucide-hard-drive`),
/// as the Search result menu draws them (Obsidian 1.15.1,
/// `bases-cells-search-menu.mjs` `s08`) and the Files view on a file
/// (1.15.0, `search-copy-path.mjs` `s03`). On a folder (`folder`) the
/// Files view draws the two path rows alone: a folder has no URL. The
/// parent row only opens the submenu, so its pick is never reported.
pub fn copy_path_row(folder: bool) -> Item {
    use CopyAs as C;
    let mut row = item(
        "Copy path",
        "clipboard",
        Section::Unsectioned,
        Pick::CopyPath,
    );
    row.submenu = [
        ("as Obsidian URL", "link", C::ObsidianUrl),
        ("from vault folder", "vault", C::VaultFolder),
        ("from system root", "hard-drive", C::SystemRoot),
    ]
    .into_iter()
    .filter(|(_, _, how)| !(folder && *how == C::ObsidianUrl))
    .map(|(label, icon, how)| item(label, icon, Section::Group(0), Pick::CopyPathAs(how)))
    .collect();
    row
}

/// What *from vault folder* copies for the vault path `path`: the path with
/// a trailing `.md` dropped and any other extension kept (`search/One.md`
/// copied as `search/One`, `search/Board.canvas` and `search/Paper.pdf` as
/// they are; Obsidian 1.15.1 and 1.15.0, `search-copy-path.mjs`), the way
/// the Obsidian URL drops it. The command "Copy current file path from
/// vault folder" keeps the extension; this row does not.
pub fn vault_folder_text(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

/// One row, enabled.
fn item(label: &'static str, icon: &'static str, section: Section, pick: Pick) -> Item {
    Item {
        warning: false,
        checked: false,
        submenu: Vec::new(),
        swatch: None,
        label: SharedString::new_static(label),
        icon,
        section,
        pick,
        disabled: false,
    }
}

/// The rows of a link that names no file of the vault (Obsidian 1.15.1,
/// `edit-link-tag.mjs` `s01` and `link-menu-rows.mjs`), the same in the
/// editor and in the reading view. The first and the last of an external
/// link's menu:
fn open_link_row() -> Item {
    item(
        "Open link in default browser",
        "globe-2",
        Section::Open,
        Pick::OpenLinkInBrowser,
    )
}

fn copy_url_row() -> Item {
    item("Copy URL", "link", Section::Info, Pick::CopyUrl)
}

/// The first of a dangling link's.
fn create_file_row() -> Item {
    item("Create this file", "file", Section::Open, Pick::CreateFile)
}

/// The editor menu for a click, in Obsidian's order.
///
/// **Format**, **Paragraph** and **Insert** open their submenus
/// ([`format_rows`], [`paragraph_rows`], [`insert_rows`]); on a wikilink
/// **Copy path** opens its submenu of three ([`copy_path_row`], seen there
/// on 1.15.1, `search-copy-path.mjs` `s05`). **Edit link** and **Edit tag**
/// stand where Format does on a link and on a tag, and only select what one
/// would retype. A link that names no file has its own rows around the text's
/// ([`open_link_row`], [`copy_url_row`], [`create_file_row`]). Left out:
/// **Start presentation** (no presentation mode). Dropping the only row of a
/// section drops its separator with it, which is why the pair the capture has
/// between Start presentation and the system rows is one separator here.
fn editor_items(click: &EditorClick) -> Vec<Item> {
    use Pick as P;
    use Section as S;
    let on_link = matches!(click.spot, Spot::Link(_));
    let mut out = Vec::new();
    // A misspelled word (observed 2026-11-15): up to three corrections,
    // `lucide-repeat`, or a disabled "No suggestions..." when there are
    // none; then "Add to dictionary"; then the rest of the menu.
    if let Some(hit) = &click.spelling {
        if hit.suggestions.is_empty() {
            out.push(Item {
                disabled: true,
                ..item("No suggestions...", "", S::Correction, P::Correction(0))
            });
        }
        for (i, s) in hit.suggestions.iter().enumerate().take(3) {
            out.push(Item {
                label: s.clone().into(),
                ..item("", "repeat", S::Correction, P::Correction(i as u8))
            });
        }
        out.push(item(
            "Add to dictionary",
            "folder-tree",
            S::Spellcheck,
            P::AddToDictionary,
        ));
    }
    if on_link {
        out.push(item(
            "Open in new tab",
            "file-plus",
            S::Open,
            P::OpenInNewTab,
        ));
        out.push(item(
            "Open to the right",
            "separator-vertical",
            S::Open,
            P::OpenToRight,
        ));
        out.push(item(
            "Open in new window",
            "picture-in-picture-2",
            S::Open,
            P::OpenInNewWindow,
        ));
    }
    match click.spot {
        Spot::External(_) | Spot::Reference(_) => out.push(open_link_row()),
        Spot::Dangling(_) => out.push(create_file_row()),
        _ => {}
    }
    out.push(item("Add link", "link", S::SelectionLink, P::AddLink));
    out.push(item(
        "Add external link",
        "external-link",
        S::SelectionLink,
        P::AddExternalLink,
    ));
    if !click.selection.is_empty() {
        // Obsidian quotes the selected text in curly quotes.
        out.push(Item {
            label: format!("Search for \u{201c}{}\u{201d}", click.selection).into(),
            icon: "search",
            section: S::Selection,
            pick: P::SearchForSelection,
            disabled: false,
            warning: false,
            checked: false,
            submenu: Vec::new(),
            swatch: None,
        });
        out.push(item(
            "Extract current selection...",
            "git-branch-plus",
            S::Selection,
            P::ExtractSelection,
        ));
    }
    // Format, Paragraph and Insert. A link's and a tag's menus put Edit
    // link or Edit tag where Format sits (`edit-link-tag.mjs`, `s01`).
    // A reference link's has neither.
    out.extend(match click.spot {
        Spot::Text => Some(Item {
            submenu: format_rows(&click.checks),
            ..item("Format", "paintbrush", S::Selection, P::Command(""))
        }),
        Spot::Link(_) | Spot::External(_) | Spot::Dangling(_) | Spot::OtherLink => Some(item(
            "Edit link",
            "text-cursor-input",
            S::Selection,
            P::EditLink,
        )),
        Spot::Tag(_) => Some(item(
            "Edit tag",
            "text-cursor-input",
            S::Selection,
            P::EditLink,
        )),
        Spot::Reference(_) => None,
    });
    out.push(Item {
        submenu: paragraph_rows(&click.checks),
        ..item("Paragraph", "pilcrow", S::Selection, P::Command(""))
    });
    out.push(Item {
        submenu: insert_rows(),
        ..item("Insert", "list-plus", S::Selection, P::Command(""))
    });
    // `lucide-box-select` is Lucide's deprecated alias of `square-dashed`,
    // from its own alias data, the way `lucide-edit-3` is `pen-line`.
    for (label, icon, pick, needs_selection) in [
        ("Cut", "scissors", P::Cut, true),
        ("Copy", "copy", P::Copy, true),
        ("Paste", "clipboard-check", P::Paste, false),
        (
            "Paste as plain text",
            "clipboard-type",
            P::PastePlain,
            false,
        ),
        ("Select all", "square-dashed", P::SelectAll, false),
    ] {
        out.push(Item {
            disabled: needs_selection && !click.selected,
            ..item(label, icon, S::Clipboard, pick)
        });
    }
    if matches!(click.spot, Spot::External(_) | Spot::Reference(_)) {
        out.push(copy_url_row());
    }
    if on_link {
        out.push(copy_path_row(false));
        out.push(item("Rename...", "pen-line", S::Action, P::Rename));
        out.push(item("Move file to...", "folder-tree", S::Action, P::Move));
        out.push(item("Bookmark...", "bookmark", S::Action, P::Bookmark));
        out.push(item(
            "Open in default app",
            "arrow-up-right",
            S::System,
            P::OpenInDefaultApp,
        ));
        out.push(item(
            "Show in system explorer",
            "arrow-up-right",
            S::System,
            P::ShowInSystemExplorer,
        ));
        out.push(item(
            "Reveal file in navigation",
            "folder-open",
            S::System,
            P::RevealInNavigation,
        ));
    }
    out
}

/// A table cell's own rows (Obsidian 1.15.1, `table-menu.mjs` `t01`):
/// **Row** and **Column** in `table`, both `lucide-table`, then the two
/// sorts in `table-sort`. Row's submenu is Add row above and below
/// (`table-add`), Move row up and down (`table-move`), Duplicate row and
/// Delete row (`table-modify`); Column's is Add column to the left and to
/// the right, Move column left and right, Align left, center and right
/// (`table-align`), Duplicate column and Delete column. A move with nowhere
/// to go is left out, and its separator with the pair. Every row is the
/// table command of its name, and each rewrote the note as that command
/// does (`t03`, `t06`, `t09`); the sorts have no command.
fn table_rows(spot: &TableSpot) -> Vec<Item> {
    use scoria_text::table::TableCommand as C;
    let row = |label, icon, group, cmd| item(label, icon, Section::Group(group), Pick::Table(cmd));
    let mut rows = vec![
        row("Add row above", "panel-top-close", 0, C::RowBefore),
        row("Add row below", "panel-bottom-close", 0, C::RowAfter),
    ];
    if spot.row_up {
        rows.push(row("Move row up", "arrow-up", 1, C::RowUp));
    }
    if spot.row_down {
        rows.push(row("Move row down", "arrow-down", 1, C::RowDown));
    }
    rows.push(row("Duplicate row", "copy", 2, C::RowCopy));
    rows.push(row("Delete row", "trash-2", 2, C::RowDelete));
    let mut columns = vec![
        row(
            "Add column to the left",
            "panel-left-close",
            0,
            C::ColBefore,
        ),
        row(
            "Add column to the right",
            "panel-right-close",
            0,
            C::ColAfter,
        ),
    ];
    if spot.col_left {
        columns.push(row("Move column left", "arrow-left", 1, C::ColLeft));
    }
    if spot.col_right {
        columns.push(row("Move column right", "arrow-right", 1, C::ColRight));
    }
    columns.extend([
        row("Align left", "align-left", 2, C::AlignLeft),
        row("Align center", "align-center", 2, C::AlignCenter),
        row("Align right", "align-right", 2, C::AlignRight),
        row("Duplicate column", "copy", 3, C::ColCopy),
        row("Delete column", "trash-2", 3, C::ColDelete),
    ]);
    vec![
        Item {
            submenu: rows,
            ..item("Row", "table", Section::Table, Pick::Command(""))
        },
        Item {
            submenu: columns,
            ..item("Column", "table", Section::Table, Pick::Command(""))
        },
        item(
            "Sort by column (A to Z)",
            "arrow-down-az",
            Section::TableSort,
            Pick::Table(C::SortAscending),
        ),
        item(
            "Sort by column (Z to A)",
            "arrow-up-za",
            Section::TableSort,
            Pick::Table(C::SortDescending),
        ),
    ]
}

/// A submenu row that runs `id`.
fn command_row(label: &'static str, icon: &'static str, group: u8, id: &'static str) -> Item {
    item(label, icon, Section::Group(group), Pick::Command(id))
}

/// Format's rows (Obsidian 1.15.1, `focus-random-menu.mjs` `s04`), with
/// Highlight's own six colours and Default under it (`s05`). Obsidian's
/// `code-2` is Lucide's `code-xml`.
fn format_rows(checks: &MenuChecks) -> Vec<Item> {
    use scoria_markdown::HighlightColor as C;
    let mut highlight = vec![command_row(
        "Default",
        "highlighter",
        0,
        "editor:toggle-highlight",
    )];
    for (label, color, id) in [
        ("Red", C::Red, "editor:toggle-highlight-red"),
        ("Orange", C::Orange, "editor:toggle-highlight-orange"),
        ("Yellow", C::Yellow, "editor:toggle-highlight-yellow"),
        ("Green", C::Green, "editor:toggle-highlight-green"),
        ("Blue", C::Blue, "editor:toggle-highlight-blue"),
        ("Purple", C::Purple, "editor:toggle-highlight-purple"),
    ] {
        highlight.push(Item {
            swatch: Some(color),
            ..command_row(label, "", 0, id)
        });
    }
    vec![
        Item {
            checked: checks.bold,
            ..command_row("Bold", "bold", 0, "editor:toggle-bold")
        },
        Item {
            checked: checks.italic,
            ..command_row("Italic", "italic", 0, "editor:toggle-italics")
        },
        command_row(
            "Strikethrough",
            "strikethrough",
            0,
            "editor:toggle-strikethrough",
        ),
        Item {
            submenu: highlight,
            ..command_row("Highlight", "highlighter", 0, "")
        },
        Item {
            checked: checks.code,
            ..command_row("Code", "code-xml", 1, "editor:toggle-code")
        },
        command_row("Math", "sigma", 1, "editor:toggle-inline-math"),
        command_row("Comment", "percent", 1, "editor:toggle-comments"),
        command_row("Clear formatting", "eraser", 2, "editor:clear-formatting"),
    ]
}

/// Paragraph's rows: the three lists, the six headings and Body (which
/// is `editor:set-heading-0`, "Remove heading"), then Quote. Obsidian's
/// `check-square` is Lucide's `square-check`.
fn paragraph_rows(checks: &MenuChecks) -> Vec<Item> {
    let mut out = vec![
        command_row("Bullet list", "list", 0, "editor:toggle-bullet-list"),
        command_row(
            "Numbered list",
            "list-ordered",
            0,
            "editor:toggle-numbered-list",
        ),
        command_row(
            "Task list",
            "square-check",
            0,
            "editor:toggle-checklist-status",
        ),
    ];
    for (level, label, icon, id) in [
        (1, "Heading 1", "heading-1", "editor:set-heading-1"),
        (2, "Heading 2", "heading-2", "editor:set-heading-2"),
        (3, "Heading 3", "heading-3", "editor:set-heading-3"),
        (4, "Heading 4", "heading-4", "editor:set-heading-4"),
        (5, "Heading 5", "heading-5", "editor:set-heading-5"),
        (6, "Heading 6", "heading-6", "editor:set-heading-6"),
        (0, "Body", "text", "editor:set-heading-0"),
    ] {
        out.push(Item {
            checked: checks.heading == level,
            ..command_row(label, icon, 1, id)
        });
    }
    out.push(command_row("Quote", "quote", 2, "editor:toggle-blockquote"));
    out
}

/// Insert's rows. Obsidian's `file-signature` and `sigma-square` are
/// Lucide's `file-pen-line` and `square-sigma`.
fn insert_rows() -> Vec<Item> {
    vec![
        command_row("Footnote", "file-pen-line", 0, "editor:insert-footnote"),
        command_row("Table", "table", 0, "editor:insert-table"),
        command_row("Callout", "quote", 0, "editor:insert-callout"),
        command_row(
            "Horizontal rule",
            "minus",
            0,
            "editor:insert-horizontal-rule",
        ),
        command_row("Code block", "code", 1, "editor:insert-codeblock"),
        command_row("Math block", "square-sigma", 1, "editor:insert-mathblock"),
        command_row("New base", "layout-list", 1, "bases:insert"),
    ]
}

/// How many separators sit above an item given the section above it: one
/// wherever the section changes, and two above [`Section::Danger`] for the
/// empty section Obsidian puts there, which a plugin's rows with no section
/// fill.
pub fn separators_above(previous: Option<Section>, section: Section) -> usize {
    match previous {
        None => 0,
        Some(p) if p == section => 0,
        Some(Section::Bare) => 1,
        Some(_) if section == Section::Danger => 2,
        Some(_) => 1,
    }
}

/// The menu as a reader sees it: a `---` per separator, then each item's
/// label. Comparing this against the spec's own tables is what the tests
/// do, and what the control socket reports.
#[cfg(test)]
pub fn drawn(target: &Target) -> Vec<String> {
    drawn_items(&items(target))
}

/// [`drawn`] of a list of rows: a menu's own with its plugins' among them.
pub fn drawn_items(items: &[Item]) -> Vec<String> {
    let mut out = Vec::new();
    let mut previous = None;
    for item in items {
        for _ in 0..separators_above(previous, item.section) {
            out.push("---".to_string());
        }
        previous = Some(item.section);
        out.push(item.label.to_string());
    }
    out
}

/// The submenus showing: `row` is the menu's row whose submenu is open,
/// `nested` the row of that submenu whose own submenu is (the editor menu's
/// Format > Highlight). Obsidian opens one at a time at each depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Submenu {
    pub row: Option<usize>,
    pub nested: Option<usize>,
}

/// An open menu: where it is and what it was opened on.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub position: Point<Pixels>,
    /// Which row's submenu is showing beside it, and which of that
    /// submenu's rows has its own open: the pointer rests on the row, or
    /// did last.
    pub submenu: Submenu,
    /// Which corner of the list sits at `position`: the top-left for a
    /// right click, the top-right for a menu hung under a button at the
    /// window's right edge, the way the view header's **More options**
    /// opens right-aligned under its button.
    pub anchor: Anchor,
    pub target: Target,
    /// The rows community plugins added as it opened.
    pub plugin_rows: Vec<PluginRow>,
}

impl Menu {
    /// A menu at `position` on `target`, with no submenu open and no
    /// plugin's rows yet.
    pub fn new(position: Point<Pixels>, anchor: Anchor, target: Target) -> Menu {
        Menu {
            position,
            submenu: Submenu::default(),
            anchor,
            target,
            plugin_rows: Vec::new(),
        }
    }

    /// Its rows as drawn: the target's, and the plugins' among them.
    pub fn items(&self) -> Vec<Item> {
        with_plugin_rows(&self.target, items(&self.target), &self.plugin_rows)
    }
}

/// The open menu as the control socket sees it: what it was opened on and
/// the rows a reader would see, `"---"` per separator. Without this a
/// harness can right-click but cannot read back what came up, which is what
/// kept the menus untestable from outside the process.
pub fn describe(menu: &Menu) -> Value {
    let target = match menu.target.unwrapped() {
        Target::File(_) => "file",
        Target::Folder(_) => "folder",
        Target::Blank => "blank",
        Target::Linked(_) => "linked",
        Target::External(_) => "external-link",
        Target::Dangling(_) => "dangling-link",
        Target::Search { file_row: true, .. } => "search-file",
        Target::Search {
            file_row: false, ..
        } => "search-match",
        Target::Editor(click) => match click.spot {
            Spot::Text => "editor",
            Spot::External(_) => "editor-external-link",
            Spot::Reference(_) => "editor-reference-link",
            Spot::Dangling(_) => "editor-dangling-link",
            Spot::OtherLink => "editor-other-link",
            Spot::Tag(_) => "editor-tag",
            Spot::Link(_) => "editor-link",
        },
        Target::View(_) | Target::Note { .. } => "view",
        Target::Leaf { .. } => "leaf",
        Target::Row(_) => "row",
        Target::Property { .. } => "property",
        Target::Rendered { .. } => "rendered-link",
        Target::Table { .. } => "table",
        Target::SideTab { .. } => "side-tab",
        Target::Bookmark { .. } => "bookmark",
        Target::Tab { .. } => "tab",
    };
    let items = menu.items();
    let disabled: Vec<String> = items
        .iter()
        .filter(|i| i.disabled)
        .map(|i| i.label.to_string())
        .collect();
    let not_built: Vec<String> = items
        .iter()
        .filter(|i| i.pick == Pick::NotBuilt)
        .map(|i| i.label.to_string())
        .collect();
    let mut value = json!({
        "target": target,
        "path": menu.target.path(),
        "link": menu.target.link(),
        "items": drawn_items(&items),
        "disabled": disabled,
        "submenu": menu.submenu.row.is_some(),
    });
    // The rows Scoria lists and does not carry out, where a menu has any.
    if !not_built.is_empty() {
        value["not_built"] = json!(not_built);
    }
    if let Target::SideTab { kind, .. } = &menu.target {
        value["kind"] = json!(kind);
    }
    // The cell a table's rows act on, whatever else the menu is on.
    if let Target::Table { spot, .. } = &menu.target {
        value["table"] = json!({ "row": spot.row, "col": spot.col, "field_open": spot.open });
    }
    // The open submenu's rows, so a harness that hovered one can read it.
    if let Some(row) = menu.submenu.row.and_then(|ix| items.get(ix)) {
        value["submenu_items"] = json!(row
            .submenu
            .iter()
            .map(|i| i.label.to_string())
            .collect::<Vec<_>>());
    }
    // What the editor's menu was built from, which no other target has.
    if let Target::Editor(click) = &menu.target {
        value["selection"] = json!(click.selection);
        value["selected"] = json!(click.selected);
        if let Spot::Tag(tag) = &click.spot {
            value["tag"] = json!(tag);
        }
    }
    value
}

/// Core plugin id that owns a context-menu pick, if any.
pub fn plugin_of_pick(pick: Pick) -> Option<&'static str> {
    match pick {
        Pick::Bookmark => Some("bookmarks"),
        Pick::MergeWith | Pick::ExtractSelection => Some("note-composer"),
        Pick::ToggleBacklinksInDocument => Some("backlink"),
        Pick::NewCanvas => Some("canvas"),
        Pick::NewBase => Some("bases"),
        Pick::SearchInFolder => Some("global-search"),
        _ => None,
    }
}

/// The menu drawn at its position over everything else: a press outside it
/// runs `on_close`; a click on a row runs `on_close` and then `on_pick` with
/// the row's [`Pick`]. Rows whose owning core plugin is currently disabled
/// are omitted. The view owns the [`Menu`] and clears it in `on_close`;
/// this only draws.
#[allow(clippy::too_many_arguments)]
pub fn render<V: 'static>(
    menu: &Menu,
    theme: &Theme,
    focus: &FocusHandle,
    viewport_width: Pixels,
    cx: &mut Context<V>,
    on_close: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_pick: impl Fn(&mut V, Pick, &mut Window, &mut Context<V>) + 'static,
    on_submenu: impl Fn(&mut V, Submenu, &mut Context<V>) + 'static,
) -> AnyElement {
    let on_close = Rc::new(on_close);
    let on_pick = Rc::new(on_pick);
    let on_submenu = Rc::new(on_submenu);
    let open = menu.submenu;
    // A submenu opens beside its row on the right, or on the left when the
    // menu stands near the window's right edge and there is no room.
    let flip_submenu = menu.position.x + px(180. + 140.) > viewport_width;
    let over_submenu = OVER_SUBMENU.with(Rc::clone);
    if open.row.is_none() {
        // A menu closed under the pointer never hears the hover end.
        over_submenu.set(false);
    }
    let over_nested = OVER_NESTED.with(Rc::clone);
    if open.nested.is_none() {
        over_nested.set(false);
    }
    let mut list = menu_box_with_submenu(
        // Obsidian's `.menu`: `--menu-background` inside a
        // `--menu-border-color` line, rows in `--text-normal` at the small
        // UI size, icons `--text-muted`, a warning row `--text-error`, the
        // hover wash `--background-modifier-hover` (probe of 2026-11-02).
        div()
            .id("file-menu")
            .flex()
            .flex_col()
            .min_w(px(180.))
            .py_1()
            .bg(theme.tokens.menu_background)
            .border_1()
            .border_color(theme.tokens.menu_border_color)
            .rounded_md()
            .shadow_lg()
            .text_size(px(13.))
            .text_color(theme.tokens.text_normal),
        focus,
        cx,
        {
            let on_close = on_close.clone();
            move |this, cx| on_close(this, cx)
        },
        over_submenu.clone(),
    );
    let visible: Vec<_> = menu
        .items()
        .into_iter()
        .filter(|item| {
            plugin_of_pick(item.pick)
                .is_none_or(|plugin| crate::workspace::core_plugin_enabled_global(cx, plugin))
        })
        .collect();
    let mut previous: Option<Section> = None;
    for (ix, item) in visible.into_iter().enumerate() {
        // Obsidian emits two separators before the danger pair but draws
        // only the first: the second is `display: none` (its rect is zero
        // in every capture, 2026-11-07 `s06`). The model keeps both, so
        // [`drawn`] still matches the DOM; the eye sees one line.
        for n in 0..separators_above(previous, item.section).min(1) {
            list = list.child(
                div()
                    .id(("file-menu-separator", ix * 2 + n))
                    .my_1()
                    .h(px(1.))
                    .w_full()
                    .bg(theme.tokens.background_modifier_border),
            );
        }
        previous = Some(item.section);
        let pick = item.pick;
        let on_close_row = on_close.clone();
        let on_pick_row = on_pick.clone();
        let has_submenu = !item.submenu.is_empty();
        let on_hover = on_submenu.clone();
        // Obsidian's `is-disabled` row: greyed, no hover, and a click on it
        // closes nothing and does nothing.
        let faded = theme.tokens.text_faint;
        let color = if item.warning {
            theme.tokens.text_error
        } else {
            theme.tokens.text_normal
        };
        let mut row = div()
            .id(("file-menu-item", ix))
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .text_color(color)
            .when(item.disabled, |d| d.text_color(faded))
            .when(pick == Pick::NotBuilt, |d| {
                d.tooltip(crate::canvas::menu::tooltip(crate::canvas::menu::NOT_YET))
            })
            .when(!item.disabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            let row = has_submenu.then_some(ix);
                            on_hover(this, Submenu { row, nested: None }, cx);
                        }
                    }))
                    .when(!has_submenu, |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            on_close_row(this, cx);
                            on_pick_row(this, pick, window, cx);
                        }))
                    })
            })
            // "No suggestions..." has no icon; its text keeps the column.
            .child(if item.icon.is_empty() {
                div().size(px(16.)).flex_shrink_0().into_any_element()
            } else {
                crate::assets::icon(
                    item.icon,
                    16.,
                    if item.disabled {
                        faded
                    } else {
                        theme.tokens.text_muted
                    },
                )
                .into_any_element()
            })
            .child(div().flex_1().child(item.label.clone()))
            .when(item.checked, |d| {
                d.child(crate::assets::icon("check", 14., theme.tokens.text_muted))
            })
            .when(has_submenu, |d| {
                d.child(crate::assets::icon(
                    "chevron-right",
                    14.,
                    theme.tokens.text_muted,
                ))
            });
        // The submenu stands beside its row, open while the pointer rested
        // on that row last; its rows pick like the menu's own.
        if has_submenu && open.row == Some(ix) {
            let mut sub = submenu_box(("file-submenu", ix), theme)
                .when(!flip_submenu, |d| d.left(relative(1.)))
                .when(flip_submenu, |d| d.right(relative(1.)))
                .on_hover({
                    let over_submenu = over_submenu.clone();
                    move |hovered: &bool, _, _| over_submenu.set(*hovered)
                });
            let mut sub_previous: Option<Section> = None;
            for (sx, subitem) in item.submenu.iter().enumerate() {
                // A submenu's sections are separated as the menu's are.
                if separators_above(sub_previous, subitem.section) > 0 {
                    sub = sub.child(
                        div()
                            .id(("file-submenu-separator", ix * 64 + sx))
                            .my_1()
                            .h(px(1.))
                            .w_full()
                            .bg(theme.tokens.background_modifier_border),
                    );
                }
                sub_previous = Some(subitem.section);
                let nested_rows = !subitem.submenu.is_empty();
                let on_hover = on_submenu.clone();
                let mut subrow = submenu_row(
                    ("file-submenu-item", ix * 64 + sx),
                    subitem,
                    theme,
                    cx,
                    on_close.clone(),
                    on_pick.clone(),
                )
                .relative()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        let nested = nested_rows.then_some(sx);
                        on_hover(
                            this,
                            Submenu {
                                row: Some(ix),
                                nested,
                            },
                            cx,
                        );
                    }
                }));
                if nested_rows && open.nested == Some(sx) {
                    let mut nested = submenu_box(("file-nested-submenu", ix * 64 + sx), theme)
                        .when(!flip_submenu, |d| d.left(relative(1.)))
                        .when(flip_submenu, |d| d.right(relative(1.)))
                        .on_hover({
                            let over_nested = over_nested.clone();
                            move |hovered: &bool, _, _| over_nested.set(*hovered)
                        });
                    for (nx, nitem) in subitem.submenu.iter().enumerate() {
                        nested = nested.child(submenu_row(
                            ("file-nested-item", (ix * 64 + sx) * 64 + nx),
                            nitem,
                            theme,
                            cx,
                            on_close.clone(),
                            on_pick.clone(),
                        ));
                    }
                    subrow = subrow.child(nested);
                }
                sub = sub.child(subrow);
            }
            row = row.child(sub);
        }
        list = list.child(row);
    }
    // A menu that does not fit turns over its point rather than sliding
    // along the window's edge: one too low for the room below opens upward
    // with its bottom at the point, one too wide for the room on the right
    // opens leftward with its right edge there (Obsidian 1.15.1, a right
    // click and `editor:context-menu` alike, `focus-random-menu.mjs` `s02`;
    // Obsidian's right edge sits 4 px further left). gpui's default fit,
    // `SwitchAnchor`, is exactly that turn, and it still snaps to the
    // window when neither side has room.
    deferred(
        anchored()
            .position(menu.position)
            .anchor(menu.anchor)
            .child(list),
    )
    .with_priority(1)
    .into_any_element()
}

/// What a submenu row runs when it closes the menu, and then when it picks.
type OnClose<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;
type OnPick<V> = Rc<dyn Fn(&mut V, Pick, &mut Window, &mut Context<V>)>;

/// A submenu's box, beside the row that opens it.
fn submenu_box(id: (&'static str, usize), theme: &Theme) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .top(px(-6.))
        .flex()
        .flex_col()
        .min_w(px(126.))
        .py_1()
        .bg(theme.tokens.menu_background)
        .border_1()
        .border_color(theme.tokens.menu_border_color)
        .rounded_md()
        .shadow_lg()
        .occlude()
}

/// One row of a submenu: its icon (or the colour swatch a highlight row
/// wears), its label, a check or a chevron. A row with rows of its own
/// opens them on hover and picks nothing itself.
fn submenu_row<V: 'static>(
    id: (&'static str, usize),
    item: &Item,
    theme: &Theme,
    cx: &mut Context<V>,
    on_close: OnClose<V>,
    on_pick: OnPick<V>,
) -> Stateful<gpui::Div> {
    let pick = item.pick;
    let has_rows = !item.submenu.is_empty();
    let icon = match item.swatch {
        Some(color) => div()
            .size(px(16.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme.highlight_color(color)),
            )
            .into_any_element(),
        None => crate::assets::icon(item.icon, 16., theme.tokens.text_muted).into_any_element(),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .text_color(theme.tokens.text_normal)
        .cursor_pointer()
        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
        .when(!has_rows, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| {
                on_close(this, cx);
                on_pick(this, pick, window, cx);
            }))
        })
        .child(icon)
        .child(div().flex_1().child(item.label.clone()))
        .when(item.checked, |d| {
            d.child(crate::assets::icon("check", 14., theme.tokens.text_muted))
        })
        .when(has_rows, |d| {
            d.child(crate::assets::icon(
                "chevron-right",
                14.,
                theme.tokens.text_muted,
            ))
        })
}

// ----- "Show in system explorer" --------------------------------------------

/// A `file://` URL for an absolute path, every byte outside RFC 3986's
/// unreserved set and the `/` percent-encoded — spaces, `#`, `?`, `%` and
/// anything non-ASCII included — so a file manager reads the name back
/// exactly, which `ShowItems` needs since it selects the file by it. Only
/// the Linux call wants one, so a Windows path's drive and backslashes are
/// not special-cased here.
pub fn file_url(absolute: &Path) -> String {
    let text = absolute.to_string_lossy();
    let mut url = String::from("file://");
    for &byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// One command line that selects a file in the desktop's file manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reveal {
    pub program: &'static str,
    pub args: Vec<String>,
}

/// The command lines that select `absolute` in the desktop's file manager,
/// in the order to try them: each but the last must spawn and exit 0 or the
/// next is tried; the last is spawned and let go, the way "Open in default
/// app" is, because the handler it starts outlives this process.
///
/// Linux asks the session bus's `org.freedesktop.FileManager1.ShowItems`
/// through `dbus-send`, which every mainstream file manager answers, and
/// falls back to `xdg-open` on the containing folder where nothing does.
/// macOS has `open -R`; Windows has `explorer /select,<path>`, one argument
/// with the comma attached. No crate is added for this.
pub fn reveal_commands(absolute: &Path) -> Vec<Reveal> {
    if cfg!(target_os = "macos") {
        vec![Reveal {
            program: "open",
            args: vec!["-R".into(), absolute.display().to_string()],
        }]
    } else if cfg!(target_os = "windows") {
        vec![Reveal {
            program: "explorer",
            args: vec![format!("/select,{}", absolute.display())],
        }]
    } else {
        linux_reveal_commands(absolute)
    }
}

fn linux_reveal_commands(absolute: &Path) -> Vec<Reveal> {
    let parent: PathBuf = absolute
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| absolute.to_path_buf());
    vec![
        Reveal {
            program: "dbus-send",
            args: vec![
                "--session".into(),
                "--print-reply".into(),
                "--dest=org.freedesktop.FileManager1".into(),
                "/org/freedesktop/FileManager1".into(),
                "org.freedesktop.FileManager1.ShowItems".into(),
                format!("array:string:{}", file_url(absolute)),
                "string:".into(),
            ],
        },
        Reveal {
            program: "xdg-open",
            args: vec![parent.display().to_string()],
        },
    ]
}

/// Runs [`reveal_commands`] in order and reports the error of the last,
/// if it could not be spawned either. Blocking: the D-Bus call waits for the
/// file manager's reply, so callers run this off the UI thread.
pub fn show_in_system_explorer(absolute: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let commands = reveal_commands(absolute);
    let last = commands.len().saturating_sub(1);
    let mut err = String::new();
    for (ix, reveal) in commands.into_iter().enumerate() {
        #[allow(clippy::disallowed_methods)] // the desktop's file manager, by a name of Scoria's
        let mut command = Command::new(reveal.program);
        command
            .args(&reveal.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if ix == last {
            return command
                .spawn()
                .map(drop)
                .map_err(|e| format!("{}: {e}", reveal.program));
        }
        match command.status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => err = format!("{} exited with {status}", reveal.program),
            Err(e) => err = format!("{}: {e}", reveal.program),
        }
    }
    Err(err)
}

/// Opens `dir` itself in the desktop's file manager, which is what the
/// Appearance tab's "Open themes folder" and "Open snippets folder" do.
///
/// Unlike [`show_in_system_explorer`] nothing is selected, so the plain
/// platform opener is the whole command: `xdg-open` on Linux, `open` on
/// macOS and `explorer` on Windows. Blocking in the same way, so callers
/// run it off the UI thread.
pub fn open_folder(dir: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    #[allow(clippy::disallowed_methods)] // the desktop's file manager, by a name of Scoria's
    let mut command = Command::new(program);
    command
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("{program}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AssetSource;

    #[test]
    fn menu_picks_map_to_their_core_plugins() {
        assert_eq!(plugin_of_pick(Pick::Bookmark), Some("bookmarks"));
        assert_eq!(plugin_of_pick(Pick::MergeWith), Some("note-composer"));
        assert_eq!(
            plugin_of_pick(Pick::ExtractSelection),
            Some("note-composer")
        );
        assert_eq!(
            plugin_of_pick(Pick::ToggleBacklinksInDocument),
            Some("backlink")
        );
        assert_eq!(plugin_of_pick(Pick::NewCanvas), Some("canvas"));
        assert_eq!(plugin_of_pick(Pick::NewBase), Some("bases"));
        assert_eq!(plugin_of_pick(Pick::SearchInFolder), Some("global-search"));
        assert_eq!(plugin_of_pick(Pick::Rename), None);
        assert_eq!(plugin_of_pick(Pick::Delete), None);
    }

    /// Every sidebar tab's menu, row for row as Obsidian 1.15.1 drew it
    /// (`side-tab-menu.mjs` `t01`), and which rows Scoria runs.
    #[test]
    fn a_side_tabs_menu_has_obsidians_rows_for_its_pane() {
        let side = |kind, shown, pinned| Target::SideTab {
            kind,
            shown,
            pinned,
            linked: false,
        };
        for kind in ["file-explorer", "search", "tag"] {
            for shown in [false, true] {
                let target = side(kind, shown, false);
                assert_eq!(drawn(&target), ["Close"], "{kind}");
                assert_eq!(items(&target)[0].pick, Pick::CloseTab);
                assert_eq!(target.path(), "");
            }
        }
        let panes = [
            "bookmarks",
            "backlink",
            "outgoing-link",
            "all-properties",
            "outline",
            "file-properties",
            "footnotes",
            "localgraph",
        ];
        for kind in panes {
            assert_eq!(
                drawn(&side(kind, false, false)),
                [
                    "Close",
                    "---",
                    "Pin",
                    "Link with tab...",
                    "---",
                    "Move to new window"
                ],
                "{kind}, not the tab shown"
            );
            let mut rows = items(&side(kind, true, false));
            // The local graph's ends in Copy screenshot after a separator,
            // as the 2026-11-22 probe drew it.
            if kind == "localgraph" {
                let last = rows.pop().unwrap();
                assert_eq!(
                    (last.label.as_ref(), last.icon, last.pick),
                    ("Copy screenshot", "image", Pick::CopyScreenshot)
                );
                assert_eq!(last.section.name(), "action");
            }
            assert_eq!(
                drawn_items(&rows),
                [
                    "Close",
                    "---",
                    "Pin",
                    "Link with tab...",
                    "---",
                    "Move to new window",
                    "Split right",
                    "Split down",
                ],
                "{kind}, the tab shown"
            );
            let icons: Vec<_> = rows.iter().map(|r| (r.icon, r.section.name())).collect();
            assert_eq!(
                icons,
                [
                    ("x", "close"),
                    ("pin", "pane"),
                    ("link", "pane"),
                    ("picture-in-picture", "open"),
                    ("separator-vertical", "open"),
                    ("separator-horizontal", "open"),
                ]
            );
            // Close runs everywhere; Pin where a pin is only the flag and
            // on the panes that follow a note, which run Link with tab too.
            let follows = matches!(
                kind,
                "backlink" | "outgoing-link" | "outline" | "file-properties"
            );
            let pin_runs = follows || matches!(kind, "bookmarks" | "all-properties");
            let picks: Vec<_> = rows.iter().map(|r| (r.pick, r.disabled)).collect();
            assert_eq!(
                picks,
                [
                    (Pick::CloseTab, false),
                    if pin_runs {
                        (Pick::TogglePin, false)
                    } else {
                        (Pick::NotBuilt, true)
                    },
                    if follows {
                        (Pick::LinkWithTab, false)
                    } else {
                        (Pick::NotBuilt, true)
                    },
                    (Pick::NotBuilt, true),
                    // Obsidian's own disabled row.
                    (Pick::SplitRight, true),
                    (Pick::NotBuilt, true),
                ],
                "{kind}"
            );
        }
        assert_eq!(drawn(&side("bookmarks", true, true))[2], "Unpin");
        // A linked pane's row is Unlink tab, after Pin or Unpin
        // (`side-pane-own-note.mjs` `p04`, `p06`).
        for pinned in [false, true] {
            let linked = Target::SideTab {
                kind: "outline",
                shown: true,
                pinned,
                linked: true,
            };
            let rows = items(&linked);
            assert_eq!(rows[1].label, if pinned { "Unpin" } else { "Pin" });
            assert_eq!(
                (
                    &*rows[2].label,
                    rows[2].icon,
                    rows[2].pick,
                    rows[2].disabled
                ),
                ("Unlink tab", "link", Pick::UnlinkTab, false)
            );
        }
    }

    /// [[Specification#The file explorer's context menus]], the file-row
    /// table, minus the one item Scoria has no command for -- Open version
    /// history. Dropping it empties the `view` section, so the separator the
    /// capture has around it is gone too; every other separator is where
    /// Obsidian put it, including the pair above Rename.
    #[test]
    fn the_file_rows_menu_is_obsidians_order_without_the_rows_it_cannot_run() {
        assert_eq!(
            drawn(&Target::File("Notes/Plan.md".into())),
            [
                "Open in new tab",
                "Open to the right",
                "Open in new window",
                "---",
                "Make a copy",
                "Move file to...",
                "Bookmark...",
                "Merge entire file with...",
                "---",
                "Copy path",
                "---",
                "Open in default app",
                "Show in system explorer",
                "---",
                "---",
                "Rename...",
                "Delete",
            ]
        );
    }

    /// The folder-row table, whole. A folder gets no "Open in default app":
    /// the capture has that item on the file row only, and "Show in system
    /// explorer" is its whole `system` section.
    #[test]
    fn the_folder_rows_menu_is_obsidians_order() {
        assert_eq!(
            drawn(&Target::Folder("Notes".into())),
            [
                "New note",
                "New folder",
                "New canvas",
                "New base",
                "---",
                "Make a copy",
                "Move folder to...",
                "Search in folder",
                "Bookmark...",
                "---",
                "Copy path",
                "---",
                "Show in system explorer",
                "---",
                "---",
                "Rename...",
                "Delete",
            ]
        );
    }

    /// "The empty space below the last row gives only the four
    /// `action-primary` items" -- so no separators at all, and every one of
    /// them rooted at the vault.
    #[test]
    fn the_empty_space_offers_the_four_creation_items_at_the_root() {
        assert_eq!(
            drawn(&Target::Blank),
            ["New note", "New folder", "New canvas", "New base"]
        );
        assert_eq!(Target::Blank.path(), "");
    }

    /// The 2026-10-22 probe's `s13-context-menu`, read off a Links row of
    /// the Outgoing links pane (`results/2026-10-22-outgoing-links.json`),
    /// whole: Rename sits with Move and Bookmark under one separator rather
    /// than in a `danger` pair, there is no Make a copy and no Delete, and
    /// "Reveal file in navigation" closes the list.
    #[test]
    fn a_linked_rows_menu_is_the_probes_list() {
        assert_eq!(
            drawn(&Target::Linked("Notes/Plan.md".into())),
            [
                "Open in new tab",
                "Open to the right",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "---",
                "Copy path",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
            ]
        );
    }

    /// A Search pane result's two menus, as Obsidian 1.15.1 drew them on a
    /// real right click (`2026-11-16-bases-cells-search-menu.json`, `s07`):
    /// the file row's ends "Delete file" in the danger pair, then "Copy
    /// path"; a match row's is the same without Delete, and both act on
    /// the file.
    #[test]
    fn a_search_results_menus_are_the_probes_lists() {
        let match_row = [
            "Open in new tab",
            "Open to the right",
            "Open in new window",
            "---",
            "Rename...",
            "Move file to...",
            "Bookmark...",
            "---",
            "Open in default app",
            "Show in system explorer",
            "Reveal file in navigation",
            "---",
            "Copy path",
        ];
        let target = |file_row| Target::Search {
            path: "search/One.md".into(),
            file_row,
        };
        assert_eq!(drawn(&target(false)), match_row);
        let mut file_row: Vec<&str> = match_row[..11].to_vec();
        file_row.extend(["---", "---", "Delete file", "---", "Copy path"]);
        assert_eq!(drawn(&target(true)), file_row);
        assert_eq!(target(false).path(), "search/One.md");
        let delete = items(&target(true))
            .into_iter()
            .find(|i| i.pick == Pick::Delete)
            .expect("the file row deletes");
        assert!(delete.warning);
        assert_eq!(delete.icon, "trash-2");
        assert!(!items(&target(false)).iter().any(|i| i.pick == Pick::Delete));
    }

    /// Copy path opens Obsidian's submenu of three on every file menu a
    /// probe has opened it on — a Search result's file and match rows
    /// (1.15.1, `bases-cells-search-menu.mjs` `s08`), the Files view's file
    /// row (1.15.0, `search-copy-path.mjs` `s03`), the tab header and the
    /// view header, a wikilink in the editor, a reading-view link and a
    /// Backlinks row (1.15.1, `s04`-`s06`) — each row with its icon and the
    /// copy it stands for; a folder's has the two path rows alone, and
    /// *from vault folder* drops a note's `.md` only.
    #[test]
    fn copy_path_is_obsidians_submenu_on_every_probed_menu() {
        let three = ["as Obsidian URL", "from vault folder", "from system root"];
        let copy_of = |target: &Target| {
            items(target)
                .into_iter()
                .find(|i| i.label == "Copy path")
                .unwrap_or_else(|| panic!("no Copy path on {target:?}"))
        };
        let tab = Target::Tab {
            group: 1,
            ix: 0,
            path: "search/One.md".into(),
            tabs: 1,
            pinned: false,
            active: true,
            backlinks: Some(false),
            linked: false,
        };
        let link = Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Link("search/One.md".into()),
            selection: String::new(),
            selected: false,
            spelling: None,
        });
        for target in [
            Target::Search {
                path: "search/One.md".into(),
                file_row: true,
            },
            Target::Search {
                path: "search/One.md".into(),
                file_row: false,
            },
            Target::File("search/One.md".into()),
            Target::File("search/Board.canvas".into()),
            Target::View("search/One.md".into()),
            Target::Note {
                path: "search/One.md".into(),
                backlinks: false,
            },
            tab,
            link,
            Target::Linked("Linker.md".into()),
        ] {
            let copy = copy_of(&target);
            assert_eq!(copy.icon, "clipboard", "{target:?}");
            assert_eq!(copy.section, Section::Unsectioned, "{target:?}");
            assert_eq!(submenu_drawn(&copy.submenu), three, "{target:?}");
            let picks: Vec<(&str, Pick)> = copy.submenu.iter().map(|i| (i.icon, i.pick)).collect();
            assert_eq!(
                picks,
                [
                    ("link", Pick::CopyPathAs(CopyAs::ObsidianUrl)),
                    ("vault", Pick::CopyPathAs(CopyAs::VaultFolder)),
                    ("hard-drive", Pick::CopyPathAs(CopyAs::SystemRoot)),
                ],
                "{target:?}"
            );
            for row in &copy.submenu {
                let path = format!("icons/{}.svg", row.icon);
                assert!(
                    crate::assets::Assets.load(&path).unwrap().is_some(),
                    "{path} is not bundled"
                );
            }
        }
        // A Search result's Copy path is still the menu's last row.
        let search = items(&Target::Search {
            path: "search/One.md".into(),
            file_row: false,
        });
        assert_eq!(search.last().unwrap().label, "Copy path");
        // A folder has no URL.
        let folder = copy_of(&Target::Folder("search/Sub".into()));
        assert_eq!(
            submenu_drawn(&folder.submenu),
            ["from vault folder", "from system root"]
        );
        assert_eq!(vault_folder_text("search/One.md"), "search/One");
        assert_eq!(
            vault_folder_text("search/Board.canvas"),
            "search/Board.canvas"
        );
        assert_eq!(vault_folder_text("search/Paper.pdf"), "search/Paper.pdf");
        assert_eq!(vault_folder_text("search/One.md.md"), "search/One.md");
        // A Bases row's menu, never probed for it, keeps the flat row.
        let row = copy_of(&Target::Row("Notes/Plan.md".into()));
        assert!(row.submenu.is_empty());
        assert_eq!(row.pick, Pick::CopyPath);
    }

    /// The view header's More options over a base leaf (`s02` `moreOptions`,
    /// 2026-11-01), minus Open version history: the splits and the window
    /// row, Rename with Move and Bookmark, Copy path, Open linked view, the
    /// three system rows, and "Delete file" after the danger pair.
    #[test]
    fn a_base_leafs_more_options_is_the_probes_list_without_the_rows_it_cannot_run() {
        assert_eq!(
            drawn(&Target::View("Shelf/Rocks.base".into())),
            [
                "Split right",
                "Split down",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "---",
                "Copy path",
                "---",
                "Open linked view",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
                "---",
                "---",
                "Delete file",
            ]
        );
        assert_eq!(
            Target::View("Shelf/Rocks.base".into()).path(),
            "Shelf/Rocks.base"
        );
    }

    /// Obsidian 1.15.1's More options on the other leaf kinds
    /// (`2026-12-12-interface-tab.json`, `s05`): a PDF, an image, an audio
    /// file and a video take the base leaf's menu; a canvas's adds Export
    /// as image after Bookmark...; the graph's and the empty tab's are
    /// their splits, the graph's with Copy screenshot (`lucide-image`) and
    /// Bookmark... after a separator, a local graph's with Copy screenshot.
    #[test]
    fn the_other_leaf_kinds_more_options_are_the_probes() {
        let base = drawn(&Target::View("Shelf/Rocks.base".into()));
        for path in ["Doc.pdf", "Shot.png", "Tone.mp3", "Clip.mp4"] {
            assert_eq!(drawn(&Target::View(path.into())), base, "{path}");
        }
        let canvas = drawn(&Target::View("Board.canvas".into()));
        let at = canvas.iter().position(|r| r == "Bookmark...").unwrap();
        assert_eq!(canvas[at + 1], "Export as image");
        assert_eq!(canvas.len(), base.len() + 1);
        let export = items(&Target::View("Board.canvas".into()))
            .into_iter()
            .find(|i| i.label == "Export as image")
            .unwrap();
        assert_eq!(export.pick, Pick::Command("canvas:export-as-image"));
        assert_eq!(export.icon, "image");
        let leaf = |graph, local_graph| Target::Leaf { graph, local_graph };
        assert_eq!(
            drawn(&leaf(true, false)),
            [
                "Split right",
                "Split down",
                "---",
                "Copy screenshot",
                "Bookmark..."
            ]
        );
        let shot = items(&leaf(true, false))
            .into_iter()
            .find(|i| i.label == "Copy screenshot")
            .unwrap();
        assert_eq!((shot.icon, shot.pick), ("image", Pick::CopyScreenshot));
        assert_eq!(
            drawn(&leaf(false, true)),
            ["Split right", "Split down", "---", "Copy screenshot"]
        );
        assert_eq!(drawn(&leaf(false, false)), ["Split right", "Split down"]);
        assert_eq!(leaf(true, false).path(), "");
    }

    fn tab(path: &str, ix: usize, tabs: usize, pinned: bool, active: bool) -> Target {
        Target::Tab {
            group: 1,
            ix,
            path: path.into(),
            tabs,
            pinned,
            active,
            backlinks: None,
            linked: false,
        }
    }

    /// "Link with tab..." follows Pin on every tab's menu, the inactive
    /// tab's short one too, and reads "Unlink tab" on a linked tab; both
    /// carry `lucide-link` in the `pane` section (2026-11-22,
    /// `link-with-tab.mjs` `s01`, `s04`).
    #[test]
    fn the_tab_menu_links_and_unlinks_after_pin() {
        for active in [true, false] {
            let rows = items(&tab("Alpha.md", 0, 2, false, active));
            let at = rows.iter().position(|i| i.label == "Pin").unwrap();
            let row = &rows[at + 1];
            assert_eq!(row.label, "Link with tab...");
            assert_eq!(row.icon, "link");
            assert_eq!(row.section, Section::Pane);
            assert_eq!(row.pick, Pick::LinkWithTab);
        }
        let linked = match tab("Alpha.md", 0, 1, false, true) {
            Target::Tab {
                group,
                ix,
                path,
                tabs,
                pinned,
                active,
                backlinks,
                ..
            } => Target::Tab {
                group,
                ix,
                path,
                tabs,
                pinned,
                active,
                backlinks,
                linked: true,
            },
            _ => unreachable!(),
        };
        let rows = items(&linked);
        assert_eq!(rows[2].label, "Unlink tab");
        assert_eq!(rows[2].icon, "link");
        assert_eq!(rows[2].pick, Pick::UnlinkTab);
        assert!(!rows.iter().any(|i| i.label == "Link with tab..."));
    }

    /// "Backlinks in document" on an active markdown tab sits after Pin in
    /// the `pane` section, checked while the block shows (the
    /// 2026-11-09 panes probe, `bl` `tabMenu`); an inactive tab has none.
    #[test]
    fn the_tab_menu_has_backlinks_in_document_after_pin() {
        let on = |backlinks, active| Target::Tab {
            group: 1,
            ix: 0,
            path: "Target.md".into(),
            tabs: 1,
            pinned: false,
            active,
            backlinks,
            linked: false,
        };
        let rows = items(&on(Some(true), true));
        let labels: Vec<&str> = rows.iter().take(5).map(|i| i.label.as_ref()).collect();
        assert_eq!(
            labels,
            [
                "Close",
                "Pin",
                "Link with tab...",
                "Backlinks in document",
                "Move to new window"
            ]
        );
        let row = &rows[3];
        assert!(row.checked);
        assert_eq!(row.icon, "links-coming-in");
        assert_eq!(row.section, Section::Pane);
        assert_eq!(row.pick, Pick::ToggleBacklinksInDocument);
        assert!(!items(&on(Some(false), true))[3].checked);
        assert!(!drawn(&on(Some(true), false)).contains(&"Backlinks in document".to_string()));
    }

    /// More options over a markdown leaf: "Backlinks in document" first,
    /// then the view header's rows (`bl` `moreMenu`).
    #[test]
    fn more_options_on_a_note_starts_with_backlinks_in_document() {
        let target = Target::Note {
            path: "Target.md".into(),
            backlinks: false,
        };
        let shown = drawn(&target);
        assert_eq!(
            &shown[..4],
            ["Backlinks in document", "---", "Split right", "Split down"]
        );
        assert!(!items(&target)[0].checked);
        assert_eq!(target.path(), "Target.md");
        let checked = Target::Note {
            path: "Target.md".into(),
            backlinks: true,
        };
        assert!(items(&checked)[0].checked);
    }

    /// The whole More options menu on a note, the probe's list while
    /// editing less the rows `note_items` names as left out; each row the
    /// note's own adds runs a command.
    #[test]
    fn more_options_on_a_note_is_the_probes_list_without_the_rows_it_cannot_run() {
        let target = Target::Note {
            path: "Notes/Target.md".into(),
            backlinks: false,
        };
        assert_eq!(
            drawn(&target),
            [
                "Backlinks in document",
                "---",
                "Split right",
                "Split down",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "Merge entire file with...",
                "Add file property",
                "Export to PDF...",
                "---",
                "Find...",
                "Replace...",
                "---",
                "Copy path",
                "---",
                "Open linked view",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
                "---",
                "---",
                "Delete file",
            ]
        );
        let rows = items(&target);
        let pick = |label: &str| rows.iter().find(|r| r.label == label).unwrap().pick;
        assert_eq!(pick("Add file property"), Pick::AddFileProperty);
        assert_eq!(
            pick("Export to PDF..."),
            Pick::Command("workspace:export-pdf")
        );
        assert_eq!(pick("Find..."), Pick::Find);
        assert_eq!(pick("Replace..."), Pick::Replace);
        assert!(scoria_commands::known_ids().contains(&"workspace:export-pdf"));
    }

    /// The tab header's menu over the middle of three markdown tabs, the
    /// active one (`2026-11-09-tab-header-menu.json`, cases 1 and 2), minus
    /// the rows `tab_items` names as left out.
    #[test]
    fn a_markdown_tabs_menu_is_the_probes_list_without_the_rows_it_cannot_run() {
        let target = tab("Notes/Alpha.md", 1, 3, false, true);
        assert_eq!(
            drawn(&target),
            [
                "Close",
                "Close others",
                "Close tabs after",
                "Close all",
                "---",
                "Pin",
                "Link with tab...",
                "---",
                "Move to new window",
                "Split right",
                "Split down",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "Merge entire file with...",
                "Add file property",
                "---",
                "Find...",
                "Replace...",
                "---",
                "Copy path",
                "---",
                "Open linked view",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
                "---",
                "---",
                "Delete file",
            ]
        );
        assert_eq!(target.path(), "Notes/Alpha.md");
    }

    /// Open linked view's submenu: five rows on a note, Open backlinks alone
    /// on a canvas, a PDF, an image and a base (`open-linked-view.mjs`
    /// `s01`), in the `view` section under `lucide-link`.
    #[test]
    fn open_linked_view_holds_five_rows_on_a_note_and_backlinks_elsewhere() {
        let row = linked_view_row("Notes/Alpha.md");
        assert_eq!((row.icon, row.section), ("link", Section::View));
        let shown: Vec<(&str, &str)> = row
            .submenu
            .iter()
            .map(|i| (i.label.as_ref(), i.icon))
            .collect();
        assert_eq!(
            shown,
            [
                ("Open local graph", "git-fork"),
                ("Open backlinks", "links-coming-in"),
                ("Open outgoing links", "links-going-out"),
                ("Open file properties", "info"),
                ("Open outline", "list"),
            ]
        );
        for path in ["Board.canvas", "doc.pdf", "pic.png", "Table.base"] {
            let row = linked_view_row(path);
            let labels: Vec<&str> = row.submenu.iter().map(|i| i.label.as_ref()).collect();
            assert_eq!(labels, ["Open backlinks"], "{path}");
            assert_eq!(row.submenu[0].pick, Pick::LinkedView(LinkedRow::Backlinks));
        }
    }

    /// The last of two tabs has no Close tabs after; a canvas has no
    /// markdown rows but its Export as image; a pinned tab's row reads Unpin.
    #[test]
    fn a_last_canvas_tab_has_no_close_after_and_no_markdown_rows() {
        assert_eq!(
            drawn(&tab("Board.canvas", 1, 2, true, true)),
            [
                "Close",
                "Close others",
                "Close all",
                "---",
                "Unpin",
                "Link with tab...",
                "---",
                "Move to new window",
                "Split right",
                "Split down",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "Export as image",
                "---",
                "Copy path",
                "---",
                "Open linked view",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
                "---",
                "---",
                "Delete file",
            ]
        );
    }

    /// An inactive tab's menu stops after Move to new window, and an empty
    /// tab's after the splits (cases 2 and 4).
    #[test]
    fn an_inactive_tab_and_an_empty_tab_have_the_short_menus() {
        assert_eq!(
            drawn(&tab("Alpha.md", 0, 3, false, false)),
            [
                "Close",
                "Close others",
                "Close tabs after",
                "Close all",
                "---",
                "Pin",
                "Link with tab...",
                "---",
                "Move to new window",
            ]
        );
        assert_eq!(
            drawn(&tab("", 0, 1, false, true)),
            [
                "Close",
                "---",
                "Pin",
                "Link with tab...",
                "---",
                "Move to new window",
                "Split right",
                "Split down",
            ]
        );
    }

    /// A Bases row's name cell, card or list link (`s24` `linkMenu`), minus
    /// the `view` rows and their separator.
    #[test]
    fn a_bases_rows_menu_is_the_links_list_without_the_rows_it_cannot_run() {
        assert_eq!(
            drawn(&Target::Row("Rocks/Basalt.md".into())),
            [
                "Open in new tab",
                "Open to the right",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "---",
                "Copy path",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
                "---",
                "---",
                "Delete file",
            ]
        );
    }

    /// The All properties row's menu: Rename, Property type with its six
    /// types (the current one checked), a separator, Delete property.
    #[test]
    fn a_property_rows_menu_is_rename_type_and_delete() {
        use scoria_formats::properties::PropertyType;
        let target = Target::Property {
            name: "status".into(),
            ty: Some(PropertyType::Number),
        };
        assert_eq!(
            drawn(&target),
            ["Rename", "Property type", "---", "Delete property"]
        );
        let items = items(&target);
        let types: Vec<(&str, bool)> = items[1]
            .submenu
            .iter()
            .map(|i| (i.label.as_ref(), i.checked))
            .collect();
        assert_eq!(
            types,
            [
                ("Checkbox", false),
                ("Date", false),
                ("Date & time", false),
                ("List", false),
                ("Number", true),
                ("Text", false),
            ]
        );
        assert!(items[2].warning);
        assert!(!items[0].disabled && !items[2].disabled);
        assert_eq!(target.path(), "");
    }

    /// The three keys Obsidian defines keep their menu, but Rename and
    /// Delete property are disabled on them.
    #[test]
    fn the_reserved_keys_cannot_be_renamed_or_deleted() {
        for name in ["tags", "aliases", "cssclasses"] {
            let items = items(&Target::Property {
                name: name.into(),
                ty: None,
            });
            let disabled: Vec<bool> = items.iter().map(|i| i.disabled).collect();
            assert_eq!(disabled, [true, false, true], "{name}");
        }
    }

    /// The editor click the plain menu came from: no selection, plain text.
    fn spelling_click(suggestions: &[&str]) -> Target {
        Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Text,
            selection: "wrold".into(),
            selected: true,
            spelling: Some(crate::spellcheck::SpellHit {
                range: 8..13,
                word: "wrold".into(),
                suggestions: suggestions.iter().map(|s| s.to_string()).collect(),
            }),
        })
    }

    /// The misspelled word's menu as Obsidian 1.15.0 drew it on "wrold"
    /// (`results/2026-11-15-spellcheck.json`, `s02`): the corrections, ---,
    /// Add to dictionary, ---, then the menu of a selected word.
    #[test]
    fn a_misspelled_word_leads_with_its_corrections() {
        let drawn = drawn(&spelling_click(&["world", "wold"]));
        assert_eq!(
            drawn[..9],
            [
                "world",
                "wold",
                "---",
                "Add to dictionary",
                "---",
                "Add link",
                "Add external link",
                "---",
                "Search for \u{201c}wrold\u{201d}"
            ]
        );
        let rows = items(&spelling_click(&["world", "wold"]));
        assert_eq!(rows[0].icon, "repeat");
        assert_eq!(rows[0].pick, Pick::Correction(0));
        assert_eq!(rows[1].pick, Pick::Correction(1));
        assert_eq!(rows[2].icon, "folder-tree");
        assert_eq!(rows[2].pick, Pick::AddToDictionary);
        assert!(!rows.iter().find(|r| r.label == "Copy").unwrap().disabled);
        // No corrections: one disabled row says so.
        let none = items(&spelling_click(&[]));
        assert_eq!(none[0].label, "No suggestions...");
        assert!(none[0].disabled);
        assert_eq!(
            drawn_of(&none)[..3],
            ["No suggestions...", "---", "Add to dictionary"]
        );
    }

    fn drawn_of(items: &[Item]) -> Vec<String> {
        let mut out = Vec::new();
        let mut previous = None;
        for item in items {
            for _ in 0..separators_above(previous, item.section) {
                out.push("---".to_string());
            }
            previous = Some(item.section);
            out.push(item.label.to_string());
        }
        out
    }

    fn plain_click() -> Target {
        Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Text,
            selection: String::new(),
            selected: false,
            spelling: None,
        })
    }

    /// The rows of the editor's clipboard section, which every editor menu
    /// carries, with the labels Obsidian drew disabled marked.
    fn clipboard_rows(target: &Target) -> Vec<(String, bool)> {
        items(target)
            .into_iter()
            .filter(|i| i.section == Section::Clipboard)
            .map(|i| (i.label.to_string(), i.disabled))
            .collect()
    }

    /// The plain menu of `s01-editor-menu-live`: the two link rows, the
    /// three submenu rows, then the clipboard five.
    #[test]
    fn the_editor_menu_is_obsidians_plain_list() {
        assert_eq!(
            drawn(&plain_click()),
            [
                "Add link",
                "Add external link",
                "---",
                "Format",
                "Paragraph",
                "Insert",
                "---",
                "Cut",
                "Copy",
                "Paste",
                "Paste as plain text",
                "Select all",
            ]
        );
    }

    /// A submenu's rows as drawn: its label or `---` between groups, and a
    /// `*` after a checked row and `>` after one with rows of its own.
    fn submenu_drawn(rows: &[Item]) -> Vec<String> {
        let mut out = Vec::new();
        let mut previous = None;
        for row in rows {
            if separators_above(previous, row.section) > 0 {
                out.push("---".to_string());
            }
            previous = Some(row.section);
            let mut label = row.label.to_string();
            if row.checked {
                label.push('*');
            }
            if !row.submenu.is_empty() {
                label.push('>');
            }
            out.push(label);
        }
        out
    }

    /// The three submenus of Obsidian 1.15.1 (`focus-random-menu.mjs`
    /// `s04`, `s05`), each row with the command whose bytes it wrote
    /// (`s06`), and the checks `s07` read on a paragraph line.
    #[test]
    fn the_editor_submenus_are_obsidians_rows_and_run_its_commands() {
        let rows = items(&plain_click());
        let sub = |label: &str| {
            rows.iter()
                .find(|i| i.label == label)
                .map(|i| i.submenu.clone())
                .unwrap()
        };
        let format = sub("Format");
        assert_eq!(
            submenu_drawn(&format),
            [
                "Bold",
                "Italic",
                "Strikethrough",
                "Highlight>",
                "---",
                "Code",
                "Math",
                "Comment",
                "---",
                "Clear formatting",
            ]
        );
        let highlight: Vec<(&str, Pick)> = format[3]
            .submenu
            .iter()
            .map(|i| (i.label.as_ref(), i.pick))
            .collect();
        assert_eq!(
            highlight[0],
            ("Default", Pick::Command("editor:toggle-highlight"))
        );
        assert_eq!(
            highlight[1],
            ("Red", Pick::Command("editor:toggle-highlight-red"))
        );
        assert_eq!(
            highlight[6],
            ("Purple", Pick::Command("editor:toggle-highlight-purple"))
        );
        assert_eq!(
            submenu_drawn(&sub("Paragraph")),
            [
                "Bullet list",
                "Numbered list",
                "Task list",
                "---",
                "Heading 1",
                "Heading 2",
                "Heading 3",
                "Heading 4",
                "Heading 5",
                "Heading 6",
                "Body*",
                "---",
                "Quote",
            ]
        );
        assert_eq!(
            submenu_drawn(&sub("Insert")),
            [
                "Footnote",
                "Table",
                "Callout",
                "Horizontal rule",
                "---",
                "Code block",
                "Math block",
                "New base",
            ]
        );
        let picks: Vec<(String, Pick)> = ["Format", "Paragraph", "Insert"]
            .iter()
            .flat_map(|p| sub(p))
            .filter(|i| i.submenu.is_empty())
            .map(|i| (i.label.to_string(), i.pick))
            .collect();
        for (label, id) in [
            ("Bold", "editor:toggle-bold"),
            ("Italic", "editor:toggle-italics"),
            ("Math", "editor:toggle-inline-math"),
            ("Comment", "editor:toggle-comments"),
            ("Task list", "editor:toggle-checklist-status"),
            ("Body", "editor:set-heading-0"),
            ("Quote", "editor:toggle-blockquote"),
            ("Footnote", "editor:insert-footnote"),
            ("New base", "bases:insert"),
        ] {
            assert!(
                picks.contains(&(label.to_string(), Pick::Command(id))),
                "{label}"
            );
        }
    }

    /// The checks follow the caret: Heading N on a heading line (Body
    /// unchecked), and Bold, Italic and Code inside their spans; a tag's
    /// menu has no Format, a link's neither.
    #[test]
    fn the_submenu_checks_follow_the_caret() {
        let at = |checks: MenuChecks| {
            items(&Target::Editor(EditorClick {
                checks,
                spot: Spot::Text,
                selection: String::new(),
                selected: false,
                spelling: None,
            }))
        };
        let checked = |rows: &[Item], parent: &str| -> Vec<String> {
            rows.iter()
                .find(|i| i.label == parent)
                .unwrap()
                .submenu
                .iter()
                .filter(|i| i.checked)
                .map(|i| i.label.to_string())
                .collect()
        };
        let h3 = at(MenuChecks {
            heading: 3,
            ..MenuChecks::default()
        });
        assert_eq!(checked(&h3, "Paragraph"), ["Heading 3"]);
        assert!(checked(&h3, "Format").is_empty());
        let bold = at(MenuChecks {
            bold: true,
            code: true,
            ..MenuChecks::default()
        });
        assert_eq!(checked(&bold, "Format"), ["Bold", "Code"]);
        assert_eq!(checked(&bold, "Paragraph"), ["Body"]);
    }

    /// "Cut and Copy are drawn disabled with no selection" -- and enabled
    /// with one; Paste, Paste as plain text and Select all never are.
    #[test]
    fn cut_and_copy_are_disabled_only_while_nothing_is_selected() {
        assert_eq!(
            clipboard_rows(&plain_click()),
            [
                ("Cut".to_string(), true),
                ("Copy".to_string(), true),
                ("Paste".to_string(), false),
                ("Paste as plain text".to_string(), false),
                ("Select all".to_string(), false),
            ]
        );
        let live = Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Text,
            selection: "paragraph with".into(),
            selected: true,
            spelling: None,
        });
        assert_eq!(
            clipboard_rows(&live)
                .into_iter()
                .filter(|(_, d)| *d)
                .count(),
            0,
            "with a selection no clipboard row is disabled"
        );
    }

    /// With a selection the `selection` section opens with Obsidian's
    /// quoted Search row and Extract current selection....
    #[test]
    fn a_selection_adds_the_quoted_search_row() {
        let target = Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Text,
            selection: "paragraph with".into(),
            selected: true,
            spelling: None,
        });
        assert_eq!(
            drawn(&target),
            [
                "Add link",
                "Add external link",
                "---",
                "Search for \u{201c}paragraph with\u{201d}",
                "Extract current selection...",
                "Format",
                "Paragraph",
                "Insert",
                "---",
                "Cut",
                "Copy",
                "Paste",
                "Paste as plain text",
                "Select all",
            ]
        );
    }

    /// A right click outside a selection: the Search row is built from the
    /// selection as it was, and Cut and Copy from the one that did not
    /// survive -- both at once, which is what the probe read back.
    #[test]
    fn a_click_outside_the_selection_keeps_the_search_row_and_disables_cut() {
        let target = Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Text,
            selection: "paragraph with".into(),
            selected: false,
            spelling: None,
        });
        assert!(drawn(&target).contains(&"Search for \u{201c}paragraph with\u{201d}".to_string()));
        assert_eq!(
            clipboard_rows(&target)[..2],
            [("Cut".to_string(), true), ("Copy".to_string(), true)]
        );
    }

    /// "On a tag the Format row is replaced by Edit tag; the rest is the
    /// plain menu", and a link that names no file has Edit link there
    /// (`edit-link-tag.mjs`, `s01`, both modes).
    #[test]
    fn edit_tag_and_edit_link_stand_where_format_does() {
        for (spot, label) in [
            (Spot::Tag("project".into()), "Edit tag"),
            (Spot::OtherLink, "Edit link"),
            (Spot::External("https://e.com/".into()), "Edit link"),
            (Spot::Dangling("Nowhere".into()), "Edit link"),
        ] {
            let around = match &spot {
                Spot::External(_) => (
                    vec!["Open link in default browser", "---"],
                    vec!["---", "Copy URL"],
                ),
                Spot::Dangling(_) => (vec!["Create this file", "---"], vec![]),
                _ => (vec![], vec![]),
            };
            let target = Target::Editor(EditorClick {
                checks: MenuChecks::default(),
                spot,
                selection: String::new(),
                selected: false,
                spelling: None,
            });
            let want: Vec<String> = drawn(&plain_click())
                .into_iter()
                .map(|row| match row.as_str() {
                    "Format" => label.to_string(),
                    _ => row,
                })
                .collect();
            let (above, below) = around;
            let want = [above.join("|"), want.join("|"), below.join("|")];
            let want: Vec<&str> = (want.iter().filter(|part| !part.is_empty()))
                .flat_map(|part| part.split('|'))
                .collect();
            assert_eq!(drawn(&target), want);
            assert_eq!(target.path(), "", "it names no file");
            let row = items(&target).into_iter().find(|i| i.label == label);
            assert_eq!(row.unwrap().icon, "text-cursor-input");
        }
    }

    /// The link rows' icons and sections, as the DOM has them
    /// (`edit-link-tag.mjs` `s01`: `lucide-globe-2` and `lucide-file` in
    /// `open`, `lucide-link` in `info`), and the reading view's two menus
    /// (`link-menu-rows.mjs` `s04`) less its Copy row.
    #[test]
    fn a_link_that_names_no_file_has_the_same_rows_in_the_reading_view() {
        let rows = |target: &Target| -> Vec<(String, &'static str, &'static str, Pick)> {
            items(target)
                .into_iter()
                .map(|i| (i.label.to_string(), i.icon, i.section.name(), i.pick))
                .collect()
        };
        let external = rows(&Target::External("https://e.com".into()));
        assert_eq!(
            external,
            [
                (
                    "Open link in default browser".into(),
                    "globe-2",
                    "open",
                    Pick::OpenLinkInBrowser
                ),
                ("Copy URL".into(), "link", "info", Pick::CopyUrl),
            ]
        );
        let dangling = rows(&Target::Dangling("Nowhere".into()));
        assert_eq!(
            dangling,
            [("Create this file".into(), "file", "open", Pick::CreateFile)]
        );
        assert_eq!(
            drawn(&Target::External("https://e.com".into())),
            ["Open link in default browser", "---", "Copy URL"]
        );
        let editor = |spot| rows(&on_spot(spot));
        let in_editor = editor(Spot::External("https://e.com/".into()));
        assert_eq!(in_editor.first(), external.first());
        assert_eq!(in_editor.last(), external.last());
        assert_eq!(
            editor(Spot::Dangling("Nowhere".into())).first(),
            dangling.first()
        );
    }

    /// A reference link's menu and a rendered link's, row for row as
    /// Obsidian 1.15.1 drew them (`link-menu-rows.mjs` `s05`,
    /// `link-places.mjs` `p01` to `p03`): no Edit link and no Format on the
    /// first, and Copy after the `open` and `action` rows of the second.
    #[test]
    fn a_reference_link_and_a_rendered_link_have_obsidians_rows() {
        let reference = on_spot(Spot::of_reference("https://example.invalid"));
        assert_eq!(reference.link(), Some("https://example.invalid/"));
        assert_eq!(
            drawn(&reference),
            [
                "Open link in default browser",
                "---",
                "Add link",
                "Add external link",
                "---",
                "Paragraph",
                "Insert",
                "---",
                "Cut",
                "Copy",
                "Paste",
                "Paste as plain text",
                "Select all",
                "---",
                "Copy URL",
            ]
        );
        // A definition that names a note is offered as written.
        let note = Spot::of_reference("Other.md");
        assert_eq!(note, Spot::Reference("Other.md".into()));

        let rendered = |on: Target| Target::Rendered {
            on: Box::new(on),
            text: "shown".into(),
        };
        let external = rendered(Target::External("https://e.com".into()));
        assert_eq!(
            drawn(&external),
            [
                "Open link in default browser",
                "---",
                "Copy",
                "---",
                "Copy URL"
            ]
        );
        assert_eq!(external.link(), Some("https://e.com"));
        assert_eq!(
            drawn(&rendered(Target::Dangling("Nowhere".into()))),
            ["Create this file", "---", "Copy"]
        );
        let linked = rendered(Target::Linked("Plan.md".into()));
        assert_eq!(linked.path(), "Plan.md");
        assert_eq!(
            drawn(&linked),
            [
                "Open in new tab",
                "Open to the right",
                "Open in new window",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "---",
                "Copy",
                "---",
                "Copy path",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
            ]
        );
        let copy = items(&linked).into_iter().find(|i| i.label == "Copy");
        let copy = copy.unwrap();
        assert_eq!(
            (copy.icon, copy.section.name(), copy.pick),
            ("copy", "clipboard", Pick::CopyLinkText)
        );
    }

    fn on_spot(spot: Spot) -> Target {
        Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot,
            selection: String::new(),
            selected: false,
            spelling: None,
        })
    }

    /// Which menu a link gets, and the address its rows open and copy: the
    /// probe's own links (`link-menu-rows.mjs` `s01`, `s02`, `s06`).
    #[test]
    fn a_links_menu_follows_what_it_points_at() {
        let resolve = |link: &str| match link {
            "Other" | "#Part" => Some("Other.md".to_string()),
            _ => None,
        };
        let spot = |link| Spot::of_link(Some(link), resolve);
        let external = |url: &str| spot(LinkTarget::External(url.into()));
        for (written, copied) in [
            (
                "https://e.com/bare?q=1&r=2#f",
                "https://e.com/bare?q=1&r=2#f",
            ),
            ("https://e.com", "https://e.com/"),
            ("https://e.com/a b", "https://e.com/a%20b"),
            ("https://e.com/a%20b/%C3%A9", "https://e.com/a%20b/%C3%A9"),
            ("https://e.com/\u{e9}", "https://e.com/%C3%A9"),
            ("https://e.com/a_(b)", "https://e.com/a_(b)"),
            ("mailto:a@e.com", "mailto:a@e.com"),
            ("obsidian://open?file=Other", "obsidian://open?file=Other"),
            ("file:///tmp/x.txt", "file:///tmp/x.txt"),
            ("tel:+123", "tel:+123"),
            ("foo:bar", "foo:bar"),
        ] {
            assert_eq!(external(written), Spot::External(copied.into()));
        }
        // The vault's `etc/hostname`, never the disk's; a host with no
        // scheme is nothing to open.
        assert_eq!(
            external("/etc/host%20name"),
            Spot::Dangling("etc/host name".into())
        );
        assert_eq!(external("/Other"), Spot::Link("Other.md".into()));
        assert_eq!(external("//e.com/x"), Spot::OtherLink);

        let internal = |link: &str| spot(LinkTarget::Internal(link.into()));
        assert_eq!(internal("Other"), Spot::Link("Other.md".into()));
        assert_eq!(
            internal("Nowhere#Part"),
            Spot::Dangling("Nowhere#Part".into())
        );
        assert_eq!(internal("#No such heading"), Spot::OtherLink);
        assert_eq!(internal(""), Spot::OtherLink);

        // The reading view hands over the address as the link has it.
        let reading = |link| {
            Target::of_reading(link, Some("shown"), resolve).map(|target| match target {
                Target::Rendered { on, text } if text == "shown" => *on,
                other => panic!("not a rendered link's menu: {other:?}"),
            })
        };
        assert_eq!(
            reading(LinkTarget::External("http://www.e.com".into())),
            Some(Target::External("http://www.e.com".into()))
        );
        assert_eq!(reading(LinkTarget::External("pic.png".into())), None);
        assert_eq!(
            reading(LinkTarget::Internal("Other".into())),
            Some(Target::Linked("Other.md".into()))
        );
        assert_eq!(
            reading(LinkTarget::Internal("Nowhere".into())),
            Some(Target::Dangling("Nowhere".into()))
        );
        assert_eq!(reading(LinkTarget::Tag("x".into())), None);
        // A link in a block Live Preview renders takes the right click
        // from the editor only where it has a menu to raise: a tag, a
        // footnote's number and an address with no scheme leave it be.
        for (link, takes) in [
            (LinkTarget::External("http://www.e.com".into()), true),
            (LinkTarget::Internal("Other".into()), true),
            (LinkTarget::Internal("Nowhere".into()), true),
            (LinkTarget::Tag("x".into()), false),
            (LinkTarget::Footnote(1), false),
            (LinkTarget::External("pic.png".into()), false),
            (LinkTarget::External("a:b".into()), false),
        ] {
            assert_eq!(Target::has_reading_menu(&link), takes, "{link:?}");
            assert_eq!(reading(link.clone()).is_some(), takes, "{link:?}");
        }
        let target = on_spot(Spot::Dangling("Nowhere".into()));
        assert_eq!((target.link(), target.path()), (Some("Nowhere"), ""));
    }

    /// `s01-editor-menu-live`'s `onWikilink`, minus Start
    /// presentation: the three Open rows above the text
    /// rows, then Copy path, the action three and the
    /// system three. Dropping Start presentation empties the `view`
    /// section, so the capture's two consecutive separators are one here.
    #[test]
    fn a_wikilink_wraps_the_text_rows_in_the_file_menu() {
        let target = Target::Editor(EditorClick {
            checks: MenuChecks::default(),
            spot: Spot::Link("Notes/Plan.md".into()),
            selection: String::new(),
            selected: false,
            spelling: None,
        });
        assert_eq!(
            drawn(&target),
            [
                "Open in new tab",
                "Open to the right",
                "Open in new window",
                "---",
                "Add link",
                "Add external link",
                "---",
                "Edit link",
                "Paragraph",
                "Insert",
                "---",
                "Cut",
                "Copy",
                "Paste",
                "Paste as plain text",
                "Select all",
                "---",
                "Copy path",
                "---",
                "Rename...",
                "Move file to...",
                "Bookmark...",
                "---",
                "Open in default app",
                "Show in system explorer",
                "Reveal file in navigation",
            ]
        );
        assert_eq!(target.path(), "Notes/Plan.md");
    }

    /// The caret rule: a point inside the selection keeps it, a point
    /// outside moves the caret there, and with nothing selected every point
    /// moves it -- which is the right click that placed the caret on the
    /// word it landed on.
    #[test]
    fn a_right_click_keeps_a_selection_it_lands_in_and_moves_the_caret_otherwise() {
        let selection = 6..20;
        assert_eq!(right_click_caret(&selection, 12), None);
        assert_eq!(right_click_caret(&selection, 6), None, "its head");
        assert_eq!(right_click_caret(&selection, 20), None, "its tail");
        assert_eq!(right_click_caret(&selection, 5), Some(5));
        assert_eq!(right_click_caret(&selection, 35), Some(35));
        // No selection: the caret goes to the click wherever that is, the
        // click's own offset included.
        assert_eq!(right_click_caret(&(0..0), 30), Some(30));
        assert_eq!(right_click_caret(&(30..30), 30), Some(30));
    }

    /// Obsidian's file row has no creation items, and a row away from the
    /// Files view none either.
    #[test]
    fn a_file_row_offers_nothing_that_creates_a_file() {
        for target in [
            Target::File("Plan.md".into()),
            Target::Linked("Plan.md".into()),
        ] {
            for item in items(&target) {
                assert!(
                    !item.label.starts_with("New "),
                    "{target:?} offered {}",
                    item.label
                );
            }
        }
    }

    /// Only the Files view can be revealed in, and only its rows can delete
    /// or copy: the picks a view has no handler for are never offered to it.
    #[test]
    fn each_target_offers_only_the_picks_its_view_handles() {
        let picks = |t: &Target| items(t).iter().map(|i| i.pick).collect::<Vec<_>>();
        for target in [
            Target::File("Plan.md".into()),
            Target::Folder("Notes".into()),
            Target::Blank,
        ] {
            assert!(!picks(&target).contains(&Pick::RevealInNavigation));
        }
        let linked = picks(&Target::Linked("Plan.md".into()));
        for pick in [
            Pick::Delete,
            Pick::Duplicate,
            Pick::NewNote,
            Pick::NewFolder,
            Pick::NewCanvas,
            Pick::NewBase,
            Pick::SearchInFolder,
        ] {
            assert!(!linked.contains(&pick), "a linked row offered {pick:?}");
        }
    }

    /// The path is the target's: the one place every item of a menu reads it
    /// from.
    #[test]
    fn every_target_carries_the_row_it_was_opened_on() {
        assert_eq!(
            Target::File("Notes/Deep/Plan.md".into()).path(),
            "Notes/Deep/Plan.md"
        );
        assert_eq!(Target::Folder("Notes/Deep".into()).path(), "Notes/Deep");
        assert_eq!(
            Target::Linked("Notes/Plan.md".into()).path(),
            "Notes/Plan.md"
        );
    }

    /// A separator where the section changes, two above `danger`, none at the
    /// top, and none between two items of one section.
    #[test]
    fn a_separator_falls_where_the_section_changes() {
        assert_eq!(separators_above(None, Section::Open), 0);
        assert_eq!(separators_above(Some(Section::Open), Section::Open), 0);
        assert_eq!(separators_above(Some(Section::Open), Section::Action), 1);
        assert_eq!(
            separators_above(Some(Section::Action), Section::Unsectioned),
            1
        );
        assert_eq!(separators_above(Some(Section::System), Section::Danger), 2);
        assert_eq!(separators_above(Some(Section::Danger), Section::Danger), 0);
    }

    /// The socket's view of a menu: the kind, the path and the drawn rows.
    #[test]
    fn describe_reports_the_target_and_the_drawn_rows() {
        let menu = Menu::new(
            Point::new(px(10.), px(20.)),
            Anchor::TopLeft,
            Target::Linked("Notes/Plan.md".into()),
        );
        let value = describe(&menu);
        assert_eq!(value["target"], "linked");
        assert_eq!(value["path"], "Notes/Plan.md");
        assert_eq!(value["items"][0], "Open in new tab");
        assert_eq!(value["items"][2], "Open in new window");
        assert_eq!(value["items"][3], "---");
    }

    fn plugin_row(id: &str, section: &str) -> PluginRow {
        PluginRow {
            plugin: "p".into(),
            id: id.into(),
            title: id.to_uppercase().into(),
            icon: "",
            section: section.into(),
            disabled: false,
            checked: false,
        }
    }

    /// The sections the probe's plugins each added a row to.
    const PROBED: [&str; 14] = [
        "open",
        "action",
        "info",
        "view",
        "system",
        "",
        "danger",
        "pane",
        "clipboard",
        "selection",
        "selection-link",
        "selection.format",
        "title",
        "probe-unknown",
    ];

    /// The menu on `target` as drawn, one group to a string, with a row in
    /// every [`PROBED`] section from each of two plugins, `zz` loaded before
    /// `aa`. A pair of theirs reads `+section`, and has to stand together
    /// and in load order.
    fn drawn_with_plugins(target: Target) -> Vec<String> {
        let mut menu = Menu::new(Point::new(px(10.), px(20.)), Anchor::TopLeft, target);
        for plugin in ["zz", "aa"] {
            menu.plugin_rows.extend(PROBED.map(|section| PluginRow {
                title: format!("{plugin} {section}").into(),
                ..plugin_row(plugin, section)
            }));
        }
        let mut groups = vec![Vec::<String>::new()];
        for label in drawn_items(&menu.items()) {
            let group = groups.last_mut().unwrap();
            if label == "---" {
                groups.push(Vec::new());
            } else if let Some(section) = label.strip_prefix("zz ") {
                group.push(format!("+{section}"));
            } else if let Some(section) = label.strip_prefix("aa ") {
                assert_eq!(group.last(), Some(&format!("+{section}")), "a split pair");
            } else {
                group.push(label);
            }
        }
        groups.iter().map(|group| group.join(" | ")).collect()
    }

    /// Where Obsidian 1.15.1 drew two plugins' rows of every section in the
    /// four file menus the probe opened (`s01` of
    /// `tools/obsidian-probe/results/2026-12-24-plugin-menu-rows.json`),
    /// less the rows of its own that Scoria leaves out.
    #[test]
    fn plugin_rows_stand_where_obsidian_puts_them_in_a_file_menu() {
        let path = "Note.md".to_string();
        assert_eq!(
            drawn_with_plugins(Target::File(path.clone())),
            [
                "+title",
                "Open in new tab | Open to the right | Open in new window | +open",
                "Make a copy | Move file to... | Bookmark... | Merge entire file with... | +action",
                "+info | Copy path",
                "+view",
                "Open in default app | Show in system explorer | +system",
                "+",
                "Rename... | Delete | +danger",
                "+pane",
                "+clipboard",
                "+selection",
                "+selection-link",
                "+selection.format",
                "+probe-unknown",
            ]
        );
        assert_eq!(
            drawn_with_plugins(Target::Folder("Folder".into())),
            [
                "+title",
                "+open",
                "New note | New folder | New canvas | New base",
                "Make a copy | Move folder to... | Search in folder | Bookmark... | +action",
                "+info | Copy path",
                "+view",
                "Show in system explorer | +system",
                "+",
                "Rename... | Delete | +danger",
                "+pane",
                "+clipboard",
                "+selection",
                "+selection-link",
                "+selection.format",
                "+probe-unknown",
            ]
        );
        // The rows Obsidian adds after it asked the plugins stay below
        // theirs, and `title` trails this menu alone.
        assert_eq!(
            drawn_with_plugins(Target::Note {
                path: path.clone(),
                backlinks: false,
            }),
            [
                "Backlinks in document | +pane",
                "Split right | Split down | Open in new window | +open",
                "Rename... | Move file to... | Bookmark... | Merge entire file with... | \
                 +action | Add file property | Export to PDF...",
                "Find... | Replace...",
                "+info | Copy path",
                "+view | Open linked view",
                "Open in default app | Show in system explorer | Reveal file in navigation | \
                 +system",
                "+",
                "Delete file | +danger",
                "+clipboard",
                "+selection",
                "+selection-link",
                "+selection.format",
                "+title",
                "+probe-unknown",
            ]
        );
        assert_eq!(
            drawn_with_plugins(Target::Tab {
                group: 1,
                ix: 0,
                path,
                tabs: 1,
                pinned: false,
                active: true,
                backlinks: Some(false),
                linked: false,
            }),
            [
                "+title",
                "Close",
                "Pin | Link with tab... | Backlinks in document | +pane",
                "Move to new window | Split right | Split down | Open in new window | +open",
                "Rename... | Move file to... | Bookmark... | Merge entire file with... | \
                 +action | Add file property",
                "Find... | Replace...",
                "+info | Copy path",
                "+view | Open linked view",
                "Open in default app | Show in system explorer | Reveal file in navigation | \
                 +system",
                "+",
                "Delete file | +danger",
                "+clipboard",
                "+selection",
                "+selection-link",
                "+selection.format",
                "+probe-unknown",
            ]
        );
    }

    /// The same for the editor's menu (`s02`), over a selection and on a
    /// wikilink. On the link Obsidian also fires `file-menu`, whose rows
    /// Scoria's plugins are not asked for; these are `editor-menu`'s.
    #[test]
    fn plugin_rows_stand_where_obsidian_puts_them_in_the_editor_menu() {
        let click = |spot: Spot, selection: &str| {
            Target::Editor(EditorClick {
                spot,
                selection: selection.into(),
                selected: !selection.is_empty(),
                spelling: None,
                checks: MenuChecks::default(),
            })
        };
        let clipboard = "Cut | Copy | Paste | Paste as plain text | Select all | +clipboard";
        assert_eq!(
            drawn_with_plugins(click(Spot::Text, "First line")),
            [
                "+title",
                "+open",
                "Add link | Add external link | +selection-link",
                "Search for \u{201c}First line\u{201d} | Extract current selection... | \
                 +selection | Format | +selection.format | Paragraph | Insert",
                clipboard,
                "+info",
                "+action",
                "+view",
                "+",
                "+danger",
                "+system",
                "+pane",
                "+probe-unknown",
            ]
        );
        assert_eq!(
            drawn_with_plugins(click(Spot::Link("Plan.md".into()), "")),
            [
                "+title",
                "Open in new tab | Open to the right | Open in new window | +open",
                "Add link | Add external link | +selection-link",
                "Edit link | +selection | +selection.format | Paragraph | Insert",
                clipboard,
                "+info | Copy path",
                "Rename... | Move file to... | Bookmark... | +action",
                "+view",
                "+",
                "+danger",
                "Open in default app | Show in system explorer | Reveal file in navigation | \
                 +system",
                "+pane",
                "+probe-unknown",
            ]
        );
    }

    /// The same on an external and on a dangling link
    /// (`2026-12-25-plugin-menu-rows-links.json`, `s05`): `open` and `info`
    /// rows go after the link's own.
    #[test]
    fn plugin_rows_stand_where_obsidian_puts_them_on_a_link_to_no_file() {
        let text = [
            "Add link | Add external link | +selection-link",
            "Edit link | +selection | +selection.format | Paragraph | Insert",
            "Cut | Copy | Paste | Paste as plain text | Select all | +clipboard",
        ];
        let rest = [
            "+action",
            "+view",
            "+",
            "+danger",
            "+system",
            "+pane",
            "+probe-unknown",
        ];
        for (spot, open, info) in [
            (
                Spot::External("https://e.com/".into()),
                "Open link in default browser | +open",
                "Copy URL | +info",
            ),
            (
                Spot::Dangling("Nowhere".into()),
                "Create this file | +open",
                "+info",
            ),
        ] {
            let mut want = vec!["+title", open];
            want.extend(text);
            want.push(info);
            want.extend(rest);
            assert_eq!(drawn_with_plugins(on_spot(spot)), want);
        }
    }

    /// The menu's own rows keep their order, a pick names a row by its
    /// place among the plugins' rows wherever it was drawn, and the socket
    /// reads the rows as they are drawn.
    #[test]
    fn a_plugin_row_picks_itself_and_moves_none_of_the_menus_rows() {
        let mut menu = Menu::new(
            Point::new(px(10.), px(20.)),
            Anchor::TopLeft,
            Target::File("Plan.md".into()),
        );
        menu.plugin_rows = vec![
            plugin_row("one", "mine"),
            plugin_row("two", ""),
            plugin_row("three", "action"),
            plugin_row("four", "mine"),
        ];
        let own = items(&menu.target);
        let items = menu.items();
        let kept: Vec<Item> = items
            .iter()
            .filter(|i| !matches!(i.pick, Pick::Plugin(_)))
            .cloned()
            .collect();
        assert_eq!(kept, own);
        for (ix, row) in menu.plugin_rows.iter().enumerate() {
            let item = items.iter().find(|i| i.label == row.title).unwrap();
            assert_eq!(item.pick, Pick::Plugin(ix as u16));
        }
        let value = describe(&menu);
        let drawn = value["items"].as_array().unwrap();
        assert_eq!(drawn[drawn.len() - 3..], ["---", "ONE", "FOUR"]);
    }

    /// A table cell's menu, row for row as Obsidian 1.15.1 drew it
    /// (`table-menu.mjs` `t01`, `t02`): the table's rows alone on a cell,
    /// under a link's and under the open field's, a move with nowhere to
    /// go left out with its separator, and every icon bundled.
    #[test]
    fn a_table_cells_menu_has_obsidians_rows() {
        use scoria_text::table::TableCommand as C;
        let spot = TableSpot {
            table: 8,
            row: 2,
            col: 1,
            row_up: true,
            row_down: true,
            col_left: true,
            col_right: true,
            open: false,
        };
        let on = |spot, under: Option<Target>| Target::Table {
            spot,
            under: under.map(Box::new),
        };
        let table = [
            "Row",
            "Column",
            "---",
            "Sort by column (A to Z)",
            "Sort by column (Z to A)",
        ];
        let cell = on(spot, None);
        assert_eq!(drawn(&cell), table);
        assert_eq!(cell.path(), "");
        let rows = items(&cell);
        assert_eq!(
            drawn_items(&rows[0].submenu),
            [
                "Add row above",
                "Add row below",
                "---",
                "Move row up",
                "Move row down",
                "---",
                "Duplicate row",
                "Delete row"
            ]
        );
        assert_eq!(
            drawn_items(&rows[1].submenu),
            [
                "Add column to the left",
                "Add column to the right",
                "---",
                "Move column left",
                "Move column right",
                "---",
                "Align left",
                "Align center",
                "Align right",
                "---",
                "Duplicate column",
                "Delete column"
            ]
        );
        assert_eq!(rows[2].pick, Pick::Table(C::SortAscending));
        assert_eq!(rows[3].pick, Pick::Table(C::SortDescending));
        assert_eq!(rows[0].submenu[5].pick, Pick::Table(C::RowDelete));
        assert_eq!(rows[1].submenu[5].pick, Pick::Table(C::AlignCenter));
        for row in rows
            .iter()
            .flat_map(|r| std::iter::once(r).chain(&r.submenu))
        {
            let path = format!("icons/{}.svg", row.icon);
            assert!(
                crate::assets::Assets.load(&path).unwrap().is_some(),
                "{} wants {path}",
                row.label
            );
            assert!(!row.disabled, "{}", row.label);
        }
        // The header's last column of a table with a body: one move each.
        let corner = TableSpot {
            row_up: false,
            col_right: false,
            ..spot
        };
        let rows = items(&on(corner, None));
        assert_eq!(
            drawn_items(&rows[0].submenu)[2..5],
            ["---", "Move row down", "---"]
        );
        assert_eq!(
            drawn_items(&rows[1].submenu)[2..5],
            ["---", "Move column left", "---"]
        );
        // A header alone, one column: no move, and no separator for them.
        let alone = TableSpot {
            row_up: false,
            row_down: false,
            col_left: false,
            col_right: false,
            ..spot
        };
        let rows = items(&on(alone, None));
        assert_eq!(
            drawn_items(&rows[0].submenu),
            [
                "Add row above",
                "Add row below",
                "---",
                "Duplicate row",
                "Delete row"
            ]
        );
        assert_eq!(drawn_items(&rows[1].submenu).len(), 9);

        // Under a link's rows; Copy path and the system rows come last.
        let rendered = |on: Target, text: &str| Target::Rendered {
            on: Box::new(on),
            text: text.into(),
        };
        let external = on(
            spot,
            Some(rendered(Target::External("https://e.com".into()), "c")),
        );
        assert_eq!(
            drawn(&external),
            [
                &[
                    "Open link in default browser",
                    "---",
                    "Copy",
                    "---",
                    "Copy URL",
                    "---"
                ][..],
                &table
            ]
            .concat()
        );
        assert_eq!(external.link(), Some("https://e.com"));
        let dangling = on(
            spot,
            Some(rendered(Target::Dangling("Nowhere".into()), "Nowhere")),
        );
        assert_eq!(
            drawn(&dangling),
            [&["Create this file", "---", "Copy", "---"][..], &table].concat()
        );
        let linked = on(
            spot,
            Some(rendered(Target::Linked("Plan.md".into()), "Plan")),
        );
        let rows = drawn(&linked);
        let at = rows.iter().position(|r| r == "Row").unwrap();
        assert_eq!(rows[at - 2..at], ["Copy", "---"]);
        assert_eq!(rows[at + 5..at + 8], ["---", "Copy path", "---"]);
        assert_eq!(linked.path(), "Plan.md");

        // In the open field the editor's rows are listed and none is run.
        let open = on(TableSpot { open: true, ..spot }, Some(plain_click()));
        let rows = items(&open);
        let at = rows.iter().position(|r| r.label == "Row").unwrap();
        assert_eq!(rows[at - 1].label, "Select all");
        assert!(rows[..at]
            .iter()
            .all(|r| r.pick == Pick::NotBuilt && r.disabled && r.submenu.is_empty()));
        assert_eq!(
            drawn_items(&rows)[drawn_items(&rows).len() - 6..],
            [&["---"][..], &table].concat()
        );
    }

    /// The icon of every item in every menu is bundled and is the name
    /// Obsidian leaves in its DOM, or Lucide's current spelling of it where
    /// Obsidian's is an old alias: `lucide-edit` is `square-pen` and
    /// `lucide-edit-3` is `pen-line`, both from Lucide's own alias data.
    #[test]
    fn every_menu_icon_is_bundled() {
        let targets = [
            Target::File("Plan.md".into()),
            Target::Folder("Notes".into()),
            Target::Blank,
            Target::Linked("Plan.md".into()),
            Target::External("https://e.com".into()),
            Target::Dangling("Nowhere".into()),
            plain_click(),
            spelling_click(&["world"]),
            Target::Editor(EditorClick {
                checks: MenuChecks::default(),
                spot: Spot::Link("Plan.md".into()),
                selection: "some words".into(),
                selected: true,
                spelling: None,
            }),
        ];
        for target in targets {
            for item in items(&target) {
                let path = format!("icons/{}.svg", item.icon);
                assert!(
                    crate::assets::Assets.load(&path).unwrap().is_some(),
                    "{} wants {path}, which is not bundled",
                    item.label
                );
            }
        }
    }

    /// Spaces, the characters a URL gives meaning to, and non-ASCII bytes
    /// are percent-encoded; letters, digits, `-._~` and the slashes pass.
    #[test]
    fn a_file_url_escapes_what_a_file_manager_would_misread() {
        assert_eq!(
            file_url(Path::new("/home/me/My Vault/Notes/Plan.md")),
            "file:///home/me/My%20Vault/Notes/Plan.md"
        );
        assert_eq!(
            file_url(Path::new("/v/Café #1/100%?.md")),
            "file:///v/Caf%C3%A9%20%231/100%25%3F.md"
        );
        assert_eq!(
            file_url(Path::new("/v/a-b_c.d~e/f")),
            "file:///v/a-b_c.d~e/f"
        );
    }

    /// The D-Bus call is the first thing tried on Linux and `xdg-open` on
    /// the containing folder the last: the ShowItems argument carries the
    /// file's URL as one `array:string:` and an empty startup id.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_asks_file_manager1_first_and_opens_the_folder_last() {
        let commands = reveal_commands(Path::new("/home/me/My Vault/Notes/Plan.md"));
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].program, "dbus-send");
        assert_eq!(
            commands[0].args,
            [
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                "array:string:file:///home/me/My%20Vault/Notes/Plan.md",
                "string:",
            ]
        );
        assert_eq!(commands[1].program, "xdg-open");
        assert_eq!(commands[1].args, ["/home/me/My Vault/Notes"]);
    }

    /// `open -R` on macOS; `explorer /select,<path>` on Windows, the comma
    /// attached because `explorer` splits its one argument on it.
    #[test]
    fn the_other_desktops_get_their_one_command() {
        let path = Path::new("/v/Plan.md");
        let commands = reveal_commands(path);
        if cfg!(target_os = "macos") {
            assert_eq!(
                commands,
                [Reveal {
                    program: "open",
                    args: vec!["-R".into(), "/v/Plan.md".into()]
                }]
            );
        } else if cfg!(target_os = "windows") {
            assert_eq!(commands.len(), 1);
            assert_eq!(commands[0].program, "explorer");
            assert!(commands[0].args[0].starts_with("/select,"));
        } else {
            assert_eq!(commands.last().unwrap().program, "xdg-open");
        }
    }

    /// Every Bookmarks pane menu as the 2026-11-07 probe captured it
    /// (`s06`, `s13`), the window row included since the popouts landed.
    #[test]
    fn a_bookmark_row_menu_is_the_one_obsidian_draws_for_its_kind() {
        let menu = |kind| {
            drawn(&Target::Bookmark {
                kind,
                path: String::new(),
            })
        };
        let open = [
            "Open in new tab",
            "Open to the right",
            "Open in new window",
            "---",
        ];
        let file = [
            "Rename",
            "Edit...",
            "---",
            "Reveal file in navigation",
            "---",
            "---",
            "Remove",
        ];
        assert_eq!(menu(BookmarkKind::File), [&open[..], &file].concat());
        assert_eq!(menu(BookmarkKind::Folder), file);
        let plain = ["Rename", "Edit...", "---", "---", "Remove"];
        assert_eq!(menu(BookmarkKind::Search), plain);
        assert_eq!(menu(BookmarkKind::Url), plain);
        assert_eq!(menu(BookmarkKind::Graph), [&open[..], &plain].concat());
        assert_eq!(
            menu(BookmarkKind::Group),
            [
                &open[..],
                &[
                    "Rename",
                    "Bookmark the active tab...",
                    "New group",
                    "---",
                    "---",
                    "Remove"
                ]
            ]
            .concat()
        );
        assert_eq!(menu(BookmarkKind::Blank), ["New group"]);
    }
}
