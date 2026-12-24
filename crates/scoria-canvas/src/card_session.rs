//! A card being typed into, as the scene sees it.
//!
//! The view opens an editor in a card and calls these three at its three
//! moments: when it opens, on every edit, and when it closes. They are the
//! only places a card's editor touches the scene, so what a session does to
//! the canvas, its dirty flag and its history is decided here and tested
//! here, without a window.
//!
//! A text card's editor is over the card's own `text`: the session is one
//! undo step, the text is copied into the node on every edit so the
//! autosave writes it while the step stays open, and a card left empty is
//! removed (observed: Obsidian deletes it). A Markdown file card's editor
//! is over the note the card shows ([`crate::note_edit`]): the edit goes to
//! the note's own file, and the canvas is left exactly as it was, so it has
//! nothing to save and nothing to undo (observed: the `.canvas` and the
//! canvas history did not change, Obsidian 1.15.1).

use crate::{menus, Scene, Selection};
use scoria_formats::canvas::NodeType;

/// What a card's editor is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardSession {
    /// A text card: the editor holds the node's `text`.
    Text,
    /// A file card over a Markdown note: the editor holds the note, or the
    /// part of it the card's `subpath` names.
    Note,
}

impl Scene {
    /// What an editor opened in card `id` would be over; `None` for a card
    /// that opens no editor (a group, a link, a file card over anything but
    /// a note) or one that is not there.
    pub fn card_session(&self, id: &str) -> Option<CardSession> {
        let node = self.node(id)?;
        if node.kind == NodeType::Text {
            Some(CardSession::Text)
        } else if menus::is_note(node) {
            Some(CardSession::Note)
        } else {
            None
        }
    }

    /// The editor opened: a text card's session starts its undo step.
    pub fn begin_card_session(&mut self, session: CardSession) {
        if session == CardSession::Text {
            self.begin();
        }
    }

    /// The editor in card `id` now holds `text`: a text card takes it and
    /// the canvas needs saving, the step still open.
    pub fn card_session_edited(&mut self, session: CardSession, id: &str, text: &str) {
        if session == CardSession::Text {
            self.set_text(id, text);
            self.mark_dirty();
        }
    }

    /// The editor in card `id` closed holding `text`: a text card keeps it,
    /// or is removed when it is left empty, and the step is recorded.
    pub fn end_card_session(&mut self, session: CardSession, id: &str, text: &str) {
        if session != CardSession::Text {
            return;
        }
        if text.trim().is_empty() {
            let keep = std::mem::take(&mut self.selection);
            self.selection = Selection::only_node(id);
            self.delete_selection();
            self.selection = keep;
            self.selection.retain_present(&self.canvas);
        } else {
            self.set_text(id, text);
        }
        self.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_formats::canvas::Canvas;

    /// A board as Obsidian writes it: a whole-note card, a heading card on
    /// the same note, a card over a PDF and a text card.
    const BOARD: &str = concat!(
        "{\n",
        "\t\"nodes\":[\n",
        "\t\t{\"id\":\"f1\",\"type\":\"file\",\"file\":\"Card.md\",\"x\":0,\"y\":0,\"width\":400,\"height\":400},\n",
        "\t\t{\"id\":\"f2\",\"type\":\"file\",\"file\":\"Card.md\",\"subpath\":\"#Goals\",\"x\":500,\"y\":0,\"width\":400,\"height\":400},\n",
        "\t\t{\"id\":\"p1\",\"type\":\"file\",\"file\":\"Paper.pdf\",\"x\":0,\"y\":500,\"width\":400,\"height\":400},\n",
        "\t\t{\"id\":\"t1\",\"type\":\"text\",\"text\":\"A thought\",\"x\":500,\"y\":500,\"width\":250,\"height\":60}\n",
        "\t],\n",
        "\t\"edges\":[]\n",
        "}"
    );

    fn scene() -> Scene {
        let scene = Scene::new(Canvas::from_json(BOARD).unwrap());
        assert_eq!(scene.to_json(), BOARD, "the fixture is in Obsidian's bytes");
        scene
    }

    #[test]
    fn each_card_opens_the_editor_it_should() {
        let scene = scene();
        assert_eq!(scene.card_session("f1"), Some(CardSession::Note));
        assert_eq!(scene.card_session("f2"), Some(CardSession::Note));
        assert_eq!(scene.card_session("t1"), Some(CardSession::Text));
        assert_eq!(scene.card_session("p1"), None);
        assert_eq!(scene.card_session("gone"), None);
    }

    /// A note's session, typed in, emptied and closed, from either card:
    /// the canvas is byte for byte what it was, has nothing to save and
    /// nothing to undo, and the card stays.
    #[test]
    fn a_note_session_leaves_the_canvas_as_it_was() {
        let mut scene = scene();
        for id in ["f1", "f2"] {
            let session = scene.card_session(id).unwrap();
            scene.begin_card_session(session);
            for text in ["# Card\n\nBody, edited.\n", "x", ""] {
                scene.card_session_edited(session, id, text);
                assert!(!scene.is_dirty(), "{id}: an edit dirtied the canvas");
            }
            scene.end_card_session(session, id, "");
            assert!(!scene.is_dirty(), "{id}");
            assert!(!scene.can_undo(), "{id}");
            assert!(
                scene.node(id).is_some(),
                "{id}: an emptied note's card stays"
            );
            assert_eq!(scene.to_json(), BOARD, "{id}");
        }
        // Nothing left open either: the next operation is its own step.
        scene.selection = Selection::only_node("t1");
        scene.edit(|c| c.nodes.retain(|n| n.id != "t1"));
        assert_eq!(scene.undo_depth(), 1);
        assert!(scene.undo());
        assert_eq!(scene.to_json(), BOARD);
    }

    /// The same three calls on a text card do change the canvas, which is
    /// what makes the test above more than a scene nobody touched.
    #[test]
    fn a_text_session_is_one_step_that_saves_as_it_goes() {
        let mut scene = scene();
        let session = scene.card_session("t1").unwrap();
        scene.begin_card_session(session);
        scene.card_session_edited(session, "t1", "A thought, longer");
        assert!(scene.is_dirty());
        assert!(!scene.can_undo(), "the step is still open");
        scene.end_card_session(session, "t1", "A thought, longer still");
        assert_eq!(
            scene.node("t1").and_then(|n| n.text.as_deref()),
            Some("A thought, longer still")
        );
        assert_eq!(scene.undo_depth(), 1);
        assert!(scene.undo());
        assert_eq!(scene.to_json(), BOARD);

        // Left empty, the card goes.
        scene.begin_card_session(session);
        scene.card_session_edited(session, "t1", "");
        scene.end_card_session(session, "t1", " \n");
        assert!(scene.node("t1").is_none());
        assert!(scene.undo());
        assert_eq!(scene.to_json(), BOARD);
    }
}
