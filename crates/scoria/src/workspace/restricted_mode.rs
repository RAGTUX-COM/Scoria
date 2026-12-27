//! Restricted mode: no community plugin of a vault runs until the person at
//! this machine has turned them on for that vault
//! ([[Plugin SDK#Security model]]). The answer is Scoria's own and outside
//! the vault ([`scoria_vault::restricted`]); this is what the app does with
//! it.
//!
//! Every plugin that runs came out of [`load`], which is the only place in
//! the app that makes a runtime with plugins in it. It needs the leave
//! ([`scoria_vault::restricted::Leave`]) that only an answer on record
//! gives, which the runtime keeps and looks at again before each use
//! ([`SharedPlugins::lock`]), so that the answer changed by another Scoria
//! holds here too. Everything else a plugin does (its commands and their
//! hotkeys, its settings tab, its code blocks, menu rows, events and links)
//! is asked of that runtime, in every window, so with the switch on there
//! is nothing to ask.

use super::*;
use scoria_plugin::{Enabled, Runtime};
use scoria_vault::restricted::{self, Switch};

/// The vault's Scoria plugins by folder: the manifest the host loads each
/// by, or why it does not load.
pub type Installed = std::collections::BTreeMap<String, Result<scoria_plugin::Manifest, String>>;

/// The enabled plugins of the vault, compiled and started -- those that
/// were `agreed` to as they were read then, where somebody was just asked
/// -- or a runtime with none, nothing read of any, unless `switch` has leave
/// to run them.
pub(super) fn load(
    switch: &Switch,
    state: &VaultState,
    agreed: Option<&Enabled>,
    reserved: impl Fn(&str) -> bool,
    cache: Option<PathBuf>,
) -> (Runtime, Vec<String>) {
    let Some(leave) = switch.leave() else {
        return (Runtime::default(), Vec::new());
    };
    let read;
    let enabled = match agreed {
        Some(agreed) => agreed,
        None => {
            read = state.read_enabled();
            &read
        }
    };
    Runtime::load(leave, &state.vault(), enabled, reserved, cache)
}

/// What is said as a vault opens with `enabled` plugins on its list that do
/// not run. Nothing once Restricted mode was turned on here: Obsidian does
/// not ask about such a vault again either. No name of a plugin's: those
/// are the vault's words.
fn notice(switch: &Switch, enabled: usize) -> Option<String> {
    if enabled == 0 || matches!(switch, Switch::Off(_) | Switch::On) {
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

    /// What the enabled list comes to in the vault now.
    pub fn read_enabled(&self) -> Enabled {
        Enabled::read(&self.vault(), &self.native_plugins())
    }

    /// The vault's Scoria plugins, as last looked for.
    pub fn installed(&self) -> Arc<Installed> {
        self.installed
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Looks for them again: as plugins load and as Settings opens.
    pub fn refresh_installed(&self) {
        let found = Arc::new(scoria_plugin::installed(&self.vault()));
        *self.installed.write().unwrap_or_else(|e| e.into_inner()) = found;
    }

    /// How many plugins that are in the vault its list enables.
    pub fn enabled_here(&self) -> usize {
        let (installed, enabled) = (self.installed(), self.native_plugins());
        (installed.keys()).filter(|id| enabled.contains(id)).count()
    }

    /// The switch as plugins are about to load: one that was off is read
    /// again, since another Scoria may have turned it on, and so that the
    /// leave to run them is a fresh one. One that was on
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
        let enabled = state.enabled_here();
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
    /// the one it showed when it asked. Off, with what was `agreed` to,
    /// starts those plugins; on takes the running ones down at once,
    /// whether or not the answer could be written.
    pub(super) fn set_restricted_mode(
        &mut self,
        root: &Path,
        agreed: Option<&Enabled>,
        cx: &mut Context<Self>,
    ) {
        // The answer was about that vault: not about another one opened in
        // its place while the question was up.
        let Some(state) = self.state.clone().filter(|state| state.root == root) else {
            return;
        };
        let written = restricted::write(&state.root, agreed.is_none());
        if agreed.is_none() {
            state.set_restricted_mode(Switch::On);
            if let Err(why) = written {
                self.report(
                    format!(
                        "Restricted mode is on in this window until the vault is opened again; it could not be kept: {why}"
                    ),
                    cx,
                );
            }
        } else {
            let refused = match (written, restricted::read(&state.root)) {
                (Ok(()), switch) if switch.allows_plugins() => {
                    state.set_restricted_mode(switch);
                    None
                }
                (Ok(()), Switch::Unknown(why)) | (Err(why), _) => Some(why),
                (Ok(()), _) => Some("the answer is not there after it was written".into()),
            };
            if let Some(why) = refused {
                self.report(
                    format!("Restricted mode could not be turned off: {why}"),
                    cx,
                );
                return;
            }
        }
        self.restricted_mode_set(&state, agreed, cx);
    }

    /// Takes up what the switch says now: the plugins, and everything on
    /// screen that was theirs.
    fn restricted_mode_set(
        &mut self,
        state: &Arc<VaultState>,
        agreed: Option<&Enabled>,
        cx: &mut Context<Self>,
    ) {
        self.load_native_plugins(state, agreed, cx);
        self.rebuild_commands(state, None, cx);
        self.apply_app_config(state, cx);
        self.refresh_vault_views(cx);
        self.redraw_code_blocks(cx);
        self.settings
            .update(cx, |s, cx| s.restricted_mode_changed(cx));
        cx.notify();
    }

    /// Another Scoria with this vault open turned Restricted mode on: the
    /// plugins were stopped by that ([`SharedPlugins::lock`]), and here what
    /// they had put up goes and it is said. Asked as the window is used:
    /// when it comes to the front, is drawn, runs a command or was told
    /// that a file changed.
    pub(super) fn follow_restricted_mode(&mut self, cx: &mut Context<Self>) {
        if !self.native_plugins.stopped() {
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        self.restricted_mode_set(&state, None, cx);
        if !state.restricted_mode().allows_plugins() {
            self.report(
                "Restricted mode was turned on for this vault in another Scoria window, so its community plugins stopped.",
                cx,
            );
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use scoria_vault::restricted::{read_in, write_in, Leave};

    thread_local! {
        /// A configuration folder that lasts as long as the test's thread.
        static CONFIG: tempfile::TempDir = tempfile::tempdir().unwrap();
    }

    fn answer(vault: &Vault, restricted: bool) -> Switch {
        CONFIG.with(|config| {
            let config = Some(config.path());
            write_in(config, vault.root(), restricted).unwrap();
            read_in(config, vault.root())
        })
    }

    /// Leave to run the plugins of `vault`, by a real answer.
    fn leave(vault: &Vault) -> Leave {
        answer(vault, false).leave().unwrap().clone()
    }

    pub fn load_by_hand(vault: &Vault, enabled: &[String]) -> (Runtime, Vec<String>) {
        let read = Enabled::read(vault, enabled);
        Runtime::load_by_hand(&leave(vault), vault, &read, |_| false, None)
    }

    /// A vault that enables the test guest, as one received from somebody.
    fn received() -> (tempfile::TempDir, VaultState) {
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
        std::fs::write(
            dir.path().join(".obsidian/scoria-community-plugins.json"),
            r#"["test-guest"]"#,
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        (dir, state)
    }

    #[test]
    fn nothing_of_an_enabled_plugin_is_loaded_unless_the_switch_is_off() {
        let (_dir, state) = received();
        assert_eq!(state.enabled_here(), 1);
        let cache = tempfile::tempdir().unwrap();
        let cached = || std::fs::read_dir(cache.path()).unwrap().count();
        let agreed = state.read_enabled();
        for switch in [
            Switch::Unset,
            Switch::On,
            Switch::Unknown("unreadable".into()),
        ] {
            for agreed in [None, Some(&agreed)] {
                let kept = Some(cache.path().to_path_buf());
                let (mut runtime, errors) = load(&switch, &state, agreed, |_| false, kept);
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
        }
        let kept = Some(cache.path().to_path_buf());
        let switch = answer(&state.vault(), false);
        let (runtime, _) = load(&switch, &state, None, |_| false, kept);
        assert!(runtime.epoch_hand().is_some());
        assert_eq!(cached(), 1);
    }

    /// The answer changed by another Scoria stops the plugins here at the
    /// next use of any of them, a round of events begun before included.
    #[test]
    fn plugins_stop_when_another_scoria_turns_restricted_mode_on() {
        let (_dir, state) = received();
        let switch = answer(&state.vault(), false);
        let (runtime, _) = load(&switch, &state, None, |_| false, None);
        let plugins = SharedPlugins::default();
        plugins.replace(runtime);
        let loaded = plugins.generation();
        assert!(plugins.lock().commands().count() > 0 && !plugins.stopped());
        answer(&state.vault(), true);
        let context = scoria_plugin::RunContext {
            active: None,
            open: Vec::new(),
            access: None,
        };
        let told = vec![scoria_plugin::Event::Modify("Note.md".into())];
        assert!(plugins.deliver(loaded, told, &context).is_none());
        assert_eq!(plugins.lock().commands().count(), 0);
        assert_eq!(plugins.can_run("test-guest:append-line", None), None);
        assert!(plugins.stopped() && plugins.generation() != loaded);
        plugins.replace(Runtime::default());
        assert!(!plugins.stopped());
    }

    #[test]
    fn a_vault_whose_plugins_do_not_run_says_so_unless_that_was_chosen() {
        assert_eq!(notice(&Switch::Unset, 0), None);
        let (_dir, state) = received();
        assert_eq!(notice(&answer(&state.vault(), false), 2), None);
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
