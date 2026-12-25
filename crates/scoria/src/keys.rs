//! The views' own key bindings, written once for every platform.
//!
//! A view lists its keys as [`Key`]s in the spec syntax of
//! [`scoria_commands::resolve_binding`]: `mod-c` is Cmd+C on macOS and
//! Ctrl+C elsewhere, `ctrl-tab` is Ctrl+Tab everywhere, and `mac:`/`pc:`
//! keep a binding to the platforms it belongs to. The table is a plain
//! function of the platform, so the tests below check the macOS keys on
//! any machine; [`bind`] binds it for the platform the app was built for.

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Modifiers};
pub use scoria_commands::Os;
use std::rc::Rc;

/// The platform the app runs on.
pub const OS: Os = Os::current();

/// One binding: a platform-neutral spec, the action and its key context.
pub struct Key {
    pub spec: &'static str,
    pub action: Box<dyn Action>,
    pub context: Option<&'static str>,
}

/// A binding of `spec` to `action` in `context`.
pub fn key<A: Action>(spec: &'static str, action: A, context: Option<&'static str>) -> Key {
    Key {
        spec,
        action: Box::new(action),
        context,
    }
}

/// The GPUI keystrokes `keys` bind on `os`, with their actions and
/// contexts; the bindings that are not `os`'s are left out.
pub fn resolve(keys: Vec<Key>, os: Os) -> Vec<(String, Box<dyn Action>, Option<&'static str>)> {
    keys.into_iter()
        .filter_map(|k| {
            scoria_commands::resolve_binding(k.spec, os).map(|s| (s, k.action, k.context))
        })
        .collect()
}

/// Binds `keys` for the platform the app runs on. A spec that GPUI cannot
/// parse is a programming error, caught by the tests that resolve every
/// table, so it panics as `KeyBinding::new` does.
pub fn bind(cx: &mut App, keys: Vec<Key>) {
    let bindings: Vec<KeyBinding> = resolve(keys, OS)
        .into_iter()
        .map(|(strokes, action, context)| {
            let context = context.map(|c| {
                Rc::new(KeyBindingContextPredicate::parse(c).expect("a valid key context"))
            });
            KeyBinding::load(&strokes, action, context, false, None, cx)
                .unwrap_or_else(|e| panic!("binding {strokes}: {e}"))
        })
        .collect();
    cx.bind_keys(bindings);
}

/// Mod held, Obsidian's platform modifier, on `os`: Cmd on macOS (where
/// Ctrl is a different key, and Ctrl+click a right click), Ctrl elsewhere.
pub fn mod_held_on(modifiers: &Modifiers, os: Os) -> bool {
    if os.is_mac() {
        modifiers.platform
    } else {
        modifiers.control
    }
}

/// Mod held on the platform the app runs on. gpui's `Modifiers::secondary`
/// answers the same but takes the `App`; every desktop platform is the one
/// the app was built for, so the callers need no `cx`.
pub fn mod_held(modifiers: &Modifiers) -> bool {
    mod_held_on(modifiers, OS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(keystroke, action name, context)` for each binding of `keys` on
    /// `os`, parsed by GPUI so a misspelt spec fails here.
    pub fn strokes(keys: Vec<Key>, os: Os) -> Vec<(String, &'static str, Option<&'static str>)> {
        let gpui_os = match os {
            Os::Mac => gpui::OperatingSystem::Mac,
            Os::Windows => gpui::OperatingSystem::Windows,
            Os::Linux => gpui::OperatingSystem::Linux,
        };
        resolve(keys, os)
            .into_iter()
            .map(|(s, action, context)| {
                for stroke in s.split_whitespace() {
                    gpui::Keystroke::parse_with_os(stroke, gpui_os)
                        .unwrap_or_else(|_| panic!("{s} does not parse"));
                }
                (s, action.name(), context)
            })
            .collect()
    }

    /// The action `stroke` runs in `context`, the last binding winning as
    /// it does in GPUI's keymap; `None` when nothing binds it.
    pub fn action_for(
        table: &[(String, &'static str, Option<&'static str>)],
        stroke: &str,
        context: Option<&str>,
    ) -> Option<&'static str> {
        table
            .iter()
            .rev()
            .find(|(s, _, c)| s == stroke && *c == context)
            .map(|(_, a, _)| *a)
    }

    const ALL: [Os; 3] = [Os::Mac, Os::Windows, Os::Linux];

    /// A view's table of keys.
    type Table = fn() -> Vec<Key>;

    /// Every table, so each is parsed for every platform.
    fn tables() -> Vec<(&'static str, Table)> {
        vec![
            ("editor", crate::editor::editor_keys),
            ("text input", crate::text_input::keys),
            ("canvas", crate::canvas::view::keys),
            ("reading view", crate::reading::view::keys),
            ("graph", crate::graph::keys),
            ("bases", crate::bases::toolbar::cell_keys),
            ("pdf", crate::pdf::view::mod_keys),
        ]
    }

    #[test]
    fn every_table_parses_on_every_platform() {
        for (name, table) in tables() {
            for os in ALL {
                let bound = strokes(table(), os);
                assert!(!bound.is_empty(), "{name} binds nothing on {os:?}");
                // No Cmd chord leaks off the Mac, where Cmd is the Super
                // (Windows) key.
                if !os.is_mac() {
                    for (s, a, _) in &bound {
                        assert!(!s.contains("cmd"), "{name}: {s} ({a}) on {os:?}");
                    }
                }
            }
        }
    }

    /// The clipboard, undo, select-all and the view chords are Cmd on
    /// macOS and Ctrl elsewhere, in every view that has them.
    #[test]
    fn mod_chords_follow_the_platform() {
        for (name, table) in tables() {
            let mac = strokes(table(), Os::Mac);
            let linux = strokes(table(), Os::Linux);
            // Each Mod chord bound off the Mac is bound to the same action
            // as the Cmd chord on it, and the Ctrl chord on a Mac is not
            // that action (it is the Mac's own, or nothing).
            for (s, action, ctx) in &linux {
                let Some(rest) = s.strip_prefix("ctrl-") else {
                    continue;
                };
                // A literal Ctrl binding, the same on a Mac (Ctrl+U, the
                // popup's Ctrl+N).
                if action_for(&mac, s, *ctx) == Some(*action) {
                    continue;
                }
                // Ctrl+Y and Ctrl+Arrow are not Mod's: they have their own
                // Mac keys, checked below.
                // The reading view's Ctrl+Shift+Up and Down go a line; the
                // Mac's Cmd+Shift+Down is the end of the note.
                if [
                    "y",
                    "left",
                    "right",
                    "shift-left",
                    "shift-right",
                    "shift-up",
                    "shift-down",
                ]
                .contains(&rest)
                    || rest.starts_with("backspace")
                    || rest.starts_with("delete")
                {
                    continue;
                }
                let cmd = format!("cmd-{rest}");
                assert_eq!(
                    action_for(&mac, &cmd, *ctx),
                    Some(*action),
                    "{name}: {s} is {action} on Linux, {cmd} on a Mac"
                );
            }
        }
    }

    #[test]
    fn the_editor_takes_the_macs_own_text_keys() {
        use crate::editor as e;
        let mac = strokes(crate::editor::editor_keys(), Os::Mac);
        let pc = strokes(crate::editor::editor_keys(), Os::Linux);
        let ed = Some("Editor");
        let on = |t: &[(String, &'static str, Option<&'static str>)], s: &str| action_for(t, s, ed);
        // The issue's table.
        assert_eq!(on(&mac, "cmd-c"), Some(e::Copy.name()));
        assert_eq!(on(&mac, "cmd-v"), Some(e::Paste.name()));
        assert_eq!(on(&mac, "cmd-x"), Some(e::Cut.name()));
        assert_eq!(on(&mac, "cmd-z"), Some(e::Undo.name()));
        assert_eq!(on(&mac, "cmd-shift-z"), Some(e::Redo.name()));
        assert_eq!(on(&mac, "cmd-a"), Some(e::SelectAll.name()));
        assert_eq!(on(&pc, "ctrl-c"), Some(e::Copy.name()));
        assert_eq!(on(&pc, "ctrl-y"), Some(e::Redo.name()));
        assert_eq!(on(&pc, "ctrl-shift-z"), Some(e::Redo.name()));
        // Cmd+Y is not redo on a Mac.
        assert_eq!(on(&mac, "cmd-y"), None);
        assert_eq!(on(&mac, "ctrl-y"), None);
        // Words with Option, lines and the document with Cmd.
        assert_eq!(on(&mac, "alt-left"), Some(e::MoveWordLeft.name()));
        assert_eq!(on(&mac, "alt-shift-right"), Some(e::SelectWordRight.name()));
        assert_eq!(on(&mac, "alt-backspace"), Some(e::DeleteWordLeft.name()));
        assert_eq!(on(&mac, "cmd-left"), Some(e::LineStart.name()));
        assert_eq!(on(&mac, "cmd-shift-right"), Some(e::SelectLineEnd.name()));
        assert_eq!(on(&mac, "cmd-up"), Some(e::DocumentStart.name()));
        assert_eq!(on(&mac, "cmd-backspace"), Some(e::DeleteToLineStart.name()));
        // Ctrl+Left switches spaces on a Mac; the editor leaves it alone.
        assert_eq!(on(&mac, "ctrl-left"), None);
        assert_eq!(on(&pc, "ctrl-left"), Some(e::MoveWordLeft.name()));
        assert_eq!(on(&pc, "alt-left"), None);
        // The Mac's Ctrl keys are its Emacs ones, not Mod's.
        assert_eq!(on(&mac, "ctrl-a"), Some(e::LineStart.name()));
        assert_eq!(on(&mac, "ctrl-e"), Some(e::LineEnd.name()));
        assert_eq!(on(&mac, "ctrl-k"), Some(e::DeleteToLineEnd.name()));
        assert_eq!(on(&pc, "ctrl-a"), Some(e::SelectAll.name()));
        // Vim keeps Ctrl on a Mac: the clipboard there is Cmd's. Ctrl+V is
        // its visual block mode on the others too, as in Obsidian; insert
        // mode is the `Editor` context, where it pastes.
        let vim = Some("VimEditor");
        assert_eq!(action_for(&mac, "cmd-v", vim), Some(e::Paste.name()));
        assert_eq!(action_for(&mac, "ctrl-v", vim), None);
        assert_eq!(action_for(&pc, "ctrl-v", vim), None);
        assert_eq!(
            action_for(&pc, "ctrl-shift-v", vim),
            Some(e::PastePlain.name())
        );
        assert_eq!(
            action_for(&pc, "ctrl-v", Some("Editor")),
            Some(e::Paste.name())
        );
        // The popup's Ctrl+N and Ctrl+P are Ctrl everywhere.
        for t in [&mac, &pc] {
            let popup = Some("SuggestPopup");
            assert_eq!(action_for(t, "ctrl-n", popup), Some(e::MoveDown.name()));
            assert_eq!(action_for(t, "ctrl-p", popup), Some(e::MoveUp.name()));
        }
    }

    #[test]
    fn a_text_field_takes_the_platforms_keys() {
        use crate::text_input as t;
        let mac = strokes(t::keys(), Os::Mac);
        let pc = strokes(t::keys(), Os::Windows);
        let ctx = Some("TextInput");
        assert_eq!(action_for(&mac, "cmd-c", ctx), Some(t::Copy.name()));
        assert_eq!(action_for(&mac, "cmd-a", ctx), Some(t::SelectAll.name()));
        assert_eq!(action_for(&mac, "alt-left", ctx), Some(t::WordLeft.name()));
        assert_eq!(action_for(&mac, "cmd-left", ctx), Some(t::Home.name()));
        // Obsidian swallows Mod+E in a field; on a Mac Ctrl+E is End.
        assert_eq!(action_for(&mac, "cmd-e", ctx), Some(t::Swallow.name()));
        assert_eq!(action_for(&mac, "ctrl-e", ctx), Some(t::End.name()));
        assert_eq!(action_for(&pc, "ctrl-e", ctx), Some(t::Swallow.name()));
        assert_eq!(action_for(&pc, "ctrl-a", ctx), Some(t::SelectAll.name()));
        assert_eq!(action_for(&pc, "ctrl-left", ctx), Some(t::WordLeft.name()));
        assert_eq!(action_for(&pc, "cmd-c", ctx), None);
    }

    /// Issue #84's table, row by row, in every view that has the row: the
    /// Mac's chord runs the action there and its Ctrl chord does not; the
    /// Windows and Linux chord runs it on both, and no Cmd chord does. Find,
    /// Save, Close tab and New tab are commands, checked in
    /// `scoria_commands`' own tests; the PDF view's Find is its own.
    #[test]
    fn the_issues_table_resolves_per_platform() {
        use crate::{bases::toolbar as b, canvas::view as c, editor as e};
        use crate::{pdf::view as p, reading::view as r, text_input as t};
        // (row, the Mac's chord, the Windows and Linux chord)
        let copy = ("Copy", "cmd-c", "ctrl-c");
        let paste = ("Paste", "cmd-v", "ctrl-v");
        let cut = ("Cut", "cmd-x", "ctrl-x");
        let undo = ("Undo", "cmd-z", "ctrl-z");
        let redo = ("Redo", "cmd-shift-z", "ctrl-y");
        let all = ("Select all", "cmd-a", "ctrl-a");
        let find = ("Find", "cmd-f", "ctrl-f");
        type Row = (&'static str, &'static str, &'static str);
        // (view, its keys, its context, each row with the action it runs)
        type View = (&'static str, Table, &'static str, Vec<(Row, &'static str)>);
        let views: Vec<View> = vec![
            (
                "editor",
                e::editor_keys,
                "Editor",
                vec![
                    (copy, e::Copy.name()),
                    (paste, e::Paste.name()),
                    (cut, e::Cut.name()),
                    (undo, e::Undo.name()),
                    (redo, e::Redo.name()),
                    (all, e::SelectAll.name()),
                ],
            ),
            (
                "vim",
                e::editor_keys,
                "VimEditor",
                // No Paste row: Ctrl+V is Vim's visual block mode outside
                // insert mode, see `the_editor_takes_the_macs_own_text_keys`.
                vec![
                    (copy, e::Copy.name()),
                    (cut, e::Cut.name()),
                    (undo, e::Undo.name()),
                    (all, e::SelectAll.name()),
                ],
            ),
            (
                "text field",
                t::keys,
                "TextInput",
                vec![
                    (copy, t::Copy.name()),
                    (paste, t::Paste.name()),
                    (cut, t::Cut.name()),
                    (all, t::SelectAll.name()),
                ],
            ),
            (
                "canvas",
                c::keys,
                "CanvasView",
                vec![
                    (copy, c::Copy.name()),
                    (paste, c::Paste.name()),
                    (cut, c::Cut.name()),
                    (undo, c::Undo.name()),
                    (redo, c::Redo.name()),
                    (all, c::SelectAll.name()),
                ],
            ),
            (
                // Ctrl+Y redid nothing in a base (1.15.1), so its redo is
                // Ctrl+Shift+Z off the Mac.
                "bases",
                b::cell_keys,
                "Bases",
                vec![
                    (copy, b::CopyCells.name()),
                    (paste, b::PasteCells.name()),
                    (undo, b::UndoCells.name()),
                    (("Redo", "cmd-shift-z", "ctrl-shift-z"), b::RedoCells.name()),
                    (all, b::SelectAllCells.name()),
                ],
            ),
            (
                "reading view",
                r::keys,
                "ReadingView",
                vec![(copy, r::Copy.name()), (all, r::SelectAll.name())],
            ),
            ("pdf", p::mod_keys, "PdfView", vec![(find, p::Find.name())]),
        ];
        for (view, table, ctx, rows) in views {
            let ctx = Some(ctx);
            let mac = strokes(table(), Os::Mac);
            for ((row, on_mac, on_pc), action) in rows {
                assert_eq!(
                    action_for(&mac, on_mac, ctx),
                    Some(action),
                    "{view}: {row} is {on_mac} on macOS"
                );
                assert_ne!(
                    action_for(&mac, on_pc, ctx),
                    Some(action),
                    "{view}: {on_pc} is not {row} on macOS"
                );
                for os in [Os::Windows, Os::Linux] {
                    let pc = strokes(table(), os);
                    assert_eq!(
                        action_for(&pc, on_pc, ctx),
                        Some(action),
                        "{view}: {row} is {on_pc} on {os:?}"
                    );
                    assert_ne!(
                        action_for(&pc, on_mac, ctx),
                        Some(action),
                        "{view}: {on_mac} is not {row} on {os:?}"
                    );
                }
            }
        }
        // The editor and the canvas take Ctrl+Shift+Z for redo too off the
        // Mac, as CodeMirror does, and neither takes Cmd+Y or Ctrl+Y on it.
        for (table, ctx, action) in [
            (e::editor_keys as Table, "Editor", e::Redo.name()),
            (c::keys, "CanvasView", c::Redo.name()),
        ] {
            let ctx = Some(ctx);
            let mac = strokes(table(), Os::Mac);
            assert_eq!(action_for(&mac, "cmd-y", ctx), None);
            assert_eq!(action_for(&mac, "ctrl-y", ctx), None);
            let pc = strokes(table(), Os::Windows);
            assert_eq!(action_for(&pc, "ctrl-shift-z", ctx), Some(action));
        }
    }

    #[test]
    fn mod_is_cmd_on_macos_and_ctrl_elsewhere() {
        let ctrl = Modifiers::control();
        let cmd = Modifiers::command();
        assert!(mod_held_on(&cmd, Os::Mac));
        assert!(!mod_held_on(&ctrl, Os::Mac));
        for os in [Os::Linux, Os::Windows] {
            assert!(mod_held_on(&ctrl, os));
            assert!(!mod_held_on(&cmd, os));
        }
    }
}
