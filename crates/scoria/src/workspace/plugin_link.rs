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
//!
//! A link that is refused is said so in the window, once and plainly
//! ([`Workspace::refuse_plugin_link`]): from a browser the window is raised,
//! and nobody reads what is printed for whoever sent the link. So is an
//! action that reaches another plugin than it did before the plugins were
//! last loaded ([`takeover_notice`]).

use super::*;
use crate::open_link::shown_start;
#[cfg(feature = "plugins")]
use crate::open_link::PluginLink;
use std::collections::VecDeque;
use std::time::Instant;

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

/// How many refused links are said in the window within
/// [`REFUSALS_WINDOW`]: the numbers "do not ask again" has, for the same
/// reason. A page can open links that are refused as fast as ones that are
/// not, and a notice for each would fill the window.
const REFUSALS_SAID: usize = 5;
const REFUSALS_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

/// The most characters of a refusal a notice has. Each is a sentence of the
/// host's with at most a name or two of somebody else's in it, each cut
/// where it was put in; this is the bound on the whole.
const REFUSAL_SHOWN: usize = 300;

/// When the last few refused links were said in the window.
#[derive(Default)]
pub(super) struct Refusals {
    said: VecDeque<Instant>,
    /// Set once the notice that the rest are not listed has gone up: when
    /// the last link of that flood was refused.
    flood: Option<Instant>,
}

/// What the window says of a refused link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Say {
    /// Its reason.
    Refusal,
    /// That more are being refused and are not said one by one: once.
    Flood,
    Nothing,
}

impl Refusals {
    /// What a link refused at `now` gets. The first few in the time are
    /// said; the next gets one notice for itself and all that follow; and
    /// each one after that starts the time again, so that links which keep
    /// coming are said nothing more of until they have stopped for the
    /// whole of it.
    fn say(&mut self, now: Instant) -> Say {
        if let Some(last) = self.flood {
            if now.duration_since(last) < REFUSALS_WINDOW {
                self.flood = Some(now);
                return Say::Nothing;
            }
            self.flood = None;
            self.said.clear();
        }
        while (self.said.front()).is_some_and(|&at| now.duration_since(at) >= REFUSALS_WINDOW) {
            self.said.pop_front();
        }
        if self.said.len() < REFUSALS_SAID {
            self.said.push_back(now);
            return Say::Refusal;
        }
        self.flood = Some(now);
        Say::Flood
    }
}

/// What the window says when the plugins are loaded and a link action
/// reaches another plugin than the last that had it while this vault was
/// open, at the load before or an earlier one. The names are the manifests'.
#[cfg(feature = "plugins")]
pub(super) fn takeover_notice(takeover: &scoria_plugin::LinkTakeover) -> String {
    let actions: Vec<String> = (takeover.actions.iter().take(4))
        .map(|action| format!("obsidian://{}", shown_start(action, 64)))
        .collect();
    let more = match takeover.actions.len() - actions.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let named =
        |name: &str, id: &str| format!("“{}” ({})", shown_start(name, 64), shown_start(id, 64));
    format!(
        "Community plugin: {}{more} links now run {}. The plugin they ran before was {}.",
        actions.join(", "),
        named(&takeover.now_name, &takeover.now),
        named(&takeover.was_name, &takeover.was),
    )
}

/// The person's leave for a plugin's links to run it unasked, and when the
/// last few did.
#[cfg(feature = "plugins")]
#[derive(Default)]
pub(super) struct Leave {
    runs: VecDeque<Instant>,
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
    /// A link to a plugin, or to nobody, that was not acted on: `refusal`
    /// is said in the window, and comes back as the caller is to have it.
    /// It is made of the host's words and of the link's, and the link's are
    /// anybody's: a control or direction character is written as its
    /// number and the whole is cut short, in the notice and for the caller
    /// alike. Not every refusal of a flood is said ([`Refusals`]).
    pub(super) fn refuse_plugin_link(&mut self, refusal: String, cx: &mut Context<Self>) -> String {
        let refusal = shown_start(&refusal, REFUSAL_SHOWN);
        match self.link_refusals.say(Instant::now()) {
            Say::Refusal => self.report(format!("Link refused: {refusal}"), cx),
            Say::Flood => self.report(
                format!(
                    "More links are being refused. They are not listed until none has come for {} seconds.",
                    REFUSALS_WINDOW.as_secs()
                ),
                cx,
            ),
            Say::Nothing => {}
        }
        refusal
    }

    /// A URI whose action is none of Scoria's own: asked about, if an
    /// enabled plugin lists the action and the link is one it may be given,
    /// and refused with the reason otherwise, which the caller hands to
    /// [`Workspace::refuse_plugin_link`]. `Ok` says the question is up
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
            // Nor does a link take the place of anything else the person
            // has open: Settings, a prompt, a list (`modal_rule`). Whatever
            // waited on that modal would never be answered, and what the
            // person was typing would go to a question they had not read.
            if !self.admits_unasked(Modal::LinkQuestion) {
                return Err(format!(
                    "{}: a dialog is open in Scoria, so this link was not run; close the dialog and open the link again",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Refused links are said in the window a few at a time: a page that
    /// opens them in a loop gets a handful of notices and one that says the
    /// rest are not listed, and no more until it has stopped.
    #[test]
    fn a_flood_of_refused_links_is_not_a_flood_of_notices() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let window = REFUSALS_WINDOW.as_millis() as u64;
        let mut refusals = Refusals::default();
        // 300 in a loop, then one a second for a minute: still a flood.
        let mut said: Vec<Say> = (0..300).map(|n| refusals.say(at(n))).collect();
        said.extend((1..=60).map(|n| refusals.say(at(300 + n * 1000))));
        assert_eq!(said[..REFUSALS_SAID], [Say::Refusal; REFUSALS_SAID]);
        assert_eq!(said[REFUSALS_SAID], Say::Flood);
        assert!(said[REFUSALS_SAID + 1..].iter().all(|s| *s == Say::Nothing));
        assert!(refusals.said.len() <= REFUSALS_SAID);
        // Stopped for less than the time, and it is still not said.
        let last = 300 + 60_000;
        assert_eq!(refusals.say(at(last + window - 1)), Say::Nothing);
        // Stopped for the whole of it: the next is said again.
        let quiet = last + window - 1 + window;
        assert_eq!(refusals.say(at(quiet)), Say::Refusal);
        // Links refused as a person meets them, one every few seconds, are
        // all said, for as long as they go on.
        let mut refusals = Refusals::default();
        let step = window / REFUSALS_SAID as u64 + 1;
        assert!((0..1000).all(|n| refusals.say(at(n * step)) == Say::Refusal));
        // A second flood after a quiet time is told of once more.
        let mut refusals = Refusals::default();
        let first: Vec<Say> = (0..10).map(|n| refusals.say(at(n))).collect();
        let second: Vec<Say> = (0..10).map(|n| refusals.say(at(2 * window + n))).collect();
        assert_eq!(first, second);
        assert_eq!(first.iter().filter(|s| **s == Say::Flood).count(), 1);
    }

    /// A refusal carries the link's own words, which are anybody's: the
    /// notice and the caller get them cut short and with nothing in them
    /// that shows as something else.
    #[test]
    fn a_refusal_is_made_plain_and_short() {
        let action = format!("a\u{202e}b\u{7}\n{}", "x".repeat(10_000));
        let refusal = shown_start(&crate::uri::unknown_action(&action), REFUSAL_SHOWN);
        assert!(
            refusal.starts_with("unknown obsidian:// action: a‹U+202E›b‹U+0007›‹U+000A›xxx"),
            "{refusal}"
        );
        assert!(refusal.ends_with('…'));
        assert!(refusal.chars().count() < 120, "{refusal}");
        assert!(!refusal.contains(|c: char| c.is_control() || c == '\u{202e}'));
        // Whatever a refusal is made of, the whole is bounded.
        let long = shown_start(&"\u{202e}".repeat(10_000), REFUSAL_SHOWN);
        assert!(long.chars().count() <= REFUSAL_SHOWN + 1, "{long}");
    }

    /// An action that changes hands at a load is said once, with both
    /// plugins named and neither name able to say anything else.
    #[cfg(feature = "plugins")]
    #[test]
    fn a_takeover_names_both_plugins() {
        let takeover = scoria_plugin::LinkTakeover {
            actions: vec!["clip".into(), "save".into()],
            was: "first".into(),
            was_name: "First".into(),
            now: "second".into(),
            now_name: "Second\u{202e}\nLink refused: nothing".into(),
        };
        assert_eq!(
            takeover_notice(&takeover),
            "Community plugin: obsidian://clip, obsidian://save links now run \
             “Second‹U+202E›‹U+000A›Link refused: nothing” (second). \
             The plugin they ran before was “First” (first)."
        );
        let many = scoria_plugin::LinkTakeover {
            actions: (0..16).map(|n| format!("a{n}")).collect(),
            ..takeover
        };
        assert!(takeover_notice(&many)
            .starts_with("Community plugin: obsidian://a0, obsidian://a1, obsidian://a2, obsidian://a3 and 12 more links now run "));
    }

    /// "Do not ask again" lets links run a plugin as fast as a person opens
    /// them and no faster: a loop of them is asked about again.
    #[cfg(feature = "plugins")]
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
