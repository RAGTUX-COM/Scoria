//! A note edited in place from its file card.
//!
//! *Edit* on a Markdown file card, or a double click on it, turns the card
//! into an editor over the note: the edit lands in the note's own file and
//! the `.canvas` is not touched (Obsidian 1.15.1, observed 2026-12-24,
//! `tools/obsidian-probe/canvas-card-edit.mjs`; `docs/scoria/Specification.md`,
//! "Observed editing a note in its canvas card"). A card with a `subpath`
//! edits only its part of the note: the lines under its heading, up to the
//! next heading of the same or a higher level, or its one block. The
//! heading's own line stays out of the editor.
//!
//! [`NoteEdit`] is that session without the editor: the file's bytes as
//! they were read, the text around the part being edited, and the bytes to
//! write for whatever the editor now holds. The vault's byte rules are the
//! editor's own ([`FileText`]): the file's byte order mark and its line
//! endings go back on, and a text that has not changed writes nothing. That
//! last rule is where Scoria leaves Obsidian, which rewrote a `\r\n` note
//! with `\n` on the first keystroke saved.

use scoria_text::{merge, FileText};
use std::ops::Range;

/// What to write for an edit, and what the file has to still hold for the
/// write to be safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteWrite {
    /// The file's bytes when the session read or last wrote it. A file that
    /// holds anything else was changed by someone else and is left alone.
    pub before: String,
    /// The bytes to write.
    pub contents: String,
    /// Undo took another program's change out of the editor
    /// (`TextBuffer::is_withheld`): the write would put the file back to
    /// before it, and is refused whatever the file holds.
    pub withheld: bool,
}

/// Another program's change to a note open in a card, merged with the edit
/// there: [`NoteEdit::merge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMerge {
    /// The session over the file as it is now.
    pub edit: NoteEdit,
    /// What changes in the editor's text, in order.
    pub edits: Vec<(Range<usize>, String)>,
}

/// One note open in a card's editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEdit {
    /// The file's bytes as read or last written.
    raw: String,
    bom: bool,
    crlf: bool,
    /// The file mixes line endings, so its bytes cannot be rebuilt from its
    /// text; once it is edited it is written with its dominant ending, as
    /// the editor writes such a file.
    mixed: bool,
    /// The note's text before and after the part in the editor, with `\n`
    /// line endings. Both empty when the card shows the whole note.
    before: String,
    after: String,
    /// The part in the editor as the file holds it.
    body: String,
}

impl NoteEdit {
    /// The whole note.
    pub fn whole(raw: &str) -> NoteEdit {
        let file = FileText::parse(raw);
        NoteEdit {
            raw: raw.to_string(),
            bom: file.bom,
            crlf: file.crlf,
            mixed: file.mixed,
            before: String::new(),
            after: String::new(),
            body: file.text,
        }
    }

    /// One part of the note: `span` is a byte range of the note's text with
    /// `\n` line endings and no byte order mark ([`NoteEdit::file_text`]),
    /// which is the text a parser is given. `None` when the range does not
    /// lie in that text on character boundaries.
    pub fn part(raw: &str, span: Range<usize>) -> Option<NoteEdit> {
        let file = FileText::parse(raw);
        let text = &file.text;
        if span.start > span.end
            || span.end > text.len()
            || !text.is_char_boundary(span.start)
            || !text.is_char_boundary(span.end)
        {
            return None;
        }
        Some(NoteEdit {
            raw: raw.to_string(),
            bom: file.bom,
            crlf: file.crlf,
            mixed: file.mixed,
            before: text[..span.start].to_string(),
            after: text[span.end..].to_string(),
            body: text[span].to_string(),
        })
    }

    /// A file's text as the editor and the parser see it: `\n` line endings,
    /// no byte order mark. The offsets [`NoteEdit::part`] takes are into
    /// this.
    pub fn file_text(raw: &str) -> String {
        FileText::parse(raw).text
    }

    /// What the editor opens with.
    pub fn text(&self) -> &str {
        &self.body
    }

    /// Where the part starts in the note's text: the offset a caret in the
    /// editor is at in the note.
    pub fn offset(&self) -> usize {
        self.before.len()
    }

    /// Whether the editor's text is not what the file holds.
    pub fn is_changed(&self, edited: &str) -> bool {
        edited != self.body
    }

    /// The write that puts `edited` in the file, or `None` when it is what
    /// the file already holds: an unchanged note is never written.
    pub fn write(&self, edited: &str) -> Option<NoteWrite> {
        if !self.is_changed(edited) {
            return None;
        }
        let mut text = String::with_capacity(self.before.len() + edited.len() + self.after.len());
        text.push_str(&self.before);
        text.push_str(edited);
        text.push_str(&self.after);
        Some(NoteWrite {
            before: self.raw.clone(),
            contents: FileText::join(self.bom, self.crlf, &text),
            withheld: false,
        })
    }

    /// `on_disk`, which another program wrote over the bytes this session
    /// read or last wrote, merged with `edited`, what the editor holds, by
    /// the rule for a note in a tab ([`merge::merge_edits`]). `None` when
    /// they are in each other's way, and when the change cannot be told to
    /// be in the part the card shows or outside it.
    pub fn merge(&self, on_disk: &str, edited: &str) -> Option<NoteMerge> {
        let file = FileText::parse(on_disk);
        let base = [&self.before, &self.body, &self.after].map(String::as_str);
        let ours = [&self.before, edited, &self.after];
        let all = merge::merge_edits(&base.concat(), &ours.concat(), &file.text)?;
        let part = self.before.len()..self.before.len() + edited.len();
        let (mut before, mut edits, mut after) = (Vec::new(), Vec::new(), Vec::new());
        for (range, new) in all {
            let at_edge = range.is_empty()
                && (range.start == part.start && part.start > 0
                    || range.start == part.end && !self.after.is_empty());
            if at_edge {
                return None;
            }
            let from = |start: usize| range.start - start..range.end - start;
            if range.end <= part.start && part.start > 0 {
                before.push((range, new));
            } else if range.start >= part.end && !self.after.is_empty() {
                after.push((from(part.end), new));
            } else if range.start >= part.start && range.end <= part.end {
                edits.push((from(part.start), new));
            } else {
                return None;
            }
        }
        let before = merge::apply(&self.before, &before);
        let after = merge::apply(&self.after, &after);
        let body = file.text.strip_prefix(before.as_str())?;
        let body = body.strip_suffix(after.as_str())?.to_string();
        Some(NoteMerge {
            edit: NoteEdit {
                raw: on_disk.to_string(),
                bom: file.bom,
                crlf: file.crlf,
                mixed: file.mixed,
                before,
                after,
                body,
            },
            edits,
        })
    }

    /// Whether `on_disk` is the bytes this session read or last wrote.
    pub fn disk_unchanged(&self, on_disk: &str) -> bool {
        on_disk == self.raw
    }

    /// Whether the file mixed its line endings when it was read. Such a
    /// file's first write settles on the dominant one.
    pub fn mixed(&self) -> bool {
        self.mixed
    }

    /// `write`'s bytes landed: the file holds `edited` in this part now.
    pub fn saved(&mut self, edited: &str, contents: &str) {
        self.raw = contents.to_string();
        self.body = edited.to_string();
        self.mixed = false;
    }

    /// The note's file may have changed under the session (another editor
    /// saved it, another card wrote it, another program rewrote or deleted
    /// it): what the session does about it. `on_disk` is the file now, `None`
    /// when it cannot be read; `edited` is what the editor holds.
    pub fn on_disk_change(&self, on_disk: Option<&str>, edited: &str) -> DiskChange {
        if on_disk.is_some_and(|raw| self.disk_unchanged(raw)) {
            DiskChange::Unchanged
        } else if self.is_changed(edited) {
            DiskChange::Keep
        } else {
            DiskChange::Reread
        }
    }
}

/// What a session does when its note's file may have changed:
/// [`NoteEdit::on_disk_change`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskChange {
    /// The file is still the bytes the session read or last wrote.
    Unchanged,
    /// The file changed and the editor holds edits not yet written: they
    /// stay, and the session's next write finds the file changed and is
    /// refused rather than written over what is there now.
    Keep,
    /// The file changed and the editor holds nothing unwritten: it takes the
    /// note as it is now (and closes when its heading or block, or the
    /// note, is gone).
    Reread,
}

/// Whether two vault paths name the same note: compared without regard to
/// case, as vault paths are, so a card whose `file` is `plan.md` is over the
/// note a tab holds as `Plan.md`.
pub fn same_note(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The part of a note a heading card edits: everything after the heading's
/// line up to `next`, the start of the next heading of the same or a higher
/// level (the note's end when there is none). `heading` is the heading
/// block's own span, its line ending not included; all offsets are into the
/// note's text with `\n` line endings.
///
/// Observed: under `## Goals\n\n- one\n- two\n\n## Risks` the editor holds
/// `\n- one\n- two\n\n`, and a deeper heading inside the section is part of
/// it.
pub fn heading_body(text: &str, heading: Range<usize>, next: Option<usize>) -> Range<usize> {
    let end = next.unwrap_or(text.len()).min(text.len());
    let mut start = heading.end.min(end);
    if text[start..end].starts_with('\n') {
        start += 1;
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str =
        "# Plan\n\nA note for the file card.\n\n## Goals\n\n- one\n- two\n\n## Risks\n\nA paragraph with a block id. ^risk1\n";

    #[test]
    fn an_unchanged_note_writes_nothing() {
        for raw in [
            PLAN,
            "\u{feff}# Bom\r\n\r\nbody\r\n",
            "mixed\r\nendings\n",
            "",
        ] {
            let edit = NoteEdit::whole(raw);
            assert_eq!(edit.write(edit.text()), None, "{raw:?}");
        }
        let part = NoteEdit::part(PLAN, 44..58).unwrap();
        assert_eq!(part.text(), "\n- one\n- two\n\n");
        assert_eq!(part.write("\n- one\n- two\n\n"), None);
    }

    /// Obsidian's bytes for the probe's first edit: `ZZ` typed at the start.
    #[test]
    fn the_whole_note_takes_the_edit_and_nothing_else() {
        let edit = NoteEdit::whole(PLAN);
        assert_eq!(edit.text(), PLAN);
        let write = edit.write(&format!("ZZ{PLAN}")).unwrap();
        assert_eq!(write.before, PLAN);
        assert_eq!(write.contents, format!("ZZ{PLAN}"));
    }

    /// Obsidian rewrote this note with `\n`; the vault's rule keeps what the
    /// file had.
    #[test]
    fn line_endings_and_the_byte_order_mark_go_back_on() {
        let raw = "\u{feff}# Crlf\r\n\r\nFirst line.\r\nSecond line.\r\n";
        let edit = NoteEdit::whole(raw);
        assert_eq!(edit.text(), "# Crlf\n\nFirst line.\nSecond line.\n");
        let write = edit
            .write("X# Crlf\n\nFirst line.\nSecond line.\nThird.\n")
            .unwrap();
        assert_eq!(
            write.contents,
            "\u{feff}X# Crlf\r\n\r\nFirst line.\r\nSecond line.\r\nThird.\r\n"
        );
    }

    /// The section card's write in the probe: `S` typed at the start of the
    /// lines under `## Goals`.
    #[test]
    fn a_heading_card_edits_the_lines_under_its_heading() {
        let heading = PLAN.find("## Goals").unwrap();
        let next = PLAN.find("## Risks").unwrap();
        let span = heading_body(PLAN, heading..heading + "## Goals".len(), Some(next));
        let edit = NoteEdit::part(PLAN, span).unwrap();
        assert_eq!(edit.text(), "\n- one\n- two\n\n");
        assert_eq!(edit.offset(), heading + "## Goals\n".len());
        let write = edit.write("S\n- one\n- two\n\n").unwrap();
        assert_eq!(
            write.contents,
            "# Plan\n\nA note for the file card.\n\n## Goals\nS\n- one\n- two\n\n## Risks\n\nA paragraph with a block id. ^risk1\n"
        );
    }

    #[test]
    fn the_last_section_runs_to_the_end_of_the_note() {
        let heading = PLAN.find("## Risks").unwrap();
        let span = heading_body(PLAN, heading..heading + "## Risks".len(), None);
        assert_eq!(
            &PLAN[span.clone()],
            "\nA paragraph with a block id. ^risk1\n"
        );
        // A heading that is the note's last line has an empty body.
        let bare = "intro\n\n# End";
        let span = heading_body(bare, 7..12, None);
        assert_eq!(span, 12..12);
        let edit = NoteEdit::part(bare, span).unwrap();
        assert_eq!(
            edit.write("\nmore\n").unwrap().contents,
            "intro\n\n# End\nmore\n"
        );
    }

    #[test]
    fn a_block_card_edits_its_block_alone() {
        let block = "A paragraph with a block id. ^risk1";
        let start = PLAN.find(block).unwrap();
        let edit = NoteEdit::part(PLAN, start..start + block.len()).unwrap();
        assert_eq!(edit.text(), block);
        let write = edit
            .write("A changed paragraph with a block id. ^risk1")
            .unwrap();
        assert!(write
            .contents
            .ends_with("## Risks\n\nA changed paragraph with a block id. ^risk1\n"));
        assert!(write.contents.starts_with("# Plan\n\nA note"));
    }

    #[test]
    fn a_part_of_a_crlf_note_is_cut_from_its_text_and_written_in_its_endings() {
        let raw = "# A\r\n\r\none\r\n\r\n# B\r\n\r\ntwo\r\n";
        let text = NoteEdit::file_text(raw);
        assert_eq!(text, "# A\n\none\n\n# B\n\ntwo\n");
        let span = heading_body(&text, 0..3, Some(text.find("# B").unwrap()));
        let edit = NoteEdit::part(raw, span).unwrap();
        assert_eq!(edit.text(), "\none\n\n");
        assert_eq!(
            edit.write("\none\nand a half\n\n").unwrap().contents,
            "# A\r\n\r\none\r\nand a half\r\n\r\n# B\r\n\r\ntwo\r\n"
        );
    }

    /// Another program's change beside the card's: the write after it holds
    /// both, whichever side of the card's part the change is on.
    #[test]
    fn a_change_elsewhere_in_the_note_is_merged_with_the_cards() {
        let heading = PLAN.find("## Goals").unwrap();
        let next = PLAN.find("## Risks").unwrap();
        let span = heading_body(PLAN, heading..heading + "## Goals".len(), Some(next));
        let edit = NoteEdit::part(PLAN, span).unwrap();
        let mine = "\n- one\n- two, mine\n\n";
        for (from, to) in [
            ("A note for", "An outside note for"),
            ("A paragraph with", "An outside paragraph with"),
        ] {
            let disk = PLAN.replace(from, to);
            let merged = edit.merge(&disk, mine).unwrap();
            assert!(merged.edits.is_empty(), "nothing in the card changes");
            assert!(merged.edit.disk_unchanged(&disk));
            assert_eq!(
                merged.edit.write(mine).unwrap().contents,
                disk.replace("- two", "- two, mine")
            );
        }
        // In the card's own part, a line away.
        let whole = NoteEdit::whole("a\r\nb\r\nc\r\n");
        let merged = whole.merge("a\r\nb\r\nC\r\n", "A\nb\nc\n").unwrap();
        assert_eq!(merge::apply("A\nb\nc\n", &merged.edits), "A\nb\nC\n");
        assert_eq!(
            merged.edit.write("A\nb\nC\n").unwrap().contents,
            "A\r\nb\r\nC\r\n"
        );
        assert_eq!(merged.edit.write("a\nb\nC\n"), None);
    }

    #[test]
    fn a_change_in_the_way_of_the_cards_is_not_merged() {
        let edit = NoteEdit::whole("a\nb\nc\n");
        for disk in ["x\nb\nc\n", "a\nx\nc\n", "b\nc\n", ""] {
            assert_eq!(edit.merge(disk, "A\nb\nc\n"), None, "{disk:?}");
        }
        // The heading the card is under was taken out with a line of it.
        let text = "# H\none\ntwo\nthree\n# I\n";
        let part = NoteEdit::part(text, 4..18).unwrap();
        assert_eq!(part.text(), "one\ntwo\nthree\n");
        assert_eq!(part.merge("two\nthree\n# I\n", "one\ntwo\nTHREE\n"), None);
        // A line put in between the part and the next heading is in either.
        assert_eq!(
            part.merge("# H\none\ntwo\nthree\nnew\n# I\n", "ONE\ntwo\nthree\n"),
            None
        );
    }

    #[test]
    fn a_second_write_starts_from_the_first() {
        let mut edit = NoteEdit::whole("a\r\nb\r\n");
        let first = edit.write("a\nb\nc\n").unwrap();
        assert!(edit.disk_unchanged("a\r\nb\r\n"));
        edit.saved("a\nb\nc\n", &first.contents);
        assert!(edit.disk_unchanged("a\r\nb\r\nc\r\n"));
        assert!(!edit.disk_unchanged("a\r\nb\r\n"));
        assert_eq!(edit.write("a\nb\nc\n"), None);
        let second = edit.write("a\nb\n").unwrap();
        assert_eq!(second.before, "a\r\nb\r\nc\r\n");
        assert_eq!(second.contents, "a\r\nb\r\n");
    }

    /// A tab's save reaching a card: a card with nothing unwritten takes the
    /// file as it is now, one with unwritten edits keeps them and its next
    /// write is the refused one, and its own write echoing back is nothing.
    #[test]
    fn a_save_elsewhere_rereads_a_clean_card_and_leaves_a_dirty_one() {
        let mut card = NoteEdit::whole(PLAN);
        let tab = format!("{PLAN}TAB\n");
        assert_eq!(card.on_disk_change(Some(PLAN), PLAN), DiskChange::Unchanged);
        // Clean: re-read, and what is typed after is written over the tab's save.
        assert_eq!(card.on_disk_change(Some(&tab), PLAN), DiskChange::Reread);
        card = NoteEdit::whole(&tab);
        let write = card.write(&format!("{tab}CARD\n")).unwrap();
        assert_eq!(write.before, tab);
        assert_eq!(write.contents, format!("{PLAN}TAB\nCARD\n"));
        card.saved(&format!("{tab}CARD\n"), &write.contents);
        assert_eq!(
            card.on_disk_change(Some(&write.contents), &format!("{tab}CARD\n")),
            DiskChange::Unchanged
        );
        // Dirty: kept, and its write still names the bytes it read.
        let card = NoteEdit::whole(PLAN);
        let typed = format!("CARD {PLAN}");
        assert_eq!(card.on_disk_change(Some(&tab), &typed), DiskChange::Keep);
        assert_eq!(card.write(&typed).unwrap().before, PLAN);
        // Gone: a clean card re-reads (and finds nothing), a dirty one keeps.
        assert_eq!(card.on_disk_change(None, PLAN), DiskChange::Reread);
        assert_eq!(card.on_disk_change(None, &typed), DiskChange::Keep);
    }

    /// A note emptied in the card is written empty; the card stays (observed).
    #[test]
    fn an_emptied_note_is_written_empty() {
        let edit = NoteEdit::whole("gone soon\n");
        assert_eq!(edit.write("").unwrap().contents, "");
    }

    #[test]
    fn a_span_outside_the_text_is_refused() {
        assert_eq!(NoteEdit::part("abc", 2..9), None);
        assert_eq!(NoteEdit::part("é", 1..2), None);
        #[allow(clippy::reversed_empty_ranges)]
        let backwards = 2..1;
        assert_eq!(NoteEdit::part("abc", backwards), None);
    }

    #[test]
    fn a_mixed_file_settles_on_its_dominant_ending_once_edited() {
        let raw = "one\r\ntwo\r\nthree\n";
        let mut edit = NoteEdit::whole(raw);
        assert!(edit.mixed());
        assert_eq!(edit.write(edit.text()), None);
        let write = edit.write("one\ntwo\nthree\nfour\n").unwrap();
        assert_eq!(write.contents, "one\r\ntwo\r\nthree\r\nfour\r\n");
        edit.saved("one\ntwo\nthree\nfour\n", &write.contents);
        assert!(!edit.mixed());
    }
}
