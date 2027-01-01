//! Mobile settings snapshot, safe `.obsidian/{app,appearance}.json` updates,
//! and community theme / CSS snippet assembly for reading views.

use crate::MobileError;
use scoria_formats::config::{AppConfig, AppearanceConfig};
use scoria_vault::Vault;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Consolidated Obsidian appearance + editor settings exposed to mobile clients.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobileSettings {
    pub theme: String,
    pub css_theme: Option<String>,
    pub available_themes: Vec<String>,
    pub accent_color: Option<String>,
    pub base_font_size: u32,
    pub enabled_css_snippets: Vec<String>,
    pub available_snippets: Vec<String>,
    pub readable_line_length: bool,
    pub strict_line_breaks: bool,
    pub show_inline_title: bool,
    pub properties_in_document: String,
    pub use_tab: bool,
    pub tab_size: u8,
    pub smart_indent_list: bool,
    pub default_view_mode: String,
}

/// Partial update payload decoded from mobile UI settings actions.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SettingsPatch {
    pub theme: Option<String>,
    pub css_theme: Option<String>,
    pub accent_color: Option<String>,
    pub base_font_size: Option<u32>,
    pub enabled_css_snippets: Option<Vec<String>>,
    pub readable_line_length: Option<bool>,
    pub strict_line_breaks: Option<bool>,
    pub show_inline_title: Option<bool>,
    pub properties_in_document: Option<String>,
    pub use_tab: Option<bool>,
    pub tab_size: Option<u8>,
    pub smart_indent_list: Option<bool>,
    pub default_view_mode: Option<String>,
}

pub fn build_settings(
    vault: &Vault,
    app: &AppConfig,
    appearance: &AppearanceConfig,
) -> MobileSettings {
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
        use_tab: app.use_tab.unwrap_or(true),
        tab_size: app.tab_size.unwrap_or(4).clamp(1, 8),
        smart_indent_list: app.smart_indent_list.unwrap_or(true),
        default_view_mode: app
            .default_view_mode
            .clone()
            .filter(|v| matches!(v.as_str(), "preview" | "source"))
            .unwrap_or_else(|| "preview".to_string()),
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
    out.push_str("}\n");

    out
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
