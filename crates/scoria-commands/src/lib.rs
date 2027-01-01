//! Command ids, names and default hotkeys.
//!
//! Ids are the exact strings Obsidian registers (`data/commands.txt`), so that
//! `hotkeys.json` and `command-palette.json` from an existing vault apply
//! unchanged; names are the strings its command palette shows
//! (`data/names.txt`, observed in 1.14.4). Templated ids
//! (`workspace:goto-tab-<n>`, `editor:set-heading-<n>`, `editor:focus-<dir>`,
//! `editor:table-<action>`) are expanded at registration.

use scoria_formats::config::{Hotkey, Hotkeys};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Every known command id, one per line, `#` comments allowed.
pub const COMMAND_IDS: &str = include_str!("../data/commands.txt");

/// `id<TAB>name` per line in Obsidian's registration order.
pub const COMMAND_NAMES: &str = include_str!("../data/names.txt");

/// `id<TAB>icon` per line: the icon Obsidian 1.15.1 draws for each command
/// that registers one, by the class of the svg drawn (`lucide-bold`,
/// `vault`, `heading-glyph`).
pub const COMMAND_ICONS: &str = include_str!("../data/icons.txt");

/// Default bindings observed in Obsidian 1.14.4. `Mod` is Ctrl on Windows and
/// Linux and Cmd on macOS; macOS-only alternates are omitted here.
pub fn default_hotkeys() -> BTreeMap<&'static str, Vec<Hotkey>> {
    fn hk(mods: &[&str], key: &str) -> Hotkey {
        Hotkey {
            modifiers: mods.iter().map(|m| m.to_string()).collect(),
            key: key.to_string(),
            extra: Default::default(),
        }
    }
    let mut m: BTreeMap<&'static str, Vec<Hotkey>> = BTreeMap::new();
    let bind = |m: &mut BTreeMap<&'static str, Vec<Hotkey>>,
                id: &'static str,
                mods: &[&str],
                key: &str| {
        m.entry(id).or_default().push(hk(mods, key));
    };
    bind(&mut m, "command-palette:open", &["Mod"], "P");
    bind(&mut m, "switcher:open", &["Mod"], "O");
    bind(&mut m, "global-search:open", &["Mod", "Shift"], "F");
    bind(&mut m, "graph:open", &["Mod"], "G");
    bind(&mut m, "file-explorer:new-file", &["Mod"], "N");
    bind(
        &mut m,
        "file-explorer:new-file-in-new-pane",
        &["Mod", "Shift"],
        "N",
    );
    bind(&mut m, "editor:save-file", &["Mod"], "S");
    bind(&mut m, "editor:open-search", &["Mod"], "F");
    bind(&mut m, "editor:open-search-replace", &["Mod"], "H");
    bind(&mut m, "editor:insert-link", &["Mod"], "K");
    bind(&mut m, "editor:toggle-bold", &["Mod"], "B");
    bind(&mut m, "editor:toggle-italics", &["Mod"], "I");
    bind(&mut m, "editor:toggle-comments", &["Mod"], "/");
    // Obsidian registers this one with a lowercase key.
    bind(&mut m, "editor:toggle-checklist-status", &["Mod"], "l");
    bind(&mut m, "editor:delete-paragraph", &["Mod"], "D");
    bind(&mut m, "editor:follow-link", &["Alt"], "Enter");
    bind(&mut m, "editor:open-link-in-new-leaf", &["Mod"], "Enter");
    bind(
        &mut m,
        "editor:open-link-in-new-split",
        &["Mod", "Alt"],
        "Enter",
    );
    bind(
        &mut m,
        "editor:open-link-in-new-window",
        &["Mod", "Alt", "Shift"],
        "Enter",
    );
    bind(&mut m, "markdown:toggle-preview", &["Mod"], "E");
    bind(&mut m, "markdown:add-metadata-property", &["Mod"], ";");
    bind(&mut m, "workspace:new-tab", &["Mod"], "T");
    bind(&mut m, "workspace:close", &["Mod"], "W");
    bind(&mut m, "workspace:close-window", &["Mod", "Shift"], "W");
    bind(&mut m, "workspace:next-tab", &["Ctrl"], "Tab");
    bind(&mut m, "workspace:next-tab", &["Ctrl"], "PageDown");
    bind(&mut m, "workspace:previous-tab", &["Ctrl", "Shift"], "Tab");
    bind(&mut m, "workspace:previous-tab", &["Ctrl"], "PageUp");
    bind(&mut m, "workspace:goto-tab-1", &["Mod"], "1");
    bind(&mut m, "workspace:goto-tab-2", &["Mod"], "2");
    bind(&mut m, "workspace:goto-tab-3", &["Mod"], "3");
    bind(&mut m, "workspace:goto-tab-4", &["Mod"], "4");
    bind(&mut m, "workspace:goto-tab-5", &["Mod"], "5");
    bind(&mut m, "workspace:goto-tab-6", &["Mod"], "6");
    bind(&mut m, "workspace:goto-tab-7", &["Mod"], "7");
    bind(&mut m, "workspace:goto-tab-8", &["Mod"], "8");
    bind(&mut m, "workspace:goto-last-tab", &["Mod"], "9");
    bind(&mut m, "workspace:undo-close-pane", &["Mod", "Shift"], "T");
    bind(&mut m, "workspace:edit-file-title", &[], "F2");
    bind(&mut m, "app:go-back", &["Mod", "Alt"], "ArrowLeft");
    bind(&mut m, "app:go-forward", &["Mod", "Alt"], "ArrowRight");
    bind(&mut m, "app:open-settings", &["Mod"], ",");
    bind(&mut m, "app:open-help", &[], "F1");
    m
}

/// A registered command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    /// The palette name; the id itself when Obsidian does not register the
    /// command on desktop.
    pub name: String,
    /// Effective bindings: the user's `hotkeys.json` entry when present
    /// (an empty list unbinds), else the defaults.
    pub hotkeys: Vec<Hotkey>,
    pub default_hotkeys: Vec<Hotkey>,
    /// `hotkeys.json` has an entry for this command.
    pub custom: bool,
    /// The icon Obsidian draws for the command where it shows one, as
    /// `data/icons.txt` names it; `None` for a command that registers none,
    /// which Obsidian draws its question mark glyph for.
    pub icon: Option<&'static str>,
}

impl Command {
    /// The command has an observed desktop name.
    pub fn is_named(&self) -> bool {
        self.name != self.id
    }
}

/// Registry in registration order, indexed by id.
#[derive(Debug, Default)]
pub struct CommandRegistry {
    commands: Vec<Command>,
    index: HashMap<String, usize>,
    community: HashSet<String>,
}

impl CommandRegistry {
    pub fn new() -> CommandRegistry {
        CommandRegistry::default()
    }

    /// Seeds the registry with every known id in Obsidian's registration
    /// order (named commands first, the rest after them), with default hotkeys.
    pub fn with_known_ids() -> CommandRegistry {
        let defaults = default_hotkeys();
        let names = known_names();
        let icons = known_icons();
        let mut reg = CommandRegistry::new();
        let mut register = |id: &str, name: &str| {
            let hotkeys = defaults.get(id).cloned().unwrap_or_default();
            reg.register(Command {
                id: id.to_string(),
                name: name.to_string(),
                hotkeys: hotkeys.clone(),
                default_hotkeys: hotkeys,
                custom: false,
                icon: icons.get(id).copied(),
            });
        };
        for (id, name) in &names {
            register(id, name);
        }
        for id in known_ids() {
            if !names.iter().any(|(n, _)| n == &id) {
                register(id, id);
            }
        }
        reg
    }

    /// Applies `hotkeys.json`: each listed command takes the listed bindings,
    /// an empty list unbinds it. Unknown ids are registered unnamed so their
    /// bindings still show in the Hotkeys tab.
    pub fn apply_overrides(&mut self, overrides: &Hotkeys) {
        for (id, keys) in overrides {
            match self.index.get(id).copied() {
                Some(ix) => {
                    let c = &mut self.commands[ix];
                    c.hotkeys = keys.clone();
                    c.custom = true;
                }
                None => self.register(Command {
                    id: id.clone(),
                    name: id.clone(),
                    hotkeys: keys.clone(),
                    default_hotkeys: Vec::new(),
                    custom: true,
                    icon: None,
                }),
            }
        }
    }

    /// Drops every command that belongs to a core plugin `enabled` says is
    /// off, so the palette does not list it and no key is bound to it.
    ///
    /// Turning a plugin off in Obsidian takes its commands with it; this is
    /// how the same toggle reaches the palette and the hotkeys at once.
    pub fn retain_enabled(&mut self, enabled: impl Fn(&str) -> bool) {
        self.commands
            .retain(|c| plugin_of(&c.id).is_none_or(&enabled));
        self.index = self
            .commands
            .iter()
            .enumerate()
            .map(|(ix, c)| (c.id.clone(), ix))
            .collect();
    }

    pub fn register(&mut self, command: Command) {
        match self.index.get(&command.id).copied() {
            Some(ix) => self.commands[ix] = command,
            None => {
                self.index.insert(command.id.clone(), self.commands.len());
                self.commands.push(command);
            }
        }
    }

    /// Community commands are tracked explicitly, not inferred from the ID
    /// prefix or from unknown entries in a vault's hotkeys.json.
    pub fn register_community(&mut self, command: Command) -> bool {
        if self.index.contains_key(&command.id) {
            return false;
        }
        self.community.insert(command.id.clone());
        self.register(command);
        true
    }

    pub fn is_community(&self, id: &str) -> bool {
        self.community.contains(id) && self.index.contains_key(id)
    }

    /// Reserve known built-in IDs and their namespaces, even for disabled
    /// core plugins. Unknown hotkey entries are not built-in commands.
    pub fn reserves_command(&self, id: &str) -> bool {
        if self.get(id).is_some() || plugin_of(id).is_some() {
            return true;
        }
        let Some((prefix, _)) = id.split_once(':') else {
            return false;
        };
        self.iter()
            .any(|c| c.id.split_once(':').is_some_and(|(p, _)| p == prefix))
    }

    pub fn get(&self, id: &str) -> Option<&Command> {
        self.index.get(id).map(|&ix| &self.commands[ix])
    }

    /// Every command in registration order.
    pub fn iter(&self) -> impl Iterator<Item = &Command> {
        self.commands.iter()
    }

    /// Commands with an observed desktop name, in registration order.
    pub fn named(&self) -> impl Iterator<Item = &Command> {
        self.commands.iter().filter(|c| c.is_named())
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// Known ids with templated suffixes expanded.
pub fn known_ids() -> Vec<&'static str> {
    COMMAND_IDS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// Observed `(id, name)` pairs in registration order.
pub fn known_names() -> Vec<(&'static str, &'static str)> {
    COMMAND_NAMES
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| (id.trim(), name.trim()))
        .collect()
}

/// `(id, icon)` for every command Obsidian draws an icon of its own for.
pub fn known_icons() -> HashMap<&'static str, &'static str> {
    COMMAND_ICONS
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, icon)| (id.trim(), icon.trim()))
        .collect()
}

/// The desktop platform a binding or a label is made for. Only macOS
/// differs in what a key means: `Mod` is Cmd there and Ctrl elsewhere, and
/// its text keys (Option+arrow for a word, Cmd+arrow for a line, Cmd+Shift+Z
/// to redo) are its own. Every platform-dependent choice in this crate takes
/// one, so both answers are tested wherever the tests run; [`Os::current`]
/// is the one the app runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    /// The platform this build is for.
    pub const fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    pub const fn is_mac(self) -> bool {
        matches!(self, Os::Mac)
    }
}

/// The GPUI keystrokes a key binding written for every platform stands for
/// on `os`, or `None` when it is not bound there.
///
/// The spec is GPUI's own syntax (`ctrl-shift-z`, `alt-left`, several
/// strokes separated by spaces) with two additions:
///
/// - `mod-` is the platform's primary modifier, as `Mod` is in
///   `hotkeys.json`: Cmd on macOS, Ctrl elsewhere. A literal `ctrl-` stays
///   Ctrl everywhere, which on macOS is a different key from Cmd.
/// - A leading `mac:` binds only on macOS, `pc:` only on Windows and Linux,
///   for the keys whose meaning differs (`pc:ctrl-left` is a word left,
///   `mac:alt-left` the same on a Mac, where Ctrl+Left switches spaces).
pub fn resolve_binding(spec: &str, os: Os) -> Option<String> {
    let spec = match spec.split_once(':') {
        Some(("mac", rest)) if os.is_mac() => rest,
        Some(("pc", rest)) if !os.is_mac() => rest,
        Some(("mac" | "pc", _)) => return None,
        _ => spec,
    };
    let primary = if os.is_mac() { "cmd" } else { "ctrl" };
    let strokes: Vec<String> = spec
        .split_whitespace()
        .map(|stroke| {
            // The key is the last component, and may itself be `-`
            // (`ctrl--`), so only the leading modifiers are rewritten.
            let mut out = String::new();
            let mut rest = stroke;
            while let Some((head, tail)) = rest.split_once('-') {
                if tail.is_empty() {
                    break;
                }
                out.push_str(if head.eq_ignore_ascii_case("mod") {
                    primary
                } else {
                    head
                });
                out.push('-');
                rest = tail;
            }
            out.push_str(rest);
            out
        })
        .collect();
    Some(strokes.join(" "))
}

/// The label Obsidian shows for a binding on this platform; see
/// [`hotkey_label_on`].
pub fn hotkey_label(hotkey: &Hotkey) -> String {
    hotkey_label_on(hotkey, Os::current())
}

/// The label for a binding on `os`. On Windows and Linux it is Obsidian's,
/// e.g. `Ctrl + Shift + F` or `Ctrl + Alt + ←`, with `Mod` read as Ctrl. On
/// macOS it is the Mac's own notation, the modifiers as symbols in Apple's
/// order (Control, Option, Shift, Command) run together with the key:
/// `⇧⌘F`, `⌥⌘←`, `⌃⇥`.
pub fn hotkey_label_on(hotkey: &Hotkey, os: Os) -> String {
    let arrow = |k: &str| match k {
        "ArrowLeft" => Some("←"),
        "ArrowRight" => Some("→"),
        "ArrowUp" => Some("↑"),
        "ArrowDown" => Some("↓"),
        _ => None,
    };
    let key = |k: &str| match (k, arrow(k)) {
        (_, Some(a)) => a.to_string(),
        (" ", _) => "Space".to_string(),
        (k, _) if k.chars().count() == 1 => k.to_uppercase(),
        (k, _) => k.to_string(),
    };
    if os.is_mac() {
        let held = |names: &[&str]| hotkey.modifiers.iter().any(|m| names.contains(&m.as_str()));
        let mut label = String::new();
        for (names, symbol) in [
            (&["Ctrl"][..], "⌃"),
            (&["Alt"][..], "⌥"),
            (&["Shift"][..], "⇧"),
            (&["Mod", "Meta"][..], "⌘"),
        ] {
            if held(names) {
                label.push_str(symbol);
            }
        }
        label.push_str(&match hotkey.key.as_str() {
            "Enter" => "↩".to_string(),
            "Tab" => "⇥".to_string(),
            "Backspace" => "⌫".to_string(),
            "Delete" => "⌦".to_string(),
            "Escape" => "⎋".to_string(),
            k => key(k),
        });
        return label;
    }
    let mut parts: Vec<String> = hotkey
        .modifiers
        .iter()
        .map(|m| {
            match m.as_str() {
                "Mod" => "Ctrl",
                "Meta" => "Win",
                other => other,
            }
            .to_string()
        })
        .collect();
    parts.push(key(&hotkey.key));
    parts.join(" + ")
}

/// The GPUI keystroke for a binding on this platform; see [`keystroke_on`].
pub fn keystroke(hotkey: &Hotkey) -> Option<String> {
    keystroke_on(hotkey, Os::current())
}

/// The GPUI keystroke string for a binding on `os` (`ctrl-shift-f`,
/// `cmd-alt-left`), or `None` for a key GPUI cannot name. `Mod` is Cmd on
/// macOS and Ctrl elsewhere; `Ctrl` is Ctrl and `Meta` the Cmd (Super,
/// Windows) key everywhere.
pub fn keystroke_on(hotkey: &Hotkey, os: Os) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for m in &hotkey.modifiers {
        parts.push(match m.as_str() {
            "Mod" => {
                if os.is_mac() {
                    "cmd"
                } else {
                    "ctrl"
                }
            }
            "Ctrl" => "ctrl",
            "Shift" => "shift",
            "Alt" => "alt",
            "Meta" => "cmd",
            _ => return None,
        });
    }
    let key: String = match hotkey.key.as_str() {
        "ArrowLeft" => "left".into(),
        "ArrowRight" => "right".into(),
        "ArrowUp" => "up".into(),
        "ArrowDown" => "down".into(),
        "Enter" => "enter".into(),
        "Escape" => "escape".into(),
        "Tab" => "tab".into(),
        "Backspace" => "backspace".into(),
        "Delete" => "delete".into(),
        "Home" => "home".into(),
        "End" => "end".into(),
        "PageUp" => "pageup".into(),
        "PageDown" => "pagedown".into(),
        "Insert" => "insert".into(),
        " " => "space".into(),
        k if k.len() > 1 && k.starts_with('F') && k[1..].chars().all(|c| c.is_ascii_digit()) => {
            k.to_lowercase()
        }
        k if k.chars().count() == 1 => k.to_lowercase(),
        _ => return None,
    };
    let mut s = parts.join("-");
    if !s.is_empty() {
        s.push('-');
    }
    s.push_str(&key);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_well_formed() {
        let ids = known_ids();
        assert!(
            ids.len() >= 190,
            "expected the full inventory, got {}",
            ids.len()
        );
        let set: HashSet<_> = ids.iter().collect();
        assert_eq!(set.len(), ids.len(), "duplicate command id");
        for id in &ids {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == ':'),
                "{id}"
            );
        }
    }

    #[test]
    fn names_cover_registered_desktop_commands() {
        let ids: HashSet<_> = known_ids().into_iter().collect();
        let names = known_names();
        assert!(names.len() >= 220, "got {}", names.len());
        for (id, name) in &names {
            assert!(ids.contains(id), "{id} named but not in commands.txt");
            assert!(!name.is_empty());
        }
        let reg = CommandRegistry::with_known_ids();
        assert_eq!(
            reg.get("command-palette:open").unwrap().name,
            "Command palette: Open command palette"
        );
        assert_eq!(reg.get("app:go-back").unwrap().name, "Navigate back");
        // Not registered on desktop: kept, but unnamed.
        assert!(!reg.get("editor:undo").unwrap().is_named());
        // Registration order starts with the editor's file commands.
        assert_eq!(reg.iter().next().unwrap().id, "editor:save-file");
        assert_eq!(reg.named().count(), names.len());
    }

    #[test]
    fn default_hotkeys_target_known_ids() {
        let ids: HashSet<_> = known_ids().into_iter().collect();
        for id in default_hotkeys().keys() {
            assert!(ids.contains(id), "{id} not in commands.txt");
        }
        let reg = CommandRegistry::with_known_ids();
        assert_eq!(reg.get("command-palette:open").unwrap().hotkeys[0].key, "P");
        assert!(reg.get("app:reload").unwrap().hotkeys.is_empty());
        assert_eq!(reg.get("workspace:next-tab").unwrap().hotkeys.len(), 2);
    }

    #[test]
    fn overrides_replace_and_unbind() {
        let mut reg = CommandRegistry::with_known_ids();
        let text = r#"{"editor:toggle-bold":[{"modifiers":["Mod","Shift"],"key":"B"}],"app:go-back":[],"my-plugin:thing":[{"modifiers":["Alt"],"key":"X"}]}"#;
        let hk: Hotkeys = serde_json::from_str(text).unwrap();
        reg.apply_overrides(&hk);
        let bold = reg.get("editor:toggle-bold").unwrap();
        assert!(bold.custom);
        assert_eq!(bold.hotkeys[0].modifiers, vec!["Mod", "Shift"]);
        assert_eq!(bold.default_hotkeys[0].modifiers, vec!["Mod"]);
        let back = reg.get("app:go-back").unwrap();
        assert!(back.custom && back.hotkeys.is_empty());
        assert!(!back.default_hotkeys.is_empty());
        let extra = reg.get("my-plugin:thing").unwrap();
        assert!(extra.custom && !extra.is_named());
        assert!(!reg.get("editor:toggle-italics").unwrap().custom);
    }

    #[test]
    fn labels_and_keystrokes() {
        let hk = |mods: &[&str], key: &str| Hotkey {
            modifiers: mods.iter().map(|m| m.to_string()).collect(),
            key: key.to_string(),
            extra: Default::default(),
        };
        // `Mod` is Obsidian's platform modifier: Cmd on macOS, Ctrl
        // everywhere else. A literal `Ctrl` stays Ctrl on every platform,
        // because on macOS the two are different keys.
        for os in [Os::Linux, Os::Windows] {
            let label = |mods: &[&str], key: &str| hotkey_label_on(&hk(mods, key), os);
            let stroke = |mods: &[&str], key: &str| keystroke_on(&hk(mods, key), os);
            assert_eq!(label(&["Mod", "Shift"], "F"), "Ctrl + Shift + F");
            assert_eq!(label(&["Mod", "Alt"], "ArrowLeft"), "Ctrl + Alt + ←");
            assert_eq!(label(&["Mod"], "l"), "Ctrl + L");
            assert_eq!(label(&["Meta"], "F"), "Win + F");
            assert_eq!(label(&[], "F2"), "F2");
            assert_eq!(label(&["Ctrl"], " "), "Ctrl + Space");
            assert_eq!(stroke(&["Mod", "Shift"], "F").unwrap(), "ctrl-shift-f");
            assert_eq!(
                stroke(&["Mod", "Alt"], "ArrowLeft").unwrap(),
                "ctrl-alt-left"
            );
            assert_eq!(stroke(&["Mod"], ",").unwrap(), "ctrl-,");
            assert_eq!(stroke(&["Meta"], "K").unwrap(), "cmd-k");
        }
        let label = |mods: &[&str], key: &str| hotkey_label_on(&hk(mods, key), Os::Mac);
        let stroke = |mods: &[&str], key: &str| keystroke_on(&hk(mods, key), Os::Mac);
        assert_eq!(label(&["Mod", "Shift"], "F"), "⇧⌘F");
        // Apple's order whatever order the file lists them in.
        assert_eq!(label(&["Shift", "Alt", "Mod", "Ctrl"], "F"), "⌃⌥⇧⌘F");
        assert_eq!(label(&["Mod", "Alt"], "ArrowLeft"), "⌥⌘←");
        assert_eq!(label(&["Mod"], "l"), "⌘L");
        assert_eq!(label(&["Meta"], "F"), "⌘F");
        assert_eq!(label(&["Ctrl"], "Tab"), "⌃⇥");
        assert_eq!(label(&["Mod"], "Enter"), "⌘↩");
        assert_eq!(label(&[], "F2"), "F2");
        assert_eq!(stroke(&["Mod", "Shift"], "F").unwrap(), "cmd-shift-f");
        assert_eq!(
            stroke(&["Mod", "Alt"], "ArrowLeft").unwrap(),
            "cmd-alt-left"
        );
        assert_eq!(stroke(&["Mod"], ",").unwrap(), "cmd-,");
        assert_eq!(stroke(&["Meta"], "K").unwrap(), "cmd-k");
        for os in [Os::Mac, Os::Linux, Os::Windows] {
            let stroke = |mods: &[&str], key: &str| keystroke_on(&hk(mods, key), os);
            assert_eq!(stroke(&["Ctrl"], "PageDown").unwrap(), "ctrl-pagedown");
            assert_eq!(stroke(&["Ctrl"], "Tab").unwrap(), "ctrl-tab");
            assert_eq!(stroke(&[], "F1").unwrap(), "f1");
            assert_eq!(stroke(&["Hyper"], "F1"), None);
        }
        // The current platform's wrappers answer for it.
        let h = hk(&["Mod"], "P");
        assert_eq!(keystroke(&h), keystroke_on(&h, Os::current()));
        assert_eq!(hotkey_label(&h), hotkey_label_on(&h, Os::current()));
        assert_eq!(Os::current().is_mac(), cfg!(target_os = "macos"));
    }

    /// Every default `Mod` binding becomes a Cmd chord on macOS and a Ctrl
    /// one elsewhere, and the tab keys, which Obsidian binds to Ctrl on
    /// every platform, stay Ctrl on macOS too.
    #[test]
    fn default_hotkeys_are_cmd_on_macos_only() {
        let reg = CommandRegistry::with_known_ids();
        let strokes = |id: &str, os: Os| -> Vec<String> {
            reg.get(id)
                .unwrap()
                .hotkeys
                .iter()
                .filter_map(|h| keystroke_on(h, os))
                .collect()
        };
        for (id, mac, pc) in [
            ("command-palette:open", "cmd-p", "ctrl-p"),
            ("file-explorer:new-file", "cmd-n", "ctrl-n"),
            ("editor:save-file", "cmd-s", "ctrl-s"),
            ("editor:open-search", "cmd-f", "ctrl-f"),
            ("workspace:close", "cmd-w", "ctrl-w"),
            ("workspace:new-tab", "cmd-t", "ctrl-t"),
            ("app:go-back", "cmd-alt-left", "ctrl-alt-left"),
            ("app:open-settings", "cmd-,", "ctrl-,"),
        ] {
            assert_eq!(strokes(id, Os::Mac), [mac], "{id}");
            assert_eq!(strokes(id, Os::Linux), [pc], "{id}");
            assert_eq!(strokes(id, Os::Windows), [pc], "{id}");
        }
        for os in [Os::Mac, Os::Linux] {
            assert_eq!(
                strokes("workspace:next-tab", os),
                ["ctrl-tab", "ctrl-pagedown"]
            );
            assert_eq!(
                strokes("workspace:previous-tab", os),
                ["ctrl-shift-tab", "ctrl-pageup"]
            );
        }
        // A `hotkeys.json` entry keeps its meaning: `Mod` follows the
        // platform, a literal `Ctrl` or `Meta` does not.
        let mut reg = CommandRegistry::with_known_ids();
        let text = r#"{"editor:toggle-bold":[{"modifiers":["Mod","Shift"],"key":"B"}],"editor:toggle-italics":[{"modifiers":["Ctrl"],"key":"I"},{"modifiers":["Meta"],"key":"J"}]}"#;
        reg.apply_overrides(&serde_json::from_str(text).unwrap());
        let s = |id: &str, os: Os| -> Vec<String> {
            reg.get(id)
                .unwrap()
                .hotkeys
                .iter()
                .filter_map(|h| keystroke_on(h, os))
                .collect()
        };
        assert_eq!(s("editor:toggle-bold", Os::Mac), ["cmd-shift-b"]);
        assert_eq!(s("editor:toggle-bold", Os::Linux), ["ctrl-shift-b"]);
        assert_eq!(s("editor:toggle-italics", Os::Mac), ["ctrl-i", "cmd-j"]);
        assert_eq!(s("editor:toggle-italics", Os::Linux), ["ctrl-i", "cmd-j"]);
    }

    /// Issue #84's rows that are commands: Find, Save, Close tab and New
    /// tab are Cmd on macOS and Ctrl on Windows and Linux, and a
    /// `hotkeys.json` entry for one of them replaces the default on every
    /// platform, its `Mod` read per platform as well.
    #[test]
    fn the_issues_command_rows_and_a_users_override() {
        let strokes = |reg: &CommandRegistry, id: &str, os: Os| -> Vec<String> {
            reg.get(id)
                .unwrap()
                .hotkeys
                .iter()
                .filter_map(|h| keystroke_on(h, os))
                .collect()
        };
        let reg = CommandRegistry::with_known_ids();
        for (row, id, mac, pc) in [
            ("Find", "editor:open-search", "cmd-f", "ctrl-f"),
            ("Save", "editor:save-file", "cmd-s", "ctrl-s"),
            ("Close tab", "workspace:close", "cmd-w", "ctrl-w"),
            ("New tab", "workspace:new-tab", "cmd-t", "ctrl-t"),
        ] {
            assert_eq!(strokes(&reg, id, Os::Mac), [mac], "{row} on macOS");
            for os in [Os::Windows, Os::Linux] {
                assert_eq!(strokes(&reg, id, os), [pc], "{row} on {os:?}");
            }
        }
        // The user's bindings win: Save moved to Mod+Shift+S, New tab to a
        // literal Ctrl+T (Ctrl on a Mac too), Close tab unbound.
        let mut reg = CommandRegistry::with_known_ids();
        let text = r#"{
            "editor:save-file": [{"modifiers": ["Mod", "Shift"], "key": "S"}],
            "workspace:new-tab": [{"modifiers": ["Ctrl"], "key": "T"}],
            "workspace:close": []
        }"#;
        reg.apply_overrides(&serde_json::from_str(text).unwrap());
        assert_eq!(strokes(&reg, "editor:save-file", Os::Mac), ["cmd-shift-s"]);
        assert_eq!(strokes(&reg, "workspace:new-tab", Os::Mac), ["ctrl-t"]);
        assert!(strokes(&reg, "workspace:close", Os::Mac).is_empty());
        for os in [Os::Windows, Os::Linux] {
            assert_eq!(strokes(&reg, "editor:save-file", os), ["ctrl-shift-s"]);
            assert_eq!(strokes(&reg, "workspace:new-tab", os), ["ctrl-t"]);
            assert!(strokes(&reg, "workspace:close", os).is_empty());
        }
        // The defaults are kept beside the override, for the Hotkeys tab's
        // restore, but are not what binds.
        let save = reg.get("editor:save-file").unwrap();
        assert!(save.custom);
        assert_eq!(
            keystroke_on(&save.default_hotkeys[0], Os::Mac).unwrap(),
            "cmd-s"
        );
        // An untouched row keeps its default.
        assert_eq!(strokes(&reg, "editor:open-search", Os::Mac), ["cmd-f"]);
    }

    #[test]
    fn a_binding_spec_resolves_per_platform() {
        let r = resolve_binding;
        assert_eq!(r("mod-c", Os::Mac).unwrap(), "cmd-c");
        assert_eq!(r("mod-c", Os::Linux).unwrap(), "ctrl-c");
        assert_eq!(r("mod-c", Os::Windows).unwrap(), "ctrl-c");
        assert_eq!(r("mod-shift-z", Os::Mac).unwrap(), "cmd-shift-z");
        // The key itself may be `-` or `=`.
        assert_eq!(r("mod--", Os::Mac).unwrap(), "cmd--");
        assert_eq!(r("mod--", Os::Linux).unwrap(), "ctrl--");
        assert_eq!(r("mod-shift-=", Os::Mac).unwrap(), "cmd-shift-=");
        // A literal Ctrl is Ctrl everywhere.
        assert_eq!(r("ctrl-tab", Os::Mac).unwrap(), "ctrl-tab");
        assert_eq!(r("ctrl-a", Os::Mac).unwrap(), "ctrl-a");
        assert_eq!(r("left", Os::Mac).unwrap(), "left");
        assert_eq!(r("-", Os::Mac).unwrap(), "-");
        // Platform-only bindings.
        assert_eq!(r("mac:alt-left", Os::Mac).unwrap(), "alt-left");
        assert_eq!(r("mac:alt-left", Os::Linux), None);
        assert_eq!(r("pc:ctrl-y", Os::Windows).unwrap(), "ctrl-y");
        assert_eq!(r("pc:ctrl-y", Os::Mac), None);
        assert_eq!(r("mac:mod-up", Os::Mac).unwrap(), "cmd-up");
        // Several strokes.
        assert_eq!(r("mod-k mod-s", Os::Mac).unwrap(), "cmd-k cmd-s");
        // A colon that is the key is not a platform tag.
        assert_eq!(r("shift-:", Os::Mac).unwrap(), "shift-:");
    }
}

/// The core plugin a command id belongs to, if any.
///
/// An id's prefix is its plugin's own id almost everywhere — `graph:open`
/// is the Graph view plugin's — so the prefix is what this looks up in
/// [`scoria_formats::config::CORE_PLUGINS`]. The exceptions are the two
/// prefixes Obsidian spells differently from the plugin, and the ids that
/// belong to the app rather than to a plugin (`app:`, `editor:`,
/// `workspace:`, `markdown:` and the rest), which answer `None` and are
/// never taken away.
pub fn plugin_of(id: &str) -> Option<&'static str> {
    // Obsidian's oldest core plugins register ids with no prefix at all.
    // There are seven of them and they are named here, because nothing in
    // the id says which plugin it came from.
    let unprefixed = match id {
        "daily-notes" => Some("daily-notes"),
        "insert-template" | "insert-current-date" | "insert-current-time" => Some("templates"),
        "zk-prefixer" | "insert-unique-link" => Some("zk-prefixer"),
        "random-note" => Some("random-note"),
        _ => None,
    };
    if let Some(id) = unprefixed {
        return Some(id);
    }
    let prefix = id.split_once(':')?.0;
    // `outgoing-links:open` is the `outgoing-link` plugin's.
    let prefix = match prefix {
        "outgoing-links" => "outgoing-link",
        other => other,
    };
    scoria_formats::config::CORE_PLUGINS
        .iter()
        .find(|p| p.id == prefix)
        .map(|p| p.id)
}

#[cfg(test)]
mod plugin_tests {
    use super::*;

    /// `2026-12-25-suggester-wrap-command-icons.json`, `s02`: the icons of
    /// the rows the 2026-12-25 pins probe read, a command with none, and
    /// every listed id a named command.
    #[test]
    fn commands_carry_the_icons_obsidian_draws_for_them() {
        let registry = CommandRegistry::with_known_ids();
        let icon = |id: &str| registry.get(id).and_then(|c| c.icon);
        assert_eq!(icon("editor:toggle-bold"), Some("lucide-bold"));
        assert_eq!(icon("editor:toggle-italics"), Some("lucide-italic"));
        assert_eq!(icon("graph:open"), Some("lucide-git-fork"));
        assert_eq!(icon("switcher:open"), Some("lucide-navigation"));
        assert_eq!(icon("workspace:toggle-pin"), Some("lucide-pin"));
        assert_eq!(icon("app:open-vault"), Some("vault"));
        assert_eq!(icon("editor:set-heading-3"), Some("lucide-heading-3"));
        assert_eq!(icon("editor:save-file"), None);
        assert_eq!(icon("theme:switch"), None);
        let names = known_names();
        for id in known_icons().keys() {
            assert!(names.iter().any(|(n, _)| n == id), "{id} has no name");
        }
    }

    #[test]
    fn community_ids_cannot_override_registered_commands() {
        let mut registry = CommandRegistry::with_known_ids();
        assert!(registry.reserves_command("editor:plugin-command"));
        assert!(registry.reserves_command("graph:plugin-command"));
        assert!(!registry.reserves_command("example-plugin:count-words"));
        let command = Command {
            id: "example-plugin:count-words".into(),
            name: "Example: Count words".into(),
            hotkeys: Vec::new(),
            default_hotkeys: Vec::new(),
            custom: false,
            icon: None,
        };
        assert!(registry.register_community(command.clone()));
        assert!(registry.is_community(&command.id));
        assert!(!registry.register_community(command));
        assert!(!registry.is_community("editor:save-file"));
    }

    #[test]
    fn a_command_belongs_to_the_plugin_its_prefix_names() {
        assert_eq!(plugin_of("graph:open"), Some("graph"));
        assert_eq!(plugin_of("daily-notes:goto-prev"), Some("daily-notes"));
        assert_eq!(plugin_of("file-explorer:new-file"), Some("file-explorer"));
        // The one prefix Obsidian spells differently from the plugin.
        assert_eq!(plugin_of("outgoing-links:open"), Some("outgoing-link"));
        // The app's own commands belong to no plugin and never go away.
        assert_eq!(plugin_of("app:go-back"), None);
        // The seven Obsidian registers with no prefix at all.
        assert_eq!(plugin_of("daily-notes"), Some("daily-notes"));
        assert_eq!(plugin_of("insert-template"), Some("templates"));
        assert_eq!(plugin_of("insert-current-date"), Some("templates"));
        assert_eq!(plugin_of("zk-prefixer"), Some("zk-prefixer"));
        assert_eq!(plugin_of("insert-unique-link"), Some("zk-prefixer"));
        assert_eq!(plugin_of("random-note"), Some("random-note"));
        assert_eq!(plugin_of("editor:toggle-bold"), None);
        assert_eq!(plugin_of("workspace:split-vertical"), None);
        assert_eq!(plugin_of("markdown:add-alias"), None);
        assert_eq!(plugin_of("no-colon-at-all"), None);
    }

    #[test]
    fn a_disabled_plugin_takes_its_commands_with_it() {
        let mut reg = CommandRegistry::with_known_ids();
        let before = reg.iter().count();
        assert!(reg.get("graph:open").is_some());
        reg.retain_enabled(|id| id != "graph");
        assert!(reg.get("graph:open").is_none(), "graph commands stayed");
        assert!(reg.get("app:go-back").is_some(), "an app command went");
        assert!(reg.iter().count() < before);
        // The index still answers for what is left.
        let ids: Vec<String> = reg.iter().map(|c| c.id.clone()).collect();
        for id in ids {
            assert_eq!(reg.get(&id).map(|g| g.id.clone()), Some(id));
        }
    }
}
