//! The Writer gate's round trips: the vault comes back byte-identical.
//!
//! The gate for phase 3 is that a week of mixed use in Scoria and Obsidian
//! leaves the vault's bytes as they were. These tests hold the half of that
//! which is ours to decide — every path from a keystroke to a file's bytes —
//! over the 1000-note conformance corpus and the `.obsidian` config sets in
//! the repository, so a change to the buffer, the edit plans, the properties
//! serializer or the config writer that starts touching bytes it did not
//! change fails here.
//!
//! Five properties, one per shape of writing:
//!
//! - **Opening and saving changes nothing.** A file loaded and written back
//!   is its own bytes, line endings and byte order mark included.
//! - **Every command is invertible.** A scripted editing session wound all
//!   the way back through undo leaves the original bytes.
//! - **An edit is local.** Typing changes the bytes at the cursor and
//!   nothing else; a property write stays inside the properties block, and
//!   an accepted autocompletion replaces the query it was offered for.
//! - **A config file read and written back is unchanged**, unknown keys
//!   included.
//! - **A canvas Obsidian saved is written back unchanged**: a `.canvas` in
//!   Obsidian's own layout comes back byte-identical from the canvas writer.
//! - **A base Obsidian saved is written back unchanged**: a `.base` in the
//!   canonical form comes back byte-identical from the base writer.
//! - **`workspace.json` is written back unchanged.** It has no config type --
//!   the layout goes out as a `serde_json::Value` -- so the typed round trip
//!   cannot name it, and both apps rewrite it every session. It gets its own
//!   round trip over a frozen Obsidian-written fixture.
//!
//! The notes are the corpus, the demo vault (`docs/scoria-demo`) and a
//! fixture vault built in a temporary folder with the shapes neither has: a
//! byte order mark with each ending, CRLF, mixed endings, no final newline,
//! hand-written YAML and links to missing files. Set `SCORIA_ROUNDTRIP_VAULT`
//! to a real vault's path to run the same round trips over it as well
//! (nothing is written to it — every edit happens in a buffer in memory, and
//! the config files are copied to a temporary folder before they are
//! written). That is how the gate's "a week of mixed use" vault is checked
//! without a test depending on one being there. `jig roundtrip-copy <vault>`
//! runs it over a throwaway copy instead, for anyone who would rather not
//! take that on trust.
//!
//! The notes also take in `tests/real-shapes`, committed byte for byte: what
//! a person's editor leaves and Obsidian's writer never does (Notepad's mark
//! with CRLF and no final ending, a mark before a properties block, CRLF in
//! a block, a table, a fence and a callout, endings that change mid-file,
//! lone carriage returns, a classic Mac file) and a hub of links to a note
//! by several cases and to files that are not there. Over those, the writes
//! the app makes are each held to the bytes they may change: a task toggled,
//! a property edited, a table cell typed into, and a rename that rewrites
//! links.
//!
//! Beyond the notes, with fixtures of their own: every `.obsidian` file the
//! app writes, in layouts Obsidian never writes, through the writer the app
//! calls; a rename beside links to missing files, through the app's rename
//! path; and a property write into odd YAML through both of the app's
//! property paths.
//!
//! What is checked elsewhere: link rewriting on rename over the corpus
//! (`scoria-cache/tests/rename_corpus.rs`) and the properties planner itself
//! (`scoria-cache/tests/properties_corpus.rs`). This harness drives the
//! writer's own path into those, not their internals.

use scoria_cache::links::LinkFormat;
use scoria_cache::{index_markdown, note_properties, LinkResolver, MetadataCache};
use scoria_formats::config::{
    AppConfig, AppearanceConfig, CommandPaletteConfig, CommunityPlugins, CorePlugins,
    DailyNotesConfig, GraphConfig, Hotkeys, PropertyTypes, SwitcherConfig, TemplatesConfig,
};
use scoria_formats::properties::{self as props, Change, Value};
use scoria_text::{find, Cursors, EditKind, LinePrefix, LinkSyntax, Sel, TextBuffer};
use scoria_vault::{Vault, VaultFile};
use std::ops::Range;
use std::path::{Path, PathBuf};

// ----- the corpus ----------------------------------------------------------

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("scoria-markdown/tests/corpus/vault")
}

fn corpus_notes() -> Vec<PathBuf> {
    let root = corpus_root();
    let mut out = Vec::new();
    collect(&root, &mut out);
    out.sort();
    assert!(
        out.len() > 900,
        "corpus looks wrong: {} notes under {}",
        out.len(),
        root.display()
    );
    out
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                collect(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

// ----- the fixture vault ---------------------------------------------------

/// The YAML shapes a hand-written or plugin-written block has and Obsidian's
/// own writer never produces: comments, both quoting styles, flow and block
/// collections at odd indents, block scalars, an anchor and its alias, keys
/// no type models, and values that are not strings.
const ODD_YAML: &str = "---
# a comment before the first key
title:   \"Spaced value\"   # a trailing comment
'single quoted key': single
\"double quoted key\": \"double\"
unknown_nested:
  deep:
    - a
    -   b
  flow: {x: 1, y: [2, 3]}
tags: [one, \"two\", 'three']
aliases:
- First
- Second
block: |
  line one
    indented

  after a blank line
folded: >-
  folded
  text
anchor: &shared value
alias: *shared
empty:
nothing: ~
hex: 0x1F
date: 2026-12-11
related: \"[[Neighbour]]\"
gone: \"[[Nowhere]]\"
---
Body with [[Neighbour]] and [[Nowhere]].
";

/// Links and embeds to files that do not exist, beside links to one that
/// does (`Neighbour.md`), in every form the parser knows. A rename of the
/// neighbour may rewrite only the links that resolved to it.
const LINKS_TO_MISSING: &str = "---
related: \"[[Neighbour]]\"
missing: \"[[Nowhere]]\"
list:
  - \"[[Nowhere|alias]]\"
  - \"[[Neighbour#Section]]\"
---
# Links to missing files

[[Neighbour]] [[Nowhere]] [[Nowhere#Heading|alias]] [[Nowhere#^block]]
![[gone.png]] ![[Nowhere]] ![[Neighbour]] ![[Neighbour.png]] ![[Neighbour.pdf#page=2]]
[n](Neighbour.md) [x](Missing%20Two.md) [y](<Missing Three.md>) ![img](gone%20too.png)
[[Neighbour#Missing heading]] [[Folder/Nowhere]] [[../Nowhere]]
";

/// The notes no vault in the repository holds but a real one does, built
/// fresh in a temporary folder for every test that walks the notes: a byte
/// order mark with each ending, CRLF, mixed endings, no final newline, a note
/// that is nothing but a mark, combining marks and joined emoji, the odd YAML
/// above, links to missing files, and lone carriage returns. The corpus has one CRLF note and no
/// mixed one, so without these every property below says nothing about them.
fn fixture_notes() -> Vec<(&'static str, String)> {
    let crlf = |s: &str| s.replace('\n', "\r\n");
    vec![
        (
            "Bom.md",
            "\u{feff}# Bom\n\nA line that links [[Neighbour]] and [[Nowhere]].\n".into(),
        ),
        (
            "Crlf.md",
            crlf("# Crlf\n\n- one\n- [ ] two\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\nthe end\n"),
        ),
        (
            "Bom crlf.md",
            format!(
                "\u{feff}{}",
                crlf("---\ntags: [x, y]\n---\n# Both\n\n> quote [[Neighbour]]\n")
            ),
        ),
        (
            "Mixed mostly lf.md",
            "# Mixed\nline one\nline two\r\nline three\n".into(),
        ),
        (
            "Mixed mostly crlf.md",
            "# Mixed\r\nline one\r\nline two\nline three\r\n".into(),
        ),
        ("Mixed bom.md", "\u{feff}a\r\nb\nc\r\nd\n".into()),
        (
            "Mixed frontmatter.md",
            "---\r\ntitle: Hi\nadded: v\n---\r\nbody\r\n".into(),
        ),
        (
            "No newline.md",
            "# No newline\n\nthe last line has no ending".into(),
        ),
        (
            "No newline crlf.md",
            crlf("# No newline\n\n- [ ] a task with no ending"),
        ),
        (
            "No newline frontmatter.md",
            "---\ntitle: closed by the last byte\n---".into(),
        ),
        ("Only bom.md", "\u{feff}".into()),
        ("Blank lines.md", "\n\n\n".into()),
        ("Trailing blank crlf.md", "text\r\n\r\n\r\n".into()),
        (
            "Unicode.md",
            "# Ünïcödé\n\ne\u{301}tude 日本語 👩\u{200d}👩\u{200d}👧 🇳🇿 \u{200f}rtl\n".into(),
        ),
        ("Odd yaml.md", ODD_YAML.into()),
        ("Odd yaml crlf.md", format!("\u{feff}{}", crlf(ODD_YAML))),
        ("Links to missing.md", LINKS_TO_MISSING.into()),
        (
            "Links to missing crlf.md",
            format!("\u{feff}{}", crlf(LINKS_TO_MISSING)),
        ),
        ("Neighbour.md", "# Neighbour\n\n## Section\n".into()),
        // Lone carriage returns, the classic Mac ending, kept as characters
        // of their lines; the second one sits right before a CRLF ending in a
        // Unix file, which an edited save used to drop.
        ("Lone cr.md", "# Old Mac\rline one\rline two\n".into()),
        (
            "Cr before crlf.md",
            "# Stray\nline one\r\r\nline two\nline three\n".into(),
        ),
        // Every inner probe offset lands inside a word, `mult|iple`.
        ("Inside a word.md", "multiple multiple\n".into()),
    ]
}

/// A vault of [`fixture_notes`] in a temporary folder. The folder goes when
/// the returned guard does.
fn fixture_vault() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for (path, text) in fixture_notes() {
        let path = tmp.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    tmp
}

/// The geology field guide the README recordings are made on: a second
/// Obsidian-written vault in the repository, read in place (nothing here
/// writes to a note) and cheap enough to walk on every run. The docs vault
/// is not walked by default: its specification is long enough that the
/// sessions below take minutes over it; name it with
/// `SCORIA_ROUNDTRIP_VAULT` to include it.
fn demo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs/scoria-demo")
}

/// The notes under test: the corpus, the fixture vault, the demo vault, and
/// a real vault when `SCORIA_ROUNDTRIP_VAULT` names one. The guard keeps the
/// fixture vault on disk while the notes are walked.
fn notes_under_test() -> (tempfile::TempDir, Vec<PathBuf>) {
    let mut notes = corpus_notes();
    let fixture = fixture_vault();
    let mut extra = Vec::new();
    collect(fixture.path(), &mut extra);
    assert_eq!(extra.len(), fixture_notes().len(), "fixture vault");
    let mut demo = Vec::new();
    collect(&demo_root(), &mut demo);
    assert!(demo.len() > 10, "the demo vault looks wrong: {demo:?}");
    extra.extend(demo);
    // The shapes real editors leave, read in place like the demo vault.
    extra.extend(
        REAL_SHAPES
            .iter()
            .map(|shape| real_shapes_root().join(shape.name)),
    );
    extra.sort();
    notes.extend(extra);
    if let Some(root) = std::env::var_os("SCORIA_ROUNDTRIP_VAULT") {
        let root = PathBuf::from(root);
        assert!(
            root.is_dir(),
            "SCORIA_ROUNDTRIP_VAULT is not a directory: {}",
            root.display()
        );
        let before = notes.len();
        let mut extra = Vec::new();
        collect(&root, &mut extra);
        extra.sort();
        notes.extend(extra);
        assert!(notes.len() > before, "no notes under {}", root.display());
    }
    (fixture, notes)
}

/// The buffer's own invariants, checked after every step of a session: the
/// line index is the one the text implies, every cursor sits on a character
/// boundary inside the text, and what a save would write reads back as the
/// text in hand.
fn check_invariants(buf: &TextBuffer, note: &Path, step: &str) {
    let where_ = || format!("{} after {step}", note.display());
    let starts: Vec<usize> = std::iter::once(0)
        .chain(buf.text().match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    assert_eq!(
        buf.line_starts(),
        starts.as_slice(),
        "line index: {}",
        where_()
    );
    for sel in buf.cursors().sels {
        for at in [sel.anchor, sel.head] {
            assert!(at <= buf.len(), "cursor past the end: {}", where_());
            assert!(
                buf.text().is_char_boundary(at),
                "cursor off a character boundary: {}",
                where_()
            );
        }
    }
    let saved = buf.file_contents();
    assert!(
        buf.matches_file(&saved),
        "a save would not read back as the buffer: {}",
        where_()
    );
}

/// Byte offsets spread through a note, each on a character boundary: the
/// start, three points inside and the end.
fn probe_offsets(buf: &TextBuffer) -> Vec<usize> {
    let len = buf.len();
    let mut out: Vec<usize> = [0, len / 4, len / 2, (len * 3) / 4, len]
        .iter()
        .map(|&at| buf.clamp_offset(at))
        .collect();
    out.dedup();
    out
}

/// One scripted editing session at `at`: the keys that write bytes, in the
/// order a person might press them. Every step goes through the same
/// `TextBuffer` methods the editor's actions call.
fn drive_session(buf: &mut TextBuffer, at: usize, note: &Path) {
    let step = |buf: &TextBuffer, name: &str| check_invariants(buf, note, name);

    buf.set_cursor(at, None);
    buf.insert_all("note", EditKind::Typing);
    step(buf, "typing");
    buf.newline(4, true);
    step(buf, "Enter");
    buf.insert_all("- item", EditKind::Typing);
    step(buf, "typing a list item");
    buf.indent(true, 4, true);
    step(buf, "Tab");
    buf.outdent(true, 4, true);
    step(buf, "Shift+Tab");
    buf.newline(4, true);
    step(buf, "Enter on an item");
    buf.backspace();
    step(buf, "Backspace");
    buf.delete_forward();
    step(buf, "Delete");
    buf.delete_word_left();
    step(buf, "Ctrl+Backspace");
    buf.paste("pasted\nover two lines");
    step(buf, "paste");
    // A selection replaced by typing, then the cursor's line cut.
    let head = buf.head;
    buf.set_cursor(head, Some(head.saturating_sub(12)));
    buf.insert_all("x", EditKind::Typing);
    step(buf, "typing over a selection");
    let ranges = buf.copy_ranges();
    buf.edit_many(
        ranges.into_iter().map(|r| (r, String::new())).collect(),
        0,
        None,
    );
    step(buf, "cutting the line");
    // The formatting commands, over whatever the session has left under
    // the cursor.
    buf.toggle_wrap("**");
    step(buf, "Ctrl+B");
    buf.toggle_checklist();
    step(buf, "Ctrl+L");
    buf.set_heading(2);
    step(buf, "Set as heading 2");
    buf.set_heading(0);
    step(buf, "Remove heading");
    buf.toggle_line_prefix(LinePrefix::Bullet);
    step(buf, "Toggle bullet list");
    buf.toggle_line_prefix(LinePrefix::Ordered);
    step(buf, "Toggle numbered list");
    buf.toggle_line_prefix(LinePrefix::Quote);
    step(buf, "Toggle blockquote");
    buf.insert_link(LinkSyntax::Wikilink);
    step(buf, "Add internal link");
    buf.swap_lines(true);
    step(buf, "Move line up");
    buf.swap_lines(false);
    step(buf, "Move line down");
    buf.delete_paragraph();
    step(buf, "Delete paragraph");
    // Deleting the paragraph can empty a note that was empty to start
    // with, and the session has to have written something.
    buf.insert_all("tail", EditKind::Typing);
    step(buf, "typing after the deletion");
}

/// Winds the whole history back and returns what a save would write.
fn undo_all(buf: &mut TextBuffer, note: &Path) -> String {
    let mut steps = 0;
    while buf.can_undo() {
        buf.undo();
        steps += 1;
        check_invariants(buf, note, "undo");
        assert!(steps < 1000, "undo does not terminate: {}", note.display());
    }
    buf.file_contents()
}

// ----- opening and saving --------------------------------------------------

#[test]
fn opening_every_note_and_saving_it_changes_no_bytes() {
    let (_fixture, notes) = notes_under_test();
    let (mut with_bom, mut with_crlf, mut mixed, mut unended, mut lone_cr) = (0, 0, 0, 0, 0);
    for note in &notes {
        let raw = std::fs::read_to_string(note).unwrap();
        let buf = TextBuffer::from_file(&raw);
        mixed += usize::from(scoria_text::FileText::parse(&raw).mixed);
        unended += usize::from(!raw.is_empty() && !raw.ends_with('\n'));
        assert_eq!(
            buf.file_contents(),
            raw,
            "opening and saving changed {}",
            note.display()
        );
        assert!(
            !buf.is_dirty(),
            "a fresh buffer is dirty: {}",
            note.display()
        );
        // The endings are normalized away; a lone `\r` is a character of its
        // line and stays (one right before a CRLF ending included).
        assert_eq!(
            buf.text().matches('\r').count(),
            raw.matches('\r').count() - raw.matches("\r\n").count(),
            "a line ending's carriage return reached the buffer: {}",
            note.display()
        );
        lone_cr += usize::from(buf.text().contains('\r'));
        with_bom += usize::from(buf.bom());
        with_crlf += usize::from(buf.crlf());
        check_invariants(&buf, note, "open");
    }
    // The notes have to keep covering each shape, or this test proves
    // nothing about it.
    assert!(with_bom > 3, "only {with_bom} notes have a byte order mark");
    assert!(with_crlf > 3, "only {with_crlf} notes use CRLF");
    assert!(mixed > 3, "only {mixed} notes mix their line endings");
    assert!(unended > 3, "only {unended} notes lack a final newline");
    assert!(
        lone_cr >= 2,
        "only {lone_cr} notes keep a lone carriage return"
    );
}

// ----- every command is invertible -----------------------------------------

#[test]
fn every_editing_command_undoes_back_to_the_original_bytes() {
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        for at in probe_offsets(&TextBuffer::from_file(&raw)) {
            let mut buf = TextBuffer::from_file(&raw);
            drive_session(&mut buf, at, &note);
            assert_ne!(
                buf.file_contents(),
                raw,
                "the session wrote nothing in {} at {at}",
                note.display()
            );
            assert!(
                buf.is_dirty(),
                "an edited buffer is clean: {}",
                note.display()
            );
            assert_eq!(
                undo_all(&mut buf, &note),
                raw,
                "undo did not restore {} after a session at {at}",
                note.display()
            );
        }
    }
}

#[test]
fn an_edit_at_several_cursors_undoes_back_to_the_original_bytes() {
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        let offsets = probe_offsets(&buf);
        if offsets.len() < 3 {
            continue;
        }
        buf.set_cursors(Cursors {
            sels: offsets.iter().map(|&at| Sel::at(at)).collect(),
            primary: 0,
        });
        let cursors = buf.cursor_count();
        buf.insert_all("multi", EditKind::Typing);
        check_invariants(&buf, &note, "typing at several cursors");
        assert_eq!(
            buf.cursor_count(),
            cursors,
            "a cursor was lost typing in {}",
            note.display()
        );
        // Built rather than counted: a cursor inside a word of the note
        // (`mult|iple`) splits the note's own "multi" as it types one, so a
        // count of the word says nothing.
        let mut want = TextBuffer::from_file(&raw).text().to_string();
        for &at in offsets.iter().rev() {
            want.insert_str(at, "multi");
        }
        assert_eq!(
            buf.text(),
            want,
            "not every cursor typed in {}",
            note.display()
        );
        buf.paste("one\ntwo\nthree\nfour\nfive");
        check_invariants(&buf, &note, "pasting at several cursors");
        assert_eq!(
            undo_all(&mut buf, &note),
            raw,
            "undo did not restore {} after a multi-cursor edit",
            note.display()
        );
    }
}

// ----- an edit is local ----------------------------------------------------

#[test]
fn typing_changes_only_the_bytes_at_the_cursor() {
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        let before = buf.text().to_string();
        for at in probe_offsets(&buf) {
            buf.set_cursor(at, None);
            buf.insert_all("typed", EditKind::Typing);
            let want = format!("{}typed{}", &before[..at], &before[at..]);
            assert_eq!(
                buf.text(),
                want,
                "typing at {at} moved other bytes in {}",
                note.display()
            );
            buf.undo();
            assert_eq!(
                buf.text(),
                before,
                "undo of typing at {at} in {}",
                note.display()
            );
        }
    }
}

/// A vault for the suggester to offer rows from: two notes that exist, so
/// `[[al` has something to resolve to whatever note is under test.
fn suggest_fixture() -> (Vec<VaultFile>, MetadataCache) {
    let notes = [
        (
            "Alpha.md",
            "# Alpha\n\n## First Heading\n\nA paragraph. ^blockone\n",
        ),
        ("Beta Note.md", "# Beta Note\n"),
    ];
    let mut resolver = LinkResolver::default();
    for (path, _) in notes {
        resolver.insert(path);
    }
    let files = notes
        .iter()
        .map(|(path, _)| VaultFile {
            path: (*path).to_string(),
            kind: scoria_formats::FileKind::from_path(path),
            size: 0,
            mtime: 0,
            ctime: 0,
        })
        .collect();
    let cache = MetadataCache::new(
        resolver,
        notes.iter().map(|(path, src)| (*path, index_markdown(src))),
    );
    (files, cache)
}

#[test]
fn accepting_a_suggestion_replaces_only_the_query_and_undoes_cleanly() {
    let (files, cache) = suggest_fixture();
    let opts = scoria_suggest::Options {
        format: LinkFormat::Shortest,
        markdown_links: false,
    };
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        for at in probe_offsets(&TextBuffer::from_file(&raw)) {
            let mut buf = TextBuffer::from_file(&raw);
            let before = buf.text().to_string();
            // Type the query the way the editor's keystrokes do.
            buf.set_cursor(at, None);
            buf.insert_all("[[al", EditKind::Typing);
            check_invariants(&buf, &note, "suggest typing");
            let cursor = buf.cursor();
            let line = buf.line_text(cursor.line).to_string();
            let t = scoria_suggest::trigger(&line, cursor.col)
                .expect("a `[[` query triggers wherever it is typed");
            let vault = scoria_suggest::Vault {
                files: &files,
                cache: &cache,
                source: "Note.md",
                show_unsupported: false,
                text: &|_| None,
                excluded: &scoria_suggest::ExcludeFilters::default(),
            };
            let items = scoria_suggest::suggestions(&t, &vault);
            let item = &items.first().expect("`al` offers Alpha").item;
            let ins =
                scoria_suggest::insert(&t, item, scoria_suggest::Accept::Whole, &vault, &opts);
            let line_start = buf.line_range(cursor.line).start;
            let range = line_start + t.range.start..line_start + t.range.end + ins.consume;
            let cursor_to = range.start + ins.cursor;
            assert!(
                buf.edit_many(vec![(range.clone(), ins.text.clone())], cursor_to, None),
                "accepting wrote nothing in {} at {at}",
                note.display()
            );
            check_invariants(&buf, &note, "suggest accept");
            // Only the query is replaced: the bytes before it and the bytes
            // after what it consumed are the note's own.
            let want = format!(
                "{}{}{}",
                &before[..range.start],
                ins.text,
                &before[at + ins.consume..]
            );
            assert_eq!(
                buf.text(),
                want,
                "accepting at {at} moved other bytes in {}",
                note.display()
            );
            assert_eq!(
                undo_all(&mut buf, &note),
                raw,
                "undo did not restore {} after accepting at {at}",
                note.display()
            );
        }
    }
}

#[test]
fn writing_a_block_id_touches_only_that_block_and_reindexes_onto_it() {
    use scoria_suggest::blocks::{new_id, plan_id, Placement};
    let (mut checked, mut refused) = (0, 0);
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let buf = TextBuffer::from_file(&raw);
        // The planning is over the file's own bytes, endings and all.
        let text = raw.as_str();
        let nl = if buf.crlf() { "\r\n" } else { "\n" };
        let meta = index_markdown(buf.text());
        // Three blocks per note is enough to cover the shapes without
        // making the corpus pass take minutes.
        let blocks: Vec<_> = meta
            .sections
            .iter()
            .filter(|s| s.id.is_none())
            .filter_map(|s| Placement::of(s.kind).map(|p| (s.position.end.offset, p)))
            .take(3)
            .collect();
        for (end, placement) in blocks {
            // The cache's offsets are into the buffer's text, which has had
            // a BOM and CRLF taken off; map back onto the raw bytes.
            let Some(end) = raw_offset(&raw, buf.text(), end) else {
                continue;
            };
            let id = new_id(end as u64, &meta.blocks);
            // A block an id cannot be written onto is refused rather than
            // written to: an unclosed code fence runs to the end of the
            // file, and an id after it would land inside the fence.
            let Some(ins) = plan_id(text, end, placement, &id, nl) else {
                refused += 1;
                continue;
            };
            let after = ins.applied(text);
            checked += 1;
            // Only the insertion changed: everything before it and
            // everything after what it replaced is the note's own bytes.
            assert_eq!(
                &after[..ins.range.start],
                &text[..ins.range.start],
                "bytes before the id moved in {}",
                note.display()
            );
            assert_eq!(
                &after[ins.range.start + ins.text.len()..],
                &text[ins.range.end..],
                "bytes after the id moved in {}",
                note.display()
            );
            // The id reads back onto a block, which is what makes the link
            // Scoria just wrote resolve rather than dangle.
            let reindexed = index_markdown(TextBuffer::from_file(&after).text());
            assert!(
                reindexed.blocks.contains_key(&id),
                "the id did not re-index onto a block in {} ({placement:?})",
                note.display()
            );
            // A note is only ever written with its own endings.
            if buf.crlf() {
                assert!(
                    !ins.text.contains('\n') || ins.text.contains("\r\n"),
                    "a bare newline reached a CRLF note: {}",
                    note.display()
                );
            }
        }
    }
    assert!(checked > 100, "only {checked} blocks were written to");
    // The refusals are the rare shape, not the common one.
    assert!(
        refused * 20 < checked,
        "{refused} blocks of {checked} refused an id"
    );
}

/// The offset in `raw` of the byte at `at` in `text`, where `text` is `raw`
/// with a byte order mark and carriage returns taken off.
fn raw_offset(raw: &str, text: &str, at: usize) -> Option<usize> {
    if raw.len() == text.len() {
        return (at <= raw.len()).then_some(at);
    }
    // Walk both, skipping what the buffer dropped.
    let (mut r, mut t) = (0usize, 0usize);
    let rb = raw.as_bytes();
    while t < at && r < rb.len() {
        if rb[r] == b'\r' && rb.get(r + 1) == Some(&b'\n') {
            r += 1;
            continue;
        }
        if r == 0 && raw.starts_with('\u{feff}') {
            r += '\u{feff}'.len_utf8();
            continue;
        }
        r += 1;
        t += 1;
    }
    (t == at).then_some(r)
}

#[test]
fn inserting_a_template_writes_only_its_own_bytes_and_undoes_cleanly() {
    use scoria_templates::{expand, Context, Stamp, DEFAULT_DATE_FORMAT, DEFAULT_TIME_FORMAT};
    let at = Stamp {
        year: 2026,
        month: 10,
        day: 18,
        hour: 17,
        minute: 53,
        second: 9,
    };
    // A template with every placeholder, its own CRLF endings and a byte
    // order mark: only its text may reach the note.
    let raw_template = "\u{feff}# {{title}}\r\n\r\nWritten {{date}} at {{time}}.\r\n";
    let template = TextBuffer::from_file(raw_template).text().to_string();
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        let before = buf.text().to_string();
        for at_offset in probe_offsets(&buf) {
            let cx = Context {
                at,
                date_format: DEFAULT_DATE_FORMAT,
                time_format: DEFAULT_TIME_FORMAT,
                title: "Note",
            };
            let text = expand(&template, &cx);
            assert!(
                !text.contains('\r') && !text.contains('\u{feff}'),
                "a template's own endings reached the note"
            );
            buf.set_cursor(at_offset, None);
            assert!(buf.insert_at_cursors(&text));
            check_invariants(&buf, &note, "template insertion");
            let want = format!("{}{}{}", &before[..at_offset], text, &before[at_offset..]);
            assert_eq!(
                buf.text(),
                want,
                "inserting at {at_offset} moved other bytes in {}",
                note.display()
            );
            buf.undo();
            assert_eq!(
                buf.text(),
                before,
                "undo of a template insertion at {at_offset} in {}",
                note.display()
            );
        }
        assert_eq!(
            buf.file_contents(),
            raw,
            "{} did not round trip",
            note.display()
        );
    }
}

#[test]
fn a_table_command_stays_inside_its_table_and_undoes_cleanly() {
    use scoria_text::table::{tables, TableCommand};
    const COMMANDS: &[TableCommand] = &[
        TableCommand::RowBefore,
        TableCommand::RowAfter,
        TableCommand::RowCopy,
        TableCommand::RowDelete,
        TableCommand::ColBefore,
        TableCommand::ColAfter,
        TableCommand::ColCopy,
        TableCommand::AlignCenter,
    ];
    let mut count = 0;
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let text = TextBuffer::from_file(&raw).text().to_string();
        // Every table in the note, through the cursor in its first cell.
        for found in tables(&text) {
            count += 1;
            for cmd in COMMANDS {
                let mut buf = TextBuffer::from_file(&raw);
                buf.set_cursor(found.start + 2, None);
                if !buf.table_command(*cmd) {
                    continue;
                }
                check_invariants(&buf, &note, "table command");
                // A table command rewrites its whole table, and Obsidian's
                // does too — but nothing outside it may move.
                let after = buf.text().to_string();
                assert_eq!(
                    &after[..found.start],
                    &text[..found.start],
                    "{cmd:?} moved bytes before the table in {}",
                    note.display()
                );
                assert_eq!(
                    &after[after.len() - (text.len() - found.end)..],
                    &text[found.end..],
                    "{cmd:?} moved bytes after the table in {}",
                    note.display()
                );
                assert_eq!(
                    undo_all(&mut buf, &note),
                    raw,
                    "undo did not restore {} after {cmd:?}",
                    note.display()
                );
            }
        }
    }
    assert!(count > 0, "no note under test has a table");
}

#[test]
fn a_save_refuses_a_file_that_changed_underneath() {
    // The gate is a week of mixed use in both apps, and this is the shape
    // that loses data: a note is open and edited here, the other app saves
    // it, and the autosave writes the whole buffer over that save. The
    // buffer keeps a fingerprint of the bytes it last knew on disk so the
    // save can refuse.
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        // Nothing has happened: the file on disk is the file we loaded.
        assert!(
            buf.disk_unchanged(&raw),
            "a freshly loaded note did not match its own bytes: {}",
            note.display()
        );
        // Our own edits do not change what is on disk.
        buf.set_cursor(0, None);
        buf.insert_all("typed", EditKind::Typing);
        assert!(
            buf.disk_unchanged(&raw),
            "editing changed what the buffer thinks is on disk: {}",
            note.display()
        );
        // The other app saves: one byte is enough to notice.
        let theirs = format!("{raw}\nwritten by the other app\n");
        assert!(
            !buf.disk_unchanged(&theirs),
            "a change underneath went unnoticed in {}",
            note.display()
        );
        // Once we save, what we wrote is what is on disk.
        let ours = buf.file_contents();
        buf.mark_saved();
        buf.mark_on_disk(&ours);
        assert!(buf.disk_unchanged(&ours));
        assert!(!buf.disk_unchanged(&raw), "the pre-save bytes still match");
    }
}

#[test]
fn an_edited_file_keeps_its_line_ending_and_byte_order_mark() {
    // The one corpus note written the Windows way, with both.
    let note = corpus_root().join("edge/CRLF.md");
    let raw = std::fs::read_to_string(&note).unwrap();
    let mut buf = TextBuffer::from_file(&raw);
    assert!(
        buf.bom() && buf.crlf(),
        "the CRLF probe note lost its shape"
    );

    let tail = buf.len();
    buf.set_cursor(tail, None);
    buf.insert_all("tail", EditKind::Typing);
    buf.newline(4, true);
    let saved = buf.file_contents();
    assert!(
        saved.starts_with('\u{feff}'),
        "the byte order mark was dropped"
    );
    assert_eq!(
        saved.matches('\n').count(),
        saved.matches("\r\n").count(),
        "an edit left a bare newline in a CRLF file"
    );
    assert!(
        saved.starts_with(&raw),
        "an edit at the end rewrote earlier bytes"
    );
    assert_eq!(
        undo_all(&mut buf, &note),
        raw,
        "undo did not restore the CRLF note"
    );
}

// ----- properties ----------------------------------------------------------

/// The editor's property commit path: plan the changes against the block and
/// apply them as one undo step (`Editor::apply_property_changes`).
fn commit_properties(buf: &mut TextBuffer, changes: &[Change]) -> bool {
    let Some(block) = note_properties(buf.text()) else {
        return false;
    };
    let Some(edits) = props::plan(buf.text(), &block, changes) else {
        return false;
    };
    let ranges: Vec<(Range<usize>, String)> = edits
        .into_iter()
        .map(|e| (e.start..e.end, e.text))
        .collect();
    if ranges.is_empty() {
        return false;
    }
    let head = buf.head.min(buf.len());
    buf.apply_edits(ranges, Cursors::at(head), EditKind::Other);
    true
}

#[test]
fn a_property_write_touches_only_its_block_and_undoes_cleanly() {
    let mut written = 0usize;
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        let Some(block) = note_properties(buf.text()) else {
            continue;
        };
        let body_before = buf.text()[block.block.end..].to_string();
        let change = Change::Set {
            key: "scoria-roundtrip".into(),
            value: Value::Text("probe".into()),
        };
        if !commit_properties(&mut buf, &[change]) {
            continue;
        }
        written += 1;
        check_invariants(&buf, &note, "a property write");
        let after = note_properties(buf.text())
            .unwrap_or_else(|| panic!("the block vanished from {}", note.display()));
        assert_eq!(
            buf.text()[after.block.end..],
            body_before,
            "a property write changed the body of {}",
            note.display()
        );
        assert!(
            after.get("scoria-roundtrip").is_some(),
            "the property was not written to {}",
            note.display()
        );
        assert_eq!(
            undo_all(&mut buf, &note),
            raw,
            "undo did not restore {} after a property write",
            note.display()
        );
    }
    assert!(
        written > 900,
        "only {written} corpus notes took a property write"
    );
}

// ----- find and replace ----------------------------------------------------

#[test]
fn replacing_every_match_and_undoing_restores_the_note() {
    let opts = find::Options::default();
    let re = find::compile("the", opts).unwrap();
    let mut replaced = 0usize;
    let (_fixture, notes) = notes_under_test();
    for note in notes {
        let raw = std::fs::read_to_string(&note).unwrap();
        let mut buf = TextBuffer::from_file(&raw);
        let matches = find::find_matches(buf.text(), "the", opts);
        if matches.is_empty() {
            continue;
        }
        replaced += 1;
        let edits: Vec<(Range<usize>, String)> = matches
            .iter()
            .map(|m| {
                let with = find::replacement_for(buf.text(), m, &re, opts, "THE");
                (m.clone(), with)
            })
            .collect();
        let last_end = edits.last().map(|(r, _)| r.end).unwrap_or(0);
        let cursor = scoria_text::shifted(last_end, &edits);
        let len = buf.len();
        assert!(buf.edit_many(edits, cursor, None));
        check_invariants(&buf, &note, "replace all");
        assert_eq!(
            buf.len(),
            len,
            "a same-length replacement changed the size of {}",
            note.display()
        );
        assert_eq!(
            undo_all(&mut buf, &note),
            raw,
            "undo did not restore {} after replacing every match",
            note.display()
        );
    }
    assert!(replaced > 500, "only {replaced} corpus notes had a match");
}

// ----- the config files ----------------------------------------------------

/// The `.obsidian` sets in the repository: the corpus vault's, the docs
/// vault Scoria dogfoods and the demo vault's. All three were written by
/// Obsidian itself; the layouts nobody but a person or a plugin writes are
/// [`every_config_the_app_writes_keeps_its_bytes_in_any_layout`]'s.
fn config_dirs() -> Vec<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut dirs = vec![
        corpus_root().join(".obsidian"),
        repo.parent().unwrap().join("docs/scoria/.obsidian"),
        demo_root().join(".obsidian"),
    ];
    // The gate's real vault, when one is named: its `.obsidian` is the set a
    // person actually accumulated, which the repository's two cannot imitate
    // — files missing outright, an `appearance.json` that is a bare `{}`, no
    // trailing newline. A tree that is not a vault root simply has none.
    if let Some(root) = std::env::var_os("SCORIA_ROUNDTRIP_VAULT") {
        let dir = PathBuf::from(root).join(".obsidian");
        if dir.is_dir() {
            dirs.push(dir);
        }
    }
    dirs
}

/// A vault whose `.obsidian` is a copy of `dir`, so a write never touches
/// the repository.
fn vault_with_config(dir: &Path) -> (tempfile::TempDir, Vault) {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".obsidian");
    std::fs::create_dir_all(&dest).unwrap();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_file() {
            std::fs::copy(entry.path(), dest.join(entry.file_name())).unwrap();
        }
    }
    let vault = Vault::open(tmp.path()).unwrap();
    (tmp, vault)
}

/// Reads `name` as `T`, writes it straight back and compares the bytes.
/// Obsidian rewrites a config file whole on every change, so what Scoria
/// writes has to be what Obsidian wrote, down to the indentation and the
/// keys Scoria does not model (`#[serde(flatten)] extra`).
fn config_round_trips<T>(vault: &Vault, dir: &Path, name: &str) -> bool
where
    T: serde::de::DeserializeOwned + serde::Serialize,
{
    let path = dir.join(name);
    let Ok(before) = std::fs::read_to_string(&path) else {
        return false;
    };
    // A zero-byte config file holds nothing to keep, and reads as a missing
    // one (`Vault::read_config`); a vault can have one, so it is reported,
    // not failed.
    if is_blank_config(&before) {
        eprintln!("{} is empty; nothing to round-trip", path.display());
        return false;
    }
    let value: T = vault
        .read_config(name)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
        .unwrap_or_else(|| panic!("{} did not parse", path.display()));
    vault.write_config(name, &value).unwrap();
    let after = std::fs::read_to_string(vault.root().join(".obsidian").join(name)).unwrap();
    assert_eq!(
        after,
        before,
        "writing {} back changed its bytes",
        path.display()
    );
    true
}

fn is_blank_config(text: &str) -> bool {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .trim()
        .is_empty()
}

#[test]
fn every_config_file_is_written_back_byte_identical() {
    let mut checked = 0usize;
    for dir in config_dirs() {
        assert!(dir.is_dir(), "missing config set: {}", dir.display());
        let (_tmp, vault) = vault_with_config(&dir);
        let before = checked;
        checked += usize::from(config_round_trips::<AppConfig>(&vault, &dir, "app.json"));
        checked += usize::from(config_round_trips::<AppearanceConfig>(
            &vault,
            &dir,
            "appearance.json",
        ));
        checked += usize::from(config_round_trips::<CorePlugins>(
            &vault,
            &dir,
            "core-plugins.json",
        ));
        checked += usize::from(config_round_trips::<CommunityPlugins>(
            &vault,
            &dir,
            "community-plugins.json",
        ));
        checked += usize::from(config_round_trips::<GraphConfig>(
            &vault,
            &dir,
            "graph.json",
        ));
        checked += usize::from(config_round_trips::<Hotkeys>(&vault, &dir, "hotkeys.json"));
        checked += usize::from(config_round_trips::<PropertyTypes>(
            &vault,
            &dir,
            "types.json",
        ));
        // The per-plugin files. Obsidian does not create any of them until a
        // setting in that plugin is written, so no set here has one yet and
        // these contribute nothing — they are listed so a set that does have
        // one covers it, `switcher.json` above all: the app writes it.
        checked += usize::from(config_round_trips::<SwitcherConfig>(
            &vault,
            &dir,
            "switcher.json",
        ));
        checked += usize::from(config_round_trips::<CommandPaletteConfig>(
            &vault,
            &dir,
            "command-palette.json",
        ));
        checked += usize::from(config_round_trips::<TemplatesConfig>(
            &vault,
            &dir,
            "templates.json",
        ));
        checked += usize::from(config_round_trips::<DailyNotesConfig>(
            &vault,
            &dir,
            "daily-notes.json",
        ));
        // Every set has to contribute, or naming a vault proves nothing
        // about its own `.obsidian` -- unless the vault keeps none of the
        // modelled files at all (a vault with only `workspace.json`, which
        // Scoria does not model as a config type -- though it does write
        // it, see the note below), where there is nothing to prove and the
        // note round trips are the whole gate.
        let modelled = [
            "app.json",
            "appearance.json",
            "core-plugins.json",
            "community-plugins.json",
            "graph.json",
            "hotkeys.json",
            "types.json",
            "switcher.json",
            "command-palette.json",
            "templates.json",
            "daily-notes.json",
        ];
        if !modelled.iter().any(|name| {
            std::fs::read_to_string(dir.join(name)).is_ok_and(|text| !is_blank_config(&text))
        }) {
            eprintln!(
                "{} holds no modelled config file; nothing to round-trip",
                dir.display()
            );
            continue;
        }
        assert!(
            checked > before,
            "no config file round-tripped in {}",
            dir.display()
        );
    }
    // `workspace.json` is deliberately not here, but NOT because Scoria
    // leaves it alone: `Workspace::save_layout` writes it on the way out,
    // where Obsidian writes it too. What Scoria does not do is model it as a
    // config type -- the layout goes out as a `serde_json::Value` merged
    // into the file's own JSON, so every key it did not set keeps its bytes.
    // It is out of this round trip because there is no type to round trip,
    // and out of the gate's diffs because both apps rewrite it constantly.
    // Its bytes are held by
    // `every_workspace_json_is_written_back_byte_identical` below instead.
    //
    // The three repository sets hold twelve modelled files between them. No
    // set in the repository has a `hotkeys.json` or a `types.json`; those
    // two, and every per-plugin file, are covered in layouts of their own by
    // `every_config_the_app_writes_keeps_its_bytes_in_any_layout`.
    assert!(
        checked >= 12,
        "only {checked} config files were round-tripped"
    );
}

// ----- canvases --------------------------------------------------------------

/// Every `.canvas` under `dir`, dot-folders skipped.
fn collect_canvases(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                collect_canvases(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "canvas") {
            out.push(path);
        }
    }
}

/// Whether a `:` is followed by a space outside a string literal. Obsidian's
/// writer puts no space after a colon; every pretty-printer does. Scanning
/// rather than searching for `": "` keeps a label like `"Area: north"` out of
/// the answer.
fn padded_colon_outside_a_string(text: &str) -> bool {
    let bytes = text.as_bytes();
    let (mut in_string, mut escaped) = (false, false);
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == b':' && bytes.get(i + 1) == Some(&b' ') {
            return true;
        }
    }
    false
}

/// Obsidian's own layout: a tab-indented object with no trailing newline and
/// no padding after a colon. A canvas authored by anything else is rewritten
/// whole the first time Obsidian saves it, so there is nothing byte-level to
/// hold the writer to until then.
///
/// The first and last bytes alone do not separate the two, since a
/// pretty-printer also opens `{\n\t` and can end without a newline. Nor does
/// one-object-per-line: Obsidian expands an element that *nests* an object
/// over several lines (`scrambled.out.canvas` has one). The colon is what
/// tells them apart.
fn in_obsidians_layout(text: &str) -> bool {
    text.starts_with("{\n\t") && !text.ends_with('\n') && !padded_colon_outside_a_string(text)
}

/// The canvases Obsidian wrote back for files it had read in the CDP probe
/// runs are always here (what it writes for a canvas made in the app, or on
/// closing one unedited, is not a fixed point: see
/// `scoria-formats/tests/canvas_obsidian.rs`); a real vault's own are added
/// when `SCORIA_ROUNDTRIP_VAULT` names one. `api.out.canvas`, written before
/// it was ever read and so with its groups among the other nodes, holds the
/// one reordering a read makes.
#[test]
fn every_canvas_obsidian_saved_is_written_back_byte_identical() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let fixtures = repo.join("scoria-formats/tests/canvas");
    let mut canvases: Vec<PathBuf> = ["scrambled", "order", "noedges", "api"]
        .iter()
        .map(|n| fixtures.join(format!("{n}.out.canvas")))
        .collect();
    if let Some(root) = std::env::var_os("SCORIA_ROUNDTRIP_VAULT") {
        let mut extra = Vec::new();
        collect_canvases(Path::new(&root), &mut extra);
        extra.sort();
        canvases.extend(extra);
    }
    let (mut checked, mut authored_elsewhere, mut empty) = (0, Vec::new(), Vec::new());
    let mut normalized: Vec<String> = Vec::new();
    for path in &canvases {
        let before = std::fs::read_to_string(path).unwrap();
        // `canvas:new-file` writes a zero-byte file, and Obsidian puts JSON
        // in it only once the canvas holds something (see
        // [[Specification#Observed canvas write behavior]]), so an untouched
        // new canvas is a real vault state with nothing to round trip. It is
        // skipped rather than failed: a vault that holds one is not a vault
        // the writer has mangled.
        if before.trim().is_empty() {
            empty.push(path.display().to_string());
            continue;
        }
        let canvas = scoria_formats::canvas::Canvas::from_json(&before)
            .unwrap_or_else(|e| panic!("{} did not parse: {e}", path.display()));
        if !in_obsidians_layout(&before) {
            authored_elsewhere.push(path.display().to_string());
            continue;
        }
        let once = canvas.to_json();
        if once != before {
            // A node Obsidian made *in the app* is not a fixed point: on the
            // next edited save Obsidian itself moves the geometry after
            // `type` and the type's own keys, so `id, x, y, width, height,
            // type, text, color` becomes `id, type, text, x, y, width,
            // height, color`
            // (`scoria-formats/tests/canvas_obsidian.rs::a_node_made_in_the_app_is_reordered_once_read_back`,
            // observed on the gate vault's own canvas on 2026-10-18).
            // `in_obsidians_layout` cannot see this: it reads the formatting,
            // not the key order. So a real vault holding an app-made canvas
            // would fail a byte-identity assertion that Obsidian would fail
            // too. What must hold instead, and is strictly more than nothing:
            //
            //   - the rewrite only moves keys, never a value, and
            //   - it happens once -- the second pass is a fixed point.
            //
            // The other move is the nodes': Obsidian reads a file's groups
            // first (`scoria-formats::canvas`), so a canvas written with a
            // group after other nodes -- by a plugin, a script, or the API
            // before the file was ever read (`api.out.canvas`) -- comes back
            // with its groups at the front, in their order, and the rest in
            // theirs. That is the only reordering allowed.
            let mut a: serde_json::Value = serde_json::from_str(&before).unwrap();
            if let Some(nodes) = a.get_mut("nodes").and_then(|n| n.as_array_mut()) {
                let (mut groups, rest): (Vec<_>, Vec<_>) = std::mem::take(nodes)
                    .into_iter()
                    .partition(|n| n.get("type").and_then(|t| t.as_str()) == Some("group"));
                groups.extend(rest);
                *nodes = groups;
            }
            let b: serde_json::Value = serde_json::from_str(&once).unwrap();
            assert_eq!(
                a,
                b,
                "writing {} back changed more than its key order",
                path.display()
            );
            let twice = scoria_formats::canvas::Canvas::from_json(&once)
                .unwrap_or_else(|e| panic!("{} did not re-parse: {e}", path.display()))
                .to_json();
            assert_eq!(
                twice,
                once,
                "{} did not settle after one normalization",
                path.display()
            );
            normalized.push(path.display().to_string());
            continue;
        }
        checked += 1;
    }
    if !normalized.is_empty() {
        eprintln!(
            "{} canvases reordered once, the way Obsidian reorders a node it made itself: {}",
            normalized.len(),
            normalized.join(", ")
        );
    }
    if !authored_elsewhere.is_empty() {
        eprintln!(
            "{} canvases not in Obsidian's layout, which Obsidian itself would rewrite: {}",
            authored_elsewhere.len(),
            authored_elsewhere.join(", ")
        );
    }
    if !empty.is_empty() {
        eprintln!(
            "{} empty canvases, which is what a new one is until its first edit: {}",
            empty.len(),
            empty.join(", ")
        );
    }
    assert!(checked >= 3, "only {checked} canvases were round-tripped");
}

/// `workspace.json`, which has no config type to round trip and so was not
/// round-tripped at all.
///
/// The exclusion above is about the *typed* round trip: `Workspace::save_layout`
/// builds the layout as a `serde_json::Value` and hands it to
/// `Vault::write_config`, so there is no `WorkspaceConfig` for
/// [`config_round_trips`] to name. What that left is a file both apps rewrite
/// on every session with nothing holding Scoria's writer to Obsidian's bytes —
/// the one file the gate never checked (see [[Writer gate run]], day 1).
///
/// The half that can be held without gpui is the half `scoria-vault` owns, and
/// it is the half with the bytes in it: the file's own JSON, written straight
/// back, is the same bytes. That covers the merge and the formatter — the
/// two-space indent, the key order, the empty containers, a byte order mark,
/// the missing trailing newline, and how a number is spelled: a dock width
/// respelled `315.19744110107420` or `3.151974411010742e2` fails here, because
/// `serde_json` re-renders both, which is what would catch Obsidian writing a
/// number this writer does not reproduce. What it does not cover is whether
/// the *layout* Scoria computes is the layout Obsidian would compute, which
/// needs the app and belongs with the tab-group tests.
///
/// The fixture is frozen in `scoria-vault/tests/config/` because every vault in
/// the repository gitignores its own `workspace.json` as live per-user state;
/// `crates/scoria-vault/tests/config/README.md` records where it came from and
/// why it must stay a file Obsidian wrote. Any `workspace.json` the config sets
/// happen to have on a developer's machine is round-tripped as well, the gate
/// vault's included.
#[test]
fn every_workspace_json_is_written_back_byte_identical() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let fixture = repo.join("scoria-vault/tests/config");
    let (_tmp, vault) = vault_with_config(&fixture);
    assert!(
        config_round_trips::<serde_json::Value>(&vault, &fixture, "workspace.obsidian.json"),
        "the frozen fixture is missing: {}",
        fixture.display()
    );
    let mut checked = 1;

    // Whatever the live sets have, which on a developer's machine is the docs
    // vault's, the corpus vault's and -- when `SCORIA_ROUNDTRIP_VAULT` names
    // one -- the gate vault's. All three are gitignored, so none is here on a
    // clean checkout and the fixture above is what makes this test run at all.
    for dir in config_dirs() {
        let (_tmp, vault) = vault_with_config(&dir);
        checked += usize::from(config_round_trips::<serde_json::Value>(
            &vault,
            &dir,
            "workspace.json",
        ));
    }
    assert!(checked >= 1, "no workspace.json was round-tripped");
}

/// Obsidian's canonical form for a `.base`, told apart from a hand-written one
/// without asking the writer — which would make this test agree with itself.
///
/// A base is canonicalized rather than preserved
/// ([[Specification#Observed Bases write behavior, Obsidian 1.14.5 (installer build 1.13.7)]]),
/// so everything a person types that Obsidian strips is a tell: a comment, a
/// CRLF, a byte order mark, a flow collection, a missing or doubled trailing
/// newline, or an indent that is not a multiple of two.
fn in_obsidians_base_form(text: &str) -> bool {
    if text.is_empty() || text.starts_with('\u{feff}') || text.contains('\r') {
        return false;
    }
    if !text.ends_with('\n') || text.ends_with("\n\n") {
        return false;
    }
    text.lines().all(|line| {
        let indent = line.len() - line.trim_start().len();
        let body = line.trim_start();
        indent % 2 == 0 && !body.starts_with('#') && !body.contains(": [") && !body.contains(": {")
    })
}

/// The bases Obsidian wrote back in the CDP probe run are always here; a real
/// vault's own are added when `SCORIA_ROUNDTRIP_VAULT` names one. No vault on
/// this machine has a `.base` yet, so today the fixtures are the whole corpus
/// — which is why the floor below is what it is.
#[test]
fn every_base_obsidian_saved_is_written_back_byte_identical() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let fixtures = repo.join("scoria-formats/tests/base");
    let mut bases: Vec<PathBuf> = [
        "scrambled",
        "minimal",
        "layouts",
        "edited",
        "default-view",
        "broken-filter",
        "broken-formula",
        "broken-summary",
        "layout-change",
    ]
    .iter()
    .map(|n| fixtures.join(format!("{n}.out.base")))
    .collect();
    if let Some(root) = std::env::var_os("SCORIA_ROUNDTRIP_VAULT") {
        let mut extra = Vec::new();
        collect_bases(Path::new(&root), &mut extra);
        extra.sort();
        bases.extend(extra);
    }
    let (mut checked, mut authored_elsewhere, mut empty) = (0, Vec::new(), Vec::new());
    for path in &bases {
        let before = std::fs::read_to_string(path).unwrap();
        // `bases:new-file` writes a zero-byte file, and Obsidian puts YAML in
        // it only once the base is opened and given its default view, so an
        // untouched new base is a real vault state with nothing to round trip.
        if before.trim().is_empty() {
            empty.push(path.display().to_string());
            continue;
        }
        let base = scoria_formats::base::Base::from_yaml(&before)
            .unwrap_or_else(|e| panic!("{} did not parse: {e}", path.display()));
        if !in_obsidians_base_form(&before) {
            authored_elsewhere.push(path.display().to_string());
            continue;
        }
        assert_eq!(
            base.to_yaml(),
            before,
            "writing {} back changed its bytes",
            path.display()
        );
        checked += 1;
    }
    if !authored_elsewhere.is_empty() {
        eprintln!(
            "{} bases not in Obsidian's form, which Obsidian itself would rewrite: {}",
            authored_elsewhere.len(),
            authored_elsewhere.join(", ")
        );
    }
    if !empty.is_empty() {
        eprintln!(
            "{} empty bases, which is what a new one is until it is opened: {}",
            empty.len(),
            empty.join(", ")
        );
    }
    assert!(checked >= 9, "only {checked} bases were round-tripped");
}

fn collect_bases(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                collect_bases(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "base") {
            out.push(path);
        }
    }
}

// ----- the config files, in every layout -----------------------------------

/// How the app writes one `.obsidian` file: the read it starts from, what it
/// does to the value before writing (`with_snap_keys`, `seed_defaults`), and
/// which of the two writers it calls.
type ConfigWriter = fn(&Vault) -> Result<(), scoria_vault::VaultError>;

/// One entry per file the app writes (`VaultState::apply_setting`, the
/// property type menu, the graph view, bookmarks, saved layouts, the pinned
/// commands and `workspace.json`).
/// Each body puts unknown keys first and in the middle, the known ones out of
/// the order the types declare them, nested unknown keys, and every JSON type.
fn config_writers() -> Vec<(&'static str, ConfigWriter, serde_json::Value)> {
    use serde_json::json;
    vec![
        (
            "app.json",
            |v| v.write_config("app.json", &v.app_config()?),
            json!({"zUnknownFirst": {"nested": [1, "two", null, true]}, "vimMode": false,
                   "attachmentFolderPath": "./", "showLineNumber": true,
                   "pdfExportSettings": {"futureOption": 3, "pageSize": "A4"},
                   "userIgnoreFilters": null, "newLinkFormat": "relative"}),
        ),
        (
            "appearance.json",
            |v| v.write_config("appearance.json", &v.appearance_config()?),
            json!({"pluginTheme": "x", "accentColor": "", "theme": "obsidian", "cssTheme": "",
                   "baseFontSize": 16, "enabledCssSnippets": ["b", "a"]}),
        ),
        (
            "switcher.json",
            |v| v.write_config("switcher.json", &v.switcher_config()?),
            json!({"later": 1, "showAllFileTypes": false, "showExistingOnly": true,
                   "showAttachments": true}),
        ),
        (
            "daily-notes.json",
            |v| v.write_config("daily-notes.json", &v.daily_notes_config()?),
            json!({"autorun": true, "template": "T", "folder": "Journal", "format": "YYYY/MM/DD"}),
        ),
        (
            "templates.json",
            |v| v.write_config("templates.json", &v.templates_config()?),
            json!({"x": [], "timeFormat": "HH:mm", "folder": "Templates", "dateFormat": ""}),
        ),
        (
            "backlink.json",
            |v| v.write_config("backlink.json", &v.backlink_config()?),
            json!({"sortOrder": "alphabetical", "backlinkInDocument": true}),
        ),
        (
            "canvas.json",
            // `apply_setting` adds both snap keys to every write, as
            // Obsidian does; a file that has them is unchanged by that.
            |v| v.write_config("canvas.json", &v.canvas_config()?.with_snap_keys()),
            json!({"unknown": {}, "snapToGrid": false, "snapToObjects": true,
                   "defaultWheelBehavior": "zoom", "zoomBreakpoint": 0.6}),
        ),
        (
            "page-preview.json",
            |v| v.write_config("page-preview.json", &v.page_preview_config()?),
            json!({"hover": 1, "graph": true, "editor": false}),
        ),
        (
            "note-composer.json",
            |v| v.write_config("note-composer.json", &v.note_composer_config()?),
            json!({"x": "y", "template": "", "askBeforeMerging": false, "replacementText": "embed"}),
        ),
        (
            "zk-prefixer.json",
            |v| v.write_config("zk-prefixer.json", &v.zk_prefixer_config()?),
            json!({"q": 2, "format": "YYYYMMDDHHmm", "folder": "Inbox", "template": ""}),
        ),
        (
            "file-recovery.json",
            |v| v.write_config("file-recovery.json", &v.file_recovery_config()?),
            json!({"z": true, "keepDays": 7, "intervalMinutes": 5}),
        ),
        (
            "webviewer.json",
            |v| v.write_config("webviewer.json", &v.webviewer_config()?),
            json!({"k": [1], "searchEngine": "duckduckgo", "openExternalURLs": true,
                   "enableAdblocking": false}),
        ),
        (
            "core-plugins.json",
            |v| match v.core_plugins()? {
                Some(config) => v.write_config("core-plugins.json", &config),
                None => Ok(()),
            },
            json!({"file-explorer": true, "zzz-future-plugin": false, "global-search": true,
                   "graph": false}),
        ),
        (
            "community-plugins.json",
            |v| v.write_config("community-plugins.json", &v.community_plugins()?),
            json!(["dataview", "obsidian-git"]),
        ),
        (
            "types.json",
            // Both of the app's writes seed the defaults first.
            |v| {
                let mut types = v.property_types()?;
                types.seed_defaults();
                v.write_config("types.json", &types)?;
                v.replace_config("types.json", &types)
            },
            json!({"later": 1, "types": {"due": "date", "aliases": "aliases",
                   "cssclasses": "multitext", "tags": "tags"}}),
        ),
        (
            "graph.json",
            |v| v.write_config("graph.json", &v.graph_config()?),
            json!({"collapse-filter": true, "search": "",
                   "colorGroups": [{"query": "tag:#a", "color": {"a": 1, "rgb": 14701138},
                                    "future": 1}],
                   "scale": 0.5, "centerStrength": 0.518713248970312, "close": false}),
        ),
        (
            "command-palette.json",
            // As the Command palette tab writes it.
            |v| v.write_command_palette(&v.command_palette_config()?),
            json!({"futureKey": {"nested": [1, 2.5, "x"]},
                   "pinned": ["editor:toggle-bold", "command-palette:open"], "zzz": null}),
        ),
        (
            "hotkeys.json",
            // Whole, as the Hotkeys tab writes it.
            |v| v.replace_config("hotkeys.json", &v.hotkeys()?),
            json!({"editor:toggle-bold": [{"modifiers": ["Mod"], "key": "B"}],
                   "app:go-back": [],
                   "command-palette:open": [{"key": "P", "modifiers": ["Mod", "Shift"]}]}),
        ),
        (
            "bookmarks.json",
            |v| v.write_bookmarks(&v.bookmarks()?),
            json!({"items": [{"type": "file", "ctime": 1760000000000_u64, "path": "Bom.md",
                              "future": true},
                             {"type": "group", "ctime": 1760000000001_u64, "title": "G",
                              "items": []}],
                   "zzz": 1}),
        ),
        (
            "workspaces.json",
            |v| match v.workspaces()? {
                Some(file) => v.write_workspaces(&file),
                None => Ok(()),
            },
            json!({"workspaces": {"Writing": {"main": {"id": "a", "type": "split"},
                                              "active": "a", "mtime": "2026-12-11T10:00:00+13:00"}},
                   "active": "Writing", "zzz": []}),
        ),
        (
            "workspace.json",
            // `save_layout` merges its layout into the file's own JSON and
            // writes that whole; with nothing changed, that is the file.
            |v| match v.workspace_json()? {
                Some(value) => v.replace_config("workspace.json", &value),
                None => Ok(()),
            },
            json!({"main": {"id": "a", "type": "split", "children": []}, "left": {"collapsed": true},
                   "active": "a", "lastOpenFiles": ["Bom.md"]}),
        ),
    ]
}

/// `value` laid out the ways a hand-edited, synced or plugin-written file is:
/// Obsidian's own two spaces without a final newline, four spaces with one,
/// tabs, one line, CRLF, a byte order mark, and the odd ones all at once.
fn layouts(value: &serde_json::Value) -> Vec<(&'static str, String)> {
    use serde::Serialize;
    let indented = |indent: &[u8]| {
        let mut out = Vec::new();
        let fmt = serde_json::ser::PrettyFormatter::with_indent(indent);
        let mut ser = serde_json::Serializer::with_formatter(&mut out, fmt);
        value.serialize(&mut ser).unwrap();
        String::from_utf8(out).unwrap()
    };
    let two = indented(b"  ");
    let tabs = indented(b"\t");
    let line = serde_json::to_string(value).unwrap();
    vec![
        ("two spaces", two.clone()),
        ("four spaces and a final newline", indented(b"    ") + "\n"),
        ("tabs", tabs.clone()),
        ("one line", line.clone()),
        (
            "one line, spaced",
            line.replace(':', ": ").replace(',', ", "),
        ),
        ("CRLF", two.replace('\n', "\r\n") + "\r\n"),
        ("a byte order mark", format!("\u{feff}{two}")),
        (
            "a mark, CRLF, tabs and a final newline",
            format!("\u{feff}{}\r\n", tabs.replace('\n', "\r\n")),
        ),
    ]
}

/// Every config file the app writes, in every layout above, read the way the
/// app reads it and written straight back through the writer the app uses,
/// is the same bytes. Obsidian writes these files with two spaces and no
/// final newline, but a vault synced from elsewhere, edited by hand or
/// written by a plugin need not be, and a write that changes nothing has no
/// business reformatting it.
#[test]
fn every_config_the_app_writes_keeps_its_bytes_in_any_layout() {
    let mut checked = 0;
    for (name, write, value) in config_writers() {
        for (layout, text) in layouts(&value) {
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join(".obsidian").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
            let vault = Vault::open(tmp.path()).unwrap();
            write(&vault).unwrap_or_else(|e| panic!("{name} in {layout}: {e}"));
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                text,
                "writing {name} back unchanged rewrote it ({layout})"
            );
            checked += 1;
        }
    }
    assert!(checked > 150, "only {checked} config files were checked");
}

/// What a JSON parser forgets and a writer cannot put back: a number's
/// spelling, an escaped character, an escaped slash. Obsidian never writes
/// them, so only a file from elsewhere has them, and only a write that
/// leaves an unchanged file alone keeps them.
#[test]
fn a_config_file_spelled_unusually_is_not_respelled() {
    let text = "{\n  \"pinned\": [\"editor:toggle-bold\"],\n  \"weight\": 2.50,\n  \"big\": 1E3,\n  \"neg\": -0,\n  \"name\": \"caf\\u00e9\",\n  \"url\": \"https:\\/\\/example.com\"\n}";
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(".obsidian/command-palette.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    let vault = Vault::open(tmp.path()).unwrap();
    let palette = vault.command_palette_config().unwrap();
    assert_eq!(palette.pinned, ["editor:toggle-bold"]);
    vault
        .write_config("command-palette.json", &palette)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// A real change to `command-palette.json` keeps the file's unknown keys
/// where they were and its byte order mark, and changes only the pinned
/// list. The layout is Obsidian's after it, as it would be after Obsidian's
/// own write.
#[test]
fn pinning_a_command_keeps_the_palette_files_other_keys_and_mark() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(".obsidian/command-palette.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "\u{feff}{\r\n    \"first\": {\"nested\": true},\r\n    \"pinned\": [\"a:b\"],\r\n    \"last\": 1\r\n}\r\n",
    )
    .unwrap();
    let vault = Vault::open(tmp.path()).unwrap();
    let mut palette = vault.command_palette_config().unwrap();
    palette.pinned.push("c:d".into());
    vault
        .write_config("command-palette.json", &palette)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\u{feff}{\n  \"first\": {\n    \"nested\": true\n  },\n  \"pinned\": [\n    \"a:b\",\n    \"c:d\"\n  ],\n  \"last\": 1\n}"
    );
}

/// `hotkeys.json` is written whole, so a key inside one binding that the
/// type did not keep would be lost the first time any other binding changed.
#[test]
fn a_hotkey_change_keeps_unknown_keys_in_the_other_bindings() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(".obsidian/hotkeys.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "{\n  \"editor:toggle-bold\": [\n    {\n      \"modifiers\": [\n        \"Mod\"\n      ],\n      \"key\": \"B\",\n      \"future\": 1\n    }\n  ]\n}",
    )
    .unwrap();
    let vault = Vault::open(tmp.path()).unwrap();
    let mut hotkeys = vault.hotkeys().unwrap();
    hotkeys.insert("app:go-back".into(), Vec::new());
    vault.replace_config("hotkeys.json", &hotkeys).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\n  \"editor:toggle-bold\": [\n    {\n      \"modifiers\": [\n        \"Mod\"\n      ],\n      \"key\": \"B\",\n      \"future\": 1\n    }\n  ],\n  \"app:go-back\": []\n}"
    );
}

/// `graph.json`'s color groups are an array, which the merge replaces whole
/// when one group changes; a key inside a group's `color` the type did not
/// keep would go with it.
#[test]
fn a_color_group_change_keeps_unknown_keys_in_the_other_groups() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(".obsidian/graph.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "{\n  \"colorGroups\": [\n    {\n      \"query\": \"a\",\n      \"color\": {\n        \"a\": 1,\n        \"rgb\": 1,\n        \"future\": 2\n      }\n    }\n  ]\n}",
    )
    .unwrap();
    let vault = Vault::open(tmp.path()).unwrap();
    let mut graph = vault.graph_config().unwrap();
    graph.color_groups.push(graph.color_groups[0].clone());
    graph.color_groups[1].query = "b".into();
    vault.write_config("graph.json", &graph).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written.matches("\"future\": 2").count(), 2, "{written}");
}

// ----- links to missing files ----------------------------------------------

type Files = std::collections::BTreeMap<String, Vec<u8>>;

/// The app's rename path (`VaultState::rename`) without the window: the vault
/// moves the file, the cache plans the rewrites from the texts it indexed
/// (the raw file contents, mark and CRLF included) and each rewrite is
/// written over the file it was planned from. Returns every file's bytes
/// after, by vault path.
fn rename_in(root: &Path, from: &str, to: &str, format: LinkFormat) -> Files {
    let mut vault = Vault::open(root).unwrap();
    let texts: std::collections::HashMap<String, String> = vault
        .markdown_files()
        .map(|f| {
            let text = std::fs::read_to_string(root.join(&f.path)).unwrap();
            (f.path.clone(), text)
        })
        .collect();
    let cache = MetadataCache::new(
        vault.link_resolver(),
        texts.iter().map(|(p, t)| (p.clone(), index_markdown(t))),
    );
    let moved = vault.rename(from, to).unwrap();
    for rw in cache.plan_rename_rewrites(&moved, format, &|p| texts.get(p).cloned()) {
        let path = root.join(&rw.new_path);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            texts[&rw.old_path],
            "planned from stale text"
        );
        scoria_vault::write_no_follow(&path, rw.text.as_bytes()).unwrap();
    }
    all_files(root)
}

/// Every file under `root` by vault path, with its bytes.
fn all_files(root: &Path) -> Files {
    fn walk(root: &Path, dir: &Path, out: &mut Files) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(rel.replace('\\', "/"), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Files::new();
    walk(root, root, &mut out);
    out
}

fn text_of(files: &Files, path: &str) -> String {
    String::from_utf8(files[path].clone()).unwrap()
}

/// Renaming a note rewrites the links that resolved to it and nothing else:
/// a link or embed to a file that does not exist keeps its bytes, even one
/// whose name shares the renamed note's stem, and a note the rename does not
/// concern is not written at all. In a CRLF note with a mark, the rewritten
/// links are the only bytes that move.
#[test]
fn renaming_a_neighbour_leaves_links_to_missing_files_alone() {
    for format in [
        LinkFormat::Shortest,
        LinkFormat::Relative,
        LinkFormat::Absolute,
    ] {
        let tmp = fixture_vault();
        let before = all_files(tmp.path());
        let moved_to = "Moved/Neighbour renamed.md";
        let after = rename_in(tmp.path(), "Neighbour.md", moved_to, format);
        let (link, md) = match format {
            LinkFormat::Shortest => ("Neighbour renamed", "Neighbour%20renamed.md"),
            _ => ("Moved/Neighbour renamed", "Moved/Neighbour%20renamed.md"),
        };
        for path in after.keys() {
            if path == moved_to {
                assert_eq!(
                    after[path], before["Neighbour.md"],
                    "the moved note changed"
                );
                continue;
            }
            // Exactly the links that resolved to the neighbour change; the
            // mark, the endings and every missing link stay as they were.
            let want = text_of(&before, path)
                .replace("[[Neighbour]]", &format!("[[{link}]]"))
                .replace("[[Neighbour#", &format!("[[{link}#"))
                .replace("](Neighbour.md)", &format!("]({md})"));
            assert_eq!(
                text_of(&after, path),
                want,
                "{path} after a {format:?} rename"
            );
        }
        assert!(!after.contains_key("Neighbour.md"));
        assert_eq!(after.len(), before.len());
    }
}

/// A note of nothing but links to missing files, moved into a folder: each
/// link was unresolved before and is unresolved after, so not one is
/// rewritten -- not even a relative one, whose meaning the move changes,
/// because a rename only follows links that resolved.
#[test]
fn moving_a_note_of_missing_links_rewrites_none_of_them() {
    for format in [
        LinkFormat::Shortest,
        LinkFormat::Relative,
        LinkFormat::Absolute,
    ] {
        let tmp = fixture_vault();
        let only_missing: String = LINKS_TO_MISSING
            .lines()
            .filter(|l| !l.contains("Neighbour"))
            .map(|l| format!("{l}\r\n"))
            .collect();
        let only_missing = format!("\u{feff}{only_missing}");
        std::fs::write(tmp.path().join("Only missing.md"), &only_missing).unwrap();
        let before = all_files(tmp.path());
        let moved_to = "Deep/Er/Only missing.md";
        let after = rename_in(tmp.path(), "Only missing.md", moved_to, format);
        assert_eq!(
            text_of(&after, moved_to),
            only_missing,
            "a {format:?} move rewrote a missing link"
        );
        for (path, bytes) in &after {
            if path != moved_to {
                assert_eq!(bytes, &before[path], "{path} was written by a move");
            }
        }
    }
}

/// A rename onto the name a missing link already uses: only the links that
/// resolved before are rewritten, so the formerly missing link keeps its
/// bytes and simply starts to resolve.
#[test]
fn renaming_onto_a_missing_links_name_rewrites_only_the_old_links() {
    let tmp = fixture_vault();
    let before = all_files(tmp.path());
    let after = rename_in(
        tmp.path(),
        "Neighbour.md",
        "Nowhere.md",
        LinkFormat::Shortest,
    );
    for path in ["Links to missing.md", "Links to missing crlf.md"] {
        let want = text_of(&before, path)
            .replace("[[Neighbour]]", "[[Nowhere]]")
            .replace("[[Neighbour#", "[[Nowhere#")
            .replace("](Neighbour.md)", "](Nowhere.md)");
        assert_eq!(text_of(&after, path), want, "{path}");
    }
}

// ----- frontmatter in odd YAML ---------------------------------------------

/// Where `before` and `after` differ, as one run in each: the bytes between
/// their common prefix and their common suffix.
fn one_change(before: &str, after: &str) -> (Range<usize>, Range<usize>) {
    let prefix = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = before[prefix..]
        .bytes()
        .rev()
        .zip(after[prefix..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (prefix..before.len() - suffix, prefix..after.len() - suffix)
}

/// The line of `text` holding byte `at`, without its ending.
fn line_at(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    text[start..end].trim_end_matches('\r')
}

/// A property write into a block only a person would write -- comments,
/// both quotings, flow and block collections, block scalars, an anchor and
/// its alias, keys no type models -- through both of the app's paths: the
/// editor's (the buffer, endings and mark taken off and put back) and the one
/// that writes a note that is not open (`properties::plan` over the file's
/// own bytes). The two agree, each change is one run of bytes starting on
/// the changed key's line, the YAML around it keeps its bytes, and the file
/// keeps its endings and mark.
#[test]
fn a_property_write_into_odd_yaml_changes_only_its_own_lines() {
    let set = |key: &str, value: Value| Change::Set {
        key: key.into(),
        value,
    };
    let changes = [
        (
            "a new key",
            set("scoria-new", Value::Text("v".into())),
            None,
        ),
        (
            "an existing key",
            set("title", Value::Text("Retitled".into())),
            Some("title:"),
        ),
        (
            "a flow list",
            set("tags", Value::List(vec!["one".into(), "four".into()])),
            Some("tags:"),
        ),
        (
            "a removal",
            Change::Remove {
                key: "nothing".into(),
            },
            Some("nothing:"),
        ),
        (
            "a rename",
            Change::Rename {
                from: "hex".into(),
                to: "hexadecimal".into(),
            },
            Some("hex:"),
        ),
    ];
    let kept = [
        "# a comment before the first key",
        "# a trailing comment",
        "'single quoted key': single",
        "\"double quoted key\": \"double\"",
        "&shared value",
        "*shared",
        "  after a blank line",
        "  flow: {x: 1, y: [2, 3]}",
        "folded: >-",
    ];
    let notes = fixture_notes();
    let odd: Vec<_> = notes
        .iter()
        .filter(|(n, _)| n.starts_with("Odd yaml"))
        .collect();
    assert_eq!(odd.len(), 2);
    for (name, raw) in odd {
        for (what, change, line) in &changes {
            // The editor's path.
            let mut buf = TextBuffer::from_file(raw);
            assert!(
                commit_properties(&mut buf, std::slice::from_ref(change)),
                "{what} wrote nothing in {name}"
            );
            let edited = buf.file_contents();
            // The path for a note that is not open.
            let block = note_properties(raw).expect("the block parses");
            let edits = props::plan(raw, &block, std::slice::from_ref(change))
                .unwrap_or_else(|| panic!("{what} planned nothing in {name}"));
            let on_disk = props::apply(raw, &edits);
            assert_eq!(
                edited, on_disk,
                "the two paths disagree on {what} in {name}"
            );
            let (old, new) = one_change(raw, &on_disk);
            let changed = &on_disk[new];
            match line {
                Some(line) => assert!(
                    line_at(raw, old.start).starts_with(line),
                    "{what} in {name} started on {:?}: {changed:?}",
                    line_at(raw, old.start)
                ),
                None => assert!(
                    old.is_empty(),
                    "{what} in {name} replaced {:?}",
                    &raw[old.clone()]
                ),
            }
            for kept in kept {
                assert!(
                    !raw[old.clone()].contains(kept) && on_disk.contains(kept),
                    "{what} in {name} touched {kept:?}: {changed:?}"
                );
            }
            assert_eq!(raw.starts_with('\u{feff}'), on_disk.starts_with('\u{feff}'));
            if raw.contains("\r\n") {
                assert_eq!(
                    on_disk.matches('\n').count(),
                    on_disk.matches("\r\n").count(),
                    "{what} left a bare newline in {name}: {changed:?}"
                );
            }
            assert_eq!(undo_all(&mut buf, Path::new(name)), *raw);
        }
    }
}

// ----- the shapes real editors leave ---------------------------------------

/// One note of `tests/real-shapes`: the notes a person's editor leaves in a
/// vault and Obsidian's own writer never does, committed byte for byte
/// (`tests/real-shapes/build.sh` spells every one of them out, and
/// `.gitattributes` keeps a checkout from converting an ending). The length
/// and checksum are the file's; the counts are what makes it the shape it is.
struct Shape {
    name: &'static str,
    len: usize,
    /// FNV-1a, 64 bits, over the file's bytes.
    sum: u64,
    bom: bool,
    /// Lines ending `\r\n`, lines ending in a bare `\n`, and carriage
    /// returns that end no line.
    crlf: usize,
    lf: usize,
    lone_cr: usize,
    /// Whether the last line has an ending.
    ended: bool,
}

#[allow(clippy::too_many_arguments)]
const fn shape(
    name: &'static str,
    len: usize,
    sum: u64,
    bom: bool,
    crlf: usize,
    lf: usize,
    lone_cr: usize,
    ended: bool,
) -> Shape {
    Shape {
        name,
        len,
        sum,
        bom,
        crlf,
        lf,
        lone_cr,
        ended,
    }
}

const REAL_SHAPES: &[Shape] = &[
    // A mark before a properties block in a Unix file.
    shape(
        "Bom before frontmatter.md",
        84,
        0x86eb_d78f_997c_6931,
        true,
        0,
        7,
        0,
        true,
    ),
    // Carriage returns for endings and not one `\n`.
    shape(
        "Classic Mac.md",
        61,
        0xb457_7798_6afb_f61a,
        false,
        0,
        0,
        4,
        false,
    ),
    // CRLF without a mark: in a properties block, a table, a fenced block
    // and a callout.
    shape(
        "Crlf blocks.md",
        390,
        0x4daa_82ab_d7df_3e7d,
        false,
        27,
        0,
        0,
        true,
    ),
    // Mark, CRLF, no final ending, and links to a note that exists, to the
    // same note by another case, and to files that are not there.
    shape("Hub.md", 753, 0xa611_bfe3_c5f3_78d2, true, 27, 0, 0, false),
    // Terminal output pasted with its carriage returns, in a CRLF file and
    // in a Unix one.
    shape(
        "Lone cr crlf.md",
        97,
        0xf01a_47f0_75bc_1ec4,
        false,
        7,
        0,
        1,
        true,
    ),
    shape(
        "Lone cr.md",
        150,
        0x03aa_daf5_8ef2_3351,
        false,
        0,
        14,
        2,
        true,
    ),
    // A CRLF note a script appended LF lines to.
    shape(
        "Mixed appended.md",
        193,
        0xf014_8034_b414_0b9e,
        false,
        11,
        2,
        0,
        true,
    ),
    // A Unix note with a CRLF block pasted into its middle.
    shape(
        "Mixed pasted.md",
        292,
        0x7be5_dec8_12ff_4bf1,
        false,
        9,
        15,
        0,
        true,
    ),
    // Windows Notepad's "UTF-8 with BOM", opening with a properties block.
    shape(
        "Notepad frontmatter.md",
        211,
        0x31b0_b598_5fb7_933e,
        true,
        14,
        0,
        0,
        true,
    ),
    // The same, with nothing after the line the caret was left on.
    shape(
        "Notepad.md",
        224,
        0xe4aa_eaa9_9687_bd5f,
        true,
        13,
        0,
        0,
        false,
    ),
    shape(
        "Sub/Deep.md",
        200,
        0xdf99_b74c_dc1c_8c9c,
        false,
        1,
        3,
        0,
        true,
    ),
    shape("Target.md", 43, 0x07da_5939_96ce_9d0a, false, 0, 5, 0, true),
    // No ending after a fence's closing line, a table row and a task.
    shape(
        "Unended fence.md",
        35,
        0xb422_f563_f4a8_dfcb,
        false,
        0,
        4,
        0,
        false,
    ),
    shape(
        "Unended table.md",
        62,
        0x2f12_0284_8c48_6b48,
        false,
        4,
        0,
        0,
        false,
    ),
    shape(
        "Unended task.md",
        56,
        0x7fff_df83_762f_42a5,
        false,
        0,
        3,
        0,
        false,
    ),
];

fn real_shapes_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/real-shapes")
}

fn real_shape(name: &str) -> String {
    let path = real_shapes_root().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A copy of the real shapes in a temporary folder, for what moves files.
fn real_shapes_vault() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for shape in REAL_SHAPES {
        let to = tmp.path().join(shape.name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(real_shapes_root().join(shape.name), to).unwrap();
    }
    tmp
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// `raw` as the buffer holds it: the mark off and every CRLF a `\n`.
fn unix(raw: &str) -> String {
    raw.strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .replace("\r\n", "\n")
}

/// What an edited save writes for `text`, said from the specification rather
/// than through the writer: the mark back when `raw` had one, and on every
/// line the ending most of `raw`'s lines have. For a file of one ending that
/// is the file's own bytes around the edit; for a mixed one it is the
/// recorded decision ("Scoria writes the dominant ending on every line once a
/// file is edited"), where Obsidian's editor makes every line `\n`.
fn refiled(raw: &str, text: &str) -> String {
    let crlf = raw.matches("\r\n").count();
    let lf = raw.matches('\n').count() - crlf;
    let body = if crlf > lf {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    };
    match raw.starts_with('\u{feff}') {
        true => format!("\u{feff}{body}"),
        false => body,
    }
}

/// The fixtures are the bytes their editors wrote. A note changed by hand, or
/// a checkout that converted an ending, would leave every test below passing
/// over a shape it no longer has.
#[test]
fn the_real_shapes_are_the_bytes_their_editors_wrote() {
    let mut on_disk = Vec::new();
    collect(&real_shapes_root(), &mut on_disk);
    assert_eq!(
        on_disk.len(),
        REAL_SHAPES.len(),
        "a note in tests/real-shapes that the list does not name, or the other way round"
    );
    for shape in REAL_SHAPES {
        let name = shape.name;
        let bytes = std::fs::read(real_shapes_root().join(name)).unwrap();
        let raw = String::from_utf8(bytes.clone()).unwrap();
        let crlf = raw.matches("\r\n").count();
        assert_eq!(raw.starts_with('\u{feff}'), shape.bom, "{name}: mark");
        assert_eq!(crlf, shape.crlf, "{name}: CRLF endings");
        assert_eq!(
            raw.matches('\n').count() - crlf,
            shape.lf,
            "{name}: LF endings"
        );
        assert_eq!(
            raw.matches('\r').count() - crlf,
            shape.lone_cr,
            "{name}: lone carriage returns"
        );
        assert_eq!(raw.ends_with('\n'), shape.ended, "{name}: final ending");
        assert_eq!(bytes.len(), shape.len, "{name}: length");
        assert_eq!(
            fnv1a(&bytes),
            shape.sum,
            "{name}: checksum {:#018x}",
            fnv1a(&bytes)
        );
        // The oracle the tests below edit through loses nothing of a file
        // with one ending, and nothing but the minority's endings of a
        // mixed one.
        let again = refiled(&raw, &unix(&raw));
        if shape.crlf == 0 || shape.lf == 0 {
            assert_eq!(again, raw, "{name}");
        } else {
            assert_ne!(again, raw, "{name}");
            assert_eq!(unix(&again), unix(&raw), "{name}");
        }
    }
    // Each shape the list is for, by the counts that make it one.
    let any = |what: &str, pick: &dyn Fn(&Shape) -> bool| {
        assert!(REAL_SHAPES.iter().any(pick), "no real shape is {what}");
    };
    any("Notepad's: a mark, CRLF and no final ending", &|s| {
        s.bom && s.crlf > 0 && s.lf == 0 && !s.ended
    });
    any("a mark over a Unix file", &|s| s.bom && s.crlf == 0);
    any("CRLF without a mark", &|s| {
        !s.bom && s.crlf > 0 && s.lf == 0
    });
    any("mixed, mostly LF", &|s| s.crlf > 0 && s.lf > s.crlf);
    any("mixed, mostly CRLF", &|s| s.lf > 0 && s.crlf > s.lf);
    any("a lone carriage return in a Unix file", &|s| {
        s.lone_cr > 0 && s.lf > 0 && s.crlf == 0
    });
    any("a lone carriage return in a CRLF file", &|s| {
        s.lone_cr > 0 && s.crlf > 0
    });
    any("nothing but carriage returns", &|s| {
        s.lone_cr > 0 && s.crlf + s.lf == 0
    });
}

/// The editor's checkbox path (`Editor::toggle_task_at`, which a click in
/// Live Preview and one in the reading view both take): the three bytes of
/// the marker whose `[` is byte `col` of `line` are replaced by three, as one
/// undo step that leaves the selection where it was.
fn toggle_task_at(buf: &mut TextBuffer, line: usize, col: usize) -> bool {
    let Some(&start) = buf.line_starts().get(line) else {
        return false;
    };
    let checked = match buf.line_text(line).as_bytes().get(col..col + 3) {
        Some([b'[', status, b']']) => *status != b' ',
        _ => return false,
    };
    let with = if checked { "[ ]" } else { "[x]" };
    let (head, anchor) = (buf.head, buf.anchor);
    buf.edit_many(
        vec![(start + col..start + col + 3, with.to_string())],
        head,
        Some(anchor),
    )
}

/// Every task of every real shape, toggled and toggled back. In a file of
/// one ending the save differs from the file by the one byte between the
/// brackets: the mark, each CRLF, a lone carriage return and a missing final
/// ending are where they were. A mixed file is written in its dominant
/// ending, as any edit of one is, and in its own bytes again once the task
/// is toggled back. What looks like a task inside a fenced
/// block is not one, and a classic Mac file is a single line with none.
#[test]
fn a_task_toggled_in_a_real_shape_changes_the_one_byte_between_its_brackets() {
    let mut toggled = std::collections::BTreeMap::new();
    for shape in REAL_SHAPES {
        let name = shape.name;
        let raw = real_shape(name);
        let text = unix(&raw);
        let markers: Vec<usize> = index_markdown(&text)
            .list_items
            .iter()
            .filter(|item| item.task.is_some())
            .map(|item| {
                let item = item.position.start.offset;
                item + text[item..].find('[').expect("a task has a marker")
            })
            .collect();
        toggled.insert(name, markers.len());
        for at in markers {
            let line = text[..at].matches('\n').count();
            let col = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            let mut buf = TextBuffer::from_file(&raw);
            assert_eq!(buf.text(), text, "{name}");
            assert!(toggle_task_at(&mut buf, line, col), "{name} line {line}");
            check_invariants(&buf, Path::new(name), "a task toggle");
            let flipped = if &text[at..at + 3] == "[ ]" {
                "[x]"
            } else {
                "[ ]"
            };
            let mut want = text.clone();
            want.replace_range(at..at + 3, flipped);
            let saved = buf.file_contents();
            assert_eq!(saved, refiled(&raw, &want), "{name} line {line}");
            if shape.crlf == 0 || shape.lf == 0 {
                let (old, new) = one_change(&raw, &saved);
                assert_eq!(
                    (&raw[old.clone()], &saved[new.clone()]),
                    if flipped == "[x]" {
                        (" ", "x")
                    } else {
                        ("x", " ")
                    },
                    "{name} line {line}: {:?} became {:?}",
                    &raw[old],
                    &saved[new]
                );
            }
            assert!(toggle_task_at(&mut buf, line, col), "{name} line {line}");
            // Back at the file's text is back at its bytes, a mixed file's
            // minority endings included.
            assert_eq!(buf.file_contents(), raw, "{name}: toggled back");
            assert_eq!(undo_all(&mut buf, Path::new(name)), raw, "{name}");
        }
    }
    assert_eq!(toggled["Classic Mac.md"], 0);
    assert_eq!(
        toggled["Crlf blocks.md"], 2,
        "the callout's and the last line's, not the fence's"
    );
    assert_eq!(toggled["Mixed appended.md"], 5);
    assert_eq!(toggled["Notepad.md"], 3);
    assert_eq!(toggled["Unended task.md"], 2);
    assert_eq!(toggled.values().sum::<usize>(), 19);
}

/// One property write and what it does to the file's bytes, said without the
/// writer. `line` is a line of the block as the file has it, without its
/// ending: it becomes `with`, or goes with its ending when there is none. An
/// empty `line` is a new property, written as a line of its own above the
/// closing fence.
struct PropertyCase {
    note: &'static str,
    what: &'static str,
    change: Change,
    line: &'static str,
    with: Option<&'static str>,
}

fn property_case(
    note: &'static str,
    what: &'static str,
    change: Change,
    line: &'static str,
    with: Option<&'static str>,
) -> PropertyCase {
    PropertyCase {
        note,
        what,
        change,
        line,
        with,
    }
}

impl PropertyCase {
    /// The file after the write, every other byte where it was.
    fn applied(&self, raw: &str) -> String {
        if self.line.is_empty() {
            let open = raw.find("---").unwrap();
            let close = open + raw[open..].find("\n---").unwrap() + 1;
            // The new line ends as the block's lines do: `\r\n` when any of
            // them does (`scoria_formats::properties::parse`).
            let ending = if raw[..close].contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            return format!(
                "{}{}{ending}{}",
                &raw[..close],
                self.with.unwrap(),
                &raw[close..]
            );
        }
        assert_eq!(raw.matches(self.line).count(), 1, "{}", self.line);
        let start = raw.find(self.line).unwrap();
        let mut end = start + self.line.len();
        assert!(
            raw[end..].starts_with(['\r', '\n']),
            "{:?} is not a whole line",
            self.line
        );
        let with = self.with.unwrap_or_else(|| {
            end += raw[end..].find('\n').unwrap() + 1;
            ""
        });
        format!("{}{with}{}", &raw[..start], &raw[end..])
    }
}

/// A property edited in a real shape, through both of the app's paths: the
/// one for a note that is not open, which plans over the file's own bytes
/// and so leaves even a mixed file's endings as they were, and the editor's,
/// which saves as any edit does. Either way the write is the property's own
/// line: a mark before the opening fence stays, the block's CRLFs stay, and
/// the body below it is not touched.
#[test]
fn a_property_edited_in_a_real_shape_changes_only_its_own_line() {
    let set = |key: &str, value: Value| Change::Set {
        key: key.into(),
        value,
    };
    let text = |s: &str| Value::Text(s.into());
    let list = |items: &[&str]| Value::List(items.iter().map(|s| s.to_string()).collect());
    let remove = |key: &str| Change::Remove { key: key.into() };
    let new = || set("scoria-new", text("v"));
    let cases = [
        property_case(
            "Notepad frontmatter.md",
            "a text value",
            set("title", text("Retitled")),
            "title: From Notepad",
            Some("title: Retitled"),
        ),
        property_case(
            "Notepad frontmatter.md",
            "a checkbox",
            set("done", Value::Checkbox(true)),
            "done: false",
            Some("done: true"),
        ),
        property_case(
            "Notepad frontmatter.md",
            "a list item added",
            set("tags", list(&["windows", "bom", "notepad"])),
            "  - bom",
            Some("  - bom\r\n  - notepad"),
        ),
        property_case(
            "Notepad frontmatter.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Notepad frontmatter.md",
            "a removal",
            remove("done"),
            "done: false",
            None,
        ),
        property_case(
            "Notepad frontmatter.md",
            "a renamed key",
            Change::Rename {
                from: "missing".into(),
                to: "absent".into(),
            },
            "missing: \"[[Missing note]]\"",
            Some("absent: \"[[Missing note]]\""),
        ),
        property_case(
            "Bom before frontmatter.md",
            "a text value",
            set("title", text("Retitled")),
            "title: Marked on Unix",
            Some("title: Retitled"),
        ),
        property_case(
            "Bom before frontmatter.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Bom before frontmatter.md",
            "a removal",
            remove("aliases"),
            "aliases: [Marked]",
            None,
        ),
        property_case(
            "Crlf blocks.md",
            "a text value",
            set("status", text("final")),
            "status: draft",
            Some("status: final"),
        ),
        property_case(
            "Crlf blocks.md",
            "a flow list, which is written out as a block one",
            set("list", list(&["a", "b", "c"])),
            "list: [a, b]",
            Some("list:\r\n  - a\r\n  - b\r\n  - c"),
        ),
        property_case(
            "Crlf blocks.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Crlf blocks.md",
            "a removal",
            remove("title"),
            "title: Crlf blocks",
            None,
        ),
        property_case(
            "Mixed pasted.md",
            "a text value on an LF line",
            set("title", text("Retitled")),
            "title: Pasted",
            Some("title: Retitled"),
        ),
        property_case(
            "Mixed pasted.md",
            "a text value on the block's one CRLF line",
            set("source", text("paste")),
            "source: clipboard",
            Some("source: paste"),
        ),
        property_case(
            "Mixed pasted.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Mixed pasted.md",
            "a removal",
            remove("title"),
            "title: Pasted",
            None,
        ),
        property_case(
            "Mixed appended.md",
            "a text value",
            set("title", text("Retitled")),
            "title: Appended",
            Some("title: Retitled"),
        ),
        property_case(
            "Mixed appended.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Lone cr.md",
            "a text value",
            set("title", text("Retitled")),
            "title: Terminal",
            Some("title: Retitled"),
        ),
        property_case(
            "Lone cr.md",
            "a new property",
            new(),
            "",
            Some("scoria-new: v"),
        ),
        property_case(
            "Hub.md",
            "a link to a missing note",
            set("gone", text("[[Missing note|kept]]")),
            "gone: \"[[Missing note]]\"",
            Some("gone: \"[[Missing note|kept]]\""),
        ),
        property_case("Hub.md", "a new property", new(), "", Some("scoria-new: v")),
        property_case(
            "Hub.md",
            "a removal",
            remove("lower"),
            "lower: \"[[target]]\"",
            None,
        ),
    ];
    for case in &cases {
        let (name, what) = (case.note, case.what);
        let raw = real_shape(name);
        let want = case.applied(&raw);
        // The path for a note that is not open.
        let block = note_properties(&raw).unwrap_or_else(|| panic!("no block in {name}"));
        let edits = props::plan(&raw, &block, std::slice::from_ref(&case.change))
            .unwrap_or_else(|| panic!("{what} planned nothing in {name}"));
        assert_eq!(
            props::apply(&raw, &edits),
            want,
            "{what} in {name}, on disk"
        );
        // The editor's path.
        let mut buf = TextBuffer::from_file(&raw);
        assert!(
            commit_properties(&mut buf, std::slice::from_ref(&case.change)),
            "{what} wrote nothing in {name}"
        );
        check_invariants(&buf, Path::new(name), "a property write");
        assert_eq!(
            buf.file_contents(),
            refiled(&raw, &unix(&want)),
            "{what} in {name}, in the editor"
        );
        assert_eq!(undo_all(&mut buf, Path::new(name)), raw, "{what} in {name}");
    }
    // Every real shape with a block took a write.
    for shape in REAL_SHAPES {
        assert_eq!(
            note_properties(&real_shape(shape.name)).is_some(),
            cases.iter().any(|case| case.note == shape.name),
            "{}",
            shape.name
        );
    }
}

/// One table cell typed into: the table as the file has it, as a click into
/// the cell leaves it (re-padded when it was ragged, as Obsidian pads one)
/// and as the typed text leaves it, each with `\n` between its rows.
struct CellCase {
    note: &'static str,
    /// Text of the note that starts where the cell does.
    cell: &'static str,
    typed: &'static str,
    table: &'static str,
    opened: &'static str,
    written: &'static str,
}

/// A table cell edited in a real shape, through the path a key in a cell
/// takes (`TypedCell`). The table is rewritten and nothing outside it moves:
/// its rows end as the file's lines do, a table that ends the file without
/// an ending still does, and a cell that is a link keeps its escaped pipe.
#[test]
fn a_table_cell_edited_in_a_real_shape_rewrites_only_its_table() {
    use scoria_text::table::{CellWrite, TypedCell};
    let cases = [
        CellCase {
            note: "Notepad.md",
            cell: "bread |",
            typed: "bagel",
            table: "| Item  | Price |\n| ----- | ----- |\n| milk  | 1.20  |\n| bread | 2 |",
            opened: "| Item  | Price |\n| ----- | ----- |\n| milk  | 1.20  |\n| bread | 2     |",
            written: "| Item  | Price |\n| ----- | ----- |\n| milk  | 1.20  |\n| bagel | 2     |",
        },
        CellCase {
            note: "Crlf blocks.md",
            cell: "two  |",
            typed: "six",
            table: "| Name | Value |\n| :--- | ----: |\n| one  |     1 |\n| two  |     2 |",
            opened: "| Name | Value |\n| :--- | ----: |\n| one  |     1 |\n| two  |     2 |",
            written: "| Name | Value |\n| :--- | ----: |\n| one  |     1 |\n| six  |     2 |",
        },
        CellCase {
            note: "Unended table.md",
            cell: "one |",
            typed: "six",
            table: "| a   | b   |\n| --- | --- |\n| one | two |",
            opened: "| a   | b   |\n| --- | --- |\n| one | two |",
            written: "| a   | b   |\n| --- | --- |\n| six | two |",
        },
        CellCase {
            note: "Lone cr.md",
            cell: "1 |",
            typed: "7",
            table: "| a | b |\n| - | - |\n| 1 | 2 |",
            opened: "| a   | b   |\n| --- | --- |\n| 1   | 2   |",
            written: "| a   | b   |\n| --- | --- |\n| 7   | 2   |",
        },
        // The rows end three ways in the file; the edit is one, so they
        // leave in the file's dominant ending with the rest of it.
        CellCase {
            note: "Mixed pasted.md",
            cell: "a | b",
            typed: "z",
            table: "| k | v |\n| - | - |\n| a | b |",
            opened: "| k   | v   |\n| --- | --- |\n| a   | b   |",
            written: "| k   | v   |\n| --- | --- |\n| z   | b   |",
        },
        CellCase {
            note: "Hub.md",
            cell: "[[target\\|piped]]",
            typed: "[[Target\\|piped]]",
            table: "| link | where |\n| ---- | ----- |\n| [[target\\|piped]] | [[Missing note\\|gone]] |",
            opened: "| link              | where                  |\n| ----------------- | ---------------------- |\n| [[target\\|piped]] | [[Missing note\\|gone]] |",
            written: "| link              | where                  |\n| ----------------- | ---------------------- |\n| [[Target\\|piped]] | [[Missing note\\|gone]] |",
        },
    ];
    for case in &cases {
        let name = case.note;
        let raw = real_shape(name);
        let text = unix(&raw);
        assert_eq!(text.matches(case.table).count(), 1, "{name}: the table");
        let table = text.find(case.table).unwrap();
        let cell = table
            + text[table..]
                .find(case.cell)
                .unwrap_or_else(|| panic!("{name}: no cell {:?}", case.cell));
        let mut buf = TextBuffer::from_file(&raw);
        let (mut open, ragged) =
            TypedCell::open(&mut buf, cell).unwrap_or_else(|| panic!("{name}: no cell to open"));
        assert_eq!(ragged, case.table != case.opened, "{name}: ragged");
        check_invariants(&buf, Path::new(name), "a click into a cell");
        if ragged {
            let padded = text.replacen(case.table, case.opened, 1);
            assert_eq!(
                buf.file_contents(),
                refiled(&raw, &padded),
                "{name}: opened"
            );
        } else {
            // Nothing was written, so not even a mixed file is respelled.
            assert_eq!(buf.file_contents(), raw, "{name}: opened");
            assert!(!buf.is_dirty(), "{name}: a click into a padded table");
        }
        assert_eq!(
            open.write(&mut buf, case.typed, case.typed.len()),
            CellWrite::Table,
            "{name}"
        );
        check_invariants(&buf, Path::new(name), "a key in a cell");
        let written = text.replacen(case.table, case.written, 1);
        let saved = buf.file_contents();
        assert_eq!(saved, refiled(&raw, &written), "{name}: written");
        assert_eq!(saved.ends_with('\n'), raw.ends_with('\n'), "{name}");
        assert_eq!(undo_all(&mut buf, Path::new(name)), raw, "{name}");
    }
}

/// The spans of `raw` that name the note `Target.md` in a link: `target` in
/// any case, with the `../` before it and the `.md` after it where it has
/// them. Not the ones in a fenced block, which are not links, nor
/// `Target.png`, which is another file and is not there.
fn spans_naming_target(raw: &str) -> Vec<Range<usize>> {
    let lower = raw.to_ascii_lowercase();
    let (mut out, mut fenced, mut at) = (Vec::new(), false, 0);
    for line in lower.split_inclusive('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            for (i, _) in line.match_indices("target") {
                let start = at + i;
                let mut end = start + "target".len();
                if lower[end..].starts_with(".png") {
                    continue;
                }
                if lower[end..].starts_with(".md") {
                    end += ".md".len();
                }
                let up = if raw[..start].ends_with("../") { 3 } else { 0 };
                out.push(start - up..end);
            }
        }
        at += line.len();
    }
    out
}

/// What `after` has in place of each of `spans` of `before`, having checked
/// that every byte of `before` outside them is in `after`, in order, with
/// nothing else between.
fn replacements(before: &str, after: &str, spans: &[Range<usize>], what: &str) -> Vec<String> {
    let (mut b, mut a) = (0, 0);
    let mut out = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        let kept = &before[b..span.start];
        assert!(
            after[a..].starts_with(kept),
            "{what}: {:?} became {:?}",
            kept,
            &after[a..(a + kept.len()).min(after.len())]
        );
        a += kept.len();
        b = span.end;
        let next = spans.get(i + 1).map_or(before.len(), |s| s.start);
        let follows = &before[b..next];
        let len = match follows.is_empty() {
            true => after.len() - a,
            false => after[a..]
                .find(follows)
                .unwrap_or_else(|| panic!("{what}: {follows:?} is gone after {:?}", &after[..a])),
        };
        out.push(after[a..a + len].to_string());
        a += len;
    }
    assert_eq!(&after[a..], &before[b..], "{what}");
    out
}

/// A note renamed, moved and renamed by case alone, among real shapes that
/// link to it. The links that resolved to it are rewritten, by whatever case
/// they named it, and they are the only bytes that move: marks, CRLFs, mixed
/// endings, lone carriage returns and missing final endings stay, and so
/// does every link to a note or an attachment that is not there, and what
/// only looks like a link inside a fenced block.
#[test]
fn renaming_a_note_real_shapes_link_to_moves_only_the_links_that_resolved() {
    for (to, stem, file) in [
        ("Renamed note.md", "Renamed note", "Renamed%20note.md"),
        ("Sub/Target.md", "Target", "Target.md"),
        // By case alone: the file the lower-case links already named.
        ("target.md", "target", "target.md"),
    ] {
        for format in [
            LinkFormat::Shortest,
            LinkFormat::Relative,
            LinkFormat::Absolute,
        ] {
            let tmp = real_shapes_vault();
            let before = all_files(tmp.path());
            let after = rename_in(tmp.path(), "Target.md", to, format);
            assert_eq!(after.len(), before.len(), "{to}");
            assert!(!after.contains_key("Target.md"), "{to}");
            assert_eq!(after[to], before["Target.md"], "the renamed note changed");
            let mut links = 0;
            for shape in REAL_SHAPES.iter().filter(|s| s.name != "Target.md") {
                let name = shape.name;
                let what = format!("{name} after Target.md became {to}, {format:?}");
                let was = text_of(&before, name);
                let now = text_of(&after, name);
                let spans = spans_naming_target(&was);
                links += spans.len();
                for (span, link) in spans.iter().zip(replacements(&was, &now, &spans, &what)) {
                    let old = &was[span.clone()];
                    // A Markdown link names the file, a wikilink the note;
                    // what stands before the name is a path and nothing else.
                    let name_is = if old.ends_with(".md") { file } else { stem };
                    let path = link
                        .strip_suffix(name_is)
                        .unwrap_or_else(|| panic!("{what}: {old:?} became {link:?}"));
                    assert!(
                        path.chars()
                            .all(|c| c.is_ascii_alphabetic() || "./".contains(c)),
                        "{what}: {old:?} became {link:?}"
                    );
                    // A new name no link spelled yet, so each one moved.
                    if stem == "Renamed note" {
                        assert_ne!(link, old, "{what}: a link that resolved was left");
                    }
                }
            }
            // Sixteen in the hub, by four cases; four from the folder; one
            // in a classic Mac file's only line.
            assert_eq!(links, 27, "{to}");
            assert_eq!(
                after["Unended fence.md"], before["Unended fence.md"],
                "a link in a fenced block is no link"
            );
        }
    }
}

/// The hub itself moved two folders down. Its links to the note that exists
/// still resolve and its links to what is not there still do not, so not one
/// of them is rewritten: the file arrives with the bytes it left with. The
/// one note that links to the hub is the only other file that may change,
/// and only in that link.
#[test]
fn moving_a_real_shape_of_missing_links_rewrites_none_of_them() {
    for (format, link) in [
        (LinkFormat::Shortest, "[[Hub]]"),
        (LinkFormat::Relative, "[[Deep/Er/Hub]]"),
        (LinkFormat::Absolute, "[[Deep/Er/Hub]]"),
    ] {
        let tmp = real_shapes_vault();
        let before = all_files(tmp.path());
        let to = "Deep/Er/Hub.md";
        let after = rename_in(tmp.path(), "Hub.md", to, format);
        assert_eq!(after[to], before["Hub.md"], "{format:?}: the hub changed");
        for (path, bytes) in &after {
            if path == "Target.md" {
                assert_eq!(
                    text_of(&after, path),
                    text_of(&before, path).replace("[[Hub]]", link),
                    "{format:?}"
                );
            } else if path != to {
                assert_eq!(bytes, &before[path], "{path} was written, {format:?}");
            }
        }
    }
}

/// A note renamed onto the name the missing links use. They resolved to
/// nothing before, so nothing is rewritten: they keep their bytes, the
/// lower-case one among them, and simply start to resolve.
#[test]
fn renaming_onto_the_name_real_shapes_miss_writes_no_other_file() {
    for format in [
        LinkFormat::Shortest,
        LinkFormat::Relative,
        LinkFormat::Absolute,
    ] {
        let tmp = real_shapes_vault();
        let before = all_files(tmp.path());
        let to = "Missing note.md";
        let after = rename_in(tmp.path(), "Unended task.md", to, format);
        assert_eq!(after[to], before["Unended task.md"], "{format:?}");
        assert_eq!(after.len(), before.len(), "{format:?}");
        for (path, bytes) in &after {
            if path != to {
                assert_eq!(bytes, &before[path], "{path} was written, {format:?}");
            }
        }
    }
}
