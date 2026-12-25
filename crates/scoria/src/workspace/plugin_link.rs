//! A link from outside the app whose action is a community plugin's:
//! Obsidian's `registerObsidianProtocolHandler`. The URI reaches
//! [`Workspace::handle_uri`] from the command line, from a second `scoria`
//! or over the control socket, and whoever wrote it — a web page, another
//! program — chose its every byte. So the plugin is not run on the link's
//! word: the person is asked first, each time, in the question an address
//! leaving the app is asked in ([`crate::open_link`]), and may say not to be
//! asked again about that plugin for as long as the vault stays open and
//! its plugins loaded. That leave is for links opened as a person opens
//! them: a page that opens them in a loop loses it at once ([`Leave`]) and
//! is asked about again. Obsidian asks nothing.

use super::*;
#[cfg(feature = "plugins")]
use crate::open_link::PluginLink;

/// A link waiting for the person's answer, and the runtime it was checked
/// against: the plugins loaded again meanwhile are not the ones asked about.
#[cfg(feature = "plugins")]
pub(super) struct PendingLink {
    link: PluginLink,
    generation: u64,
}

/// How many links a plugin may run unasked within [`UNASKED_WINDOW`], once
/// the person has said not to ask again. A link is anybody's to open, and
/// to open again: without a limit a page that opens them in a loop runs the
/// plugin, with whatever it may change, as often as it likes and fills the
/// window with its notices.
#[cfg(feature = "plugins")]
const UNASKED_LINKS: usize = 5;
#[cfg(feature = "plugins")]
const UNASKED_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

/// The person's leave for a plugin's links to run it unasked, and when the
/// last few did.
#[cfg(feature = "plugins")]
#[derive(Default)]
pub(super) struct Leave {
    runs: std::collections::VecDeque<std::time::Instant>,
}

#[cfg(feature = "plugins")]
impl Leave {
    /// Whether a link arriving at `now` runs unasked, and counts it if so.
    /// `false` is one link too many in the time: the leave is spent.
    fn covers(&mut self, now: std::time::Instant) -> bool {
        while (self.runs.front()).is_some_and(|&run| now.duration_since(run) >= UNASKED_WINDOW) {
            self.runs.pop_front();
        }
        if self.runs.len() >= UNASKED_LINKS {
            return false;
        }
        self.runs.push_back(now);
        true
    }
}

impl Workspace {
    /// A URI whose action is none of Scoria's own: asked about, if an
    /// enabled plugin lists the action and the link is one it may be given,
    /// and refused with the reason otherwise. `Ok` says the question is up
    /// (or, for a plugin the person said not to ask about again, that the
    /// plugin was called), not what the plugin made of the link.
    #[cfg_attr(not(feature = "plugins"), allow(unused_variables))]
    pub(super) fn handle_plugin_uri(
        &mut self,
        action: String,
        params: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        #[cfg(not(feature = "plugins"))]
        return Err(crate::uri::unknown_action(&action));
        #[cfg(feature = "plugins")]
        {
            let handler = {
                let runtime = self.native_plugins.lock();
                let Some(handler) = runtime.link_handler(&action) else {
                    return Err(crate::uri::unknown_action(&action));
                };
                runtime
                    .check_link(&action, &params)
                    .map_err(|error| format!("{}: {error}", handler.plugin))?;
                handler
            };
            if let Some(leave) = self.plugin_links_allowed.get_mut(&handler.plugin) {
                if leave.covers(std::time::Instant::now()) {
                    self.run_plugin_link(&handler.plugin, &action, params, window, cx);
                    return Ok(());
                }
                // Faster than anybody clicks: the person is asked again,
                // about this link and each one after it.
                self.plugin_links_allowed.remove(&handler.plugin);
                self.report(
                    format!(
                        "Community plugin: {}: more than {UNASKED_LINKS} links in {} seconds, so links ask before they run it again",
                        handler.plugin,
                        UNASKED_WINDOW.as_secs()
                    ),
                    cx,
                );
            }
            // One question at a time, and none kept waiting behind it: a
            // page that opens links in a loop gets one answered and the
            // rest refused, not a queue of questions to click through.
            if self.modal == Modal::LinkQuestion && self.plugin_link.is_some() {
                return Err(format!(
                    "{}: another link is waiting for an answer, so this one was not run",
                    handler.plugin
                ));
            }
            let link = PluginLink {
                plugin: handler.plugin,
                name: handler.name,
                action,
                params,
                grants: handler.grants,
            };
            self.close_editor_suggest(cx);
            self.link_question
                .update(cx, |q, cx| q.open_plugin(link.clone(), cx));
            self.plugin_link = Some(PendingLink {
                link,
                generation: self.native_plugins.generation(),
            });
            self.modal = Modal::LinkQuestion;
            let focus = self.link_question.focus_handle(cx);
            window.focus(&focus, cx);
            cx.notify();
            Ok(())
        }
    }

    /// The question about a link that runs a plugin was answered "Run
    /// plugin": the plugin's handler is called with the link, as a command
    /// of the plugin is run. `always` is the question's box.
    #[cfg_attr(not(feature = "plugins"), allow(unused_variables))]
    pub(super) fn answer_plugin_link(
        &mut self,
        always: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(feature = "plugins")]
        {
            let Some(PendingLink { link, generation }) = self.plugin_link.take() else {
                return;
            };
            if generation != self.native_plugins.generation() {
                self.report(
                    format!(
                        "Community plugin: {}: the plugins were loaded again while the link waited, so it was not run",
                        link.plugin
                    ),
                    cx,
                );
                return;
            }
            if always {
                self.plugin_links_allowed
                    .insert(link.plugin.clone(), Leave::default());
            }
            self.run_plugin_link(&link.plugin, &link.action, link.params, window, cx);
        }
    }

    /// The question was closed with no answer, or with Cancel: the link is
    /// dropped.
    pub(super) fn forget_plugin_link(&mut self) {
        #[cfg(feature = "plugins")]
        {
            self.plugin_link = None;
        }
    }

    #[cfg(feature = "plugins")]
    fn run_plugin_link(
        &mut self,
        plugin: &str,
        action: &str,
        params: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let context = self.plugin_context(cx);
        let result = (self.native_plugins.lock()).handle_link(action, params, context);
        // No answer is an error of the handler's own after the last that is
        // shown.
        if let Some(result) = result {
            let result = result.map_err(|error| format!("{plugin}: {error}"));
            self.finish_plugin_call(plugin, result, window, cx);
        }
    }
}

#[cfg(all(test, feature = "plugins"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// "Do not ask again" lets links run a plugin as fast as a person opens
    /// them and no faster: a loop of them is asked about again.
    #[test]
    fn leave_to_run_unasked_does_not_cover_a_flood() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut leave = Leave::default();
        // A page opening links in a loop: the first few run, and no more.
        let ran = (0..300).filter(|n| leave.covers(at(*n))).count();
        assert_eq!(ran, UNASKED_LINKS);
        assert!(!leave.covers(at(9_999)));
        // Links a person opens, one every few seconds, all run, for as long
        // as they go on.
        let mut leave = Leave::default();
        let step = UNASKED_WINDOW.as_millis() as u64 / UNASKED_LINKS as u64;
        assert!((0..1000).all(|n| leave.covers(at(n * step))));
        assert!(leave.runs.len() <= UNASKED_LINKS);
        // A few at once, a pause as long as the time, and a few more.
        let mut leave = Leave::default();
        assert!((0..UNASKED_LINKS as u64).all(|n| leave.covers(at(n))));
        assert!(!leave.covers(at(10)));
        let later = UNASKED_WINDOW.as_millis() as u64 + 10;
        assert!(leave.covers(at(later)));
    }
}
