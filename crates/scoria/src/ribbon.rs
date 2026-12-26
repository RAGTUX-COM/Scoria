//! The ribbon's buttons, and the one place a vault says which of them are
//! off it: `workspace.json`'s `left-ribbon.hiddenItems`, a map from
//! `"<plugin>:<name>"` to `true` (hidden) or `false` (shown). On a fresh
//! vault Obsidian 1.15.1 lists every button there as `false`, in ribbon
//! order, and the Ribbon menu configuration page's Delete turns one entry
//! to `true` and changes nothing else
//! (`tools/obsidian-probe/results/2026-12-12-interface-tab.json`, `s04`).
//!
//! The map's key order is the ribbon's order. Dragging a row of the page
//! moves the button's entry to its new place in the map and changes
//! nothing else, the ribbon follows at once, and a relaunch draws the
//! buttons in that order; a hidden button's entry keeps its place, and
//! putting it back puts it back there
//! (`2026-12-26-graph-screenshot-ribbon-drag.json`, `s03` to `s05`).
//!
//! The main window's ribbon draws from [`ordered`] and [`is_hidden`]; the
//! Settings page lists from [`page`] and writes through [`set_hidden`] and
//! [`move_before`].

use serde_json::{Map, Value};

/// One ribbon button: the element id Scoria draws it under, its icon, what
/// a click runs, the core plugin it belongs to and the name Obsidian gives
/// it, which is its tooltip, its row on the Settings page, the second
/// half of its `hiddenItems` key and what a screen reader calls it
/// (`2026-12-24-accessibility-ribbon.json`: the name Chromium's
/// accessibility tree gives the button is its `aria-label`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub icon: &'static str,
    pub command: &'static str,
    pub plugin: &'static str,
    pub label: &'static str,
}

impl Item {
    /// The key `hiddenItems` files the button under: `switcher:Open quick
    /// switcher`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.plugin, self.label)
    }

    /// Whether a `hiddenItems` key is this button's. Read by the plugin id
    /// alone, so an entry a later Obsidian renamed still counts.
    fn owns(&self, key: &str) -> bool {
        key.split(':').next() == Some(self.plugin)
    }
}

const fn item(
    id: &'static str,
    icon: &'static str,
    command: &'static str,
    plugin: &'static str,
    label: &'static str,
) -> Item {
    Item {
        id,
        icon,
        command,
        plugin,
        label,
    }
}

/// The buttons in ribbon order, each drawn while its plugin is on.
///
/// The icons are the ones Obsidian's ribbon names: `lucide-file-search`
/// for the switcher, `git-fork` for the graph, `layout-dashboard` for a new
/// canvas, `calendar`, `files` for a template, `terminal` for the palette
/// and `layout-list` for a new base -- in that order, which is the order the
/// DOM was read in. The labels are each button's `aria-label`, its tooltip,
/// read off the same ribbon (`2026-11-01-bases-ui.json`, `s01` `ribbon`),
/// and every key they make is one Obsidian wrote in `hiddenItems`
/// (`2026-11-09-note-composer-unique.json`). Unique note creator's and
/// Random note's buttons sit between the palette and the base when their
/// plugins are on (`2026-11-09-note-composer-unique.json`, `s00-context`
/// `ribbon`); both icons are Obsidian's own drawings, `sheets-in-box` and
/// `dice`, so Scoria draws its own under those names. The Workspaces
/// plugin's "Manage workspace layouts" was seen between the palette and a
/// new base too (`2026-11-09-panes-workspaces-headings.json`, `ws`
/// `s00-context`), in a vault without the other two; with all three on it
/// goes after them, the order Obsidian lists the plugins in
/// `core-plugins.json`, which both observations fit. Its `lucide-layout` is
/// Lucide's old name for `panels-top-left`. The Audio recorder's sat
/// between the palette and a new base in the 2026-11-10 probe's vault;
/// after Random note by the order of the plugins, as the Workspaces button
/// is placed.
pub static ITEMS: [Item; 11] = [
    item(
        "ribbon-switcher",
        "file-search",
        "switcher:open",
        "switcher",
        "Open quick switcher",
    ),
    item(
        "ribbon-graph",
        "git-fork",
        "graph:open",
        "graph",
        "Open graph view",
    ),
    item(
        "ribbon-canvas",
        "layout-dashboard",
        "canvas:new-file",
        "canvas",
        "Create new canvas",
    ),
    item(
        "ribbon-daily",
        "calendar",
        "daily-notes",
        "daily-notes",
        "Open today's daily note",
    ),
    item(
        "ribbon-template",
        "files",
        "insert-template",
        "templates",
        "Insert template",
    ),
    item(
        "ribbon-palette",
        "terminal",
        "command-palette:open",
        "command-palette",
        "Open command palette",
    ),
    item(
        "ribbon-unique-note",
        "sheets-in-box",
        "zk-prefixer",
        "zk-prefixer",
        "Create new unique note",
    ),
    item(
        "ribbon-random-note",
        "dice",
        "random-note",
        "random-note",
        "Open random note",
    ),
    item(
        "ribbon-audio-recorder",
        "mic",
        "audio-recorder:start",
        "audio-recorder",
        "Start/stop recording",
    ),
    item(
        "ribbon-workspaces",
        "panels-top-left",
        "workspaces:open-modal",
        "workspaces",
        "Manage workspace layouts",
    ),
    item(
        "ribbon-base",
        "layout-list",
        "bases:new-file",
        "bases",
        "Create new base",
    ),
];

/// The button `plugin` draws, if it draws one.
pub fn by_plugin(plugin: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|i| i.plugin == plugin)
}

/// `left-ribbon.hiddenItems` of a `workspace.json`, when it has one.
pub fn hidden_items(layout: Option<&Value>) -> Option<&Map<String, Value>> {
    layout?.get("left-ribbon")?.get("hiddenItems")?.as_object()
}

/// Whether `hiddenItems` takes `plugin`'s button off the ribbon: an entry
/// of the plugin's holding `true`. No entry, or no map, is shown.
pub fn is_hidden(items: Option<&Map<String, Value>>, plugin: &str) -> bool {
    items.is_some_and(|items| {
        items.iter().any(|(key, hidden)| {
            key.split(':').next() == Some(plugin) && hidden.as_bool() == Some(true)
        })
    })
}

/// Every button in ribbon order: those with an entry in `hiddenItems` in
/// the order of their entries, which is the order a drag on the Settings
/// page leaves and the order Obsidian draws after a relaunch (`s05`), then
/// those without one in [`ITEMS`]' order. That a button with no entry (its
/// plugin turned on after the map was written) goes after the others is
/// inferred, not observed.
pub fn ordered(items: Option<&Map<String, Value>>) -> Vec<&'static Item> {
    let place = |item: &Item| {
        items
            .and_then(|items| items.keys().position(|key| item.owns(key)))
            .unwrap_or(usize::MAX)
    };
    let mut out: Vec<&'static Item> = ITEMS.iter().collect();
    // Stable: the buttons with no entry keep the table's order.
    out.sort_by_key(|item| place(item));
    out
}

/// The Ribbon menu configuration page's two lists, in ribbon order: the
/// buttons on the ribbon, each with Delete and a drag handle, and under
/// "Other ribbon items" the ones Delete took off. A button whose plugin
/// is off is on neither, as it is not on the ribbon.
pub fn page(
    items: Option<&Map<String, Value>>,
    enabled: impl Fn(&str) -> bool,
) -> (Vec<Item>, Vec<Item>) {
    ordered(items)
        .into_iter()
        .filter(|i| enabled(i.plugin))
        .partition(|i| !is_hidden(items, i.plugin))
}

/// Sets `item`'s entry in `layout`'s `hiddenItems` to `hidden`, returning
/// whether anything changed (nothing is then to be written).
///
/// An entry already there keeps its key and its place and only its value
/// changes, which is all Delete changed in the probe. A file with no
/// `hiddenItems` gets the map Obsidian writes on a fresh vault, one `false`
/// per button on the ribbon (`ribbon`, in ribbon order), before the entry
/// is set; a map without the button's entry gets it at the end. A
/// `left-ribbon` the file lacks goes in after `main`, `left` and `right`,
/// where Obsidian keeps it. Every other key, and every entry of a button
/// Scoria does not draw, stays as it was.
pub fn set_hidden(layout: &mut Value, item: &Item, ribbon: &[Item], hidden: bool) -> bool {
    let Some(items) = hidden_items_mut(layout, ribbon) else {
        return false;
    };
    let mut changed = false;
    let mut found = false;
    for (key, value) in items.iter_mut() {
        if item.owns(key) {
            found = true;
            if value.as_bool() != Some(hidden) {
                *value = Value::Bool(hidden);
                changed = true;
            }
        }
    }
    if !found {
        items.insert(item.key(), Value::Bool(hidden));
        changed = true;
    }
    changed
}

/// `layout`'s `hiddenItems`, made first when the file has none: the map
/// Obsidian writes on a fresh vault, one `false` per button on the ribbon
/// (`ribbon`, in ribbon order), in a `left-ribbon` placed after `main`,
/// `left` and `right`. `None` when the layout is not an object.
fn hidden_items_mut<'a>(
    layout: &'a mut Value,
    ribbon: &[Item],
) -> Option<&'a mut Map<String, Value>> {
    let object = layout.as_object_mut()?;
    if !object.get("left-ribbon").is_some_and(Value::is_object) {
        let at = ["main", "left", "right"]
            .iter()
            .filter_map(|k| object.keys().position(|key| key == k))
            .max()
            .map_or(object.len(), |ix| ix + 1);
        let mut rebuilt = Map::new();
        let mut pending = Some(serde_json::json!({}));
        for (ix, (key, value)) in std::mem::take(object).into_iter().enumerate() {
            if ix == at {
                if let Some(v) = pending.take() {
                    rebuilt.insert("left-ribbon".into(), v);
                }
            }
            if key != "left-ribbon" {
                rebuilt.insert(key, value);
            }
        }
        if let Some(v) = pending {
            rebuilt.insert("left-ribbon".into(), v);
        }
        *object = rebuilt;
    }
    let ribbon_object = object
        .get_mut("left-ribbon")
        .and_then(Value::as_object_mut)
        .expect("made an object above");
    if !ribbon_object
        .get("hiddenItems")
        .is_some_and(Value::is_object)
    {
        let fresh: Map<String, Value> = ribbon
            .iter()
            .map(|i| (i.key(), Value::Bool(false)))
            .collect();
        ribbon_object.insert("hiddenItems".into(), Value::Object(fresh));
    }
    ribbon_object
        .get_mut("hiddenItems")
        .and_then(Value::as_object_mut)
}

/// Moves `item`'s entry in `layout`'s `hiddenItems` to just before
/// `before`'s, or after the last button on the ribbon when `before` is
/// `None` (the row dropped at the end of the list), returning whether the
/// order changed. This is what a drag on the Ribbon menu configuration
/// page wrote in Obsidian 1.15.1: the third row dragged to the top moved
/// its entry first, the first dragged to the bottom moved it last, and
/// every value and every other key stayed as it was
/// (`2026-12-26-graph-screenshot-ribbon-drag.json`, `s03`). A file with no
/// map gets the fresh one first, as [`set_hidden`] does, and a button on
/// the ribbon with no entry gets a `false` at the end before it moves.
pub fn move_before(
    layout: &mut Value,
    item: &Item,
    before: Option<&Item>,
    ribbon: &[Item],
) -> bool {
    if before.is_some_and(|b| b.plugin == item.plugin) {
        return false;
    }
    let Some(items) = hidden_items_mut(layout, ribbon) else {
        return false;
    };
    let mut changed = false;
    for shown in ribbon.iter().chain([item]).chain(before) {
        if !items.keys().any(|key| shown.owns(key)) {
            items.insert(shown.key(), Value::Bool(false));
            changed = true;
        }
    }
    let Some(key) = items.keys().find(|key| item.owns(key)).cloned() else {
        return changed;
    };
    let from = items.keys().position(|k| *k == key).unwrap_or(0);
    let Some((key, value)) = items.shift_remove_entry(&key) else {
        return changed;
    };
    let at = match before {
        Some(before) => items.keys().position(|k| before.owns(k)),
        // After the last entry of a button on the ribbon.
        None => items
            .keys()
            .rposition(|k| ribbon.iter().any(|shown| shown.owns(k)))
            .map(|ix| ix + 1),
    }
    .unwrap_or(items.len());
    changed |= at != from;
    items.shift_insert(at, key, value);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `workspace.json` the 2026-12-12 probe's fresh vault held, cut
    /// to its keys and its `left-ribbon`, in the file's own layout.
    const FRESH: &str = r#"{
  "main": {},
  "left": {},
  "right": {},
  "left-ribbon": {
    "hiddenItems": {
      "switcher:Open quick switcher": false,
      "graph:Open graph view": false,
      "canvas:Create new canvas": false,
      "daily-notes:Open today's daily note": false,
      "templates:Insert template": false,
      "command-palette:Open command palette": false,
      "bases:Create new base": false
    }
  },
  "active": "3506d06c1566aa54",
  "lastOpenFiles": []
}"#;

    /// The plugins on in the probe's vault: the seven buttons it listed.
    fn probe_plugins(plugin: &str) -> bool {
        [
            "switcher",
            "graph",
            "canvas",
            "daily-notes",
            "templates",
            "command-palette",
            "bases",
        ]
        .contains(&plugin)
    }

    fn shown() -> Vec<Item> {
        page(None, probe_plugins).0
    }

    fn pretty(value: &Value) -> String {
        serde_json::to_string_pretty(value).unwrap()
    }

    /// Delete on "Open quick switcher": its entry turns `true` and nothing
    /// else in the file moves, byte for byte what `s04.afterDelete` read.
    #[test]
    fn delete_turns_the_entry_true_and_changes_nothing_else() {
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let switcher = by_plugin("switcher").unwrap();
        assert!(set_hidden(&mut layout, switcher, &shown(), true));
        let expected = FRESH.replace(
            "\"switcher:Open quick switcher\": false",
            "\"switcher:Open quick switcher\": true",
        );
        assert_eq!(pretty(&layout), expected);
        // A second Delete has nothing to write.
        assert!(!set_hidden(&mut layout, switcher, &shown(), true));
    }

    /// The same through the vault's own writer, on disk: the file after
    /// Delete is the probe's file with the one value changed, byte for byte.
    #[test]
    fn delete_writes_workspace_json_as_obsidian_did() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".obsidian");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("workspace.json"), FRESH).unwrap();
        let vault = scoria_vault::Vault::open(dir.path()).unwrap();
        let mut layout: Value =
            serde_json::from_str(&std::fs::read_to_string(config.join("workspace.json")).unwrap())
                .unwrap();
        set_hidden(&mut layout, by_plugin("switcher").unwrap(), &shown(), true);
        vault.replace_config("workspace.json", &layout).unwrap();
        assert_eq!(
            std::fs::read_to_string(config.join("workspace.json")).unwrap(),
            FRESH.replace(
                "\"switcher:Open quick switcher\": false",
                "\"switcher:Open quick switcher\": true",
            )
        );
    }

    /// The page after that Delete: the six buttons left, and the switcher
    /// alone under Other ribbon items, as `s04.afterDelete.page` read; the
    /// ribbon itself no longer draws it.
    #[test]
    fn a_deleted_button_moves_to_other_ribbon_items() {
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let (on, off) = page(hidden_items(Some(&layout)), probe_plugins);
        let names = |v: &[Item]| v.iter().map(|i| i.label).collect::<Vec<_>>();
        assert_eq!(
            names(&on),
            [
                "Open quick switcher",
                "Open graph view",
                "Create new canvas",
                "Open today's daily note",
                "Insert template",
                "Open command palette",
                "Create new base",
            ]
        );
        assert!(off.is_empty());
        set_hidden(&mut layout, by_plugin("switcher").unwrap(), &shown(), true);
        let hidden = hidden_items(Some(&layout));
        assert!(is_hidden(hidden, "switcher"));
        assert!(!is_hidden(hidden, "graph"));
        let (on, off) = page(hidden, probe_plugins);
        assert_eq!(names(&on)[0], "Open graph view");
        assert_eq!(on.len(), 6);
        assert_eq!(names(&off), ["Open quick switcher"]);
    }

    /// Putting a button back from Other ribbon items turns its entry back
    /// to `false`, in its own place, and the file reads as it did before
    /// the Delete.
    #[test]
    fn putting_a_button_back_restores_the_file() {
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let switcher = by_plugin("switcher").unwrap();
        set_hidden(&mut layout, switcher, &shown(), true);
        assert!(set_hidden(&mut layout, switcher, &shown(), false));
        assert_eq!(pretty(&layout), FRESH);
    }

    /// Keys Scoria does not know -- a community plugin's button, another
    /// key beside `hiddenItems`, a top-level key -- survive a write.
    #[test]
    fn unknown_entries_and_keys_survive() {
        let mut layout = serde_json::json!({
            "main": {},
            "left-ribbon": {
                "hiddenItems": {
                    "obsidian-git:Open Git source control": true,
                    "graph:Open graph view": false
                },
                "someFutureKey": 3
            },
            "x-unknown": [1, 2]
        });
        assert!(set_hidden(
            &mut layout,
            by_plugin("graph").unwrap(),
            &shown(),
            true
        ));
        assert_eq!(
            layout,
            serde_json::json!({
                "main": {},
                "left-ribbon": {
                    "hiddenItems": {
                        "obsidian-git:Open Git source control": true,
                        "graph:Open graph view": true
                    },
                    "someFutureKey": 3
                },
                "x-unknown": [1, 2]
            })
        );
        let keys: Vec<_> = layout["left-ribbon"]["hiddenItems"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            keys,
            [
                "obsidian-git:Open Git source control",
                "graph:Open graph view"
            ]
        );
    }

    /// A file with no `left-ribbon` gets the fresh vault's map, every
    /// button on the ribbon `false` in ribbon order, placed after the
    /// docks and before `active`; the deleted button's entry is `true`.
    #[test]
    fn a_file_without_hidden_items_gets_the_fresh_vaults_map() {
        let mut layout = serde_json::json!({
            "main": {},
            "left": {},
            "right": {},
            "active": "a",
            "lastOpenFiles": []
        });
        assert!(set_hidden(
            &mut layout,
            by_plugin("switcher").unwrap(),
            &shown(),
            true
        ));
        let expected: Value = serde_json::from_str(&FRESH.replace(
            "\"switcher:Open quick switcher\": false",
            "\"switcher:Open quick switcher\": true",
        ))
        .unwrap();
        let mut expected = expected;
        expected["active"] = "a".into();
        assert_eq!(pretty(&layout), pretty(&expected));
    }

    /// An entry under an older name still answers for its plugin, both
    /// ways: Obsidian files the button by plugin and name, and only the
    /// plugin is matched.
    #[test]
    fn an_entry_is_matched_by_its_plugin() {
        let mut layout = serde_json::json!({
            "left-ribbon": { "hiddenItems": { "daily-notes:Open today’s note": true } }
        });
        assert!(is_hidden(hidden_items(Some(&layout)), "daily-notes"));
        assert!(set_hidden(
            &mut layout,
            by_plugin("daily-notes").unwrap(),
            &shown(),
            false
        ));
        assert_eq!(
            layout,
            serde_json::json!({
                "left-ribbon": { "hiddenItems": { "daily-notes:Open today’s note": false } }
            })
        );
    }

    /// The 2026-12-24 probe of Obsidian 1.15.1's accessibility tree, with
    /// every ribbon button on (`s03`).
    const AX: &str =
        include_str!("../../../tools/obsidian-probe/results/2026-12-24-accessibility-ribbon.json");

    /// A button's label is its accessible name, so each has to be the name
    /// Chromium's tree gave the same button: every node of the ribbon that
    /// has a name, against the table. Obsidian's eleven are Scoria's eleven.
    #[test]
    fn the_labels_are_the_names_obsidians_accessibility_tree_gives() {
        let probe: Value = serde_json::from_str(AX).unwrap();
        let mut observed: Vec<&str> = probe["s03-all-buttons"]["axNotIgnored"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|node| node["name"].as_str())
            .collect();
        assert_eq!(observed.len(), ITEMS.len());
        let mut labels: Vec<&str> = ITEMS.iter().map(|i| i.label).collect();
        observed.sort_unstable();
        labels.sort_unstable();
        assert_eq!(labels, observed);
    }

    /// What Scoria departs from, pinned so a later Obsidian that changes it
    /// is noticed when the probe is re-run: the buttons are named `generic`
    /// nodes there, not buttons, each name comes from `aria-label`, and
    /// none can take the keyboard's focus (`tabIndex` -1, and `focus()`
    /// leaves the focus where it was).
    #[test]
    fn obsidians_ribbon_buttons_are_named_generics_out_of_the_tab_order() {
        let probe: Value = serde_json::from_str(AX).unwrap();
        for node in probe["s03-all-buttons"]["axNotIgnored"].as_array().unwrap() {
            if node["name"].is_null() {
                continue;
            }
            assert_eq!(node["role"], "generic", "{node}");
            assert_eq!(node["nameFrom"], serde_json::json!(["aria-label"]));
            assert!(node["focusable"].is_null(), "{node}");
        }
        for button in probe["s05-keyboard"]["focusCall"].as_array().unwrap() {
            assert_eq!(button["tabIndex"], -1, "{button}");
            assert_eq!(button["focused"], false, "{button}");
        }
    }

    /// Every key the table makes is one Obsidian wrote.
    #[test]
    fn the_keys_are_the_ones_obsidian_writes() {
        let keys: Vec<String> = ITEMS.iter().map(Item::key).collect();
        assert_eq!(
            keys,
            [
                "switcher:Open quick switcher",
                "graph:Open graph view",
                "canvas:Create new canvas",
                "daily-notes:Open today's daily note",
                "templates:Insert template",
                "command-palette:Open command palette",
                "zk-prefixer:Create new unique note",
                "random-note:Open random note",
                "audio-recorder:Start/stop recording",
                "workspaces:Manage workspace layouts",
                "bases:Create new base",
            ]
        );
    }

    fn keys(layout: &Value) -> Vec<String> {
        hidden_items(Some(layout))
            .unwrap()
            .keys()
            .cloned()
            .collect()
    }

    /// The 2026-12-26 probe's drags, one after the other on the fresh
    /// vault's file (`s03`): the third row to the top wrote its entry
    /// first, then the first row to the bottom wrote it last; every value
    /// and every other key stayed, and the page and the ribbon followed.
    #[test]
    fn a_drag_moves_the_entry_and_the_ribbon_follows() {
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let canvas = by_plugin("canvas").unwrap();
        let switcher = by_plugin("switcher").unwrap();
        assert!(move_before(&mut layout, canvas, Some(switcher), &shown()));
        let expected = FRESH.replace(
            "      \"switcher:Open quick switcher\": false,\n      \"graph:Open graph view\": false,\n      \"canvas:Create new canvas\": false,\n",
            "      \"canvas:Create new canvas\": false,\n      \"switcher:Open quick switcher\": false,\n      \"graph:Open graph view\": false,\n",
        );
        assert_eq!(pretty(&layout), expected);
        let labels = |l: &Value| {
            page(hidden_items(Some(l)), probe_plugins)
                .0
                .iter()
                .map(|i| i.plugin)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&layout),
            [
                "canvas",
                "switcher",
                "graph",
                "daily-notes",
                "templates",
                "command-palette",
                "bases"
            ]
        );
        // Dropped below the last row.
        let ribbon = page(hidden_items(Some(&layout)), probe_plugins).0;
        assert!(move_before(&mut layout, canvas, None, &ribbon));
        assert_eq!(
            keys(&layout),
            [
                "switcher:Open quick switcher",
                "graph:Open graph view",
                "daily-notes:Open today's daily note",
                "templates:Insert template",
                "command-palette:Open command palette",
                "bases:Create new base",
                "canvas:Create new canvas",
            ]
        );
        assert_eq!(*labels(&layout).last().unwrap(), "canvas");
        // Dropped where it already is: nothing to write.
        let ribbon = page(hidden_items(Some(&layout)), probe_plugins).0;
        assert!(!move_before(&mut layout, canvas, None, &ribbon));
        let graph = by_plugin("graph").unwrap();
        let daily = by_plugin("daily-notes").unwrap();
        assert!(!move_before(&mut layout, graph, Some(daily), &ribbon));
    }

    /// The drag through the vault's own layout writer, on disk: a write that
    /// only reorders `hiddenItems` is a change and reaches the file, which
    /// is the probe's file with the canvas entry moved, byte for byte.
    #[test]
    fn a_drag_writes_workspace_json_as_obsidian_did() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".obsidian");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("workspace.json"), FRESH).unwrap();
        let vault = scoria_vault::Vault::open(dir.path()).unwrap();
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let canvas = by_plugin("canvas").unwrap();
        move_before(&mut layout, canvas, by_plugin("switcher"), &shown());
        vault.write_workspace_json(&layout).unwrap();
        let written = std::fs::read_to_string(config.join("workspace.json")).unwrap();
        assert_eq!(written, pretty(&layout));
        assert!(written.find("canvas:").unwrap() < written.find("switcher:").unwrap());
    }

    /// A hidden button's entry keeps its place while the others move round
    /// it, and putting it back puts it back there (`s04`: Delete turned the
    /// entry `true` in place, the Other ribbon items row turned it `false`
    /// in place and the button came back where it had been).
    #[test]
    fn a_hidden_entry_keeps_its_place() {
        let mut layout: Value = serde_json::from_str(FRESH).unwrap();
        let graph = by_plugin("graph").unwrap();
        set_hidden(&mut layout, graph, &shown(), true);
        let ribbon = page(hidden_items(Some(&layout)), probe_plugins).0;
        assert!(!ribbon.contains(graph));
        // The switcher dragged below the last row on the ribbon.
        let switcher = by_plugin("switcher").unwrap();
        assert!(move_before(&mut layout, switcher, None, &ribbon));
        let k = keys(&layout);
        assert_eq!(k[0], "graph:Open graph view");
        assert_eq!(k.last().unwrap(), "switcher:Open quick switcher");
        set_hidden(&mut layout, graph, &ribbon, false);
        let (on, off) = page(hidden_items(Some(&layout)), probe_plugins);
        assert!(off.is_empty());
        assert_eq!(on[0].plugin, "graph");
    }

    /// With no map, the ribbon is the table's order; a button the map has
    /// no entry for goes after the ones it has; and a drag on a file with
    /// no `left-ribbon` writes the fresh map first, then moves the entry.
    #[test]
    fn the_order_without_a_map_and_without_an_entry() {
        let order = |l: Option<&Value>| {
            ordered(hidden_items(l))
                .iter()
                .map(|i| i.plugin)
                .collect::<Vec<_>>()
        };
        let table: Vec<_> = ITEMS.iter().map(|i| i.plugin).collect();
        assert_eq!(order(None), table);
        let layout: Value = serde_json::from_str(FRESH).unwrap();
        let with_map = order(Some(&layout));
        assert_eq!(
            with_map[..7],
            table
                .iter()
                .copied()
                .filter(|p| probe_plugins(p))
                .collect::<Vec<_>>()[..]
        );
        assert_eq!(
            with_map[7..],
            ["zk-prefixer", "random-note", "audio-recorder", "workspaces"]
        );
        let mut bare = serde_json::json!({ "main": {}, "left": {}, "right": {}, "active": "a" });
        let bases = by_plugin("bases").unwrap();
        assert!(move_before(
            &mut bare,
            bases,
            Some(by_plugin("switcher").unwrap()),
            &shown()
        ));
        let k = keys(&bare);
        assert_eq!(k.len(), 7);
        assert_eq!(k[0], "bases:Create new base");
        assert_eq!(k[1], "switcher:Open quick switcher");
        let top: Vec<_> = bare.as_object().unwrap().keys().cloned().collect();
        assert_eq!(top, ["main", "left", "right", "left-ribbon", "active"]);
    }
}
