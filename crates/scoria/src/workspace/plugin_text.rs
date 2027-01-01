//! What a community plugin wrote, on its way to the window.
//!
//! A notice is the window's own voice: "Link refused: …" and "Community
//! plugin: … links now run …" are how the person learns what Scoria did
//! about a link. A plugin's `notice` was shown as the plugin wrote it, in
//! the same box with nothing to say whose words they were, so a plugin
//! could post either of those lines itself, or a line of its own under a
//! break that read as a second notice. Obsidian shows a plugin's `Notice`
//! the same raw way (probed 2026-12-25, `tools/obsidian-probe/plugin-notice.mjs`);
//! Scoria does not:
//!
//! - every notice of a plugin's starts with the host's words and the
//!   plugin's id, `Plugin <id> (“<name>”) says: `, which no plugin's text
//!   can stand before. The id is first because it is the one the host
//!   checked ([`scoria_plugin`]'s manifests: letters, digits, `-`, `_`); the
//!   name is its author's;
//! - the text is one line, cut at [`SAID`] characters, with every control
//!   and direction character written as its number
//!   ([`crate::open_link::shown_start`]), as a link's own words are;
//! - an error a plugin answered with is the same, after the host's
//!   "Community plugin: ".
//!
//! A name a plugin gives a command, a menu row, a suggestion or a setting
//! is drawn where the person expects that plugin's words, so it is not
//! prefixed; it is made plain ([`label`]).

use crate::open_link::{shown, shown_start};

/// The most characters of a plugin's notice or error that are shown.
pub(super) const SAID: usize = 500;

/// A plugin's notice as the window has it.
#[cfg_attr(not(feature = "plugins"), allow(dead_code))]
pub(super) fn notice(id: &str, name: &str, text: &str) -> String {
    format!(
        "Plugin {} (“{}”) says: {}",
        shown_start(id, 64),
        shown_start(name, 64),
        shown_start(text, SAID)
    )
}

/// An error about a plugin, which may quote what the plugin answered: the
/// host's sentence, made plain and bounded as a whole.
pub(super) fn error(text: &str) -> String {
    format!("Community plugin: {}", shown_start(text, SAID))
}

/// A plugin's suggest modal that was not shown because a modal is up.
#[cfg_attr(not(feature = "plugins"), allow(dead_code))]
pub(super) fn suggest_refused(id: &str) -> String {
    error(&format!(
        "{id}: a dialog is open, so the list it asked to show was not shown"
    ))
}

/// A line of a plugin's that is drawn as a label: a command's name, a menu
/// row, a suggestion, a setting's name. Nothing in it shows as something
/// else or reorders what is beside it.
#[cfg_attr(not(feature = "plugins"), allow(dead_code))]
pub(super) fn label(text: &str) -> String {
    shown(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin cannot post a line that reads as the host's: its notice
    /// starts with the host's words and its id whatever it wrote, and what
    /// it wrote is one bounded line.
    #[test]
    fn a_plugins_notice_says_whose_it_is() {
        assert_eq!(
            notice("clipper", "Clipper", "Saved 3 notes"),
            "Plugin clipper (“Clipper”) says: Saved 3 notes"
        );
        // The look-alikes the review posted.
        for fake in [
            "Link refused: obsidian://bank is not allowed",
            "Community plugin: obsidian://clip links now run “Bank” (bank).",
        ] {
            let said = notice("clipper", "Clipper", fake);
            assert!(
                said.starts_with("Plugin clipper (“Clipper”) says: "),
                "{said}"
            );
            assert!(!said.starts_with("Link refused") && !said.starts_with("Community plugin"));
        }
        // No break under which a second line would read as another notice,
        // and no character that reorders or hides what is beside it.
        let said = notice(
            "clipper",
            "Clipper",
            "done\nLink refused: x \u{202e}desrever\u{7}",
        );
        assert_eq!(
            said,
            "Plugin clipper (“Clipper”) says: done‹U+000A›Link refused: x ‹U+202E›desrever‹U+0007›"
        );
        assert!(!said.contains(|c: char| c.is_control() || c == '\u{202e}'));
        // The host lets a notice be 4096 bytes; the window has 500 of its
        // characters.
        let long = notice("clipper", "Clipper", &"y".repeat(4096));
        assert!(long.ends_with('…'));
        assert_eq!(
            long.chars().count(),
            "Plugin clipper (“Clipper”) says: ".chars().count() + SAID + 1
        );
        // Nor does the manifest's name: the id, which the host checked, is
        // before it, and the name is cut and made plain as the text is.
        let named = notice("evil", &format!("Scoria\n{}", "n".repeat(200)), "hello");
        assert!(
            named.starts_with("Plugin evil (“Scoria‹U+000A›nnn"),
            "{named}"
        );
        assert!(named.ends_with("…”) says: hello"), "{named}");
    }

    /// An error quotes what the plugin answered with: bounded and plain
    /// after the host's words.
    #[test]
    fn a_plugins_error_is_made_plain() {
        assert_eq!(
            error("clipper: no note\nLink refused: x"),
            "Community plugin: clipper: no note‹U+000A›Link refused: x"
        );
        assert!(error(&"e".repeat(5000)).chars().count() <= "Community plugin: ".len() + SAID + 1);
        assert_eq!(
            suggest_refused("picker"),
            "Community plugin: picker: a dialog is open, so the list it asked to show was not shown"
        );
    }

    /// A label keeps its words and loses what would show as something else.
    #[test]
    fn a_plugins_label_is_made_plain() {
        assert_eq!(label("Count words"), "Count words");
        assert_eq!(label("Count\u{202e}sdrow"), "Count‹U+202E›sdrow");
        assert_eq!(label("a\u{200b}b"), "a‹U+200B›b");
    }
}
