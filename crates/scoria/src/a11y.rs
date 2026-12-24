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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_button_is_toggled_true_and_a_released_one_false() {
        assert_eq!(toggled(true), Toggled::True);
        assert_eq!(toggled(false), Toggled::False);
    }
}
