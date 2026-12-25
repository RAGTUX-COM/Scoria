//! What the canvas's menus hold: the floating row above the selection, the
//! right-click lists, the quick settings and the submenus, as data the view
//! draws and dispatches by id.
//!
//! Every list here is Obsidian 1.14.5's as observed on 2026-10-25
//! (`tools/obsidian-probe/canvas-menus.mjs`; `docs/scoria/Specification.md`,
//! "Observed canvas menu behavior"), row for row and in its groups, and what
//! the rows that write do was observed on 2026-12-12 in 1.14.5 and 1.15.1
//! (`canvas-menus-2.mjs`, "Observed canvas menu behavior, second pass"),
//! which also found *Edit background* and its list. A row
//! whose effect was never observed, or that Scoria cannot carry out yet, can
//! be listed all the same and marked `not_yet` ([`Entry::not_yet`],
//! [`RowItem::not_yet`]): the view draws it greyed with "not in Scoria yet",
//! the tag the Settings modal puts on what Scoria does not do, and a click on
//! it does nothing. No row is marked so since 2026-12-24, when the last two
//! were settled: *Edit* on a Markdown file card was built
//! ([`crate::note_edit`]), and the link card's *Reload page* was taken out
//! of its list, the one row of Obsidian's these lists do not carry (see
//! [`context_list`]).
//! Separators come from the groups: a list is its groups joined by one
//! separator each, and a group with nothing left in it takes its separator
//! with it.

use crate::{Align, Direction, Scene};
use scoria_formats::canvas::{BackgroundStyle, Node, NodeType};
use scoria_formats::FileKind;

/// A button of the floating row: the id the view dispatches, the Lucide
/// icon, the tooltip, and whether it is drawn but not built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowItem {
    pub id: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    /// Obsidian's button, whose effect Scoria does not carry out yet: drawn
    /// greyed, and a click on it does nothing.
    pub not_yet: bool,
}

impl RowItem {
    const fn new(id: &'static str, icon: &'static str, label: &'static str) -> RowItem {
        RowItem {
            id,
            icon,
            label,
            not_yet: false,
        }
    }
}

/// A row of a list: the id the view dispatches and its text. `checked` is
/// Obsidian's `mod-checked`, a check at the row's right. A separator is
/// [`Entry::SEPARATOR`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub checked: bool,
    /// Obsidian's row, whose effect Scoria does not carry out yet (most of
    /// them were never observed): drawn greyed, and a click does nothing.
    pub not_yet: bool,
    /// The row opens a submenu rather than doing something itself.
    pub submenu: bool,
}

impl Entry {
    pub const SEPARATOR: Entry = Entry {
        id: "",
        label: "---",
        checked: false,
        not_yet: false,
        submenu: false,
    };

    const fn new(id: &'static str, label: &'static str) -> Entry {
        Entry {
            id,
            label,
            checked: false,
            not_yet: false,
            submenu: false,
        }
    }

    const fn check(id: &'static str, label: &'static str, checked: bool) -> Entry {
        Entry {
            checked,
            ..Entry::new(id, label)
        }
    }

    pub fn is_separator(&self) -> bool {
        self.id.is_empty()
    }
}

/// The floating row's buttons.
pub const REMOVE: RowItem = RowItem::new("remove", "trash-2", "Remove");
pub const SET_COLOR: RowItem = RowItem::new("color", "palette", "Set color");
/// The tooltip is two lines (`aria-label` "Zoom to selection\n(Shift + 2)").
pub const ZOOM: RowItem = RowItem::new("zoom", "maximize", "Zoom to selection\n(Shift + 2)");
/// `lucide-edit` in Obsidian's DOM: Lucide's older name for `square-pen`,
/// which is what the app bundles.
pub const EDIT: RowItem = RowItem::new("edit", "square-pen", "Edit");
/// *Edit* on a Markdown file card: the card becomes an editor over the
/// note, or over the part of it the card's `subpath` names, and what is
/// typed is written to the note ([`crate::note_edit`]).
pub const EDIT_NOTE: RowItem = RowItem::new("edit-note", "square-pen", "Edit");
pub const LINE_DIRECTION: RowItem = RowItem::new("direction", "arrow-left-right", "Line direction");
pub const REMOVE_LABEL: RowItem = RowItem::new("remove-label", "type", "Remove label");
pub const EDIT_LABEL: RowItem = RowItem::new("edit-label", "square-pen", "Edit label");
pub const CREATE_GROUP: RowItem = RowItem::new("group", "layout-template", "Create group");
pub const ALIGN: RowItem = RowItem::new("align", "align-start-vertical", "Align");
/// *Set background* on a group with no background: the vault's images in a
/// suggester, the pick written as `background`.
pub const SET_BACKGROUND: RowItem = RowItem::new("set-background", "image", "Set background");
/// *Set background*'s place once the group has one: it opens
/// [`background_list`].
pub const EDIT_BACKGROUND: RowItem =
    RowItem::new("edit-background", EDIT_BACKGROUND_ICON, "Edit background");

/// Whether a node is a file card over a Markdown note: the card *Edit* and a
/// double click open for editing in place.
pub fn is_note(node: &Node) -> bool {
    node.kind == NodeType::File
        && node
            .file
            .as_deref()
            .is_some_and(|f| FileKind::from_path(f) == FileKind::Markdown)
}

/// The floating row for what is selected, empty when nothing is: the
/// observed table, button for button, a group's last button *Set
/// background* or, once it has one, *Edit background*. Read-only collapses
/// the row to *Zoom to selection* alone.
pub fn floating_row(scene: &Scene, read_only: bool) -> Vec<RowItem> {
    let nodes = &scene.selection.nodes;
    let edges = &scene.selection.edges;
    if nodes.is_empty() && edges.is_empty() {
        return Vec::new();
    }
    if read_only {
        return vec![ZOOM];
    }
    let mut row = vec![REMOVE, SET_COLOR, ZOOM];
    match (nodes.len(), edges.len()) {
        (1, 0) => match scene.node(&nodes[0]) {
            Some(n) if n.kind == NodeType::Text => row.push(EDIT),
            Some(n) if is_note(n) => row.push(EDIT_NOTE),
            Some(n) if n.kind == NodeType::Group => {
                let has = n.background.as_deref().is_some_and(|b| !b.is_empty());
                row.extend([ALIGN, EDIT_LABEL]);
                row.push(if has { EDIT_BACKGROUND } else { SET_BACKGROUND });
            }
            // An image (or any other) file card, a link card.
            _ => {}
        },
        (0, 1) => {
            row.push(LINE_DIRECTION);
            let labelled = scene
                .edge(&edges[0])
                .and_then(|e| e.label.as_deref())
                .is_some_and(|l| !l.is_empty());
            if labelled {
                row.push(REMOVE_LABEL);
            }
            row.push(EDIT_LABEL);
        }
        (0, _) => row.push(LINE_DIRECTION),
        (_, 0) => {
            row.push(CREATE_GROUP);
            row.push(ALIGN);
        }
        // A node and an edge together: the three common buttons only.
        _ => {}
    }
    row
}

/// What a right click landed on, as far as its list is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A text card.
    Text,
    /// A file card over a Markdown note.
    Note,
    /// A file card over a heading or a block of a note (a `subpath`): a
    /// shorter list, observed on two such cards in 1.14.5 and 1.15.1.
    NoteSection,
    /// A file card over anything else. Obsidian's image card was observed;
    /// a PDF's or an audio file's was not, and takes the image card's list.
    File,
    /// A web page (`link`) card.
    Link,
    /// A group's label (its body is background).
    Group,
    Edge,
    /// More than one object selected, the right click inside the selection.
    Several,
    Background,
    /// The rectangle a Ctrl+drag drew, with "Show menu" picked.
    Creation,
    /// A connector dropped on empty background.
    Connection,
}

/// What a list depends on besides its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub read_only: bool,
    /// The background list's *Undo* is drawn only once something can be
    /// undone.
    pub can_undo: bool,
    pub snap_to_grid: bool,
    pub snap_to_objects: bool,
}

/// One row with what it does to the canvas: read-only drops the rows that
/// edit it.
struct Row {
    entry: Entry,
    edits: bool,
}

impl Row {
    fn opens_submenu(mut self) -> Row {
        self.entry.submenu = true;
        self
    }
}

const fn view(id: &'static str, label: &'static str) -> Row {
    Row {
        entry: Entry::new(id, label),
        edits: false,
    }
}

const fn edit(id: &'static str, label: &'static str) -> Row {
    Row {
        entry: Entry::new(id, label),
        edits: true,
    }
}

/// The right-click list for `target`, Obsidian's row for row.
///
/// One row of Obsidian's is left out: the link card's *Reload page*, after
/// *Copy URL*. It reloads the page in the card's `webview`; Scoria has no
/// web engine, as the Web viewer's commands are left out for, and its link
/// card draws the address and fetches nothing, so there is nothing a reload
/// could act on. *Edit* on a Markdown file card opens the note in the card
/// ([`EDIT_NOTE`]). *Swap file...*,
/// the two *Narrow to...* and *Change URL...* ask the workspace for the
/// file, the heading or block, or the address. The file card's file rows are the
/// file menu's own and run as it runs them, *Merge entire file with...* and
/// *Copy path*'s submenu included (that submenu was not opened on a canvas
/// card; it is every other file menu's three rows).
///
/// Read-only was observed on a text card alone, whose list became *Zoom to
/// selection*: every other list drops the rows that edit the canvas the
/// same way.
pub fn context_list(target: Target, state: State) -> Vec<Entry> {
    let groups: Vec<Vec<Row>> = match target {
        Target::Text => vec![
            vec![
                view("zoom", "Zoom to selection"),
                edit("edit", "Edit"),
                edit("convert", "Convert to file..."),
            ],
            vec![edit("remove", "Remove")],
        ],
        Target::Note | Target::File => {
            let note = target == Target::Note;
            let mut canvas = vec![
                view("zoom", "Zoom to selection"),
                edit("swap-file", "Swap file..."),
            ];
            let mut open = Vec::new();
            let mut action = vec![
                view("rename", "Rename..."),
                view("move", "Move file to..."),
                view("bookmark", "Bookmark..."),
            ];
            if note {
                canvas.extend([
                    edit("edit-note", "Edit"),
                    edit("narrow-heading", "Narrow to heading..."),
                    edit("narrow-block", "Narrow to block..."),
                ]);
                open.push(view("open-tab", "Open in new tab"));
                action.push(view("merge", "Merge entire file with..."));
            }
            open.push(view("open-window", "Open in new window"));
            vec![
                canvas,
                open,
                action,
                vec![
                    view("default-app", "Open in default app"),
                    view("system-explorer", "Show in system explorer"),
                    view("reveal", "Reveal file in navigation"),
                ],
                vec![edit("remove", "Remove")],
                vec![view("copy-path", "Copy path").opens_submenu()],
            ]
        }
        // No file rows: the note's own list is not offered for a section
        // of it.
        Target::NoteSection => vec![
            vec![
                view("zoom", "Zoom to selection"),
                edit("swap-file", "Swap file..."),
                edit("edit-note", "Edit"),
                edit("narrow-heading", "Narrow to heading..."),
                edit("narrow-block", "Narrow to block..."),
            ],
            vec![view("open-tab", "Open in new tab")],
            vec![edit("remove", "Remove")],
        ],
        Target::Link => vec![
            vec![
                view("zoom", "Zoom to selection"),
                edit("change-url", "Change URL..."),
                view("open-link", "Open external link"),
                view("copy-url", "Copy URL"),
            ],
            vec![edit("remove", "Remove")],
        ],
        Target::Group => vec![
            vec![
                view("zoom", "Zoom to selection"),
                edit("edit-label", "Edit label"),
            ],
            vec![edit("remove", "Remove")],
        ],
        Target::Edge => vec![
            vec![
                edit("edit-label", "Edit label"),
                view("follow", "Follow connection"),
            ],
            vec![edit("remove", "Remove")],
        ],
        Target::Several => vec![
            vec![
                view("zoom", "Zoom to selection"),
                edit("group", "Create group"),
            ],
            vec![
                edit("cut", "Cut"),
                view("copy", "Copy"),
                edit("paste", "Paste"),
            ],
            vec![edit("remove", "Delete")],
        ],
        Target::Background => {
            let mut history = Vec::new();
            if state.can_undo {
                history.push(edit("undo", "Undo"));
            }
            vec![
                creation_rows(),
                history,
                vec![edit("paste", "Paste")],
                quick_rows(state),
            ]
        }
        Target::Creation => vec![creation_rows()],
        Target::Connection => vec![vec![
            edit("add-card", "Add card"),
            edit("add-note", "Add note from vault"),
        ]],
    };
    join(groups, state.read_only)
}

/// The five rows that make something, the background's and the Ctrl+drag
/// rectangle's alike.
fn creation_rows() -> Vec<Row> {
    vec![
        edit("add-card", "Add card"),
        edit("add-note", "Add note from vault"),
        edit("add-media", "Add media from vault"),
        edit("add-webpage", "Add web page"),
        edit("create-group", "Create group"),
    ]
}

/// The three quick settings rows: the snap rows checked while their
/// setting is on (both are, out of the box), *Read-only* while the view is.
fn quick_rows(state: State) -> Vec<Row> {
    [
        Entry::check("snap-grid", "Snap to grid", state.snap_to_grid),
        Entry::check("snap-objects", "Snap to objects", state.snap_to_objects),
        Entry::check("read-only", "Read-only", state.read_only),
    ]
    .into_iter()
    .map(|entry| Row {
        entry,
        edits: false,
    })
    .collect()
}

/// The menu the gear in the canvas controls opens (`quick-settings`).
pub fn quick_settings(state: State) -> Vec<Entry> {
    join(vec![quick_rows(state)], false)
}

/// *Line direction*'s submenu, the row the selected edges share checked.
pub fn direction_list(current: Option<Direction>) -> Vec<Entry> {
    Direction::ALL
        .into_iter()
        .map(|d| Entry::check(direction_id(d), d.label(), current == Some(d)))
        .collect()
}

/// The id a *Line direction* row dispatches.
pub fn direction_id(d: Direction) -> &'static str {
    match d {
        Direction::Nondirectional => "direction-none",
        Direction::Unidirectional => "direction-one",
        Direction::Bidirectional => "direction-both",
    }
}

/// The *Line direction* row an id names.
pub fn direction_of(id: &str) -> Option<Direction> {
    Direction::ALL.into_iter().find(|d| direction_id(*d) == id)
}

/// The *Align* rows, in Obsidian's order.
const ALIGN_ROWS: [(&str, &str, Align); 13] = [
    ("align-left", "Align left", Align::Left),
    ("align-center", "Align center", Align::Center),
    ("align-right", "Align right", Align::Right),
    ("align-top", "Align top", Align::Top),
    ("align-middle", "Align middle", Align::Middle),
    ("align-bottom", "Align bottom", Align::Bottom),
    ("arrange-row", "Arrange in a row", Align::Row),
    ("arrange-column", "Arrange in a column", Align::Column),
    ("arrange-grid", "Arrange in a grid", Align::Grid),
    (
        "distribute-horizontal",
        "Distribute horizontal spacing",
        Align::DistributeHorizontal,
    ),
    (
        "distribute-vertical",
        "Distribute vertical spacing",
        Align::DistributeVertical,
    ),
    (
        "justify-horizontal",
        "Justify horizontally",
        Align::JustifyHorizontal,
    ),
    (
        "justify-vertical",
        "Justify vertically",
        Align::JustifyVertical,
    ),
];

/// *Align*'s submenu: Obsidian's thirteen rows in their five groups, the
/// same thirteen for a single group (which lays out its members) as for
/// several nodes ([`Scene::align_selection`]).
pub fn align_list(_scene: &Scene) -> Vec<Entry> {
    let row = |i: usize| {
        let (id, label, _) = ALIGN_ROWS[i];
        view(id, label)
    };
    join(
        vec![
            (0..3).map(row).collect(),
            (3..6).map(row).collect(),
            (6..9).map(row).collect(),
            (9..11).map(row).collect(),
            (11..13).map(row).collect(),
        ],
        false,
    )
}

/// The alignment an *Align* row's id names.
pub fn align_of(id: &str) -> Option<Align> {
    ALIGN_ROWS
        .iter()
        .find(|(row, _, _)| *row == id)
        .map(|(_, _, how)| *how)
}

/// *Edit background*'s icon: `lucide-image`, *Set background*'s own
/// (1.15.1, 2026-12-12).
pub const EDIT_BACKGROUND_ICON: &str = "image";

/// The ids of *Edit background*'s rows.
pub const REPLACE_BACKGROUND: &str = "replace-background";
pub const REMOVE_BACKGROUND: &str = "remove-background";

/// *Edit background*'s three style rows: the id, the text, and the
/// `backgroundStyle` each writes. *Cover* is the default and writes none:
/// picked after *Repeat* it removed the key (2026-12-12). *Keep aspect
/// ratio* also sizes the group to its image ([`Scene::keep_group_background_ratio`]).
pub const BACKGROUND_STYLE_ROWS: [(&str, &str, Option<BackgroundStyle>); 3] = [
    ("background-cover", "Cover", None),
    (
        "background-ratio",
        "Keep aspect ratio",
        Some(BackgroundStyle::Ratio),
    ),
    ("background-repeat", "Repeat", Some(BackgroundStyle::Repeat)),
];

/// *Edit background*'s list on a group with a background (1.14.5 and
/// 1.15.1): *Replace background* (the image suggester again), *Remove
/// background*, separator, then the three styles with the group's own
/// checked, *Cover* when it has none.
pub fn background_list(style: Option<BackgroundStyle>) -> Vec<Entry> {
    let current = match style {
        Some(BackgroundStyle::Cover) => None,
        other => other,
    };
    let styles = BACKGROUND_STYLE_ROWS
        .iter()
        .map(|&(id, label, writes)| Row {
            entry: Entry::check(id, label, writes == current),
            edits: true,
        })
        .collect();
    join(
        vec![
            vec![
                edit(REPLACE_BACKGROUND, "Replace background"),
                edit(REMOVE_BACKGROUND, "Remove background"),
            ],
            styles,
        ],
        false,
    )
}

/// The `backgroundStyle` a style row's id writes (`Some(None)` for *Cover*,
/// which removes it); `None` for any other id.
pub fn background_style_of(id: &str) -> Option<Option<BackgroundStyle>> {
    BACKGROUND_STYLE_ROWS
        .iter()
        .find(|(row, _, _)| *row == id)
        .map(|(_, _, style)| *style)
}

/// *Copy path*'s submenu on a file card: the three rows every file menu's
/// Copy path opens on a file. The view runs each as the file menu does.
pub fn copy_path_list() -> Vec<Entry> {
    vec![
        Entry::new(COPY_PATH_URL, "as Obsidian URL"),
        Entry::new(COPY_PATH_VAULT, "from vault folder"),
        Entry::new(COPY_PATH_SYSTEM, "from system root"),
    ]
}

/// The ids of *Copy path*'s three rows.
pub const COPY_PATH_URL: &str = "copy-path-url";
pub const COPY_PATH_VAULT: &str = "copy-path-vault";
pub const COPY_PATH_SYSTEM: &str = "copy-path-system";

/// The groups joined by one separator each, the empty ones (and, read-only,
/// the rows that edit) dropped first.
fn join(groups: Vec<Vec<Row>>, read_only: bool) -> Vec<Entry> {
    let mut out = Vec::new();
    for group in groups {
        let rows: Vec<Entry> = group
            .into_iter()
            .filter(|row| !(read_only && row.edits))
            .map(|row| row.entry)
            .collect();
        if rows.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(Entry::SEPARATOR);
        }
        out.extend(rows);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Selection;
    use scoria_formats::canvas::{Canvas, Edge, Node};

    /// A list as text: a row not built carries ` ~`, a row with a
    /// submenu ` >`.
    fn labels(list: &[Entry]) -> String {
        list.iter()
            .map(|e| {
                let mut s = e.label.to_string();
                if e.not_yet {
                    s.push_str(" ~");
                }
                if e.submenu {
                    s.push_str(" >");
                }
                s
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    const STATE: State = State {
        read_only: false,
        can_undo: true,
        snap_to_grid: true,
        snap_to_objects: true,
    };

    fn scene() -> Scene {
        let mut c = Canvas::default();
        let mut t = Node::new("t", NodeType::Text, 0.0, 0.0, 100.0, 100.0);
        t.text = Some("T".into());
        let mut f = Node::new("f", NodeType::File, 200.0, 0.0, 100.0, 100.0);
        f.file = Some("Plan.md".into());
        let mut i = Node::new("i", NodeType::File, 400.0, 0.0, 100.0, 100.0);
        i.file = Some("rock.png".into());
        let mut l = Node::new("l", NodeType::Link, 600.0, 0.0, 100.0, 100.0);
        l.url = Some("https://example.com".into());
        c.nodes = vec![
            Node::new("g", NodeType::Group, -50.0, -50.0, 900.0, 300.0),
            t,
            f,
            i,
            l,
        ];
        let mut labelled = Edge::new("e1", "t", "f");
        labelled.label = Some("x".into());
        c.edges = vec![labelled, Edge::new("e2", "f", "t")];
        Scene::new(c)
    }

    fn selecting(nodes: &[&str], edges: &[&str]) -> Scene {
        let mut s = scene();
        s.selection = Selection {
            nodes: nodes.iter().map(|s| s.to_string()).collect(),
            edges: edges.iter().map(|s| s.to_string()).collect(),
        };
        s
    }

    /// The floating row as text, a button not built carrying ` ~`.
    fn row_for(nodes: &[&str], edges: &[&str], read_only: bool) -> Vec<String> {
        floating_row(&selecting(nodes, edges), read_only)
            .iter()
            .map(|r| {
                if r.not_yet {
                    format!("{} ~", r.label)
                } else {
                    r.label.to_string()
                }
            })
            .collect()
    }

    #[test]
    fn the_floating_row_follows_the_observed_table() {
        let common = ["Remove", "Set color", "Zoom to selection\n(Shift + 2)"];
        let with = |extra: &[&str]| {
            let mut v: Vec<String> = common.iter().map(|s| s.to_string()).collect();
            v.extend(extra.iter().map(|s| s.to_string()));
            v
        };
        assert_eq!(row_for(&["t"], &[], false), with(&["Edit"]));
        // A Markdown file card's Edit edits the note in the card.
        assert_eq!(row_for(&["f"], &[], false), with(&["Edit"]));
        // An image file card and a URL card: the three common buttons.
        assert_eq!(row_for(&["i"], &[], false), with(&[]));
        assert_eq!(row_for(&["l"], &[], false), with(&[]));
        assert_eq!(
            row_for(&["g"], &[], false),
            with(&["Align", "Edit label", "Set background"])
        );
        assert_eq!(
            row_for(&[], &["e1"], false),
            with(&["Line direction", "Remove label", "Edit label"])
        );
        assert_eq!(
            row_for(&[], &["e2"], false),
            with(&["Line direction", "Edit label"])
        );
        assert_eq!(
            row_for(&["t", "f"], &[], false),
            with(&["Create group", "Align"])
        );
        assert_eq!(
            row_for(&["g", "t"], &[], false),
            with(&["Create group", "Align"])
        );
        assert_eq!(
            row_for(&[], &["e1", "e2"], false),
            with(&["Line direction"])
        );
        // A node and an edge: no Create group.
        assert_eq!(row_for(&["t"], &["e1"], false), with(&[]));
        assert!(row_for(&[], &[], false).is_empty());
        // Read-only: Zoom to selection alone, whatever is selected.
        for (n, e) in [
            (&["t"][..], &[][..]),
            (&["g"], &[]),
            (&[], &["e1"]),
            (&["t", "f"], &[]),
        ] {
            assert_eq!(row_for(n, e, true), vec!["Zoom to selection\n(Shift + 2)"]);
        }
    }

    #[test]
    fn the_right_click_lists_are_obsidians_row_for_row() {
        let list = |t| labels(&context_list(t, STATE));
        assert_eq!(
            list(Target::Text),
            "Zoom to selection | Edit | Convert to file... | --- | Remove"
        );
        assert_eq!(
            list(Target::Note),
            "Zoom to selection | Swap file... | Edit | Narrow to heading... | \
             Narrow to block... | --- | Open in new tab | Open in new window | --- | \
             Rename... | Move file to... | Bookmark... | Merge entire file with... | --- | \
             Open in default app | Show in system explorer | Reveal file in navigation | --- | \
             Remove | --- | Copy path >"
        );
        // The image card: the note's list without Edit, the two Narrow
        // to..., Open in new tab and Merge entire file with....
        assert_eq!(
            list(Target::File),
            "Zoom to selection | Swap file... | --- | Open in new window | --- | \
             Rename... | Move file to... | Bookmark... | --- | Open in default app | \
             Show in system explorer | Reveal file in navigation | --- | Remove | --- | \
             Copy path >"
        );
        // Narrowed to a heading or a block: no file rows.
        assert_eq!(
            list(Target::NoteSection),
            "Zoom to selection | Swap file... | Edit | Narrow to heading... | \
             Narrow to block... | --- | Open in new tab | --- | Remove"
        );
        // Obsidian's list has Reload page after Copy URL; Scoria's link
        // card draws no page to reload.
        assert_eq!(
            list(Target::Link),
            "Zoom to selection | Change URL... | Open external link | Copy URL | --- | Remove"
        );
        assert_eq!(
            list(Target::Group),
            "Zoom to selection | Edit label | --- | Remove"
        );
        assert_eq!(
            list(Target::Edge),
            "Edit label | Follow connection | --- | Remove"
        );
        // No Cut or Copy on a single card; they are the several-objects
        // list's.
        assert_eq!(
            list(Target::Several),
            "Zoom to selection | Create group | --- | Cut | Copy | Paste | --- | Delete"
        );
        assert_eq!(
            list(Target::Background),
            "Add card | Add note from vault | Add media from vault | Add web page | \
             Create group | --- | Undo | --- | Paste | --- | Snap to grid | \
             Snap to objects | Read-only"
        );
        assert_eq!(
            list(Target::Creation),
            "Add card | Add note from vault | Add media from vault | Add web page | \
             Create group"
        );
        assert_eq!(list(Target::Connection), "Add card | Add note from vault");
        // No row anywhere offers card order (`raise_selection` has no home).
        for t in [
            Target::Text,
            Target::Note,
            Target::File,
            Target::Link,
            Target::Group,
            Target::Edge,
            Target::Several,
            Target::Background,
        ] {
            let text = list(t).to_lowercase();
            for word in ["front", "back", "raise", "lower", "order", "layer"] {
                assert!(!text.contains(word), "{t:?}: {word}");
            }
        }
    }

    #[test]
    fn undo_is_drawn_only_once_there_is_something_to_undo() {
        let fresh = State {
            can_undo: false,
            ..STATE
        };
        assert_eq!(
            labels(&context_list(Target::Background, fresh)),
            "Add card | Add note from vault | Add media from vault | Add web page | \
             Create group | --- | Paste | --- | Snap to grid | Snap to objects | Read-only"
        );
    }

    #[test]
    fn the_snap_rows_and_read_only_carry_their_checks() {
        let rows = quick_settings(STATE);
        assert_eq!(
            rows.iter()
                .map(|e| (e.label, e.checked))
                .collect::<Vec<_>>(),
            vec![
                ("Snap to grid", true),
                ("Snap to objects", true),
                ("Read-only", false)
            ]
        );
        let rows = quick_settings(State {
            read_only: true,
            snap_to_grid: false,
            ..STATE
        });
        assert_eq!(
            rows.iter().map(|e| e.checked).collect::<Vec<_>>(),
            vec![false, true, true]
        );
    }

    #[test]
    fn read_only_keeps_only_the_rows_that_do_not_edit() {
        let ro = State {
            read_only: true,
            ..STATE
        };
        let list = |t| labels(&context_list(t, ro));
        // Observed: a text card's list is Zoom to selection alone.
        assert_eq!(list(Target::Text), "Zoom to selection");
        assert_eq!(list(Target::Edge), "Follow connection");
        assert_eq!(list(Target::Several), "Zoom to selection | --- | Copy");
        assert_eq!(list(Target::Group), "Zoom to selection");
        assert_eq!(
            list(Target::Link),
            "Zoom to selection | Open external link | Copy URL"
        );
        assert_eq!(
            list(Target::Background),
            "Snap to grid | Snap to objects | Read-only"
        );
    }

    #[test]
    fn line_direction_checks_the_current_row() {
        let rows = direction_list(Some(Direction::Unidirectional));
        assert_eq!(
            rows.iter()
                .map(|e| (e.label, e.checked))
                .collect::<Vec<_>>(),
            vec![
                ("Nondirectional", false),
                ("Unidirectional", true),
                ("Bidirectional", false)
            ]
        );
        for d in Direction::ALL {
            assert_eq!(direction_of(direction_id(d)), Some(d));
        }
        assert!(direction_list(None).iter().all(|e| !e.checked));
    }

    #[test]
    fn the_align_submenu_keeps_obsidians_thirteen_rows_and_groups() {
        let three = selecting(&["t", "f", "i"], &[]);
        assert_eq!(
            labels(&align_list(&three)),
            "Align left | Align center | Align right | --- | Align top | Align middle | \
             Align bottom | --- | Arrange in a row | Arrange in a column | \
             Arrange in a grid | --- | Distribute horizontal spacing | \
             Distribute vertical spacing | --- | Justify horizontally | Justify vertically"
        );
        for e in align_list(&three).iter().filter(|e| !e.is_separator()) {
            assert!(align_of(e.id).is_some(), "{}", e.id);
        }
        // Every row is built: the grid over any number of nodes, and a
        // single group's thirteen, which lay out its members.
        let four = selecting(&["t", "f", "i", "l"], &[]);
        assert!(align_list(&four).iter().all(|e| !e.not_yet));
        let group = align_list(&selecting(&["g"], &[]));
        assert_eq!(labels(&group), labels(&align_list(&three)));
    }

    #[test]
    fn a_group_with_a_background_offers_edit_background_and_its_list() {
        let mut s = selecting(&["g"], &[]);
        s.node_mut("g").unwrap().background = Some("img/bg.png".into());
        let row: Vec<&str> = floating_row(&s, false).iter().map(|r| r.label).collect();
        assert_eq!(
            row,
            vec![
                "Remove",
                "Set color",
                "Zoom to selection\n(Shift + 2)",
                "Align",
                "Edit label",
                "Edit background"
            ]
        );
        assert!(floating_row(&s, false).iter().all(|r| !r.not_yet));
        let list = |style| {
            background_list(style)
                .iter()
                .map(|e| {
                    if e.checked {
                        format!("{} *", e.label)
                    } else {
                        e.label.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" | ")
        };
        // No backgroundStyle checks Cover, as observed.
        assert_eq!(
            list(None),
            "Replace background | Remove background | --- | Cover * | Keep aspect ratio | Repeat"
        );
        assert_eq!(
            list(Some(BackgroundStyle::Repeat)),
            "Replace background | Remove background | --- | Cover | Keep aspect ratio | Repeat *"
        );
        assert_eq!(list(Some(BackgroundStyle::Cover)), list(None));
        assert_eq!(background_style_of("background-cover"), Some(None));
        assert_eq!(
            background_style_of("background-repeat"),
            Some(Some(BackgroundStyle::Repeat))
        );
        assert_eq!(background_style_of("remove-background"), None);
    }

    #[test]
    fn no_row_is_drawn_without_being_built() {
        let mut not_yet = Vec::new();
        for t in [
            Target::Text,
            Target::Note,
            Target::NoteSection,
            Target::File,
            Target::Link,
            Target::Group,
            Target::Edge,
            Target::Several,
            Target::Background,
            Target::Creation,
            Target::Connection,
        ] {
            for e in context_list(t, STATE) {
                if e.not_yet {
                    not_yet.push(format!("{t:?}: {}", e.label));
                }
            }
        }
        assert_eq!(not_yet, Vec::<String>::new());
        let floating: Vec<&str> = ["t", "f", "i", "l", "g"]
            .iter()
            .flat_map(|id| floating_row(&selecting(&[id], &[]), false))
            .filter(|r| r.not_yet)
            .map(|r| r.id)
            .collect();
        assert_eq!(floating, Vec::<&str>::new());
    }

    #[test]
    fn copy_path_opens_the_file_menus_three_rows() {
        assert_eq!(
            labels(&copy_path_list()),
            "as Obsidian URL | from vault folder | from system root"
        );
    }
}
