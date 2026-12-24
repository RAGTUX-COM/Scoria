//! What Scoria's hand-drawn elements tell assistive technology.
//!
//! gpui hands a tree of AccessKit nodes to the platform (AT-SPI on Linux,
//! UI Automation on Windows, NSAccessibility on macOS) while a screen reader
//! or another client is listening, and builds nothing otherwise. An element
//! is in that tree when it has an element id and a role, and only then; a
//! `div` has neither until it is given them. [`Accessible`] is how a surface
//! gives them: one call per element, named for what the element is, so every
//! button in the app answers the same way and a change to how a button is
//! described is made here once.
//!
//! The names are Obsidian's: the string its element carries in `aria-label`,
//! which is also its tooltip (`docs/scoria/Accessibility.md` records what was
//! read and how). The roles are not always Obsidian's. Its ribbon and pane
//! header buttons are `div`s with a label and no role, which Chromium exposes
//! as a named `generic`; gpui leaves a generic container out of the tree, and
//! a screen reader that is not told a thing is a button does not say so.
//! Scoria says button.
//!
//! Nothing here makes an element reachable from the keyboard. The tree
//! describes; focus order and what Enter and Space do stay the element's own
//! business, and are held to what Obsidian does on the same element.

use gpui::{Orientation, Role, SharedString, StatefulInteractiveElement, Toggled};
use serde_json::{json, Value};

/// The role, name and state of an element, for the ones Scoria draws itself.
///
/// Implemented for everything with an element id (`div().id(…)`), which is
/// what gpui needs to give a node an identity that lasts from frame to frame.
/// An element with an `on_click` is given the `click` action by gpui, and a
/// client's click arrives as a press and release at the element's centre, so
/// the element needs to be on screen and unobscured to take it.
pub trait Accessible: StatefulInteractiveElement + Sized {
    /// A button called `name`.
    fn a11y_button(self, name: impl Into<SharedString>) -> Self {
        self.role(Role::Button).aria_label(name)
    }

    /// A button called `name` that stays down: `pressed` says whether it is.
    /// AT-SPI reports it as a toggle button with or without `pressed`.
    fn a11y_toggle_button(self, name: impl Into<SharedString>, pressed: bool) -> Self {
        self.a11y_button(name).aria_toggled(toggled(pressed))
    }

    /// A group of controls laid out along `orientation`. It has no name of
    /// its own: a name is what a person would be told on entering it, and
    /// Scoria only uses the strings Obsidian shows.
    fn a11y_toolbar(self, orientation: Orientation) -> Self {
        self.role(Role::Toolbar).aria_orientation(orientation)
    }
}

impl<E: StatefulInteractiveElement> Accessible for E {}

/// AccessKit's three-valued toggle from a button that is down or up.
fn toggled(pressed: bool) -> Toggled {
    if pressed {
        Toggled::True
    } else {
        Toggled::False
    }
}

/// The control socket's `a11y_tree`: the tree gpui last built for a window,
/// nested the way a client walks it, so a check of a surface's roles and
/// names needs no accessibility bus client. `dump` is
/// `Window::debug_a11y_tree_json`, a flat table of nodes under ephemeral ids;
/// `active` is whether assistive technology is listening, without which gpui
/// builds nothing and a `dump` left from earlier would be stale.
///
/// A node is its `aria` object (gpui's name for a node's role, label, value
/// and states) with its `children` nested and `focused: true` on the one
/// node the platform is told has the focus: the active descendant when a
/// row claims it, the focused element otherwise, the window when the
/// focused element has no node. `outline` is the same tree as indented
/// lines, the form `tools/atspi-probe/dump.py` prints the platform's in.
pub fn tree_report(active: bool, dump: Option<&str>, raw: bool) -> Value {
    let dump = dump
        .filter(|_| active)
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let Some(dump) = dump else {
        return json!({"active": active, "tree": Value::Null, "focus": Value::Null, "outline": ""});
    };
    let id = |key: &str| dump.get(key).and_then(Value::as_str);
    let root = id("root");
    let focus = id("active_descendant_focus").or(id("gpui_focus")).or(root);
    let tree = root.map(|root| nest(&dump["nodes"], root, focus, 0));
    let mut lines = Vec::new();
    let mut focused = Value::Null;
    if let Some(tree) = &tree {
        outline(tree, 0, &mut lines, &mut focused);
    }
    let mut report = json!({
        "active": active,
        "frame": dump["frame"],
        "tree": tree,
        "focus": focused,
        "outline": lines.join("\n"),
    });
    if raw {
        report["raw"] = dump;
    }
    report
}

/// One node of gpui's flat table with its children nested under it.
fn nest(nodes: &Value, id: &str, focus: Option<&str>, depth: usize) -> Value {
    let node = &nodes[id];
    let mut out = node
        .get("aria")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if focus == Some(id) {
        out.insert("focused".into(), json!(true));
    }
    // A table that names a node as its own descendant would never end.
    let children: Vec<Value> = node
        .get("children")
        .and_then(Value::as_array)
        .filter(|_| depth < 64)
        .map(|children| {
            children
                .iter()
                .filter_map(Value::as_str)
                .map(|child| nest(nodes, child, focus, depth + 1))
                .collect()
        })
        .unwrap_or_default();
    if !children.is_empty() {
        out.insert("children".into(), Value::Array(children));
    }
    Value::Object(out)
}

/// The nested tree as one line per node: the role, the name in quotes, then
/// every other property as `key=value`. The focused node (without its
/// children) is left in `focused`.
fn outline(node: &Value, depth: usize, lines: &mut Vec<String>, focused: &mut Value) {
    let Some(map) = node.as_object() else {
        return;
    };
    let mut line = "  ".repeat(depth);
    line.push_str(map.get("role").and_then(Value::as_str).unwrap_or("?"));
    if let Some(label) = map.get("label") {
        line.push_str(&format!(" {label}"));
    }
    let mut rest: Vec<(&String, &Value)> = map
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "role" | "label" | "children" | "on_action"))
        .collect();
    rest.sort_by_key(|(key, _)| key.as_str());
    for (key, value) in rest {
        line.push_str(&format!(" {key}={value}"));
    }
    lines.push(line);
    if map.contains_key("focused") {
        let mut own = map.clone();
        own.remove("children");
        *focused = Value::Object(own);
    }
    for child in map
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        outline(child, depth + 1, lines, focused);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gpui's dump of a window with a tool bar of one button and a focused
    /// field whose list row is the active descendant.
    const DUMP: &str = r#"{
      "root": "d", "gpui_focus": "b", "active_descendant_focus": "c",
      "frame": {"frame_number": 7, "node_count": 4},
      "nodes": {
        "a": {"accesskit_id": "1", "aria": {"role": "Button", "label": "Open graph view", "on_action": ["Click"]}},
        "c": {"accesskit_id": "3", "aria": {"role": "TreeItem", "label": "Alpha", "level": 1, "selected": true}},
        "b": {"accesskit_id": "2", "children": ["c"], "aria": {"role": "Tree"}},
        "d": {"accesskit_id": "0", "children": ["a", "b"], "aria": {"role": "Window", "label": "v - Scoria"}}
      }
    }"#;

    #[test]
    fn the_report_nests_the_nodes_and_marks_the_reported_focus() {
        let report = tree_report(true, Some(DUMP), false);
        assert_eq!(report["active"], true);
        assert_eq!(report["tree"]["role"], "Window");
        assert_eq!(report["tree"]["children"][0]["label"], "Open graph view");
        let row = &report["tree"]["children"][1]["children"][0];
        assert_eq!(row["label"], "Alpha");
        // The active descendant is what the platform is told, not the
        // container gpui's focus is on.
        assert_eq!(row["focused"], true);
        assert!(report["tree"]["children"][1].get("focused").is_none());
        assert_eq!(report["focus"]["label"], "Alpha");
        assert!(report["focus"].get("children").is_none());
        assert_eq!(
            report["outline"],
            "Window \"v - Scoria\"\n  Button \"Open graph view\"\n  Tree\n    TreeItem \"Alpha\" focused=true level=1 selected=true"
        );
        assert!(report.get("raw").is_none());
        assert_eq!(tree_report(true, Some(DUMP), true)["raw"]["root"], "d");
    }

    #[test]
    fn the_focus_falls_back_to_the_element_and_then_to_the_window() {
        let mut dump: Value = serde_json::from_str(DUMP).unwrap();
        dump["active_descendant_focus"] = Value::Null;
        let report = tree_report(true, Some(&dump.to_string()), false);
        assert_eq!(report["focus"]["role"], "Tree");
        dump["gpui_focus"] = Value::Null;
        let report = tree_report(true, Some(&dump.to_string()), false);
        assert_eq!(report["focus"]["role"], "Window");
    }

    #[test]
    fn nothing_is_reported_while_no_client_listens() {
        // A dump left from when one did is stale, and is not passed on.
        for dump in [None, Some(DUMP)] {
            let report = tree_report(false, dump, true);
            assert_eq!(report["active"], false);
            assert!(report["tree"].is_null());
            assert_eq!(report["outline"], "");
        }
        assert!(tree_report(true, Some("not json"), false)["tree"].is_null());
    }

    #[test]
    fn a_pressed_button_is_toggled_true_and_a_released_one_false() {
        assert_eq!(toggled(true), Toggled::True);
        assert_eq!(toggled(false), Toggled::False);
    }
}
