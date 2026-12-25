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

/// A table as the commands work on it: the header is row 0. The first body
/// row does not move up into it: Obsidian 1.15.0 hides "Move row up" there
/// (the palette on the gate vault, 2026-11-08), where the 1.14.4 plugin
/// probe had recorded a swap with the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub alignments: Vec<Alignment>,
    /// The header first, then the body rows, every row the same width.
    pub rows: Vec<Vec<String>>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Every table in `text`, by the bytes it covers, from one parse.
pub fn tables(text: &str) -> Vec<Range<usize>> {
    parse(text)
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Table { .. }))
        .map(|b| b.span.start..b.span.end)
        .collect()
}

/// The table containing `offset`, parsed from `text`.
///
/// The cursor counts as inside the table anywhere in its lines, the
/// delimiter row included; a cursor on the delimiter is treated as being in
/// the header, which is the row its alignment belongs to.
pub fn table_at(text: &str, offset: usize) -> Option<TableAt> {
    let doc = parse(text);
    let block = doc.blocks.iter().find(|b| {
        matches!(b.kind, BlockKind::Table { .. }) && (b.span.start..=b.span.end).contains(&offset)
    })?;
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
/// cannot apply — deleting the only column, or moving the first column
/// left.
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
            // Row 1 is the first body row; the header is not a row it can
            // change places with.
            if row <= 1 {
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
            // one below, and the last row standing cannot go.
            if rows <= 1 {
                return None;
            }
            t.rows.remove(row);
            row = row.min(t.rows.len() - 1);
        }
        TableCommand::ColBefore => {
            insert_column(&mut t, col, Alignment::None, None);
        }
        TableCommand::ColAfter => {
            insert_column(&mut t, col + 1, Alignment::None, None);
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
            if cols <= 1 {
                return None;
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
    }
    let text = t.render();
    let cursor = t.cursor_at(&text, row, col.min(t.columns() - 1));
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
    apply(
        &at,
        if columns {
            TableCommand::ColAfter
        } else {
            TableCommand::RowAfter
        },
    )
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
        // The first body row has nowhere to go: it does not swap with the
        // header (Obsidian 1.15.0 hides the command there). The second
        // swaps with the first.
        let first = table_at(PADDED, PADDED.find('1').unwrap()).unwrap();
        assert_eq!(apply(&first, TableCommand::RowUp), None);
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
        // The first body row cannot move up either, and the last cannot
        // move down.
        let at = table_at(PADDED, PADDED.find('1').unwrap()).unwrap();
        assert!(!applies(&at, TableCommand::RowUp));
        assert!(applies(&at, TableCommand::RowDown));
        let at = table_at(PADDED, PADDED.find('3').unwrap()).unwrap();
        assert!(applies(&at, TableCommand::RowUp));
        assert!(!applies(&at, TableCommand::RowDown));
        let one = "| A |\n| --- |\n| 1 |\n";
        let at = table_at(one, one.find('1').unwrap()).unwrap();
        assert_eq!(apply(&at, TableCommand::ColDelete), None);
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
