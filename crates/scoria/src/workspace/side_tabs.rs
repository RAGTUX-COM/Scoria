//! A sidebar tab's right-click menu and what its rows do, as Obsidian 1.15.1
//! runs them (`tools/obsidian-probe/side-tab-menu.mjs`, results in
//! `tools/obsidian-probe/results/2026-12-25-side-tab-menu.json`).
//!
//! **Close** takes the pane's leaf out of its dock: the tab goes, the dock
//! shows a neighbour, and `workspace.json` loses the leaf. The pane's own
//! command (`outline:open`, `bookmarks:open`, …) makes the leaf again, last
//! in the dock's first tab group, shows it and expands the dock. A dock
//! whose last tab was closed collapses, and expanded it says
//! [`EMPTY_DOCK`]; its `children` are then `[]` in the file.
//!
//! **Pin** on Bookmarks and All properties is the flag and its icon: the
//! leaf carries `"pinned": true` twice, after `type` and after the inner
//! `state`, and the row reads Unpin. Closing a pinned side tab closes it.
//!
//! File properties, Footnotes and the local graph keep the flags they had
//! before this module (`file_properties_open` and its kin); the eight panes
//! a fresh vault's docks hold are tracked here.

use super::*;

/// What an emptied dock says (`div.workspace-sidedock-empty-state`).
pub(super) const EMPTY_DOCK: &str = "The sidebar is empty, try dragging a tab here.";

/// The panes a fresh vault's docks hold: the dock each is made in, its view
/// type, and its core plugin's id.
const PANES: [(&str, &str, &str); 8] = [
    ("left", "file-explorer", "file-explorer"),
    ("left", "search", "global-search"),
    ("left", "bookmarks", "bookmarks"),
    ("right", "backlink", "backlink"),
    ("right", "outgoing-link", "outgoing-link"),
    ("right", "tag", "tag-pane"),
    ("right", "all-properties", "properties"),
    ("right", "outline", "outline"),
];

/// The panes whose Pin is run: a pin on them is the flag and nothing more.
const PINNABLE: [&str; 2] = ["bookmarks", "all-properties"];

/// Which sidebar panes are closed and which are pinned, by view type.
#[derive(Debug, Default)]
pub(super) struct SideTabs {
    closed: Vec<&'static str>,
    pinned: Vec<&'static str>,
}

impl LeftTab {
    /// The pane's view type, as `workspace.json` names its leaf.
    pub(super) fn kind(self) -> &'static str {
        match self {
            LeftTab::Files => "file-explorer",
            LeftTab::Search => "search",
            LeftTab::Bookmarks => "bookmarks",
        }
    }
}

impl RightTab {
    /// The pane's view type, as `workspace.json` names its leaf.
    pub(super) fn kind(self) -> &'static str {
        match self {
            RightTab::Backlinks => "backlink",
            RightTab::Outgoing => "outgoing-link",
            RightTab::Tags => "tag",
            RightTab::Properties => "all-properties",
            RightTab::Outline => "outline",
            RightTab::FileProperties => "file-properties",
            RightTab::Footnotes => "footnotes",
            RightTab::LocalGraph => "localgraph",
        }
    }
}

/// The dock's first tab group.
fn first_group(node: &mut Value) -> Option<&mut Value> {
    if node.get("type").and_then(Value::as_str) == Some("tabs") {
        return Some(node);
    }
    node.get_mut("children")?
        .as_array_mut()?
        .iter_mut()
        .find_map(first_group)
}

/// Adds `leaf` to a dock as its pane's command does: last in the first tab
/// group, or in a group of its own in a dock that was emptied.
fn push_leaf(dock: &mut Value, leaf: Value) {
    if let Some(children) = first_group(dock)
        .and_then(|group| group.get_mut("children"))
        .and_then(Value::as_array_mut)
    {
        children.push(leaf);
        return;
    }
    let group = json!({"id": leaf_id(), "type": "tabs", "children": [leaf]});
    match dock.get_mut("children").and_then(Value::as_array_mut) {
        Some(children) => children.push(group),
        None => {
            if let Some(object) = dock.as_object_mut() {
                object.insert("children".into(), json!([group]));
            }
        }
    }
}

/// Drops the tab groups a Close left without a leaf, as Obsidian does: an
/// emptied dock's `children` are `[]`.
fn prune_empty_groups(node: &mut Value) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    children.retain(|child| {
        child.get("type").and_then(Value::as_str) != Some("tabs")
            || child
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(|leaves| !leaves.is_empty())
    });
    for child in children {
        prune_empty_groups(child);
    }
}

/// Points the group holding the `kind` leaf at it. Obsidian leaves
/// `currentTab` out when it is the first.
fn show_leaf(dock: &mut Value, kind: &str) {
    fn drop_zero(node: &mut Value) {
        let Some(object) = node.as_object_mut() else {
            return;
        };
        if object.get("currentTab").and_then(Value::as_u64) == Some(0) {
            object.shift_remove("currentTab");
        }
        if let Some(children) = object.get_mut("children").and_then(Value::as_array_mut) {
            children.iter_mut().for_each(drop_zero);
        }
    }
    file_properties_pane::point_current_tab_at(dock, kind);
    drop_zero(dock);
}

/// Which panes a `workspace.json`'s docks say are closed and which pinned.
/// `on` answers for a core plugin.
///
/// A pane neither dock holds was closed, in Obsidian or here, and stays
/// closed until its command. That is read only from a dock the file has: a
/// dock it lacks is written with its default leaves at the quit, so the
/// panes made in it are open, and a file with one dock says of the other's
/// panes only what that one dock holds. A pane whose plugin is off has no
/// leaf either way, and the file says nothing about it.
fn read_docks(layout: &Value, on: impl Fn(&str) -> bool) -> SideTabs {
    let dock = |name: &str| layout.get(name).filter(|n| n.is_object());
    let (mut closed, mut pinned) = (Vec::new(), Vec::new());
    for (home, kind, plugin) in PANES {
        let leaf = ["left", "right"]
            .into_iter()
            .filter_map(dock)
            .find_map(|node| leaf_of_kind(node, kind));
        match leaf {
            None if dock(home).is_some() && on(plugin) => closed.push(kind),
            Some(leaf) if PINNABLE.contains(&kind) && is_pinned(leaf) => pinned.push(kind),
            _ => {}
        }
    }
    SideTabs { closed, pinned }
}

/// Whether a leaf carries Obsidian's pin.
fn is_pinned(leaf: &Map<String, Value>) -> bool {
    leaf.get("pinned") == Some(&json!(true))
}

/// The panes whose core plugin was off and is on: turned on, a plugin makes
/// its pane's leaf again, so a pane closed before shows once more.
fn turned_on(was: [bool; PANES.len()], now: [bool; PANES.len()]) -> Vec<&'static str> {
    PANES
        .iter()
        .zip(was.iter().zip(now))
        .filter(|(_, (was, now))| !**was && *now)
        .map(|((_, kind, _), _)| *kind)
        .collect()
}

/// Writes or clears a leaf's pin: `"pinned": true` after its `type` and
/// after its view's own `state` (`t04`), and neither key once unpinned. A
/// leaf whose pin is already as asked is left as the file had it.
fn set_pinned(leaf: &mut Map<String, Value>, pinned: bool) {
    if is_pinned(leaf) == pinned {
        return;
    }
    fn put(map: &mut Map<String, Value>, after: &str, pinned: bool) {
        if !pinned {
            map.shift_remove("pinned");
        } else if map.get("pinned") != Some(&json!(true)) {
            map.shift_remove("pinned");
            let at = map
                .keys()
                .position(|k| k == after)
                .map_or(map.len(), |i| i + 1);
            map.shift_insert(at, "pinned".into(), json!(true));
        }
    }
    put(leaf, "type", pinned);
    if let Some(state) = leaf.get_mut("state").and_then(Value::as_object_mut) {
        put(state, "state", pinned);
    }
}

/// Brings a `workspace.json`'s docks in line with the panes: a closed
/// pane's leaf leaves whichever dock held it, an open pane neither dock
/// holds gains its default leaf, and the pins are written. `open` answers
/// for a pane, `None` for one whose plugin is off, which is left as it is.
/// A dock whose leaves changed has its `currentTab` put on `shown`.
fn sync_docks(
    object: &mut Map<String, Value>,
    open: impl Fn(&str) -> Option<bool>,
    pinned: impl Fn(&str) -> bool,
    current: Option<&str>,
    shown: [(&str, Option<&str>); 2],
) {
    let mut changed = [false, false];
    let side = |dock: &str| usize::from(dock == "right");
    for (dock, kind, _) in PANES {
        match open(kind) {
            None => {}
            Some(false) => {
                for held in ["left", "right"] {
                    if let Some(node) = object.get_mut(held) {
                        changed[side(held)] |= file_properties_pane::remove_leaf(node, kind);
                    }
                }
            }
            Some(true) => {
                let held = ["left", "right"].iter().any(|d| {
                    object
                        .get(*d)
                        .is_some_and(|n| leaf_of_kind(n, kind).is_some())
                });
                let fresh = default_dock_json(dock, current, 0);
                let leaf = leaf_of_kind(&fresh, kind).cloned();
                if let (false, Some(leaf), Some(node)) = (held, leaf, object.get_mut(dock)) {
                    push_leaf(node, Value::Object(leaf));
                    changed[side(dock)] = true;
                }
            }
        }
    }
    for (dock, shown) in shown {
        let Some(node) = object.get_mut(dock) else {
            continue;
        };
        if changed[side(dock)] {
            prune_empty_groups(node);
            if let Some(kind) = shown {
                show_leaf(node, kind);
            }
        }
        for kind in PINNABLE {
            if let Some(leaf) = leaf_of_kind_mut(node, kind) {
                set_pinned(leaf, pinned(kind));
            }
        }
    }
}

impl Workspace {
    /// Whether the pane's leaf was closed and not made again.
    pub(super) fn side_pane_closed(&self, kind: &str) -> bool {
        self.side_tabs.closed.contains(&kind)
    }

    /// The pane's command ran, or something showed the pane: its leaf is
    /// there again.
    pub(super) fn reopen_side_pane(&mut self, kind: &str) {
        self.side_tabs.closed.retain(|k| *k != kind);
    }

    /// Shows a left-dock tab, making its leaf again when it was closed.
    pub(super) fn show_left(&mut self, tab: LeftTab) {
        self.reopen_side_pane(tab.kind());
        self.left_tab = tab;
    }

    /// The left dock's tabs that are offered: the plugin on, the leaf not
    /// closed.
    fn left_tabs_offered(&self) -> Vec<LeftTab> {
        [
            (LeftTab::Files, "file-explorer"),
            (LeftTab::Search, "global-search"),
            (LeftTab::Bookmarks, "bookmarks"),
        ]
        .into_iter()
        .filter(|(_, id)| self.left_pane_enabled(id))
        .map(|(tab, _)| tab)
        .collect()
    }

    /// Whether a dock has no tab left to show.
    pub(super) fn dock_is_empty(&self, left: bool) -> bool {
        if left {
            self.left_tabs_offered().is_empty()
        } else {
            !file_properties_pane::DOCK_ORDER
                .iter()
                .any(|tab| self.pane_enabled(*tab))
        }
    }

    /// Close on one of the eight default panes' tabs: the leaf goes, the
    /// dock shows a tab beside it, and the keyboard is the note's. A dock
    /// left with no tab collapses (`t02`, `t03`).
    pub(super) fn close_side_pane(
        &mut self,
        kind: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((dock, kind, _)) = PANES.into_iter().find(|(_, k, _)| *k == kind) else {
            return;
        };
        if !self.side_pane_closed(kind) {
            self.side_tabs.closed.push(kind);
        }
        self.side_tabs.pinned.retain(|k| *k != kind);
        if dock == "left" {
            let offered = self.left_tabs_offered();
            if kind == "search" {
                self.leave_search_field(window, cx);
            }
            if self.left_tab.kind() == kind {
                // The tab after it in the dock, else the one before.
                let order = [LeftTab::Files, LeftTab::Search, LeftTab::Bookmarks];
                let at = order.iter().position(|t| t.kind() == kind).unwrap_or(0);
                let next = order[at + 1..]
                    .iter()
                    .chain(order[..at].iter().rev())
                    .find(|t| offered.contains(t));
                if let Some(next) = next {
                    self.left_tab = *next;
                }
            }
            if offered.is_empty() {
                self.left_visible = false;
            }
        } else {
            let tab = file_properties_pane::DOCK_ORDER
                .into_iter()
                .find(|t| t.kind() == kind);
            if self.dock_is_empty(false) {
                self.right_visible = false;
            } else if tab == Some(self.right_tab) {
                let next = tab.and_then(|tab| {
                    file_properties_pane::tab_after_close(tab, |t| self.pane_enabled(t))
                });
                if let Some(next) = next {
                    self.select_right_tab(next, cx);
                }
            }
        }
        self.focus_main(window, cx);
        cx.notify();
    }

    /// Pin and Unpin on a side tab whose pin is run.
    pub(super) fn toggle_side_pin(&mut self, kind: &str, cx: &mut Context<Self>) {
        let Some(kind) = PINNABLE.into_iter().find(|k| *k == kind) else {
            return;
        };
        if self.side_tabs.pinned.contains(&kind) {
            self.side_tabs.pinned.retain(|k| *k != kind);
        } else {
            self.side_tabs.pinned.push(kind);
        }
        cx.notify();
    }

    /// Whether the side tab is pinned.
    pub(super) fn side_tab_pinned(&self, kind: &str) -> bool {
        self.side_tabs.pinned.contains(&kind)
    }

    /// A right click on a sidebar tab: its menu at the click.
    pub(super) fn open_side_tab_menu(
        &mut self,
        kind: &'static str,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let shown = self.left_tab.kind() == kind || self.right_tab.kind() == kind;
        let target = file_menu::Target::SideTab {
            kind,
            shown,
            pinned: self.side_tab_pinned(kind),
        };
        self.file_menu = Some(file_menu::Menu::new(position, Anchor::TopLeft, target));
        cx.notify();
    }

    /// A dock's tab with its menu on a right click and, while pinned, the
    /// pin over its corner; a click on the pin unpins, as a click on
    /// Obsidian's `workspace-tab-header-status-icon` does (`t04`). The
    /// pin's place in an icon-only header was not measured: it is Scoria's.
    pub(super) fn side_tab(
        &self,
        kind: &'static str,
        button: impl IntoElement,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        div()
            .relative()
            .child(button)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_side_tab_menu(kind, e.position, cx);
                }),
            )
            .when(self.side_tab_pinned(kind), |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("side-tab-pin-{kind}")))
                        .absolute()
                        .top(px(-2.))
                        .right(px(-2.))
                        .cursor_pointer()
                        .tooltip(crate::canvas::menu::tooltip("Unpin"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_side_pin(kind, cx);
                        }))
                        .child(icon("pin", 10., theme.tokens.icon_color_focused)),
                )
            })
            .into_any_element()
    }

    /// A dock's tabs for a harness: the default panes it offers, by view
    /// type, the pinned ones, and whether it has no tab at all.
    pub(super) fn describe_side_tabs(&self, left: bool) -> Value {
        let dock = if left { "left" } else { "right" };
        let on = |plugin: &str| {
            self.state
                .as_ref()
                .is_none_or(|state| state.core_plugin_enabled(plugin))
        };
        let of_dock = || PANES.into_iter().filter(|(d, _, _)| *d == dock);
        let tabs: Vec<&str> = of_dock()
            .filter(|(_, kind, plugin)| on(plugin) && !self.side_pane_closed(kind))
            .map(|(_, kind, _)| kind)
            .collect();
        let pinned: Vec<&str> = of_dock()
            .map(|(_, kind, _)| kind)
            .filter(|kind| self.side_tab_pinned(kind))
            .collect();
        json!({"tabs": tabs, "pinned": pinned, "empty": self.dock_is_empty(left)})
    }

    /// What a dock with no tab shows in place of a pane.
    pub(super) fn render_empty_dock(theme: &Theme) -> gpui::AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.))
            .text_size(px(crate::theme::FONT_UI_SMALL))
            .text_color(theme.tokens.text_muted)
            .child(SharedString::new_static(EMPTY_DOCK))
            .into_any_element()
    }

    /// Reads which panes the file's docks hold and which are pinned
    /// ([`read_docks`]).
    pub(super) fn restore_side_tabs(&mut self, layout: &Value) {
        let state = self.state.clone();
        let on = |id: &str| state.as_ref().is_none_or(|s| s.core_plugin_enabled(id));
        self.side_tabs = read_docks(layout, on);
    }

    /// Whether each default pane's core plugin is on, in [`PANES`]' order.
    pub(super) fn pane_plugins(&self) -> [bool; PANES.len()] {
        PANES.map(|(_, _, plugin)| {
            self.state
                .as_ref()
                .is_none_or(|state| state.core_plugin_enabled(plugin))
        })
    }

    /// The core plugins changed, and `was` is [`Workspace::pane_plugins`]
    /// from before: a pane whose plugin was turned on has its leaf again,
    /// closed or not, as turning the plugin on gave it a tab before a tab
    /// could be closed. **Unprobed** in Obsidian, whose plugins make their
    /// leaf when the user enables them.
    pub(super) fn follow_pane_plugins(&mut self, was: [bool; PANES.len()]) {
        for kind in turned_on(was, self.pane_plugins()) {
            self.reopen_side_pane(kind);
        }
    }

    /// The closed panes' leaves out of `workspace.json`, the reopened ones
    /// back in, and the pins, as Obsidian leaves the file (`t08`).
    pub(super) fn write_side_tabs(&self, object: &mut Map<String, Value>) {
        let open = |kind: &str| {
            let (_, _, plugin) = PANES.into_iter().find(|(_, k, _)| *k == kind)?;
            let on = self
                .state
                .as_ref()
                .is_none_or(|state| state.core_plugin_enabled(plugin));
            on.then(|| !self.side_pane_closed(kind))
        };
        let shown = [
            (
                "left",
                (!self.dock_is_empty(true)).then(|| self.left_tab.kind()),
            ),
            (
                "right",
                (!self.dock_is_empty(false)).then(|| self.right_tab.kind()),
            ),
        ];
        sync_docks(
            object,
            open,
            |kind| self.side_tab_pinned(kind),
            self.current.as_deref(),
            shown,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(dock: &Value) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(node: &Value, out: &mut Vec<String>) {
            if let Some(kind) = node.pointer("/state/type").and_then(Value::as_str) {
                out.push(kind.to_string());
            }
            for child in node
                .get("children")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                walk(child, out);
            }
        }
        walk(dock, &mut out);
        out
    }

    fn docks() -> Map<String, Value> {
        let mut object = Map::new();
        object.insert("left".into(), default_dock_json("left", Some("A.md"), 0));
        object.insert("right".into(), default_dock_json("right", Some("A.md"), 4));
        object
    }

    /// Close takes the leaf out and leaves the rest; the command puts a
    /// fresh one last in the group and the dock shows it (`t02`: Outline
    /// closed, then `outline:open`, `current: 6` of seven).
    #[test]
    fn a_closed_panes_leaf_leaves_the_file_and_its_command_appends_it() {
        let mut object = docks();
        let shown = [("left", Some("file-explorer")), ("right", Some("backlink"))];
        sync_docks(
            &mut object,
            |k| Some(k != "outline"),
            |_| false,
            None,
            shown,
        );
        assert_eq!(
            kinds(&object["right"]),
            ["backlink", "outgoing-link", "tag", "all-properties"]
        );
        let group = &object["right"]["children"][0];
        assert_eq!(group.get("currentTab"), None, "the first tab: no key");
        assert_eq!(
            kinds(&object["left"]).len(),
            3,
            "the other dock is as it was"
        );

        let shown = [("left", Some("file-explorer")), ("right", Some("outline"))];
        sync_docks(&mut object, |_| Some(true), |_| false, Some("A.md"), shown);
        assert_eq!(
            kinds(&object["right"]),
            [
                "backlink",
                "outgoing-link",
                "tag",
                "all-properties",
                "outline"
            ]
        );
        let group = &object["right"]["children"][0];
        assert_eq!(group["currentTab"], 4);
        assert_eq!(group["children"][4]["state"]["state"]["file"], "A.md");
        assert_eq!(group["children"][4]["state"]["title"], "Outline");
    }

    /// Nothing closed, nothing pinned: the file's docks are not touched,
    /// a `currentTab` Scoria would not have written included.
    #[test]
    fn docks_with_every_pane_open_are_left_as_they_were() {
        let mut object = docks();
        let before = object.clone();
        let shown = [("left", Some("search")), ("right", Some("tag"))];
        sync_docks(&mut object, |_| Some(true), |_| false, Some("A.md"), shown);
        assert_eq!(object, before);
        // A pane whose plugin is off is neither removed nor added.
        sync_docks(&mut object, |_| None, |_| false, Some("A.md"), shown);
        assert_eq!(object, before);
    }

    /// A pane kept in the other dock is found there: not added a second
    /// time while open, and removed from there when closed.
    #[test]
    fn a_pane_moved_to_the_other_dock_is_one_pane() {
        let mut object = docks();
        let outline = object["right"]["children"][0]["children"]
            .as_array_mut()
            .unwrap()
            .remove(4);
        object["left"]["children"][0]["children"]
            .as_array_mut()
            .unwrap()
            .push(outline);
        let before = object.clone();
        let shown = [("left", Some("file-explorer")), ("right", Some("backlink"))];
        sync_docks(&mut object, |_| Some(true), |_| false, None, shown);
        assert_eq!(object, before);
        sync_docks(
            &mut object,
            |k| Some(k != "outline"),
            |_| false,
            None,
            shown,
        );
        assert_eq!(
            kinds(&object["left"]),
            ["file-explorer", "search", "bookmarks"]
        );
        assert_eq!(kinds(&object["right"]).len(), 4);
    }

    /// The last tab closed: the dock's `children` are `[]`, as Obsidian
    /// wrote them (`t03`), and a command makes a group for its leaf.
    #[test]
    fn an_emptied_dock_has_no_group_and_gains_one_with_the_next_leaf() {
        let mut object = docks();
        let shown = [("left", None), ("right", Some("backlink"))];
        let right = |k: &str| !matches!(k, "file-explorer" | "search" | "bookmarks");
        sync_docks(&mut object, |k| Some(right(k)), |_| false, None, shown);
        assert_eq!(object["left"]["children"], json!([]));
        assert_eq!(object["left"]["width"], 300, "the dock's own keys stay");

        let shown = [("left", Some("bookmarks")), ("right", Some("backlink"))];
        let open = |k: &str| right(k) || k == "bookmarks";
        sync_docks(&mut object, |k| Some(open(k)), |_| false, None, shown);
        assert_eq!(kinds(&object["left"]), ["bookmarks"]);
        let group = &object["left"]["children"][0];
        assert_eq!(group["type"], "tabs");
        assert_eq!(group.get("currentTab"), None);
    }

    /// A pin is `"pinned": true` after the leaf's `type` and after its
    /// view's `state`, and both keys go with Unpin (`t04`, Bookmarks).
    #[test]
    fn a_pin_is_written_twice_in_obsidians_places_and_taken_out_again() {
        let mut object = docks();
        let before = object.clone();
        let shown = [("left", Some("bookmarks")), ("right", Some("backlink"))];
        sync_docks(
            &mut object,
            |_| Some(true),
            |k| k == "bookmarks",
            None,
            shown,
        );
        let leaf = leaf_of_kind(&object["left"], "bookmarks").unwrap();
        let keys: Vec<&str> = leaf.keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "type", "pinned", "state"]);
        let state = leaf["state"].as_object().unwrap();
        let keys: Vec<&str> = state.keys().map(String::as_str).collect();
        assert_eq!(keys, ["type", "state", "pinned", "icon", "title"]);
        assert_eq!(
            (&leaf["pinned"], &state["pinned"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(
            leaf_of_kind(&object["right"], "backlink"),
            leaf_of_kind(&before["right"], "backlink")
        );

        sync_docks(&mut object, |_| Some(true), |_| false, None, shown);
        assert_eq!(object, before);
    }

    /// A pin the session did not change is written as the file had it: a
    /// leaf pinned at the leaf alone gains no second key, and a stray
    /// `"pinned": false` stays, so a start and a quit rewrite nothing.
    #[test]
    fn a_pin_left_alone_leaves_the_leaf_as_the_file_had_it() {
        let mut object = docks();
        let leaf = leaf_of_kind_mut(&mut object["left"], "bookmarks").unwrap();
        leaf.insert("pinned".into(), json!(true));
        let leaf = leaf_of_kind_mut(&mut object["right"], "all-properties").unwrap();
        leaf.insert("pinned".into(), json!(false));
        let before = object.clone();
        let read = read_docks(&Value::Object(object.clone()), |_| true);
        assert_eq!(read.pinned, ["bookmarks"]);
        let shown = [("left", Some("file-explorer")), ("right", Some("backlink"))];
        let pinned = |k: &str| read.pinned.contains(&k);
        sync_docks(&mut object, |_| Some(true), pinned, None, shown);
        assert_eq!(object, before);
        // Unpinned, both keys go, wherever they were.
        sync_docks(&mut object, |_| Some(true), |_| false, None, shown);
        let leaf = leaf_of_kind(&object["left"], "bookmarks").unwrap();
        assert!(!leaf.contains_key("pinned") && !leaf["state"]["pinned"].is_boolean());
    }

    /// A pane neither dock holds is closed while its plugin is on; with the
    /// plugin off the file says nothing, and a pane kept in the other dock
    /// is open.
    #[test]
    fn a_pane_missing_from_the_docks_is_read_as_closed() {
        let mut object = docks();
        file_properties_pane::remove_leaf(&mut object["left"], "search");
        file_properties_pane::remove_leaf(&mut object["right"], "outline");
        let layout = Value::Object(object);
        assert_eq!(read_docks(&layout, |_| true).closed, ["search", "outline"]);
        assert_eq!(
            read_docks(&layout, |plugin| plugin != "outline").closed,
            ["search"]
        );
        assert!(read_docks(&Value::Object(docks()), |_| true)
            .closed
            .is_empty());
    }

    /// A file with one dock: the dock it lacks is written with its default
    /// leaves at the quit, so that dock's panes are open, and a pane the
    /// dock it has lacks stays closed and is not written back into it.
    #[test]
    fn a_file_with_one_dock_keeps_that_docks_closed_pane_closed() {
        let mut object = docks();
        object.shift_remove("right");
        file_properties_pane::remove_leaf(&mut object["left"], "search");
        let read = read_docks(&Value::Object(object.clone()), |_| true);
        assert_eq!(read.closed, ["search"]);
        // What the quit does: the missing dock's default, then the sync.
        let left = object["left"].clone();
        object.insert("right".into(), default_dock_json("right", None, 0));
        let shown = [("left", Some("file-explorer")), ("right", Some("backlink"))];
        let open = |k: &str| Some(!read.closed.contains(&k));
        sync_docks(&mut object, open, |_| false, None, shown);
        assert_eq!(object["left"], left, "no Search leaf is added");
        assert_eq!(kinds(&object["right"]).len(), 5);
        // No docks at all: nothing is closed.
        assert!(read_docks(&json!({"main": null}), |_| true)
            .closed
            .is_empty());
    }

    /// Turning a pane's plugin on brings a closed pane back; a plugin that
    /// stayed on, stayed off or went off changes nothing.
    #[test]
    fn a_plugin_turned_on_names_its_pane() {
        let all = [true; PANES.len()];
        let mut was = all;
        was[1] = false; // Search
        was[7] = false; // Outline
        assert_eq!(turned_on(was, all), ["search", "outline"]);
        assert!(turned_on(all, all).is_empty());
        assert!(turned_on(all, was).is_empty(), "turned off");
        assert!(turned_on(was, was).is_empty(), "still off");
    }

    /// Whatever shows Files from elsewhere (a folder's bookmark, the quick
    /// switcher's folder row, a command) makes its leaf again through
    /// `show_left`; only the tab's own click, which needs the tab, sets it
    /// directly.
    #[test]
    fn files_is_shown_from_elsewhere_through_show_left() {
        let source = include_str!("../workspace.rs");
        assert_eq!(source.matches("this.left_tab = LeftTab::Files").count(), 1);
        for event in [
            "BookmarkEvent::Folder(path) =>",
            "SwitcherEvent::Folder(path) =>",
        ] {
            let at = source.find(event).expect(event);
            let arm: String = source[at..].chars().take(240).collect();
            assert!(arm.contains("this.show_left(LeftTab::Files)"), "{event}");
        }
    }
}
