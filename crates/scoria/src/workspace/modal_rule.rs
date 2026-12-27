//! What holds for every modal, whichever it is: who may raise one over
//! another, and that the keyboard is the modal's for as long as it is up.
//!
//! **Raising.** A modal goes up because the person asked for it (a command,
//! a key, a click, the next step of the modal that is up) or because
//! something arrived unasked: a link from outside the app, or what a
//! community plugin's call came to. What arrives unasked never takes the
//! place of a modal the person is in: it is refused, and says so
//! ([`admit`]). What the person asked for closes the modal that is up as
//! its own Escape closes it ([`Workspace::dismiss_modal`]) and then goes
//! up. Every place that sets `Workspace::modal` asks
//! [`Workspace::make_way`] or [`Workspace::admits_unasked`] first.
//!
//! **The keyboard.** gpui aims a mouse event at the frame drawn before it,
//! so a click made as a modal is raised lands on what the modal is about
//! to cover: the note took it, and the keyboard with it, and the modal
//! stood there with Escape and every other key going to the note. Two
//! things now hold in the window a modal is drawn in. A press aimed at a
//! frame that has not got the modal in it is dropped
//! ([`Workspace::drops_stale_press`]). And whenever the window is drawn
//! with the keyboard outside the modal, it is put back
//! ([`Workspace::hold_modal_keyboard`]): gpui draws a changed window before
//! it hands on a key, so no key reaches the note in between.

use super::*;

/// Who raises a modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arrival {
    /// The person: a command, a key, a click, a modal's own next step.
    Asked,
    /// A link from outside the app, or a community plugin's call.
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    Unasked,
}

/// What becomes of a modal that is to go up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admit {
    /// Nothing is up: it goes up.
    Open,
    /// The same modal is up: its next step, or the same thing asked for
    /// again. It is filled anew where it stands.
    InPlace,
    /// Another modal is up and the person asked for this one: that one is
    /// closed as its Escape closes it, and this one goes up.
    CloseFirst,
    /// A modal is up and nobody asked for this one: it does not go up.
    Refuse,
}

/// The one rule for a modal `next` raised while `up` is.
pub(super) fn admit(up: Modal, next: Modal, arrival: Arrival) -> Admit {
    match (up, arrival) {
        (Modal::None, _) => Admit::Open,
        (_, Arrival::Unasked) => Admit::Refuse,
        (up, Arrival::Asked) if up == next => Admit::InPlace,
        (_, Arrival::Asked) => Admit::CloseFirst,
    }
}

/// What a draw does about the keyboard while a modal is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keyboard {
    /// It is in the modal, or in a menu opened over it.
    Leave,
    /// It is on something drawn behind the modal, or on nothing: back to
    /// the modal now, before the key that caused this draw is handed on.
    Restore,
    /// It is on something the last frame did not draw, which a field the
    /// modal is about to draw for the first time is: looked at again once
    /// this frame is drawn.
    LookAgain,
}

/// Where the keyboard is, as the frame drawn last has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyboardPlace {
    /// On something inside the modal, a field or a list of its own.
    pub in_modal: bool,
    /// On a menu of the workspace's.
    pub in_menu: bool,
    /// On something that frame drew at all.
    pub drawn: bool,
}

pub(super) fn keyboard_rule(place: Option<KeyboardPlace>, drawn_again: bool) -> Keyboard {
    match place {
        None => Keyboard::Restore,
        Some(place) if place.in_modal || place.in_menu => Keyboard::Leave,
        Some(place) if place.drawn || drawn_again => Keyboard::Restore,
        Some(_) => Keyboard::LookAgain,
    }
}

impl Workspace {
    /// The modal `next` is about to go up because the person asked: makes
    /// way for it. Called first thing by whatever raises a modal, before
    /// it sets any of the modal's state.
    pub(super) fn make_way(&mut self, next: Modal, window: &mut Window, cx: &mut Context<Self>) {
        match admit(self.modal, next, Arrival::Asked) {
            Admit::Open | Admit::Refuse => {}
            Admit::InPlace => self.leave_in_place(),
            Admit::CloseFirst => self.dismiss_modal(window, cx),
        }
    }

    /// Whether something that arrived unasked may raise a modal now.
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    pub(super) fn admits_unasked(&self, next: Modal) -> bool {
        admit(self.modal, next, Arrival::Unasked) == Admit::Open
    }

    /// The modal that is up is filled anew: what waited on the old filling
    /// is told it has no answer coming.
    fn leave_in_place(&mut self) {
        match self.modal {
            Modal::Chooser if self.chooser_purpose == ChooserPurpose::PluginSuggest => {
                self.close_plugin_suggest()
            }
            Modal::LinkQuestion => self.forget_plugin_link(),
            _ => {}
        }
    }

    /// Closes the modal that is up as its own Escape closes it: what it
    /// was asking is answered "no", and whoever waited on it is told.
    pub(super) fn dismiss_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.modal {
            Modal::None => return,
            Modal::Prompt => self.prompt_cancelled(window, cx),
            Modal::Composer => self.close_composer(window, cx),
            Modal::Downloads => self.close_downloads(window, cx),
            Modal::MigrateFrontmatter => self.close_migrate(window, cx),
            Modal::FileRecovery => self.close_recovery(window, cx),
            Modal::LinkQuestion => self.forget_plugin_link(),
            // Its Escape goes back to an inline title it was opened from;
            // the modal that follows has the keyboard instead.
            Modal::Switcher => self.title_return = None,
            _ => {}
        }
        self.close_modal(window, cx);
    }

    /// Where the keyboard goes in the modal that is up: what its own
    /// opening gave it to.
    fn modal_keyboard(&self, cx: &App) -> Option<FocusHandle> {
        Some(match self.modal {
            Modal::None => return None,
            Modal::Switcher => self.switcher.focus_handle(cx),
            Modal::Palette => self.palette.focus_handle(cx),
            Modal::Prompt => self.prompt.focus_handle(cx),
            Modal::Chooser => self.chooser.focus_handle(cx),
            Modal::CopyResults => self.copy_results.focus_handle(cx),
            Modal::Layouts => self.layouts_modal.as_ref()?.focus_handle(cx),
            Modal::Composer => self.composer.as_ref()?.view.focus_handle(cx),
            Modal::Downloads => self.downloads.as_ref()?.view.focus_handle(cx),
            Modal::DebugInfo => self.debug_info.focus_handle(cx),
            Modal::LinkQuestion => self.link_question.focus_handle(cx),
            Modal::GitQuestion => self.git_question.focus_handle(cx),
            Modal::MigrateFrontmatter => self.migrate.as_ref()?.view.focus_handle(cx),
            Modal::FileRecovery => self.recovery.as_ref()?.view.focus_handle(cx),
            Modal::PdfExport => self.pdf_export.focus_handle(cx),
            Modal::ImageExport => self.image_export.focus_handle(cx),
            Modal::Settings => self.settings.focus_handle(cx),
        })
    }

    /// Called from the render of window `here`: while a modal is up in it
    /// the keyboard is the modal's. A field inside the modal, a menu over
    /// it and another window's keyboard are left alone.
    pub(super) fn hold_modal_keyboard(
        &mut self,
        here: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal == Modal::None {
            self.modal_drawn = Modal::None;
            return;
        }
        if self.overlay_home() != here {
            return;
        }
        // From this frame on a press is aimed at the modal.
        self.modal_drawn = self.modal;
        match keyboard_rule(self.keyboard_place(window, cx), false) {
            Keyboard::Leave => {}
            Keyboard::Restore => self.restore_modal_keyboard(window, cx),
            Keyboard::LookAgain => cx.defer_in(window, move |this, window, cx| {
                if this.modal == Modal::None || this.overlay_home() != here {
                    return;
                }
                if keyboard_rule(this.keyboard_place(window, cx), true) == Keyboard::Restore {
                    this.restore_modal_keyboard(window, cx);
                }
            }),
        }
    }

    fn keyboard_place(&self, window: &Window, cx: &App) -> Option<KeyboardPlace> {
        window.focused(cx)?;
        Some(KeyboardPlace {
            // The box the modal is drawn in tracks `modal_focus` to tell
            // what is inside it; a click on nothing in the modal leaves
            // the keyboard on the box itself, which has no keys.
            in_modal: self.modal_focus.contains_focused(window, cx)
                && !self.modal_focus.is_focused(window),
            in_menu: self.menu_focus.handle.contains_focused(window, cx),
            drawn: self.focus_handle.contains_focused(window, cx),
        })
    }

    fn restore_modal_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(keyboard) = self.modal_keyboard(cx) {
            window.focus(&keyboard, cx);
        }
    }

    /// Whether a mouse press in window `here` is aimed at a frame drawn
    /// before the modal that is up: at the note the modal now covers, or
    /// at the modal this one took the place of.
    pub(super) fn drops_stale_press(&mut self, here: Option<u64>) -> bool {
        self.modal != Modal::None && self.modal_drawn != self.modal && self.overlay_home() == here
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Modal; 16] = [
        Modal::Switcher,
        Modal::Palette,
        Modal::Prompt,
        Modal::Chooser,
        Modal::CopyResults,
        Modal::Layouts,
        Modal::Composer,
        Modal::Downloads,
        Modal::DebugInfo,
        Modal::LinkQuestion,
        Modal::GitQuestion,
        Modal::MigrateFrontmatter,
        Modal::FileRecovery,
        Modal::PdfExport,
        Modal::ImageExport,
        Modal::Settings,
    ];

    /// A link or a plugin's call never takes the place of a modal the
    /// person is in, whichever modal that is and whichever it would raise;
    /// with nothing up it goes up like any other.
    #[test]
    fn what_arrives_unasked_never_replaces_a_modal() {
        for up in ALL {
            for next in ALL {
                assert_eq!(admit(up, next, Arrival::Unasked), Admit::Refuse);
            }
        }
        for next in ALL {
            assert_eq!(admit(Modal::None, next, Arrival::Unasked), Admit::Open);
            assert_eq!(admit(Modal::None, next, Arrival::Asked), Admit::Open);
        }
    }

    /// What the person asks for closes the modal that is up first, as its
    /// Escape closes it; the modal's own next step is filled in where it
    /// stands.
    #[test]
    fn what_the_person_asks_for_closes_the_modal_that_is_up() {
        for up in ALL {
            for next in ALL {
                let expected = match up == next {
                    true => Admit::InPlace,
                    false => Admit::CloseFirst,
                };
                assert_eq!(admit(up, next, Arrival::Asked), expected, "{up:?} {next:?}");
            }
        }
    }

    /// While a modal is up the keyboard is brought back from whatever is
    /// drawn behind it, and left to a field of its own, a menu over it and
    /// a field it has not drawn yet.
    #[test]
    fn the_keyboard_is_the_modals() {
        let place = |in_modal, in_menu, drawn| {
            Some(KeyboardPlace {
                in_modal,
                in_menu,
                drawn,
            })
        };
        // The note took a click that was on its way: back at once.
        assert_eq!(
            keyboard_rule(place(false, false, true), false),
            Keyboard::Restore
        );
        // Nothing has the keyboard.
        assert_eq!(keyboard_rule(None, false), Keyboard::Restore);
        // A field in the modal, and a menu opened over it.
        assert_eq!(
            keyboard_rule(place(true, false, true), false),
            Keyboard::Leave
        );
        assert_eq!(
            keyboard_rule(place(false, true, true), false),
            Keyboard::Leave
        );
        // The field a modal gave the keyboard to before its first frame:
        // not judged until that frame is drawn, and then it is inside.
        assert_eq!(
            keyboard_rule(place(false, false, false), false),
            Keyboard::LookAgain
        );
        assert_eq!(
            keyboard_rule(place(true, false, true), true),
            Keyboard::Leave
        );
        // Something that frame did not draw either has no keys at all.
        assert_eq!(
            keyboard_rule(place(false, false, false), true),
            Keyboard::Restore
        );
    }
}
