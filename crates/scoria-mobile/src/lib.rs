//! Thin, UI-free bridge over Scoria's core vault, Markdown, cache, search,
//! and text crates for iOS (staticlib) and Android (cdylib) clients.
//!
//! Keeps all vault I/O, `.obsidian` config parsing, Obsidian Flavored Markdown
//! rendering, wikilink resolution, backlinks, and search logic in shared Rust
//! while leaving native touch UI to Xcode (SwiftUI/UIKit) and Android
//! (Jetpack Compose/Views).

pub mod editor;
pub mod ffi;
pub mod settings;

pub use editor::EditorState;
use editor::MobileEditor;
pub use settings::{MobileSettings, SettingsPatch};

use scoria_cache::{
    all_properties, all_tags, index_markdown, note_properties, LinkResolver, MetadataCache,
};
use scoria_commands::{hotkey_label, CommandRegistry};
use scoria_composer::{merge_notes as composer_merge_notes, Placement};
use scoria_formats::bookmarks::Bookmark;
use scoria_formats::config::{AppConfig, AppearanceConfig, CorePlugins, CORE_PLUGINS};
use scoria_formats::properties::{PropertyType, Value as PropertyValue};
use scoria_formats::FileKind;
use scoria_markdown::html::{render_html_with, HtmlOptions};
use scoria_markdown::{parse_with, Options as ParseOptions};
use scoria_search::{
    fuzzy_match, fuzzy_match_path, match_lines, natural_cmp, ExcludeFilters, Reads, Search,
    SearchFile, TaskLine,
};
use scoria_text::count::count_note;
use scoria_vault::{TrashOption, Vault, VaultError};
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

/// Errors returned by [`MobileVault`] operations.
#[derive(Debug)]
pub enum MobileError {
    Vault(VaultError),
    Io(std::io::Error),
    Search(String),
    NotFound(String),
    Operation(String),
}

impl std::fmt::Display for MobileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Vault(err) => write!(f, "{err}"),
            Self::Io(err) => write!(f, "{err}"),
            Self::Search(err) => write!(f, "{err}"),
            Self::NotFound(path) => write!(f, "file not found: {path}"),
            Self::Operation(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for MobileError {}

impl From<VaultError> for MobileError {
    fn from(err: VaultError) -> Self {
        Self::Vault(err)
    }
}

impl From<std::io::Error> for MobileError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Summary metadata for an opened vault.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VaultInfo {
    pub name: String,
    pub root: String,
    pub config_dir: String,
    pub file_count: usize,
    pub folder_count: usize,
    pub note_count: usize,
    pub theme: Option<String>,
    pub css_theme: Option<String>,
    pub accent_color: Option<String>,
    pub readable_line_length: bool,
    pub strict_line_breaks: bool,
}

/// One file entry returned by [`MobileVault::list_files`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub kind: &'static str,
    pub size: u64,
    pub mtime_ms: u64,
}

/// Vault file and folder listing returned by [`MobileVault::list_files`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VaultListing {
    pub folders: Vec<String>,
    pub files: Vec<FileEntry>,
}

/// Heading outline entry for a note.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HeadingInfo {
    pub level: u8,
    pub heading: String,
    pub line: u32,
}

/// Outgoing link or embed entry for a note.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LinkInfo {
    pub link: String,
    pub display_text: Option<String>,
    pub resolved_path: Option<String>,
    pub line: u32,
}

/// Incoming backlink entry pointing at a note.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BacklinkInfo {
    pub source: String,
    pub original: String,
    pub line: u32,
    pub key: Option<String>,
}

/// Parsed YAML frontmatter property entry from [`scoria_cache::note_properties`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PropertyItem {
    pub key: String,
    pub value_type: &'static str,
    pub values: Vec<String>,
}

/// Resolved embed reference (`![[...]]` or `![...](...)`) inside a note.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EmbedInfo {
    pub target: String,
    pub display_text: Option<String>,
    pub resolved_path: Option<String>,
    pub kind: Option<&'static str>,
    pub line: u32,
    pub embedded_html: Option<String>,
}

/// Full note payload returned by [`MobileVault::read_note`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NoteView {
    pub path: String,
    pub content: String,
    pub html: String,
    pub words: usize,
    pub chars: usize,
    pub tags: Vec<String>,
    pub properties: Vec<PropertyItem>,
    pub headings: Vec<HeadingInfo>,
    pub links: Vec<LinkInfo>,
    pub embeds: Vec<EmbedInfo>,
    pub backlinks: Vec<BacklinkInfo>,
}

/// Matched line snippet inside a search result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchLine {
    pub offset: usize,
    pub snippet: String,
    pub ranges: Vec<[usize; 2]>,
}

/// One file match returned by [`MobileVault::search`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub match_count: usize,
    pub lines: Vec<SearchLine>,
}

/// One fuzzy candidate returned by [`MobileVault::quick_switch`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct QuickSwitchHit {
    pub path: String,
    pub kind: &'static str,
    pub score: f64,
}

/// One command palette entry returned by [`MobileVault::list_commands`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CommandItem {
    pub id: String,
    pub name: String,
    pub icon: Option<&'static str>,
    pub hotkey: Option<String>,
    pub pinned: bool,
    pub executable_on_mobile: bool,
    pub score: f64,
}

/// One item in `.obsidian/bookmarks.json` returned by [`MobileVault::list_bookmarks`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BookmarkEntry {
    pub kind: String,
    pub title: String,
    pub path: Option<String>,
    pub subpath: Option<String>,
    pub query: Option<String>,
    pub url: Option<String>,
    pub items: Vec<BookmarkEntry>,
}

/// One vault-wide property row returned by [`MobileVault::list_all_properties`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VaultPropertyEntry {
    pub name: String,
    pub value_type: &'static str,
    pub count: usize,
}

/// One vault-wide tag row returned by [`MobileVault::list_tags`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VaultTagEntry {
    pub name: String,
    pub count: usize,
}

/// Stateful mobile session wrapping a [`Vault`], [`MetadataCache`], note
/// text cache, and read-only `.obsidian` config snapshots.
pub struct MobileVault {
    vault: Vault,
    cache: MetadataCache,
    texts: HashMap<String, String>,
    app: AppConfig,
    appearance: AppearanceConfig,
    excluded: ExcludeFilters,
    editor: Option<MobileEditor>,
}

impl MobileVault {
    /// Opens an existing vault at `root` and indexes its Markdown files.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, MobileError> {
        let vault = Vault::open(root)?;
        let app = vault.app_config().unwrap_or_default();
        let appearance = vault.appearance_config().unwrap_or_default();
        let excluded = ExcludeFilters::new(app.ignore_filters());
        let (cache, texts) = Self::build_cache(&vault);

        Ok(Self {
            vault,
            cache,
            texts,
            app,
            appearance,
            excluded,
            editor: None,
        })
    }

    fn build_cache(vault: &Vault) -> (MetadataCache, HashMap<String, String>) {
        let resolver = LinkResolver::new(vault.files().iter().map(|f| f.path.as_str()));
        let mut texts = HashMap::new();
        let mut notes = Vec::new();
        for file in vault.markdown_files() {
            if let Ok(text) = std::fs::read_to_string(vault.absolute(&file.path)) {
                let meta = index_markdown(&text);
                notes.push((file.path.clone(), meta));
                texts.insert(file.path.clone(), text);
            }
        }
        (MetadataCache::new(resolver, notes), texts)
    }

    fn rebuild_cache(&mut self) {
        let (cache, texts) = Self::build_cache(&self.vault);
        self.cache = cache;
        self.texts = texts;
    }

    /// Summary metadata for the currently opened vault.
    pub fn info(&self) -> VaultInfo {
        VaultInfo {
            name: self.vault.name(),
            root: self.vault.root().display().to_string(),
            config_dir: self.vault.config_dir().to_string(),
            file_count: self.vault.files().len(),
            folder_count: self.vault.folders().len(),
            note_count: self.cache.len(),
            theme: self.appearance.theme.clone(),
            css_theme: self.appearance.css_theme.clone(),
            accent_color: self.appearance.accent_color.clone(),
            readable_line_length: self.app.readable_line_length.unwrap_or(true),
            strict_line_breaks: self.app.strict_line_breaks.unwrap_or(false),
        }
    }

    /// Lists visible folders and files in Obsidian's natural path order.
    pub fn list_files(&self) -> VaultListing {
        let show_other = self.app.show_unsupported_files.unwrap_or(false);
        let mut folders: Vec<String> = self
            .vault
            .folders()
            .iter()
            .filter(|f| !self.excluded.is_excluded(f))
            .cloned()
            .collect();
        folders.sort_by(|a, b| natural_cmp(a, b));

        let mut files: Vec<FileEntry> = self
            .vault
            .files()
            .iter()
            .filter(|f| {
                (show_other || f.kind != FileKind::Other) && !self.excluded.is_excluded(&f.path)
            })
            .map(|f| FileEntry {
                path: f.path.clone(),
                kind: kind_label(f.kind),
                size: f.size,
                mtime_ms: f.mtime,
            })
            .collect();
        files.sort_by(|a, b| natural_cmp(&a.path, &b.path));

        VaultListing { folders, files }
    }

    /// Reads a Markdown note, renders its HTML, and gathers outline/links/backlinks.
    pub fn read_note(&self, rel: &str) -> Result<NoteView, MobileError> {
        let path = self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.as_str())
            .ok_or_else(|| MobileError::NotFound(rel.to_string()))?;

        let content = match self.texts.get(path) {
            Some(cached) => cached.clone(),
            None => std::fs::read_to_string(self.vault.absolute(path))?,
        };
        let strict = self.app.strict_line_breaks.unwrap_or(false);
        let html = render_markdown_html(&content, strict);
        let counts = count_note(&content);

        let computed;
        let meta = match self.cache.file(path) {
            Some(existing) => existing,
            None => {
                computed = index_markdown(&content);
                &computed
            }
        };

        let tags = all_tags(meta);
        let headings = meta
            .headings
            .iter()
            .map(|h| HeadingInfo {
                level: h.level,
                heading: h.heading.clone(),
                line: h.position.start.line,
            })
            .collect();
        let links = meta
            .links
            .iter()
            .map(|l| LinkInfo {
                link: l.link.clone(),
                display_text: l.display_text.clone(),
                resolved_path: self.cache.resolve(&l.link, path).map(str::to_string),
                line: l.position.start.line,
            })
            .collect();
        let properties = extract_properties(&content);
        let embeds = meta
            .embeds
            .iter()
            .map(|e| self.build_embed_info(e, path, strict))
            .collect();
        let backlinks = self
            .cache
            .backlinks(path)
            .into_iter()
            .map(|b| BacklinkInfo {
                source: b.source.to_string(),
                original: b.link.original.clone(),
                line: b.link.position.start.line,
                key: b.key.map(str::to_string),
            })
            .collect();

        Ok(NoteView {
            path: path.to_string(),
            content,
            html,
            words: counts.words,
            chars: counts.chars,
            tags,
            properties,
            headings,
            links,
            embeds,
            backlinks,
        })
    }

    fn build_embed_info(
        &self,
        embed: &scoria_cache::LinkCache,
        source_path: &str,
        strict_line_breaks: bool,
    ) -> EmbedInfo {
        let resolved_path = self
            .cache
            .resolve(&embed.link, source_path)
            .map(str::to_string);
        let kind = resolved_path.as_deref().and_then(|resolved| {
            self.vault
                .files()
                .iter()
                .find(|f| f.path == resolved)
                .map(|f| kind_label(f.kind))
        });
        let embedded_html = match (resolved_path.as_deref(), kind) {
            (Some(resolved), Some("markdown")) if !resolved.eq_ignore_ascii_case(source_path) => {
                self.texts
                    .get(resolved)
                    .map(|text| render_markdown_html(text, strict_line_breaks))
            }
            _ => None,
        };
        EmbedInfo {
            target: embed.link.clone(),
            display_text: embed.display_text.clone(),
            resolved_path,
            kind,
            line: embed.position.start.line,
            embedded_html,
        }
    }

    /// Closes and discards any active mobile editor buffer.
    pub fn close_editor(&mut self) {
        self.editor = None;
    }

    /// Opens `rel` into a [`scoria_text::TextBuffer`]-backed editor preserving
    /// line endings and any UTF-8 BOM.
    pub fn open_editor(&mut self, rel: &str) -> Result<EditorState, MobileError> {
        let path = self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.clone())
            .ok_or_else(|| MobileError::NotFound(rel.to_string()))?;

        let raw = std::fs::read_to_string(self.vault.absolute(&path))?;
        self.texts.insert(path.clone(), raw.clone());
        let editor = MobileEditor::from_raw(path, &raw);
        let state = editor.state();
        self.editor = Some(editor);
        Ok(state)
    }

    /// Syncs full-text UI edits and UTF-16 selection into the active editor.
    pub fn sync_editor(
        &mut self,
        new_text: &str,
        sel_start_utf16: usize,
        sel_end_utf16: usize,
    ) -> Result<EditorState, MobileError> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| MobileError::Operation("no active editor session".to_string()))?;
        Ok(editor.sync_text(new_text, sel_start_utf16, sel_end_utf16))
    }

    /// Runs an Obsidian mobile toolbar action (`undo`, `redo`, `bold`,
    /// `checklist`, `heading_1`, etc.) in `scoria-text`.
    pub fn editor_action(
        &mut self,
        action: &str,
        sel_start_utf16: usize,
        sel_end_utf16: usize,
    ) -> Result<EditorState, MobileError> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| MobileError::Operation("no active editor session".to_string()))?;
        editor.apply_action(action, sel_start_utf16, sel_end_utf16, &self.app)
    }

    /// Saves the active editor with byte-preserving line endings/BOM if dirty
    /// and returns the freshly indexed [`NoteView`].
    pub fn save_editor(&mut self) -> Result<NoteView, MobileError> {
        let (path, dirty, contents) = {
            let editor = self
                .editor
                .as_ref()
                .ok_or_else(|| MobileError::Operation("no active editor session".to_string()))?;
            (
                editor.path().to_string(),
                editor.is_dirty(),
                editor.file_contents(),
            )
        };
        if dirty {
            self.write_note(&path, &contents)?;
            if let Some(editor) = self.editor.as_mut() {
                editor.mark_saved();
            }
        }
        self.read_note(&path)
    }

    /// Returns the consolidated Obsidian appearance + editor settings snapshot.
    pub fn settings(&self) -> MobileSettings {
        settings::build_settings(&self.vault, &self.app, &self.appearance)
    }

    /// Patches `.obsidian/app.json` and `.obsidian/appearance.json` safely,
    /// preserving unknown keys and returning the updated snapshot.
    pub fn update_settings(&mut self, patch_json: &str) -> Result<MobileSettings, MobileError> {
        let patch: SettingsPatch = serde_json::from_str(patch_json)
            .map_err(|err| MobileError::Operation(format!("invalid settings JSON: {err}")))?;
        settings::apply_patch(&self.vault, &mut self.app, &mut self.appearance, patch)
    }

    /// Assembles active Obsidian theme.css, enabled snippets, and root CSS variables.
    pub fn theme_css(&self) -> String {
        settings::build_theme_css(&self.vault, &self.appearance)
    }

    /// Writes `content` to an existing or relative vault note path safely,
    /// refreshing the metadata cache for that file.
    pub fn write_note(&mut self, rel: &str, content: &str) -> Result<(), MobileError> {
        self.vault.write_bytes(rel, content.as_bytes())?;
        let abs = self.vault.absolute(rel);
        self.vault.refresh_path(&abs);
        let canonical = self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.clone())
            .unwrap_or_else(|| rel.to_string());
        if FileKind::from_path(&canonical) == FileKind::Markdown {
            let meta = index_markdown(content);
            self.cache.insert_file(canonical.clone(), meta);
            self.texts.insert(canonical, content.to_string());
        }
        Ok(())
    }

    /// Creates a new Markdown note (and parent folders) without overwriting an
    /// existing file.
    pub fn create_note(&mut self, rel: &str, content: &str) -> Result<(), MobileError> {
        self.vault
            .create_note(rel, content)
            .map_err(|err| MobileError::Operation(err.to_string()))?;
        let canonical = self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.clone())
            .unwrap_or_else(|| rel.to_string());
        let meta = index_markdown(content);
        self.cache.insert_file(canonical.clone(), meta);
        self.texts.insert(canonical, content.to_string());
        Ok(())
    }

    /// Creates a folder (and missing parents) inside the vault without overwriting
    /// existing entries.
    pub fn create_folder(&mut self, rel: &str) -> Result<(), MobileError> {
        let abs = self.vault.write_path(rel)?;
        if abs.exists() {
            return Err(MobileError::Operation(format!(
                "folder already exists: {rel}"
            )));
        }
        std::fs::create_dir_all(&abs)?;
        self.vault.rescan()?;
        Ok(())
    }

    /// Renames or moves a vault file from `from_rel` to `to_rel`.
    pub fn rename_file(&mut self, from_rel: &str, to_rel: &str) -> Result<String, MobileError> {
        let from_canonical = self.canonical_file_path(from_rel)?;
        self.vault
            .rename(&from_canonical, to_rel)
            .map_err(|err| MobileError::Operation(err.to_string()))?;
        self.rebuild_cache();
        Ok(self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(to_rel))
            .map(|f| f.path.clone())
            .unwrap_or_else(|| to_rel.trim_matches('/').to_string()))
    }

    /// Duplicates a vault file alongside the original and returns the copy's path.
    pub fn duplicate_file(&mut self, rel: &str) -> Result<String, MobileError> {
        let canonical = self.canonical_file_path(rel)?;
        let copied = self
            .vault
            .duplicate(&canonical)
            .map_err(|err| MobileError::Operation(err.to_string()))?;
        self.rebuild_cache();
        Ok(copied.path)
    }

    /// Deletes/trashes a vault file per Obsidian's `trashOption` (or `.trash` fallback).
    pub fn trash_file(&mut self, rel: &str) -> Result<(), MobileError> {
        let canonical = self.canonical_file_path(rel)?;
        let option = TrashOption::from_config(self.app.trash_option.as_deref());
        self.vault
            .trash(&canonical, option)
            .map_err(|err| MobileError::Operation(err.to_string()))?;
        self.rebuild_cache();
        Ok(())
    }

    /// Merges Markdown note `source_rel` into `target_rel` and trashes `source_rel`.
    pub fn merge_files(
        &mut self,
        source_rel: &str,
        target_rel: &str,
    ) -> Result<String, MobileError> {
        let source = self.canonical_file_path(source_rel)?;
        let target = self.canonical_file_path(target_rel)?;
        if source.eq_ignore_ascii_case(&target) {
            return Err(MobileError::Operation(
                "cannot merge a file into itself".to_string(),
            ));
        }
        if FileKind::from_path(&source) != FileKind::Markdown
            || FileKind::from_path(&target) != FileKind::Markdown
        {
            return Err(MobileError::Operation(
                "only Markdown notes can be merged".to_string(),
            ));
        }
        let source_text = std::fs::read_to_string(self.vault.absolute(&source))?;
        let target_text = std::fs::read_to_string(self.vault.absolute(&target))?;
        let merged = composer_merge_notes(&target_text, &source_text, Placement::Append, &|s| {
            s.to_string()
        });
        self.vault.write_bytes(&target, merged.as_bytes())?;
        let option = TrashOption::from_config(self.app.trash_option.as_deref());
        self.vault
            .trash(&source, option)
            .map_err(|err| MobileError::Operation(err.to_string()))?;
        self.rebuild_cache();
        Ok(target)
    }

    fn canonical_file_path(&self, rel: &str) -> Result<String, MobileError> {
        self.vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.clone())
            .ok_or_else(|| MobileError::NotFound(rel.to_string()))
    }

    /// Resolves a wikilink or path (`"Note#Heading"`) from `source_path`.
    pub fn resolve_link(&self, linktext: &str, source_path: &str) -> Option<String> {
        self.cache
            .resolve(linktext, source_path)
            .map(str::to_string)
    }

    /// Runs Obsidian's full search grammar across indexed vault notes.
    pub fn search(&self, query: &str, max_results: usize) -> Result<Vec<SearchHit>, MobileError> {
        let search = Search::new(query).map_err(|err| MobileError::Search(err.to_string()))?;
        if search.is_empty() {
            return Ok(Vec::new());
        }
        let reads = search.reads();
        let mut results = Vec::new();
        for (path, meta) in self.cache.files() {
            if self.excluded.is_excluded(path) {
                continue;
            }
            let Some(text) = self.texts.get(path) else {
                continue;
            };
            let inputs = search_inputs(meta, text, reads);
            let file = SearchFile {
                path,
                content: text,
                tags: &inputs.tags,
                frontmatter: meta.frontmatter.as_ref(),
                blocks: &inputs.blocks,
                sections: &inputs.sections,
                tasks: &inputs.tasks,
            };
            let Some(hits) = search.matches(&file) else {
                continue;
            };
            let lines = match_lines(text, &hits.content)
                .into_iter()
                .map(|m| SearchLine {
                    offset: m.offset,
                    snippet: m.snippet,
                    ranges: m.ranges.into_iter().map(|r| [r.start, r.end]).collect(),
                })
                .collect();
            results.push(SearchHit {
                path: path.to_string(),
                match_count: hits.content.len().max(1),
                lines,
            });
        }
        results.sort_by(|a, b| natural_cmp(&a.path, &b.path));
        if max_results > 0 && results.len() > max_results {
            results.truncate(max_results);
        }
        Ok(results)
    }

    /// Fuzzy-matches vault files for the mobile quick switcher.
    pub fn quick_switch(&self, query: &str, max_results: usize) -> Vec<QuickSwitchHit> {
        let limit = if max_results == 0 { 50 } else { max_results };
        let show_other = self.app.show_unsupported_files.unwrap_or(false);
        let mut scored: Vec<(f64, u64, QuickSwitchHit)> = self
            .vault
            .files()
            .iter()
            .filter(|f| {
                (show_other || f.kind != FileKind::Other) && !self.excluded.is_excluded(&f.path)
            })
            .filter_map(|f| {
                let score = if query.trim().is_empty() {
                    0.0
                } else {
                    let label = f.path.strip_suffix(".md").unwrap_or(&f.path);
                    fuzzy_match_path(query, &f.path, label)?.score
                };
                Some((
                    score,
                    f.mtime,
                    QuickSwitchHit {
                        path: f.path.clone(),
                        kind: kind_label(f.kind),
                        score,
                    },
                ))
            })
            .collect();
        if query.trim().is_empty() {
            scored.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| natural_cmp(&a.2.path, &b.2.path))
            });
        } else {
            scored.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| natural_cmp(&a.2.path, &b.2.path))
            });
        }
        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, hit)| hit)
            .collect()
    }

    /// Lists enabled Obsidian commands (respecting `.obsidian/core-plugins.json`,
    /// `hotkeys.json`, and `command-palette.json` pins), fuzzy-matched on `query`.
    pub fn list_commands(&self, query: &str, max_results: usize) -> Vec<CommandItem> {
        let limit = if max_results == 0 { 250 } else { max_results };
        let mut registry = CommandRegistry::with_known_ids();
        if let Ok(hotkeys) = self.vault.hotkeys() {
            registry.apply_overrides(&hotkeys);
        }
        let core_plugins = self.vault.core_plugins().ok().flatten();
        registry.retain_enabled(|plugin_id| {
            CORE_PLUGINS
                .iter()
                .find(|p| p.id == plugin_id)
                .map(|plugin| CorePlugins::is_enabled_or_default(core_plugins.as_ref(), plugin))
                .unwrap_or(true)
        });
        let pinned_ids = self
            .vault
            .command_palette_config()
            .map(|c| c.pinned)
            .unwrap_or_default();

        let trimmed = query.trim();
        let mut scored: Vec<(usize, bool, bool, f64, CommandItem)> = registry
            .named()
            .filter_map(|cmd| {
                let score = if trimmed.is_empty() {
                    0.0
                } else {
                    fuzzy_match(trimmed, &cmd.name)
                        .map(|m| m.score)
                        .or_else(|| fuzzy_match(trimmed, &cmd.id).map(|m| m.score * 0.75))?
                };
                let pin_rank = pinned_ids
                    .iter()
                    .position(|id| id == &cmd.id)
                    .unwrap_or(usize::MAX);
                let pinned = pin_rank != usize::MAX;
                let executable_on_mobile = is_mobile_executable(&cmd.id);
                let hotkey = cmd.hotkeys.first().map(hotkey_label);
                Some((
                    pin_rank,
                    pinned,
                    executable_on_mobile,
                    score,
                    CommandItem {
                        id: cmd.id.clone(),
                        name: cmd.name.clone(),
                        icon: cmd.icon,
                        hotkey,
                        pinned,
                        executable_on_mobile,
                        score,
                    },
                ))
            })
            .collect();

        if trimmed.is_empty() {
            scored.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| natural_cmp(&a.4.name.to_lowercase(), &b.4.name.to_lowercase()))
                    .then_with(|| natural_cmp(&a.4.name, &b.4.name))
            });
        } else {
            scored.sort_by(|a, b| {
                b.3.total_cmp(&a.3)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| b.2.cmp(&a.2))
                    .then_with(|| natural_cmp(&a.4.name, &b.4.name))
            });
        }

        scored.into_iter().take(limit).map(|x| x.4).collect()
    }

    /// Lists items from `.obsidian/bookmarks.json`, preserving group nesting.
    pub fn list_bookmarks(&self) -> Vec<BookmarkEntry> {
        self.vault
            .bookmarks()
            .unwrap_or_default()
            .items
            .iter()
            .map(bookmark_entry_from)
            .collect()
    }

    /// Adds or removes a top-level file bookmark for `rel` in `.obsidian/bookmarks.json`.
    pub fn toggle_file_bookmark(&mut self, rel: &str) -> Result<Vec<BookmarkEntry>, MobileError> {
        let canonical = self
            .vault
            .files()
            .iter()
            .find(|f| f.path.eq_ignore_ascii_case(rel))
            .map(|f| f.path.clone())
            .ok_or_else(|| MobileError::NotFound(rel.to_string()))?;

        let mut bookmarks = self.vault.bookmarks().unwrap_or_default();
        if let Some(pos) = bookmarks.items.iter().position(|b| b.is_file(&canonical)) {
            bookmarks.items.remove(pos);
        } else {
            bookmarks
                .items
                .push(Bookmark::file(&canonical, None, None, current_unix_ms()));
        }
        self.vault.write_bookmarks(&bookmarks)?;
        Ok(bookmarks.items.iter().map(bookmark_entry_from).collect())
    }

    /// Lists all properties known across the vault (merged case-insensitively).
    pub fn list_all_properties(&self) -> Vec<VaultPropertyEntry> {
        let types = self.vault.property_types().unwrap_or_default();
        all_properties(&self.cache, &types)
            .into_iter()
            .filter(|entry| {
                // Keep all keys listed in types.json or used by indexed notes.
                entry.count > 0
                    || types
                        .types
                        .keys()
                        .any(|k| k.eq_ignore_ascii_case(&entry.name))
            })
            .map(|entry| VaultPropertyEntry {
                name: entry.name,
                value_type: entry.ty.map(|t| t.as_str()).unwrap_or("unknown"),
                count: entry.count,
            })
            .collect()
    }

    /// Lists all tags across non-excluded vault notes (merged case-insensitively).
    pub fn list_tags(&self) -> Vec<VaultTagEntry> {
        let mut tags: Vec<VaultTagEntry> = self
            .cache
            .tags_without(|path| self.excluded.is_excluded(path))
            .into_values()
            .map(|entry| VaultTagEntry {
                name: entry.name,
                count: entry.count,
            })
            .collect();
        tags.sort_by(|a, b| {
            natural_cmp(&a.name.to_lowercase(), &b.name.to_lowercase())
                .then_with(|| natural_cmp(&a.name, &b.name))
        });
        tags
    }
}

fn bookmark_entry_from(bookmark: &Bookmark) -> BookmarkEntry {
    BookmarkEntry {
        kind: bookmark.kind().to_string(),
        title: bookmark.display_title(),
        path: bookmark.path().map(str::to_string),
        subpath: bookmark.subpath().map(str::to_string),
        query: bookmark.query().map(str::to_string),
        url: bookmark.url().map(str::to_string),
        items: bookmark.items().iter().map(bookmark_entry_from).collect(),
    }
}

fn current_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_mobile_executable(id: &str) -> bool {
    matches!(
        id,
        "command-palette:open"
            | "switcher:open"
            | "global-search:open"
            | "app:open-settings"
            | "file-explorer:new-file"
            | "outline:open"
            | "backlink:open"
            | "outgoing-links:open"
            | "markdown:toggle-preview"
            | "editor:save-file"
            | "app:go-back"
            | "app:go-forward"
            | "workspace:new-tab"
            | "workspace:close"
            | "editor:undo"
            | "editor:redo"
            | "editor:toggle-bold"
            | "editor:toggle-italics"
            | "editor:toggle-strikethrough"
            | "editor:toggle-highlight"
            | "editor:toggle-code"
            | "editor:insert-wikilink"
            | "editor:insert-link"
            | "editor:insert-embed"
            | "editor:toggle-checklist-status"
            | "editor:toggle-bullet-list"
            | "editor:toggle-numbered-list"
            | "editor:toggle-blockquote"
            | "editor:set-heading-1"
            | "editor:set-heading-2"
            | "editor:set-heading-3"
            | "editor:insert-codeblock"
            | "editor:insert-callout"
            | "editor:insert-horizontal-rule"
    )
}

/// Renders Markdown source directly to Obsidian-compatible HTML without needing
/// an open vault.
pub fn render_markdown_html(markdown: &str, strict_line_breaks: bool) -> String {
    let doc = parse_with(markdown, &ParseOptions::default());
    let opts = HtmlOptions {
        obsidian_attributes: true,
        strict_line_breaks,
    };
    render_html_with(&doc, &opts)
}

fn kind_label(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Markdown => "markdown",
        FileKind::Canvas => "canvas",
        FileKind::Base => "base",
        FileKind::Image => "image",
        FileKind::Audio => "audio",
        FileKind::Video => "video",
        FileKind::Pdf => "pdf",
        FileKind::Other => "other",
    }
}

fn extract_properties(content: &str) -> Vec<PropertyItem> {
    let Some(props) = note_properties(content) else {
        return Vec::new();
    };
    props
        .entries
        .into_iter()
        .map(|entry| {
            let (value_type, values) = match entry.value {
                PropertyValue::Text(v) => (
                    if entry.key == "tags" {
                        PropertyType::Tags.as_str()
                    } else if entry.key == "aliases" {
                        PropertyType::Aliases.as_str()
                    } else {
                        PropertyType::Text.as_str()
                    },
                    vec![v],
                ),
                PropertyValue::Number(n) => (PropertyType::Number.as_str(), vec![n.to_string()]),
                PropertyValue::Checkbox(b) => {
                    (PropertyType::Checkbox.as_str(), vec![b.to_string()])
                }
                PropertyValue::List(items) => {
                    let kind = if entry.key == "tags" {
                        PropertyType::Tags.as_str()
                    } else if entry.key == "aliases" {
                        PropertyType::Aliases.as_str()
                    } else {
                        PropertyType::MultiText.as_str()
                    };
                    (kind, items)
                }
                PropertyValue::Empty => ("empty", Vec::new()),
                PropertyValue::Other(raw) => ("other", vec![raw]),
            };
            PropertyItem {
                key: entry.key,
                value_type,
                values,
            }
        })
        .collect()
}

struct SearchInputs {
    tags: Vec<String>,
    blocks: Vec<Range<usize>>,
    sections: Vec<Range<usize>>,
    tasks: Vec<TaskLine>,
}

fn search_inputs(meta: &scoria_cache::CachedMetadata, text: &str, reads: Reads) -> SearchInputs {
    let tags = if reads.tags {
        all_tags(meta)
            .into_iter()
            .map(|t| t.to_lowercase())
            .collect()
    } else {
        Vec::new()
    };
    let blocks = if reads.blocks {
        meta.sections
            .iter()
            .map(|s| s.position.start.offset..s.position.end.offset)
            .collect()
    } else {
        Vec::new()
    };
    let mut sections = Vec::new();
    if reads.sections {
        let mut start = 0;
        for h in &meta.headings {
            let at = h.position.start.offset.min(text.len());
            if at > start {
                sections.push(start..at);
            }
            start = at;
        }
        if start < text.len() {
            sections.push(start..text.len());
        }
    }
    let tasks = if reads.tasks {
        meta.list_items
            .iter()
            .filter_map(|item| {
                item.task.map(|c| TaskLine {
                    range: item.position.start.offset..item.position.end.offset,
                    done: c != ' ',
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    SearchInputs {
        tags,
        blocks,
        sections,
        tasks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample_vault() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".obsidian")).unwrap();
        std::fs::create_dir_all(root.join("Notes")).unwrap();
        std::fs::write(
            root.join(".obsidian/app.json"),
            r#"{"strictLineBreaks": true}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("Index.md"),
            "---\ntitle: Home Note\ntags: [guide]\npublished: true\n---\n# Home\n\nSee [[Notes/Target|Target Note]] and ![[Notes/Target]] #guide\n",
        )
        .unwrap();
        std::fs::write(
            root.join("Notes/Target.md"),
            "# Target\n\nHello mobile Scoria.\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn opens_lists_reads_searches_and_writes_vault() {
        let dir = sample_vault();
        let mut mv = MobileVault::open(dir.path()).unwrap();

        let info = mv.info();
        assert_eq!(info.note_count, 2);
        assert!(info.strict_line_breaks);

        let listing = mv.list_files();
        assert_eq!(listing.folders, vec!["Notes"]);
        assert_eq!(listing.files.len(), 2);

        let index = mv.read_note("Index.md").unwrap();
        assert_eq!(index.properties.len(), 3);
        assert_eq!(index.properties[0].key, "title");
        assert_eq!(index.properties[0].values, vec!["Home Note"]);
        assert_eq!(index.properties[1].key, "tags");
        assert_eq!(index.properties[1].values, vec!["guide"]);
        assert_eq!(index.embeds.len(), 1);
        assert_eq!(
            index.embeds[0].resolved_path.as_deref(),
            Some("Notes/Target.md")
        );
        assert!(index.embeds[0]
            .embedded_html
            .as_deref()
            .unwrap_or("")
            .contains("Hello mobile Scoria."));

        let target = mv.read_note("Notes/Target.md").unwrap();
        assert_eq!(target.backlinks.len(), 2);
        assert_eq!(target.backlinks[0].source, "Index.md");
        assert!(target.html.contains("Hello mobile Scoria."));

        assert_eq!(
            mv.resolve_link("Target", "Index.md").as_deref(),
            Some("Notes/Target.md")
        );

        let hits = mv.search("mobile", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "Notes/Target.md");

        let quick = mv.quick_switch("trg", 5);
        assert_eq!(quick[0].path, "Notes/Target.md");

        mv.create_note("Notes/Created.md", "# New\n\n[[Index]]\n")
            .unwrap();
        assert!(dir.path().join("Notes/Created.md").is_file());
        mv.write_note("Notes/Created.md", "# Updated\n\n[[Index]]\n")
            .unwrap();
        let updated = mv.read_note("Notes/Created.md").unwrap();
        assert!(updated.content.starts_with("# Updated"));
        assert_eq!(mv.read_note("Index.md").unwrap().backlinks.len(), 1);
    }

    #[test]
    fn editor_preserves_crlf_and_bom_with_undo_redo_and_formatting() {
        let dir = sample_vault();
        let original =
            "\u{feff}---\r\ntitle: Legacy\r\nunknown_key: keep-me\r\n---\r\nHello world\r\n";
        std::fs::write(dir.path().join("Notes/CRLF.md"), original).unwrap();

        let mut mv = MobileVault::open(dir.path()).unwrap();
        let state = mv.open_editor("Notes/CRLF.md").unwrap();
        assert!(state.crlf);
        assert!(state.bom);
        assert!(!state.dirty);
        assert!(!state.can_undo);

        let world_start = state.text.find("world").unwrap();
        let bold = mv
            .editor_action("bold", world_start, world_start + "world".len())
            .unwrap();
        assert!(bold.text.contains("Hello **world**"));
        assert!(bold.can_undo);
        assert!(bold.dirty);

        let saved_view = mv.save_editor().unwrap();
        assert!(saved_view.content.contains("\u{feff}---\r\n"));
        assert!(saved_view.content.contains("Hello **world**\r\n"));
        assert!(saved_view.content.contains("unknown_key: keep-me"));

        let undone = mv.editor_action("undo", 0, 0).unwrap();
        assert!(undone.text.contains("Hello world"));
        assert!(undone.can_redo);

        mv.save_editor().unwrap();
        let disk_after_undo = std::fs::read_to_string(dir.path().join("Notes/CRLF.md")).unwrap();
        assert_eq!(disk_after_undo, original);
    }

    #[test]
    fn commands_respect_core_plugins_and_pins() {
        let dir = sample_vault();
        std::fs::write(
            dir.path().join(".obsidian/core-plugins.json"),
            r#"{"outline": true, "graph": false}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/command-palette.json"),
            r#"{"pinned": ["markdown:toggle-preview"]}"#,
        )
        .unwrap();

        let mv = MobileVault::open(dir.path()).unwrap();
        let all = mv.list_commands("", 200);
        assert!(all
            .first()
            .is_some_and(|c| c.id == "markdown:toggle-preview" && c.pinned));
        assert!(all
            .iter()
            .any(|c| c.id == "outline:open" && c.executable_on_mobile));
        assert!(!all.iter().any(|c| c.id == "graph:open"));

        let bold_hits = mv.list_commands("toggle bold", 10);
        assert_eq!(bold_hits[0].id, "editor:toggle-bold");

        // Unpinned empty query returns alphabetical Obsidian command names first.
        std::fs::write(dir.path().join(".obsidian/command-palette.json"), "{}").unwrap();
        let mv_unpinned = MobileVault::open(dir.path()).unwrap();
        let unpinned = mv_unpinned.list_commands("", 250);
        assert_eq!(unpinned.first().map(|c| c.name.as_str()), Some("Add alias"));
        assert!(unpinned.len() > 80);
    }

    #[test]
    fn settings_update_preserves_unknown_keys_and_assembles_theme_css() {
        let dir = sample_vault();
        std::fs::create_dir_all(dir.path().join(".obsidian/themes/Sienna")).unwrap();
        std::fs::create_dir_all(dir.path().join(".obsidian/snippets")).unwrap();
        std::fs::write(
            dir.path().join(".obsidian/themes/Sienna/manifest.json"),
            r#"{"name":"Sienna","version":"1.0.0"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/themes/Sienna/theme.css"),
            "body { letter-spacing: 0.01em; }",
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/snippets/compact.css"),
            "h1 { margin-top: 0.5em; }",
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/appearance.json"),
            r#"{"theme":"obsidian","unknownAppearanceKey":42}"#,
        )
        .unwrap();

        let mut mv = MobileVault::open(dir.path()).unwrap();
        let initial = mv.settings();
        assert_eq!(initial.theme, "obsidian");
        assert_eq!(initial.available_themes, vec!["Sienna"]);
        assert_eq!(initial.available_snippets, vec!["compact"]);

        let updated = mv
            .update_settings(
                r##"{
                  "theme": "moonstone",
                  "css_theme": "Sienna",
                  "accent_color": "#ca2b27",
                  "base_font_size": 18,
                  "interface_font_family": "Inter, Sans",
                  "enabled_css_snippets": ["compact"],
                  "show_inline_title": false,
                  "new_link_format": "relative",
                  "core_plugins": {"audio-recorder": true}
                }"##,
            )
            .unwrap();
        assert_eq!(updated.theme, "moonstone");
        assert_eq!(updated.accent_color.as_deref(), Some("#ca2b27"));
        assert_eq!(updated.base_font_size, 18);
        assert!(!updated.show_inline_title);
        assert_eq!(updated.new_link_format, "relative");
        assert!(updated
            .core_plugins
            .iter()
            .any(|p| p.id == "audio-recorder" && p.enabled));

        let raw_appearance =
            std::fs::read_to_string(dir.path().join(".obsidian/appearance.json")).unwrap();
        assert!(raw_appearance.contains("unknownAppearanceKey"));
        assert!(raw_appearance.contains("Sienna"));

        let css = mv.theme_css();
        assert!(css.contains("letter-spacing: 0.01em"));
        assert!(css.contains("margin-top: 0.5em"));
        assert!(css.contains("--interactive-accent: #ca2b27;"));
        assert!(css.contains("--font-text-size: 18px;"));
        assert!(css.contains("--font-interface-override: Inter, Sans;"));
    }

    #[test]
    fn lists_bookmarks_properties_and_tags_for_sidebar() {
        let dir = sample_vault();
        let mut mv = MobileVault::open(dir.path()).unwrap();

        assert!(mv.list_bookmarks().is_empty());
        let added = mv.toggle_file_bookmark("Notes/Target.md").unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].kind, "file");
        assert_eq!(added[0].title, "Target");
        assert_eq!(added[0].path.as_deref(), Some("Notes/Target.md"));

        let removed = mv.toggle_file_bookmark("Notes/Target.md").unwrap();
        assert!(removed.is_empty());

        let props = mv.list_all_properties();
        assert_eq!(props.len(), 3);
        assert!(props
            .iter()
            .any(|p| p.name == "published" && p.value_type == "checkbox" && p.count == 1));
        assert!(props
            .iter()
            .any(|p| p.name == "tags" && p.value_type == "tags" && p.count == 1));
        assert!(props
            .iter()
            .any(|p| p.name == "title" && p.value_type == "text" && p.count == 1));

        let tags = mv.list_tags();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "guide");
        assert_eq!(tags[0].count, 2);

        mv.create_folder("Projects/Field").unwrap();
        assert!(dir.path().join("Projects/Field").is_dir());
        assert!(mv
            .list_files()
            .folders
            .iter()
            .any(|f| f == "Projects/Field"));

        let copy = mv.duplicate_file("Notes/Target.md").unwrap();
        assert_eq!(copy, "Notes/Target 1.md");
        let moved = mv.rename_file(&copy, "Projects/Field/Moved.md").unwrap();
        assert_eq!(moved, "Projects/Field/Moved.md");
        mv.merge_files(&moved, "Index.md").unwrap();
        assert!(mv.read_note(&moved).is_err());
        let merged_index = mv.read_note("Index.md").unwrap();
        assert!(merged_index.content.contains("Hello mobile Scoria."));

        mv.create_note("Notes/Temp.md", "# Temp\n").unwrap();
        mv.trash_file("Notes/Temp.md").unwrap();
        assert!(mv.read_note("Notes/Temp.md").is_err());
    }
}
