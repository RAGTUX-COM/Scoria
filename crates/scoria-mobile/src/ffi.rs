//! C ABI entry points for iOS (Swift) and Android (JNI/NDK) callers.
//!
//! All strings returned from functions ending in `_json`, `_html`, or `_link`
//! (as well as [`scoria_mobile_last_error`]) are heap-allocated UTF-8 NUL-terminated
//! strings owned by the caller and must be freed via [`scoria_mobile_string_free`].

use crate::{render_markdown_html, MobileVault};
use serde::Serialize;
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_last_error(msg: impl Into<String>) {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(msg.into());
    });
}

fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

fn into_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(cs) => cs.into_raw(),
        Err(_) => {
            set_last_error("string contained an interior NUL byte");
            ptr::null_mut()
        }
    }
}

fn to_json_c_string<T: Serialize>(value: &T) -> *mut c_char {
    match serde_json::to_string(value) {
        Ok(json) => {
            clear_last_error();
            into_c_string(json)
        }
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

unsafe fn read_c_str<'a>(ptr: *const c_char, name: &str) -> Result<&'a str, ()> {
    if ptr.is_null() {
        set_last_error(format!("null pointer passed for {name}"));
        return Err(());
    }
    match CStr::from_ptr(ptr).to_str() {
        Ok(s) => Ok(s),
        Err(_) => {
            set_last_error(format!("invalid UTF-8 passed for {name}"));
            Err(())
        }
    }
}

/// Static crate version string (do NOT pass to `scoria_mobile_string_free`).
#[no_mangle]
pub extern "C" fn scoria_mobile_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

/// Returns the last thread-local error message, or `NULL` if none is set.
/// Caller must free non-null results with `scoria_mobile_string_free`.
#[no_mangle]
pub extern "C" fn scoria_mobile_last_error() -> *mut c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
        Some(msg) => CString::new(msg.as_str())
            .map(CString::into_raw)
            .unwrap_or(ptr::null_mut()),
        None => ptr::null_mut(),
    })
}

/// Frees a string returned by `scoria_mobile_*`. Safe to pass `NULL`.
///
/// # Safety
/// `ptr` must be `NULL` or a pointer previously returned by `scoria_mobile_*`
/// (excluding `scoria_mobile_version`) that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

/// Opens a vault folder and returns an opaque handle, or `NULL` on error
/// (check `scoria_mobile_last_error`).
///
/// # Safety
/// `root_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_open(root_utf8: *const c_char) -> *mut MobileVault {
    let Ok(root) = read_c_str(root_utf8, "root_utf8") else {
        return ptr::null_mut();
    };
    match MobileVault::open(root) {
        Ok(vault) => {
            clear_last_error();
            Box::into_raw(Box::new(vault))
        }
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Closes and frees a `MobileVault` handle. Safe to pass `NULL`.
///
/// # Safety
/// `vault` must be `NULL` or a live handle returned by `scoria_mobile_open`
/// that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_free(vault: *mut MobileVault) {
    if !vault.is_null() {
        drop(Box::from_raw(vault));
    }
}

/// Returns JSON describing vault metadata (`VaultInfo`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle returned by `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_info_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.info())
}

/// Returns JSON listing visible folders and files (`VaultListing`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle returned by `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_list_files_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.list_files())
}

/// Reads a note by vault-relative path and returns JSON (`NoteView`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_read_note_json(
    vault: *const MobileVault,
    rel_path_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return ptr::null_mut();
    };
    match vault.read_note(rel) {
        Ok(note) => to_json_c_string(&note),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Renders raw Markdown text to Obsidian-compatible HTML without a vault.
///
/// # Safety
/// `markdown_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_render_markdown_html(
    markdown_utf8: *const c_char,
    strict_line_breaks: bool,
) -> *mut c_char {
    let Ok(md) = read_c_str(markdown_utf8, "markdown_utf8") else {
        return ptr::null_mut();
    };
    clear_last_error();
    into_c_string(render_markdown_html(md, strict_line_breaks))
}

/// Writes `content_utf8` to `rel_path_utf8`. Returns `true` on success.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// string pointers must be `NULL` or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_write_note(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
    content_utf8: *const c_char,
) -> bool {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return false;
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return false;
    };
    let Ok(content) = read_c_str(content_utf8, "content_utf8") else {
        return false;
    };
    match vault.write_note(rel, content) {
        Ok(()) => {
            clear_last_error();
            true
        }
        Err(err) => {
            set_last_error(err.to_string());
            false
        }
    }
}

/// Creates a new note at `rel_path_utf8`. Fails if it already exists.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// string pointers must be `NULL` or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_create_note(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
    content_utf8: *const c_char,
) -> bool {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return false;
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return false;
    };
    let Ok(content) = read_c_str(content_utf8, "content_utf8") else {
        return false;
    };
    match vault.create_note(rel, content) {
        Ok(()) => {
            clear_last_error();
            true
        }
        Err(err) => {
            set_last_error(err.to_string());
            false
        }
    }
}

/// Creates a folder at `rel_path_utf8`. Fails if it already exists.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_create_folder(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
) -> bool {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return false;
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return false;
    };
    match vault.create_folder(rel) {
        Ok(()) => {
            clear_last_error();
            true
        }
        Err(err) => {
            set_last_error(err.to_string());
            false
        }
    }
}

/// Resolves a wikilink or note path from `source_path_utf8`, returning `NULL`
/// when unresolved.
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`;
/// string pointers must be `NULL` or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_resolve_link(
    vault: *const MobileVault,
    linktext_utf8: *const c_char,
    source_path_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(linktext) = read_c_str(linktext_utf8, "linktext_utf8") else {
        return ptr::null_mut();
    };
    let Ok(source) = read_c_str(source_path_utf8, "source_path_utf8") else {
        return ptr::null_mut();
    };
    clear_last_error();
    match vault.resolve_link(linktext, source) {
        Some(resolved) => into_c_string(resolved),
        None => ptr::null_mut(),
    }
}

/// Searches indexed vault notes and returns JSON array (`Vec<SearchHit>`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`;
/// `query_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_search_json(
    vault: *const MobileVault,
    query_utf8: *const c_char,
    max_results: usize,
) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(query) = read_c_str(query_utf8, "query_utf8") else {
        return ptr::null_mut();
    };
    match vault.search(query, max_results) {
        Ok(hits) => to_json_c_string(&hits),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Fuzzy-matches files for quick switching and returns JSON (`Vec<QuickSwitchHit>`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`;
/// `query_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_quick_switch_json(
    vault: *const MobileVault,
    query_utf8: *const c_char,
    max_results: usize,
) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(query) = read_c_str(query_utf8, "query_utf8") else {
        return ptr::null_mut();
    };
    to_json_c_string(&vault.quick_switch(query, max_results))
}

/// Lists enabled command palette items and returns JSON (`Vec<CommandItem>`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`;
/// `query_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_commands_json(
    vault: *const MobileVault,
    query_utf8: *const c_char,
    max_results: usize,
) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(query) = read_c_str(query_utf8, "query_utf8") else {
        return ptr::null_mut();
    };
    to_json_c_string(&vault.list_commands(query, max_results))
}

/// Opens a note into the active `scoria-text` editor buffer and returns JSON (`EditorState`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_editor_open_json(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return ptr::null_mut();
    };
    match vault.open_editor(rel) {
        Ok(state) => to_json_c_string(&state),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Syncs text edits and UTF-16 selection into the active editor and returns JSON (`EditorState`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `text_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_editor_sync_json(
    vault: *mut MobileVault,
    text_utf8: *const c_char,
    sel_start_utf16: usize,
    sel_end_utf16: usize,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(text) = read_c_str(text_utf8, "text_utf8") else {
        return ptr::null_mut();
    };
    match vault.sync_editor(text, sel_start_utf16, sel_end_utf16) {
        Ok(state) => to_json_c_string(&state),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Runs a toolbar formatting/undo/redo action on the active editor and returns JSON (`EditorState`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `action_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_editor_action_json(
    vault: *mut MobileVault,
    action_utf8: *const c_char,
    sel_start_utf16: usize,
    sel_end_utf16: usize,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(action) = read_c_str(action_utf8, "action_utf8") else {
        return ptr::null_mut();
    };
    match vault.editor_action(action, sel_start_utf16, sel_end_utf16) {
        Ok(state) => to_json_c_string(&state),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Saves the active editor buffer (if dirty) preserving CRLF/BOM and returns JSON (`NoteView`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_editor_save_json(vault: *mut MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    match vault.save_editor() {
        Ok(note) => to_json_c_string(&note),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Closes and discards any active editor session.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_editor_close(vault: *mut MobileVault) {
    if let Some(vault) = vault.as_mut() {
        vault.close_editor();
    }
}

/// Returns JSON describing consolidated mobile settings (`MobileSettings`).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_settings_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.settings())
}

/// Applies a JSON `SettingsPatch`, updates `.obsidian/{app,appearance}.json`
/// safely, and returns updated JSON (`MobileSettings`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `patch_json_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_update_settings_json(
    vault: *mut MobileVault,
    patch_json_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(patch) = read_c_str(patch_json_utf8, "patch_json_utf8") else {
        return ptr::null_mut();
    };
    match vault.update_settings(patch) {
        Ok(settings) => to_json_c_string(&settings),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Returns assembled CSS (active community theme, enabled snippets, and root tokens).
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_theme_css(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    clear_last_error();
    into_c_string(vault.theme_css())
}

/// Returns JSON array (`Vec<BookmarkEntry>`) from `.obsidian/bookmarks.json`.
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_bookmarks_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.list_bookmarks())
}

/// Toggles a top-level file bookmark for `rel_path_utf8` and returns updated JSON (`Vec<BookmarkEntry>`).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_toggle_file_bookmark_json(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return ptr::null_mut();
    };
    match vault.toggle_file_bookmark(rel) {
        Ok(items) => to_json_c_string(&items),
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Returns JSON array (`Vec<VaultPropertyEntry>`) listing all vault properties.
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_properties_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.list_all_properties())
}

/// Returns JSON array (`Vec<VaultTagEntry>`) listing all vault tags.
///
/// # Safety
/// `vault` must be `NULL` or a live handle from `scoria_mobile_open`.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_tags_json(vault: *const MobileVault) -> *mut c_char {
    let Some(vault) = vault.as_ref() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    to_json_c_string(&vault.list_tags())
}

/// Renames or moves `from_rel_utf8` to `to_rel_utf8` and returns the new path.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// string pointers must be `NULL` or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_rename_file(
    vault: *mut MobileVault,
    from_rel_utf8: *const c_char,
    to_rel_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(from_rel) = read_c_str(from_rel_utf8, "from_rel_utf8") else {
        return ptr::null_mut();
    };
    let Ok(to_rel) = read_c_str(to_rel_utf8, "to_rel_utf8") else {
        return ptr::null_mut();
    };
    match vault.rename_file(from_rel, to_rel) {
        Ok(new_path) => {
            clear_last_error();
            into_c_string(new_path)
        }
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Duplicates `rel_path_utf8` alongside the original and returns the copy path.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_duplicate_file(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
) -> *mut c_char {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return ptr::null_mut();
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return ptr::null_mut();
    };
    match vault.duplicate_file(rel) {
        Ok(new_path) => {
            clear_last_error();
            into_c_string(new_path)
        }
        Err(err) => {
            set_last_error(err.to_string());
            ptr::null_mut()
        }
    }
}

/// Moves `rel_path_utf8` to trash (or deletes per vault config).
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// `rel_path_utf8` must be `NULL` or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_trash_file(
    vault: *mut MobileVault,
    rel_path_utf8: *const c_char,
) -> bool {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return false;
    };
    let Ok(rel) = read_c_str(rel_path_utf8, "rel_path_utf8") else {
        return false;
    };
    match vault.trash_file(rel) {
        Ok(()) => {
            clear_last_error();
            true
        }
        Err(err) => {
            set_last_error(err.to_string());
            false
        }
    }
}

/// Merges Markdown note `source_rel_utf8` into `target_rel_utf8` and trashes source.
///
/// # Safety
/// `vault` must be `NULL` or a live exclusive handle from `scoria_mobile_open`;
/// string pointers must be `NULL` or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn scoria_mobile_merge_notes(
    vault: *mut MobileVault,
    source_rel_utf8: *const c_char,
    target_rel_utf8: *const c_char,
) -> bool {
    let Some(vault) = vault.as_mut() else {
        set_last_error("null vault handle");
        return false;
    };
    let Ok(source) = read_c_str(source_rel_utf8, "source_rel_utf8") else {
        return false;
    };
    let Ok(target) = read_c_str(target_rel_utf8, "target_rel_utf8") else {
        return false;
    };
    match vault.merge_files(source, target) {
        Ok(_) => {
            clear_last_error();
            true
        }
        Err(err) => {
            set_last_error(err.to_string());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_roundtrip_handles_open_read_write_search_and_errors() {
        let dir = crate::tests::sample_vault();
        let root_c = CString::new(dir.path().to_str().unwrap()).unwrap();
        let note_c = CString::new("Notes/Target.md").unwrap();
        let body_c = CString::new("# Edited\n\nUpdated via FFI.\n").unwrap();
        let query_c = CString::new("Updated").unwrap();

        unsafe {
            assert!(scoria_mobile_open(ptr::null()).is_null());
            let err = scoria_mobile_last_error();
            assert!(!err.is_null());
            scoria_mobile_string_free(err);

            let vault = scoria_mobile_open(root_c.as_ptr());
            assert!(!vault.is_null());

            let info_ptr = scoria_mobile_info_json(vault);
            assert!(!info_ptr.is_null());
            let info_json = CStr::from_ptr(info_ptr).to_str().unwrap();
            assert!(info_json.contains("\"note_count\":2"));
            scoria_mobile_string_free(info_ptr);

            assert!(scoria_mobile_write_note(
                vault,
                note_c.as_ptr(),
                body_c.as_ptr()
            ));

            let read_ptr = scoria_mobile_read_note_json(vault, note_c.as_ptr());
            assert!(!read_ptr.is_null());
            let read_json = CStr::from_ptr(read_ptr).to_str().unwrap();
            assert!(read_json.contains("Updated via FFI."));
            scoria_mobile_string_free(read_ptr);

            let hits_ptr = scoria_mobile_search_json(vault, query_c.as_ptr(), 10);
            assert!(!hits_ptr.is_null());
            let hits_json = CStr::from_ptr(hits_ptr).to_str().unwrap();
            assert!(hits_json.contains("Notes/Target.md"));
            scoria_mobile_string_free(hits_ptr);

            let cmd_query = CString::new("bold").unwrap();
            let cmds_ptr = scoria_mobile_commands_json(vault, cmd_query.as_ptr(), 10);
            assert!(!cmds_ptr.is_null());
            let cmds_json = CStr::from_ptr(cmds_ptr).to_str().unwrap();
            assert!(cmds_json.contains("editor:toggle-bold"));
            scoria_mobile_string_free(cmds_ptr);

            let action_c = CString::new("bold").unwrap();
            let ed_open_ptr = scoria_mobile_editor_open_json(vault, note_c.as_ptr());
            assert!(!ed_open_ptr.is_null());
            scoria_mobile_string_free(ed_open_ptr);

            let ed_act_ptr = scoria_mobile_editor_action_json(vault, action_c.as_ptr(), 2, 8);
            assert!(!ed_act_ptr.is_null());
            let ed_json = CStr::from_ptr(ed_act_ptr).to_str().unwrap();
            assert!(ed_json.contains("**Edited**"));
            scoria_mobile_string_free(ed_act_ptr);

            let ed_save_ptr = scoria_mobile_editor_save_json(vault);
            assert!(!ed_save_ptr.is_null());
            let saved_json = CStr::from_ptr(ed_save_ptr).to_str().unwrap();
            assert!(saved_json.contains("**Edited**"));
            scoria_mobile_string_free(ed_save_ptr);

            scoria_mobile_editor_close(vault);

            let patch_c = CString::new(r#"{"theme":"obsidian","base_font_size":19}"#).unwrap();
            let set_ptr = scoria_mobile_update_settings_json(vault, patch_c.as_ptr());
            assert!(!set_ptr.is_null());
            let set_json = CStr::from_ptr(set_ptr).to_str().unwrap();
            assert!(set_json.contains("\"theme\":\"obsidian\""));
            assert!(set_json.contains("\"base_font_size\":19"));
            scoria_mobile_string_free(set_ptr);

            let css_ptr = scoria_mobile_theme_css(vault);
            assert!(!css_ptr.is_null());
            let css = CStr::from_ptr(css_ptr).to_str().unwrap();
            assert!(css.contains("--font-text-size: 19px;"));
            scoria_mobile_string_free(css_ptr);

            let toggled_ptr = scoria_mobile_toggle_file_bookmark_json(vault, note_c.as_ptr());
            assert!(!toggled_ptr.is_null());
            let toggled_json = CStr::from_ptr(toggled_ptr).to_str().unwrap();
            assert!(toggled_json.contains("Notes/Target.md"));
            scoria_mobile_string_free(toggled_ptr);

            let bm_ptr = scoria_mobile_bookmarks_json(vault);
            assert!(!bm_ptr.is_null());
            let bm_json = CStr::from_ptr(bm_ptr).to_str().unwrap();
            assert!(bm_json.contains("Notes/Target.md"));
            scoria_mobile_string_free(bm_ptr);

            let props_ptr = scoria_mobile_properties_json(vault);
            assert!(!props_ptr.is_null());
            let props_json = CStr::from_ptr(props_ptr).to_str().unwrap();
            assert!(props_json.contains("\"name\":\"title\""));
            scoria_mobile_string_free(props_ptr);

            let tags_ptr = scoria_mobile_tags_json(vault);
            assert!(!tags_ptr.is_null());
            let tags_json = CStr::from_ptr(tags_ptr).to_str().unwrap();
            assert!(tags_json.contains("\"name\":\"guide\""));
            scoria_mobile_string_free(tags_ptr);

            let folder_c = CString::new("Projects/Sub").unwrap();
            assert!(scoria_mobile_create_folder(vault, folder_c.as_ptr()));

            let dup_ptr = scoria_mobile_duplicate_file(vault, note_c.as_ptr());
            assert!(!dup_ptr.is_null());
            let dup_path = CStr::from_ptr(dup_ptr).to_str().unwrap().to_string();
            scoria_mobile_string_free(dup_ptr);

            let dup_c = CString::new(dup_path).unwrap();
            let renamed_c = CString::new("Projects/Sub/Renamed.md").unwrap();
            let ren_ptr = scoria_mobile_rename_file(vault, dup_c.as_ptr(), renamed_c.as_ptr());
            assert!(!ren_ptr.is_null());
            scoria_mobile_string_free(ren_ptr);

            let index_c = CString::new("Index.md").unwrap();
            assert!(scoria_mobile_merge_notes(
                vault,
                renamed_c.as_ptr(),
                index_c.as_ptr()
            ));

            scoria_mobile_free(vault);
        }
    }
}
