//! Restricted mode: no community plugin of a vault runs until the person at
//! this machine has turned them on for that vault
//! ([[Plugin SDK#Security model]]). The answer is Scoria's own and outside
//! the vault ([`scoria_vault::restricted`]); this is what the app does with
//! it.
//!
//! Every plugin that runs came out of [`load`], which is the only place in
//! the app that makes a runtime with plugins in it. It needs the leave
//! ([`scoria_vault::restricted::Leave`]) that only an answer on record
//! gives, which is looked at again as the plugins are used
//! ([`SharedPlugins::lock`], [`Watch`]), so that the answer changed by another Scoria
//! holds here too. Everything else a plugin does (its commands and their
//! hotkeys, its settings tab, its code blocks, menu rows, events and links)
//! is asked of that runtime, in every window, so with the switch on there
//! is nothing to ask.

use super::*;
use scoria_plugin::{Enabled, Runtime};
use scoria_vault::restricted::{self, Leave, Switch};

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

/// What is said when an answer that could not be read turns out not to let
/// the plugins run. Nothing if they start.
fn found_notice(switch: &Switch) -> Option<&'static str> {
    match switch {
        Switch::Off(_) | Switch::Unknown(_) => None,
        Switch::On => Some("Restricted mode is on for this vault, so its community plugins stay off. They can be turned on in Settings > Community plugins."),
        Switch::Unset => Some("There is no answer on this machine any more that lets this vault's community plugins run, so they stay off. They can be turned on in Settings > Community plugins."),
    }
}

/// How old a look at the record may be. One keystroke asks several times
/// whether plugins may run, and the command palette asks for each command.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// The leave of the plugins that are loaded, and the last look at it.
#[derive(Default)]
pub(super) struct Watch {
    leave: Option<Leave>,
    looked: Option<Instant>,
    /// It was gone at a look. What was stopped stays so until plugins are
    /// loaded again, whatever the record says next.
    stopped: bool,
}

impl Watch {
    pub(super) fn over(leave: Option<&Leave>) -> Watch {
        Watch {
            leave: leave.cloned(),
            ..Watch::default()
        }
    }

    /// Whether the leave is gone, by a look no older than [`LOOK_EVERY`].
    pub(super) fn stopped(&mut self, now: Instant) -> bool {
        let Some(leave) = self.leave.as_ref().filter(|_| !self.stopped) else {
            return self.stopped;
        };
        if !(self.looked).is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY) {
            self.stopped = !leave.stands();
            self.looked = Some(now);
        }
        self.stopped
    }
}

/// What is said when plugins that ran were stopped by the record, which now
/// says `switch`. Nothing if they run again.
fn stopped_notice(switch: &Switch) -> Option<String> {
    Some(match switch {
        Switch::Off(_) => return None,
        Switch::On => "Restricted mode was turned on for this vault in another Scoria window, so its community plugins stopped.".into(),
        Switch::Unset => "The answer that let this vault's community plugins run is no longer on this machine, so they stopped. They can be turned on again in Settings > Community plugins.".into(),
        Switch::Unknown(why) => format!(
            "The community plugins of this vault stopped, because it cannot be read whether they may run: {}. It is looked at again when you come back to this window: they start then if it can be read and still lets them.",
            crate::open_link::shown_start(why, 600)
        ),
    })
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
    if let Switch::Unknown(why) = switch {
        return Some(format!(
            "Restricted mode is on, so the {plugins} not run: whether they may cannot be read. {}.",
            crate::open_link::shown_start(why, 600)
        ));
    }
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
        let found = scoria_plugin::installed(&self.vault(), &self.native_plugins());
        let found = Arc::new(found);
        *self.installed.write().unwrap_or_else(|e| e.into_inner()) = found;
    }

    /// How many plugins that are in the vault its list enables.
    pub fn enabled_here(&self) -> usize {
        let (installed, enabled) = (self.installed(), self.native_plugins());
        let enabled: HashSet<&String> = enabled.iter().collect();
        (installed.keys()).filter(|id| enabled.contains(id)).count()
    }

    /// Looks again, by `read`, at an answer that could not be read, and
    /// says whether it can be now.
    fn look_again(&self, read: impl Fn(&Path) -> Switch) -> bool {
        if !matches!(self.restricted_mode(), Switch::Unknown(_)) {
            return false;
        }
        let now = read(&self.root);
        let known = !matches!(now, Switch::Unknown(_));
        self.set_restricted_mode(now);
        known
    }

    /// The switch as plugins are about to load: one that was off is read
    /// again, since another Scoria may have turned it on, and so that the
    /// leave to run them is a fresh one. One that was on
    /// stays on until it is turned off in this window or the vault is
    /// opened again, or could not be read and can ([`Self::look_again`]).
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

    /// The record no longer lets the plugins run, by another Scoria with
    /// this vault open or by something happening to it: they were stopped
    /// by that ([`SharedPlugins::lock`]), and here what they had put up
    /// goes and it is said why. Asked as the window is used: when it comes
    /// to the front, is drawn, runs a command or was told that a file
    /// changed.
    pub(super) fn follow_restricted_mode(&mut self, cx: &mut Context<Self>) {
        if !self.native_plugins.stopped() {
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        self.restricted_mode_set(&state, None, cx);
        if let Some(text) = stopped_notice(&state.restricted_mode()) {
            self.report(text, cx);
        }
    }

    /// An answer that could not be read is looked at again when the window
    /// comes to the front. One that can be now holds: the plugins start if
    /// it is still that they may.
    pub(super) fn look_at_restricted_mode_again(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        if state.look_again(restricted::read) {
            self.restricted_mode_set(&state, None, cx);
            if state.enabled_here() > 0 {
                if let Some(text) = found_notice(&state.restricted_mode()) {
                    self.report(text, cx);
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use scoria_vault::restricted::{read_in, write_in};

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
        std::thread::sleep(LOOK_EVERY);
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

    /// Drawing the window asks whether the plugins were stopped, while a
    /// handler on another thread has the runtime.
    #[test]
    fn whether_plugins_were_stopped_does_not_wait_for_one() {
        let (_dir, state) = received();
        let switch = answer(&state.vault(), false);
        let plugins = SharedPlugins::default();
        plugins.replace(load(&switch, &state, None, |_| false, None).0);
        let handler = plugins.0.runtime.lock().unwrap();
        let (asked, answered) = (plugins.clone(), std::sync::mpsc::channel());
        std::thread::spawn(move || answered.0.send(asked.stopped()));
        let said = answered.1.recv_timeout(Duration::from_secs(20));
        assert_eq!(said, Ok(false));
        drop(handler);
    }

    #[test]
    fn a_look_at_the_record_is_good_for_a_moment_and_no_longer() {
        let (_dir, state) = received();
        let mut watch = Watch::over(Some(&leave(&state.vault())));
        let start = Instant::now();
        assert!(!watch.stopped(start));
        answer(&state.vault(), true);
        assert!(!watch.stopped(start + LOOK_EVERY / 2));
        assert!(watch.stopped(start + LOOK_EVERY));
        // Stopped is stopped, though the record changes back.
        answer(&state.vault(), false);
        assert!(watch.stopped(start + LOOK_EVERY * 9));
        assert!(!Watch::default().stopped(start));
    }

    /// The record out of reach for a moment stops the plugins, says why, and
    /// is looked at again.
    #[test]
    fn an_answer_out_of_reach_for_a_moment_is_not_lost() {
        let (_dir, state) = received();
        let off = answer(&state.vault(), false);
        state.set_restricted_mode(Switch::Unknown("record.json: denied".into()));
        let said = stopped_notice(&state.restricted_mode()).unwrap();
        assert!(said.contains("record.json: denied") && !said.contains("another"));
        assert!(!state.look_again(|_| Switch::Unknown("still".into())));
        assert!(!state.restricted_mode().allows_plugins());
        assert!(state.look_again(|_| off.clone()));
        assert!(state.restricted_mode().allows_plugins());
        // Only what could not be read is looked at again.
        state.set_restricted_mode(Switch::On);
        assert!(!state.look_again(|_| off.clone()));
        assert_eq!(state.restricted_mode(), Switch::On);
        assert_eq!(found_notice(&off), None);
        assert!(found_notice(&Switch::On).unwrap().contains("is on"));
        assert!(found_notice(&Switch::Unset).unwrap().contains("no answer"));
        assert_eq!(stopped_notice(&off), None);
        assert!(stopped_notice(&Switch::On)
            .unwrap()
            .contains("another Scoria"));
        assert!(!stopped_notice(&Switch::Unset).unwrap().contains("another"));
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
        assert!(notice(&unknown, 2).unwrap().contains("a reason"));
    }
}
