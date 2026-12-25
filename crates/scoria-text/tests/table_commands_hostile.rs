//! Every table command and both sorts, run on each cell of tables written
//! the awkward ways notes write them, in notes with CRLF endings, with no
//! last newline, with frontmatter above and a fenced table below. Whatever
//! the command writes, the bytes outside the table are the ones that were
//! there, the table is still one table (or gone, for a delete of its last
//! row or column), no cell's text is lost, and one undo puts the file and
//! the cursor back.

use scoria_text::table::{self, TableCommand as C};
use scoria_text::TextBuffer;

const COMMANDS: [C; 17] = [
    C::RowBefore,
    C::RowAfter,
    C::RowUp,
    C::RowDown,
    C::RowCopy,
    C::RowDelete,
    C::ColBefore,
    C::ColAfter,
    C::ColLeft,
    C::ColRight,
    C::ColCopy,
    C::ColDelete,
    C::AlignLeft,
    C::AlignCenter,
    C::AlignRight,
    C::SortAscending,
    C::SortDescending,
];

/// Tables the commands act on: blocks of the note itself.
const TABLES: [(&str, &str); 22] = [
    ("an escaped pipe", "| a | b |\n| --- | --- |\n| x \\| y | 2 |\n| c | 1 |\n"),
    ("a pipe in a code span", "| a | b |\n| --- | --- |\n| `x|y` | 2 |\n| c | 1 |\n"),
    ("an escaped pipe in a code span", "| a | b |\n| --- | --- |\n| `x\\|y` | 2 |\n| c | 1 |\n"),
    ("a wikilink's alias", "| a | b |\n| --- | --- |\n| [[N\\|al]] | 2 |\n| [[M|bad]] | 1 |\n"),
    ("ragged rows", "| a | b | c |\n| --- | --- | --- |\n| 1 |\n| 1 | 2 | 3 | 4 | 5 |\n| x | y |\n"),
    ("no outer pipes", "a | b\n--- | ---\n2 | x\n1 | y\n"),
    ("no trailing pipes", "| a | b\n| --- | ---\n| 2 | x\n| 1 | y\n"),
    ("a last row with no pipe", "h1|h2\n-|-\nb|1\nlonger a|2\nc\n"),
    ("one column", "| a |\n| --- |\n| 2 |\n| 1 |\n"),
    ("a header alone", "| a |\n| --- |\n"),
    ("empty cells", "| a | b |\n| --- | --- |\n|  |  |\n| | 1 |\n|||\n"),
    ("wide characters", "| 名前 | 数 |\n| --- | --- |\n| 日本語のセル | 2 |\n| 👩‍🔬 emoji 🇯🇵 | 1 |\n| e\u{301} | 3 |\n"),
    ("line breaks", "| a | b |\n| --- | --- |\n| x<br>y | 2 |\n| <br> | 1 |\n"),
    ("indented", "   | a | b |\n   | --- | --- |\n   | 2 | x |\n   | 1 | y |\n"),
    ("tabs", "|\ta\t|\tb\t|\n| --- | --- |\n|\t2\t|\tx\t|\n| 1 | y |\n"),
    ("spaces after the rows", "| a | b |  \n| --- | --- |  \n| 2 | x |  \n| 1 | y |\t\n"),
    ("backslashes", "| a | b |\n| --- | --- |\n| 2 \\\\| x |\n| 1 \\ | y |\n"),
    ("pipes in math", "| a | b |\n| --- | --- |\n| $x\\|y$ | 2 |\n| $a|b$ | 1 |\n"),
    ("a pipe in an attribute", "| a | b |\n| --- | --- |\n| <span title=\"a|b\">t</span> | 2 |\n| c | 1 |\n"),
    ("a block id under it", "| a | b |\n| --- | --- |\n| 2 | x |\n| 1 | y |\n^tbl\n"),
    ("a table after it", "| a | b |\n| --- | --- |\n| 2 | x |\n\n| c | d |\n| --- | --- |\n| 1 | y |\n"),
    ("a comment in a cell", "| a | b |\n| --- | --- |\n| %%h%% 2 | x |\n| 1 | y |\n"),
];

/// Tables inside another block: no command acts on these.
const NESTED: [&str; 5] = [
    "> [!note]\n> | a | b |\n> | --- | --- |\n> | 2 | x |\n> | 1 | y |\n",
    "> | a | b |\n> | --- | --- |\n> | 2 | x |\n> | 1 | y |\n",
    "- item\n\n  | a | b |\n  | --- | --- |\n  | 2 | x |\n  | 1 | y |\n",
    "- | a | b |\n  | --- | --- |\n  | 2 | x |\n  | 1 | y |\n",
    "> | a | b |\n> | --- | --- |\n| 2 | x |\n| 1 | y |\n",
];

/// What stands before and after the table.
const FRAMES: [(&str, &str); 5] = [
    ("Before.\n\n", "\nAfter para.\n"),
    ("Before.\n\n", ""),
    ("", "\nAfter.\n"),
    (
        "---\nk: v\n---\n\n",
        "\n```\n| not | t |\n| --- | --- |\n```\n",
    ),
    ("# H\n", "# After\n"),
];

/// The table's cells that hold anything, in order of their text.
fn cells(at: &table::TableAt) -> Vec<String> {
    let mut all: Vec<String> = at.table.rows.iter().flatten().cloned().collect();
    all.retain(|c| !c.is_empty());
    all.sort();
    all
}

/// Each note `table` is tried in: every frame, with LF and CRLF endings,
/// and at the file's end without its last newline.
fn notes(table: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (before, after) in FRAMES {
        for crlf in [false, true] {
            let mut bodies = vec![table.to_string()];
            if after.is_empty() {
                bodies.push(table.trim_end_matches('\n').to_string());
            }
            for body in bodies {
                let file = format!("{before}{body}{after}");
                let file = if crlf {
                    file.replace('\n', "\r\n")
                } else {
                    file
                };
                out.push((file, before.len()));
            }
        }
    }
    out
}

#[test]
fn a_command_on_an_awkward_table_changes_the_table_alone() {
    for (name, source) in TABLES {
        for (file, start) in notes(source) {
            let crlf = file.contains('\r');
            let text = TextBuffer::from_file(&file).text().to_string();
            // An indented table starts at its first pipe.
            let before = (start..start + 4)
                .find_map(|at| table::table_at(&text, at))
                .unwrap_or_else(|| panic!("{name}: no table"));
            // Each cell's start, and the table's two ends.
            let mut offsets: Vec<usize> = before.cells.iter().flatten().map(|c| c.start).collect();
            offsets.extend([before.span.start, before.span.end]);
            for offset in offsets {
                for cmd in COMMANDS {
                    let what = format!("{name}, {cmd:?} at {offset} of {file:?}");
                    let mut buf = TextBuffer::from_file(&file);
                    let head = buf.head;
                    if !buf.table_command_at(offset, cmd) {
                        assert_eq!(buf.file_contents(), file, "{what}");
                        assert!(!buf.can_undo(), "{what}");
                        continue;
                    }
                    let (above, below) = (&text[..before.span.start], &text[before.span.end..]);
                    let new = buf.text().to_string();
                    assert!(new.len() >= above.len() + below.len(), "{what}");
                    assert!(new.starts_with(above) && new.ends_with(below), "{what}");
                    let out = buf.file_contents();
                    match crlf {
                        true => assert!(!out.replace("\r\n", "").contains('\n'), "{what}"),
                        false => assert!(!out.contains('\r'), "{what}"),
                    }
                    let written = &new[above.len()..new.len() - below.len()];
                    if written.is_empty() {
                        // The table went with its last row or column.
                        let last = match cmd {
                            C::RowDelete => before.table.rows.len() == 1,
                            C::ColDelete => before.table.columns() == 1,
                            _ => false,
                        };
                        assert!(last, "{what}");
                        assert_eq!(buf.head, above.len(), "{what}");
                    } else {
                        let after = table::table_at(&new, above.len()).expect(&what);
                        assert_eq!(
                            after.span,
                            above.len()..above.len() + written.len(),
                            "{what}"
                        );
                        let kept =
                            !matches!(cmd, C::RowCopy | C::ColCopy | C::RowDelete | C::ColDelete);
                        if kept {
                            assert_eq!(cells(&after), cells(&before), "{what}");
                        }
                        assert!(new.is_char_boundary(buf.head), "{what}");
                        assert!(
                            (after.span.start..=after.span.end).contains(&buf.head),
                            "{what}"
                        );
                    }
                    assert!(buf.undo(), "{what}");
                    assert_eq!(buf.file_contents(), file, "{what}");
                    assert_eq!(buf.head, head, "{what}");
                    assert!(!buf.can_undo(), "one step: {what}");
                    assert!(buf.redo(), "{what}");
                    assert_eq!(buf.text(), new, "{what}");
                }
            }
        }
    }
}

/// A table in a callout, a quote or a list item is none of the note's own
/// blocks: no command finds it, and the editor opens its cell on a press on
/// a link in it rather than leave the press to the link.
#[test]
fn a_table_inside_another_block_is_left_alone() {
    for source in NESTED {
        for (file, start) in notes(source) {
            let text = TextBuffer::from_file(&file).text().to_string();
            for offset in start..=start + source.trim_end().len() {
                if !text.is_char_boundary(offset) {
                    continue;
                }
                assert!(
                    table::table_at(&text, offset).is_none(),
                    "{file:?} at {offset}"
                );
                for cmd in COMMANDS {
                    let mut buf = TextBuffer::from_file(&file);
                    assert!(!buf.table_command_at(offset, cmd), "{file:?} at {offset}");
                    assert_eq!(buf.file_contents(), file);
                }
            }
        }
    }
}

/// Obsidian 1.15.1, `table-menu.mjs` `t04` `ragged`: a line with no pipe
/// under a table written without its outer pipes is not the table's, and a
/// sort leaves it where it was.
#[test]
fn a_line_with_no_pipe_under_a_table_is_not_sorted_into_it() {
    let mut buf = TextBuffer::from_file("h1|h2\n-|-\nb|1\nlonger a|2\nc\n");
    assert!(buf.table_command_at(9, C::SortAscending));
    assert_eq!(
        buf.file_contents(),
        "| h1       | h2  |\n| -------- | --- |\n| b        | 1   |\n| longer a | 2   |\nc\n"
    );
}
