//! The editor's text model, free of gpui: one `String` buffer with a line
//! index, the selections over it, the undo history, and the edits the
//! editing commands plan.
//!
//! The source editor is a GPUI view, but the bytes it writes back to the
//! vault are decided here, where they can be tested without a window. That
//! is what the Writer gate needs: the vault round-trips byte-identical, so
//! every path from a keystroke to a file's bytes has to be drivable from a
//! test (`tests/writer_roundtrip.rs`).
//!
//! [`TextBuffer`] holds `\n` line endings; a file's own ending and byte
//! order mark are remembered at load and restored by
//! [`TextBuffer::file_contents`], so a save changes nothing but the edited
//! bytes.

pub mod autopair;
pub mod bidi;
pub mod blink;
mod buffer;
pub mod count;
pub mod find;
pub mod format;
pub mod gutter;
pub mod lists;
pub mod marks;
pub mod merge;
mod plan;
pub mod table;
pub mod vim;
pub mod wrap;

pub use buffer::{
    ceil_grapheme_boundary, char_class, floor_grapheme_boundary, is_grapheme_boundary,
    nearest_grapheme_boundary, next_grapheme_boundary, next_word_end, prev_grapheme_boundary,
    prev_word_start, Cursor, Cursors, EditKind, FileText, Sel, Takes, TextBuffer,
};
pub use format::BlockInsert;
pub use format::{LinePrefix, LinkSyntax};
pub use plan::{indent_plan, newline_plan, shifted};
