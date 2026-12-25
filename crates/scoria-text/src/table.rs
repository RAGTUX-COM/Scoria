//! Editing a pipe table: the sixteen table commands, and the one form
//! Obsidian writes a table back in.
//!
//! The table under the cursor is found with the one Markdown parser rather
//! than by looking for pipes, so a `|` inside a code span splits a cell
//! here exactly where it splits one in the reading view. Every command
//! rewrites the whole table, which is what Obsidian does: see
//! [[Specification#Observed table editing behavior, Obsidian 1.14.4]].

use crate::buffer::{EditKind, TextBuffer};
use scoria_markdown::{parse, Alignment, BlockKind};
use std::ops::Range;

/// The narrowest a column may be: `---` is what the delimiter needs.
const MIN_WIDTH: usize = 3;

/// One of Obsidian's table commands, by its command id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableCommand {
    RowBefore,
    RowAfter,
    RowUp,
    RowDown,
    RowCopy,
    RowDelete,
    ColBefore,
    ColAfter,
    ColLeft,
    ColRight,
    ColCopy,
    ColDelete,
    AlignLeft,
    AlignCenter,
    AlignRight,
    /// "Sort by column (A to Z)" and "(Z to A)": rows of the table's own
    /// menu with no command id behind them (Obsidian 1.15.1 lists none,
    /// `table-menu.mjs` `t06`), so [`TableCommand::from_id`] names neither.
    SortAscending,
    SortDescending,
}

impl TableCommand {
    /// The command with this Obsidian id, if it is a table command.
    pub fn from_id(id: &str) -> Option<TableCommand> {
        Some(match id {
            "editor:table-row-before" => TableCommand::RowBefore,
            "editor:table-row-after" => TableCommand::RowAfter,
            "editor:table-row-up" => TableCommand::RowUp,
            "editor:table-row-down" => TableCommand::RowDown,
            "editor:table-row-copy" => TableCommand::RowCopy,
            "editor:table-row-delete" => TableCommand::RowDelete,
            "editor:table-col-before" => TableCommand::ColBefore,
            "editor:table-col-after" => TableCommand::ColAfter,
            "editor:table-col-left" => TableCommand::ColLeft,
            "editor:table-col-right" => TableCommand::ColRight,
            "editor:table-col-copy" => TableCommand::ColCopy,
            "editor:table-col-delete" => TableCommand::ColDelete,
            "editor:table-col-align-left" => TableCommand::AlignLeft,
            "editor:table-col-align-center" => TableCommand::AlignCenter,
            "editor:table-col-align-right" => TableCommand::AlignRight,
            _ => return None,
        })
    }
}

/// A table as the commands work on it: the header is row 0, and a row like
/// any other to them. The first body row moves up into it and it moves
/// down: Obsidian 1.15.1 offers both and swaps the two, the delimiter row
/// staying put (`table-menu.mjs` `t06`, `t09`, 2026-12-25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub alignments: Vec<Alignment>,
    /// The header first, then the body rows, every row the same width.
    pub rows: Vec<Vec<String>>,
    /// Widths the columns are at least, beside what their cells need:
    /// empty but for the table Delete row writes, whose columns stay as
    /// wide as the deleted row made them.
    pub floor: Vec<usize>,
}

/// The table the cursor is in, and where in it the cursor is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableAt {
    /// The table's bytes in the document, the trailing newline excluded.
    pub span: Range<usize>,
    pub table: Table,
    /// The bytes each cell stands for, the header row first. A row written
    /// with too few cells has too few spans: there is nowhere to type.
    pub cells: Vec<Vec<Range<usize>>>,
    /// The row the cursor is in, the header being 0.
    pub row: usize,
    pub col: usize,
}

/// What a command writes: the text replacing [`TableAt::span`], and where
/// in it the cursor lands — the start of the cell it was in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableEdit {
    pub text: String,
    pub cursor: usize,
}

/// Characters in a cell, which is what the padding counts.
fn width(cell: &str) -> usize {
    cell.chars().count()
}

impl Table {
    pub fn columns(&self) -> usize {
        self.alignments.len()
    }

    /// Each column as wide as its widest cell, and never under three.
    fn widths(&self) -> Vec<usize> {
        (0..self.columns())
            .map(|c| {
                self.rows
                    .iter()
                    .filter_map(|r| r.get(c))
                    .map(|cell| width(cell))
                    .chain(self.floor.get(c).copied())
                    .chain(std::iter::once(MIN_WIDTH))
                    .max()
                    .unwrap_or(MIN_WIDTH)
            })
            .collect()
    }

    /// The whole table as Obsidian writes it back.
    pub fn render(&self) -> String {
        let widths = self.widths();
        let mut out = String::new();
        for (ix, row) in self.rows.iter().enumerate() {
            push_row(&mut out, row, &widths, &self.alignments);
            if ix == 0 {
                push_delimiter(&mut out, &widths, &self.alignments);
            }
        }
        // The last line carries no newline: the span it replaces had none.
        out.pop();
        out
    }

    /// Byte offset of column `col`'s text within rendered row `row`, for
    /// putting the cursor back in the cell it was in.
    fn cell_start(&self, row: usize, col: usize) -> usize {
        let mut at = 1;
        for (c, w) in self.widths().iter().enumerate().take(col) {
            let cell = self.rows[row].get(c).map(String::as_str).unwrap_or("");
            at += 1 + cell.len() + w.saturating_sub(width(cell)) + 2;
        }
        at + 1
    }

    /// Byte offset of the cell at `row`, `col` in the whole rendered table.
    fn cursor_at(&self, text: &str, row: usize, col: usize) -> usize {
        // Row 0 is the header, and the delimiter follows it.
        let line = if row == 0 { 0 } else { row + 1 };
        let start: usize = text.split_inclusive('\n').take(line).map(|l| l.len()).sum();
        start + self.cell_start(row, col)
    }

    /// Puts `text` in the cell at `row`, `col` and renders the table: what
    /// each key typed in a cell writes in Obsidian 1.15.1, where the header
    /// and the delimiter row grow and shrink with the cell
    /// ([[Specification#Typing into an empty table cell, 2026-12-24]]).
    /// With it, the bytes of the cell's text in the rendered table.
    /// `text` is already what [`cell_text`] makes of the typing; a space at
    /// its end counts in the column's width.
    pub fn type_cell(&mut self, row: usize, col: usize, text: &str) -> (String, Range<usize>) {
        self.rows[row][col] = text.to_string();
        let out = self.render();
        let room = self.widths()[col].saturating_sub(width(text));
        let start = self.cursor_at(&out, row, col) + left_pad(room, self.alignments[col]);
        (out, start..start + text.len())
    }

    fn empty_row(&self) -> Vec<String> {
        vec![String::new(); self.columns()]
    }
}

/// How much of a cell's padding stands before its text.
fn left_pad(room: usize, align: Alignment) -> usize {
    match align {
        Alignment::Right => room,
        // The odd space goes on the right.
        Alignment::Center => room / 2,
        _ => 0,
    }
}

fn pad(cell: &str, to: usize, align: Alignment) -> String {
    let room = to.saturating_sub(width(cell));
    let left = left_pad(room, align);
    format!("{}{cell}{}", " ".repeat(left), " ".repeat(room - left))
}

fn push_row(out: &mut String, row: &[String], widths: &[usize], alignments: &[Alignment]) {
    out.push('|');
    for (c, w) in widths.iter().enumerate() {
        let cell = row.get(c).map(String::as_str).unwrap_or("");
        let align = alignments.get(c).copied().unwrap_or(Alignment::None);
        out.push(' ');
        out.push_str(&pad(cell, *w, align));
        out.push_str(" |");
    }
    out.push('\n');
}

fn push_delimiter(out: &mut String, widths: &[usize], alignments: &[Alignment]) {
    out.push('|');
    for (c, w) in widths.iter().enumerate() {
        let align = alignments.get(c).copied().unwrap_or(Alignment::None);
        out.push(' ');
        match align {
            Alignment::None => out.push_str(&"-".repeat(*w)),
            Alignment::Left => {
                out.push(':');
                out.push_str(&"-".repeat(w - 1));
            }
            Alignment::Right => {
                out.push_str(&"-".repeat(w - 1));
                out.push(':');
            }
            Alignment::Center => {
                out.push(':');
                out.push_str(&"-".repeat(w - 2));
                out.push(':');
            }
        }
        out.push_str(" |");
    }
    out.push('\n');
}

/// Whether the table starting at byte `start` of `text` is one Live Preview
/// edits in place: its first line has no indent. A table indented by one
/// to three spaces is a table to the parser and to the reading view, and
/// in Obsidian 1.15.1's Live Preview it stays lines of text, with no table
/// command offered while the caret is in them and nothing written by one
/// run all the same (`table-callout-leftovers.mjs` `l05`, `l06`).
pub fn edited_in_place(text: &str, start: usize) -> bool {
    start == 0 || text.as_bytes().get(start - 1) == Some(&b'\n')
}

/// Every table in `text` the commands act on, by the bytes it covers, from
/// one parse.
pub fn tables(text: &str) -> Vec<Range<usize>> {
    parse(text)
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Table { .. }))
        .filter(|b| edited_in_place(text, b.span.start))
        .map(|b| b.span.start..b.span.end)
        .collect()
}

/// The table containing `offset`, parsed from `text`.
///
/// The cursor counts as inside the table anywhere in its lines, the
/// delimiter row included; a cursor on the delimiter is treated as being in
/// the header, which is the row its alignment belongs to. An indented
/// table is none ([`edited_in_place`]).
pub fn table_at(text: &str, offset: usize) -> Option<TableAt> {
    let doc = parse(text);
    let block = doc.blocks.iter().find(|b| {
        matches!(b.kind, BlockKind::Table { .. }) && (b.span.start..=b.span.end).contains(&offset)
    })?;
    if !edited_in_place(text, block.span.start) {
        return None;
    }
    let BlockKind::Table {
        alignments,
        header,
        rows,
    } = &block.kind
    else {
        return None;
    };
    let span = block.span.start..block.span.end;
    let columns = alignments.len().max(header.len());
    let cell_text = |span: &scoria_markdown::Span| text[span.start..span.end].to_string();
    let mut table = Table {
        alignments: alignments.clone(),
        rows: Vec::with_capacity(rows.len() + 1),
        floor: Vec::new(),
    };
    table.alignments.resize(columns, Alignment::None);
    let mut spans: Vec<Vec<Range<usize>>> = Vec::with_capacity(rows.len() + 1);
    let mut push = |cells: &[scoria_markdown::TableCell<'_>], table: &mut Table| {
        let mut row: Vec<String> = cells.iter().map(|c| cell_text(&c.span)).collect();
        row.resize(columns, String::new());
        table.rows.push(row);
        spans.push(cells.iter().map(|c| c.span.start..c.span.end).collect());
    };
    push(header, &mut table);
    for row in rows {
        push(row, &mut table);
    }
    // Which cell the cursor is in: the row whose line holds it, and the
    // last cell that starts at or before it.
    let line_of = |at: usize| text[span.start..at.min(span.end)].matches('\n').count();
    let line = line_of(offset);
    // Line 1 is the delimiter; the header owns its alignment.
    let row = if line == 0 { 0 } else { line.saturating_sub(1) };
    let row = row.min(table.rows.len() - 1);
    let col = spans
        .get(row)
        .map(|cells| {
            cells
                .iter()
                .rposition(|s| s.start <= offset)
                .unwrap_or(0)
                .min(columns - 1)
        })
        .unwrap_or(0);
    Some(TableAt {
        span,
        table,
        cells: spans,
        row,
        col,
    })
}

/// The text `cmd` writes for the table at the cursor, or `None` when it
/// cannot apply: moving the header up, the last row down, the first column
/// left or the last one right. Deleting the only row or the only column
/// takes the table away, so the text is then empty.
pub fn apply(at: &TableAt, cmd: TableCommand) -> Option<TableEdit> {
    applies_inner(at, cmd)
}

/// Whether `cmd` would write anything at `at`. Obsidian hides a table
/// command whose check fails, so the palette asks this before listing one.
pub fn applies(at: &TableAt, cmd: TableCommand) -> bool {
    applies_inner(at, cmd).is_some()
}

fn applies_inner(at: &TableAt, cmd: TableCommand) -> Option<TableEdit> {
    let mut t = at.table.clone();
    let (mut row, mut col) = (at.row, at.col);
    let rows = t.rows.len();
    let cols = t.columns();
    match cmd {
        TableCommand::RowBefore => {
            t.rows.insert(row, t.empty_row());
        }
        TableCommand::RowAfter => {
            t.rows.insert(row + 1, t.empty_row());
            row += 1;
        }
        TableCommand::RowUp => {
            // Row 1 is the first body row, and changes places with the
            // header.
            if row == 0 {
                return None;
            }
            t.rows.swap(row, row - 1);
            row -= 1;
        }
        TableCommand::RowDown => {
            if row + 1 >= rows {
                return None;
            }
            t.rows.swap(row, row + 1);
            row += 1;
        }
        TableCommand::RowCopy => {
            let copy = t.rows[row].clone();
            t.rows.insert(row + 1, copy);
            row += 1;
        }
        TableCommand::RowDelete => {
            // The header is a row like any other: deleting it promotes the
            // one below, and the table goes with its last row.
            if rows <= 1 {
                return Some(TableEdit::default());
            }
            // The columns stay as wide as the deleted row made them, and
            // the cursor goes to the row above, the header's staying in
            // the row that takes its place (Obsidian 1.15.1,
            // `table-menu.mjs` `t03`, `t06`, `table-callout-leftovers.mjs`
            // `l03`). The next key typed in a cell narrows them, and so
            // does a step into another cell.
            t.floor = t.widths();
            t.rows.remove(row);
            row = row.saturating_sub(1);
        }
        // The new column is aligned as the one the cursor is in.
        TableCommand::ColBefore => {
            let align = t.alignments[col];
            insert_column(&mut t, col, align, None);
        }
        TableCommand::ColAfter => {
            let align = t.alignments[col];
            insert_column(&mut t, col + 1, align, None);
            col += 1;
        }
        TableCommand::ColLeft => {
            if col == 0 {
                return None;
            }
            swap_columns(&mut t, col, col - 1);
            col -= 1;
        }
        TableCommand::ColRight => {
            if col + 1 >= cols {
                return None;
            }
            swap_columns(&mut t, col, col + 1);
            col += 1;
        }
        TableCommand::ColCopy => {
            let cells: Vec<String> = t.rows.iter().map(|r| r[col].clone()).collect();
            let align = t.alignments[col];
            insert_column(&mut t, col + 1, align, Some(cells));
            col += 1;
        }
        TableCommand::ColDelete => {
            // The table goes with its last column.
            if cols <= 1 {
                return Some(TableEdit::default());
            }
            for r in &mut t.rows {
                r.remove(col);
            }
            t.alignments.remove(col);
            col = col.min(t.columns() - 1);
        }
        TableCommand::AlignLeft => t.alignments[col] = Alignment::Left,
        TableCommand::AlignCenter => t.alignments[col] = Alignment::Center,
        TableCommand::AlignRight => t.alignments[col] = Alignment::Right,
        // The body rows by the cursor's column, the header left where it
        // is; the cursor stays in the cell it was in, whatever row that is
        // now.
        TableCommand::SortAscending | TableCommand::SortDescending => {
            sort_rows(&mut t, col, cmd == TableCommand::SortDescending);
        }
    }
    let text = t.render();
    let col = col.min(t.columns() - 1);
    // On the cell's text, past the padding a right-aligned or a centred
    // column puts before it: the padding is not the cell's, and a cursor in
    // it is the cell before's.
    let cell = t.rows[row].get(col).map(String::as_str).unwrap_or("");
    let room = t.widths()[col].saturating_sub(width(cell));
    let lead = match cell.is_empty() {
        true => 0,
        false => left_pad(room, t.alignments[col]),
    };
    let cursor = t.cursor_at(&text, row, col) + lead;
    Some(TableEdit { text, cursor })
}

/// Where row or column `from` ends up when it is dropped into the gap
/// `slot`, counted in the order before the move: the gap after the last
/// line is `len`, and a line dropped into the gap either side of itself
/// stays where it is.
pub fn move_destination(from: usize, slot: usize) -> usize {
    if from < slot {
        slot - 1
    } else {
        slot
    }
}

/// Moves one row, or one column when `columns` is set, to the gap `slot`:
/// what dragging a row or column handle does. The header is a row like any
/// other, so it can be dragged and a body row dropped above it, as the
/// move commands treat it; a column takes its alignment with it. `None`
/// when the drop leaves the line where it was or names a gap that is not
/// there. The cursor lands in the moved line's first cell, which is where
/// Obsidian's (probe of 2026-11-08, `table-handles`).
pub fn move_line(at: &TableAt, columns: bool, from: usize, slot: usize) -> Option<TableEdit> {
    let mut t = at.table.clone();
    let len = if columns { t.columns() } else { t.rows.len() };
    if from >= len || slot > len {
        return None;
    }
    let dest = move_destination(from, slot);
    if dest == from {
        return None;
    }
    if columns {
        for r in &mut t.rows {
            let cell = r.remove(from);
            r.insert(dest, cell);
        }
        let align = t.alignments.remove(from);
        t.alignments.insert(dest, align);
    } else {
        let row = t.rows.remove(from);
        t.rows.insert(dest, row);
    }
    let text = t.render();
    let (row, col) = if columns { (0, dest) } else { (dest, 0) };
    let cursor = t.cursor_at(&text, row, col);
    Some(TableEdit { text, cursor })
}

/// Appends an empty row under the last row, or an empty column to the
/// right of the last when `columns` is set: what the "+" bar below a table
/// and the one to its right do (probe of 2026-11-08, `table-handles`). The
/// table is re-padded as a command re-pads it, and the cursor lands in the
/// new row's first cell or the new column's header cell, where Obsidian's
/// does.
pub fn append_line(at: &TableAt, columns: bool) -> Option<TableEdit> {
    // The commands insert beside the cursor and leave it on the line it was
    // in, so it is put in the last row's first cell for a row and the last
    // column's header cell for a column: the new line's first cell is then
    // where the cursor lands.
    let mut at = at.clone();
    let (row, col) = if columns {
        (0, at.table.columns().checked_sub(1)?)
    } else {
        (at.table.rows.len().checked_sub(1)?, 0)
    };
    at.row = row;
    at.col = col;
    if !columns {
        return apply(&at, TableCommand::RowAfter);
    }
    // The bar's column has no alignment, where the command's takes the
    // cursor column's: the bar was probed on tables with none.
    let mut t = at.table.clone();
    insert_column(&mut t, col + 1, Alignment::None, None);
    let text = t.render();
    let cursor = t.cursor_at(&text, row, col + 1);
    Some(TableEdit { text, cursor })
}

fn insert_column(t: &mut Table, at: usize, align: Alignment, cells: Option<Vec<String>>) {
    for (ix, r) in t.rows.iter_mut().enumerate() {
        let cell = cells
            .as_ref()
            .and_then(|c| c.get(ix).cloned())
            .unwrap_or_default();
        r.insert(at.min(r.len()), cell);
    }
    t.alignments.insert(at.min(t.alignments.len()), align);
}

/// Sorts the body rows by column `col`, the header staying first: what
/// "Sort by column (A to Z)" and "(Z to A)" do in Obsidian 1.15.1
/// (`table-menu.mjs` `t04`, `t07`, 2026-12-25). Rows are compared by the
/// cell as it is drawn, not as it is written ([`drawn_text`]), the way
/// [`collate`] orders two texts; rows that compare equal keep the order
/// they were in, in both directions, so Z to A is not A to Z reversed.
fn sort_rows(t: &mut Table, col: usize, descending: bool) {
    let Some(body) = t.rows.get_mut(1..) else {
        return;
    };
    let mut keyed: Vec<(Vec<Key>, Vec<String>)> = body
        .iter_mut()
        .map(|row| {
            let cell = row.get(col).map(String::as_str).unwrap_or("");
            (keys(&drawn_text(cell)), std::mem::take(row))
        })
        .collect();
    keyed.sort_by(|a, b| match descending {
        false => a.0.cmp(&b.0),
        true => b.0.cmp(&a.0),
    });
    for (slot, (_, row)) in body.iter_mut().zip(keyed) {
        *slot = row;
    }
}

/// A cell's text as the table draws it, which is what the sort reads:
/// `**b**` is `b`, `[d](x)` is `d`, `[[m#n]]` is `m > n`, `<b>e</b>` is
/// `e`, a comment is nothing. Not as Obsidian draws them: an embed and an
/// image are their link's text and their alt text here, where Obsidian
/// sorts by what the embed shows; math is its source; and a footnote
/// reference is its label, where Obsidian has its number.
pub fn drawn_text(cell: &str) -> String {
    use scoria_markdown::{Inline, InlineKind};
    fn push(inlines: &[Inline<'_>], out: &mut String) {
        for inline in inlines {
            match &inline.kind {
                InlineKind::Text(t) | InlineKind::Code(t) => out.push_str(t),
                InlineKind::SoftBreak | InlineKind::HardBreak => out.push('\n'),
                // A tag draws nothing itself, but `<br>` is a line's end.
                InlineKind::Html(h) => {
                    if h.to_ascii_lowercase().starts_with("<br") {
                        out.push('\n');
                    }
                }
                InlineKind::Emphasis(c)
                | InlineKind::Strong(c)
                | InlineKind::Strikethrough(c)
                | InlineKind::Highlight { children: c, .. }
                | InlineKind::Link { children: c, .. }
                | InlineKind::Image { children: c, .. }
                | InlineKind::InlineFootnote(c) => push(c, out),
                InlineKind::Wikilink { body, .. } => {
                    let link = scoria_markdown::parse_linktext(body);
                    match link.alias {
                        Some(alias) => out.push_str(alias),
                        None => out.push_str(&body.trim_start_matches('#').replace('#', " > ")),
                    }
                }
                InlineKind::Tag(t) => {
                    out.push('#');
                    out.push_str(t);
                }
                InlineKind::Math { content, .. } => out.push_str(content),
                InlineKind::Comment(_) => {}
                InlineKind::FootnoteReference(label) => out.push_str(label),
            }
        }
    }
    // A cell is inline content whatever it starts with: behind a word, `#`
    // or `-` at its start opens no heading and no list.
    let source = format!("x {cell}");
    let doc = parse(&source);
    let mut out = String::new();
    match doc.blocks.first().map(|b| &b.kind) {
        Some(BlockKind::Paragraph { content }) if doc.blocks.len() == 1 => push(content, &mut out),
        _ => return cell.to_string(),
    }
    let drawn = out.strip_prefix('x').unwrap_or(&out);
    drawn.strip_prefix(' ').unwrap_or(drawn).to_string()
}

/// One step of a text's place in the sort's order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// White space, punctuation and symbols, before any digit: the ASCII
    /// ones by their place in [`MARKS`], the rest after them by code point.
    Mark(u32),
    /// A run of digits as a number: its length without leading zeros, then
    /// its digits, so `9` is before `10` and `03` is `3`.
    Number(usize, String),
    /// A letter, without its case and without its accent.
    Letter(char),
}

/// The ASCII characters that are neither digits nor letters, in the order
/// the sort has them (the default collation's, read off the collator
/// Obsidian 1.15.1 sorts with).
const MARKS: &str = "\t\n _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// Letters of Latin-1 and Latin Extended-A and -B that sort as the plain
/// letter each group starts with.
const ACCENTED: &[&str] = &[
    "aàáâãäåāăąǎǟǡǻȁȃȧ",
    "cçćĉċč",
    "dðďđ",
    "eèéêëēĕėęěȅȇȩ",
    "gĝğġģǧǵ",
    "hĥħȟ",
    "iìíîïĩīĭįǐȉȋ",
    "jĵǰ",
    "kķǩ",
    "lĺļľŀł",
    "nñńņňǹ",
    "oòóôõöøōŏőơǒǫǭǿȍȏȫȭȯȱ",
    "rŕŗřȑȓ",
    "sśŝşšſș",
    "tţťț",
    "uùúûüũūŭůűųưǔǖǘǚǜȕȗ",
    "wŵ",
    "yýÿŷȳ",
    "zźżž",
];

/// `text` as the sort compares it ([`collate`]).
fn keys(text: &str) -> Vec<Key> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                digits.push(d);
                chars.next();
            }
            let digits = digits.trim_start_matches('0');
            out.push(Key::Number(digits.len(), digits.to_string()));
            continue;
        }
        // The curly quotes are the straight ones, and two letters are two.
        let c = match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            'ß' => {
                out.extend([Key::Letter('s'), Key::Letter('s')]);
                continue;
            }
            'æ' | 'Æ' => {
                out.extend([Key::Letter('a'), Key::Letter('e')]);
                continue;
            }
            'œ' | 'Œ' => {
                out.extend([Key::Letter('o'), Key::Letter('e')]);
                continue;
            }
            c => c,
        };
        if c.is_alphabetic() {
            let lower = c.to_lowercase().next().unwrap_or(c);
            let plain = ACCENTED
                .iter()
                .find(|group| group.contains(lower))
                .and_then(|group| group.chars().next());
            out.push(Key::Letter(plain.unwrap_or(lower)));
        } else {
            let rank = MARKS.chars().position(|m| m == c);
            out.push(Key::Mark(
                rank.map_or(MARKS.len() as u32 + c as u32, |r| r as u32),
            ));
        }
    }
    out
}

/// How the table's sort orders two texts: as JavaScript's
/// `a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" })`
/// orders them in English, over the characters notes are written in.
/// White space, punctuation and symbols come first, then numbers by their
/// value, then letters; a letter's case and its accent make no difference
/// (`a`, `A` and `ä` are equal), and nothing is skipped, so the empty text
/// is first of all.
pub fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    keys(a).cmp(&keys(b))
}

fn swap_columns(t: &mut Table, a: usize, b: usize) {
    for r in &mut t.rows {
        r.swap(a, b);
    }
    t.alignments.swap(a, b);
}

/// What text typed into a cell is written as.
///
/// A bare `|` would split the cell in two and a newline would end the row,
/// so both are kept inside the cell they were typed in.
pub fn cell_text(typed: &str) -> String {
    let mut out = String::with_capacity(typed.len());
    let mut chars = typed.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' | '\r' => out.push(' '),
            // One already escaped stays as it is.
            '\\' if chars.peek() == Some(&'|') => {
                out.push('\\');
                out.push(chars.next().expect("peeked"));
            }
            '|' => out.push_str("\\|"),
            _ => out.push(c),
        }
    }
    out
}

/// A cell of a [`TextBuffer`]'s table that is being typed into, from the
/// click that opens it to the key that leaves it. Every key renders the
/// table again around the cell, and all of them are one undo step.
#[derive(Debug, Clone)]
pub struct TypedCell {
    /// Where the table starts, which no key in it moves.
    pub start: usize,
    /// The cell's row, the header being 0, and its column.
    pub row: usize,
    pub col: usize,
    table: Table,
    /// The table's bytes as they were last written.
    bytes: String,
    /// The bytes of the cell's text in the buffer.
    cell: Range<usize>,
    /// The undo history's depth when the cell opened.
    undo_base: usize,
    wrote: bool,
}

/// What [`TypedCell::write`] did to the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellWrite {
    /// Only the caret moved.
    Caret,
    /// The table was rewritten.
    Table,
    /// Nothing: the table's bytes are not the ones last written, so
    /// something else has changed the text and the cell is no longer open.
    Lost,
}

impl TypedCell {
    /// Opens the cell at `offset` on the table's bytes as they are, with
    /// nothing written: where a command has left the cursor, and where an
    /// undo has. A table Delete row left wider than its cells stays so
    /// until a key is typed, which renders it again as one step with the
    /// typing, or the cell is left for another (Obsidian 1.15.1,
    /// `table-callout-leftovers.mjs` `l03`: the widths were kept under the
    /// caret and through Escape, and went with the first letter, with Tab,
    /// Enter and Arrow Down). `None` outside the tables [`table_at`] finds.
    pub fn open_as_written(buf: &TextBuffer, offset: usize) -> Option<TypedCell> {
        let at = table_at(buf.text(), offset)?;
        let (row, col, start) = (at.row, at.col, at.span.start);
        let cell = at.cells.get(row)?.get(col)?.clone();
        let bytes = buf.text()[at.span].to_string();
        Some(TypedCell {
            start,
            row,
            col,
            table: at.table,
            bytes,
            cell,
            undo_base: buf.undo_depth(),
            wrote: false,
        })
    }

    /// Opens the cell at `offset`, and says whether the table was ragged
    /// and has been re-padded for it, as a step of its own: Obsidian 1.15.0
    /// pads a table on the first click into a cell, with nothing typed
    /// (`| A | B |` became `| A   | B   |`, the
    /// `inline-title-and-table-entry` probe of 2026-11-08). One already
    /// padded is left alone. `None` outside the tables [`table_at`] finds.
    pub fn open(buf: &mut TextBuffer, offset: usize) -> Option<(TypedCell, bool)> {
        let at = table_at(buf.text(), offset)?;
        let (row, col, start) = (at.row, at.col, at.span.start);
        // A row written with too few cells has nowhere to type.
        at.cells.get(row)?.get(col)?;
        let mut table = at.table;
        let text = table.rows[row][col].clone();
        let (bytes, cell) = table.type_cell(row, col, &text);
        let ragged = buf.text()[at.span.clone()] != bytes;
        if ragged {
            buf.edit(at.span, &bytes, EditKind::Other);
        }
        let open = TypedCell {
            start,
            row,
            col,
            table,
            bytes,
            cell: start + cell.start..start + cell.end,
            undo_base: buf.undo_depth(),
            wrote: false,
        };
        Some((open, ragged))
    }

    /// The cell's source.
    pub fn text(&self) -> &str {
        &self.table.rows[self.row][self.col]
    }

    /// Where the cell's text starts in the buffer.
    pub fn text_start(&self) -> usize {
        self.cell.start
    }

    /// Where the table ends, its last newline excluded.
    pub fn end(&self) -> usize {
        self.start + self.bytes.len()
    }

    /// The bytes of the table's header line.
    pub fn header(&self) -> Range<usize> {
        self.start..self.start + self.bytes.find('\n').unwrap_or(self.bytes.len())
    }

    /// Whether this is the table's last cell.
    pub fn is_last(&self) -> bool {
        self.row + 1 == self.table.rows.len() && self.col + 1 == self.table.columns()
    }

    /// Whether anything has been written since the cell opened.
    pub fn wrote(&self) -> bool {
        self.wrote
    }

    /// Writes `typed`, the cell's text as it is after a key, with the
    /// buffer's caret at byte `caret` of it.
    pub fn write(&mut self, buf: &mut TextBuffer, typed: &str, caret: usize) -> CellWrite {
        let range = self.start..self.end();
        if buf.text().get(range.clone()) != Some(self.bytes.as_str()) {
            return CellWrite::Lost;
        }
        let text = cell_text(typed);
        let caret = cell_text(&typed[..caret]).len().min(text.len());
        let mut new = None;
        if self.text() != text {
            let (bytes, cell) = self.table.type_cell(self.row, self.col, &text);
            self.cell = self.start + cell.start..self.start + cell.end;
            // A space typed at the end can leave the bytes as they are.
            new = Some(bytes).filter(|bytes| *bytes != self.bytes);
        }
        let head = self.cell.start + caret;
        let Some(new) = new else {
            buf.head = head;
            buf.anchor = head;
            return CellWrite::Caret;
        };
        buf.rewrite(range, &new, head, self.undo_base);
        self.bytes = new;
        self.wrote = true;
        CellWrite::Table
    }
}

/// What `text` typed into the empty cell at `at` replaces, and with what:
/// it takes the padding's place, one space either side of it and the cell
/// as wide as it was where there is room. For a table [`table_at`] does not
/// find, one inside a callout, whose other rows are left alone.
pub fn fill_empty_cell(source: &str, at: usize, text: &str) -> (Range<usize>, String) {
    let blank = |c: char| c == ' ' || c == '\t';
    let start = source[..at].trim_end_matches(blank).len();
    let end = source.len() - source[at..].trim_start_matches(blank).len();
    let room = (end - start).saturating_sub(width(text) + 2);
    (start..end, format!(" {text}{} ", " ".repeat(room)))
}

/// The table `editor:insert-table` writes: a blank line, then two by two
/// empty cells, with the cursor in the first header cell.
pub fn insert_table() -> TableEdit {
    let table = Table {
        alignments: vec![Alignment::None; 2],
        rows: vec![vec![String::new(); 2]; 2],
        floor: Vec::new(),
    };
    let text = format!("\n{}\n", table.render());
    // The cursor goes in the first header cell, just past its pipe.
    TableEdit {
        text,
        cursor: "\n|".len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `cmd` with the cursor at the first byte of `cell` in `src`.
    fn run(src: &str, cursor: &str, cmd: TableCommand) -> String {
        let offset = src.find(cursor).expect("the cursor text is in the table");
        let at = table_at(src, offset).expect("the cursor is in a table");
        let edit = apply(&at, cmd).expect("the command applies");
        let mut out = src.to_string();
        out.replace_range(at.span.clone(), &edit.text);
        out
    }

    const PADDED: &str = "| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n";

    /// Drags `from` into the gap `slot` and returns the document and where
    /// the cursor landed in it.
    fn dragged(src: &str, columns: bool, from: usize, slot: usize) -> Option<(String, usize)> {
        let at = table_at(src, 2).expect("a table");
        let edit = move_line(&at, columns, from, slot)?;
        let mut out = src.to_string();
        out.replace_range(at.span.clone(), &edit.text);
        Some((out, at.span.start + edit.cursor))
    }

    const THREE: &str =
        "| A | B | C |\n| --- | --- | --- |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n| 7 | 8 | 9 |\n";

    #[test]
    fn a_dragged_row_lands_in_the_gap_and_the_cursor_in_its_first_cell() {
        // Probe of 2026-11-08. The header is row 0, so the rows 1, 4 and 7 are 1, 2 and 3:
        // row 4 below 7, row 4 above 1, row 1 below 4, row 7 above 4.
        let (out, at) = dragged(THREE, false, 2, 4).unwrap();
        assert_eq!(
            out,
            "| A   | B   | C   |\n| --- | --- | --- |\n| 1   | 2   | 3   |\n| 7   | 8   | 9   |\n| 4   | 5   | 6   |\n"
        );
        assert_eq!(&out[at..at + 1], "4");
        let (out, _) = dragged(THREE, false, 2, 1).unwrap();
        assert!(out.contains("| 4   | 5   | 6   |\n| 1   | 2   | 3   |\n| 7   | 8   | 9   |\n"));
        let (out, _) = dragged(THREE, false, 1, 3).unwrap();
        assert!(out.contains("| 4   | 5   | 6   |\n| 1   | 2   | 3   |\n| 7   | 8   | 9   |\n"));
        let (out, _) = dragged(THREE, false, 3, 2).unwrap();
        assert!(out.contains("| 1   | 2   | 3   |\n| 7   | 8   | 9   |\n| 4   | 5   | 6   |\n"));
    }

    #[test]
    fn a_dragged_column_takes_its_alignment_and_the_cursor_goes_to_its_header() {
        let src = "| A | B | C |\n| --- | :-: | --: |\n| 1 | 2 | 3 |\n";
        let (out, at) = dragged(src, true, 1, 3).unwrap();
        assert_eq!(
            out,
            "| A   |   C |  B  |\n| --- | --: | :-: |\n| 1   |   3 |  2  |\n"
        );
        assert_eq!(&out[at..at + 3], " B ");
        let (out, _) = dragged(src, true, 1, 0).unwrap();
        assert!(out.starts_with("|  B  | A   |   C |\n| :-: | --- | --: |\n"));
    }

    #[test]
    fn the_header_is_a_row_that_can_be_dragged() {
        let (out, _) = dragged(THREE, false, 0, 2).unwrap();
        assert!(out.starts_with("| 1   | 2   | 3   |\n| --- | --- | --- |\n| A   | B   | C   |\n"));
    }

    #[test]
    fn the_plus_bars_append_a_row_below_and_a_column_to_the_right() {
        // The bytes and the cursor Obsidian 1.15.0 left after a click on
        // each bar, from the probe's `s08-add-buttons`.
        let src = "intro\n\n| A   | B   | C   |\n| --- | --- | --- |\n| 1   | 2   | 3   |\n| 4   | 5   | 6   |\n| 7   | 8   | 9   |\n\nafter\n";
        let at = table_at(src, src.find("| A").unwrap()).expect("a table");
        let row = append_line(&at, false).expect("a row appends");
        let mut out = src.to_string();
        out.replace_range(at.span.clone(), &row.text);
        assert_eq!(
            out,
            "intro\n\n| A   | B   | C   |\n| --- | --- | --- |\n| 1   | 2   | 3   |\n| 4   | 5   | 6   |\n| 7   | 8   | 9   |\n|     |     |     |\n\nafter\n"
        );
        // The new row's first cell, at the cell's start as every edit's
        // cursor is (Obsidian's sits at its end: the cell is empty).
        let cursor = at.span.start + row.cursor;
        assert_eq!(&out[cursor - 2..cursor + 5], "|     |");
        assert_eq!(out[..cursor].matches('\n').count(), 7);

        let col = append_line(&at, true).expect("a column appends");
        let mut out = src.to_string();
        out.replace_range(at.span.clone(), &col.text);
        assert_eq!(
            out,
            "intro\n\n| A   | B   | C   |     |\n| --- | --- | --- | --- |\n| 1   | 2   | 3   |     |\n| 4   | 5   | 6   |     |\n| 7   | 8   | 9   |     |\n\nafter\n"
        );
        // The new column's header cell, on the header line.
        let cursor = at.span.start + col.cursor;
        assert_eq!(&out[cursor - 2..cursor + 5], "|     |");
        assert_eq!(out[..cursor].matches('\n').count(), 2);
    }

    #[test]
    fn a_drop_that_changes_nothing_writes_nothing() {
        // Either gap beside the line, and a gap that is not there.
        assert!(dragged(THREE, false, 2, 2).is_none());
        assert!(dragged(THREE, false, 2, 3).is_none());
        assert!(dragged(THREE, true, 0, 1).is_none());
        assert!(dragged(THREE, false, 2, 9).is_none());
        assert_eq!(move_destination(3, 5), 4);
        assert_eq!(move_destination(3, 2), 2);
    }

    #[test]
    fn any_command_rewrites_the_whole_table() {
        // Obsidian pads every cell, however the table was written.
        assert_eq!(
            run("|A|B|\n|-|-|\n|1|2|\n|3|4|\n", "1", TableCommand::RowAfter),
            "| A   | B   |\n| --- | --- |\n| 1   | 2   |\n|     |     |\n| 3   | 4   |\n"
        );
        // Outer pipes are added to a table written without them.
        assert_eq!(
            run("A | B\n--- | ---\n1 | 2\n", "1 |", TableCommand::RowAfter),
            "| A   | B   |\n| --- | --- |\n| 1   | 2   |\n|     |     |\n"
        );
    }

    #[test]
    fn rows_are_added_moved_copied_and_deleted() {
        assert_eq!(
            run(PADDED, "1", TableCommand::RowBefore),
            "| A   | B   |\n| --- | --- |\n|     |     |\n| 1   | 2   |\n| 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "1", TableCommand::RowAfter),
            "| A   | B   |\n| --- | --- |\n| 1   | 2   |\n|     |     |\n| 3   | 4   |\n"
        );
        // The first body row changes places with the header, the delimiter
        // row staying where it is; the second swaps with the first.
        assert_eq!(
            run(PADDED, "1", TableCommand::RowUp),
            "| 1   | 2   |\n| --- | --- |\n| A   | B   |\n| 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "3", TableCommand::RowUp),
            "| A   | B   |\n| --- | --- |\n| 3   | 4   |\n| 1   | 2   |\n"
        );
        assert_eq!(
            run(PADDED, "1", TableCommand::RowDown),
            "| A   | B   |\n| --- | --- |\n| 3   | 4   |\n| 1   | 2   |\n"
        );
        assert_eq!(
            run(PADDED, "1", TableCommand::RowCopy),
            "| A   | B   |\n| --- | --- |\n| 1   | 2   |\n| 1   | 2   |\n| 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "1", TableCommand::RowDelete),
            "| A   | B   |\n| --- | --- |\n| 3   | 4   |\n"
        );
        // Deleting the header promotes the row below it.
        assert_eq!(
            run(PADDED, "A", TableCommand::RowDelete),
            "| 1   | 2   |\n| --- | --- |\n| 3   | 4   |\n"
        );
    }

    #[test]
    fn columns_are_added_moved_copied_and_deleted() {
        assert_eq!(
            run(PADDED, "A", TableCommand::ColBefore),
            "|     | A   | B   |\n| --- | --- | --- |\n|     | 1   | 2   |\n|     | 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "A", TableCommand::ColAfter),
            "| A   |     | B   |\n| --- | --- | --- |\n| 1   |     | 2   |\n| 3   |     | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "A", TableCommand::ColRight),
            "| B   | A   |\n| --- | --- |\n| 2   | 1   |\n| 4   | 3   |\n"
        );
        assert_eq!(
            run(PADDED, "B", TableCommand::ColLeft),
            "| B   | A   |\n| --- | --- |\n| 2   | 1   |\n| 4   | 3   |\n"
        );
        assert_eq!(
            run(PADDED, "A", TableCommand::ColCopy),
            "| A   | A   | B   |\n| --- | --- | --- |\n| 1   | 1   | 2   |\n| 3   | 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "A", TableCommand::ColDelete),
            "| B   |\n| --- |\n| 2   |\n| 4   |\n"
        );
    }

    /// A ragged table is re-padded as a click into a cell re-pads it, the
    /// cursor staying in the cell; one already padded is not touched.
    #[test]
    fn opening_a_cell_pads_a_ragged_table_and_only_that() {
        let text = "x\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4444 |\n\ny\n";
        let mut buf = TextBuffer::from_file(text);
        let (cell, ragged) = TypedCell::open(&mut buf, text.find("| 3").unwrap() + 2).unwrap();
        assert!(ragged);
        let padded = "x\n\n| A   | B    |\n| --- | ---- |\n| 1   | 2    |\n| 3   | 4444 |\n\ny\n";
        assert_eq!(buf.text(), padded);
        assert_eq!(
            (cell.text(), cell.text_start()),
            ("3", padded.find('3').unwrap())
        );
        let mut buf = TextBuffer::from_file(padded);
        let (_, ragged) = TypedCell::open(&mut buf, padded.find('4').unwrap()).unwrap();
        assert!(!ragged && !buf.can_undo());
        assert!(TypedCell::open(&mut buf, 0).is_none(), "no table there");
    }

    #[test]
    fn alignment_sets_the_delimiter_and_repads_the_column() {
        assert_eq!(
            run(PADDED, "B", TableCommand::AlignLeft),
            "| A   | B   |\n| --- | :-- |\n| 1   | 2   |\n| 3   | 4   |\n"
        );
        assert_eq!(
            run(PADDED, "B", TableCommand::AlignCenter),
            "| A   |  B  |\n| --- | :-: |\n| 1   |  2  |\n| 3   |  4  |\n"
        );
        assert_eq!(
            run(PADDED, "B", TableCommand::AlignRight),
            "| A   |   B |\n| --- | --: |\n| 1   |   2 |\n| 3   |   4 |\n"
        );
        // Wider columns grow the delimiter and keep the odd space right.
        let ragged = "| Long header | B |\n| --- | ------ |\n| x | yyyyyy |\n| z | w |\n";
        assert_eq!(
            run(ragged, "yyyyyy", TableCommand::AlignCenter),
            "| Long header |   B    |\n| ----------- | :----: |\n| x           | yyyyyy |\n| z           |   w    |\n"
        );
        assert_eq!(
            run(ragged, "yyyyyy", TableCommand::AlignRight),
            "| Long header |      B |\n| ----------- | -----: |\n| x           | yyyyyy |\n| z           |      w |\n"
        );
    }

    #[test]
    fn existing_alignments_survive_an_edit() {
        let aligned = "| A | B | C |\n| :-- | :-: | --: |\n| 1 | 2 | 3 |\n";
        assert_eq!(
            run(aligned, "A", TableCommand::RowAfter),
            "| A   |  B  |   C |\n| :-- | :-: | --: |\n|     |     |     |\n| 1   |  2  |   3 |\n"
        );
        // Alignment travels with the column it belongs to.
        assert_eq!(
            run(aligned, "A", TableCommand::ColRight),
            "|  B  | A   |   C |\n| :-: | :-- | --: |\n|  2  | 1   |   3 |\n"
        );
        assert_eq!(
            run(aligned, "A", TableCommand::ColCopy),
            "| A   | A   |  B  |   C |\n| :-- | :-- | :-: | --: |\n| 1   | 1   |  2  |   3 |\n"
        );
        assert_eq!(
            run(aligned, "A", TableCommand::ColDelete),
            "|  B  |   C |\n| :-: | --: |\n|  2  |   3 |\n"
        );
    }

    #[test]
    fn short_rows_are_filled_out_and_escapes_are_kept() {
        assert_eq!(
            run(
                "| A | B | C |\n| --- | --- | --- |\n| 1 |\n",
                "1",
                TableCommand::RowAfter
            ),
            "| A   | B   | C   |\n| --- | --- | --- |\n| 1   |     |     |\n|     |     |     |\n"
        );
        // `\|` keeps the cell whole, and the escape is written back.
        let escaped = "| a | b |\n| --- | --- |\n| x \\| y | [[Alpha]] |\n";
        assert_eq!(
            run(escaped, "Alpha", TableCommand::RowAfter),
            "| a      | b         |\n| ------ | --------- |\n| x \\| y | [[Alpha]] |\n|        |           |\n"
        );
    }

    #[test]
    fn a_header_the_parser_rejects_is_not_a_table() {
        // A `|` inside a code span splits a cell, so this header has three
        // cells against the delimiter's two and GFM makes it a paragraph.
        // Obsidian's table editor is looser and would rewrite it into a
        // three-column table; Scoria acts on what the parser calls a table,
        // so the command does not apply rather than turning prose into one.
        let rich = "| `a|b` | **bold** |\n| --- | --- |\n| x | y |\n";
        assert!(table_at(rich, rich.find("bold").unwrap()).is_none());
    }

    #[test]
    fn a_command_that_cannot_apply_writes_nothing() {
        let at = table_at(PADDED, PADDED.find('A').unwrap()).unwrap();
        // Nothing is above the header, nothing is left of the first column.
        assert_eq!(apply(&at, TableCommand::RowUp), None);
        assert_eq!(apply(&at, TableCommand::ColLeft), None);
        assert!(!applies(&at, TableCommand::RowUp));
        assert!(applies(&at, TableCommand::RowDown));
        // The first body row moves up, into the header's place, and the
        // last cannot move down.
        let at = table_at(PADDED, PADDED.find('1').unwrap()).unwrap();
        assert!(applies(&at, TableCommand::RowUp));
        assert!(applies(&at, TableCommand::RowDown));
        let at = table_at(PADDED, PADDED.find('3').unwrap()).unwrap();
        assert!(applies(&at, TableCommand::RowUp));
        assert!(!applies(&at, TableCommand::RowDown));
    }

    /// Obsidian 1.15.1, `table-menu.mjs` `t06` and `t09`: the rows and the
    /// commands of a table's edges, on the probe's own notes.
    #[test]
    fn the_edges_of_a_table_as_obsidian_1_15_1_has_them() {
        const MENU: &str = "Start.\n\n| Name | Qty | Note |\n| :--- | ---: | :---: |\n| pear | 10 | x |\n| Apple | 9 | y |\n| fig | 2 | z |\n\nEnd.\n";
        // Move row up in the first body row, and Move row down in the
        // header: the two change places.
        let swapped = "Start.\n\n| pear  |  10 |  x   |\n| :---- | --: | :--: |\n| Name  | Qty | Note |\n| Apple |   9 |  y   |\n| fig   |   2 |  z   |\n\nEnd.\n";
        assert_eq!(run(MENU, "10", TableCommand::RowUp), swapped);
        assert_eq!(run(MENU, "Qty", TableCommand::RowDown), swapped);
        // A new column is aligned as the cursor's.
        assert_eq!(
            run(MENU, "9", TableCommand::ColBefore),
            "Start.\n\n| Name  |     | Qty | Note |\n| :---- | --: | --: | :--: |\n| pear  |     |  10 |  x   |\n| Apple |     |   9 |  y   |\n| fig   |     |   2 |  z   |\n\nEnd.\n"
        );
        assert_eq!(
            run(MENU, "9", TableCommand::ColAfter),
            "Start.\n\n| Name  | Qty |     | Note |\n| :---- | --: | --: | :--: |\n| pear  |  10 |     |  x   |\n| Apple |   9 |     |  y   |\n| fig   |   2 |     |  z   |\n\nEnd.\n"
        );
        // The last column and the last row take the table with them.
        let one = "Start.\n\n| Only |\n| --- |\n| a |\n| b |\n\nEnd.\n";
        assert_eq!(
            run(one, "| a", TableCommand::ColDelete),
            "Start.\n\n\n\nEnd.\n"
        );
        let head = "Start.\n\n| H1 | H2 |\n| --- | --- |\n\nEnd.\n";
        assert_eq!(
            run(head, "H1", TableCommand::RowDelete),
            "Start.\n\n\n\nEnd.\n"
        );
        // What is hidden where: Move row up in the header alone, Move row
        // down in the last row, the column moves at the two ends.
        let hidden = |src: &str, cursor: &str| -> Vec<TableCommand> {
            let at = table_at(src, src.find(cursor).unwrap()).unwrap();
            [
                TableCommand::RowUp,
                TableCommand::RowDown,
                TableCommand::ColLeft,
                TableCommand::ColRight,
                TableCommand::RowDelete,
                TableCommand::ColDelete,
                TableCommand::SortAscending,
            ]
            .into_iter()
            .filter(|cmd| !applies(&at, *cmd))
            .collect()
        };
        use TableCommand::*;
        assert_eq!(hidden(MENU, "Qty"), [RowUp]);
        assert_eq!(hidden(MENU, "10"), []);
        assert_eq!(hidden(MENU, "2 "), [RowDown]);
        assert_eq!(hidden(MENU, "Apple"), [ColLeft]);
        assert_eq!(hidden(MENU, "y |\n| fig"), [ColRight]);
        assert_eq!(hidden(one, "| a"), [ColLeft, ColRight]);
        assert_eq!(hidden(head, "H1"), [RowUp, RowDown, ColLeft]);
    }

    /// The probe's own tables (`table-menu.mjs` `t04`): `cells` down the
    /// first column beside their place, sorted by a click in that column.
    fn sorted(cells: &[&str], descending: bool) -> Vec<String> {
        let mut src = String::from("| k | n |\n| --- | --- |\n");
        for (i, cell) in cells.iter().enumerate() {
            src.push_str(&format!("| {cell} | {} |\n", i + 1));
        }
        let cmd = match descending {
            false => TableCommand::SortAscending,
            true => TableCommand::SortDescending,
        };
        let at = table_at(&src, src.find("| 1 |").unwrap() - 1).expect("a table");
        assert_eq!(at.col, 0);
        let edit = apply(&at, cmd).expect("a sort applies");
        let after = table_at(&edit.text, 0).expect("still a table");
        after.table.rows[1..]
            .iter()
            .map(|r| format!("{}:{}", r[0], r[1]))
            .collect()
    }

    #[test]
    fn a_sort_orders_the_rows_as_obsidian_1_15_1_does() {
        // Numbers by their value.
        assert_eq!(
            sorted(&["10", "9", "2", "1", "100"], false),
            ["1:4", "2:3", "9:2", "10:1", "100:5"]
        );
        assert_eq!(
            sorted(&["10", "9", "2", "1", "100"], true),
            ["100:5", "10:1", "9:2", "2:3", "1:4"]
        );
        // Case makes no difference, and equal rows keep their order in
        // both directions.
        assert_eq!(
            sorted(&["b", "A", "a", "B", "C", "c"], false),
            ["A:2", "a:3", "b:1", "B:4", "C:5", "c:6"]
        );
        assert_eq!(
            sorted(&["b", "A", "a", "B", "C", "c"], true),
            ["C:5", "c:6", "b:1", "B:4", "A:2", "a:3"]
        );
        assert_eq!(
            sorted(&["x", "y", "x", "y", "x"], false),
            ["x:1", "x:3", "x:5", "y:2", "y:4"]
        );
        assert_eq!(
            sorted(&["x", "y", "x", "y", "x"], true),
            ["y:2", "y:4", "x:1", "x:3", "x:5"]
        );
        // Empty cells first, and last from Z to A.
        assert_eq!(
            sorted(&["b", "", "a", "", "c"], false),
            [":2", ":4", "a:3", "b:1", "c:5"]
        );
        assert_eq!(
            sorted(&["b", "", "a", "", "c"], true),
            ["c:5", "b:1", "a:3", ":2", ":4"]
        );
        // An accent makes no difference either.
        assert_eq!(
            sorted(&["ä", "z", "a", "é", "Z", "ö", "e", "o"], false),
            ["ä:1", "a:3", "é:4", "e:7", "ö:6", "o:8", "z:2", "Z:5"]
        );
        assert_eq!(
            sorted(&["ä", "z", "a", "é", "Z", "ö", "e", "o"], true),
            ["z:2", "Z:5", "ö:6", "o:8", "é:4", "e:7", "ä:1", "a:3"]
        );
        // Digits inside words, and a space before a digit.
        assert_eq!(
            sorted(&["item10", "item2", "Item1", "item1", "item 3"], false),
            ["item 3:5", "Item1:3", "item1:4", "item2:2", "item10:1"]
        );
        assert_eq!(
            sorted(&["item10", "item2", "Item1", "item1", "item 3"], true),
            ["item10:1", "item2:2", "Item1:3", "item1:4", "item 3:5"]
        );
        // Signs, decimals, leading zeros and units: no number is read
        // beyond a run of digits.
        let mixed = [
            "2", "apple", "10", "Banana", "-1", "1.5", "03", "1e3", "2 kg",
        ];
        assert_eq!(
            sorted(&mixed, false),
            ["-1:5", "1.5:6", "1e3:8", "2:1", "2 kg:9", "03:7", "10:3", "apple:2", "Banana:4"]
        );
        assert_eq!(
            sorted(&mixed, true),
            ["Banana:4", "apple:2", "10:3", "03:7", "2 kg:9", "2:1", "1e3:8", "1.5:6", "-1:5"]
        );
        let dates = ["2024-01-10", "2023-12-01", "2024-1-9", "10/02/2024"];
        assert_eq!(
            sorted(&dates, false),
            ["10/02/2024:4", "2023-12-01:2", "2024-1-9:3", "2024-01-10:1"]
        );
        assert_eq!(
            sorted(&dates, true),
            ["2024-01-10:1", "2024-1-9:3", "2023-12-01:2", "10/02/2024:4"]
        );
        // An escaped pipe stays in its cell.
        assert_eq!(
            sorted(&["b \\| z", "a \\| y", "c"], false),
            ["a \\| y:2", "b \\| z:1", "c:3"]
        );
        // Spaces around a cell's text are padding.
        assert_eq!(
            sorted(&[" b", "a ", "  c", "B"], false),
            ["a:2", "b:1", "B:4", "c:3"]
        );
    }

    #[test]
    fn a_sort_reads_the_cell_as_it_is_drawn() {
        // `t04` `markup`: the letters, not the marks around them.
        let marked = ["**b**", "[[c]]", "`a`", "[d](x)", "*e*", "~~f~~", "==g=="];
        assert_eq!(
            sorted(&marked, false),
            ["`a`:3", "**b**:1", "[[c]]:2", "[d](x):4", "*e*:5", "~~f~~:6", "==g==:7"]
        );
        assert_eq!(
            sorted(&marked, true),
            ["==g==:7", "~~f~~:6", "*e*:5", "[d](x):4", "[[c]]:2", "**b**:1", "`a`:3"]
        );
        // `t07`, the cells Scoria draws as Obsidian does, in Obsidian's order.
        let drawn = [
            "b",
            "[a2](zzz)",
            "<b>e</b>",
            "#h",
            "%%x%%j",
            "\\*k",
            "&amp;l",
            "[[m#n]]",
            "`o`",
            "<br>p",
            "_f_",
            "***r***",
            "https://example.invalid/v",
        ];
        assert_eq!(
            sorted(&drawn, false),
            [
                "<br>p:10",
                "\\*k:6",
                "&amp;l:7",
                "#h:4",
                "[a2](zzz):2",
                "b:1",
                "<b>e</b>:3",
                "_f_:11",
                "https://example.invalid/v:13",
                "%%x%%j:5",
                "[[m#n]]:8",
                "`o`:9",
                "***r***:12",
            ]
        );
        assert_eq!(drawn_text("[[m#n]]"), "m > n");
        assert_eq!(drawn_text("[[z|shown]]"), "shown");
        assert_eq!(drawn_text("# not a heading"), "# not a heading");
        assert_eq!(drawn_text("- not a list"), "- not a list");
        assert_eq!(drawn_text(""), "");
    }

    #[test]
    fn a_sort_keeps_the_header_and_rewrites_the_table() {
        // `t04` `second`: by the right-aligned column, from its second row.
        let src = "| Name | Qty | Note |\n| :--- | ---: | :---: |\n| pear | 10 | x |\n| Apple | 9 | y |\n| fig | 2 | z |\n";
        let at = table_at(src, src.find('9').unwrap()).unwrap();
        let edit = apply(&at, TableCommand::SortAscending).unwrap();
        assert_eq!(
            edit.text,
            "| Name  | Qty | Note |\n| :---- | --: | :--: |\n| fig   |   2 |  z   |\n| Apple |   9 |  y   |\n| pear  |  10 |  x   |"
        );
        // The cursor stays in the cell it was in: the second row's.
        let after = table_at(&edit.text, edit.cursor).unwrap();
        assert_eq!((after.row, after.col), (2, 1));
        // From the header's cell the header stays first all the same.
        let src = "| k | n |\n| --- | --- |\n| b | 1 |\n| c | 2 |\n| a | 3 |\n";
        assert_eq!(
            run(src, "k", TableCommand::SortDescending),
            "| k   | n   |\n| --- | --- |\n| c   | 2   |\n| b   | 1   |\n| a   | 3   |\n"
        );
        // A table in order, and one of a header alone, are re-padded.
        assert_eq!(
            run(
                "| k | n |\n|---|---|\n| a | 1 |\n| b | 2 |\n",
                "a",
                TableCommand::SortAscending
            ),
            "| k   | n   |\n| --- | --- |\n| a   | 1   |\n| b   | 2   |\n"
        );
        assert_eq!(
            run(
                "| H1 | H2 |\n| --- | --- |\n",
                "H1",
                TableCommand::SortAscending
            ),
            "| H1  | H2  |\n| --- | --- |\n"
        );
        // A ragged table written without its outer pipes.
        assert_eq!(
            run(
                "h1|h2\n-|-\nb|1\nlonger a|2\n",
                "b",
                TableCommand::SortDescending
            ),
            "| h1       | h2  |\n| -------- | --- |\n| longer a | 2   |\n| b        | 1   |\n"
        );
    }

    #[test]
    fn the_sort_collates_as_the_default_collation_does() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        // Read off `Intl.Collator(undefined, { numeric: true, sensitivity:
        // "base" })` in the node Obsidian's probes run on.
        for (a, b, want) in [
            ("a", "A", Equal),
            ("ä", "a", Equal),
            ("03", "3", Equal),
            ("00", "0", Equal),
            ("a1", "a01", Equal),
            ("ß", "ss", Equal),
            ("æ", "ae", Equal),
            ("\u{201c}", "\"", Equal),
            ("1.5", "1e3", Less),
            ("item 3", "item1", Less),
            ("-1", "1", Less),
            ("a b", "ab", Less),
            ("a-b", "ab", Less),
            ("", " ", Less),
            ("é", "f", Less),
            ("\n", " ", Less),
            ("\t", "_", Less),
            ("x2", "x02a", Less),
            ("1", "a", Less),
            ("1,000", "1000", Less),
            ("$", "0", Less),
            ("~", "$", Less),
            ("a1b", "a01a", Greater),
            ("0", "", Greater),
            ("я", "z", Greater),
        ] {
            assert_eq!(collate(a, b), want, "{a:?} against {b:?}");
        }
    }

    #[test]
    fn the_cursor_is_found_in_the_right_cell() {
        let at = table_at(PADDED, PADDED.find('4').unwrap()).unwrap();
        assert_eq!((at.row, at.col), (2, 1));
        // The delimiter belongs to the header, whose alignment it carries.
        let at = table_at(PADDED, PADDED.find("---").unwrap()).unwrap();
        assert_eq!(at.row, 0);
        // Text outside any table is not in one.
        let src = "para\n\n| A |\n| --- |\n| 1 |\n\nafter\n";
        assert!(table_at(src, 0).is_none());
        assert!(table_at(src, src.find("after").unwrap()).is_none());
        assert!(table_at(src, src.find('1').unwrap()).is_some());
    }

    #[test]
    fn typed_cell_text_keeps_the_row_whole() {
        assert_eq!(cell_text("plain"), "plain");
        // A bare pipe would split the cell; an escaped one is already safe.
        assert_eq!(cell_text("x|y"), "x\\|y");
        assert_eq!(cell_text("x\\|y"), "x\\|y");
        assert_eq!(cell_text("a|b|c"), "a\\|b\\|c");
        // A newline would end the row.
        assert_eq!(cell_text("two\nlines"), "two lines");
        assert_eq!(cell_text("`a|b`"), "`a\\|b`");
    }

    /// Types `keys` one at a time into the empty second cell of the last
    /// row and returns the table after each, the caret's column in its row
    /// checked against the probe's.
    fn typed(src: &str, keys: &str, carets: &[usize]) -> Vec<String> {
        let at = table_at(src, 0).expect("a table");
        // The click has padded the table already.
        let mut table = table_at(&at.table.render(), 0).unwrap().table;
        let row = table.rows.len() - 1;
        let mut text = String::new();
        keys.chars()
            .enumerate()
            .map(|(ix, key)| {
                text.push(key);
                let (out, cell) = table.type_cell(row, 1, &text);
                assert_eq!(&out[cell.clone()], text);
                let line = out[..cell.end].rfind('\n').unwrap() + 1;
                assert_eq!(cell.end - line, carets[ix], "the caret after {text:?}");
                out
            })
            .collect()
    }

    /// The rows Obsidian 1.15.1 showed after each of `x`, `y`, a space and
    /// `z`, and the file at the end (`table-empty-cell.mjs`, `s01`).
    #[test]
    fn each_key_in_an_empty_cell_pads_the_whole_table() {
        let last = |tables: &[String]| -> Vec<String> {
            let rows = tables.iter().map(|t| t.lines().last().unwrap());
            rows.map(str::to_string).collect()
        };
        for src in [
            "| A   | B   |\n| --- | --- |\n| 1   |     |",
            "| A | B |\n| --- | --- |\n| 1 | |",
            "|A|B|\n|---|---|\n|1||",
            "A | B\n--- | ---\n1 | ",
        ] {
            let out = typed(src, "xy z", &[9, 10, 11, 12]);
            assert_eq!(
                last(&out),
                [
                    "| 1   | x   |",
                    "| 1   | xy  |",
                    "| 1   | xy  |",
                    "| 1   | xy z |"
                ]
            );
            assert_eq!(out[1], "| A   | B   |\n| --- | --- |\n| 1   | xy  |");
            assert_eq!(out[3], "| A   | B    |\n| --- | ---- |\n| 1   | xy z |");
        }
        let wide = "| A    | Bigger head |\n| ---- | ----------- |\n| 1    |             |";
        assert_eq!(
            typed(wide, "xy z", &[9, 10, 11, 12])[3],
            "| A   | Bigger head |\n| --- | ----------- |\n| 1   | xy z        |"
        );
        let right = "| A   |   B |\n| --- | --: |\n| 1   |     |";
        let out = typed(right, "xy z", &[11, 11, 11, 12]);
        assert_eq!(
            last(&out),
            [
                "| 1   |   x |",
                "| 1   |  xy |",
                "| 1   | xy  |",
                "| 1   | xy z |"
            ]
        );
        assert!(out[3].starts_with("| A   |    B |\n| --- | ---: |\n"));
        let centre = "| A   |  B  |\n| --- | :-: |\n| 1   |     |";
        let out = typed(centre, "xy z", &[10, 10, 11, 12]);
        assert_eq!(
            last(&out),
            [
                "| 1   |  x  |",
                "| 1   | xy  |",
                "| 1   | xy  |",
                "| 1   | xy z |"
            ]
        );
        assert!(out[3].starts_with("| A   |  B   |\n| --- | :--: |\n"));
    }

    /// Opens the cell at `at` and writes each of `texts` in turn, the caret
    /// at its end.
    fn type_at(buf: &mut TextBuffer, at: usize, texts: &[&str]) -> TypedCell {
        let (mut cell, _) = TypedCell::open(buf, at).expect("a cell");
        for text in texts {
            assert_ne!(cell.write(buf, text, text.len()), CellWrite::Lost);
        }
        cell
    }

    #[test]
    fn a_word_typed_in_a_cell_is_one_undo_step_and_keeps_the_files_endings() {
        let file = "é\r\n\r\n| A | B |\r\n| --- | --- |\r\n| 1 | |\r\n\r\nend\r\n";
        let mut buf = TextBuffer::from_file(file);
        let at = buf.text().find("| |").unwrap() + 1;
        let (mut cell, ragged) = TypedCell::open(&mut buf, at).unwrap();
        assert!(ragged && !cell.wrote());
        let padded = buf.text().to_string();
        assert_eq!(buf.undo_depth(), 1);
        for text in ["x", "xy", "xy ", "xy |"] {
            cell.write(&mut buf, text, text.len());
        }
        assert_eq!(
            buf.file_contents(),
            "é\r\n\r\n| A   | B     |\r\n| --- | ----- |\r\n| 1   | xy \\| |\r\n\r\nend\r\n"
        );
        // The caret counts the escape the pipe is written with.
        assert_eq!(
            &buf.text()[..buf.head],
            &buf.text()[..cell.text_start() + 5]
        );
        assert_eq!(buf.undo_depth(), 2);
        assert!(buf.undo());
        assert_eq!(buf.text(), padded);
        assert!(buf.undo());
        assert_eq!(buf.file_contents(), file);
        assert!(buf.redo() && buf.redo());
        assert!(buf.text().contains("| 1   | xy \\| |"));
    }

    /// Obsidian 1.15.1, `table-menu.mjs` `t03`, `t06` and
    /// `table-callout-leftovers.mjs` `l03`, on the probes' own notes: Delete
    /// row leaves every column as wide as the table's cells made it with
    /// the row still there, whatever was written, and the cursor in the
    /// row above.
    #[test]
    fn delete_row_keeps_the_widths_and_goes_to_the_row_above() {
        // The note after, and the line and the column the cursor is at.
        let run = |src: &str, cursor: &str| -> (String, usize, usize) {
            let mut buf = TextBuffer::from_file(src);
            assert!(buf.table_command_at(src.find(cursor).unwrap(), TableCommand::RowDelete));
            let c = buf.cursor_at(buf.head);
            (buf.text().to_string(), c.line, c.col)
        };
        const WIDE: &str = "Start.\n\n| Name | Qty |\n| --- | --- |\n| a very long cell | 1 |\n| b | 2 |\n| c | 3 |\n\nEnd.\n";
        let wide = "Start.\n\n| Name             | Qty |\n| ---------------- | --- |\n| b                | 2   |\n| c                | 3   |\n\nEnd.\n";
        assert_eq!(run(WIDE, "a very"), (wide.to_string(), 2, 2));
        // A second Delete row has only the cells that are left to measure.
        assert_eq!(
            run(wide, "b  ").0,
            "Start.\n\n| Name | Qty |\n| ---- | --- |\n| c    | 3   |\n\nEnd.\n"
        );
        const MENU: &str = "Start.\n\n| Name | Qty | Note |\n| :--- | ---: | :---: |\n| pear | 10 | x |\n| Apple | 9 | y |\n| fig | 2 | z |\n\nEnd.\n";
        assert_eq!(
            run(MENU, "9"),
            ("Start.\n\n| Name  | Qty | Note |\n| :---- | --: | :--: |\n| pear  |  10 |  x   |\n| fig   |   2 |  z   |\n\nEnd.\n".to_string(), 4, 11)
        );
        // The header deleted: the row below takes its place and the cursor.
        assert_eq!(
            run(MENU, "Qty"),
            ("Start.\n\n| pear  |  10 |  x   |\n| :---- | --: | :--: |\n| Apple |   9 |  y   |\n| fig   |   2 |  z   |\n\nEnd.\n".to_string(), 2, 11)
        );
        const TWO: &str = "Start.\n\n| a | b |\n| --- | --- |\n| x | the widest cell here |\n| long first | y |\n| z | w |\n\nEnd.\n";
        assert_eq!(
            run(TWO, "x "),
            ("Start.\n\n| a          | b                    |\n| ---------- | -------------------- |\n| long first | y                    |\n| z          | w                    |\n\nEnd.\n".to_string(), 2, 2)
        );
        assert_eq!(
            run(TWO, "long"),
            ("Start.\n\n| a          | b                    |\n| ---------- | -------------------- |\n| x          | the widest cell here |\n| z          | w                    |\n\nEnd.\n".to_string(), 4, 2)
        );
        assert_eq!(
            run(TWO, "z "),
            ("Start.\n\n| a          | b                    |\n| ---------- | -------------------- |\n| x          | the widest cell here |\n| long first | y                    |\n\nEnd.\n".to_string(), 5, 2)
        );
        const ALIGNED: &str = "Start.\n\n| Name | Qty | Note |\n| :--- | ---: | :---: |\n| a very long cell | 1000000 | centred words |\n| b | 2 | y |\n\nEnd.\n";
        assert_eq!(
            run(ALIGNED, "a very").0,
            "Start.\n\n| Name             |     Qty |     Note      |\n| :--------------- | ------: | :-----------: |\n| b                |       2 |       y       |\n\nEnd.\n"
        );
        const HEAD: &str =
            "Start.\n\n| a very long header | Qty |\n| --- | --- |\n| b | 2 |\n| c | 3 |\n\nEnd.\n";
        assert_eq!(
            run(HEAD, "a very").0,
            "Start.\n\n| b                  | 2   |\n| ------------------ | --- |\n| c                  | 3   |\n\nEnd.\n"
        );
        // The width is counted in characters, an escaped pipe's two.
        const CJK: &str =
            "Start.\n\n| k | n |\n| --- | --- |\n| 日本語日本語 | 1 |\n| b \\| c | 2 |\n\nEnd.\n";
        assert_eq!(
            run(CJK, "日").0,
            "Start.\n\n| k      | n   |\n| ------ | --- |\n| b \\| c | 2   |\n\nEnd.\n"
        );
        assert_eq!(
            run(CJK, "b ").0,
            "Start.\n\n| k      | n   |\n| ------ | --- |\n| 日本語日本語 | 1   |\n\nEnd.\n"
        );
        // An id under the table stays under what is left of it (`l04`).
        const ID: &str = "Start.\n\n| Only |\n| --- |\n| a |\n^tbl\n\nEnd.\n";
        assert_eq!(
            run(ID, "Only").0,
            "Start.\n\n| a    |\n| ---- |\n^tbl\n\nEnd.\n"
        );
        assert_eq!(
            run(ID, "a |").0,
            "Start.\n\n| Only |\n| ---- |\n^tbl\n\nEnd.\n"
        );
    }

    /// `l03`: the columns Delete row left wide stay wide while the cursor
    /// rests in a cell, and the first letter typed there renders the
    /// table to its cells again, as one step with the letter. Undo takes
    /// that step back to the wide table, and one more the deleted row.
    #[test]
    fn a_cell_opened_after_delete_row_writes_nothing_until_a_key() {
        const WIDE: &str = "Start.\n\n| Name | Qty |\n| --- | --- |\n| a very long cell | 1 |\n| b | 2 |\n| c | 3 |\n\nEnd.\n";
        let wide = "Start.\n\n| Name             | Qty |\n| ---------------- | --- |\n| b                | 2   |\n| c                | 3   |\n\nEnd.\n";
        let mut buf = TextBuffer::from_file(WIDE);
        assert!(buf.table_command_at(WIDE.find("a very").unwrap(), TableCommand::RowDelete));
        let mut cell = TypedCell::open_as_written(&buf, buf.head).unwrap();
        assert_eq!((buf.text(), buf.undo_depth()), (wide, 1));
        assert_eq!((cell.row, cell.col, cell.text()), (0, 0, "Name"));
        assert_eq!(
            &buf.text()[cell.text_start()..cell.text_start() + 4],
            "Name"
        );
        // The caret moved in the cell, and the cell left, write nothing.
        assert_eq!(cell.write(&mut buf, "Name", 2), CellWrite::Caret);
        assert_eq!((buf.text(), buf.undo_depth()), (wide, 1));
        assert_eq!(cell.write(&mut buf, "xName", 1), CellWrite::Table);
        assert_eq!(cell.write(&mut buf, "xyName", 2), CellWrite::Table);
        assert_eq!(
            buf.text(),
            "Start.\n\n| xyName | Qty |\n| ------ | --- |\n| b      | 2   |\n| c      | 3   |\n\nEnd.\n"
        );
        assert_eq!(buf.undo_depth(), 2);
        assert!(buf.undo());
        assert_eq!(buf.text(), wide);
        // Open again where the undo left the cursor: still nothing written.
        assert!(TypedCell::open_as_written(&buf, buf.head).is_some());
        assert_eq!((buf.text(), buf.undo_depth()), (wide, 1));
        assert!(buf.undo());
        assert_eq!(buf.file_contents(), WIDE);
        // A step into another cell pads the table, as a click does.
        assert!(buf.redo());
        let at = buf.text().find("| b").unwrap() + 2;
        let (_, ragged) = TypedCell::open(&mut buf, at).unwrap();
        assert!(ragged);
        assert_eq!(
            buf.text(),
            "Start.\n\n| Name | Qty |\n| ---- | --- |\n| b    | 2   |\n| c    | 3   |\n\nEnd.\n"
        );
        // A row with too few cells has nowhere to type, and outside a
        // table there is no cell.
        assert!(TypedCell::open_as_written(&buf, 0).is_none());
    }

    /// Obsidian 1.15.1, `table-callout-leftovers.mjs` `l05`, `l06`: a table
    /// indented by one to three spaces is lines of text in Live Preview.
    /// No table command is offered with the caret in it, and one run by
    /// its id writes nothing.
    #[test]
    fn an_indented_table_is_not_edited_in_place() {
        for pad in [" ", "  ", "   "] {
            let src = format!(
                "Start.\n\n{pad}| Name | Qty |\n{pad}| --- | --- |\n{pad}| pear | 10 |\n{pad}| fig | 2 |\n\nEnd.\n"
            );
            assert!(tables(&src).is_empty(), "{pad:?}");
            for at in 0..src.len() {
                assert!(table_at(&src, at).is_none(), "{pad:?} at {at}");
            }
            let mut buf = TextBuffer::from_file(&src);
            buf.set_cursor(src.find("pear").unwrap(), None);
            assert!(!buf.table_command_applies(TableCommand::RowAfter));
            assert!(!buf.table_command(TableCommand::RowAfter));
            assert!(TypedCell::open(&mut buf, src.find("pear").unwrap()).is_none());
            assert_eq!((buf.text(), buf.undo_depth()), (src.as_str(), 0));
        }
        let src = "Start.\n\n| Name | Qty |\n| --- | --- |\n| pear | 10 |\n";
        assert_eq!(tables(src).len(), 1);
        assert!(edited_in_place("| a |\n| - |", 0));
    }

    #[test]
    fn a_second_visit_to_a_cell_is_a_second_step() {
        let mut buf = TextBuffer::from_file("| A   |\n| --- |\n|     |\n");
        let at = 17;
        type_at(&mut buf, at, &["o", "on", "one"]);
        type_at(&mut buf, at, &["one ", "one t"]);
        assert_eq!(buf.text(), "| A     |\n| ----- |\n| one t |\n");
        assert_eq!(buf.undo_depth(), 2);
        buf.undo();
        assert_eq!(buf.text(), "| A   |\n| --- |\n| one |\n");
    }

    #[test]
    fn a_cell_deleted_back_to_nothing_leaves_nothing_to_undo() {
        let file = "| A   | B   |\n| --- | --- |\n| 1   |     |\n";
        let mut buf = TextBuffer::from_file(file);
        let at = file.len() - 3;
        let mut cell = type_at(&mut buf, at, &["wide", "wid", ""]);
        assert_eq!((buf.text(), buf.undo_depth()), (file, 0));
        // Something else writing in the table closes the cell.
        buf.edit(2..3, "Q", EditKind::Other);
        assert_eq!(cell.write(&mut buf, "x", 1), CellWrite::Lost);
        assert!(buf.text().starts_with("| Q   | B   |"));
    }

    #[test]
    fn a_typed_cell_reads_back_as_what_was_typed() {
        let src = "| é | 字 |\n| :-- | --: |\n| ü |  |\n| `a\\|b` | x |";
        let mut table = table_at(src, 0).unwrap().table;
        for text in ["字é", "a\\|b", "\u{1f469}\u{200d}\u{1f52c} q", ""] {
            let (out, cell) = table.type_cell(1, 1, text);
            assert_eq!(&out[cell], text);
            let again = table_at(&out, 0).expect("still a table").table;
            assert_eq!(again, table, "{text:?}");
        }
        // Emptied, the table is what the padding alone makes it.
        assert_eq!(table.render(), table_at(src, 0).unwrap().table.render());
    }

    #[test]
    fn a_nested_empty_cell_is_filled_in_place_of_its_padding() {
        let fill = |src: &str, at: usize, text: &str| {
            let (range, new) = fill_empty_cell(src, at, text);
            let mut out = src.to_string();
            out.replace_range(range, &new);
            out
        };
        assert_eq!(fill("> | 1   |     |", 9, "xy"), "> | 1   | xy  |");
        assert_eq!(fill("> | 1   |     |", 9, "é字"), "> | 1   | é字  |");
        assert_eq!(fill("> |1||", 5, "xy"), "> |1| xy |");
        assert_eq!(fill("> | 1 | |", 7, "long one"), "> | 1 | long one |");
    }

    #[test]
    fn insert_writes_an_empty_two_by_two_table() {
        let edit = insert_table();
        assert_eq!(edit.text, "\n|     |     |\n| --- | --- |\n|     |     |\n");
        assert_eq!(&edit.text[edit.cursor..edit.cursor + 5], "     ");
    }

    #[test]
    fn the_cursor_lands_in_the_cell_it_was_in() {
        // The cell the cursor was in, in the rewritten table.
        let at = table_at(PADDED, PADDED.find('4').unwrap()).unwrap();
        let edit = apply(&at, TableCommand::RowCopy).unwrap();
        assert_eq!(&edit.text[edit.cursor..edit.cursor + 1], "4");
        let at = table_at(PADDED, PADDED.find('A').unwrap()).unwrap();
        let edit = apply(&at, TableCommand::ColAfter).unwrap();
        // The new column is empty, and the cursor sits in it.
        assert_eq!(&edit.text[edit.cursor..edit.cursor + 3], "   ");
        // A multibyte cell still lands on a character boundary.
        let wide = "| é | b |\n| --- | --- |\n| ü | x |\n";
        let at = table_at(wide, wide.find('x').unwrap()).unwrap();
        let edit = apply(&at, TableCommand::RowAfter).unwrap();
        assert!(edit.text.is_char_boundary(edit.cursor));
    }
}
