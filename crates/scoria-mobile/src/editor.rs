//! Mobile editor session backed by [`scoria_text::TextBuffer`].
//!
//! Converts between UTF-16 code-unit selections used by iOS (`UITextView`) and
//! Android (`TextFieldValue`) and `TextBuffer`'s UTF-8 byte coordinates while
//! preserving original CRLF line endings and UTF-8 BOMs across saves.

use crate::MobileError;
use scoria_formats::config::AppConfig;
use scoria_text::count::count_note;
use scoria_text::{BlockInsert, EditKind, LinePrefix, LinkSyntax, TextBuffer};
use serde::Serialize;

/// Snapshot returned to mobile UI after opening, typing, or running a toolbar action.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EditorState {
    pub path: String,
    pub text: String,
    pub sel_start_utf16: usize,
    pub sel_end_utf16: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub crlf: bool,
    pub bom: bool,
    pub words: usize,
    pub chars: usize,
}

/// Active note buffer owned by a [`crate::MobileVault`] session.
pub struct MobileEditor {
    path: String,
    buf: TextBuffer,
}

impl MobileEditor {
    /// Loads raw note bytes (preserving line endings and BOM) into a [`TextBuffer`].
    pub fn from_raw(path: String, raw: &str) -> Self {
        Self {
            path,
            buf: TextBuffer::from_file(raw),
        }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn is_dirty(&self) -> bool {
        self.buf.is_dirty()
    }

    /// Returns the byte-preserving contents (`crlf` + `bom` restored) for disk save.
    pub fn file_contents(&self) -> String {
        self.buf.file_contents()
    }

    pub fn mark_saved(&mut self) {
        self.buf.mark_saved();
    }

    pub fn state(&self) -> EditorState {
        let text = self.buf.text();
        let (start_byte, end_byte) = ordered_range(self.buf.anchor, self.buf.head);
        let counts = count_note(text);
        EditorState {
            path: self.path.clone(),
            text: text.to_string(),
            sel_start_utf16: byte_to_utf16(text, start_byte),
            sel_end_utf16: byte_to_utf16(text, end_byte),
            can_undo: self.buf.can_undo(),
            can_redo: self.buf.can_redo(),
            dirty: self.buf.is_dirty(),
            crlf: self.buf.crlf(),
            bom: self.buf.bom(),
            words: counts.words,
            chars: counts.chars,
        }
    }

    /// Synchronizes full-text updates from a native text field into `TextBuffer`
    /// as a minimal single diff edit so undo/redo stays granular.
    pub fn sync_text(
        &mut self,
        new_text: &str,
        sel_start_utf16: usize,
        sel_end_utf16: usize,
    ) -> EditorState {
        let normalized = new_text.replace("\r\n", "\n");
        let old = self.buf.text();
        if normalized != old {
            let (prefix, old_end, new_end) = diff_byte_bounds(old, &normalized);
            let replacement = &normalized[prefix..new_end];
            let kind = if replacement.is_empty() {
                EditKind::Backspace
            } else if old_end == prefix {
                EditKind::Typing
            } else {
                EditKind::Other
            };
            self.buf.edit(prefix..old_end, replacement, kind);
        }
        self.set_utf16_selection(sel_start_utf16, sel_end_utf16);
        self.state()
    }

    /// Applies an Obsidian mobile formatting, list, or undo/redo action.
    pub fn apply_action(
        &mut self,
        action: &str,
        sel_start_utf16: usize,
        sel_end_utf16: usize,
        app: &AppConfig,
    ) -> Result<EditorState, MobileError> {
        let use_tab = app.use_tab.unwrap_or(true);
        let tab_size = app.tab_size.unwrap_or(4).clamp(1, 8);
        let smart_indent = app.smart_indent_list.unwrap_or(true);

        if action == "undo" {
            self.buf.undo();
            return Ok(self.state());
        }
        if action == "redo" {
            self.buf.redo();
            return Ok(self.state());
        }

        self.set_utf16_selection(sel_start_utf16, sel_end_utf16);
        match action {
            "bold" => {
                self.buf.toggle_wrap("**");
            }
            "italic" => {
                self.buf.toggle_wrap("*");
            }
            "strikethrough" => {
                self.buf.toggle_wrap("~~");
            }
            "highlight" => {
                self.buf.toggle_wrap("==");
            }
            "code" => {
                self.buf.toggle_wrap("`");
            }
            "wikilink" => {
                self.buf.insert_link(LinkSyntax::Wikilink);
            }
            "link" => {
                self.buf.insert_link(LinkSyntax::Markdown);
            }
            "embed" => {
                self.buf.insert_link(LinkSyntax::Embed);
            }
            "checklist" => {
                self.buf.toggle_checklist();
            }
            "bullet" => {
                self.buf.toggle_line_prefix(LinePrefix::Bullet);
            }
            "ordered" => {
                self.buf.toggle_line_prefix(LinePrefix::Ordered);
            }
            "blockquote" => {
                self.buf.toggle_line_prefix(LinePrefix::Quote);
            }
            "heading_1" => {
                self.buf.set_heading(1);
            }
            "heading_2" => {
                self.buf.set_heading(2);
            }
            "heading_3" => {
                self.buf.set_heading(3);
            }
            "code_block" => {
                self.buf.insert_block(BlockInsert::CodeBlock);
            }
            "callout" => {
                self.buf.insert_block(BlockInsert::Callout);
            }
            "hr" => {
                self.buf.insert_block(BlockInsert::HorizontalRule);
            }
            "indent" => {
                self.buf.indent(use_tab, tab_size, smart_indent);
            }
            "outdent" => {
                self.buf.outdent(use_tab, tab_size, smart_indent);
            }
            _ => {
                return Err(MobileError::Operation(format!(
                    "unknown editor action: {action}"
                )));
            }
        }
        Ok(self.state())
    }

    fn set_utf16_selection(&mut self, sel_start_utf16: usize, sel_end_utf16: usize) {
        let (a_u16, b_u16) = ordered_range(sel_start_utf16, sel_end_utf16);
        let text = self.buf.text();
        let a_byte = utf16_to_byte(text, a_u16);
        let b_byte = utf16_to_byte(text, b_u16);
        let anchor = if a_byte != b_byte { Some(a_byte) } else { None };
        self.buf.set_cursor(b_byte, anchor);
    }
}

fn ordered_range(a: usize, b: usize) -> (usize, usize) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn utf16_to_byte(text: &str, target_utf16: usize) -> usize {
    let mut seen_utf16 = 0;
    for (byte_idx, ch) in text.char_indices() {
        if seen_utf16 >= target_utf16 {
            return byte_idx;
        }
        seen_utf16 += ch.len_utf16();
    }
    text.len()
}

fn byte_to_utf16(text: &str, target_byte: usize) -> usize {
    let clamped = target_byte.min(text.len());
    let valid_end = if text.is_char_boundary(clamped) {
        clamped
    } else {
        let mut idx = clamped;
        while idx > 0 && !text.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    };
    text[..valid_end].encode_utf16().count()
}

fn diff_byte_bounds(old: &str, new: &str) -> (usize, usize, usize) {
    let mut prefix = 0;
    for ((i, oc), (_, nc)) in old.char_indices().zip(new.char_indices()) {
        if oc != nc {
            break;
        }
        prefix = i + oc.len_utf8();
    }

    let old_tail = &old[prefix..];
    let new_tail = &new[prefix..];
    let mut suffix = 0;
    for (oc, nc) in old_tail.chars().rev().zip(new_tail.chars().rev()) {
        if oc != nc {
            break;
        }
        suffix += oc.len_utf8();
    }

    (prefix, old.len() - suffix, new.len() - suffix)
}
