//! Mobile settings snapshot, safe `.obsidian/{app,appearance}.json` updates,
//! and community theme / CSS snippet assembly for reading views.

use crate::MobileError;
use scoria_formats::config::{AppConfig, AppearanceConfig, CorePlugins, CORE_PLUGINS};
use scoria_vault::Vault;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CorePluginItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
}

/// Consolidated Obsidian appearance + editor settings exposed to mobile clients.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobileSettings {
    pub theme: String,
    pub css_theme: Option<String>,
    pub available_themes: Vec<String>,
    pub accent_color: Option<String>,
    pub base_font_size: u32,
    pub base_font_size_action: bool,
    pub interface_font_family: Option<String>,
    pub text_font_family: Option<String>,
    pub monospace_font_family: Option<String>,
    pub enabled_css_snippets: Vec<String>,
    pub available_snippets: Vec<String>,
    pub readable_line_length: bool,
    pub strict_line_breaks: bool,
    pub show_inline_title: bool,
    pub properties_in_document: String,
    pub fold_heading: bool,
    pub fold_indent: bool,
    pub show_line_number: bool,
    pub show_indent_guide: bool,
    pub right_to_left: bool,
    pub spellcheck: bool,
    pub auto_pair_brackets: bool,
    pub auto_pair_markdown: bool,
    pub auto_convert_html: bool,
    pub vim_mode: bool,
    pub use_tab: bool,
    pub tab_size: u8,
    pub smart_indent_list: bool,
    pub default_view_mode: String,
    pub focus_new_tab: bool,
    pub new_file_location: String,
    pub new_file_folder_path: Option<String>,
    pub attachment_folder_path: Option<String>,
    pub new_link_format: String,
    pub always_update_links: bool,
    pub use_markdown_links: bool,
    pub show_unsupported_files: bool,
    pub prompt_delete: bool,
    pub trash_option: String,
    pub user_ignore_filters: Vec<String>,
    pub core_plugins: Vec<CorePluginItem>,
    pub pinned_commands: Vec<String>,
}

/// Partial update payload decoded from mobile UI settings actions.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SettingsPatch {
    pub theme: Option<String>,
    pub css_theme: Option<String>,
    pub accent_color: Option<String>,
    pub base_font_size: Option<u32>,
    pub base_font_size_action: Option<bool>,
    pub interface_font_family: Option<String>,
    pub text_font_family: Option<String>,
    pub monospace_font_family: Option<String>,
    pub enabled_css_snippets: Option<Vec<String>>,
    pub readable_line_length: Option<bool>,
    pub strict_line_breaks: Option<bool>,
    pub show_inline_title: Option<bool>,
    pub properties_in_document: Option<String>,
    pub fold_heading: Option<bool>,
    pub fold_indent: Option<bool>,
    pub show_line_number: Option<bool>,
    pub show_indent_guide: Option<bool>,
    pub right_to_left: Option<bool>,
    pub spellcheck: Option<bool>,
    pub auto_pair_brackets: Option<bool>,
    pub auto_pair_markdown: Option<bool>,
    pub auto_convert_html: Option<bool>,
    pub vim_mode: Option<bool>,
    pub use_tab: Option<bool>,
    pub tab_size: Option<u8>,
    pub smart_indent_list: Option<bool>,
    pub default_view_mode: Option<String>,
    pub focus_new_tab: Option<bool>,
    pub new_file_location: Option<String>,
    pub new_file_folder_path: Option<String>,
    pub attachment_folder_path: Option<String>,
    pub new_link_format: Option<String>,
    pub always_update_links: Option<bool>,
    pub use_markdown_links: Option<bool>,
    pub show_unsupported_files: Option<bool>,
    pub prompt_delete: Option<bool>,
    pub trash_option: Option<String>,
    pub user_ignore_filters: Option<Vec<String>>,
    pub core_plugins: Option<HashMap<String, bool>>,
    pub pinned_commands: Option<Vec<String>>,
}

pub fn build_settings(
    vault: &Vault,
    app: &AppConfig,
    appearance: &AppearanceConfig,
) -> MobileSettings {
    let existing_core_plugins = vault.core_plugins().ok().flatten();
    let core_plugins = CORE_PLUGINS
        .iter()
        .map(|plugin| CorePluginItem {
            id: plugin.id.to_string(),
            name: plugin.name.to_string(),
            description: plugin.description.to_string(),
            enabled: CorePlugins::is_enabled_or_default(existing_core_plugins.as_ref(), plugin),
        })
        .collect();

    MobileSettings {
        theme: appearance
            .theme
            .clone()
            .filter(|t| matches!(t.as_str(), "system" | "moonstone" | "obsidian"))
            .unwrap_or_else(|| "system".to_string()),
        css_theme: appearance.css_theme.clone().filter(|s| !s.is_empty()),
        available_themes: vault.css_themes(),
        accent_color: appearance.accent_color.clone().filter(|s| !s.is_empty()),
        base_font_size: appearance.base_font_size.unwrap_or(16).clamp(12, 28),
        base_font_size_action: appearance.base_font_size_action.unwrap_or(false),
        interface_font_family: appearance
            .interface_font_family
            .clone()
            .filter(|s| !s.is_empty()),
        text_font_family: appearance
            .text_font_family
            .clone()
            .filter(|s| !s.is_empty()),
        monospace_font_family: appearance
            .monospace_font_family
            .clone()
            .filter(|s| !s.is_empty()),
        enabled_css_snippets: appearance.enabled_css_snippets.clone().unwrap_or_default(),
        available_snippets: vault.css_snippets(),
        readable_line_length: app.readable_line_length.unwrap_or(true),
        strict_line_breaks: app.strict_line_breaks.unwrap_or(false),
        show_inline_title: app.show_inline_title.unwrap_or(true),
        properties_in_document: app
            .properties_in_document
            .clone()
            .filter(|v| matches!(v.as_str(), "visible" | "hidden" | "source"))
            .unwrap_or_else(|| "visible".to_string()),
        fold_heading: app.fold_heading.unwrap_or(true),
        fold_indent: app.fold_indent.unwrap_or(true),
        show_line_number: app.show_line_number.unwrap_or(false),
        show_indent_guide: app.show_indent_guide.unwrap_or(true),
        right_to_left: app.right_to_left.unwrap_or(false),
        spellcheck: app.spellcheck.unwrap_or(true),
        auto_pair_brackets: app.auto_pair_brackets.unwrap_or(true),
        auto_pair_markdown: app.auto_pair_markdown.unwrap_or(true),
        auto_convert_html: app.auto_convert_html.unwrap_or(true),
        vim_mode: app.vim_mode.unwrap_or(false),
        use_tab: app.use_tab.unwrap_or(true),
        tab_size: app.tab_size.unwrap_or(4).clamp(1, 8),
        smart_indent_list: app.smart_indent_list.unwrap_or(true),
        default_view_mode: app
            .default_view_mode
            .clone()
            .filter(|v| matches!(v.as_str(), "preview" | "source"))
            .unwrap_or_else(|| "preview".to_string()),
        focus_new_tab: app.focus_new_tab.unwrap_or(true),
        new_file_location: app
            .new_file_location
            .clone()
            .filter(|v| matches!(v.as_str(), "root" | "current" | "folder"))
            .unwrap_or_else(|| "root".to_string()),
        new_file_folder_path: app.new_file_folder_path.clone().filter(|s| !s.is_empty()),
        attachment_folder_path: app.attachment_folder_path.clone().filter(|s| !s.is_empty()),
        new_link_format: app
            .new_link_format
            .clone()
            .filter(|v| matches!(v.as_str(), "shortest" | "relative" | "absolute"))
            .unwrap_or_else(|| "shortest".to_string()),
        always_update_links: app.always_update_links.unwrap_or(false),
        use_markdown_links: app.use_markdown_links.unwrap_or(false),
        show_unsupported_files: app.show_unsupported_files.unwrap_or(false),
        prompt_delete: app.prompt_delete.unwrap_or(true),
        trash_option: app
            .trash_option
            .clone()
            .filter(|v| matches!(v.as_str(), "system" | "local" | "none"))
            .unwrap_or_else(|| "system".to_string()),
        user_ignore_filters: app.ignore_filters().to_vec(),
        core_plugins,
        pinned_commands: vault
            .command_palette_config()
            .map(|c| c.pinned)
            .unwrap_or_default(),
    }
}

pub fn apply_patch(
    vault: &Vault,
    app: &mut AppConfig,
    appearance: &mut AppearanceConfig,
    patch: SettingsPatch,
) -> Result<MobileSettings, MobileError> {
    let mut app_dirty = false;
    let mut appearance_dirty = false;

    if let Some(theme) = patch.theme {
        if matches!(theme.as_str(), "system" | "moonstone" | "obsidian") {
            appearance.theme = Some(theme);
            appearance_dirty = true;
        }
    }
    if let Some(css_theme) = patch.css_theme {
        let normalized = if css_theme.trim().is_empty() {
            String::new()
        } else {
            css_theme.trim().to_string()
        };
        appearance.css_theme = Some(normalized);
        appearance_dirty = true;
    }
    if let Some(accent) = patch.accent_color {
        let trimmed = accent.trim();
        appearance.accent_color = Some(if trimmed.is_empty() {
            String::new()
        } else if trimmed.starts_with('#') {
            trimmed.to_string()
        } else {
            format!("#{trimmed}")
        });
        appearance_dirty = true;
    }
    if let Some(size) = patch.base_font_size {
        appearance.base_font_size = Some(size.clamp(12, 28));
        appearance_dirty = true;
    }
    if let Some(val) = patch.base_font_size_action {
        appearance.base_font_size_action = Some(val);
        appearance_dirty = true;
    }
    if let Some(family) = patch.interface_font_family {
        appearance.interface_font_family = Some(family.trim().to_string());
        appearance_dirty = true;
    }
    if let Some(family) = patch.text_font_family {
        appearance.text_font_family = Some(family.trim().to_string());
        appearance_dirty = true;
    }
    if let Some(family) = patch.monospace_font_family {
        appearance.monospace_font_family = Some(family.trim().to_string());
        appearance_dirty = true;
    }
    if let Some(snippets) = patch.enabled_css_snippets {
        appearance.enabled_css_snippets = Some(snippets);
        appearance_dirty = true;
    }

    if let Some(val) = patch.readable_line_length {
        app.readable_line_length = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.strict_line_breaks {
        app.strict_line_breaks = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.show_inline_title {
        app.show_inline_title = Some(val);
        app_dirty = true;
    }
    if let Some(mode) = patch.properties_in_document {
        if matches!(mode.as_str(), "visible" | "hidden" | "source") {
            app.properties_in_document = Some(mode);
            app_dirty = true;
        }
    }
    if let Some(val) = patch.fold_heading {
        app.fold_heading = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.fold_indent {
        app.fold_indent = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.show_line_number {
        app.show_line_number = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.show_indent_guide {
        app.show_indent_guide = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.right_to_left {
        app.right_to_left = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.spellcheck {
        app.spellcheck = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.auto_pair_brackets {
        app.auto_pair_brackets = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.auto_pair_markdown {
        app.auto_pair_markdown = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.auto_convert_html {
        app.auto_convert_html = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.vim_mode {
        app.vim_mode = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.use_tab {
        app.use_tab = Some(val);
        app_dirty = true;
    }
    if let Some(size) = patch.tab_size {
        app.tab_size = Some(size.clamp(1, 8));
        app_dirty = true;
    }
    if let Some(val) = patch.smart_indent_list {
        app.smart_indent_list = Some(val);
        app_dirty = true;
    }
    if let Some(mode) = patch.default_view_mode {
        if matches!(mode.as_str(), "preview" | "source") {
            app.default_view_mode = Some(mode);
            app_dirty = true;
        }
    }
    if let Some(val) = patch.focus_new_tab {
        app.focus_new_tab = Some(val);
        app_dirty = true;
    }
    if let Some(loc) = patch.new_file_location {
        if matches!(loc.as_str(), "root" | "current" | "folder") {
            app.new_file_location = Some(loc);
            app_dirty = true;
        }
    }
    if let Some(folder) = patch.new_file_folder_path {
        app.new_file_folder_path = Some(folder.trim().to_string());
        app_dirty = true;
    }
    if let Some(folder) = patch.attachment_folder_path {
        app.attachment_folder_path = Some(folder.trim().to_string());
        app_dirty = true;
    }
    if let Some(fmt) = patch.new_link_format {
        if matches!(fmt.as_str(), "shortest" | "relative" | "absolute") {
            app.new_link_format = Some(fmt);
            app_dirty = true;
        }
    }
    if let Some(val) = patch.always_update_links {
        app.always_update_links = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.use_markdown_links {
        app.use_markdown_links = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.show_unsupported_files {
        app.show_unsupported_files = Some(val);
        app_dirty = true;
    }
    if let Some(val) = patch.prompt_delete {
        app.prompt_delete = Some(val);
        app_dirty = true;
    }
    if let Some(opt) = patch.trash_option {
        if matches!(opt.as_str(), "system" | "local" | "none") {
            app.trash_option = Some(opt);
            app_dirty = true;
        }
    }
    if let Some(filters) = patch.user_ignore_filters {
        app.set_ignore_filters(filters);
        app_dirty = true;
    }
    if let Some(plugin_updates) = patch.core_plugins {
        let mut current = vault.core_plugins().ok().flatten().unwrap_or_else(|| {
            let mut map = match CorePlugins::Map(Default::default()) {
                CorePlugins::Map(m) => m,
                CorePlugins::List(_) => unreachable!(),
            };
            for plugin in CORE_PLUGINS {
                map.insert(plugin.id.to_string(), plugin.default_on);
            }
            CorePlugins::Map(map)
        });
        match &mut current {
            CorePlugins::Map(map) => {
                for (id, enabled) in plugin_updates {
                    map.insert(id, enabled);
                }
            }
            CorePlugins::List(list) => {
                for (id, enabled) in plugin_updates {
                    if enabled {
                        if !list.iter().any(|x| x == &id) {
                            list.push(id);
                        }
                    } else {
                        list.retain(|x| x != &id);
                    }
                }
            }
        }
        vault
            .write_config("core-plugins.json", &current)
            .map_err(|e| MobileError::Operation(e.to_string()))?;
    }
    if let Some(pinned) = patch.pinned_commands {
        let mut cfg = vault.command_palette_config().unwrap_or_default();
        cfg.pinned = pinned;
        vault
            .write_command_palette(&cfg)
            .map_err(|e| MobileError::Operation(e.to_string()))?;
    }

    if app_dirty {
        vault
            .write_config("app.json", app)
            .map_err(|e| MobileError::Operation(e.to_string()))?;
    }
    if appearance_dirty {
        vault
            .write_config("appearance.json", appearance)
            .map_err(|e| MobileError::Operation(e.to_string()))?;
    }

    Ok(build_settings(vault, app, appearance))
}

/// Assembles Obsidian CSS theme + enabled snippets + root appearance variables.
pub fn build_theme_css(vault: &Vault, appearance: &AppearanceConfig) -> String {
    let mut out = String::new();
    let config_dir = vault.root().join(vault.config_dir());

    if let Some(theme_name) = appearance.css_theme.as_deref().filter(|s| !s.is_empty()) {
        if is_safe_single_name(theme_name) {
            let theme_css = config_dir.join("themes").join(theme_name).join("theme.css");
            if let Ok(css) = read_regular_utf8(&theme_css) {
                out.push_str("/* Theme: ");
                out.push_str(theme_name);
                out.push_str(" */\n");
                out.push_str(&css);
                out.push('\n');
            }
        }
    }

    if let Some(snippets) = appearance.enabled_css_snippets.as_ref() {
        for snippet in snippets {
            if !is_safe_single_name(snippet) {
                continue;
            }
            let snippet_path = config_dir.join("snippets").join(format!("{snippet}.css"));
            if let Ok(css) = read_regular_utf8(&snippet_path) {
                out.push_str("/* Snippet: ");
                out.push_str(snippet);
                out.push_str(" */\n");
                out.push_str(&css);
                out.push('\n');
            }
        }
    }

    let font_size = appearance.base_font_size.unwrap_or(16).clamp(12, 28);
    out.push_str(":root {\n  --font-text-size: ");
    out.push_str(&font_size.to_string());
    out.push_str("px;\n");
    if let Some(accent) = appearance
        .accent_color
        .as_deref()
        .filter(|s| is_safe_hex_color(s))
    {
        out.push_str("  --accent: ");
        out.push_str(accent);
        out.push_str(";\n  --interactive-accent: ");
        out.push_str(accent);
        out.push_str(";\n  --text-accent: ");
        out.push_str(accent);
        out.push_str(";\n");
    }
    if let Some(font) = appearance
        .interface_font_family
        .as_deref()
        .filter(|s| is_safe_css_font_list(s))
    {
        out.push_str("  --font-interface-override: ");
        out.push_str(font);
        out.push_str(";\n");
    }
    if let Some(font) = appearance
        .text_font_family
        .as_deref()
        .filter(|s| is_safe_css_font_list(s))
    {
        out.push_str("  --font-text-override: ");
        out.push_str(font);
        out.push_str(";\n");
    }
    if let Some(font) = appearance
        .monospace_font_family
        .as_deref()
        .filter(|s| is_safe_css_font_list(s))
    {
        out.push_str("  --font-monospace-override: ");
        out.push_str(font);
        out.push_str(";\n");
    }
    out.push_str("}\n");

    out
}

fn is_safe_css_font_list(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && !trimmed.contains(';')
        && !trimmed.contains('{')
        && !trimmed.contains('}')
        && !trimmed.contains('\n')
        && !trimmed.contains('\r')
        && !trimmed.contains('\0')
}

fn is_safe_single_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains('\0')
}

fn is_safe_hex_color(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or("");
    matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_regular_utf8(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    std::fs::read_to_string(path)
}
