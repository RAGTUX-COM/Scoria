//! The one way an address from the vault reaches the system's opener:
//! links in notes, canvases, cells and popovers ([`Workspace::follow_link`]),
//! bookmarks of an address, in their pane and in the quick switcher. The
//! rules and the question are [`crate::open_link`]'s.

use super::*;
use crate::open_link::{judge, refusal, LinkQuestionEvent, Verdict};
use scoria_vault::registry::VaultRegistry;

/// Whether "Always open … links" was ever ticked for `scheme`.
fn always_opened(scheme: &str) -> bool {
    VaultRegistry::open()
        .ok()
        .flatten()
        .is_some_and(|r| r.opens_scheme(scheme))
}

fn remember(scheme: &str) -> std::io::Result<()> {
    if let Some(mut registry) = VaultRegistry::open()? {
        registry.open_scheme_always(scheme);
        registry.save()?;
    }
    Ok(())
}

impl Workspace {
    /// Opens an address the vault's content holds: at once, after the
    /// question, or not at all, which a notice then says.
    pub(super) fn open_address(&mut self, address: &str, cx: &mut Context<Self>) {
        let judged = judge(address, always_opened);
        match judged.verdict {
            Verdict::Open => hand_over(&judged.url, cx),
            Verdict::Refuse => self.report(refusal(&judged.url), cx),
            // Another modal is up: it is closed first, as its Escape
            // closes it, in the window this click has not got.
            Verdict::Ask { .. }
                if modal_rule::admit(
                    self.modal,
                    Modal::LinkQuestion,
                    modal_rule::Arrival::Asked,
                ) == modal_rule::Admit::CloseFirst =>
            {
                let window = self.active_window_handle();
                let this = cx.entity();
                let address = address.to_string();
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, cx| {
                            this.update(cx, |ws, cx| {
                                ws.dismiss_modal(window, cx);
                                ws.open_address(&address, cx);
                            })
                        })
                        .ok();
                });
            }
            Verdict::Ask { .. } => {
                self.forget_plugin_link();
                self.close_editor_suggest(cx);
                self.link_question.update(cx, |q, cx| q.open(judged, cx));
                self.modal = Modal::LinkQuestion;
                // A click reaches here without its window, and that window
                // may be in the middle of its own update.
                let window = self.active_window_handle();
                let focus = self.link_question.focus_handle(cx);
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, cx| window.focus(&focus, cx))
                        .ok();
                });
                cx.notify();
            }
        }
    }

    pub(super) fn on_link_question(
        &mut self,
        event: &LinkQuestionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_modal(window, cx);
        match event {
            LinkQuestionEvent::Open { url, always } => {
                if let Some(Err(err)) = always.as_deref().map(remember) {
                    self.report(format!("Could not remember the choice: {err}"), cx);
                }
                hand_over(url, cx);
            }
            LinkQuestionEvent::Run { always } => self.answer_plugin_link(*always, window, cx),
            LinkQuestionEvent::Cancel => self.forget_plugin_link(),
        }
    }
}

#[allow(clippy::disallowed_methods)] // judged, and asked about where it has to be
fn hand_over(url: &str, cx: &App) {
    cx.open_url(url);
}
