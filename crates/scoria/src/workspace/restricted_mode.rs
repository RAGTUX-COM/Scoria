//! Restricted mode: no community plugin of a vault runs until the person at
//! this machine has turned them on for that vault
//! ([[Plugin SDK#Security model]]). The answer is Scoria's own and outside
//! the vault ([`scoria_vault::restricted`]); this is what the app does with
//! it.
//!
//! Every plugin that runs came out of [`load`], which is the only place in
//! the app that makes a runtime with plugins in it and which looks at the
//! switch first. Everything else a plugin does (its commands and their
//! hotkeys, its settings tab, its code blocks, menu rows, events and links)
//! is asked of that runtime, in every window, so with the switch on there
//! is nothing to ask.

use super::*;
use scoria_plugin::Runtime;
use scoria_vault::restricted::{self, Switch};

/// The enabled plugins of `vault`, compiled and started, or a runtime with
/// none, nothing read of any, unless `switch` allows them.
pub(super) fn load(
    switch: &Switch,
    vault: &Vault,
    enabled: &[String],
    reserved: impl Fn(&str) -> bool,
    cache: Option<PathBuf>,
) -> (Runtime, Vec<String>) {
    if !switch.allows_plugins() {
        return (Runtime::default(), Vec::new());
    }
    Runtime::load_cached(vault, enabled, reserved, cache)
}

/// What is said as a vault opens with `enabled` plugins on its list that do
/// not run. Nothing once Restricted mode was turned on here: Obsidian does
/// not ask about such a vault again either. No name of a plugin's: those
/// are the vault's words.
fn notice(switch: &Switch, enabled: usize) -> Option<String> {
    if enabled == 0 || matches!(switch, Switch::Off | Switch::On) {
        return None;
    }
    let plugins = match enabled {
        1 => "1 community plugin that is enabled in this vault does".to_string(),
        n => format!("{n} community plugins that are enabled in this vault do"),
    };
    Some(format!(
        "Restricted mode is on, so the {plugins} not run. If you trust the vault, turn community plugins on in Settings > Community plugins."
    ))
}

impl VaultState {
    pub fn restricted_mode(&self) -> Switch {
        self.restricted
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_restricted_mode(&self, switch: Switch) {
        *self.restricted.write().unwrap_or_else(|e| e.into_inner()) = switch;
    }

    /// The switch as plugins are about to load: one that was off is read
    /// again, since another Scoria may have turned it on. One that was on
    /// stays on until it is turned off in this window or the vault is
    /// opened again.
    pub(super) fn restricted_mode_now(&self) -> Switch {
        if self.restricted_mode().allows_plugins() {
            self.set_restricted_mode(restricted::read(&self.root));
        }
        self.restricted_mode()
    }
}

impl Workspace {
    /// Says, as a vault opens, that its enabled plugins do not run.
    pub(super) fn say_restricted(&mut self, state: &VaultState, cx: &mut Context<Self>) {
        let enabled = state.native_plugins().len();
        if let Some(text) = notice(&state.restricted_mode(), enabled) {
            self.report(text, cx);
        }
    }

    /// Builds again whatever is on screen with a note's code blocks in it,
    /// from the text the views hold: other plugins draw them now, or none.
    /// What a plugin drew does not outlast it.
    pub(super) fn redraw_code_blocks(&mut self, cx: &mut Context<Self>) {
        let editors: Vec<_> = self.groups.iter().map(|g| g.editor.clone()).collect();
        for editor in editors {
            editor.update(cx, |e, cx| e.redraw(cx));
            self.views_follow(&editor, cx);
        }
        for group in &self.groups {
            group.canvas.update(cx, |c, cx| c.redraw_cards(cx));
        }
        // The side panes of a stack are built again as they are drawn.
        self.stacks.previews.clear();
        self.reset_preview(cx);
        for shown in &self.hover_preview.shown {
            if let Some(editor) = &shown.editing {
                editor.update(cx, |e, cx| e.redraw(cx));
            }
        }
        if let Some(state) = self.state.clone() {
            self.refresh_panes(&state, cx);
        }
    }

    /// Settings turned Restricted mode on or off for the vault at `root`,
    /// the one it showed when it asked. Off starts the enabled plugins; on
    /// takes the running ones down at once, whether or not the answer could
    /// be written.
    pub(super) fn set_restricted_mode(
        &mut self,
        root: &Path,
        restricted: bool,
        cx: &mut Context<Self>,
    ) {
        // The answer was about that vault: not about another one opened in
        // its place while the question was up.
        let Some(state) = self.state.clone().filter(|state| state.root == root) else {
            return;
        };
        let written = restricted::write(&state.root, restricted);
        match (&written, restricted) {
            (Ok(()), false) => state.set_restricted_mode(Switch::Off),
            (Err(why), false) => {
                self.report(
                    format!("Restricted mode could not be turned off: {why}"),
                    cx,
                );
                return;
            }
            (_, true) => state.set_restricted_mode(Switch::On),
        }
        if let (Err(why), true) = (&written, restricted) {
            self.report(
                format!(
                    "Restricted mode is on until this vault is opened again; it could not be kept: {why}"
                ),
                cx,
            );
        }
        self.load_native_plugins(&state, cx);
        self.rebuild_commands(&state, None, cx);
        self.apply_app_config(&state, cx);
        self.refresh_vault_views(cx);
        self.redraw_code_blocks(cx);
        self.settings
            .update(cx, |s, cx| s.restricted_mode_changed(cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault that enables the test guest, as one received from somebody.
    fn received() -> (tempfile::TempDir, Vault, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".obsidian/plugins/test-guest");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("manifest.json"),
            r#"{"id":"test-guest","name":"Test Guest","version":"0.0.0","scoria":{"apiVersion":1,"readVault":true,"events":["modify"]}}"#,
        )
        .unwrap();
        std::fs::write(
            folder.join("scoria.wasm"),
            include_bytes!("../../../scoria-plugin/tests/guest.wasm"),
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault, vec!["test-guest".to_string()])
    }

    #[test]
    fn nothing_of_an_enabled_plugin_is_loaded_unless_the_switch_is_off() {
        let (_dir, vault, enabled) = received();
        let cache = tempfile::tempdir().unwrap();
        let cached = || std::fs::read_dir(cache.path()).unwrap().count();
        for switch in [
            Switch::Unset,
            Switch::On,
            Switch::Unknown("unreadable".into()),
        ] {
            let kept = Some(cache.path().to_path_buf());
            let (mut runtime, errors) = load(&switch, &vault, &enabled, |_| false, kept);
            assert_eq!(errors, Vec::<String>::new());
            assert_eq!(runtime.commands().count(), 0, "{switch:?}");
            assert_eq!(runtime.names().count(), 0);
            assert_eq!(runtime.languages().count(), 0);
            assert!(!runtime.wants_events() && !runtime.wants_menus());
            assert!(runtime.setting_tabs(None).is_empty());
            // No engine: nothing was compiled, and no code was kept.
            assert!(runtime.epoch_hand().is_none());
            assert_eq!(cached(), 0);
        }
        let kept = Some(cache.path().to_path_buf());
        let (runtime, _) = load(&Switch::Off, &vault, &enabled, |_| false, kept);
        assert!(runtime.epoch_hand().is_some());
        assert_eq!(cached(), 1);
    }

    /// The app makes a runtime with plugins in it in one place, [`load`].
    #[test]
    fn plugins_are_loaded_in_one_place() {
        fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut found = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            // What is not a test: each file's tests come last.
            let code = text.split("\nmod tests {").next().unwrap();
            for call in [
                "Runtime::load",
                "Runtime::load_cached",
                "Runtime::load_by_hand",
            ] {
                for _ in code.matches(&format!("{call}(")) {
                    found.push((file.file_name().unwrap().to_owned(), call));
                }
            }
        }
        assert_eq!(
            found,
            [("restricted_mode.rs".into(), "Runtime::load_cached")]
        );
    }

    #[test]
    fn a_vault_whose_plugins_do_not_run_says_so_unless_that_was_chosen() {
        assert_eq!(notice(&Switch::Unset, 0), None);
        assert_eq!(notice(&Switch::Off, 2), None);
        assert_eq!(notice(&Switch::On, 2), None);
        assert_eq!(
            notice(&Switch::Unset, 1).unwrap(),
            "Restricted mode is on, so the 1 community plugin that is enabled in this vault does \
             not run. If you trust the vault, turn community plugins on in Settings > Community \
             plugins."
        );
        let unknown = Switch::Unknown("a reason".into());
        assert!(notice(&unknown, 2)
            .unwrap()
            .contains("the 2 community plugins"));
    }
}
