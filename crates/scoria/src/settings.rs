//! The Settings window (`app:open-settings`, Ctrl+,): the tabs Obsidian
//! 1.14.4 shows (General, Appearance, Interface, Editor, Files and links,
//! Hotkeys, Core plugins, Community plugins, then one per enabled core
//! plugin with options) with every value read from `.obsidian/`.
//!
//! Obsidian draws Settings as a modal over the workspace. Scoria gives it
//! a window of its own, the way it does the vault manager and Help: the
//! vault behind it stays readable and usable while a setting is changed,
//! and the panel is sized and moved by the desktop rather than by a
//! backdrop. [`SettingsView`] is the panel, held by the workspace so its
//! state outlives the window; [`SettingsWindow`] is the window around it.
//!
//! Toggles write. Each one carries a [`Flag`] naming the key Obsidian
//! writes, what that key means when it is absent, and how to read and set
//! it, so the state a control shows and the bytes a click writes cannot
//! drift apart. A click clones the config, flips the one field and emits
//! [`SettingChange`]; the workspace writes the file and applies what the
//! running app can change on the spot. `Vault::write_config` merges into
//! the file's own JSON, so nothing but the changed key moves.
//!
//! A dropdown writes the option it names, a slider the step it is clicked
//! on and a text field what is typed into it, each through the same table
//! its own display is read from. Every row also
//! says how far it gets in Scoria ([`Honored`]): nothing on a setting the
//! app follows as you click it, "on restart" for the theme and fonts, and
//! "not in Scoria yet" for the ones written only for Obsidian to read. The
//! vault is shared, so writing a setting Scoria ignores is still worth
//! doing — pretending it changes something here is not.

use crate::a11y::{Accessible, ComboBox, Slider};
use crate::assets::{logo, DISPLAY_FONT_FAMILY};
use crate::chooser::{Chooser, ChooserEvent, Row as ChooserRow};
use crate::colour_picker::{normalize_hex, ColourPicker, Hsv, PICKER_SQUARE};
use crate::palette::hotkey_chip;
use crate::plugin_tab::{
    dropdown_label, interned, shown_number, slider_cells, PluginControl, PluginRow, PluginTab,
    PluginValue,
};
use crate::prompt::{Prompt, PromptAction, PromptButton, PromptEvent, PromptSpec};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::{fonts, Theme};
use crate::workspace::{
    client_frame, frame_window_options, traffic_light_strip, window_title_row, Commands,
    VaultState, WindowCorners, Workspace,
};
use gpui::{
    actions, deferred, div, point, prelude::*, px, radians, size, uniform_list, Animation,
    AnimationExt, App, Bounds, Context, DragMoveEvent, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Hsla, KeyBinding, KeyDownEvent, Keystroke, MouseButton, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollHandle, ScrollStrategy, SharedString, Subscription, Task,
    Transformation, UniformListScrollHandle, WeakEntity, Window, WindowBounds, WindowHandle,
    WindowOptions,
};
use scoria_commands::{hotkey_label, keystroke, Command};
use scoria_formats::config::{
    js_number, FileRecoveryConfig, FILE_RECOVERY_DEFAULT_INTERVAL, FILE_RECOVERY_DEFAULT_KEEP_DAYS,
};
use scoria_formats::config::{
    AppConfig, AppearanceConfig, BacklinkConfig, CanvasConfig, CommandPaletteConfig, CorePlugins,
    DailyNotesConfig, Hotkey, Hotkeys, NoteComposerConfig, PagePreviewConfig, SwitcherConfig,
    TemplatesConfig, WebviewerConfig, ZkPrefixerConfig, CORE_PLUGINS, DAILY_NOTE_DEFAULT_FORMAT,
    WEBVIEWER_DEFAULT_SEARCH_URL, ZK_PREFIXER_DEFAULT_FORMAT,
};
use scoria_search::{fuzzy_match, fuzzy_match_path};
use scoria_templates as templates;
#[cfg(feature = "plugins")]
use scoria_vault::restricted::Switch;
use serde_json::{json, Value};
use std::ops::Range;
#[cfg(feature = "plugins")]
use std::path::PathBuf;
#[cfg(feature = "plugins")]
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

actions!(settings, [Close]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some("Settings"))]);
}

/// Core plugins that get their own options tab once enabled, in the order
/// Obsidian holds them (`app.setting.pluginTabs`). The navigation lists them
/// by name instead: see [`nav_plugin_tabs`].
const PLUGIN_TABS: &[(&str, &str)] = &[
    ("switcher", "Quick switcher"),
    ("sync", "Sync"),
    ("backlink", "Backlinks"),
    ("canvas", "Canvas"),
    ("page-preview", "Page preview"),
    ("daily-notes", "Daily notes"),
    ("templates", "Templates"),
    ("note-composer", "Note composer"),
    ("command-palette", "Command palette"),
    ("zk-prefixer", "Unique note creator"),
    ("file-recovery", "File recovery"),
    ("webviewer", "Web viewer"),
];

/// The option tabs under the navigation's Core plugins heading: those of
/// [`PLUGIN_TABS`] that `enabled` keeps, by name. Obsidian 1.15.1 lists
/// them alphabetically, Backlinks first and Templates last, whatever order
/// it holds them in (Parity gate day 7, D62).
fn nav_plugin_tabs(enabled: impl Fn(&str) -> bool) -> Vec<&'static str> {
    let mut tabs: Vec<(&str, &str)> = PLUGIN_TABS
        .iter()
        .copied()
        .filter(|(id, _)| enabled(id))
        .collect();
    tabs.sort_by_key(|(_, name)| *name);
    tabs.into_iter().map(|(id, _)| id).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Appearance,
    Interface,
    Editor,
    Files,
    Hotkeys,
    CorePlugins,
    CommunityPlugins,
    Plugin(&'static str),
    /// A community plugin's own tab, by the plugin's id: the rows it
    /// describes (see [`crate::plugin_tab`]), listed under the navigation's
    /// Community plugins heading while the plugin is enabled and has any.
    Community(&'static str),
}

impl Tab {
    const OPTIONS: &'static [Tab] = &[
        Tab::General,
        Tab::Appearance,
        Tab::Interface,
        Tab::Editor,
        Tab::Files,
        Tab::Hotkeys,
        Tab::CorePlugins,
        Tab::CommunityPlugins,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Appearance => "Appearance",
            Tab::Interface => "Interface",
            Tab::Editor => "Editor",
            Tab::Files => "Files and links",
            Tab::Hotkeys => "Hotkeys",
            Tab::CorePlugins => "Core plugins",
            Tab::CommunityPlugins => "Community plugins",
            Tab::Plugin(id) => PLUGIN_TABS
                .iter()
                .find(|(pid, _)| *pid == id)
                .map(|(_, name)| *name)
                .unwrap_or(id),
            // The tab is titled with the manifest's name, which the view
            // holds: see `SettingsView::tab_title`.
            Tab::Community(id) => id,
        }
    }

    /// The name [`Tab::parse`] takes back, for `--settings` and for the
    /// control socket's state dump; [`Tab::name`] is the label on the tab,
    /// which does not round trip ("Files and links").
    pub fn id(self) -> &'static str {
        match self {
            Tab::General => "general",
            Tab::Appearance => "appearance",
            Tab::Interface => "interface",
            Tab::Editor => "editor",
            Tab::Files => "files",
            Tab::Hotkeys => "hotkeys",
            Tab::CorePlugins => "core-plugins",
            Tab::CommunityPlugins => "community-plugins",
            Tab::Plugin(id) | Tab::Community(id) => id,
        }
    }

    /// Parses `--settings <name>`: a tab name, its Obsidian tab id, or a
    /// plugin id. Obsidian's id for a community plugin's tab is the
    /// plugin's own (`app.setting.openTabById`), so a name that is none of
    /// the others and has an id's shape is taken for one; Settings opens
    /// on Community plugins when no such plugin has a tab.
    pub fn parse(name: &str) -> Option<Tab> {
        let n = name.trim().to_lowercase();
        let tab = match n.as_str() {
            "general" | "about" => Tab::General,
            "appearance" => Tab::Appearance,
            "interface" => Tab::Interface,
            "editor" => Tab::Editor,
            "files" | "file" | "files and links" => Tab::Files,
            "hotkeys" => Tab::Hotkeys,
            "core plugins" | "plugins" | "core-plugins" => Tab::CorePlugins,
            "community plugins" | "community-plugins" => Tab::CommunityPlugins,
            _ => {
                let core = PLUGIN_TABS
                    .iter()
                    .find(|(id, label)| *id == n || label.to_lowercase() == n);
                match core {
                    Some((id, _)) => Tab::Plugin(id),
                    None => Tab::Community(interned(name.trim())?),
                }
            }
        };
        Some(tab)
    }
}

/// A boolean setting of one config file: the key Obsidian writes, what the
/// key means when it is absent, and how to read and set it.
///
/// The control's state is read through `get` and written through `set`, so
/// a toggle cannot show one key and write another. `invert` is for the one
/// control Obsidian words the other way round: "Use [[Wikilinks]]" is
/// `useMarkdownLinks` negated.
macro_rules! flags {
    ($ty:ident, $config:ty, $($name:ident, $key:literal, $field:ident, $default:literal, $invert:literal;)+) => {
        #[derive(Clone, Copy, Debug)]
        struct $ty {
            key: &'static str,
            default: bool,
            invert: bool,
            get: fn(&$config) -> Option<bool>,
            set: fn(&mut $config, bool),
        }

        /// Two flags are the same setting when they write the same key;
        /// the accessors are function pointers, which do not compare.
        impl PartialEq for $ty {
            fn eq(&self, other: &Self) -> bool {
                self.key == other.key
            }
        }

        impl Eq for $ty {}

        impl $ty {
            /// Every flag of this file, for the test that checks the keys.
            #[allow(dead_code)]
            const ALL: &'static [$ty] = &[$($name),+];

            /// What the control shows, from the config in hand.
            fn is_on(&self, config: &$config) -> bool {
                (self.get)(config).unwrap_or(self.default) != self.invert
            }

            /// `config` with the control flipped.
            fn toggled(&self, config: &$config) -> $config {
                let mut next = config.clone();
                (self.set)(&mut next, !self.is_on(config) != self.invert);
                next
            }
        }

        $(const $name: $ty = $ty {
            key: $key,
            default: $default,
            invert: $invert,
            get: |c| c.$field,
            set: |c, v| c.$field = Some(v),
        };)+
    };
}

flags!(
    AppFlag,
    AppConfig,
    SHOW_INLINE_TITLE, "showInlineTitle", show_inline_title, true, false;
    READABLE_LINE_LENGTH, "readableLineLength", readable_line_length, true, false;
    STRICT_LINE_BREAKS, "strictLineBreaks", strict_line_breaks, false, false;
    FOLD_HEADING, "foldHeading", fold_heading, true, false;
    FOLD_INDENT, "foldIndent", fold_indent, true, false;
    SHOW_LINE_NUMBER, "showLineNumber", show_line_number, false, false;
    SHOW_INDENT_GUIDE, "showIndentGuide", show_indent_guide, true, false;
    RIGHT_TO_LEFT, "rightToLeft", right_to_left, false, false;
    SPELLCHECK, "spellcheck", spellcheck, true, false;
    AUTO_PAIR_BRACKETS, "autoPairBrackets", auto_pair_brackets, true, false;
    AUTO_PAIR_MARKDOWN, "autoPairMarkdown", auto_pair_markdown, true, false;
    SMART_INDENT_LIST, "smartIndentList", smart_indent_list, true, false;
    USE_TAB, "useTab", use_tab, true, false;
    AUTO_CONVERT_HTML, "autoConvertHtml", auto_convert_html, true, false;
    VIM_MODE, "vimMode", vim_mode, false, false;
    FOCUS_NEW_TAB, "focusNewTab", focus_new_tab, true, false;
    ALWAYS_UPDATE_LINKS, "alwaysUpdateLinks", always_update_links, false, false;
    USE_WIKILINKS, "useMarkdownLinks", use_markdown_links, false, true;
    SHOW_UNSUPPORTED_FILES, "showUnsupportedFiles", show_unsupported_files, false, false;
    PROMPT_DELETE, "promptDelete", prompt_delete, true, false;
    SETTINGS_POPOUT_WINDOW, "settingsPopoutWindow", settings_popout_window, true, false;
);

flags!(
    AppearanceFlag,
    AppearanceConfig,
    SHOW_VIEW_HEADER, "showViewHeader", show_view_header, true, false;
    SHOW_RIBBON, "showRibbon", show_ribbon, true, false;
    NATIVE_MENUS, "nativeMenus", native_menus, false, false;
    QUICK_FONT_SIZE, "baseFontSizeAction", base_font_size_action, false, false;
);

flags!(
    SwitcherFlag,
    SwitcherConfig,
    SHOW_EXISTING_ONLY, "showExistingOnly", show_existing_only, false, false;
    // Off when the file lacks the key, as Obsidian reads it; a vault with
    // no file starts from `SwitcherConfig::defaults`, where it is on.
    SHOW_ATTACHMENTS, "showAttachments", show_attachments, false, false;
    SHOW_ALL_FILE_TYPES, "showAllFileTypes", show_all_file_types, false, false;
);

flags!(
    BacklinkFlag,
    BacklinkConfig,
    BACKLINK_IN_DOCUMENT, "backlinkInDocument", backlink_in_document, false, false;
);

flags!(
    CanvasFlag,
    CanvasConfig,
    SNAP_TO_GRID, "snapToGrid", snap_to_grid, true, false;
    SNAP_TO_OBJECTS, "snapToObjects", snap_to_objects, true, false;
);

// The Page preview tab's ten toggles. Obsidian names each key after the
// surface the preview pops up over, not after the row's label, and Reading
// view is the one that is off when its key is absent.
flags!(
    PagePreviewFlag,
    PagePreviewConfig,
    PREVIEW_SEARCH, "search", search, true, false;
    PREVIEW_READING, "preview", preview, false, false;
    PREVIEW_EDITING, "editor", editor, true, false;
    PREVIEW_TAB_HEADER, "tab-header", tab_header, true, false;
    PREVIEW_FILES, "file-explorer", file_explorer, true, false;
    PREVIEW_PROPERTIES, "properties", properties, true, false;
    PREVIEW_BOOKMARKS, "bookmarks", bookmarks, true, false;
    PREVIEW_OUTLINE, "outline", outline, true, false;
    PREVIEW_BASES, "bases", bases, true, false;
    PREVIEW_GRAPH, "graph", graph, true, false;
);

flags!(
    NoteComposerFlag,
    NoteComposerConfig,
    ASK_BEFORE_MERGING, "askBeforeMerging", ask_before_merging, true, false;
);

flags!(
    WebviewerFlag,
    WebviewerConfig,
    OPEN_EXTERNAL_URLS, "openExternalURLs", open_external_urls, true, false;
    ENABLE_ADBLOCKING, "enableAdblocking", enable_adblocking, true, false;
);

/// What a toggle writes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Flag {
    App(AppFlag),
    Appearance(AppearanceFlag),
    Switcher(SwitcherFlag),
    Backlink(BacklinkFlag),
    Canvas(CanvasFlag),
    PagePreview(PagePreviewFlag),
    NoteComposer(NoteComposerFlag),
    Webviewer(WebviewerFlag),
    /// A core plugin in `core-plugins.json`, with what a vault without the
    /// file does.
    CorePlugin(&'static str, bool),
    /// A community plugin id in `community-plugins.json`; enabled means
    /// listed.
    CommunityPlugin(String),
    /// A Scoria plugin id in `scoria-community-plugins.json`; enabled means
    /// listed. Only a manifest the host can read gets this toggle, so
    /// nothing builds one when the host is compiled out.
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    NativePlugin(String),
    /// A CSS snippet by its name (`wider.css` is `wider`); enabled means
    /// listed in `appearance.json`'s `enabledCssSnippets`.
    CssSnippet(String),
}

/// A dropdown's options: what each row reads and what it writes.
///
/// The labels are Obsidian's, as the Settings tab shows them; the values
/// are what it puts in the file, which the phase 3 probe confirmed for
/// every one of these keys. See
/// [[Specification#Observed settings write behavior, Obsidian 1.14.4]].
type Options = &'static [(&'static str, &'static str)];

/// A setting that is not a toggle: the key it writes and the one pair of
/// accessors its control reads through and writes through, so what a row
/// shows and what it writes cannot drift apart.
#[derive(Clone, Copy)]
struct Typed {
    key: &'static str,
    options: Options,
    /// The value in the file now, as one of `options`' written values.
    read: fn(&VaultState) -> String,
    /// The file with this setting set to `value`.
    write: fn(&VaultState, &str) -> SettingChange,
    /// Which option a stored value that is none of `options`' own values
    /// stands for, for the one key that stores a shape rather than an enum:
    /// `attachmentFolderPath` writes `./Attachments` for its subfolder
    /// option, but `./Pictures` is that same option with another name typed
    /// into the row it reveals.
    shape: Option<fn(&str) -> usize>,
    /// Renders an option's label from its written value, for the one
    /// dropdown whose labels are today's date in each format; `None` falls
    /// back to the option's static label.
    label_of: Option<fn(&'static str) -> Option<String>>,
    /// The option that is a pick rather than a value: picking it writes
    /// nothing, and the view remembers it (`SettingsView::local_pick`) so
    /// the rows it reveals stay until another option is picked.
    local: Option<&'static str>,
}

impl Typed {
    /// The option the file's value names, or the first, which is Obsidian's
    /// default for every one of these keys.
    fn selected(&self, state: &VaultState) -> usize {
        let value = (self.read)(state);
        self.options
            .iter()
            .position(|(_, v)| *v == value)
            .or_else(|| self.shape.map(|shape| shape(&value)))
            .unwrap_or(0)
    }

    /// The selected option's static label, which the tests read back.
    #[cfg(test)]
    fn label(&self, state: &VaultState) -> &'static str {
        self.options[self.selected(state)].0
    }

    /// Option `ix`'s label as the control shows it: rendered through
    /// `label_of` when there is one, else the static label.
    fn option_label(&self, ix: usize) -> String {
        let (label, value) = self.options[ix];
        self.label_of
            .and_then(|render| render(value))
            .unwrap_or_else(|| label.to_string())
    }

    /// What the selected option writes, which is how a dependent row is
    /// keyed off the option rather than off the stored string's shape.
    fn value(&self, state: &VaultState) -> &'static str {
        self.options[self.selected(state)].1
    }
}

impl PartialEq for Typed {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Typed {}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Typed").field("key", &self.key).finish()
    }
}

/// Reads a string key of `app.json`, with the value Obsidian writes when it
/// is absent.
macro_rules! app_choice {
    ($name:ident, $key:literal, $field:ident, $default:literal, $options:expr) => {
        const $name: Typed = Typed {
            key: $key,
            options: $options,
            read: |state| {
                state
                    .app()
                    .$field
                    .clone()
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| $default.to_string())
            },
            write: |state, value| {
                let mut next = state.app().clone();
                next.$field = Some(value.to_string());
                SettingChange::App(next)
            },
            shape: None,
            label_of: None,
            local: None,
        };
    };
}

macro_rules! appearance_choice {
    ($name:ident, $key:literal, $field:ident, $default:literal, $options:expr) => {
        const $name: Typed = Typed {
            key: $key,
            options: $options,
            read: |state| {
                state
                    .appearance()
                    .$field
                    .clone()
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| $default.to_string())
            },
            write: |state, value| {
                let mut next = state.appearance().clone();
                next.$field = Some(value.to_string());
                SettingChange::Appearance(next)
            },
            shape: None,
            label_of: None,
            local: None,
        };
    };
}

app_choice!(
    DEFAULT_VIEW_MODE,
    "defaultViewMode",
    default_view_mode,
    "source",
    &[("Editing view", "source"), ("Reading view", "preview")]
);
app_choice!(
    PROPERTIES_IN_DOCUMENT,
    "propertiesInDocument",
    properties_in_document,
    "visible",
    &[
        ("Visible", "visible"),
        ("Hidden", "hidden"),
        ("Source", "source")
    ]
);
app_choice!(
    NEW_FILE_LOCATION,
    "newFileLocation",
    new_file_location,
    "root",
    &[
        ("Vault folder", "root"),
        ("Same folder as current file", "current"),
        ("In the folder specified below", "folder")
    ]
);
app_choice!(
    NEW_LINK_FORMAT,
    "newLinkFormat",
    new_link_format,
    "shortest",
    &[
        ("Shortest path when possible", "shortest"),
        ("Relative path to file", "relative"),
        ("Absolute path in vault", "absolute")
    ]
);
app_choice!(
    TRASH_OPTION,
    "trashOption",
    trash_option,
    "system",
    &[
        ("Move to system trash", "system"),
        ("Move to Obsidian trash (.trash folder)", "local"),
        ("Permanently delete", "none")
    ]
);
appearance_choice!(
    BASE_COLOR_SCHEME,
    "theme",
    theme,
    "system",
    &[
        ("Adapt to system", "system"),
        ("Light", "moonstone"),
        ("Dark", "obsidian")
    ]
);

/// The four attachment locations, each storing a different *shape* of
/// `attachmentFolderPath` rather than an enum: the `<select>`'s own values
/// (`root`, `current`, `subfolder`, `folder`) never reach the file. Picking
/// an option writes at once, so with an empty `app.json` the first pick
/// leaves exactly `{"attachmentFolderPath": "/"}` — which is why `read`
/// hands back the stored string as it stands, `""` and all, rather than
/// filling in the default: an absent key is not the `/` the first option
/// writes. Observed on Obsidian 1.14.5; see
/// [[Specification#The attachment-location dropdown]].
/// Settings → Interface → "Window frame style". The labels and the stored
/// strings are 1.14.5's (`tools/obsidian-probe/results/2026-10-20-frame-
/// setting-key.json`): `hidden` is the default on Linux and Windows. The
/// value is not a vault's: it is read from and written to `scoria.json`
/// through `crate::stored_frame_style` and `SettingChange::Frame`.
const FRAME_STYLE: Typed = Typed {
    key: "frame",
    options: &[
        ("Hidden (default)", "hidden"),
        ("Obsidian frame", "custom"),
        ("Native frame", "native"),
    ],
    read: |_| crate::stored_frame_style(),
    write: |_, value| SettingChange::Frame(value.to_string()),
    shape: None,
    label_of: None,
    local: None,
};

const ATTACHMENT_LOCATION: Typed = Typed {
    key: "attachmentFolderPath",
    options: &[
        ("Vault folder", "/"),
        ("Same folder as current file", "./"),
        ("In subfolder under current folder", "./Attachments"),
        ("In the folder specified below", "Attachments"),
    ],
    read: |state| {
        state
            .app()
            .attachment_folder_path
            .clone()
            .unwrap_or_default()
    },
    write: |state, value| {
        let mut next = state.app().clone();
        next.attachment_folder_path = Some(value.to_string());
        SettingChange::App(next)
    },
    // A name typed into either dependent row leaves the shape the option
    // chose, so the shape is what the row is read back from.
    shape: Some(|value| match value {
        "" | "/" => 0,
        "./" => 1,
        v if v.starts_with("./") => 2,
        _ => 3,
    }),
    label_of: None,
    local: None,
};

/// `livePreview` is a two-option dropdown over a boolean key, so it reads
/// and writes `true` and `false` as the strings its options name.
const LIVE_PREVIEW: Typed = Typed {
    key: "livePreview",
    options: &[("Live Preview", "true"), ("Source mode", "false")],
    read: |state| state.app().live_preview.unwrap_or(true).to_string(),
    write: |state, value| {
        let mut next = state.app().clone();
        next.live_preview = Some(value == "true");
        SettingChange::App(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// Every dropdown that writes.
const TYPED_ALL: &[Typed] = &[
    DEFAULT_VIEW_MODE,
    PROPERTIES_IN_DOCUMENT,
    NEW_FILE_LOCATION,
    NEW_LINK_FORMAT,
    TRASH_OPTION,
    BASE_COLOR_SCHEME,
    LIVE_PREVIEW,
    ATTACHMENT_LOCATION,
    DAILY_FORMAT,
    CANVAS_NEW_FILE_LOCATION,
    CANVAS_WHEEL_BEHAVIOR,
    CANVAS_MOD_DRAG_BEHAVIOR,
    CANVAS_CARD_LABELS,
    COMPOSER_REPLACEMENT_TEXT,
    WEB_SEARCH_ENGINE,
];

/// A slider: the key, the range Obsidian's own control offers, and the
/// accessor pair the value is read through and written through.
///
/// Obsidian neither clamps nor rewrites a file holding a value outside the
/// range, so a file that already does keeps it; the range only bounds what
/// this control can set.
#[derive(Clone, Copy, Debug)]
struct Number {
    key: &'static str,
    min: i64,
    max: i64,
    /// The control's cells are this many units apart (the last one is
    /// `max`), so a long range stays a short track.
    step: i64,
    /// The stored value is the unit divided by this: 1 for whole numbers,
    /// 100 for the Canvas zoom threshold's hundredths.
    divisor: i64,
    /// The value a "Restore default" button before the range puts back,
    /// for the ranges Obsidian draws one on: a `lucide-rotate-ccw`
    /// `extra-setting-button`, `aria-disabled` while the value is it.
    restore: Option<i64>,
    read: fn(&VaultState) -> i64,
    write: fn(&VaultState, i64) -> SettingChange,
}

impl Number {
    /// The value as the row shows it and the file holds it: `-0.7`, `16`.
    fn shown(&self, value: i64) -> String {
        if self.divisor == 1 {
            value.to_string()
        } else {
            scoria_formats::config::js_number(value as f64 / self.divisor as f64)
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
    }

    /// The values the track offers, one per cell.
    fn cells(&self) -> Vec<i64> {
        let mut cells: Vec<i64> = (self.min..=self.max)
            .step_by(self.step.max(1) as usize)
            .collect();
        if cells.last() != Some(&self.max) {
            cells.push(self.max);
        }
        cells
    }
}

/// A free text field, written verbatim.
#[derive(Clone, Copy, Debug)]
struct TextField {
    key: &'static str,
    /// What Obsidian shows in the empty field, which is also what it writes
    /// for some of them when the field is cleared.
    placeholder: &'static str,
    /// What the typed name is stored behind: empty for a field that is the
    /// whole value, `./` for the Subfolder name row, which is one half of
    /// `attachmentFolderPath`.
    prefix: &'static str,
    read: fn(&VaultState) -> String,
    write: fn(&VaultState, &str) -> SettingChange,
}

impl TextField {
    fn same(&self, other: &TextField) -> bool {
        self.key == other.key && self.prefix == other.prefix
    }
}

/// `accentColor` in `appearance.json`. Obsidian's control is a native
/// colour dialog that writes a lowercase `#rrggbb`, and its "Restore
/// default" writes the empty string rather than dropping the key (probed
/// 2026-11-02). GPUI raises no colour dialog, so the swatch opens
/// Scoria's own picker ([`crate::colour_picker`]), which carries this field for a hex
/// typed in; what lands in the file is the same.
const ACCENT_COLOR: TextField = TextField {
    key: "accentColor",
    placeholder: "#rrggbb",
    prefix: "",
    read: |state| state.appearance().accent_color.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.appearance().clone();
        next.accent_color = Some(normalize_hex(value));
        SettingChange::Appearance(next)
    },
};

/// The presets under the square: the theme's own accent first, written as
/// the empty "no accent set", then the marks' inks (`docs/scoria/Scoria.md`,
/// "Brand colors") and, last, Obsidian's purple for anyone who misses it.
const PICKER_PRESETS: &[(&str, &str)] = &[
    ("Scoria's own", ""),
    ("Body orange", "#ff5721"),
    ("Shadow orange", "#ee3300"),
    ("Rust", "#d55227"),
    ("Sienna", "#a6462c"),
    ("Brick", "#92391f"),
    ("Red", "#ca2b27"),
    ("Deep red", "#a82223"),
    ("Brown", "#86361e"),
    ("Obsidian's purple", "#8a5cf6"),
];

/// The text size; Obsidian's slider offers 10 to 30. It reads what the
/// two font-size commands read — the size kept for the vault, else
/// `baseFontSize` in `appearance.json` — and, as on 1.15.0, writes only the
/// kept size, never `appearance.json`.
const FONT_SIZE: Number = Number {
    key: "baseFontSize",
    min: 10,
    max: 30,
    step: 1,
    divisor: 1,
    restore: None,
    read: |state| {
        crate::theme::fonts::vault_font_size(&state.root, state.appearance().base_font_size, false)
            as i64
    },
    write: |_, value| SettingChange::FontSize(value as u32),
};

/// Interface → "Zoom level": the vault window's zoom, the one Zoom in, Zoom
/// out and Reset zoom move. Obsidian 1.15.1's range runs from -2.5 to 3 in
/// steps of 0.5, the commands' own limits and step, and a pick changes the
/// window's zoom level at once and writes no file during the session
/// (`2026-12-12-interface-tab.json`, `s02`); the level is kept where the
/// commands keep it, `zoom` in Scoria's `window/<vault id>.json`. Kept here
/// in tenths. The row shows the factor as a percentage, not the level.
/// Restore default goes back to 0 (100%) and is disabled there
/// (`s02.restoreDefault`).
const ZOOM_LEVEL: Number = Number {
    key: "zoom",
    min: -25,
    max: 30,
    step: 5,
    divisor: 10,
    restore: Some(0),
    read: |state| (crate::zoom::load_level(&state.root) * 10.).round() as i64,
    write: |_, value| SettingChange::Zoom(value as f32 / 10.),
};

/// What the Zoom level row reads beside its range: the factor 1.2^level
/// as a whole percentage, `100%` at 0, `110%` at 0.5, `63%` at -2.5 and
/// `173%` at 3 (`s02` `tries[].shown`).
fn zoom_percent(level: f32) -> String {
    format!("{}%", (crate::zoom::factor(level) * 100.).round() as i64)
}

/// `tabSize` in `app.json`; Obsidian's slider offers 2 to 8, default 4.
const TAB_SIZE: Number = Number {
    key: "tabSize",
    min: 2,
    max: 8,
    step: 1,
    divisor: 1,
    restore: None,
    read: |state| state.app().tab_size.unwrap_or(4) as i64,
    write: |state, value| {
        let mut next = state.app().clone();
        next.tab_size = Some(value as u8);
        SettingChange::App(next)
    },
};

/// The Canvas tab's "Zoom threshold for hiding card content":
/// `zoomBreakpoint` in `canvas.json`, a slider from -0.7 to 2.39 in steps
/// of 0.01 at 0 (observed 2026-11-16: setting it to 0.5 wrote `0.5`, and
/// 2.4 read back as 2.39). Kept here in hundredths; the track offers every
/// tenth.
const CANVAS_ZOOM_BREAKPOINT: Number = Number {
    key: "zoomBreakpoint",
    min: -70,
    max: 239,
    step: 10,
    divisor: 100,
    restore: None,
    read: |state| {
        state
            .canvas_options()
            .zoom_breakpoint
            .as_ref()
            .and_then(|n| n.as_f64())
            .map(|v| (v * 100.0).round() as i64)
            .unwrap_or(0)
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.zoom_breakpoint = scoria_formats::config::js_number(value as f64 / 100.0);
        SettingChange::Canvas(next)
    },
};

/// The Canvas tab's "Folder to create new canvas files in", shown for the
/// `folder` location: `newFileFolderPath` in `canvas.json`, the path as
/// typed.
const CANVAS_NEW_FILE_FOLDER: TextField = TextField {
    key: "newFileFolderPath",
    placeholder: "Example: folder 1/folder 2",
    prefix: "",
    read: |state| {
        state
            .canvas_options()
            .new_file_folder_path
            .clone()
            .unwrap_or_default()
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.new_file_folder_path = Some(value.to_string());
        SettingChange::Canvas(next)
    },
};

const NEW_FILE_FOLDER: TextField = TextField {
    key: "newFileFolderPath",
    placeholder: "Example: folder 1/folder 2",
    prefix: "",
    read: |state| state.app().new_file_folder_path.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.app().clone();
        next.new_file_folder_path = Some(value.to_string());
        SettingChange::App(next)
    },
};

/// Obsidian writes the placeholder rather than an empty string when this
/// one is cleared, which the probe caught: emptying the field wrote
/// `Attachments`.
const ATTACHMENT_FOLDER: TextField = TextField {
    key: "attachmentFolderPath",
    placeholder: "Attachments",
    prefix: "",
    read: |state| {
        state
            .app()
            .attachment_folder_path
            .clone()
            .unwrap_or_default()
    },
    write: |state, value| {
        let mut next = state.app().clone();
        let value = if value.is_empty() {
            ATTACHMENT_FOLDER.placeholder
        } else {
            value
        };
        next.attachment_folder_path = Some(value.to_string());
        SettingChange::App(next)
    },
};

/// The other half of `attachmentFolderPath`: the name under the note's own
/// folder, which the subfolder option reveals a row for. Typing
/// `Attachments` into it stored `./Attachments`, so the row holds what
/// follows the `./` and writes the prefix back. Clearing this one is
/// unprobed; it writes the placeholder, as its sibling row does.
const SUBFOLDER_NAME: TextField = TextField {
    key: "attachmentFolderPath",
    placeholder: "Attachments",
    prefix: "./",
    read: |state| {
        state
            .app()
            .attachment_folder_path
            .as_deref()
            .and_then(|v| v.strip_prefix(SUBFOLDER_NAME.prefix))
            .unwrap_or_default()
            .to_string()
    },
    write: |state, value| {
        let mut next = state.app().clone();
        let value = if value.is_empty() {
            SUBFOLDER_NAME.placeholder
        } else {
            value
        };
        next.attachment_folder_path = Some(format!("{}{value}", SUBFOLDER_NAME.prefix));
        SettingChange::App(next)
    },
};

/// Every slider and text field that writes a vault's file, for the tests
/// that walk them (the Font size slider writes none).
#[cfg(test)]
const NUMBERS: &[Number] = &[TAB_SIZE, CANVAS_ZOOM_BREAKPOINT];
#[cfg(test)]
const TEXTS: &[TextField] = &[
    NEW_FILE_FOLDER,
    CANVAS_NEW_FILE_FOLDER,
    ATTACHMENT_FOLDER,
    SUBFOLDER_NAME,
    DAILY_CUSTOM_FORMAT,
    DAILY_FOLDER,
    DAILY_TEMPLATE,
    TEMPLATES_FOLDER,
    TEMPLATES_DATE,
    TEMPLATES_TIME,
    WEB_CUSTOM_SEARCH_ENGINE,
    ZK_FOLDER,
    ZK_TEMPLATE,
    ZK_FORMAT,
];

// ----- the Daily notes and Templates tabs ------------------------------------
//
// Observed on 1.14.5 on 2026-10-30 (`tools/obsidian-probe/plugin-options.mjs`,
// run in `results/2026-10-30-plugin-options.json`): each field writes its own
// key into the plugin's file as a verbatim string, an emptied field writes
// `""` rather than dropping the key, and the file is `{\n  "key": "value"\n}`
// with no trailing newline — the shape `write_config` already produces for
// `switcher.json`. There is no toggle on either tab: the Daily notes tab is a
// dropdown and three fields, the Templates tab three fields.

/// The format a daily note is named by, as the Date format dropdown and the
/// Custom format field both read it: the file's value, or Obsidian's default
/// when the key is absent. An empty string is kept as one — the probe's
/// cleared field read back empty over its `YYYY-MM-DD` placeholder.
fn daily_format(state: &VaultState) -> String {
    state
        .daily_notes()
        .format
        .clone()
        .unwrap_or_else(|| DAILY_NOTE_DEFAULT_FORMAT.to_string())
}

fn write_daily_format(state: &VaultState, value: &str) -> SettingChange {
    let mut next = state.daily_notes().clone();
    next.format = Some(value.to_string());
    SettingChange::DailyNotes(next)
}

/// The Daily notes tab's "Date format" dropdown. Its four presets are labelled
/// with today's date in that format (`2026-10-30`, `2026.10.30`, ...), which
/// [`Typed::label_of`] renders; picking one writes the pattern itself as
/// `format`. The fifth, "Custom", writes nothing and reveals the Custom format
/// field — it is a pick the view remembers, not a value the file can hold —
/// and a stored format that is none of the four presets selects it.
const DAILY_FORMAT: Typed = Typed {
    key: "format",
    // The static labels are the patterns; `label_of` shows today in each.
    options: &[
        ("YYYY-MM-DD", "YYYY-MM-DD"),
        ("YYYY.MM.DD", "YYYY.MM.DD"),
        ("YYYY/MM/DD", "YYYY/MM/DD"),
        ("YYYY/MM/YYYY-MM-DD", "YYYY/MM/YYYY-MM-DD"),
        ("Custom", DAILY_FORMAT_CUSTOM),
    ],
    read: daily_format,
    write: write_daily_format,
    shape: Some(|_| 4),
    label_of: Some(|value| {
        (value != DAILY_FORMAT_CUSTOM).then(|| templates::format(value, &crate::workspace::now()))
    }),
    local: Some(DAILY_FORMAT_CUSTOM),
};

/// The dropdown's fifth option: Obsidian's `<select>` carries it as `custom`.
const DAILY_FORMAT_CUSTOM: &str = "custom";

/// "Custom format": the same key as the dropdown, typed rather than picked.
const DAILY_CUSTOM_FORMAT: TextField = TextField {
    key: "format",
    placeholder: "YYYY-MM-DD",
    prefix: "",
    read: daily_format,
    write: write_daily_format,
};

/// "New file location" on the Daily notes tab.
const DAILY_FOLDER: TextField = TextField {
    key: "folder",
    placeholder: "Example: folder 1/folder 2",
    prefix: "",
    read: |state| state.daily_notes().folder.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.daily_notes().clone();
        next.folder = Some(value.to_string());
        SettingChange::DailyNotes(next)
    },
};

/// "Template file location" on the Daily notes tab: a file suggester over
/// the notes, "No file selected" while empty, storing the pick's path with
/// `.md` (2026-11-15, `settings-gaps.mjs` s05).
const DAILY_TEMPLATE: TextField = TextField {
    key: "template",
    placeholder: "No file selected",
    prefix: "",
    read: |state| state.daily_notes().template.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.daily_notes().clone();
        next.template = Some(value.to_string());
        SettingChange::DailyNotes(next)
    },
};

/// "Template folder location" on the Templates tab.
const TEMPLATES_FOLDER: TextField = TextField {
    key: "folder",
    placeholder: "Example: folder 1/folder 2",
    prefix: "",
    read: |state| state.templates().folder.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.templates().clone();
        next.folder = Some(value.to_string());
        SettingChange::Templates(next)
    },
};

/// "Date format" on the Templates tab: what `{{date}}` expands to.
const TEMPLATES_DATE: TextField = TextField {
    key: "dateFormat",
    placeholder: templates::DEFAULT_DATE_FORMAT,
    prefix: "",
    read: |state| state.templates().date_format.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.templates().clone();
        next.date_format = Some(value.to_string());
        SettingChange::Templates(next)
    },
};

/// "Time format" on the Templates tab: what `{{time}}` expands to.
const TEMPLATES_TIME: TextField = TextField {
    key: "timeFormat",
    placeholder: templates::DEFAULT_TIME_FORMAT,
    prefix: "",
    read: |state| state.templates().time_format.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.templates().clone();
        next.time_format = Some(value.to_string());
        SettingChange::Templates(next)
    },
};

// ----- the Unique note creator tab -------------------------------------------
//
// Observed on 1.15.0 on 2026-11-09 (`tools/obsidian-probe/results/
// 2026-11-09-note-composer-unique.json`, run `settings:s01-tab-zk`): each row
// writes its own key into `zk-prefixer.json` as a verbatim string, keys in the
// order first written, and a cleared field writes `""` rather than dropping
// the key -- the Daily notes tab's shape again.

/// "New file location" on the Unique note creator tab.
const ZK_FOLDER: TextField = TextField {
    key: "folder",
    placeholder: "Example: folder 1/folder 2",
    prefix: "",
    read: |state| state.zk_prefixer().folder.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.zk_prefixer().clone();
        next.folder = Some(value.to_string());
        SettingChange::ZkPrefixer(next)
    },
};

/// "Template file location". Obsidian's control is a file picker that
/// stores the picked file's path, a note's with its `.md`
/// (`Templates/Unique.md`), and shows `Example: folder1/note` while empty.
const ZK_TEMPLATE: TextField = TextField {
    key: "template",
    placeholder: "Example: folder1/note",
    prefix: "",
    read: |state| state.zk_prefixer().template.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.zk_prefixer().clone();
        next.template = Some(value.to_string());
        SettingChange::ZkPrefixer(next)
    },
};

/// "Unique prefix format": the moment format a unique note is named by.
const ZK_FORMAT: TextField = TextField {
    key: "format",
    placeholder: ZK_PREFIXER_DEFAULT_FORMAT,
    prefix: "",
    read: |state| state.zk_prefixer().format.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.zk_prefixer().clone();
        next.format = Some(value.to_string());
        SettingChange::ZkPrefixer(next)
    },
};

// ----- the File recovery tab -------------------------------------------------
//
// Observed on 1.15.0 on 2026-11-09 (`tools/obsidian-probe/results/
// 2026-11-09-file-recovery.json`, step `s05-settings-typed`, real keys in the
// Settings window): a field commits when it loses focus, and the first write
// puts the plugin's whole options in the file, `intervalMinutes` then
// `keepDays`, the untouched one at its default. "Snapshot interval" took 10,
// 0 and 2.5 and refused -1; "History length" took 30 and 7 and refused 0 and
// 0.5 — read here as "at least 1". A field emptied is left alone (inferred:
// Obsidian wrote nothing for an emptied interval already at 0, and wrote 0
// for an emptied history length, which this does not copy).

/// "Snapshot interval": minutes, any number from 0.
const RECOVERY_INTERVAL: TextField = TextField {
    key: "intervalMinutes",
    placeholder: "",
    prefix: "",
    read: |state| {
        number_text(
            state.file_recovery().interval_minutes.as_ref(),
            FILE_RECOVERY_DEFAULT_INTERVAL,
        )
    },
    write: |state, value| recovery_change(state, value, 0.0, |c, n| c.interval_minutes = Some(n)),
};

/// "History length": days, any number from 1.
const RECOVERY_KEEP_DAYS: TextField = TextField {
    key: "keepDays",
    placeholder: "",
    prefix: "",
    read: |state| {
        number_text(
            state.file_recovery().keep_days.as_ref(),
            FILE_RECOVERY_DEFAULT_KEEP_DAYS,
        )
    },
    write: |state, value| recovery_change(state, value, 1.0, |c, n| c.keep_days = Some(n)),
};

/// A stored number as its field shows it, or the default when absent.
fn number_text(value: Option<&serde_json::Number>, default: i64) -> String {
    value
        .map(|n| n.to_string())
        .unwrap_or_else(|| default.to_string())
}

/// The File recovery options after `typed` lands in one field: both keys
/// filled in (the untouched one at its default), as Obsidian's first write
/// had them, or the options unchanged when the value is refused — which
/// [`VaultState::apply_setting`] then writes nothing for.
fn recovery_change(
    state: &VaultState,
    typed: &str,
    min: f64,
    set: fn(&mut FileRecoveryConfig, serde_json::Number),
) -> SettingChange {
    let current = state.file_recovery().clone();
    let parsed = typed
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= min)
        .and_then(js_number);
    let Some(number) = parsed else {
        return SettingChange::FileRecovery(current);
    };
    let mut next = current;
    next.interval_minutes = next
        .interval_minutes
        .or_else(|| js_number(FILE_RECOVERY_DEFAULT_INTERVAL as f64));
    next.keep_days = next
        .keep_days
        .or_else(|| js_number(FILE_RECOVERY_DEFAULT_KEEP_DAYS as f64));
    set(&mut next, number);
    SettingChange::FileRecovery(next)
}

/// The sample a format row shows under itself — "Your current syntax looks
/// like this: 2026-10-30" — rendered from today for the pattern in the file,
/// or for the placeholder when the field is empty, as Obsidian does.
fn format_sample(pattern: &str, placeholder: &str) -> String {
    let pattern = if pattern.is_empty() {
        placeholder
    } else {
        pattern
    };
    templates::format(pattern, &crate::workspace::now())
}

// ----- the other core-plugin options tabs ------------------------------------
//
// Backlinks, Canvas, Page preview, Note composer, Unique note creator, File
// recovery and Web viewer, observed on 1.14.5 on 2026-10-30
// (`tools/obsidian-probe/results/2026-10-30-editor-menus.json`, step
// `s04-plugin-tabs`): every row read, every toggle clicked twice, every
// dropdown walked through its options and back, and `.obsidian` diffed after
// each click. Every name, description, option label and stored string below
// is that run's, character for character. See
// [[Specification#Observed core-plugin options tabs, Obsidian 1.14.5
// (installer build 1.13.7)]].
//
// Some rows wrote nothing the probe could see, because the control is a file
// suggester, a textarea, a `type=number` field or a button and none of them
// was driven: the Canvas tab's folder name and zoom threshold, every row of
// the File recovery tab (the Unique note creator's were typed into on
// 2026-11-09, and write), and the Web viewer tab's
// homepage, saved-page folder, ad-blocking rules and update frequency. Those
// rows are drawn and tagged, and they write nothing at all — a key guessed
// from the row's name would be a key Obsidian never wrote.

/// The Canvas tab's "Default location for new canvas files". The same three
/// labels and strings as the Files and links tab's own `newFileLocation`
/// dropdown, in `canvas.json` rather than `app.json`.
const CANVAS_NEW_FILE_LOCATION: Typed = Typed {
    key: "newFileLocation",
    options: &[
        ("Vault folder", "root"),
        ("Same folder as current file", "current"),
        ("In the folder specified below", "folder"),
    ],
    read: |state| {
        state
            .canvas_options()
            .new_file_location
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "root".to_string())
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.new_file_location = Some(value.to_string());
        SettingChange::Canvas(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// "Default mouse wheel behavior".
const CANVAS_WHEEL_BEHAVIOR: Typed = Typed {
    key: "defaultWheelBehavior",
    options: &[("Pan", "pan"), ("Zoom", "zoom")],
    read: |state| {
        state
            .canvas_options()
            .default_wheel_behavior
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "pan".to_string())
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.default_wheel_behavior = Some(value.to_string());
        SettingChange::Canvas(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// "Default Ctrl + Drag behavior". The row is named with Ctrl on Linux and
/// Windows; the key and its six strings are the same everywhere.
const CANVAS_MOD_DRAG_BEHAVIOR: Typed = Typed {
    key: "defaultModDragBehavior",
    options: &[
        ("Show menu", "menu"),
        ("Add card", "card"),
        ("Add note from vault", "note"),
        ("Add media from vault", "media"),
        ("Add web page", "webpage"),
        ("Create group", "group"),
    ],
    read: |state| {
        state
            .canvas_options()
            .default_mod_drag_behavior
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "menu".to_string())
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.default_mod_drag_behavior = Some(value.to_string());
        SettingChange::Canvas(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// "Show card names".
const CANVAS_CARD_LABELS: Typed = Typed {
    key: "cardLabelVisibility",
    options: &[
        ("Always", "always"),
        ("On hover", "hover"),
        ("Never", "never"),
    ],
    read: |state| {
        state
            .canvas_options()
            .card_label_visibility
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "always".to_string())
    },
    write: |state, value| {
        let mut next = state.canvas_options().clone();
        next.card_label_visibility = Some(value.to_string());
        SettingChange::Canvas(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// The Note composer tab's "Text after extraction".
const COMPOSER_REPLACEMENT_TEXT: Typed = Typed {
    key: "replacementText",
    options: &[
        ("Link to new file", "link"),
        ("Embed new file", "embed"),
        ("None", "none"),
    ],
    read: |state| {
        state
            .note_composer()
            .replacement_text
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "link".to_string())
    },
    write: |state, value| {
        // The plugin saves its whole options object, so the first pick on
        // a vault with no file writes `askBeforeMerging: true` before the
        // key it set (2026-11-09).
        let mut next = state.note_composer().clone().with_defaults();
        next.replacement_text = Some(value.to_string());
        SettingChange::NoteComposer(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// The Note composer tab's "Template file location": the template's path
/// with `.md`, `""` once cleared (2026-11-09).
const COMPOSER_TEMPLATE: TextField = TextField {
    key: "template",
    placeholder: "Example: folder/note",
    prefix: "",
    read: |state| state.note_composer().template.clone().unwrap_or_default(),
    write: |state, value| {
        let mut next = state.note_composer().clone().with_defaults();
        next.template = Some(value.to_string());
        SettingChange::NoteComposer(next)
    },
};

/// The Web viewer tab's "Search engine". Picking `custom` also wrote
/// `customSearchEngine` in Obsidian, with whatever the field below held —
/// the DuckDuckGo URL, in the probe's fresh vault. Here the pick writes its
/// own key alone and the field below writes the other, which is the rule
/// every other control in this window follows: one row, one key.
const WEB_SEARCH_ENGINE: Typed = Typed {
    key: "searchEngine",
    options: &[
        ("DuckDuckGo", "duckduckgo"),
        ("Brave", "brave"),
        ("Bing", "bing"),
        ("Google", "google"),
        ("Custom", "custom"),
    ],
    read: |state| {
        state
            .webviewer()
            .search_engine
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "duckduckgo".to_string())
    },
    write: |state, value| {
        let mut next = state.webviewer().clone();
        next.search_engine = Some(value.to_string());
        SettingChange::Webviewer(next)
    },
    shape: None,
    label_of: None,
    local: None,
};

/// The Web viewer tab's "Custom search engine": the one row of these tabs
/// that is a plain text field with an observed key. Obsidian shows the
/// DuckDuckGo URL as both the value and the placeholder of an untouched
/// field, so an absent key reads as that URL.
const WEB_CUSTOM_SEARCH_ENGINE: TextField = TextField {
    key: "customSearchEngine",
    placeholder: WEBVIEWER_DEFAULT_SEARCH_URL,
    prefix: "",
    read: |state| {
        state
            .webviewer()
            .custom_search_engine
            .clone()
            .unwrap_or_else(|| WEBVIEWER_DEFAULT_SEARCH_URL.to_string())
    },
    write: |state, value| {
        let mut next = state.webviewer().clone();
        next.custom_search_engine = Some(value.to_string());
        SettingChange::Webviewer(next)
    },
};

/// A config file with one setting changed, for the workspace to write.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingChange {
    App(AppConfig),
    Appearance(AppearanceConfig),
    Switcher(SwitcherConfig),
    CorePlugins(CorePlugins),
    CommunityPlugins(Vec<String>),
    NativePlugins(Vec<String>),
    /// `hotkeys.json` whole: the map in the file's order with one entry
    /// added, changed or removed.
    Hotkeys(Hotkeys),
    /// `daily-notes.json`: the Daily notes tab's three rows.
    DailyNotes(DailyNotesConfig),
    /// `templates.json`: the Templates tab's three rows.
    Templates(TemplatesConfig),
    /// `backlink.json`: the Backlinks tab's one toggle.
    Backlink(BacklinkConfig),
    /// `command-palette.json`: the Command palette tab's pinned commands,
    /// after one was added, removed or moved.
    CommandPalette(CommandPaletteConfig),
    /// `canvas.json`: the Canvas tab's four dropdowns and two toggles.
    Canvas(CanvasConfig),
    /// `page-preview.json`: the Page preview tab's ten toggles.
    PagePreview(PagePreviewConfig),
    /// `note-composer.json`: the Note composer tab's dropdown and toggle.
    NoteComposer(NoteComposerConfig),
    /// `zk-prefixer.json`: the Unique note creator tab's three fields.
    ZkPrefixer(ZkPrefixerConfig),
    /// `file-recovery.json`: the File recovery tab's two number fields.
    FileRecovery(FileRecoveryConfig),
    /// `webviewer.json`: the Web viewer tab's two toggles, its search
    /// engine dropdown and the custom engine field.
    Webviewer(WebviewerConfig),
    /// The window frame style, which is not a vault's: it goes to the
    /// `frame` key of `scoria.json` beside the vault list, where Obsidian's
    /// `obsidian.json` keeps its own.
    Frame(String),
    /// The Font size slider, which is not a file's either: Obsidian 1.15.0
    /// writes it to local storage under the vault's id and leaves
    /// `baseFontSize` alone, so it goes beside the window zoom in Scoria's
    /// `window/<vault id>.json` (see `theme::fonts::STORE_KEY`).
    FontSize(u32),
    /// The Zoom level range: the vault window's zoom level, which the
    /// workspace sets through the zoom commands' own setter and keeps in
    /// the vault's window file.
    Zoom(f32),
}

impl SettingChange {
    /// The file this change is written to, for an error message.
    pub fn file(&self) -> &'static str {
        match self {
            SettingChange::App(_) => "app.json",
            SettingChange::Appearance(_) => "appearance.json",
            SettingChange::Switcher(_) => "switcher.json",
            SettingChange::CorePlugins(_) => "core-plugins.json",
            SettingChange::CommunityPlugins(_) => "community-plugins.json",
            SettingChange::NativePlugins(_) => "scoria-community-plugins.json",
            SettingChange::Hotkeys(_) => "hotkeys.json",
            SettingChange::DailyNotes(_) => "daily-notes.json",
            SettingChange::Templates(_) => "templates.json",
            SettingChange::Backlink(_) => "backlink.json",
            SettingChange::CommandPalette(_) => "command-palette.json",
            SettingChange::Canvas(_) => "canvas.json",
            SettingChange::PagePreview(_) => "page-preview.json",
            SettingChange::NoteComposer(_) => "note-composer.json",
            SettingChange::ZkPrefixer(_) => "zk-prefixer.json",
            SettingChange::FileRecovery(_) => "file-recovery.json",
            SettingChange::Webviewer(_) => "webviewer.json",
            SettingChange::Frame(_) => scoria_vault::registry::FILE_NAME,
            SettingChange::FontSize(_) | SettingChange::Zoom(_) => "the vault's window file",
        }
    }
}

/// The flag a toggle command flips: `editor:toggle-readable-line-length`
/// and `editor:toggle-line-numbers` are the Editor tab's "Readable line
/// length" and "Line numbers" rows run from the palette, and
/// `app:toggle-ribbon` is the Interface tab's "Show ribbon" (`showRibbon`
/// in `appearance.json`, appended and then kept over two runs, Obsidian
/// 1.15.0), so each writes through the very flag the row does, and the row
/// and the command cannot disagree about the key or about what its absence
/// means.
fn command_flag(id: &str) -> Option<Flag> {
    match id {
        "editor:toggle-readable-line-length" => Some(Flag::App(READABLE_LINE_LENGTH)),
        "editor:toggle-line-numbers" => Some(Flag::App(SHOW_LINE_NUMBER)),
        "editor:toggle-spellcheck" => Some(Flag::App(SPELLCHECK)),
        "app:toggle-ribbon" => Some(Flag::Appearance(SHOW_RIBBON)),
        _ => None,
    }
}

/// What a toggle command writes: its row's file with the flag flipped, or
/// `None` for an id that is not one of them. The config is read and let go
/// in here, so the caller holds no read guard when it writes the change.
pub fn toggle_command(id: &str, state: &VaultState) -> Option<SettingChange> {
    command_flag(id).map(|flag| flag.toggled(state))
}

/// `app:toggle-default-new-pane-mode` ("Toggle default mode for new
/// tabs"): `defaultViewMode` in `app.json` flipped between `source` and
/// `preview`, an absent key reading as `source` the way the dropdown reads
/// it, and the notice Obsidian 1.15.0 showed for each direction.
pub fn toggle_default_view_mode(app: &AppConfig) -> (SettingChange, &'static str) {
    let mut next = app.clone();
    let reading = app.default_view_mode.as_deref() == Some("preview");
    let (value, notice) = if reading {
        ("source", "Switched default view mode to editing view.")
    } else {
        ("preview", "Switched default view mode to reading view.")
    };
    next.default_view_mode = Some(value.to_string());
    (SettingChange::App(next), notice)
}

/// `theme:toggle-light-dark` over a base theme the file names: `obsidian`
/// (dark) and `moonstone` (light) swapped, the other keys kept. Under
/// `system`, a missing key (which Obsidian reads as `system`) or anything
/// else it writes nothing and answers `None`; the caller flips the
/// session's scheme instead (Obsidian 1.15.0, all four starting points).
pub fn toggle_light_dark(appearance: &AppearanceConfig) -> Option<AppearanceConfig> {
    let swapped = match appearance.theme.as_deref() {
        Some("obsidian") => "moonstone",
        Some("moonstone") => "obsidian",
        _ => return None,
    };
    let mut next = appearance.clone();
    next.theme = Some(swapped.to_string());
    Some(next)
}

impl Flag {
    fn is_on(&self, state: &VaultState) -> bool {
        match self {
            Flag::App(flag) => flag.is_on(&state.app()),
            Flag::Appearance(flag) => flag.is_on(&state.appearance()),
            Flag::Switcher(flag) => flag.is_on(&state.switcher()),
            Flag::Backlink(flag) => flag.is_on(&state.backlink()),
            Flag::Canvas(flag) => flag.is_on(&state.canvas_options()),
            Flag::PagePreview(flag) => flag.is_on(&state.page_preview()),
            Flag::NoteComposer(flag) => flag.is_on(&state.note_composer()),
            Flag::Webviewer(flag) => flag.is_on(&state.webviewer()),
            Flag::CorePlugin(id, default_on) => {
                core_plugin_enabled(state.core_plugins().as_ref(), id, *default_on)
            }
            Flag::CommunityPlugin(id) => state.community_plugins().contains(id),
            Flag::NativePlugin(id) => state.native_plugins().contains(id),
            Flag::CssSnippet(name) => state
                .appearance()
                .enabled_css_snippets
                .iter()
                .flatten()
                .any(|s| s == name),
        }
    }

    /// The config file with this setting flipped.
    fn toggled(&self, state: &VaultState) -> SettingChange {
        match self {
            Flag::App(flag) => SettingChange::App(flag.toggled(&state.app())),
            Flag::Appearance(flag) => SettingChange::Appearance(flag.toggled(&state.appearance())),
            Flag::Switcher(flag) => SettingChange::Switcher(flag.toggled(&state.switcher())),
            Flag::Backlink(flag) => SettingChange::Backlink(flag.toggled(&state.backlink())),
            Flag::Canvas(flag) => SettingChange::Canvas(flag.toggled(&state.canvas_options())),
            Flag::PagePreview(flag) => {
                SettingChange::PagePreview(flag.toggled(&state.page_preview()))
            }
            Flag::NoteComposer(flag) => {
                SettingChange::NoteComposer(flag.toggled(&state.note_composer()))
            }
            Flag::Webviewer(flag) => SettingChange::Webviewer(flag.toggled(&state.webviewer())),
            Flag::CorePlugin(id, _) => SettingChange::CorePlugins(toggled_core_plugin(
                state.core_plugins().as_ref(),
                id,
                self.is_on(state),
            )),
            Flag::NativePlugin(id) => {
                let mut plugins = state.native_plugins().clone();
                if plugins.contains(id) {
                    plugins.retain(|p| p != id);
                } else {
                    plugins.push(id.clone());
                }
                SettingChange::NativePlugins(plugins)
            }
            Flag::CommunityPlugin(id) => {
                let mut plugins = state.community_plugins().clone();
                match plugins.iter().position(|p| p == id) {
                    Some(ix) => {
                        plugins.remove(ix);
                    }
                    None => plugins.push(id.clone()),
                }
                SettingChange::CommunityPlugins(plugins)
            }
            // Obsidian appends the name on enable and takes it out on
            // disable, so the list is in the order the toggles were
            // switched on. The order the snippets are *applied* in is the
            // folder's, not this one (see `theme::sheets_of`).
            Flag::CssSnippet(name) => {
                let mut next = state.appearance().clone();
                let mut enabled = next.enabled_css_snippets.take().unwrap_or_default();
                match enabled.iter().position(|s| s == name) {
                    Some(ix) => {
                        enabled.remove(ix);
                    }
                    None => enabled.push(name.clone()),
                }
                next.enabled_css_snippets = Some(enabled);
                SettingChange::Appearance(next)
            }
        }
    }
}

/// Whether the core plugin `id` is enabled in this vault: the file's word,
/// or the fresh-vault default when the file does not mention it.
pub fn plugin_enabled(state: &VaultState, id: &str) -> bool {
    CORE_PLUGINS
        .iter()
        .find(|p| p.id == id)
        .is_some_and(|p| CorePlugins::is_enabled_or_default(state.core_plugins().as_ref(), p))
}

/// "Open settings in new window": `settingsPopoutWindow` in `app.json`,
/// on while the key is absent (2026-12-12, `s03`). Off, Obsidian opened
/// Settings as the modal in the vault window.
pub fn settings_in_own_window(state: &VaultState) -> bool {
    state.app().settings_popout_window.unwrap_or(true)
}

/// Whether `id` is on, with `default_on` for a vault that has no
/// `core-plugins.json` and for an id the file does not list.
fn core_plugin_enabled(config: Option<&CorePlugins>, id: &str, default_on: bool) -> bool {
    match config {
        Some(CorePlugins::Map(map)) => map.get(id).copied().unwrap_or(default_on),
        Some(CorePlugins::List(list)) => list.iter().any(|p| p == id),
        None => default_on,
    }
}

/// `core-plugins.json` with `id` flipped. A vault without the file gets one
/// holding every plugin at its default, the shape Obsidian writes, rather
/// than a single key that would read as "everything else off".
fn toggled_core_plugin(config: Option<&CorePlugins>, id: &str, was_on: bool) -> CorePlugins {
    match config {
        Some(CorePlugins::Map(map)) => {
            let mut map = map.clone();
            map.insert(id.to_string(), !was_on);
            CorePlugins::Map(map)
        }
        Some(CorePlugins::List(list)) => {
            let mut list = list.clone();
            match list.iter().position(|p| p == id) {
                Some(ix) => {
                    list.remove(ix);
                }
                None => list.push(id.to_string()),
            }
            CorePlugins::List(list)
        }
        None => {
            let mut map = CORE_PLUGINS
                .iter()
                .map(|p| (p.id.to_string(), p.default_on))
                .collect::<indexmap::IndexMap<String, bool>>();
            map.insert(id.to_string(), !was_on);
            CorePlugins::Map(map)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Control {
    None,
    Toggle(bool),
    Dropdown(SharedString),
    Text(SharedString),
    Slider(SharedString),
    Button(SharedString),
    /// The accent row: a swatch of the colour stored, empty for the
    /// default, behind a "Restore default" button. Obsidian's control is
    /// `<input type="color">` beside a `lucide-rotate-ccw` clickable icon;
    /// the swatch opens Scoria's own picker, since there is no native
    /// colour dialog to raise.
    Color(SharedString),
    /// A row that opens a page of its own, drawn as what it reads on the
    /// right and then a chevron: `.setting-item.mod-navigable.tappable`.
    Navigable(SharedString),
    /// "Custom app icon": a "Restore default" icon, shown only while an
    /// icon is chosen, a `Choose` button and a `mod-cta` `Relaunch`, shown
    /// once the icon has changed this session. Holds the chosen file's
    /// name, empty at the default.
    AppIcon(SharedString),
    /// "Spellcheck languages": a pill per chosen language (each with a ×
    /// while there is more than one), a "Restore default" icon once the
    /// list is not Obsidian's `["en-US"]`, and a "+" dropdown of the rest.
    /// Read from the session's spellchecker when drawn.
    Languages,
    /// A "Template file location" row: Obsidian's file suggester
    /// (`combobox-button mod-file`). It shows the path stored, and a click
    /// opens a "Search..." list of the vault's files to pick from. `any`
    /// lists every file rather than the notes alone (the Unique note
    /// creator's); `missing` marks a stored path no file has, drawn behind
    /// `lucide-file-question`.
    File {
        value: SharedString,
        any: bool,
        missing: bool,
    },
}

/// Which "Check for updates" button is currently running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpdateTarget {
    App,
    Themes,
    Plugins,
}

impl UpdateTarget {
    const COUNT: usize = 3;

    const fn index(self) -> usize {
        match self {
            Self::App => 0,
            Self::Themes => 1,
            Self::Plugins => 2,
        }
    }
}

/// Placeholder duration for the "Check for updates" loading indicator until
/// Scoria grows a real update-check backend.
const UPDATE_CHECK_FEEDBACK_DURATION: Duration = Duration::from_millis(200);

/// What a [`Control::Button`] does when it is clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonAction {
    /// "Check for updates" on General, Appearance (themes), or Community plugins.
    CheckUpdates(UpdateTarget),
    /// File recovery's "Snapshots" row, **View**: the snapshots modal, with
    /// no file chosen yet.
    ViewSnapshots,
    /// File recovery's "Clear history" row, **Clear**: asks first, then
    /// deletes every snapshot.
    ClearSnapshots,
    /// **Exit Restricted mode**: asks first, then lets the vault's
    /// community plugins run.
    #[cfg(feature = "plugins")]
    ExitRestrictedMode,
    /// "Restricted mode", **Turn on**: takes them down at once.
    #[cfg(feature = "plugins")]
    RestrictedMode,
}

/// The rows the two buttons are on, Obsidian's names for them.
#[cfg(feature = "plugins")]
const ALLOW_PLUGINS_ROW: &str = "Allow community plugins";
#[cfg(feature = "plugins")]
const RESTRICTED_MODE_ROW: &str = "Restricted mode";

/// What was asked about when the question went up: the vault, by the folder
/// an answer is kept for, and its plugins, bytes and all. An answer is to
/// this and to nothing that has changed since.
#[cfg(feature = "plugins")]
struct Asked {
    root: PathBuf,
    place: String,
    enabled: Rc<scoria_plugin::Enabled>,
}

#[cfg(feature = "plugins")]
impl Asked {
    /// Reads the vault as it is now, its enabled list included.
    fn now(state: &VaultState) -> Asked {
        // One that cannot be read is a list that is as it was.
        let _ = state.reload_config("scoria-community-plugins.json");
        state.refresh_installed();
        Asked {
            root: state.root.clone(),
            place: scoria_vault::restricted::recorded_path(&state.root)
                .unwrap_or_else(|_| state.root.display().to_string()),
            enabled: Rc::new(state.read_enabled()),
        }
    }

    fn same(&self, now: &Asked) -> bool {
        self.root == now.root && self.place == now.place && self.enabled.same(&now.enabled)
    }
}

/// What **Exit Restricted mode** asks, in Scoria's words: Obsidian's button
/// asks nothing, its question being the one a vault first opens with ("Do
/// you trust the author of this vault?"), which Scoria does not raise. It
/// says what starts and what each may do, so that the answer is about
/// something. Every word but the ids is the host's: a plugin is an entry of
/// the list the host would load, whose id is letters, digits, `-` and `_`,
/// and what it may do is on a line of its own, from the manifest it loads
/// by. An entry that is no plugin is counted and never quoted. All plugins
/// are listed; the lines scroll. The keyboard starts on Cancel. `changed`
/// is the question asked again, about something else than it was.
#[cfg(feature = "plugins")]
fn exit_restricted_question(asked: &Asked, changed: bool) -> PromptSpec {
    let plugins: Vec<_> = asked.enabled.plugins().collect();
    let starting = plugins.iter().filter(|(_, read)| read.is_ok()).count();
    let mut detail: Vec<SharedString> = Vec::new();
    if changed {
        detail.push(
            "The plugins in this vault changed while this question was open, so nothing was started. This is what they are now.".into(),
        );
    }
    detail.push(
        "Do you trust the author of this vault? Community plugins are programs other people wrote. If you got this vault from someone else, plugins of unknown origin might pose security risks.".into(),
    );
    detail.push(match starting {
        0 => "No plugin starts now.".into(),
        1 => "1 plugin is enabled in this vault and starts now:".into(),
        n => format!("{n} plugins are enabled in this vault and start now:").into(),
    });
    for (id, read) in &plugins {
        detail.push(format!("Plugin id: {id}").into());
        detail.push(match read {
            Ok(manifest) => {
                let mut grants = manifest.permissions.grants();
                if grants.is_empty() {
                    grants.push("post notices only");
                }
                format!("• may {}", grants.join("; ")).into()
            }
            Err(_) => "• cannot be read and will not start".into(),
        });
    }
    match asked.enabled.others() {
        0 => {}
        1 => detail.push(
            "1 other entry of the list of enabled plugins is no plugin in this vault and starts nothing."
                .into(),
        ),
        n => detail.push(
            format!("{n} other entries of the list of enabled plugins are no plugins in this vault and start nothing.")
                .into(),
        ),
    }
    detail.push(
        format!(
            "This is remembered on this machine, for the vault in {} alone.",
            crate::open_link::shown(&asked.place)
        )
        .into(),
    );
    PromptSpec {
        title: "Turn on community plugins?".into(),
        detail,
        buttons: vec![
            PromptButton::new("Turn on community plugins", PromptAction::Submit).cta(),
            PromptButton::new("Cancel", PromptAction::Cancel),
        ],
        keyboard: Some(1),
        builtin_theme: true,
        ..PromptSpec::default()
    }
}

#[cfg(feature = "plugins")]
fn granted(permissions: &scoria_plugin::Permissions) -> String {
    let grants = permissions.grants();
    if grants.is_empty() {
        "post notices only".to_string()
    } else {
        grants.join(", ")
    }
}

/// The question **Clear** asks, as Obsidian 1.15 words it: Clear
/// (`mod-destructive mod-cta`) before Cancel (2026-11-09 and 2026-11-15).
fn clear_history_question() -> PromptSpec {
    PromptSpec {
        title: "Clear history".into(),
        detail: vec![
            "Are you sure you want to delete all snapshots? Files inside your vault will not be affected."
                .into(),
        ],
        buttons: vec![
            PromptButton::new("Clear", PromptAction::Submit).destructive(),
            PromptButton::new("Cancel", PromptAction::Cancel),
        ],
        // Enter left it up, with Clear focused (2026-11-15, s04).
        no_enter: true,
        ..PromptSpec::default()
    }
}

/// How far a setting gets in Scoria.
///
/// Every value here is written for the vault, which Obsidian reads too, so
/// a setting Scoria ignores is still worth setting. Saying which is which
/// is the honest part: a row with no tag changes Scoria as you click it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Honored {
    /// Read while the vault is open; the change shows at once.
    Live,
    /// Read when Scoria starts (the theme and the fonts).
    OnRestart,
    /// Not read at all yet: the value is written for Obsidian.
    No,
}

impl Honored {
    /// The tag shown beside the setting's name, if any.
    fn tag(self) -> Option<&'static str> {
        match self {
            Honored::Live => None,
            Honored::OnRestart => Some("on restart"),
            Honored::No => Some("not in Scoria yet"),
        }
    }
}

/// The most characters of a manifest's name, or of its author, the
/// Community plugins list shows; past it the rest is `…`.
const MANIFEST_NAME_SHOWN: usize = 64;
/// The most of a manifest's version.
const MANIFEST_VERSION_SHOWN: usize = 32;
/// The most of a manifest's description: a dozen lines of the row.
const MANIFEST_DESCRIPTION_SHOWN: usize = 600;

/// An installed plugin's row in the Community plugins list, from its
/// manifest: the title (`name vversion By author`, as Obsidian writes it)
/// and the description. All four are whoever wrote the manifest's, so each
/// goes through [`crate::open_link::shown_label_start`]: a line break, a
/// tab, a direction mark or override, an isolate, a zero-width space, a
/// private-use character, a NUL and a pile of combining marks is shown as
/// its number (`‹U+202E›`) rather than drawn, so that none can break the
/// row into lines, turn the rest of it round or hide where one field ends,
/// while the joiners Persian, Hindi and emoji need are kept where they
/// join; and each is cut short with `…` between grapheme clusters, so a
/// name of thousands of characters cannot push the toggle off the row.
/// When a field runs right to left, every field of the title is wrapped in
/// a first-strong isolate (U+2068 … U+2069), so an Arabic name and an
/// English author keep their places instead of the whole title being
/// turned round. The text is drawn as text and no more: a row reads no
/// markup, link, icon name or path out of it.
fn manifest_text(name: &str, version: &str, author: &str, description: &str) -> (String, String) {
    use crate::open_link::shown_label_start as shown;
    let name = shown(name, MANIFEST_NAME_SHOWN);
    let version = shown(version, MANIFEST_VERSION_SHOWN);
    let author = shown(author, MANIFEST_NAME_SHOWN);
    let rtl = [&name, &version, &author].iter().any(|field| {
        field.chars().any(|c| {
            scoria_text::bidi::strong_direction(c.encode_utf8(&mut [0; 4]))
                == Some(scoria_text::bidi::Direction::Rtl)
        })
    });
    let field = |text: &str| {
        if rtl {
            format!("\u{2068}{text}\u{2069}")
        } else {
            text.to_string()
        }
    };
    let mut title = field(&name);
    if !version.is_empty() {
        title.push_str(&format!(" v{}", field(&version)));
    }
    if !author.is_empty() {
        title.push_str(&format!(" By {}", field(&author)));
    }
    (title, shown(description, MANIFEST_DESCRIPTION_SHOWN))
}

/// For each row of a list, how many rows before it have its title and are
/// a heading or not as it is: 0 for all of them but a repeat.
fn rows_called_the_same(items: &[Item]) -> Vec<usize> {
    let mut seen = std::collections::HashMap::<(bool, &str), usize>::new();
    items
        .iter()
        .map(|item| {
            let count = seen.entry((item.heading, item.name.as_ref())).or_insert(0);
            *count += 1;
            *count - 1
        })
        .collect()
}

/// A row's element id: its title after `prefix`, and for a repeat of a
/// title the number of the repeat beside it, which is an id no title alone
/// makes, so no two rows of a list share one.
fn row_id(prefix: &str, name: &str, nth: usize) -> gpui::ElementId {
    let named = SharedString::from(format!("{prefix}-{name}"));
    if nth == 0 {
        gpui::ElementId::Name(named)
    } else {
        gpui::ElementId::NamedInteger(named, nth as u64)
    }
}

/// Whether an open dropdown swallows this click, which closes it and spends
/// the click: the one gesture does not also do what it landed on. The next
/// click, with nothing open, goes through.
fn popover_swallows_click(menu: &mut Option<&'static str>) -> bool {
    menu.take().is_some()
}

/// What Escape closes, innermost first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Escape {
    /// The chord capture waiting for the next key press.
    Capture,
    /// An open dropdown's option list.
    Popover,
    /// A navigable row's page, which backs out to the tab's own rows.
    Page,
    /// The modal itself, when nothing inside it is open.
    Modal,
}

/// Escape takes the innermost thing open: the chord capture, then an open
/// dropdown, then a page, and the modal only when none of them is.
/// Obsidian's dropdown is a native `<select>`, so Escape over an open
/// option list closes the list and leaves the dialog where it was; and
/// Escape on the CSS snippets page goes back to the Appearance tab with
/// Settings still up (probed 2026-11-02, `appearance-tab.mjs` step s18).
fn escape_closes(capturing: bool, popover_open: bool, page_open: bool) -> Escape {
    if capturing {
        Escape::Capture
    } else if popover_open {
        Escape::Popover
    } else if page_open {
        Escape::Page
    } else {
        Escape::Modal
    }
}

/// What `menu` holds while a community plugin's dropdown is open; which
/// one is `SettingsView::plugin_open`. One key for all of them, so every
/// rule about an open popover covers these too.
const PLUGIN_MENU: &str = "scoria-plugin-setting";

/// Under the row of an id Scoria's list enables and no plugin answers to.
#[cfg(feature = "plugins")]
const MISSING_PLUGIN: &str = "Enabled in Scoria, but this plugin is no longer in the vault's \
    plugins folder: uninstalling a plugin in Obsidian deletes its folder. Turn this off to take \
    it off Scoria's list of enabled plugins.";

/// What `editing` holds while a community plugin's text setting is being
/// typed into; which one, and what it held, is
/// `SettingsView::plugin_editing`. It reads and writes no config file: the
/// typed text goes to the plugin (see `SettingsView::commit_field`).
const PLUGIN_FIELD: TextField = TextField {
    key: PLUGIN_MENU,
    placeholder: "",
    prefix: "",
    read: |_| String::new(),
    // Never called: `commit_field` tells the plugin instead.
    write: |_, _| SettingChange::Frame(crate::stored_frame_style()),
};

/// A toggle as every tab draws it. `.checkbox-container`:
/// `--background-modifier-border-hover`, `--interactive-accent` while on
/// (probe of 2026-11-02).
fn toggle_face(on: bool, theme: &Theme) -> gpui::Div {
    let ground = if on {
        theme.tokens.interactive_accent
    } else {
        theme.tokens.background_modifier_border_hover
    };
    div()
        .relative()
        .w(px(36.))
        .h(px(20.))
        .rounded_full()
        .bg(ground)
        .border_1()
        .border_color(ground)
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if on { 17. } else { 2. }))
                .size(px(14.))
                .rounded_full()
                .bg(theme.tokens.toggle_thumb_color),
        )
}

/// Small rotating `lucide-loader` spinner for in-flight actions. Respects
/// `App::reduce_motion` through GPUI's `AnimationExt`.
fn loading_spinner(id: impl Into<gpui::ElementId>, size: f32, color: Hsla) -> impl IntoElement {
    crate::assets::icon("loader", size, color).with_animation(
        id,
        Animation::new(Duration::from_millis(900)).repeat(),
        |icon, delta| {
            icon.with_transformation(Transformation::rotate(radians(
                std::f32::consts::TAU * delta,
            )))
        },
    )
}

/// Reusable Settings action button with an optional centered loading spinner
/// that replaces the label while keeping the button's width fixed.
fn action_button(
    id: SharedString,
    label: SharedString,
    row_name: SharedString,
    loading: bool,
    disabled: bool,
    main: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let interactive = !loading && !disabled;
    let spinner_id = SharedString::from(format!("{id}-spinner"));
    div()
        .id(id)
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .px_3()
        .py(px(3.))
        .rounded_sm()
        .bg(theme.tokens.interactive_normal)
        .border_1()
        .border_color(theme.tokens.background_modifier_border)
        .text_size(px(12.))
        .text_color(theme.tokens.text_normal)
        .a11y_row_button(label.clone(), row_name)
        .child(div().opacity(if loading { 0. } else { 1. }).child(label))
        .when(loading, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(loading_spinner(spinner_id, 14., theme.tokens.text_muted)),
            )
        })
        .when(interactive, |d| {
            d.map(|d| keyboard_ring(d, main, true, theme))
                .cursor_pointer()
                .hover(|s| s.bg(theme.tokens.interactive_hover))
        })
        .when(!interactive, |d| d.a11y_disabled(true))
}

/// A dropdown's closed face. `select.dropdown`: `--text-normal` on
/// `--dropdown-background`.
fn dropdown_face(value: SharedString, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py(px(3.))
        .rounded_sm()
        .bg(theme.tokens.dropdown_background)
        .border_1()
        .border_color(theme.tokens.background_modifier_border)
        .text_size(px(12.))
        .text_color(theme.tokens.text_normal)
        .child(value)
        .child(div().text_color(theme.tokens.text_muted).child("\u{25be}"))
}

/// A text setting's closed face: `--background-modifier-form-field` inside
/// `--background-modifier-border`, the placeholder faint while it is empty.
fn text_face(value: &SharedString, placeholder: SharedString, theme: &Theme) -> gpui::Div {
    div()
        .min_w(px(160.))
        .max_w(px(320.))
        .px_2()
        .py(px(3.))
        .rounded_sm()
        .bg(theme.tokens.background_modifier_form_field)
        .border_1()
        .border_color(theme.tokens.background_modifier_border)
        .text_size(px(12.))
        .text_color(if value.is_empty() {
            theme.tokens.text_faint
        } else {
            theme.tokens.text_normal
        })
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(if value.is_empty() {
            placeholder
        } else {
            value.clone()
        })
}

/// A community plugin's control on a row: whose it is and what it holds.
#[derive(Debug, Clone, PartialEq)]
struct PluginCell {
    plugin: &'static str,
    /// The setting's id, which a change names to the plugin.
    id: String,
    control: PluginControl,
    disabled: bool,
}

/// A dropdown whose options are the vault's rather than a fixed table:
/// the Themes row lists what is installed under `themes/`, so the options
/// are built per render and carry their own written values.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Picker {
    /// Identifies the open menu, and is the key the row writes.
    key: &'static str,
    /// Each option's label and the value picking it writes.
    options: Vec<(SharedString, String)>,
    selected: usize,
}

/// A page the Appearance tab opens in place of its rows. Obsidian's rows
/// for these are `.setting-item.mod-navigable.tappable`, and the page has
/// a titlebar of its own with a back chevron (probed 2026-11-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// "CSS snippets": the reload and folder buttons, a search box and one
    /// toggle per `.css` file under `snippets/`.
    CssSnippets,
    /// "Interface font", "Text font" or "Monospace font": the families
    /// applied, then a search box over the installed ones.
    Font(FontSlot),
    /// "Spellcheck dictionary", behind the Spellcheck row's cog: the words
    /// "Add to dictionary" kept, each with a × that removes it. Obsidian
    /// opens it as a modal over Settings; here it is a page of Settings.
    SpellcheckDictionary,
    /// "Excluded files", behind the Files and links tab's row: one row per
    /// `userIgnoreFilters` rule with a Delete ×, and a + that opens the
    /// Add exclusion form (Obsidian 1.15.1, probed 2026-11-16).
    ExcludedFiles,
    /// "Ribbon menu configuration", behind the Interface tab's row: one row
    /// per ribbon button with Delete and a drag handle, then the deleted
    /// ones under "Other ribbon items" (Obsidian 1.15.1, probed 2026-12-12).
    RibbonMenu,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::CssSnippets => "CSS snippets",
            Page::Font(slot) => slot.title(),
            Page::SpellcheckDictionary => "Spellcheck dictionary",
            Page::ExcludedFiles => "Excluded files",
            Page::RibbonMenu => "Ribbon menu configuration",
        }
    }
}

/// Which of `appearance.json`'s three font fields a font page edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    Interface,
    Text,
    Monospace,
}

impl FontSlot {
    fn title(self) -> &'static str {
        match self {
            FontSlot::Interface => "Interface font",
            FontSlot::Text => "Text font",
            FontSlot::Monospace => "Monospace font",
        }
    }

    fn desc(self) -> &'static str {
        match self {
            FontSlot::Interface => "Set base font for all of Obsidian.",
            FontSlot::Text => "Set font for editing and reading views.",
            FontSlot::Monospace => "Set font for places like code blocks and frontmatter.",
        }
    }

    fn field(self, a: &AppearanceConfig) -> Option<&str> {
        match self {
            FontSlot::Interface => a.interface_font_family.as_deref(),
            FontSlot::Text => a.text_font_family.as_deref(),
            FontSlot::Monospace => a.monospace_font_family.as_deref(),
        }
    }

    /// The families the field holds, in its order.
    fn read(self, a: &AppearanceConfig) -> Vec<String> {
        fonts::font_list(self.field(a).unwrap_or_default())
    }

    /// `a` with the field holding `list`, as Obsidian writes it: an empty
    /// list writes `""` rather than dropping the key.
    fn write(self, a: &AppearanceConfig, list: &[String]) -> AppearanceConfig {
        let mut next = a.clone();
        let value = Some(fonts::join_fonts(list));
        match self {
            FontSlot::Interface => next.interface_font_family = value,
            FontSlot::Text => next.text_font_family = value,
            FontSlot::Monospace => next.monospace_font_family = value,
        }
        next
    }
}

/// One edit a font page makes to its list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FontEdit {
    /// A row of the installed list, or the typed name, picked: it goes to
    /// the end of the list.
    Add(String),
    /// The Delete button of the applied row at this index.
    Remove(usize),
    /// The applied row at `from` dragged onto the row at `to`.
    Move { from: usize, to: usize },
}

impl FontEdit {
    /// `list` with the edit made; `None` when it changes nothing, so
    /// nothing is written.
    fn apply(&self, list: &[String]) -> Option<Vec<String>> {
        let mut next = list.to_vec();
        match self {
            FontEdit::Add(name) => {
                let name = name.trim();
                if name.is_empty() || list.iter().any(|f| f.eq_ignore_ascii_case(name)) {
                    return None;
                }
                next.push(name.to_string());
            }
            FontEdit::Remove(ix) => {
                if *ix >= next.len() {
                    return None;
                }
                next.remove(*ix);
            }
            FontEdit::Move { from, to } => {
                if from == to || *from >= next.len() || *to >= next.len() {
                    return None;
                }
                let family = next.remove(*from);
                next.insert(*to, family);
            }
        }
        Some(next)
    }
}

/// What a font page's second card lists under its search box: the typed
/// name first, when it is neither an installed family nor one already
/// applied (Obsidian offers it whether the machine has it or not, warning
/// when it does not), then every installed family not yet applied whose
/// name contains the query, without case, in the installed order.
fn font_choices(
    installed: &[String],
    applied: &[String],
    query: &str,
) -> (Option<String>, Vec<String>) {
    let query = query.trim();
    let needle = query.to_lowercase();
    let applied_has = |f: &str| applied.iter().any(|a| a.eq_ignore_ascii_case(f));
    let rows: Vec<String> = installed
        .iter()
        .filter(|f| !applied_has(f))
        .filter(|f| needle.is_empty() || f.to_lowercase().contains(&needle))
        .cloned()
        .collect();
    let typed = (!query.is_empty()
        && !applied_has(query)
        && !installed.iter().any(|f| f.eq_ignore_ascii_case(query)))
    .then(|| query.to_string());
    (typed, rows)
}

/// The Command palette tab, whose rows are the pinned commands.
const PINS_TAB: Tab = Tab::Plugin("command-palette");

/// The payload of a pinned command's drag handle, drawn under the pointer
/// as the command's name.
#[derive(Debug, Clone)]
struct PinMove {
    id: String,
    name: SharedString,
}

/// What a held handle carries on the Ribbon menu configuration page: the
/// button, and its name drawn under the pointer as a pin's is.
#[derive(Debug, Clone)]
struct RibbonMove {
    plugin: &'static str,
    label: &'static str,
}

impl Render for RibbonMove {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        held_name(self.label.into(), cx.global::<Theme>())
    }
}

impl Render for PinMove {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        held_name(self.name.clone(), cx.global::<Theme>())
    }
}

/// The name a held drag handle draws under the pointer.
fn held_name(name: SharedString, theme: &Theme) -> gpui::Div {
    div()
        .px_3()
        .py_1()
        .rounded_sm()
        .bg(theme.tokens.background_secondary)
        .border_1()
        .border_color(theme.tokens.background_modifier_border)
        .text_size(px(14.))
        .text_color(theme.tokens.text_normal)
        .child(name)
}

/// What the keyboard is on in the Command palette tab: the heading's "+",
/// a pinned command's row or that row's Delete. Obsidian 1.15.1's Tab went
/// from the "+" to the first row, its Delete, the next row and so on; the
/// drag handle is `tabindex="-1"` and is skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PinFocus {
    Add,
    Row(String),
    Delete(String),
}

/// The pinned commands the Command palette tab lists, in the file's order:
/// each id's command by name. A pin whose command is not registered (its
/// core plugin is off) has no row, as in Obsidian 1.15.1, and stays in the
/// file until its command is back (`s08`).
fn pinned_rows(pinned: &[String], commands: &[Command]) -> Vec<(String, SharedString)> {
    pinned
        .iter()
        .filter_map(|id| {
            let command = commands.iter().find(|c| &c.id == id)?;
            Some((id.clone(), command.name.clone().into()))
        })
        .collect()
}

/// What "Add a command..." offers: every command with a name, in the
/// registry's order and under its palette name, whether or not it could
/// run now, and without the ones already pinned (`s02`, `s04`).
fn pin_candidates<'a>(
    commands: impl Iterator<Item = &'a Command>,
    pinned: &[String],
) -> Vec<ChooserRow> {
    commands
        .filter(|c| (c.is_named() || c.custom) && !pinned.contains(&c.id))
        .map(|c| ChooserRow {
            label: c.name.clone(),
            value: c.id.clone(),
            flair: None,
        })
        .collect()
}

/// The row a held handle is over, of `count` rows drawn one under another
/// from `top` over `height`: the row the pointer is in, the first row from
/// anywhere above them and the last from anywhere below, which is where
/// Obsidian 1.15.1 put a handle let go above or below the list
/// (`2026-12-25-command-palette-pins.json`, `s06`).
fn pin_drop_index(y: f32, top: f32, height: f32, count: usize) -> usize {
    if count == 0 || height <= 0. {
        return 0;
    }
    let row = height / count as f32;
    (((y - top) / row).floor().max(0.) as usize).min(count - 1)
}

/// The rows as they are drawn while the handle of `id` is held over row
/// `index`: the held row in that row's place and the others closed up
/// round it, which is also the order the drop leaves (`s06`: the first
/// handle over the third row made `[a, b, c, d, e]` `[b, c, a, d, e]`).
fn pin_shuffled<T: Clone>(rows: &[(String, T)], id: &str, index: usize) -> Vec<(String, T)> {
    let Some(from) = rows.iter().position(|(i, _)| i == id) else {
        return rows.to_vec();
    };
    let mut shown = rows.to_vec();
    let held = shown.remove(from);
    shown.insert(index.min(shown.len()), held);
    shown
}

/// One change to the pinned commands: `edit` over `command-palette.json`
/// as it is on disk now, not over the pins in hand, so a pin Obsidian or a
/// sync wrote since is not written away. The change to make when `edit`
/// made one. When it made none the pins in hand are brought up to the
/// file's, so a row the file no longer has goes from the tab instead of
/// staying there with a Delete that does nothing. A file that cannot be
/// read (not JSON, or a `pinned` that is not a list of ids) is not to be
/// rewritten from nothing: the error is the notice to raise.
fn pin_edit(
    state: &VaultState,
    edit: impl FnOnce(&mut CommandPaletteConfig) -> bool,
) -> Result<Option<SettingChange>, String> {
    let unreadable = |err: String| format!("command-palette.json could not be read: {err}");
    let mut config = state
        .vault()
        .command_palette_config()
        .map_err(|e| unreadable(e.to_string()))?;
    if edit(&mut config) {
        return Ok(Some(SettingChange::CommandPalette(config)));
    }
    state.reload_palette().map_err(unreadable)?;
    Ok(None)
}

/// The Command palette tab's stops in Tab's order: the "+", then each row
/// and its Delete in turn.
fn pin_stops(ids: &[String]) -> Vec<PinFocus> {
    let mut stops = vec![PinFocus::Add];
    for id in ids {
        stops.push(PinFocus::Row(id.clone()));
        stops.push(PinFocus::Delete(id.clone()));
    }
    stops
}

/// Where Tab (or Shift+Tab, `back`) takes the keyboard from `at` among
/// `stops`, the stops of what Settings shows in their order: the next one,
/// round from the last to the first and back, since the keyboard stays
/// inside the dialog. From nowhere, or from a stop that has gone, Tab goes
/// to the first and Shift+Tab to the last.
fn tab_stop<T: PartialEq + Clone>(stops: &[T], at: Option<&T>, back: bool) -> Option<T> {
    let count = stops.len();
    if count == 0 {
        return None;
    }
    let next = match (at.and_then(|f| stops.iter().position(|s| s == f)), back) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(ix), false) => (ix + 1) % count,
        (Some(ix), true) => (ix + count - 1) % count,
    };
    stops.get(next).cloned()
}

/// Where the keyboard is in Settings: what its ring is on and what Enter,
/// Space and the arrows act on. Obsidian 1.15.1's Tab stopped once in the
/// section list, on the section showing, then on each row's links and
/// controls in document order ([[Specification#Settings]]); these are
/// those stops, one per control Scoria acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    /// The section list, on the section showing.
    Nav,
    /// A page's back chevron.
    Back,
    /// A control of a row, by the row's title and the number of the rows
    /// of that title before it ([`rows_called_the_same`]).
    Row {
        name: SharedString,
        nth: usize,
        part: Part,
    },
    /// The Command palette tab's "+", a pinned row or its Delete.
    Pin(PinFocus),
    /// The Hotkeys tab's "Filter..." field, which has the keyboard itself.
    HotkeySearch,
    /// One of the Hotkeys tab's chips.
    HotkeyChip(HotkeyFilter),
    /// "Delete hotkey" on a command's `n`th hotkey.
    HotkeyDelete(String, usize),
    /// "Restore default" on a customized command.
    HotkeyRestore(String),
    /// "Customize this command".
    HotkeyAdd(String),
}

/// Which control of a row a [`Stop::Row`] is on, in the order the row
/// draws them, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// "Open themes folder".
    Folder,
    /// The Spellcheck row's cog, which opens its page.
    Cog,
    /// A plugin row's "Options".
    Gear,
    /// "Restore default" before a slider, the accent or the app icon.
    Restore,
    /// The row's own control: the toggle, the dropdown, the field, the
    /// slider, the button, the swatch, "Choose", or a row that opens a
    /// page.
    Main,
    /// The app icon's "Relaunch".
    Relaunch,
}

/// A row's dropdown, by what its options are and how a choice is made.
#[derive(Debug, Clone)]
enum MenuOf {
    Typed(Typed),
    Picker(Picker),
    Plugin(PluginCell),
}

/// The keyboard's ring over a control: Obsidian's focus outline, 2 px of
/// `--background-modifier-border-focus` along the control's edge, drawn
/// over it rather than as its border so that arriving moves nothing.
/// `claim` tells assistive technology that the control is the focus, which
/// one element at most may say in a frame, and only under the focused
/// node. An open dropdown keeps it: its list is drawn deferred, a sibling
/// of the dialog in the tree rather than under it, where an option's claim
/// would be dropped and the dialog told as the focus instead.
fn keyboard_ring(
    element: gpui::Stateful<gpui::Div>,
    ring: bool,
    claim: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    ring_of(element, ring, claim, px(4.), theme)
}

/// The ring round a toggle, whose track is a pill.
fn keyboard_ring_pill(
    element: gpui::Stateful<gpui::Div>,
    ring: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    ring_of(element, ring, true, px(10.), theme)
}

/// The ring drawn just inside the control's edge: the controls stand at
/// the right end of their rows, where the list clips anything drawn past
/// them.
pub(crate) fn ring_of(
    element: gpui::Stateful<gpui::Div>,
    ring: bool,
    claim: bool,
    radius: Pixels,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let element = element.a11y_keyboard(ring && claim);
    if !ring {
        return element;
    }
    element.relative().child(
        div()
            .absolute()
            .inset_0()
            .rounded(radius)
            .border_2()
            .border_color(theme.tokens.background_modifier_border_focus),
    )
}

/// The value an arrow key moves a slider to, of its `cells` (lowest first):
/// a step down (`step < 0`) is the greatest cell below `now`, a step up the
/// least cell above it, so a value stored between two cells goes to the
/// next one either way and nothing is skipped; at or past an end there is
/// none, and the value stays. Home and End are a step of `isize::MIN` and
/// `isize::MAX`: the first and the last cell.
fn slider_step<T: PartialOrd + Copy>(cells: &[T], now: T, step: isize) -> Option<T> {
    match step {
        isize::MIN => cells.first().copied(),
        isize::MAX => cells.last().copied(),
        step if step < 0 => cells.iter().rev().find(|c| **c < now).copied(),
        _ => cells.iter().find(|c| **c > now).copied(),
    }
}
/// The controls of a row the keyboard stops on, in the order the row
/// draws them. A control drawn and not acted on, a disabled one and a
/// heading have none. `relaunch`: the app icon has changed, and its row
/// shows "Relaunch".
fn row_parts(item: &Item, relaunch: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    if item.heading {
        return parts;
    }
    if item.folder.is_some() {
        parts.push(Part::Folder);
    }
    if item.cog.is_some() {
        parts.push(Part::Cog);
    }
    if item.gear.is_some() {
        parts.push(Part::Gear);
    }
    if let Some(cell) = &item.plugin {
        let acts = !cell.disabled
            && match &cell.control {
                PluginControl::None => false,
                // Shown and left alone: see `plugin_row_item`.
                PluginControl::Text { value, .. } => !value.contains('\n'),
                _ => true,
            };
        if acts {
            parts.push(Part::Main);
        }
        return parts;
    }
    match &item.control {
        Control::Toggle(_) if item.flag.is_some() => parts.push(Part::Main),
        Control::Dropdown(_) if item.typed.is_some() || item.picker.is_some() => {
            parts.push(Part::Main)
        }
        Control::Text(_) | Control::File { .. } if item.field.is_some() => parts.push(Part::Main),
        Control::Slider(_) => {
            if let Some(number) = item.number {
                if number.restore.is_some() {
                    parts.push(Part::Restore);
                }
                parts.push(Part::Main);
            }
        }
        Control::Button(_) if item.button.is_some() => parts.push(Part::Main),
        Control::Color(_) => parts.extend([Part::Restore, Part::Main]),
        Control::Navigable(_) if item.page.is_some() => parts.push(Part::Main),
        Control::AppIcon(name) => {
            if !name.is_empty() {
                parts.push(Part::Restore);
            }
            parts.push(Part::Main);
            if relaunch {
                parts.push(Part::Relaunch);
            }
        }
        _ => {}
    }
    parts
}

/// Where the ring goes when the stop it is on is not among `stops` (what
/// is shown now), or `None` when it is: a Hotkeys stop's row filtered away
/// leaves it on the filter, a pinned row deleted on the "+", anything else
/// on the section list.
fn ring_settled(stop: &Stop, stops: &[Stop]) -> Option<Stop> {
    if stops.contains(stop) {
        return None;
    }
    let near = match stop {
        Stop::HotkeySearch
        | Stop::HotkeyChip(_)
        | Stop::HotkeyDelete(..)
        | Stop::HotkeyRestore(_)
        | Stop::HotkeyAdd(_) => Stop::HotkeySearch,
        Stop::Pin(_) => Stop::Pin(PinFocus::Add),
        _ => Stop::Nav,
    };
    Some(if stops.contains(&near) {
        near
    } else {
        Stop::Nav
    })
}

/// What a capture's row says, after "Press hotkey...": Scoria's words.
const CAPTURE_HINT: &str = "Escape cancels";

/// Whether a held key's repeats act: those that only move (Tab, and the
/// arrows of the section list, an open list, a slider or the pinned rows),
/// never one that presses, toggles, deletes or opens.
fn held_key_repeats(key: &str, m: &gpui::Modifiers) -> bool {
    match key {
        "tab" => !m.alt,
        "up" | "down" | "left" | "right" | "pageup" | "pagedown" => !m.alt && !m.shift,
        _ => false,
    }
}

/// An open dropdown's highlighted option after `key`, of `count` options:
/// Up and Down move it and stop at the ends, Home and End go to them.
fn menu_move(at: usize, count: usize, key: &str) -> usize {
    let last = count.saturating_sub(1);
    match key {
        "up" => at.saturating_sub(1),
        "down" => (at + 1).min(last),
        "home" | "pageup" => 0,
        "end" | "pagedown" => last,
        _ => at,
    }
    .min(last)
}

/// The row `step` rows below (or above) the row `id`, if there is one.
fn pin_neighbour(ids: &[String], id: &str, step: isize) -> Option<String> {
    let at = ids.iter().position(|i| i == id)?;
    ids.get(at.checked_add_signed(step)?).cloned()
}

/// The payload of an applied font row's drag handle, drawn under the
/// pointer as the family's name in its own face.
#[derive(Debug, Clone)]
struct FontMove {
    from: usize,
    family: SharedString,
}

impl Render for FontMove {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .px_3()
            .py_1()
            .rounded_sm()
            .bg(theme.tokens.background_secondary)
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .text_size(px(14.))
            .text_color(theme.tokens.text_normal)
            .font_family(self.family.clone())
            .child(self.family.clone())
    }
}

/// The custom app icon as the Appearance tab shows it: the copy recorded
/// in `scoria.json`, its picture for the row's description, and whether it
/// changed this session, which is when Obsidian shows "Relaunch".
#[derive(Default)]
struct AppIcon {
    name: Option<String>,
    preview: Option<Arc<gpui::Image>>,
    changed: bool,
}

impl AppIcon {
    /// What the registry records now, with the picture read off disk.
    fn read() -> AppIcon {
        let registry = scoria_vault::registry::VaultRegistry::open().ok().flatten();
        let name = registry.as_ref().and_then(|r| r.icon().map(str::to_string));
        let preview = registry
            .as_ref()
            .and_then(|r| r.icon_path())
            .and_then(|path| {
                let format = match path.extension()?.to_str()? {
                    "png" => gpui::ImageFormat::Png,
                    "ico" => gpui::ImageFormat::Ico,
                    _ => return None,
                };
                let bytes = std::fs::read(&path).ok()?;
                Some(Arc::new(gpui::Image::from_bytes(format, bytes)))
            });
        AppIcon {
            name,
            preview,
            changed: false,
        }
    }
}

#[derive(Debug, Clone)]
struct Item {
    heading: bool,
    name: SharedString,
    desc: SharedString,
    control: Control,
    /// What a click writes; `None` for the controls that are still
    /// read-only.
    flag: Option<Flag>,
    /// What a dropdown writes, for the controls that are not toggles.
    typed: Option<Typed>,
    /// What a dropdown built from the vault writes.
    picker: Option<Picker>,
    /// What a slider writes.
    number: Option<Number>,
    /// What a text field writes.
    field: Option<TextField>,
    /// The page a navigable row opens.
    page: Option<Page>,
    /// The `.obsidian` subfolder a `lucide-folder-open` button before the
    /// control opens: Obsidian puts one on the Themes row and one on the
    /// CSS snippets page.
    folder: Option<&'static str>,
    /// The page a `lucide-settings` clickable icon before the control
    /// opens (`extra-setting-button`): the Spellcheck row's dictionary.
    cog: Option<Page>,
    /// What a button does; `None` leaves it drawn but inert.
    button: Option<ButtonAction>,
    /// A community plugin's control, which tells the plugin when it is
    /// used rather than writing a config file.
    plugin: Option<PluginCell>,
    /// The tab a `lucide-settings` clickable icon before the control opens:
    /// the options gear on an enabled plugin's row.
    gear: Option<Tab>,
    honored: Honored,
}

impl Item {
    /// Scoria reads this one when it starts.
    fn on_restart(self) -> Item {
        Item {
            honored: Honored::OnRestart,
            ..self
        }
    }

    /// Scoria does not read this one yet; it is written for Obsidian.
    fn not_yet(self) -> Item {
        Item {
            honored: Honored::No,
            ..self
        }
    }
}

fn heading(name: &str) -> Item {
    Item {
        heading: true,
        name: name.to_string().into(),
        desc: "".into(),
        control: Control::None,
        flag: None,
        typed: None,
        picker: None,
        number: None,
        field: None,
        page: None,
        folder: None,
        cog: None,
        button: None,
        plugin: None,
        gear: None,
        honored: Honored::Live,
    }
}

fn item(name: &str, desc: &str, control: Control) -> Item {
    Item {
        heading: false,
        name: name.to_string().into(),
        desc: desc.to_string().into(),
        control,
        flag: None,
        typed: None,
        picker: None,
        number: None,
        field: None,
        page: None,
        folder: None,
        cog: None,
        button: None,
        plugin: None,
        gear: None,
        honored: Honored::Live,
    }
}

/// A button that does something: File recovery's two.
fn button(name: &str, desc: &str, label: &str, action: ButtonAction) -> Item {
    Item {
        button: Some(action),
        ..item(name, desc, Control::Button(label.to_string().into()))
    }
}

/// A toggle drawn from the flag it writes, so its state and its click are
/// the same key.
fn toggle(name: &str, desc: &str, on: bool, flag: Flag) -> Item {
    Item {
        flag: Some(flag),
        ..item(name, desc, Control::Toggle(on))
    }
}

fn app_toggle(name: &str, desc: &str, app: &AppConfig, flag: AppFlag) -> Item {
    toggle(name, desc, flag.is_on(app), Flag::App(flag))
}

fn appearance_toggle(
    name: &str,
    desc: &str,
    appearance: &AppearanceConfig,
    flag: AppearanceFlag,
) -> Item {
    toggle(name, desc, flag.is_on(appearance), Flag::Appearance(flag))
}

fn switcher_toggle(name: &str, desc: &str, switcher: &SwitcherConfig, flag: SwitcherFlag) -> Item {
    toggle(name, desc, flag.is_on(switcher), Flag::Switcher(flag))
}

fn dropdown(name: &str, desc: &str, value: impl Into<SharedString>) -> Item {
    item(name, desc, Control::Dropdown(value.into()))
}

/// A slider that writes, reading and writing through the one accessor pair.
fn slider(name: &str, desc: &str, state: &VaultState, number: Number) -> Item {
    Item {
        number: Some(number),
        ..item(
            name,
            desc,
            Control::Slider(number.shown((number.read)(state)).into()),
        )
    }
}

/// A text field that writes.
fn field(name: &str, desc: &str, state: &VaultState, field: TextField) -> Item {
    Item {
        field: Some(field),
        ..item(name, desc, Control::Text((field.read)(state).into()))
    }
}

/// A file suggester writing through `field`: the template rows of Daily
/// notes, Note composer and Unique note creator. `any` offers every file
/// (the Unique note creator's lists canvases, bases and images too, with
/// their extensions); the other two offer notes.
fn file_field(name: &str, desc: &str, state: &VaultState, field: TextField, any: bool) -> Item {
    let value = (field.read)(state);
    let missing = !value.is_empty()
        && state
            .vault()
            .files()
            .binary_search_by(|f| f.path.as_str().cmp(value.as_str()))
            .is_err();
    Item {
        field: Some(field),
        ..item(
            name,
            desc,
            Control::File {
                value: value.into(),
                any,
                missing,
            },
        )
    }
}

/// What the file suggester offers, as (row, path written): every note —
/// or with `any` every file — by its vault path, a note's without `.md`,
/// in the order Obsidian 1.15's lists them with no query, which is
/// `vault.getFiles()`'s ([`scoria_vault::Vault::file_order`]: the tree
/// depth first, each folder's newest arrivals first, then the rest in
/// descending name order; 2026-11-15 `settings-gaps.mjs` s05, 2026-11-16
/// `new-folder-picker-order.mjs` s01 and s02).
fn file_choices(state: &VaultState, any: bool) -> Vec<(String, String)> {
    state
        .vault()
        .file_order()
        .into_iter()
        .filter(|f| any || f.kind == scoria_formats::FileKind::Markdown)
        .map(|f| {
            let label = match f.kind {
                scoria_formats::FileKind::Markdown => {
                    f.path.strip_suffix(".md").unwrap_or(&f.path).to_string()
                }
                _ => f.path.clone(),
            };
            (label, f.path.clone())
        })
        .collect()
}

/// The rows a query leaves, best match first (ties in list order), each
/// with the ranges the query matched; every row for an empty query. The
/// query meets the whole path, `.md` and all, and lights only the label
/// (`folder/note.md` picks `Folder/Note`, 2026-11-22).
fn filter_choices(choices: &[(String, String)], query: &str) -> Vec<(usize, Vec<Range<usize>>)> {
    let query = query.trim();
    if query.is_empty() {
        return (0..choices.len()).map(|ix| (ix, Vec::new())).collect();
    }
    let mut scored: Vec<(f64, usize, Vec<Range<usize>>)> = choices
        .iter()
        .enumerate()
        .filter_map(|(ix, (label, path))| {
            fuzzy_match_path(query, path, label).map(|m| (m.score, ix, m.ranges))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, ix, r)| (ix, r)).collect()
}

/// The file suggester while its list is open.
struct FilePick {
    field: TextField,
    choices: Vec<(String, String)>,
    shown: Vec<(usize, Vec<Range<usize>>)>,
    selected: usize,
}

/// A dropdown whose options come from the vault, showing the one the file
/// names (or the first, which is the default, when it names none).
fn picker(
    name: &str,
    desc: &str,
    key: &'static str,
    options: Vec<(SharedString, String)>,
    value: &str,
) -> Item {
    let selected = options.iter().position(|(_, v)| v == value).unwrap_or(0);
    let shown = options
        .get(selected)
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    Item {
        picker: Some(Picker {
            key,
            options,
            selected,
        }),
        ..item(name, desc, Control::Dropdown(shown))
    }
}

/// A row that opens a page of its own, showing `value` on its way there.
fn navigable(name: &str, desc: &str, value: impl Into<SharedString>, page: Page) -> Item {
    Item {
        page: Some(page),
        ..item(name, desc, Control::Navigable(value.into()))
    }
}

/// A dropdown that writes: what it shows and what a pick writes both come
/// from `typed`, so a row cannot show one key and write another.
fn choice(name: &str, desc: &str, state: &VaultState, typed: Typed) -> Item {
    choice_at(name, desc, typed, typed.selected(state))
}

/// [`choice`] showing option `ix`, for the dropdown whose selection is not
/// only the file's: the Daily notes tab's "Custom" is picked, not stored.
fn choice_at(name: &str, desc: &str, typed: Typed, ix: usize) -> Item {
    Item {
        typed: Some(typed),
        ..item(name, desc, Control::Dropdown(typed.option_label(ix).into()))
    }
}

fn text(name: &str, desc: &str, value: impl Into<SharedString>) -> Item {
    item(name, desc, Control::Text(value.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotkeyFilter {
    All,
    Assigned,
    Unassigned,
    Custom,
}

impl HotkeyFilter {
    /// The chips in Obsidian 1.15.1's order: All, Assigned, Assigned by me,
    /// Unassigned (Parity gate day 7, D62).
    const ALL: &'static [HotkeyFilter] = &[
        HotkeyFilter::All,
        HotkeyFilter::Assigned,
        HotkeyFilter::Custom,
        HotkeyFilter::Unassigned,
    ];

    fn label(self) -> &'static str {
        match self {
            HotkeyFilter::All => "All",
            HotkeyFilter::Assigned => "Assigned",
            HotkeyFilter::Unassigned => "Unassigned",
            HotkeyFilter::Custom => "Assigned by me",
        }
    }

    fn keeps(self, c: &Command) -> bool {
        match self {
            HotkeyFilter::All => true,
            HotkeyFilter::Assigned => !c.hotkeys.is_empty(),
            HotkeyFilter::Unassigned => c.hotkeys.is_empty(),
            HotkeyFilter::Custom => c.custom,
        }
    }
}

pub enum SettingsEvent {
    Close,
    /// A control changed a setting: the config file to write, with the one
    /// key changed. The workspace writes it and applies what it can. Boxed
    /// because a whole `AppConfig` dwarfs the other events.
    Changed(Box<SettingChange>),
    /// Something the modal did outside the vault failed and the person
    /// should be told: the one case is a folder button whose file manager
    /// would not start.
    Report(String),
    /// File recovery's **View**: the snapshots modal over the vault.
    ViewSnapshots,
    /// "Relaunch" was pressed: the workspace saves everything, and only if
    /// it may then quit starts a new Scoria on this vault and goes
    /// ([`relaunch_once_quit`]).
    Relaunch,
    /// File recovery's **Clear**, its question answered Clear: every
    /// snapshot of the vault deleted.
    ClearSnapshots,
    /// Restricted mode turned on, or off once its question was answered,
    /// for the vault at `root`, which was the one shown then: off with the
    /// plugins that were `agreed` to.
    #[cfg(feature = "plugins")]
    RestrictedMode {
        root: PathBuf,
        agreed: Option<Rc<scoria_plugin::Enabled>>,
    },
    /// The Ribbon menu configuration page: `plugin`'s ribbon button taken
    /// off the ribbon (Delete) or put back (a row of Other ribbon items).
    /// The workspace holds the layout, so it writes `left-ribbon.hiddenItems`
    /// in `workspace.json` and hands the map back through
    /// [`SettingsView::set_ribbon_hidden`].
    Ribbon {
        plugin: &'static str,
        hidden: bool,
    },
    /// The same page's drag let go: `plugin`'s button to just before
    /// `before`'s, or after the last when `None`. The workspace moves its
    /// entry in `hiddenItems` ([`crate::ribbon::move_before`]) and writes
    /// `workspace.json`.
    RibbonMove {
        plugin: &'static str,
        before: Option<&'static str>,
    },
    /// A control of a community plugin's tab was used. The workspace tells
    /// the plugin, then hands its rows back through
    /// [`SettingsView::set_plugin_tabs`].
    PluginSetting {
        plugin: &'static str,
        id: String,
        value: PluginValue,
    },
}

/// What the vault holds under `themes/` and `snippets/`.
///
/// Read when the modal opens and whenever the vault's state is set again
/// — which a snippet toggle, a theme pick and the watcher all do — rather
/// than scanned per frame, since `items` is called on every render.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CssFolders {
    /// Installed theme names, which are also their folder names.
    themes: Vec<String>,
    /// Snippet names without the `.css`, in the order they cascade in.
    snippets: Vec<String>,
}

impl CssFolders {
    fn read(state: &VaultState) -> CssFolders {
        let vault = state.vault();
        CssFolders {
            themes: vault.css_themes(),
            snippets: vault.css_snippets(),
        }
    }

    /// The enabled snippets whose file is still there, which is the count
    /// the collapsed row shows.
    fn enabled_count(&self, appearance: &AppearanceConfig) -> usize {
        appearance
            .enabled_css_snippets
            .iter()
            .flatten()
            .filter(|name| self.snippets.iter().any(|s| s == *name))
            .count()
    }
}

pub struct SettingsView {
    focus_handle: FocusHandle,
    state: Option<Arc<VaultState>>,
    tab: Tab,
    /// The page the Appearance tab has open in place of its rows.
    page: Option<Page>,
    /// What the vault has under `themes/` and `snippets/`.
    css: CssFolders,
    /// The CSS snippets page's "Search snippets..." box.
    snippet_search: Entity<TextInput>,
    /// A font page's "Enter font name..." box.
    font_search: Entity<TextInput>,
    /// The font page's list of installed families.
    font_scroll: UniformListScrollHandle,
    /// The custom app icon `scoria.json` records.
    app_icon: AppIcon,
    hotkey_search: Entity<TextInput>,
    hotkey_filter: HotkeyFilter,
    /// Every command the Hotkeys tab can list, sorted by name.
    all_commands: Vec<Command>,
    /// Indices into `all_commands` after search and filter.
    hotkey_rows: Vec<usize>,
    hotkey_scroll: UniformListScrollHandle,
    /// The file suggester's "Search..." box, its list, and the row state
    /// while it is open (under `menu`, by the key the row writes).
    file_search: Entity<TextInput>,
    file_scroll: UniformListScrollHandle,
    file_pick: Option<FilePick>,
    /// The open tab's rows. Switching tabs puts it back to the top: Obsidian
    /// rebuilds a tab's content when it is shown, so Appearance never opens
    /// where Editor was left (gate day 7, 2026-11-09).
    items_scroll: ScrollHandle,
    /// The command whose ⊕ was clicked: the next chord pressed is its new
    /// binding, Escape backs out.
    capturing: Option<String>,
    /// The dropdown whose options are showing, by the key it writes. The
    /// accent picker is a popover like the dropdowns, under the accent key.
    menu: Option<&'static str>,
    /// The accent picker's own state while `menu` is the accent key.
    picker: Option<ColourPicker>,
    /// Which window corners the panel's columns round, read off the window
    /// each render: the nav takes the bottom-left, the content the
    /// bottom-right, under the frame's title row.
    corners: WindowCorners,
    /// The text field being typed into, by the key it writes. The rows are
    /// rebuilt from the vault on every render, so the open field is the
    /// view's, not the row's.
    editing: Option<TextField>,
    field: Entity<TextInput>,
    /// The Add exclusion form's field, open while `adding_exclusion` is.
    exclusion_input: Entity<TextInput>,
    adding_exclusion: bool,
    /// The highlighted row of the form's suggestions.
    exclusion_selected: usize,
    /// The Command palette tab's "Add a command..." suggester, up over the
    /// panel while `adding_pin`.
    pin_chooser: Entity<Chooser>,
    adding_pin: bool,
    /// What the keyboard is on ([`Stop`]); `None` until Tab is pressed,
    /// and again after a click, which takes the ring away.
    kb: Option<Stop>,
    /// The option an open dropdown's keyboard is on, until it is chosen
    /// or the list is shut; `None` while the list was opened by a click
    /// and no key has moved in it.
    menu_at: Option<usize>,
    /// The pin whose handle is held and the row it is over just now
    /// ([`pin_drop_index`]), while a handle is dragged.
    pin_drag: Option<(String, usize)>,
    /// The ribbon button whose handle is held on the Ribbon menu
    /// configuration page and the row it is over, as [`Self::pin_drag`].
    ribbon_drag: Option<(&'static str, usize)>,
    /// The dropdown whose [`Typed::local`] option was picked, by the key it
    /// writes: a pick the file cannot hold (the Daily notes tab's "Custom"),
    /// kept here so the rows it reveals stay until another option is picked.
    local_pick: Option<&'static str>,
    /// File recovery's "Clear history" question, up over the panel while
    /// `confirming`: Obsidian asks it in a modal over the Settings window.
    confirm: Entity<Prompt>,
    confirming: bool,
    /// Per-target loading flags and active tasks for "Check for updates" buttons.
    checking_updates: [bool; UpdateTarget::COUNT],
    update_tasks: [Option<Task<()>>; UpdateTarget::COUNT],
    /// What that question is about, while it is Restricted mode's.
    #[cfg(feature = "plugins")]
    asked_restricted: Option<Asked>,
    /// `left-ribbon.hiddenItems` of the layout the workspace holds, which
    /// the Ribbon menu configuration page lists from; the workspace hands
    /// it over as Settings opens and after every write.
    ribbon_hidden: Option<serde_json::Map<String, Value>>,
    /// The enabled community plugins' settings tabs, as each plugin last
    /// described its own; the workspace asks when Settings opens and after
    /// every change, and hands them over.
    plugin_tabs: Vec<PluginTab>,
    /// The plugin dropdown whose options are showing, by its setting's id,
    /// while `menu` is [`PLUGIN_MENU`].
    plugin_open: Option<String>,
    /// The plugin text setting being typed into while `editing` is
    /// [`PLUGIN_FIELD`]: whose it is, its id and what it held.
    plugin_editing: Option<(&'static str, String, String)>,
    /// Drawn as the modal in the vault window (`settingsPopoutWindow`
    /// off) rather than filling a window of its own: no title row and no
    /// window corners, and the modal's own close button instead.
    embedded: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SettingsView {
    pub fn new(cx: &mut Context<Self>) -> SettingsView {
        let hotkey_search = cx.new(|cx| TextInput::new("Filter...", cx));
        let snippet_search = cx.new(|cx| TextInput::new("Search snippets...", cx));
        let font_search = cx.new(|cx| TextInput::new("Enter font name...", cx));
        let field = cx.new(|cx| TextInput::new("", cx));
        let confirm = cx.new(Prompt::new);
        let file_search = cx.new(|cx| TextInput::new("Search...", cx));
        let exclusion_input = cx.new(|cx| TextInput::new("", cx));
        let pin_chooser = cx.new(Chooser::new);
        let subscriptions = vec![
            // A pick is pinned after the pins there are; either way the
            // suggester goes and the "+" has the keyboard again, as in
            // Obsidian (`s03`).
            cx.subscribe(&pin_chooser, |this, _, event: &ChooserEvent, cx| {
                if !this.adding_pin {
                    return;
                }
                this.adding_pin = false;
                this.kb = Some(Stop::Pin(PinFocus::Add));
                if let ChooserEvent::Chosen(id) = event {
                    let id = id.clone();
                    this.edit_pins(cx, |config| config.pin(&id));
                }
                cx.notify();
            }),
            // Enter takes the highlighted suggestion, as Obsidian's did: the
            // `+ typed` row once nothing else matches, else a folder.
            cx.subscribe(
                &exclusion_input,
                |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => {
                        this.exclusion_selected = 0;
                        cx.notify();
                    }
                    InputEvent::Submit => this.pick_exclusion(this.exclusion_selected, cx),
                    InputEvent::Cancel => this.close_exclusion_form(cx),
                    InputEvent::Up => this.move_exclusion_selection(-1, cx),
                    InputEvent::Down => this.move_exclusion_selection(1, cx),
                },
            ),
            cx.subscribe(
                &file_search,
                |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.refilter_files(cx),
                    InputEvent::Up => this.move_file_selection(-1, cx),
                    InputEvent::Down => this.move_file_selection(1, cx),
                    InputEvent::Submit => {
                        let picked = this.file_pick.as_ref().and_then(|p| {
                            p.shown
                                .get(p.selected)
                                .map(|(ix, _)| p.choices[*ix].1.clone())
                        });
                        // Enter with nothing listed does nothing; the list stays.
                        if let Some(path) = picked {
                            this.pick_file(&path, cx);
                        }
                    }
                    InputEvent::Cancel => this.close_file_pick(cx),
                },
            ),
            cx.subscribe(&confirm, |this, _, event: &PromptEvent, cx| {
                if !this.confirming {
                    return;
                }
                this.confirming = false;
                #[cfg(feature = "plugins")]
                if let Some(asked) = this.asked_restricted.take() {
                    if let PromptEvent::Submit(_) = event {
                        this.agreed(asked, cx);
                    }
                    cx.notify();
                    return;
                }
                if let PromptEvent::Submit(_) = event {
                    cx.emit(SettingsEvent::ClearSnapshots);
                }
                cx.notify();
            }),
            cx.subscribe(
                &snippet_search,
                |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => cx.notify(),
                    InputEvent::Cancel => this.close_page(cx),
                    _ => {}
                },
            ),
            // Enter in the box picks nothing: Obsidian's did not either
            // (step s03); a family is added by clicking its row.
            cx.subscribe(
                &font_search,
                |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => cx.notify(),
                    InputEvent::Cancel => this.close_page(cx),
                    _ => {}
                },
            ),
            cx.subscribe(
                &hotkey_search,
                |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.refresh_hotkeys(cx),
                    InputEvent::Cancel => cx.emit(SettingsEvent::Close),
                    _ => {}
                },
            ),
            // One field serves whichever text row is open, since the rows
            // themselves are rebuilt from the vault on every render.
            cx.subscribe(&field, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Submit => this.commit_field(cx),
                InputEvent::Cancel => {
                    this.editing = None;
                    this.plugin_editing = None;
                    cx.notify();
                }
                _ => {}
            }),
        ];
        let mut view = SettingsView {
            focus_handle: cx.focus_handle(),
            state: None,
            tab: Tab::General,
            page: None,
            css: CssFolders::default(),
            snippet_search,
            font_search,
            font_scroll: UniformListScrollHandle::new(),
            app_icon: AppIcon::read(),
            hotkey_search,
            hotkey_filter: HotkeyFilter::All,
            all_commands: Vec::new(),
            hotkey_rows: Vec::new(),
            hotkey_scroll: UniformListScrollHandle::new(),
            file_search,
            file_scroll: UniformListScrollHandle::new(),
            file_pick: None,
            items_scroll: ScrollHandle::new(),
            capturing: None,
            menu: None,
            picker: None,
            corners: WindowCorners::default(),
            editing: None,
            local_pick: None,
            field,
            confirm,
            confirming: false,
            checking_updates: [false; UpdateTarget::COUNT],
            update_tasks: [None, None, None],
            #[cfg(feature = "plugins")]
            asked_restricted: None,
            exclusion_input,
            adding_exclusion: false,
            exclusion_selected: 0,
            pin_chooser,
            adding_pin: false,
            kb: None,
            menu_at: None,
            pin_drag: None,
            ribbon_drag: None,
            ribbon_hidden: None,
            plugin_tabs: Vec::new(),
            plugin_open: None,
            plugin_editing: None,
            embedded: false,
            _subscriptions: subscriptions,
        };
        view.load_commands(cx);
        view
    }

    fn load_commands(&mut self, cx: &mut Context<Self>) {
        let registry = cx.global::<Commands>().0.clone();
        let mut commands: Vec<Command> = registry
            .iter()
            .filter(|c| c.is_named() || c.custom)
            .cloned()
            .collect();
        commands.sort_by_key(|c| c.name.to_lowercase());
        self.all_commands = commands;
        self.refresh_hotkeys(cx);
    }

    pub fn set_state(&mut self, state: Arc<VaultState>, cx: &mut Context<Self>) {
        self.css = CssFolders::read(&state);
        // Another vault: the question was not about this one.
        #[cfg(feature = "plugins")]
        if (self.asked_restricted.as_ref()).is_some_and(|asked| asked.root != state.root) {
            self.asked_restricted = None;
            self.confirming = false;
        }
        self.state = Some(state);
        self.load_commands(cx);
        cx.notify();
    }

    /// Whether the next [`Self::open`] draws the panel as the vault
    /// window's modal or as the content of a Settings window.
    pub fn set_embedded(&mut self, embedded: bool) {
        self.embedded = embedded;
    }

    /// `left-ribbon.hiddenItems` as the workspace's layout now holds it.
    pub fn set_ribbon_hidden(
        &mut self,
        items: Option<serde_json::Map<String, Value>>,
        cx: &mut Context<Self>,
    ) {
        self.ribbon_hidden = items;
        cx.notify();
    }

    /// The Ribbon menu configuration page's two lists: the buttons on the
    /// ribbon and the "Other ribbon items", each in ribbon order.
    /// The enabled community plugins' tabs as they stand, sorted by name
    /// as the navigation lists them. A tab that is open and no longer among
    /// them -- its plugin was turned off, or shows no rows now -- gives way
    /// to Community plugins.
    pub fn set_plugin_tabs(&mut self, mut tabs: Vec<PluginTab>, cx: &mut Context<Self>) {
        tabs.sort_by_key(|tab| (tab.name.to_lowercase(), tab.plugin));
        self.plugin_tabs = tabs;
        self.settle_tab();
        cx.notify();
    }

    /// One plugin's tab as it stands after a change to one of its settings,
    /// or `None` when it shows no rows any more.
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    pub fn set_plugin_tab(&mut self, plugin: &str, tab: Option<PluginTab>, cx: &mut Context<Self>) {
        let mut tabs = std::mem::take(&mut self.plugin_tabs);
        tabs.retain(|old| old.plugin != plugin);
        tabs.extend(tab);
        self.set_plugin_tabs(tabs, cx);
    }

    /// Leaves a community plugin's tab that is not there for Community
    /// plugins, with whatever was open on it.
    fn settle_tab(&mut self) {
        if let Tab::Community(id) = self.tab {
            if self.plugin_tab(id).is_none() {
                self.tab = Tab::CommunityPlugins;
                self.plugin_editing = None;
                if self.editing.is_some_and(|field| field.same(&PLUGIN_FIELD)) {
                    self.editing = None;
                }
            }
        }
    }

    fn plugin_tab(&self, plugin: &str) -> Option<&PluginTab> {
        self.plugin_tabs.iter().find(|tab| tab.plugin == plugin)
    }

    /// The name on a tab and over its rows: a community plugin's is its
    /// manifest's.
    fn tab_title(&self, tab: Tab) -> SharedString {
        match tab {
            Tab::Community(id) => match self.plugin_tab(id) {
                Some(tab) => tab.name.clone().into(),
                None => id.into(),
            },
            tab => tab.name().into(),
        }
    }

    fn ribbon_lists(&self) -> (Vec<crate::ribbon::Item>, Vec<crate::ribbon::Item>) {
        let state = self.state.as_ref();
        crate::ribbon::page(self.ribbon_hidden.as_ref(), |plugin| {
            state.is_some_and(|s| plugin_enabled(s, plugin))
        })
    }

    /// The buttons on the ribbon in the order the page draws them: the
    /// layout's, and while a handle is held the order letting go would
    /// leave. Obsidian 1.15.1 moved the rows under the pointer as it went,
    /// the held row an empty place among them (`drag-ghost-hidden`), its
    /// name under the pointer (`drag-reorder-ghost`)
    /// (`2026-12-26-graph-screenshot-ribbon-drag.json`, `s03` `midDrag`).
    fn shown_ribbon(&self) -> Vec<crate::ribbon::Item> {
        let on = self.ribbon_lists().0;
        match self.ribbon_drag {
            Some((plugin, index)) => {
                let rows: Vec<(String, crate::ribbon::Item)> =
                    on.into_iter().map(|i| (i.plugin.to_string(), i)).collect();
                pin_shuffled(&rows, plugin, index)
                    .into_iter()
                    .map(|(_, i)| i)
                    .collect()
            }
            None => on,
        }
    }

    /// The held ribbon handle let go: the button takes the place of the row
    /// it was over. The page takes the new order at once, and the workspace
    /// writes it ([`SettingsEvent::RibbonMove`]) and hands the map back.
    fn drop_ribbon(&mut self, cx: &mut Context<Self>) {
        let Some((plugin, _)) = self.ribbon_drag else {
            return;
        };
        let shown = self.shown_ribbon();
        self.ribbon_drag = None;
        let Some(at) = shown.iter().position(|i| i.plugin == plugin) else {
            cx.notify();
            return;
        };
        let before = shown.get(at + 1).map(|i| i.plugin);
        let (Some(item), on) = (crate::ribbon::by_plugin(plugin), self.ribbon_lists().0) else {
            return;
        };
        let mut layout = json!({
            "left-ribbon": { "hiddenItems": self.ribbon_hidden.clone().unwrap_or_default() }
        });
        let moved = crate::ribbon::move_before(
            &mut layout,
            item,
            before.and_then(crate::ribbon::by_plugin),
            &on,
        );
        if moved {
            self.ribbon_hidden = crate::ribbon::hidden_items(Some(&layout)).cloned();
            cx.emit(SettingsEvent::RibbonMove { plugin, before });
        }
        cx.notify();
    }

    /// Re-reads `themes/` and `snippets/`, which the CSS snippets page's
    /// reload button does and which every way into the modal does too: a
    /// file added or deleted outside the app shows up on the next one.
    fn reload_css_folders(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.state.clone() {
            self.css = CssFolders::read(&state);
        }
        cx.notify();
    }

    /// Opens a navigable row's page.
    fn open_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_field(cx);
        self.menu = None;
        self.reload_css_folders(cx);
        self.snippet_search
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.font_search
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.font_scroll = UniformListScrollHandle::new();
        self.adding_exclusion = false;
        self.page = Some(page);
        // Opened from the keyboard, the page's back chevron has it next.
        if self.kb.is_some() {
            self.kb = Some(Stop::Back);
        }
        self.focus_tab(window, cx);
        cx.notify();
    }

    /// Back out of a page to the tab's own rows. With the keyboard in use,
    /// it goes back to the row that opened the page.
    fn close_page(&mut self, cx: &mut Context<Self>) {
        if let (Some(page), Some(_)) = (self.page.take(), &self.kb) {
            let items = self.items(self.tab);
            self.kb = items
                .iter()
                .zip(rows_called_the_same(&items))
                .find_map(|(item, nth)| {
                    let part = if item.page == Some(page) {
                        Part::Main
                    } else if item.cog == Some(page) {
                        Part::Cog
                    } else {
                        return None;
                    };
                    Some(Stop::Row {
                        name: item.name.clone(),
                        nth,
                        part,
                    })
                })
                .or(Some(Stop::Nav));
        }
        self.page = None;
        cx.notify();
    }

    /// Shows the modal on `tab` and takes focus so Escape closes it.
    pub fn open(&mut self, tab: Option<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = tab {
            self.tab = tab;
        }
        self.settle_tab();
        // The view outlives the modal, so a dropdown or a text field left
        // open by the last session would come back expanded. Every way out
        // of the modal commits the field first, so there is nothing to write
        // here, only state to drop.
        self.menu = None;
        self.editing = None;
        self.plugin_editing = None;
        self.capturing = None;
        // A page left open by the last session would come back instead of
        // the tab it belongs to.
        self.page = None;
        self.adding_exclusion = false;
        self.adding_pin = false;
        // Nor a question the last session was closed over: it would be up
        // with nothing holding the keyboard, about how things were then.
        self.confirming = false;
        #[cfg(feature = "plugins")]
        {
            self.asked_restricted = None;
            if let Some(state) = &self.state {
                state.refresh_installed();
            }
        }
        self.kb = None;
        self.menu_at = None;
        self.pin_drag = None;
        self.ribbon_drag = None;
        // A filter typed last time would otherwise be what the next thing
        // typed appends to.
        self.hotkey_search
            .update(cx, |input, cx| input.set_text("", cx));
        self.snippet_search
            .update(cx, |input, cx| input.set_text("", cx));
        self.font_search
            .update(cx, |input, cx| input.set_text("", cx));
        // A theme or a snippet added since the modal was last open, and the
        // icon another window may have chosen; "Relaunch" stays once shown.
        self.reload_css_folders(cx);
        let changed = self.app_icon.changed;
        self.app_icon = AppIcon::read();
        self.app_icon.changed = changed;
        self.focus_tab(window, cx);
        cx.notify();
    }

    /// Which tab is open and what it has in hand, for the control socket's
    /// state dump. A dropdown and a text field are reported by the config key
    /// they write, which is how the view itself identifies them.
    pub fn describe(&self, rows: usize, cx: &App) -> Value {
        let listed = self.described_rows(rows, cx);
        let total = self.row_count();
        // A font page: what it lists, so a driver can check a pick landed.
        let font_page = match (self.page, self.state.as_ref()) {
            (Some(Page::Font(slot)), Some(state)) => {
                let applied = slot.read(&state.appearance());
                let query = self.font_search.read(cx).text().to_string();
                let (typed, offered) = font_choices(fonts::installed(), &applied, &query);
                json!({
                    "applied": applied,
                    "search": query,
                    "typed": typed,
                    "offered": offered.iter().take(rows).collect::<Vec<_>>(),
                    "offered_total": offered.len(),
                })
            }
            _ => Value::Null,
        };
        // The ribbon page: its two lists by name, as drawn, and a held handle.
        let ribbon_page = if self.page == Some(Page::RibbonMenu) {
            let (on, other) = (self.shown_ribbon(), self.ribbon_lists().1);
            let names = |v: &[crate::ribbon::Item]| v.iter().map(|i| i.label).collect::<Vec<_>>();
            json!({
                "ribbon": names(&on),
                "other": names(&other),
                "dragging": self.ribbon_drag.map(|(plugin, over)| json!({ "plugin": plugin, "over": over })),
            })
        } else {
            Value::Null
        };
        // The Command palette tab: the pinned rows with their ids, what the
        // keyboard is on, and the "Add a command..." suggester while it is up.
        let pins = if self.tab == PINS_TAB && self.page.is_none() {
            let listed = self.shown_pin_rows();
            json!({
                "icons": listed.iter().map(|(id, _)| self.pin_icon(id)).collect::<Vec<_>>(),
                "dragging": self.pin_drag.as_ref().map(|(id, index)| json!({ "id": id, "over": index })),
                "rows": listed.iter().map(|(_, name)| name.as_ref()).collect::<Vec<_>>(),
                "ids": listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
                "focus": match &self.pin_focus() {
                    None => Value::Null,
                    Some(PinFocus::Add) => json!("add"),
                    Some(PinFocus::Row(id)) => json!(format!("row {id}")),
                    Some(PinFocus::Delete(id)) => json!(format!("delete {id}")),
                },
                "adding": self.adding_pin.then(|| self.pin_chooser.read(cx).describe(rows, cx)),
            })
        } else {
            Value::Null
        };
        json!({
            "tab": self.tab.id(),
            "keyboard": self.kb.as_ref().map(|stop| self.describe_stop(stop)),
            "page": self.page.map(Page::title),
            "font_page": font_page,
            "ribbon_page": ribbon_page,
            "pins": pins,
            "menu": self.menu,
            "menu_at": self.menu.and(self.menu_at),
            "editing": self.editing.map(|field| field.key),
            "hotkey_search": self.hotkey_search.read(cx).text(),
            "capturing": self.capturing,
            "confirm": self.confirming.then(|| self.confirm.read(cx).describe(0, cx)),
            "rows": listed,
            "rows_total": (total > rows).then_some(total),
        })
    }

    /// How many rows the open tab has, listed or not.
    fn row_count(&self) -> usize {
        match self.tab {
            Tab::Hotkeys => self.hotkey_rows.len(),
            tab => self.items(tab).len(),
        }
    }

    /// The open tab's rows, for the control socket's state dump: what each
    /// one is called, what kind of control it carries and where that
    /// control stands, and the tag saying how far Scoria gets with it.
    ///
    /// The Hotkeys tab is built from the command registry rather than from
    /// `items`, so it reports commands: the id, the label and the chords
    /// bound to it, `custom` when they came from `hotkeys.json`.
    fn described_rows(&self, rows: usize, _cx: &App) -> Vec<Value> {
        if self.tab == Tab::Hotkeys {
            return self
                .hotkey_rows
                .iter()
                .take(rows)
                .filter_map(|ix| self.all_commands.get(*ix))
                .map(|c| {
                    json!({
                        "kind": "command",
                        "id": c.id,
                        "name": c.name,
                        "hotkeys": c.hotkeys.iter().map(hotkey_label).collect::<Vec<_>>(),
                        "custom": c.custom,
                    })
                })
                .collect();
        }
        self.items(self.tab)
            .into_iter()
            .take(rows)
            .map(|item| {
                let (control, value) = match &item.control {
                    Control::None => ("none", Value::Null),
                    Control::Toggle(on) => ("toggle", json!(on)),
                    Control::Dropdown(v) => ("dropdown", json!(v.as_ref())),
                    Control::Text(v) => ("text", json!(v.as_ref())),
                    Control::Slider(v) => ("slider", json!(v.as_ref())),
                    Control::Button(v) => ("button", json!(v.as_ref())),
                    Control::Color(v) => ("color", json!(v.as_ref())),
                    Control::Navigable(v) => ("navigable", json!(v.as_ref())),
                    Control::AppIcon(v) => ("app_icon", json!(v.as_ref())),
                    Control::Languages => ("languages", Value::Null),
                    Control::File { value, .. } => ("file", json!(value.as_ref())),
                };
                json!({
                    "kind": if item.heading { "heading" } else { "setting" },
                    "name": item.name.as_ref(),
                    "desc": item.desc.as_ref(),
                    "control": control,
                    "value": value,
                    "tag": item.honored.tag(),
                })
            })
            .collect()
    }

    fn focus_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The Hotkeys tab gives its filter the keyboard, unless the ring is
        // on another of its stops, whose Space and Enter the filter would
        // take for typing.
        let ring_elsewhere = self
            .kb
            .as_ref()
            .is_some_and(|stop| *stop != Stop::HotkeySearch);
        if self.tab == Tab::Hotkeys && self.page.is_none() && !ring_elsewhere {
            window.focus(&self.hotkey_search.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn select_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        // A row that is no longer on screen cannot be committed or closed by
        // the user, so leaving the tab is one of the moments that writes.
        self.dismiss_open_controls(cx);
        self.tab = tab;
        // A section chosen from the keyboard keeps it in the section list.
        self.kb = self.kb.as_ref().map(|_| Stop::Nav);
        self.items_scroll.set_offset(point(px(0.), px(0.)));
        // A page belongs to the tab that opened it.
        self.page = None;
        self.focus_tab(window, cx);
        cx.notify();
    }

    fn close_action(&mut self, _: &Close, window: &mut Window, cx: &mut Context<Self>) {
        // Escape in the "Add a command..." suggester closes that alone.
        if self.adding_pin {
            self.adding_pin = false;
            self.kb = Some(Stop::Pin(PinFocus::Add));
            self.focus_tab(window, cx);
            cx.notify();
            return;
        }
        if self.adding_exclusion {
            self.close_exclusion_form(cx);
            self.focus_tab(window, cx);
            return;
        }
        match escape_closes(
            self.capturing.is_some(),
            self.menu.is_some(),
            self.page.is_some(),
        ) {
            // Escape while a chord is being captured backs out of the
            // capture, not the modal.
            Escape::Capture => {
                self.capturing = None;
                self.focus_tab(window, cx);
                cx.notify();
            }
            // The keyboard stays on the dropdown the list was open under.
            Escape::Popover => {
                self.menu = None;
                self.menu_at = None;
                cx.notify();
            }
            Escape::Page => {
                self.dismiss_open_controls(cx);
                self.close_page(cx);
                self.focus_tab(window, cx);
            }
            Escape::Modal => {
                self.dismiss_open_controls(cx);
                cx.emit(SettingsEvent::Close);
            }
        }
    }

    /// Closes the window from its frame, where the panel's own key handler
    /// is out of reach: an open field is written first, as every other way
    /// out writes it.
    /// A button with something behind it, after the open field is written.
    fn press_button(&mut self, action: ButtonAction, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_field(cx);
        match action {
            ButtonAction::CheckUpdates(target) => self.start_update_check(target, cx),
            ButtonAction::ViewSnapshots => cx.emit(SettingsEvent::ViewSnapshots),
            ButtonAction::ClearSnapshots => {
                self.confirming = true;
                self.confirm
                    .update(cx, |p, cx| p.open(clear_history_question(), window, cx));
                cx.notify();
            }
            #[cfg(feature = "plugins")]
            ButtonAction::ExitRestrictedMode => {
                let Some(state) = self.state.clone() else {
                    return;
                };
                let asked = Asked::now(&state);
                let question = exit_restricted_question(&asked, false);
                self.confirming = true;
                self.asked_restricted = Some(asked);
                self.confirm
                    .update(cx, |p, cx| p.open(question, window, cx));
                cx.notify();
            }
            #[cfg(feature = "plugins")]
            ButtonAction::RestrictedMode => {
                if let Some(state) = &self.state {
                    let root = state.root.clone();
                    cx.emit(SettingsEvent::RestrictedMode { root, agreed: None });
                }
            }
        }
    }

    /// Starts the loading indicator for a "Check for updates" button.
    ///
    /// Scoria does not yet have an update-checking backend for the app,
    /// themes, or plugins, so this currently clears itself after a short
    /// feedback delay without making network requests or fabricating a result.
    fn start_update_check(&mut self, target: UpdateTarget, cx: &mut Context<Self>) {
        let ix = target.index();
        if self.checking_updates[ix] {
            return;
        }
        self.checking_updates[ix] = true;
        cx.notify();
        self.update_tasks[ix] = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(UPDATE_CHECK_FEEDBACK_DURATION)
                .await;
            this.update(cx, |view, cx| view.finish_update_check(target, cx))
                .ok();
        }));
    }

    fn finish_update_check(&mut self, target: UpdateTarget, cx: &mut Context<Self>) {
        let ix = target.index();
        self.checking_updates[ix] = false;
        self.update_tasks[ix] = None;
        cx.notify();
    }

    /// "Turn on community plugins", about `asked`. If the vault is no longer
    /// that -- a sync brought another manifest, a component or an entry of
    /// the list while the question was up -- it is asked again; else what
    /// starts is what was read when it was asked.
    #[cfg(feature = "plugins")]
    fn agreed(&mut self, asked: Asked, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let now = Asked::now(&state);
        if asked.same(&now) {
            cx.emit(SettingsEvent::RestrictedMode {
                root: asked.root,
                agreed: Some(asked.enabled),
            });
            return;
        }
        let question = exit_restricted_question(&now, true);
        self.confirming = true;
        self.asked_restricted = Some(now);
        self.confirm.update(cx, |p, cx| p.ask_instead(question, cx));
    }

    /// The switch was thrown and the page has its other rows: the keyboard,
    /// if it was on the button that threw it, is on the one that throws it
    /// back.
    #[cfg(feature = "plugins")]
    pub fn restricted_mode_changed(&mut self, cx: &mut Context<Self>) {
        let restricted =
            (self.state.as_ref()).is_some_and(|s| !s.restricted_mode().allows_plugins());
        let (from, to) = if restricted {
            (RESTRICTED_MODE_ROW, ALLOW_PLUGINS_ROW)
        } else {
            (ALLOW_PLUGINS_ROW, RESTRICTED_MODE_ROW)
        };
        if let Some(Stop::Row { name, .. }) = &mut self.kb {
            if self.tab == Tab::CommunityPlugins && name.as_ref() == from {
                *name = to.into();
            }
        }
        cx.notify();
    }

    // ----- the Command palette tab's pinned commands --------------------------

    /// The tab's rows: the pinned commands that are registered, id and name.
    fn pin_rows(&self) -> Vec<(String, SharedString)> {
        match self.state.as_ref() {
            Some(state) => pinned_rows(&state.palette().pinned, &self.all_commands),
            None => Vec::new(),
        }
    }

    /// The rows in the order they are drawn: the file's, and while a handle
    /// is held the order letting go would leave ([`pin_shuffled`]).
    fn shown_pin_rows(&self) -> Vec<(String, SharedString)> {
        let rows = self.pin_rows();
        match &self.pin_drag {
            Some((id, index)) => pin_shuffled(&rows, id, *index),
            None => rows,
        }
    }

    /// The bundled icon a pinned command's row draws
    /// ([`crate::assets::command_icon`]).
    fn pin_icon(&self, id: &str) -> Option<&'static str> {
        let command = self.all_commands.iter().find(|c| c.id == id)?;
        crate::assets::command_icon(command.icon)
    }

    /// The held handle let go, wherever the pointer was: its pin takes the
    /// place of the row it was over.
    fn drop_pin(&mut self, cx: &mut Context<Self>) {
        let Some((id, index)) = self.pin_drag.take() else {
            return;
        };
        let rows = self.pin_rows();
        if let Some((onto, _)) = rows.get(index) {
            let onto = onto.clone();
            self.edit_pins(cx, |config| config.move_pin(&id, &onto));
        }
        cx.notify();
    }

    /// Reads `command-palette.json` as it stands, lets `edit` change the
    /// pins, and asks the workspace to write it when `edit` says it did
    /// ([`pin_edit`]). Obsidian wrote the file within a tenth of a second
    /// of every add, Delete and drop (`s03`). A file that cannot be read is
    /// left as it is and a notice says so.
    fn edit_pins(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut CommandPaletteConfig) -> bool,
    ) {
        let Some(state) = self.state.clone() else {
            return;
        };
        match pin_edit(&state, edit) {
            Ok(Some(change)) => cx.emit(SettingsEvent::Changed(Box::new(change))),
            Ok(None) => {}
            Err(message) => cx.emit(SettingsEvent::Report(message)),
        }
        cx.notify();
    }

    /// The heading's "+": the suggester over every command not pinned yet,
    /// its field empty and focused.
    fn open_pin_chooser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        self.dismiss_open_controls(cx);
        let pinned = state.palette().pinned.clone();
        let registry = cx.global::<Commands>().0.clone();
        let rows = pin_candidates(registry.iter(), &pinned);
        self.adding_pin = true;
        self.pin_chooser.update(cx, |chooser, cx| {
            chooser.open(
                rows,
                "Select a command...",
                "No commands found.",
                window,
                cx,
            )
        });
        cx.notify();
    }

    /// What the keyboard is on in the Command palette tab, if it is there.
    fn pin_focus(&self) -> Option<PinFocus> {
        match &self.kb {
            Some(Stop::Pin(focus)) => Some(focus.clone()),
            _ => None,
        }
    }

    /// The keys of the Command palette tab but Tab, as Obsidian 1.15.1
    /// answered them (`s06`, `s09`): on a row, Down and Up go to the next
    /// row, Alt+Down and Alt+Up move the row itself and keep the keyboard
    /// on it, and Enter goes to its Delete; Enter and Space press the "+"
    /// or a Delete. Tab and Shift+Tab walk the "+", the rows and their
    /// Deletes among the rest of [`Self::stops`]. Whether the key was one
    /// of them.
    fn pin_key(
        &mut self,
        focus: PinFocus,
        key: &str,
        m: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let plain = !m.control && !m.alt && !m.shift && !m.platform;
        let alt_only = m.alt && !m.control && !m.shift && !m.platform;
        let ids: Vec<String> = self.pin_rows().into_iter().map(|(id, _)| id).collect();
        match (key, focus) {
            (key @ ("down" | "up"), PinFocus::Row(id)) if plain || alt_only => {
                let step = if key == "down" { 1 } else { -1 };
                if let Some(other) = pin_neighbour(&ids, &id, step) {
                    if alt_only {
                        self.edit_pins(cx, |config| config.move_pin(&id, &other));
                    } else {
                        self.kb = Some(Stop::Pin(PinFocus::Row(other)));
                    }
                }
            }
            ("enter", PinFocus::Row(id)) if plain => {
                self.kb = Some(Stop::Pin(PinFocus::Delete(id)));
            }
            ("enter" | "space", PinFocus::Delete(id)) if plain => {
                // The row has gone; the ring waits on the "+".
                self.kb = Some(Stop::Pin(PinFocus::Add));
                self.edit_pins(cx, |config| config.unpin(&id));
            }
            ("enter" | "space", PinFocus::Add) if plain => {
                self.open_pin_chooser(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The Command palette tab as Obsidian 1.15.1 draws it
    /// (`2026-12-25-command-palette-pins.json`): the heading "Pinned
    /// commands" with a `lucide-plus` "Add a command..." at its end, then a
    /// row per pinned command with a `lucide-x` "Delete" and a `lucide-menu`
    /// "Drag to rearrange" handle, or "No commands found.". Each row starts
    /// with its command's icon ([`crate::assets::command_icon`]). While a
    /// handle is held the rows are drawn in the order letting go would
    /// leave, the held row an empty place among them and the command's name
    /// under the pointer; let go anywhere, the pin takes the place of the
    /// row the pointer is level with, the first from above the rows and the
    /// last from below ([`pin_drop_index`]).
    fn render_pins(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let t = &theme.tokens;
        // The button came up, over the rows or anywhere else in the window:
        // the drag is over and nothing else says so. The rows stay in the
        // order shown until the move is written.
        if self.pin_drag.is_some() && !cx.has_active_drag() {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| this.drop_pin(cx));
            });
        }
        let held = self
            .pin_drag
            .as_ref()
            .filter(|_| cx.has_active_drag())
            .map(|(id, _)| id.clone());
        let rows = self.shown_pin_rows();
        let count = rows.len();
        let focus = self.pin_focus();
        let hover = t.background_modifier_hover;
        let ring = t.interactive_accent;
        let control = |id: SharedString, icon: &'static str, label: &'static str, focused: bool| {
            div()
                .id(id)
                .a11y_button(label)
                .a11y_keyboard(focused)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_sm()
                .border_1()
                .border_color(if focused {
                    ring
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover))
                .tooltip(crate::canvas::menu::tooltip(label))
                .child(crate::assets::icon(icon, 16., t.icon_color))
        };
        let add = control(
            "settings-pins-add".into(),
            "plus",
            "Add a command...",
            focus == Some(PinFocus::Add),
        )
        .cursor_pointer()
        .on_click(cx.listener(|this, _, window, cx| {
            cx.stop_propagation();
            if this.click_dismissed_a_popover(cx) {
                return;
            }
            this.open_pin_chooser(window, cx);
        }));
        let heading = div()
            .id("settings-pins-heading")
            .a11y_heading("Pinned commands", 2)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pt_5()
            .pb_1()
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text_normal)
                    .child("Pinned commands"),
            )
            .child(add);
        let mut list = div()
            .id("settings-pins")
            .overflow_y_scroll()
            .track_scroll(&self.items_scroll)
            .size_full()
            .flex()
            .flex_col()
            .child(heading);
        if rows.is_empty() {
            // `.setting-item.mod-empty-state`.
            list = list.child(
                div()
                    .py(px(10.))
                    .border_t_1()
                    .border_color(t.background_modifier_border)
                    .text_size(px(14.))
                    .text_color(t.text_normal)
                    .child("No commands found."),
            );
        }
        // The rows alone, so that their box is what a held handle is
        // measured against.
        let mut pins = div()
            .id("settings-pin-rows")
            .a11y_list(count)
            .flex()
            .flex_col()
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<PinMove>, _, cx| {
                    let over = pin_drop_index(
                        f32::from(event.event.position.y),
                        f32::from(event.bounds.top()),
                        f32::from(event.bounds.size.height),
                        count,
                    );
                    let next = Some((event.drag(cx).id.clone(), over));
                    if this.pin_drag != next {
                        this.pin_drag = next;
                        cx.notify();
                    }
                }),
            );
        for (ix, (id, name)) in rows.iter().enumerate() {
            let is_held = held.as_deref() == Some(id.as_str());
            let icon = self.pin_icon(id);
            let row_focused = focus == Some(PinFocus::Row(id.clone()));
            let delete_focused = focus == Some(PinFocus::Delete(id.clone()));
            let drag = PinMove {
                id: id.clone(),
                name: name.clone(),
            };
            let (click_id, delete_id) = (id.clone(), id.clone());
            let delete = control(
                SharedString::from(format!("settings-pin-delete-{ix}")),
                "x",
                "Delete",
                delete_focused,
            )
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if this.click_dismissed_a_popover(cx) {
                    return;
                }
                let id = delete_id.clone();
                this.kb = None;
                this.edit_pins(cx, |config| config.unpin(&id));
            }));
            let handle = control(
                SharedString::from(format!("settings-pin-drag-{ix}")),
                "menu",
                "Drag to rearrange",
                false,
            )
            .cursor_grab()
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()));
            pins = pins.child(
                div()
                    .id(("settings-pin", ix))
                    .a11y_list_item(name.clone(), (ix + 1, count))
                    .a11y_keyboard(row_focused)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py(px(6.))
                    .px(px(4.))
                    .border_1()
                    .border_color(if row_focused {
                        ring
                    } else {
                        gpui::transparent_black()
                    })
                    .rounded_sm()
                    // The held row is an empty place among the others
                    // (`drag-ghost-hidden`): its name is under the pointer.
                    .when(is_held, |d| d.invisible())
                    // A click on the row gives it the keyboard, as a click
                    // on Obsidian's `tabindex="-1"` row does.
                    .a11y_on_click(cx.listener(move |this, _, window, cx| {
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.kb = Some(Stop::Pin(PinFocus::Row(click_id.clone())));
                        this.focus_tab(window, cx);
                        cx.notify();
                    }))
                    // `.setting-item-icon`: a 16 px box before the name,
                    // empty for an icon the app does not bundle.
                    .child(
                        div()
                            .size(px(16.))
                            .flex_shrink_0()
                            .when_some(icon, |d, icon| {
                                d.child(crate::assets::icon(icon, 16., t.text_muted))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(14.))
                            .text_color(t.text_normal)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(delete)
                            .child(handle),
                    ),
            );
        }
        list.child(pins)
    }

    // ----- the file suggester ------------------------------------------------

    /// Opens a template row's list: every file it offers, the search box
    /// empty and focused, the first row selected (2026-11-15, s05).
    fn open_file_pick(
        &mut self,
        field: TextField,
        any: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_field(cx);
        let Some(state) = self.state.clone() else {
            return;
        };
        let choices = file_choices(&state, any);
        let shown = filter_choices(&choices, "");
        self.file_pick = Some(FilePick {
            field,
            choices,
            shown,
            selected: 0,
        });
        self.menu = Some(field.key);
        self.file_search
            .update(cx, |input, cx| input.set_text("", cx));
        self.file_scroll.scroll_to_item(0, ScrollStrategy::Top);
        window.focus(&self.file_search.focus_handle(cx), cx);
        cx.notify();
    }

    fn refilter_files(&mut self, cx: &mut Context<Self>) {
        let query = self.file_search.read(cx).text().to_string();
        if let Some(pick) = &mut self.file_pick {
            pick.shown = filter_choices(&pick.choices, &query);
            pick.selected = 0;
            self.file_scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// Up and Down walk the rows and stop at either end.
    fn move_file_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(pick) = &mut self.file_pick {
            if pick.shown.is_empty() {
                return;
            }
            let last = pick.shown.len() - 1;
            pick.selected = pick.selected.saturating_add_signed(step).min(last);
            self.file_scroll
                .scroll_to_item(pick.selected, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// Writes the path picked, `.md` and all, and closes the list.
    fn pick_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(pick) = self.file_pick.take() else {
            return;
        };
        self.menu = None;
        if let Some(state) = self.state.clone() {
            if (pick.field.read)(&state) != path {
                cx.emit(SettingsEvent::Changed(Box::new((pick.field.write)(
                    &state, path,
                ))));
            }
        }
        cx.notify();
    }

    /// The row's ×: writes `""`, which Obsidian keeps as the key's value.
    fn clear_file(&mut self, field: TextField, cx: &mut Context<Self>) {
        self.commit_field(cx);
        self.menu = None;
        self.file_pick = None;
        if let Some(state) = self.state.clone() {
            if !(field.read)(&state).is_empty() {
                cx.emit(SettingsEvent::Changed(Box::new((field.write)(&state, ""))));
            }
        }
        cx.notify();
    }

    /// Escape or a click elsewhere: the list closes and nothing is written.
    fn close_file_pick(&mut self, cx: &mut Context<Self>) {
        self.file_pick = None;
        if self.menu.is_some() {
            self.menu = None;
        }
        cx.notify();
    }

    /// The suggester's button (`combobox-button mod-file`): the stored path
    /// or the placeholder, `lucide-file-question` before a path no file
    /// has, a `lucide-x` while there is a value, `chevrons-up-down`; and
    /// under it, while open, the "Search..." box over the rows. `ring`: the
    /// keyboard is on it.
    #[allow(clippy::too_many_arguments)]
    fn render_file_field(
        &self,
        item: &Item,
        value: &SharedString,
        any: bool,
        missing: bool,
        ring: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(field) = item.field else {
            return div().into_any_element();
        };
        let open = self.menu == Some(field.key) && self.file_pick.is_some();
        let empty = value.is_empty();
        let button = div()
            .id(SharedString::from(format!("settings-file-{}", field.key)))
            .a11y_combo_box(ComboBox {
                name: item.name.clone(),
                description: item.desc.clone(),
                value: value
                    .strip_suffix(".md")
                    .unwrap_or(value.as_ref())
                    .to_string()
                    .into(),
                expanded: open,
                disabled: false,
            })
            .map(|d| keyboard_ring(d, ring, !open, theme))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .min_w(px(160.))
            .max_w(px(320.))
            .px_2()
            .py(px(3.))
            .rounded_sm()
            .cursor_pointer()
            .bg(theme.tokens.interactive_normal)
            .border_1()
            .border_color(if open {
                theme.tokens.background_modifier_border_focus
            } else {
                theme.tokens.background_modifier_border
            })
            .hover(|s| s.bg(theme.tokens.interactive_hover))
            .text_size(px(12.))
            .when(missing, |d| {
                d.child(crate::assets::icon(
                    "file-question",
                    14.,
                    theme.tokens.text_muted,
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(if empty {
                        theme.tokens.text_faint
                    } else {
                        theme.tokens.text_normal
                    })
                    .child(if empty {
                        SharedString::from(field.placeholder)
                    } else {
                        // A note shows without its `.md`, as the rows do.
                        SharedString::from(
                            value
                                .strip_suffix(".md")
                                .unwrap_or(value.as_ref())
                                .to_string(),
                        )
                    }),
            )
            .when(!empty, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-file-clear-{}",
                            field.key
                        )))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(16.))
                        .rounded_sm()
                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        .child(crate::assets::icon("x", 12., theme.tokens.icon_color))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) {
                                return;
                            }
                            this.clear_file(field, cx)
                        })),
                )
            })
            .child(crate::assets::icon(
                "chevrons-up-down",
                12.,
                theme.tokens.icon_color,
            ))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if this.click_dismissed_a_popover(cx) {
                    this.file_pick = None;
                    return;
                }
                this.open_file_pick(field, any, window, cx)
            }));
        let Some(pick) = self.file_pick.as_ref().filter(|_| open) else {
            return div().relative().child(button).into_any_element();
        };
        let count = pick.shown.len();
        // `.suggestion-container.combobox`: 236 px wide, the list at most
        // 300 px tall with the box, rows 30 px.
        let rows_height = (count as f32 * 30.).min(266.);
        let popover = div()
            .id("settings-file-list")
            .absolute()
            .top(px(30.))
            .right(px(0.))
            .w(px(236.))
            .flex()
            .flex_col()
            .bg(theme.tokens.background_secondary)
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .rounded_md()
            .shadow_lg()
            .p_1()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .pb_1()
                    .child(crate::assets::icon("search", 14., theme.tokens.text_faint))
                    .child(div().flex_1().min_w_0().child(self.file_search.clone())),
            )
            .when(count > 0, |d| {
                d.child(
                    div()
                        .id("settings-file-options")
                        .a11y_list_box(count)
                        .child(
                            uniform_list(
                                "settings-file-rows",
                                count,
                                cx.processor(Self::render_file_rows),
                            )
                            .track_scroll(&self.file_scroll)
                            .h(px(rows_height)),
                        ),
                )
            });
        div()
            .relative()
            .child(button)
            .child(deferred(popover).with_priority(1))
            .into_any_element()
    }

    fn render_file_rows(
        &mut self,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = cx.global::<Theme>().clone();
        let Some(pick) = &self.file_pick else {
            return Vec::new();
        };
        range
            .filter_map(|ix| {
                let (choice, ranges) = pick.shown.get(ix)?;
                let (label, path) = pick.choices.get(*choice)?;
                let highlights: Vec<_> = ranges
                    .iter()
                    .map(|r| {
                        (
                            r.clone(),
                            gpui::HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..Default::default()
                            },
                        )
                    })
                    .collect();
                let path = path.clone();
                Some(
                    div()
                        .id(("settings-file-row", ix))
                        .a11y_option(
                            label.clone(),
                            (ix + 1, pick.shown.len()),
                            ix == pick.selected,
                        )
                        .w_full()
                        .h(px(30.))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_size(px(13.))
                        .text_color(theme.tokens.text_normal)
                        .when(ix == pick.selected, |d| {
                            d.bg(theme.tokens.background_modifier_hover)
                        })
                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        .child(
                            gpui::StyledText::new(SharedString::from(label.clone()))
                                .with_highlights(highlights),
                        )
                        .a11y_on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pick_file(&path, cx)
                        })),
                )
            })
            .collect()
    }

    fn close_from_frame(&mut self, cx: &mut Context<Self>) {
        self.dismiss_open_controls(cx);
        cx.emit(SettingsEvent::Close);
    }

    // ----- hotkeys ----------------------------------------------------------

    /// Waits for the next chord to bind to `id`. The keyboard goes to the
    /// view's own handle so the filter field does not eat it.
    fn start_capture(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.capturing = Some(id);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// A key pressed in the panel: the chord a ⊕ is waiting for, else the
    /// keyboard's own keys ([`Self::keyboard`]).
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.capturing.clone() else {
            if self.keyboard(event, window, cx) {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        };
        cx.stop_propagation();
        // A key held down repeats: the repeat of the key that began the
        // capture (Enter on "Customize this command") is no chord pressed.
        if event.is_held {
            return;
        }
        let Some(hotkey) = hotkey_from_keystroke(&event.keystroke) else {
            return;
        };
        self.capturing = None;
        self.focus_tab(window, cx);
        self.change_hotkeys(
            cx,
            |overrides, command| {
                let list = overrides
                    .entry(command.id.clone())
                    .or_insert_with(|| command.default_hotkeys.clone());
                if !list.contains(&hotkey) {
                    list.push(hotkey);
                }
            },
            &id,
        );
    }

    // ----- the keyboard ------------------------------------------------------

    /// The keys that move the ring and work what it is on, Obsidian's
    /// where [[Specification#Settings]] says what Obsidian does and a
    /// desktop's otherwise:
    ///
    /// - Tab and Shift+Tab go through [`Self::stops`], round from the last
    ///   to the first, leaving an open field (written, as a click away
    ///   writes it) or an open list (shut, nothing chosen) on the way;
    /// - on the section list Up and Down show the section above or below,
    ///   Home and End the first and the last;
    /// - Space flips a toggle; Enter and Space press a button or a row that
    ///   opens a page; Enter opens a field for typing;
    /// - a slider takes Left and Down for a step down, Right and Up for a
    ///   step up, Home and End for its ends;
    /// - Enter, Space or Alt+Down open a dropdown, and with its list open
    ///   Up, Down, Home and End move among the options, Enter, Space or
    ///   Alt+Up choose the one the keyboard is on, and Escape (the `Close`
    ///   action) shuts it and leaves the keyboard on the dropdown.
    ///
    /// Whether the key was one of them.
    fn keyboard(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A suggester or a question over the panel has the keyboard.
        if self.adding_pin || self.confirming || self.adding_exclusion {
            return false;
        }
        let stroke = &event.keystroke;
        let m = &stroke.modifiers;
        // Ctrl and Cmd chords belong to the workspace and the fields.
        if m.control || m.platform || m.function {
            return false;
        }
        let key = stroke.key.as_str();
        let plain = !m.alt && !m.shift;
        // A held key repeats. Only moving repeats: Tab, an open list's
        // arrows and a slider's (and the section list's). A repeated Enter
        // or Space would press, toggle, delete or start a capture again and
        // again. A field with the keyboard takes its own repeats.
        if event.is_held && !held_key_repeats(key, m) {
            return self.focus_handle.is_focused(window) && self.kb.is_some();
        }
        if key == "tab" && !m.alt {
            let from = self.current_stop(window, cx);
            if self.editing.is_some() {
                self.commit_field(cx);
            }
            self.menu = None;
            self.menu_at = None;
            let stops = self.stops(cx);
            self.kb = tab_stop(&stops, from.as_ref(), m.shift);
            self.arrive(window, cx);
            return true;
        }
        // An open dropdown's list.
        if let Some((stop, menu)) = self.open_list() {
            let count = self.menu_len(&menu);
            let at = self
                .menu_at
                .filter(|at| *at < count)
                .unwrap_or_else(|| self.menu_selected(&menu));
            match key {
                "up" if m.alt && !m.shift => self.choose(menu, at, window, cx),
                "up" | "down" | "home" | "end" | "pageup" | "pagedown" if plain => {
                    self.menu_at = Some(menu_move(at, count, key));
                }
                "enter" | "space" if plain => self.choose(menu, at, window, cx),
                _ => return false,
            }
            self.kb = Some(stop);
            return true;
        }
        // A field, a file suggester or the accent picker takes its own keys.
        if self.editing.is_some() || self.menu.is_some() {
            return false;
        }
        match self.kb.clone() {
            Some(stop) => self.act(stop, key, m, window, cx),
            None => false,
        }
    }

    /// Where the keyboard is, counting an open field or list as being on
    /// the control it belongs to, whether a click or a key opened it, and
    /// the Hotkeys filter while it has the keyboard.
    fn current_stop(&self, window: &Window, cx: &App) -> Option<Stop> {
        if self.tab == Tab::Hotkeys
            && self.page.is_none()
            && self.hotkey_search.focus_handle(cx).is_focused(window)
        {
            return Some(Stop::HotkeySearch);
        }
        if self.menu.is_some() || self.editing.is_some() {
            let items = self.shown_items(cx)?;
            let open = items
                .iter()
                .zip(rows_called_the_same(&items))
                .find(|(item, _)| self.is_open(item));
            if let Some((item, nth)) = open {
                return Some(Stop::Row {
                    name: item.name.clone(),
                    nth,
                    part: Part::Main,
                });
            }
        }
        self.kb.clone()
    }

    /// Whether the row's control has its list or its field open.
    fn is_open(&self, item: &Item) -> bool {
        if let Some(cell) = &item.plugin {
            let key = format!("{}-{}", cell.plugin, cell.id);
            let listed =
                self.menu == Some(PLUGIN_MENU) && self.plugin_open.as_deref() == Some(&key);
            let typed = self.editing.is_some_and(|f| f.same(&PLUGIN_FIELD))
                && self
                    .plugin_editing
                    .as_ref()
                    .is_some_and(|(plugin, id, _)| *plugin == cell.plugin && *id == cell.id);
            return listed || typed;
        }
        if let Some(menu) = self.menu {
            let accent = matches!(item.control, Control::Color(_)) && menu == ACCENT_COLOR.key;
            if accent
                || item.typed.is_some_and(|t| t.key == menu)
                || item.picker.as_ref().is_some_and(|p| p.key == menu)
                || item.field.is_some_and(|f| f.key == menu)
            {
                return true;
            }
        }
        self.editing
            .is_some_and(|editing| item.field.is_some_and(|f| f.same(&editing)))
    }

    /// The rows of what is shown, when it is made of rows: a section's,
    /// or the CSS snippets page's.
    fn shown_items(&self, cx: &App) -> Option<Vec<Item>> {
        match self.page {
            Some(Page::CssSnippets) => {
                let query = self.snippet_search.read(cx).text().to_string();
                let state = self.state.as_ref()?;
                Some(Self::snippet_items(state, &self.css, &query))
            }
            Some(_) => None,
            None if self.tab == Tab::Hotkeys => None,
            None if self.tab == PINS_TAB && self.state.is_some() => None,
            None => Some(self.items(self.tab)),
        }
    }

    /// The stops of what is shown, in Tab's order: the section showing in
    /// the list at the left, then a page's back chevron, then what the
    /// section or page holds, left to right and top to bottom.
    fn stops(&self, cx: &App) -> Vec<Stop> {
        let mut stops = vec![Stop::Nav];
        if self.page.is_some() {
            stops.push(Stop::Back);
        }
        if let Some(items) = self.shown_items(cx) {
            for (item, nth) in items.iter().zip(rows_called_the_same(&items)) {
                stops.extend(
                    row_parts(item, self.app_icon.changed)
                        .into_iter()
                        .map(|part| Stop::Row {
                            name: item.name.clone(),
                            nth,
                            part,
                        }),
                );
            }
        } else if self.page.is_none() && self.tab == Tab::Hotkeys {
            stops.push(Stop::HotkeySearch);
            stops.extend(HotkeyFilter::ALL.iter().map(|f| Stop::HotkeyChip(*f)));
            for c in self
                .hotkey_rows
                .iter()
                .filter_map(|ix| self.all_commands.get(*ix))
            {
                stops.extend((0..c.hotkeys.len()).map(|n| Stop::HotkeyDelete(c.id.clone(), n)));
                if c.custom {
                    stops.push(Stop::HotkeyRestore(c.id.clone()));
                }
                stops.push(Stop::HotkeyAdd(c.id.clone()));
            }
        } else if self.page.is_none() && self.tab == PINS_TAB {
            let ids: Vec<String> = self.pin_rows().into_iter().map(|(id, _)| id).collect();
            stops.extend(pin_stops(&ids).into_iter().map(Stop::Pin));
        }
        stops
    }

    /// The part of the row `name` (the `nth` of that title) the ring is
    /// on, if it is on that row.
    fn ring_on(&self, name: &str, nth: usize) -> Option<Part> {
        match &self.kb {
            Some(Stop::Row {
                name: n,
                nth: k,
                part,
            }) if n == name && *k == nth => Some(*part),
            _ => None,
        }
    }

    /// A stop as the control socket's state dump says it: what it is and,
    /// for a row's control, the row's title.
    fn describe_stop(&self, stop: &Stop) -> Value {
        match stop {
            Stop::Nav => json!({ "at": "section", "name": self.tab_title(self.tab).as_ref() }),
            Stop::Back => json!({ "at": "back" }),
            Stop::Row { name, nth, part } => json!({
                "at": match part {
                    Part::Folder => "folder",
                    Part::Cog => "cog",
                    Part::Gear => "options",
                    Part::Restore => "restore",
                    Part::Main => "control",
                    Part::Relaunch => "relaunch",
                },
                "name": name.as_ref(),
                "nth": nth,
            }),
            Stop::Pin(PinFocus::Add) => json!({ "at": "pin add" }),
            Stop::Pin(PinFocus::Row(id)) => json!({ "at": "pin row", "id": id }),
            Stop::Pin(PinFocus::Delete(id)) => json!({ "at": "pin delete", "id": id }),
            Stop::HotkeySearch => json!({ "at": "hotkey filter" }),
            Stop::HotkeyChip(filter) => json!({ "at": "hotkey chip", "name": filter.label() }),
            Stop::HotkeyDelete(id, n) => json!({ "at": "hotkey delete", "id": id, "n": n }),
            Stop::HotkeyRestore(id) => json!({ "at": "hotkey restore", "id": id }),
            Stop::HotkeyAdd(id) => json!({ "at": "hotkey add", "id": id }),
        }
    }

    /// Puts the ring on a stop that is shown when the one it is on has
    /// gone: a Hotkeys stop's row filtered away (the filter has it then), a
    /// pinned row deleted (the "+"), anything else (the section list).
    /// Whether it moved.
    fn settle_ring(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(stop) = self.kb.clone() else {
            return false;
        };
        let Some(near) = ring_settled(&stop, &self.stops(cx)) else {
            return false;
        };
        self.kb = Some(near);
        self.arrive(window, cx);
        cx.notify();
        true
    }

    /// The ring has moved to a new stop: the keyboard goes to the filter
    /// field for the Hotkeys filter and to the panel for every other stop,
    /// and the stop is scrolled into sight.
    fn arrive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.kb == Some(Stop::HotkeySearch) {
            window.focus(&self.hotkey_search.focus_handle(cx), cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        match self.kb.clone() {
            // The CSS snippets page's list has no scroll handle of its own,
            // and is seldom longer than the panel.
            Some(Stop::Row { name, nth, .. }) if self.page.is_none() => {
                if let Some(items) = self.shown_items(cx) {
                    let at = items
                        .iter()
                        .zip(rows_called_the_same(&items))
                        .position(|(item, k)| item.name == name && k == nth);
                    if let Some(at) = at {
                        self.items_scroll.scroll_to_item(at);
                    }
                }
            }
            Some(Stop::HotkeyDelete(id, _) | Stop::HotkeyRestore(id) | Stop::HotkeyAdd(id)) => {
                let at = self
                    .hotkey_rows
                    .iter()
                    .position(|ix| self.all_commands.get(*ix).is_some_and(|c| c.id == id));
                if let Some(at) = at {
                    self.hotkey_scroll
                        .scroll_to_item(at, ScrollStrategy::Center);
                }
            }
            _ => {}
        }
    }

    /// A key on the stop the ring is on. Whether it did something.
    fn act(
        &mut self,
        stop: Stop,
        key: &str,
        m: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A stop that is no longer shown (a Hotkeys row the filter has
        // taken away, a row an option hid) acts on nothing: the ring goes
        // where it can be seen, and the key is spent.
        if self.settle_ring(window, cx) {
            return true;
        }
        let press = !m.alt && !m.shift && matches!(key, "enter" | "space");
        match stop {
            Stop::Nav => {
                if m.alt || m.shift {
                    return false;
                }
                let order = self.nav_order();
                let Some(last) = order.len().checked_sub(1) else {
                    return false;
                };
                let at = order.iter().position(|t| *t == self.tab).unwrap_or(0);
                let to = match key {
                    "up" => at.saturating_sub(1),
                    "down" => (at + 1).min(last),
                    "home" => 0,
                    "end" => last,
                    _ => return false,
                };
                if order[to] != self.tab {
                    self.select_tab(order[to], window, cx);
                }
                self.kb = Some(Stop::Nav);
                true
            }
            Stop::Back if press => {
                self.dismiss_open_controls(cx);
                self.close_page(cx);
                self.focus_tab(window, cx);
                true
            }
            Stop::Pin(focus) => self.pin_key(focus, key, m, window, cx),
            Stop::HotkeyChip(filter) if press => {
                self.hotkey_filter = filter;
                self.refresh_hotkeys(cx);
                true
            }
            Stop::HotkeyDelete(id, n) if press => {
                let hotkey = (self.all_commands.iter())
                    .find(|c| c.id == id)
                    .and_then(|c| c.hotkeys.get(n).cloned());
                if let Some(hotkey) = hotkey {
                    self.remove_hotkey(&id, hotkey, cx);
                }
                self.kb = Some(Stop::HotkeyAdd(id));
                true
            }
            Stop::HotkeyRestore(id) if press => {
                self.restore_default_hotkeys(&id, cx);
                self.kb = Some(Stop::HotkeyAdd(id));
                true
            }
            Stop::HotkeyAdd(id) if press => {
                self.start_capture(id, window, cx);
                true
            }
            Stop::Row { name, nth, part } => {
                let Some(items) = self.shown_items(cx) else {
                    return false;
                };
                let found = items
                    .iter()
                    .zip(rows_called_the_same(&items))
                    .find(|(item, k)| item.name == name && *k == nth)
                    .map(|(item, _)| item.clone());
                let Some(item) = found else {
                    return false;
                };
                self.act_on_row(&item, &name, nth, part, key, m, window, cx)
            }
            _ => false,
        }
    }

    /// A key on one control of a row. Whether it did something.
    #[allow(clippy::too_many_arguments)]
    fn act_on_row(
        &mut self,
        item: &Item,
        name: &SharedString,
        nth: usize,
        part: Part,
        key: &str,
        m: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let plain = !m.alt && !m.shift;
        let press = plain && matches!(key, "enter" | "space");
        match part {
            Part::Folder if press => {
                if let Some(folder) = item.folder {
                    self.open_css_folder(folder, cx);
                }
                true
            }
            Part::Cog if press => {
                if let Some(page) = item.cog {
                    self.open_page(page, window, cx);
                }
                true
            }
            Part::Gear if press => {
                if let Some(tab) = item.gear {
                    self.select_tab(tab, window, cx);
                }
                true
            }
            Part::Restore if press => {
                match &item.control {
                    Control::Slider(_) => {
                        let now = self
                            .state
                            .as_ref()
                            .zip(item.number)
                            .map(|(s, n)| (n.read)(s));
                        if let (Some(number), Some(now)) = (item.number, now) {
                            match number.restore {
                                Some(default) if default != now => {
                                    self.set_number(number, default, window, cx)
                                }
                                _ => {}
                            }
                        }
                    }
                    Control::Color(_) => self.reset_accent(window, cx),
                    Control::AppIcon(_) => {
                        self.restore_app_icon(cx);
                        // "Restore default" goes with the icon.
                        self.kb = Some(Stop::Row {
                            name: name.clone(),
                            nth,
                            part: Part::Main,
                        });
                    }
                    _ => return false,
                }
                true
            }
            Part::Relaunch if press => {
                self.relaunch(cx);
                true
            }
            Part::Main => self.act_on_control(item, key, m, window, cx),
            _ => false,
        }
    }

    /// A key on a row's own control. Whether it did something.
    fn act_on_control(
        &mut self,
        item: &Item,
        key: &str,
        m: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let plain = !m.alt && !m.shift;
        let press = plain && matches!(key, "enter" | "space");
        let space = plain && key == "space";
        let enter = plain && key == "enter";
        let alt_down = m.alt && !m.shift && key == "down";
        let arrow = |key: &str| -> Option<isize> {
            if !plain {
                return None;
            }
            match key {
                "left" | "down" => Some(-1),
                "right" | "up" => Some(1),
                "home" => Some(isize::MIN),
                "end" => Some(isize::MAX),
                _ => None,
            }
        };
        if let Some(menu) = Self::menu_of(item) {
            if press || alt_down {
                self.open_menu_of(menu, cx);
                return true;
            }
            return false;
        }
        if let Some(cell) = &item.plugin {
            match &cell.control {
                PluginControl::Toggle(on) if space => {
                    self.change_plugin_setting(cell, PluginValue::Toggle(!on), window, cx)
                }
                PluginControl::Text { .. } if enter => self.edit_plugin_field(cell, window, cx),
                PluginControl::Slider {
                    min,
                    max,
                    step,
                    value,
                } => {
                    let Some(by) = arrow(key) else {
                        return false;
                    };
                    let cells = slider_cells(*min, *max, *step);
                    if let Some(to) = slider_step(&cells, *value, by).filter(|to| to != value) {
                        self.change_plugin_setting(cell, PluginValue::Slider(to), window, cx);
                    }
                }
                PluginControl::Button { .. } if press => {
                    self.change_plugin_setting(cell, PluginValue::Click, window, cx)
                }
                _ => return false,
            }
            return true;
        }
        match &item.control {
            Control::Toggle(_) if space => {
                if let Some(flag) = item.flag.clone() {
                    self.toggle_flag(flag, window, cx);
                }
            }
            Control::Text(_) if enter => {
                if let Some(field) = item.field {
                    self.edit_field(field, window, cx);
                }
            }
            Control::Slider(_) => {
                let (Some(number), Some(by)) = (item.number, arrow(key)) else {
                    return false;
                };
                let Some(now) = self.state.as_ref().map(|s| (number.read)(s)) else {
                    return false;
                };
                if let Some(to) = slider_step(&number.cells(), now, by).filter(|to| *to != now) {
                    self.set_number(number, to, window, cx);
                }
            }
            Control::Button(_) if press => {
                if let Some(action) = item.button {
                    self.press_button(action, window, cx);
                }
            }
            Control::Color(_) if press => self.open_picker(window, cx),
            Control::Navigable(_) if press => {
                if let Some(page) = item.page {
                    self.open_page(page, window, cx);
                }
            }
            Control::AppIcon(_) if press => self.choose_app_icon(window, cx),
            Control::File { any, .. } if press || alt_down => {
                if let Some(field) = item.field {
                    self.open_file_pick(field, *any, window, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// The dropdown a row carries, if it acts.
    fn menu_of(item: &Item) -> Option<MenuOf> {
        if let Some(cell) = &item.plugin {
            return match &cell.control {
                PluginControl::Dropdown { .. } if !cell.disabled => {
                    Some(MenuOf::Plugin(cell.clone()))
                }
                _ => None,
            };
        }
        if !matches!(item.control, Control::Dropdown(_)) {
            return None;
        }
        // The vault's options before a table's, as the row draws them.
        if let Some(picker) = &item.picker {
            return Some(MenuOf::Picker(picker.clone()));
        }
        item.typed.map(MenuOf::Typed)
    }

    /// The dropdown whose list is open and the stop it is, if any.
    fn open_list(&self) -> Option<(Stop, MenuOf)> {
        self.menu?;
        // The CSS snippets page has no dropdowns; a section's rows do.
        let items = match self.page {
            None if self.tab != Tab::Hotkeys && self.tab != PINS_TAB => self.items(self.tab),
            _ => return None,
        };
        items
            .iter()
            .zip(rows_called_the_same(&items))
            .filter(|(item, _)| self.is_open(item))
            .find_map(|(item, nth)| {
                let menu = Self::menu_of(item)?;
                let stop = Stop::Row {
                    name: item.name.clone(),
                    nth,
                    part: Part::Main,
                };
                Some((stop, menu))
            })
    }

    fn menu_len(&self, menu: &MenuOf) -> usize {
        match menu {
            MenuOf::Typed(typed) => typed.options.len(),
            MenuOf::Picker(picker) => picker.options.len(),
            MenuOf::Plugin(cell) => match &cell.control {
                PluginControl::Dropdown { options, .. } => options.len(),
                _ => 0,
            },
        }
    }

    /// The option a dropdown shows.
    fn menu_selected(&self, menu: &MenuOf) -> usize {
        match menu {
            MenuOf::Typed(typed) => self.selected_of(*typed),
            MenuOf::Picker(picker) => picker.selected,
            MenuOf::Plugin(cell) => match &cell.control {
                PluginControl::Dropdown { options, value } => {
                    options.iter().position(|(v, _)| v == value).unwrap_or(0)
                }
                _ => 0,
            },
        }
    }

    /// Opens a dropdown's list from the keyboard, on the option it shows.
    fn open_menu_of(&mut self, menu: MenuOf, cx: &mut Context<Self>) {
        self.commit_field(cx);
        self.menu_at = Some(self.menu_selected(&menu));
        match menu {
            MenuOf::Typed(typed) => self.menu = Some(typed.key),
            MenuOf::Picker(picker) => self.menu = Some(picker.key),
            MenuOf::Plugin(cell) => {
                self.menu = Some(PLUGIN_MENU);
                self.plugin_open = Some(format!("{}-{}", cell.plugin, cell.id));
            }
        }
        cx.notify();
    }

    /// Option `ix` of a dropdown chosen, as a click on it chooses it; the
    /// list shuts.
    fn choose(&mut self, menu: MenuOf, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_at = None;
        match menu {
            MenuOf::Typed(typed) => self.pick(typed, ix, window, cx),
            MenuOf::Picker(picker) => match picker.options.get(ix) {
                Some((_, value)) => self.pick_theme(&value.clone(), window, cx),
                None => self.menu = None,
            },
            MenuOf::Plugin(cell) => {
                let PluginControl::Dropdown { options, value } = &cell.control else {
                    self.menu = None;
                    return;
                };
                match options.get(ix) {
                    Some((picks, _)) if picks != value => {
                        let picks = picks.clone();
                        self.change_plugin_setting(&cell, PluginValue::Dropdown(picks), window, cx)
                    }
                    _ => self.menu = None,
                }
            }
        }
        cx.notify();
    }

    /// Takes one binding off a command. A default binding taken off writes
    /// the remaining defaults as the entry, and an entry left empty unbinds.
    fn remove_hotkey(&mut self, id: &str, hotkey: Hotkey, cx: &mut Context<Self>) {
        self.change_hotkeys(
            cx,
            |overrides, command| {
                let list = overrides
                    .entry(command.id.clone())
                    .or_insert_with(|| command.default_hotkeys.clone());
                list.retain(|h| *h != hotkey);
            },
            id,
        );
    }

    /// Drops the command's entry, so its defaults are back.
    fn restore_default_hotkeys(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change_hotkeys(
            cx,
            |overrides, command| {
                overrides.shift_remove(&command.id);
            },
            id,
        );
    }

    /// Reads `hotkeys.json` as it stands, lets `edit` change the entry for
    /// `id`, and asks the workspace to write it. The file's own order is
    /// kept, so a vault's bindings do not shuffle the first time Scoria
    /// writes one.
    fn change_hotkeys(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Hotkeys, &Command),
        id: &str,
    ) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let Some(command) = self.all_commands.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let mut overrides = match state.vault().hotkeys() {
            Ok(overrides) => overrides,
            Err(err) => {
                // An unreadable file must not be rewritten from defaults.
                eprintln!("hotkeys.json could not be read: {err}");
                return;
            }
        };
        edit(&mut overrides, &command);
        cx.emit(SettingsEvent::Changed(Box::new(SettingChange::Hotkeys(
            overrides,
        ))));
    }

    /// How many commands each chord is bound to, so a duplicate can be
    /// marked the way Obsidian marks one.
    fn chord_counts(&self) -> std::collections::HashMap<String, usize> {
        let mut counts = std::collections::HashMap::new();
        for c in &self.all_commands {
            for h in &c.hotkeys {
                if let Some(k) = keystroke(h) {
                    *counts.entry(k).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    /// What a click that lands anywhere but on the control itself leaves
    /// behind: nothing. Obsidian's dropdown is a native `<select>`, which no
    /// outside click can survive, and its text settings write on every
    /// keystroke, so moving on is never a way to lose what was typed.
    fn dismiss_open_controls(&mut self, cx: &mut Context<Self>) {
        let had_menu = self.menu.take().is_some();
        if self.editing.is_some() {
            self.commit_field(cx);
        } else if had_menu {
            cx.notify();
        }
    }

    /// Whether this click was spent closing an open dropdown, and so must
    /// not also do whatever it landed on.
    ///
    /// Obsidian's dropdown is a native `<select>`, whose option list is the
    /// platform's own window: the click that dismisses it never reaches the
    /// page, so the toggle under it does not flip. Scoria's popover is part
    /// of the same window, so the rule has to be spelled out — every
    /// clickable in the modal asks this first, the popover's own option rows
    /// excepted, since a click there is the pick.
    fn click_dismissed_a_popover(&mut self, cx: &mut Context<Self>) -> bool {
        if !popover_swallows_click(&mut self.menu) {
            return false;
        }
        cx.notify();
        true
    }

    /// Makes the change a click on a control asks for, after the text
    /// field that click also closed has made its own.
    ///
    /// Every [`SettingChange`] carries a whole config file read from the
    /// vault as it stands, and the workspace writes the file for each one.
    /// A click on a control while a field is open changes two settings, so
    /// emitting both from the one click would build both from the config as
    /// it was before either landed, and the second write would drop the
    /// first. Committing the field now and deferring the control's own
    /// change puts that change after the field's write, which is what it has
    /// to be built on top of.
    fn after_open_field(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        if self.editing.is_some() {
            self.commit_field(cx);
            cx.defer_in(window, |this, _, cx| change(this, cx));
            return;
        }
        change(self, cx);
    }

    /// A click on a toggle: ask the workspace to write the flipped value.
    /// The modal redraws from the vault's config once the write lands, so a
    /// failed write leaves the control where it was.
    fn toggle_flag(&mut self, flag: Flag, window: &Window, cx: &mut Context<Self>) {
        self.after_open_field(window, cx, move |this, cx| {
            let Some(state) = this.state.clone() else {
                return;
            };
            cx.emit(SettingsEvent::Changed(Box::new(flag.toggled(&state))));
        });
    }

    fn refresh_hotkeys(&mut self, cx: &mut Context<Self>) {
        let query = self.hotkey_search.read(cx).text().trim().to_string();
        let filter = self.hotkey_filter;
        self.hotkey_rows = self
            .all_commands
            .iter()
            .enumerate()
            .filter(|(_, c)| filter.keeps(c))
            .filter(|(_, c)| query.is_empty() || fuzzy_match(&query, &c.name).is_some())
            .map(|(ix, _)| ix)
            .collect();
        cx.notify();
    }

    // ----- tab contents -------------------------------------------------

    fn items(&self, tab: Tab) -> Vec<Item> {
        let Some(state) = self.state.as_ref() else {
            return vec![item("No vault is open", "", Control::None)];
        };
        match tab {
            Tab::General => Self::general_items(state),
            Tab::Appearance => {
                Self::appearance_items(state, &self.css, self.app_icon.name.as_deref())
            }
            Tab::Interface => Self::interface_items(state),
            Tab::Editor => Self::editor_items(state),
            Tab::Files => Self::files_items(state),
            Tab::Hotkeys => Vec::new(),
            Tab::CorePlugins => Self::core_plugin_items(state),
            Tab::CommunityPlugins => {
                Self::with_gears(Self::community_plugin_items(state), &self.plugin_tabs)
            }
            Tab::Plugin(id) => Self::plugin_items(state, &self.all_commands, id, self.local_pick),
            Tab::Community(id) => match self.plugin_tab(id) {
                Some(tab) => Self::plugin_tab_items(tab),
                None => Vec::new(),
            },
        }
    }

    /// The Community plugins rows with the options gear on each plugin
    /// that has a tab: Obsidian draws a `lucide-settings` clickable icon
    /// before an enabled plugin's toggle, and it opens the plugin's tab.
    fn with_gears(mut items: Vec<Item>, tabs: &[PluginTab]) -> Vec<Item> {
        for item in &mut items {
            if let Some(Flag::NativePlugin(id)) = &item.flag {
                item.gear = tabs
                    .iter()
                    .find(|tab| tab.plugin == id)
                    .map(|tab| Tab::Community(tab.plugin));
            }
        }
        items
    }

    /// A community plugin's tab: the rows it described, each drawn as the
    /// control of the same kind every other tab uses. Three rows are the
    /// host's own: one saying a plugin without `pluginData` keeps nothing,
    /// one in place of rows that could not be had, and one for a tab that
    /// lists no rows.
    fn plugin_tab_items(tab: &PluginTab) -> Vec<Item> {
        let mut items = Vec::new();
        if !tab.keeps_data {
            items.push(item(
                "Settings are not kept",
                "This plugin's manifest does not ask to keep settings (pluginData), so a change here lasts only until the plugin is next started.",
                Control::None,
            ));
        }
        let rows = match &tab.rows {
            Ok(rows) => rows,
            Err(error) => {
                items.push(item(
                    "The settings could not be shown",
                    &format!("{}: {error}.", tab.name),
                    Control::None,
                ));
                return items;
            }
        };
        if rows.is_empty() {
            items.push(item(
                "No settings",
                &format!("{} lists no settings here.", tab.name),
                Control::None,
            ));
        }
        items.extend(
            rows.iter()
                .map(|row| Self::plugin_row_item(tab.plugin, row)),
        );
        items
    }

    fn plugin_row_item(plugin: &'static str, row: &PluginRow) -> Item {
        if row.heading {
            return heading(&row.name);
        }
        let control = match &row.control {
            PluginControl::None => Control::None,
            PluginControl::Toggle(on) => Control::Toggle(*on),
            PluginControl::Text { value, .. } => Control::Text(value.clone().into()),
            PluginControl::Dropdown { options, value } => {
                Control::Dropdown(dropdown_label(options, value).to_string().into())
            }
            PluginControl::Slider { value, .. } => Control::Slider(shown_number(*value).into()),
            PluginControl::Button { text, .. } => Control::Button(text.clone().into()),
        };
        let cell = (row.control != PluginControl::None).then(|| PluginCell {
            plugin,
            id: row.id.clone(),
            control: row.control.clone(),
            disabled: row.disabled,
        });
        // A text area's line breaks need a box of several lines, which
        // Settings does not have: the value is shown and left alone.
        let unedited =
            matches!(&row.control, PluginControl::Text { value, .. } if value.contains('\n'));
        Item {
            plugin: cell,
            honored: if unedited { Honored::No } else { Honored::Live },
            ..item(&row.name, &row.desc, control)
        }
    }

    fn general_items(state: &VaultState) -> Vec<Item> {
        let vault = state.vault();
        vec![
            button(
                &format!("Version {}", env!("CARGO_PKG_VERSION")),
                "Scoria reads this vault the way Obsidian 1.14.4 does.",
                "Check for updates",
                ButtonAction::CheckUpdates(UpdateTarget::App),
            ),
            dropdown("Language", "Change the display language.", "English").not_yet(),
            item(
                "Help",
                "Learn how to use Obsidian and get help from the community.",
                Control::Button("Open".into()),
            ),
            heading("Vault"),
            text("Vault name", "", vault.name()),
            text("Vault folder", "", vault.root().display().to_string()),
        ]
    }

    /// The Appearance tab, row for row as Obsidian 1.14.5 builds it
    /// (probed 2026-11-02, `appearance-tab.mjs` step s01): the scheme, the
    /// accent, the themes picker with the row that counts them, the
    /// navigable CSS snippets row, then the Font heading and its four
    /// rows.
    ///
    /// The three fonts are navigable: each opens the page of its families
    /// (`render_font_page`), and the row reads nothing, the one family, or
    /// "*N* fonts". Then "Quick font size adjustment", and under Advanced
    /// "Custom app icon", whose file name `icon` is passed in because it is
    /// the machine's (`scoria.json`), not the vault's (probed 2026-11-04,
    /// `font-pages.mjs`).
    fn appearance_items(state: &VaultState, css: &CssFolders, icon: Option<&str>) -> Vec<Item> {
        let a = &state.appearance();
        let font = |slot: FontSlot| {
            navigable(
                slot.title(),
                slot.desc(),
                fonts::summary(&slot.read(a)),
                Page::Font(slot),
            )
        };
        // The icon is applied from the next start, and only where the
        // window system takes one from the app (X11); elsewhere it is the
        // executable's own and the choice is only kept.
        let icon_row = Item {
            desc: if icon.is_some() {
                "".into()
            } else {
                "Set a custom icon for the app".into()
            },
            ..item(
                "Custom app icon",
                "",
                Control::AppIcon(icon.unwrap_or_default().to_string().into()),
            )
        };
        let icon_row = if cfg!(target_os = "linux") {
            icon_row.on_restart()
        } else {
            icon_row.not_yet()
        };
        // "N enabled" counts the enabled snippets whose file is still
        // there: a name left in `enabledCssSnippets` after its `.css` was
        // deleted does not count, and zero reads "0 enabled".
        let enabled = css.enabled_count(a);
        let installed = css.themes.len();
        let mut options: Vec<(SharedString, String)> = vec![("Default".into(), String::new())];
        options.extend(
            css.themes
                .iter()
                .map(|t| (SharedString::from(t.clone()), t.clone())),
        );
        vec![
            choice(
                "Base color scheme",
                "Choose Obsidian's default color scheme.",
                state,
                BASE_COLOR_SCHEME,
            ),
            Item {
                field: Some(ACCENT_COLOR),
                ..item(
                    "Accent color",
                    "Choose the accent color used throughout the app.",
                    Control::Color((ACCENT_COLOR.read)(state).into()),
                )
            },
            Item {
                folder: Some("themes"),
                ..picker(
                    "Themes",
                    "Manage installed themes and browse community themes.",
                    "cssTheme",
                    options,
                    a.css_theme.as_deref().unwrap_or_default(),
                )
            },
            {
                let desc = format!(
                    "You currently have {installed} theme{} installed.",
                    if installed == 1 { "" } else { "s" }
                );
                // Obsidian drops the button when nothing is installed.
                if installed == 0 {
                    item("Current community themes", &desc, Control::None)
                } else {
                    button(
                        "Current community themes",
                        &desc,
                        "Check for updates",
                        ButtonAction::CheckUpdates(UpdateTarget::Themes),
                    )
                }
                .not_yet()
            },
            navigable(
                "CSS snippets",
                "Manage your collection of CSS files for tweaking the app's appearance.",
                format!("{enabled} enabled"),
                Page::CssSnippets,
            ),
            heading("Font"),
            font(FontSlot::Interface),
            font(FontSlot::Text),
            font(FontSlot::Monospace),
            slider(
                "Font size",
                "Font size in pixels that affects editing and reading views.",
                state,
                FONT_SIZE,
            ),
            appearance_toggle(
                "Quick font size adjustment",
                "Adjust the font size using Ctrl + Scroll, or using the trackpad pinch-zoom gesture.",
                a,
                QUICK_FONT_SIZE,
            ),
            heading("Advanced"),
            icon_row,
        ]
    }

    /// The rows of the CSS snippets page: one toggle per `.css` file under
    /// `snippets/`, in the folder's order, filtered by what is typed in
    /// the page's search box.
    fn snippet_items(state: &VaultState, css: &CssFolders, query: &str) -> Vec<Item> {
        let query = query.trim().to_lowercase();
        css.snippets
            .iter()
            .filter(|name| query.is_empty() || name.to_lowercase().contains(&query))
            .map(|name| {
                let flag = Flag::CssSnippet(name.clone());
                toggle(name, "", flag.is_on(state), flag)
            })
            .collect()
    }

    fn interface_items(state: &VaultState) -> Vec<Item> {
        let a = &state.appearance();
        vec![
            // Off, no tab draws its view header (2026-11-15).
            appearance_toggle(
                "Show tab title bar",
                "Display the header at the top of every tab.",
                a,
                SHOW_VIEW_HEADER,
            ),
            appearance_toggle(
                "Show ribbon",
                "Display vertical toolbar on the side of the window.",
                a,
                SHOW_RIBBON,
            ),
            // A navigable row in 1.15.1 (`mod-navigable tappable`, a
            // chevron), whose page lists the ribbon's items with Delete and
            // a drag handle, the deleted ones under "Other ribbon items";
            // Delete writes `left-ribbon.hiddenItems` in `workspace.json`
            // (2026-12-12, `s04`), which the ribbon reads as it draws.
            navigable(
                "Ribbon menu configuration",
                "Configure what commands appear in the ribbon menu.",
                "",
                Page::RibbonMenu,
            ),
            heading("Advanced"),
            {
                let level = ZOOM_LEVEL;
                Item {
                    number: Some(level),
                    ..item(
                        "Zoom level",
                        "Controls the overall zoom level of the app.",
                        Control::Slider(
                            zoom_percent((level.read)(state) as f32 / level.divisor as f32)
                                .into(),
                        ),
                    )
                }
            },
            appearance_toggle(
                "Native menus",
                "Menus throughout the app will match the operating system. They will not be affected by your theme.",
                a,
                NATIVE_MENUS,
            ).not_yet(),
            // Obsidian keeps this one outside the vault: changing it wrote
            // nothing under `.obsidian` (probed 2026-10-20), so the pick
            // goes to `scoria.json` beside the vault list, and the next
            // start reads it; `--frame` and `SCORIA_FRAME` override it for
            // one run.
            choice(
                "Window frame style",
                "Determines the styling of the title bar of Obsidian windows. Requires a full restart to take effect.",
                state,
                FRAME_STYLE,
            )
            .on_restart(),
            // `settingsPopoutWindow` in `app.json`, on while absent; both
            // ways are written (2026-12-12, `s03`). On, Settings opens in a
            // window of its own; off, as the modal in the vault window
            // (`Workspace::open_settings`). Either takes effect the next
            // time Settings opens, as Obsidian's did.
            app_toggle(
                "Open settings in new window",
                "Open settings in its own window instead of embedded in the app.",
                &state.app(),
                SETTINGS_POPOUT_WINDOW,
            ),
        ]
    }

    fn editor_items(state: &VaultState) -> Vec<Item> {
        let app = &state.app();
        let editor_status = match state.core_plugins().as_ref() {
            Some(CorePlugins::Map(m)) => m.get("editor-status").copied().unwrap_or(true),
            Some(CorePlugins::List(l)) => l.iter().any(|x| x == "editor-status"),
            None => true,
        };
        vec![
            choice(
                "Default view for new tabs",
                "The default view that a new Markdown tab gets opened in.",
                state,
                DEFAULT_VIEW_MODE,
            ),
            choice(
                "Default editing mode",
                "The default editing mode a new tab will start with.",
                state,
                LIVE_PREVIEW,
            ),
            toggle(
                "Show editing mode in status bar",
                "Show the editing mode toggle in the status bar.",
                editor_status,
                Flag::CorePlugin("editor-status", true),
            ).not_yet(),
            heading("Display"),
            app_toggle(
                "Inline title",
                "Display the filename as an editable title inline with the file contents.",
                app,
                SHOW_INLINE_TITLE,
            ),
            app_toggle(
                "Readable line length",
                "Limit maximum line length. Less content fits onscreen, but long blocks of text are more readable.",
                app,
                READABLE_LINE_LENGTH,
            ),
            app_toggle(
                "Strict line breaks",
                "Markdown specs ignore single line breaks in reading view. Turn this off to make single line breaks visible.",
                app,
                STRICT_LINE_BREAKS,
            ),
            choice(
                "Properties in document",
                "Choose how properties are displayed at the top of notes. Select “source” to show properties as raw YAML.",
                state,
                PROPERTIES_IN_DOCUMENT,
            ),
            app_toggle(
                "Fold heading",
                "Lets you fold all content under a heading.",
                app,
                FOLD_HEADING,
            ),
            app_toggle(
                "Fold indent",
                "Lets you fold part of an indentation, such as lists.",
                app,
                FOLD_INDENT,
            ),
            app_toggle(
                "Line numbers",
                "Show line numbers in the gutter.",
                app,
                SHOW_LINE_NUMBER,
            ),
            app_toggle(
                "Indentation guides",
                "Show vertical relationship lines between list items.",
                app,
                SHOW_INDENT_GUIDE,
            ),
            app_toggle(
                "Right-to-left (RTL)",
                "Sets the default text direction of notes to right-to-left.",
                app,
                RIGHT_TO_LEFT,
            ),
            heading("Behavior"),
            Item {
                cog: Some(Page::SpellcheckDictionary),
                ..app_toggle(
                    "Spellcheck",
                    "Turn on the spellchecker.",
                    app,
                    SPELLCHECK,
                )
            },
            item(
                "Spellcheck languages",
                "Choose the languages for the spellchecker to use.",
                Control::Languages,
            ),
            app_toggle(
                "Auto-pair brackets",
                "Pair brackets and quotes automatically.",
                app,
                AUTO_PAIR_BRACKETS,
            ),
            app_toggle(
                "Auto-pair Markdown syntax",
                "Pair symbols automatically for bold, italic, code, and more.",
                app,
                AUTO_PAIR_MARKDOWN,
            ),
            app_toggle(
                "Smart lists",
                "Automatically set indentation and place list items correctly.",
                app,
                SMART_INDENT_LIST,
            ),
            app_toggle(
                "Indent using tabs",
                "Use tabs to indent by pressing the “Tab” key. Turn this off to indent using 4 spaces.",
                app,
                USE_TAB,
            ),
            slider(
                "Indent visual width",
                "Number of spaces a tab character will render as.",
                state,
                TAB_SIZE,
            ),
            heading("Advanced"),
            app_toggle(
                "Convert pasted HTML to Markdown",
                "Automatically convert HTML to Markdown when pasting and drag-and-drop from web pages.",
                app,
                AUTO_CONVERT_HTML,
            ),
            app_toggle(
                "Vim key bindings",
                "Use Vim key bindings when editing.",
                app,
                VIM_MODE,
            ),
        ]
    }

    fn files_items(state: &VaultState) -> Vec<Item> {
        let app = &state.app();
        let excluded = scoria_search::exclude::summary(app.ignore_filters()).unwrap_or_default();
        let config_dir = state.vault().config_dir().to_string();
        let mut items = vec![
            // Read when a link, a Files row or a menu opens a new tab
            // (2026-11-15).
            app_toggle(
                "Always focus new tabs",
                "When you open a link in a new tab, switch to it immediately.",
                app,
                FOCUS_NEW_TAB,
            ),
            choice(
                "Default location for new notes",
                "Where newly created notes are placed.",
                state,
                NEW_FILE_LOCATION,
            ),
        ];
        // Both location dropdowns reveal a row for the option that needs a
        // name typed into it, and hide it for the options that do not —
        // keyed off the selected option rather than off the stored string,
        // so the row appears the moment the option is picked.
        //
        // The attachment rows are read: `scoria_vault::ops::attachment_folder`
        // sends Insert attachment's copy and Download attachments' files where
        // each of the four shapes says, as Obsidian 1.15.0 did with them.
        if NEW_FILE_LOCATION.value(state) == "folder" {
            items.push(field(
                "Folder to create new notes in",
                "Newly created notes will appear in this folder.",
                state,
                NEW_FILE_FOLDER,
            ));
        }
        items.push(choice(
            "Default location for new attachments",
            "Where newly added attachments are placed.",
            state,
            ATTACHMENT_LOCATION,
        ));
        match ATTACHMENT_LOCATION.value(state) {
            "Attachments" => items.push(
                field(
                    "Attachment folder path",
                    "Place newly created attachment files, such as images created via drag-and-drop or audio recordings, in this folder.",
                    state,
                    ATTACHMENT_FOLDER,
                ),
            ),
            "./Attachments" => items.push(
                field(
                    "Subfolder name",
                    "If your file is in “vault/folder”, and you set subfolder name to “attachments”, attachments will be saved to “vault/folder/attachments”.",
                    state,
                    SUBFOLDER_NAME,
                ),
            ),
            _ => {}
        }
        items.extend([
            heading("Links"),
            choice(
                "New link format",
                "What links to insert when auto-generating internal links.",
                state,
                NEW_LINK_FORMAT,
            ),
            app_toggle(
                "Automatically update internal links",
                "Turn off to be prompted to update links after renaming a file.",
                app,
                ALWAYS_UPDATE_LINKS,
            ),
            app_toggle(
                "Use [[Wikilinks]]",
                "Auto-generate Wikilinks for [[links]] and ![[images]] instead of Markdown links and images.",
                app,
                USE_WIKILINKS,
            ),
            app_toggle(
                "Show all file types",
                "Show files with any extension even if Obsidian can't open them natively, so you can link to them and see them in the file explorer.",
                app,
                SHOW_UNSUPPORTED_FILES,
            ),
            heading("Trash"),
            app_toggle(
                "Confirm before deleting files",
                "Avoid accidentally deleting files.",
                app,
                PROMPT_DELETE,
            ),
            choice(
                "Deleted files",
                "What happens to a file after you delete it.",
                state,
                TRASH_OPTION,
            ),
            heading("Advanced"),
            // A page of its own since Obsidian 1.15: the row shows the one
            // rule, or "N rules", and opens the list.
            navigable(
                "Excluded files",
                "Excluded files will be hidden in Search, Graph View, and Unlinked Mentions, less noticeable in Quick Switcher and link suggestions.",
                excluded,
                Page::ExcludedFiles,
            ),
            text(
                "Override config folder",
                "Use a different config folder than the default one. Must start with a dot.",
                if config_dir == ".obsidian" {
                    String::new()
                } else {
                    config_dir
                },
            ).not_yet(),
        ]);
        items
    }

    fn core_plugin_items(state: &VaultState) -> Vec<Item> {
        CORE_PLUGINS
            .iter()
            .map(|p| {
                let item = toggle(
                    p.name,
                    p.description,
                    CorePlugins::is_enabled_or_default(state.core_plugins().as_ref(), p),
                    Flag::CorePlugin(p.id, p.default_on),
                );
                // Scoria's own Files, Search, Graph and the rest do not
                // turn off with the plugin that owns them in Obsidian; the
                // one thing that follows is which plugin tabs this modal
                // shows. Slash commands is the exception: it is nothing but
                // the editor's `/` popup, which the toggle turns on and off.
                if p.id == "slash-command" {
                    item
                } else {
                    item.not_yet()
                }
            })
            .collect()
    }

    /// The page in Restricted mode: Obsidian's row that ends it and nothing
    /// of the plugins, which its page does not list then either. Its card
    /// on how Obsidian reviews plugins is not Scoria's to claim.
    #[cfg(feature = "plugins")]
    fn restricted_items(state: &VaultState, why: Option<&str>) -> Vec<Item> {
        let mut desc = String::from(
            "Restricted mode is on: no community plugin runs in this vault on this machine. Plugins are programs other people wrote. We recommend backing up your data before enabling them.",
        );
        match state.enabled_here() {
            0 => {}
            1 => desc.push_str(" 1 plugin is enabled in this vault and is not running."),
            n => desc.push_str(&format!(
                " {n} plugins are enabled in this vault and are not running."
            )),
        }
        if let Some(why) = why {
            desc.push_str(&format!(
                " It cannot be turned off yet: {}.",
                crate::open_link::shown_start(why, 600)
            ));
        }
        vec![button(
            ALLOW_PLUGINS_ROW,
            &desc,
            "Exit Restricted mode",
            ButtonAction::ExitRestrictedMode,
        )]
    }

    fn community_plugin_items(state: &VaultState) -> Vec<Item> {
        #[cfg(feature = "plugins")]
        match state.restricted_mode() {
            Switch::Off(_) => {}
            Switch::Unknown(why) => return Self::restricted_items(state, Some(&why)),
            Switch::Unset | Switch::On => return Self::restricted_items(state, None),
        }
        Self::listed_plugin_items(state)
    }

    /// The page with community plugins on.
    fn listed_plugin_items(state: &VaultState) -> Vec<Item> {
        #[cfg(feature = "plugins")]
        let scorias = Self::scoria_plugin_rows(state);
        #[cfg(not(feature = "plugins"))]
        let scorias = std::collections::BTreeMap::<String, Item>::new();
        #[cfg(feature = "plugins")]
        let started: std::collections::BTreeSet<String> = (state.installed().iter())
            .filter(|(_, read)| read.is_ok())
            .map(|(id, _)| id.clone())
            .collect();
        #[cfg(not(feature = "plugins"))]
        let started = std::collections::BTreeSet::<String>::new();
        // Obsidian's plugins: a manifest that names a Scoria plugin, or
        // asks for what only one does, has its row among those, where it is
        // told of as the host reads it.
        let theirs = (state.plugin_manifests.iter())
            .filter(|m| {
                cfg!(not(feature = "plugins"))
                    || !m.extra.contains_key("scoria") && !started.contains(&m.id)
            })
            .map(|m| {
                let (title, description) =
                    manifest_text(&m.name, &m.version, &m.author, &m.description);
                let row = toggle(
                    &title,
                    &description,
                    state.community_plugins().contains(&m.id),
                    Flag::CommunityPlugin(m.id.clone()),
                )
                // Scoria runs no Obsidian plugins; the list is Obsidian's.
                .not_yet();
                (m.id.clone(), row)
            });
        let mut rows: Vec<(String, Item)> = theirs.chain(scorias).collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let n = rows.len();
        let mut items = vec![
            #[cfg(feature = "plugins")]
            button(
                RESTRICTED_MODE_ROW,
                "Turn on Restricted mode to use the app without community plugins. The ones running in this vault stop at once, in every Scoria window that has it open.",
                "Turn on",
                ButtonAction::RestrictedMode,
            ),
            item(
                "Community plugins",
                "Browse and install community plugins made by the community.",
                Control::Button("Browse".into()),
            ),
            button(
                "Current plugins",
                &match n {
                    0 => "You currently have no plugins installed.".to_string(),
                    1 => "You currently have 1 plugin installed.".to_string(),
                    n => format!("You currently have {n} plugins installed."),
                },
                "Check for updates",
                ButtonAction::CheckUpdates(UpdateTarget::Plugins),
            ),
        ];
        if n > 0 {
            items.push(heading("Installed plugins"));
            items.extend(rows.into_iter().map(|(_, row)| row));
        }
        // An id Scoria's list enables with no plugin behind it: on, so the
        // toggle that turns a plugin off is the one that drops it, and the
        // list is written as any toggle writes it.
        #[cfg(feature = "plugins")]
        {
            let gone = Self::missing_plugins(state);
            if !gone.is_empty() {
                items.push(heading("Missing plugins"));
            }
            for id in gone {
                // The id is read from a file anything may have written.
                items.push(toggle(
                    &crate::open_link::shown_start(&id, MANIFEST_NAME_SHOWN),
                    MISSING_PLUGIN,
                    true,
                    Flag::NativePlugin(id.clone()),
                ));
            }
        }
        items
    }

    /// A row for each folder with a plugin of Scoria's in it, by the
    /// folder's name: every plugin the host would load has one, and every
    /// one Scoria's list enables, and what it says the plugin may do is
    /// what the host reads.
    #[cfg(feature = "plugins")]
    fn scoria_plugin_rows(state: &VaultState) -> std::collections::BTreeMap<String, Item> {
        let enabled: std::collections::HashSet<String> =
            state.native_plugins().iter().cloned().collect();
        (state.installed().iter())
            .map(|(id, read)| {
                let (title, description) = match read {
                    Ok(m) => {
                        let (title, description) =
                            manifest_text(&m.name, &m.version, &m.author, &m.description);
                        let may = granted(&m.permissions);
                        (title, format!("{description} · Scoria WASM · May: {may}"))
                    }
                    Err(why) => (
                        crate::open_link::shown_start(id, MANIFEST_NAME_SHOWN),
                        format!(
                            "Scoria WASM · This plugin cannot be read, so it will not start: {}",
                            crate::open_link::shown_start(why, 200)
                        ),
                    ),
                };
                let flag = Flag::NativePlugin(id.clone());
                let row = toggle(&title, &description, enabled.contains(id), flag);
                (id.clone(), row)
            })
            .collect()
    }

    /// The ids Scoria's enabled list names that no plugin answers to: none
    /// is on the disk now, in the list's order, each once.
    #[cfg(feature = "plugins")]
    fn missing_plugins(state: &VaultState) -> Vec<String> {
        let mut gone: Vec<String> = Vec::new();
        for id in state.native_plugins().iter() {
            if !gone.contains(id) && scoria_plugin::is_gone(&state.vault(), id) {
                gone.push(id.clone());
            }
        }
        gone
    }

    fn plugin_items(
        state: &VaultState,
        commands: &[Command],
        id: &str,
        local_pick: Option<&'static str>,
    ) -> Vec<Item> {
        match id {
            // The two tabs' rows, labels and placeholders are 1.14.5's, see
            // the note above `DAILY_FORMAT`.
            "daily-notes" => {
                // "Custom" is selected when it was picked, or when the file
                // holds a format that is none of the four presets.
                let custom = local_pick == Some(DAILY_FORMAT.key)
                    || DAILY_FORMAT.value(state) == DAILY_FORMAT_CUSTOM;
                let mut items = vec![choice_at(
                    "Date format",
                    "Choose how daily note are named in your vault.",
                    DAILY_FORMAT,
                    if custom {
                        4
                    } else {
                        DAILY_FORMAT.selected(state)
                    },
                )];
                if custom {
                    items.push(field(
                        "Custom format",
                        &format!(
                            "For more syntax, refer to format reference\nYour current syntax looks like this: {}",
                            format_sample(&daily_format(state), DAILY_CUSTOM_FORMAT.placeholder)
                        ),
                        state,
                        DAILY_CUSTOM_FORMAT,
                    ));
                }
                items.push(field(
                    "New file location",
                    "New daily notes will be placed here.",
                    state,
                    DAILY_FOLDER,
                ));
                items.push(file_field(
                    "Template file location",
                    "Choose the file to use as a template.",
                    state,
                    DAILY_TEMPLATE,
                    false,
                ));
                items
            }
            "templates" => {
                let t = state.templates();
                let date = t.date_format.clone().unwrap_or_default();
                let time = t.time_format.clone().unwrap_or_default();
                drop(t);
                vec![
                    field(
                        "Template folder location",
                        "Files in this folder will be available as templates.",
                        state,
                        TEMPLATES_FOLDER,
                    ),
                    field(
                        "Date format",
                        &format!(
                            "{{{{date}}}} in the template file will be replaced with this value.\nYou can also use {{{{date:YYYY-MM-DD}}}} to override the format once.\nFor more syntax, refer to format reference\nYour current syntax looks like this: {}",
                            format_sample(&date, TEMPLATES_DATE.placeholder)
                        ),
                        state,
                        TEMPLATES_DATE,
                    ),
                    field(
                        "Time format",
                        &format!(
                            "{{{{time}}}} in the template file will be replaced with this value.\nYou can also use {{{{time:HH:mm}}}} to override the format once.\nFor more syntax, refer to format reference\nYour current syntax looks like this: {}",
                            format_sample(&time, TEMPLATES_TIME.placeholder)
                        ),
                        state,
                        TEMPLATES_TIME,
                    ),
                ]
            }
            "switcher" => {
                let s = &state.switcher();
                let mut items = vec![
                    switcher_toggle(
                        "Show existing only",
                        "Only show results from existing files. Links to files that are not yet created will be hidden.",
                        s,
                        SHOW_EXISTING_ONLY,
                    ),
                    switcher_toggle(
                        "Show attachments",
                        "Show attachment files like images, videos, and PDFs.",
                        s,
                        SHOW_ATTACHMENTS,
                    ),
                ];
                // Listed only while Files and links' own "Show all file
                // types" is on: with it off the vault holds no such file
                // for the switcher to offer, and Obsidian 1.15.1 hides the
                // row (Parity gate day 7, D59).
                if SHOW_UNSUPPORTED_FILES.is_on(&state.app()) {
                    items.push(switcher_toggle(
                        "Show all file types",
                        "Show all files including ones that Obsidian can't open. The file will be opened with the default app for that file type.",
                        s,
                        SHOW_ALL_FILE_TYPES,
                    ));
                }
                items
            }
            // The pinned commands, for the state dump: the tab itself is
            // drawn by `render_pins`, with the "+", each row's Delete and
            // its drag handle. A pin whose command is not registered has
            // no row (Obsidian 1.15.1, `s08`).
            "command-palette" => {
                let rows = pinned_rows(&state.palette().pinned, commands);
                let mut items = vec![heading("Pinned commands")];
                if rows.is_empty() {
                    items.push(item("No commands found.", "", Control::None));
                }
                for (id, name) in &rows {
                    items.push(item(name, id, Control::None));
                }
                items
            }
            // The one row of the Backlinks tab: `backlinkInDocument`, which
            // shows the backlinks block at the foot of every leaf that has
            // not been turned off by `backlink:toggle-backlinks-in-document`
            // (the 2026-11-09 panes probe, `blsetting`).
            "backlink" => {
                let b = &state.backlink();
                vec![toggle(
                    "Show backlinks at the bottom of notes",
                    "Make backlinks visible in new tabs by default.",
                    BACKLINK_IN_DOCUMENT.is_on(b),
                    Flag::Backlink(BACKLINK_IN_DOCUMENT),
                )]
            }
            "canvas" => {
                let c = &state.canvas_options();
                // Every row is live: the canvas view reads the options on
                // each use, so a change reaches an open canvas at once, as
                // Obsidian 1.15.0's did.
                let mut items = vec![choice(
                    "Default location for new canvas files",
                    "",
                    state,
                    CANVAS_NEW_FILE_LOCATION,
                )];
                // Obsidian hides this row for the other two options and
                // reveals it for `folder`, as its twin on the Files and
                // links tab does.
                if CANVAS_NEW_FILE_LOCATION.value(state) == "folder" {
                    items.push(field(
                        "Folder to create new canvas files in",
                        "Newly created canvas files will appear under this folder.",
                        state,
                        CANVAS_NEW_FILE_FOLDER,
                    ));
                }
                items.push(choice(
                    "Default mouse wheel behavior",
                    "",
                    state,
                    CANVAS_WHEEL_BEHAVIOR,
                ));
                items.push(choice(
                    "Default Ctrl + Drag behavior",
                    "",
                    state,
                    CANVAS_MOD_DRAG_BEHAVIOR,
                ));
                items.push(choice("Show card names", "", state, CANVAS_CARD_LABELS));
                items.push(toggle(
                    "Snap to grid",
                    "Snap cards to the background grid when moving and resizing.",
                    SNAP_TO_GRID.is_on(c),
                    Flag::Canvas(SNAP_TO_GRID),
                ));
                items.push(toggle(
                    "Snap to objects",
                    "Snap cards to nearby objects when moving and resizing.",
                    SNAP_TO_OBJECTS.is_on(c),
                    Flag::Canvas(SNAP_TO_OBJECTS),
                ));
                items.push(slider(
                    "Zoom threshold for hiding card content",
                    "Lower values will increase performance but hide card content sooner when zooming out.",
                    state,
                    CANVAS_ZOOM_BREAKPOINT,
                ));
                items
            }
            // One toggle per surface the hover preview pops up over, under a
            // heading with no control of its own. The reading view, the
            // editor, the tab header, the Files, Bookmarks, Backlinks,
            // Outgoing links and Outline rows, a base's table and the graph
            // preview (`hover_preview`) and read their key on every hover.
            // "Properties view" is Obsidian's File properties view, which
            // Scoria does not have, so its row is tagged.
            "page-preview" => {
                let p = &state.page_preview();
                let row = |name: &str, flag: PagePreviewFlag| {
                    toggle(name, "", flag.is_on(p), Flag::PagePreview(flag))
                };
                let later = |name: &str, flag: PagePreviewFlag| row(name, flag).not_yet();
                vec![
                    heading("Require Ctrl to trigger page preview on hover"),
                    row("Search, Backlinks, and Outgoing links", PREVIEW_SEARCH),
                    row("Reading view", PREVIEW_READING),
                    row("Editing view", PREVIEW_EDITING),
                    row("Tab header", PREVIEW_TAB_HEADER),
                    row("Files", PREVIEW_FILES),
                    later("Properties view", PREVIEW_PROPERTIES),
                    row("Bookmarks", PREVIEW_BOOKMARKS),
                    row("Outline", PREVIEW_OUTLINE),
                    row("Bases", PREVIEW_BASES),
                    row("Graph view", PREVIEW_GRAPH),
                ]
            }
            "note-composer" => {
                let c = &state.note_composer();
                vec![
                    choice(
                        "Text after extraction",
                        "What to show in place of the selected text after extracting it.",
                        state,
                        COMPOSER_REPLACEMENT_TEXT,
                    ),
                    // The file suggester: the notes, the pick stored as its
                    // path with `.md` (2026-11-09, 2026-11-15).
                    file_field(
                        "Template file location",
                        "Template file to use when merging or extracting. Available variables: {{content}}, {{fromTitle}}, {{newTitle}}, {{date:FORMAT}}, e.g. {{date:YYYY-MM-DD}}.",
                        state,
                        COMPOSER_TEMPLATE,
                        false,
                    ),
                    toggle(
                        "Confirm file merge",
                        "Prompt before merge two files.",
                        ASK_BEFORE_MERGING.is_on(c),
                        Flag::NoteComposer(ASK_BEFORE_MERGING),
                    ),
                ]
            }
            // Three fields, each writing its own key (2026-11-09). The
            // format row's description ends in the sample Obsidian renders
            // from the pattern in the field, or from the default when it is
            // empty.
            "zk-prefixer" => {
                let format = (ZK_FORMAT.read)(state);
                vec![
                    field(
                        "New file location",
                        "The folder path to create the new unique note in.",
                        state,
                        ZK_FOLDER,
                    ),
                    // Its suggester lists every file, not the notes alone.
                    file_field(
                        "Template file location",
                        "The file path to use as template.",
                        state,
                        ZK_TEMPLATE,
                        true,
                    ),
                    field(
                        "Unique prefix format",
                        &format!(
                            "For more syntax, refer to format reference\nYour current syntax looks like this: {}",
                            format_sample(&format, ZK_FORMAT.placeholder)
                        ),
                        state,
                        ZK_FORMAT,
                    ),
                ]
            }
            // Two number fields, which write `file-recovery.json` (observed
            // 2026-11-09) and set Scoria's own snapshots' clock, and two
            // buttons over the snapshots: View opens them, Clear asks and
            // then empties Scoria's store (2026-11-15).
            "file-recovery" => vec![
                field(
                    "Snapshot interval",
                    "Minimal interval in minutes between two snapshots.",
                    state,
                    RECOVERY_INTERVAL,
                ),
                field(
                    "History length",
                    "Number of days the snapshots are kept for.",
                    state,
                    RECOVERY_KEEP_DAYS,
                )
                // Snapshots are pruned when the vault opens.
                .on_restart(),
                button(
                    "Snapshots",
                    "View and restore saved snapshots.",
                    "View",
                    ButtonAction::ViewSnapshots,
                ),
                button(
                    "Clear history",
                    "Delete all snapshots.",
                    "Clear",
                    ButtonAction::ClearSnapshots,
                ),
            ],
            "webviewer" => {
                let w = &state.webviewer();
                vec![
                    toggle(
                        "Open external links",
                        "Open links in Obsidian rather than the system default.",
                        OPEN_EXTERNAL_URLS.is_on(w),
                        Flag::Webviewer(OPEN_EXTERNAL_URLS),
                    )
                    .not_yet(),
                    // Obsidian's row has no placeholder at all, and the key
                    // went unobserved.
                    text(
                        "Homepage",
                        "What page to view when a web viewer is opened",
                        "",
                    )
                    .not_yet(),
                    text(
                        "Saved page folder",
                        "Websites saved as markdown will be placed here.",
                        "",
                    )
                    .not_yet(),
                    choice(
                        "Search engine",
                        "Search engine used when searching from the address bar.",
                        state,
                        WEB_SEARCH_ENGINE,
                    )
                    .not_yet(),
                    field(
                        "Custom search engine",
                        "Search engine used when searching from the address bar.",
                        state,
                        WEB_CUSTOM_SEARCH_ENGINE,
                    )
                    .not_yet(),
                    toggle(
                        "Enable ad blocker",
                        "If enabled, the filter lists below will be applied to all web viewer tabs.",
                        ENABLE_ADBLOCKING.is_on(w),
                        Flag::Webviewer(ENABLE_ADBLOCKING),
                    )
                    .not_yet(),
                    // A textarea in Obsidian, holding its two EasyList URLs
                    // one per line. No key was observed and this window has
                    // no multi-line control, so the row shows the lists it
                    // ships with and writes nothing.
                    text(
                        "Ad blocking rules",
                        "One ad block list URL per line. Shared by all vaults.",
                        "https://easylist.to/easylist/easylist.txt\nhttps://easylist.to/easylist/easyprivacy.txt",
                    )
                    .not_yet(),
                    item(
                        "Ad block update frequency",
                        "Days between updating filter lists. 0 indicates disabled. Shared by all vaults.",
                        Control::Slider("4".into()),
                    )
                    .not_yet(),
                    item("Web viewer data", "", Control::Button("Clear web viewer data".into()))
                        .not_yet(),
                ]
            }
            // Obsidian's Sync tab had no `.setting-item` rows at all in the
            // probe, because the vault was not signed in: its options are
            // the remote vault's, and there was none. Scoria has no Sync, so
            // there is nothing to draw either way -- but the placeholder
            // ("Scoria does not read this plugin's settings file yet") would
            // say the wrong thing, since there is no settings file and no
            // row to read from one. This says what is actually true.
            "sync" => vec![item(
                "Sync",
                "Obsidian Sync is a paid service of Obsidian's, and Scoria does not speak it. Obsidian shows this tab's options only once a vault is signed in.",
                Control::None,
            )
            .not_yet()],
            _ => vec![item(
                "Options not shown yet",
                "Scoria does not read this plugin's settings file yet.",
                Control::None,
            )],
        }
    }

    // ----- rendering ----------------------------------------------------

    fn render_nav(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let group_title = |label: &'static str, theme: &Theme| {
            div()
                .px_3()
                .pt_3()
                .pb_1()
                .text_size(px(11.))
                .text_color(theme.tokens.text_faint)
                .child(label.to_uppercase())
        };
        let mut nav = div()
            .id("settings-nav")
            .a11y_tab_list(self.nav_order().len())
            .aria_orientation(gpui::Orientation::Vertical)
            .flex()
            .flex_col()
            // A short window clips the tabs below Core plugins, and the
            // root is `overflow_hidden`: the nav scrolls for the same
            // reason the content list does.
            .overflow_y_scroll()
            .w(px(220.))
            .h_full()
            .flex_shrink_0()
            // `.vertical-tab-header`: `--modal-sidebar-background`, the
            // modal's own ground rather than the sidebar colour.
            .bg(theme.tokens.modal_sidebar_background)
            .map(|d| self.corners.left().apply(d))
            .border_r_1()
            .border_color(theme.tokens.background_modifier_border)
            .py_2()
            // Obsidian's sidebar opens straight on "Options"; the mark and
            // the version above it are ours, and say which program wrote
            // the `.obsidian/` the rest of this modal is editing.
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .pt_1()
                    .pb_2()
                    .child(logo(52.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                // The product name as the Vaults window sets
                                // it: the display face at its one weight.
                                div()
                                    .font_family(DISPLAY_FONT_FAMILY)
                                    .font_weight(FontWeight::BLACK)
                                    .text_size(px(22.))
                                    .line_height(px(24.))
                                    .text_color(theme.tokens.text_normal)
                                    .child("Scoria"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(theme.tokens.text_faint)
                                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                            ),
                    ),
            )
            .child(group_title("Options", theme));
        for tab in Tab::OPTIONS {
            nav = nav.child(self.nav_item(*tab, theme, cx));
        }
        let plugin_tabs: Vec<&'static str> = match &self.state {
            Some(state) => nav_plugin_tabs(|id| {
                CORE_PLUGINS.iter().find(|p| p.id == id).is_some_and(|p| {
                    CorePlugins::is_enabled_or_default(state.core_plugins().as_ref(), p)
                })
            }),
            None => Vec::new(),
        };
        if !plugin_tabs.is_empty() {
            nav = nav.child(group_title("Core plugins", theme));
            for id in plugin_tabs {
                nav = nav.child(self.nav_item(Tab::Plugin(id), theme, cx));
            }
        }
        // Obsidian lists each enabled community plugin that has a settings
        // tab under its own heading, after the core plugins'.
        if !self.plugin_tabs.is_empty() {
            nav = nav.child(group_title("Community plugins", theme));
            for tab in &self.plugin_tabs {
                nav = nav.child(self.nav_item(Tab::Community(tab.plugin), theme, cx));
            }
        }
        nav
    }

    /// The sections the list at the left shows, in its order: what a
    /// section says of its place among them.
    fn nav_order(&self) -> Vec<Tab> {
        let core = match &self.state {
            Some(state) => nav_plugin_tabs(|id| {
                CORE_PLUGINS.iter().find(|p| p.id == id).is_some_and(|p| {
                    CorePlugins::is_enabled_or_default(state.core_plugins().as_ref(), p)
                })
            }),
            None => Vec::new(),
        };
        Tab::OPTIONS
            .iter()
            .copied()
            .chain(core.into_iter().map(Tab::Plugin))
            .chain(
                self.plugin_tabs
                    .iter()
                    .map(|tab| Tab::Community(tab.plugin)),
            )
            .collect()
    }

    fn nav_item(
        &self,
        tab: Tab,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let active = self.tab == tab;
        let order = self.nav_order();
        let at = order.iter().position(|t| *t == tab).unwrap_or(0);
        // A community plugin may have the id a section or a core plugin has
        // ("general" did it), and two tabs under one id would be one
        // accessibility node, which gpui panics on in a debug build: its
        // tab's id is told apart by a colon, which no plugin id can hold.
        let id = match tab {
            Tab::Community(id) => format!("settings-nav-community:{id}"),
            tab => format!("settings-nav-{}", tab.id()),
        };
        let ringed = active && self.kb == Some(Stop::Nav);
        div()
            .id(SharedString::from(id))
            .a11y_tab(self.tab_title(tab), (at + 1, order.len()), active)
            .map(|d| keyboard_ring(d, ringed, true, theme))
            .mx_2()
            .px_2()
            .py(px(5.))
            .rounded_sm()
            .cursor_pointer()
            .text_size(px(13.))
            // `.vertical-tab-nav-item`: the text colour whether active or
            // not; the active one sits on the hover wash (probe of
            // 2026-11-02, `settings.nav-item`).
            .text_color(theme.tokens.text_normal)
            .when(active, |d| d.bg(theme.tokens.background_modifier_hover))
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                if this.click_dismissed_a_popover(cx) {
                    return;
                }
                this.select_tab(tab, window, cx)
            }))
            .child(self.tab_title(tab))
    }

    /// A row's control; `ring` is the part of the row the keyboard is
    /// on, if it is on this row.
    fn render_control(
        &self,
        item: &Item,
        ring: Option<Part>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let main = ring == Some(Part::Main);
        let restore_ring = ring == Some(Part::Restore);
        if let Some(cell) = &item.plugin {
            return self.render_plugin_control(item, cell, main, theme, cx);
        }
        match &item.control {
            Control::None => div().into_any_element(),
            Control::Toggle(on) => {
                let toggle = toggle_face(*on, theme);
                let Some(flag) = item.flag.clone() else {
                    return toggle
                        .id(SharedString::from(format!("settings-toggle-{}", item.name)))
                        .a11y_switch(item.name.clone(), item.desc.clone(), *on)
                        .a11y_disabled(true)
                        .into_any_element();
                };
                div()
                    .id(SharedString::from(format!("settings-toggle-{}", item.name)))
                    .a11y_switch(item.name.clone(), item.desc.clone(), *on)
                    .cursor_pointer()
                    .a11y_on_click(cx.listener(move |this, _, window, cx| {
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.toggle_flag(flag.clone(), window, cx)
                    }))
                    .child(toggle)
                    .map(|d| keyboard_ring_pill(d, main, theme))
                    .into_any_element()
            }
            // A dropdown whose options are the vault's: the same control
            // as `Control::Dropdown` with a `Typed`, reading and writing
            // through the row's `Picker` instead of a static table.
            Control::Dropdown(value) if item.picker.is_some() => {
                let pick = item.picker.clone().expect("checked above");
                let shown = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(3.))
                    .rounded_sm()
                    .bg(theme.tokens.dropdown_background)
                    .border_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_normal)
                    .child(value.clone())
                    .child(div().text_color(theme.tokens.text_muted).child("▾"));
                let open = self.menu == Some(pick.key);
                let selected = pick.selected;
                let lit = self.menu_at.filter(|_| open).unwrap_or(selected);
                div()
                    .relative()
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-menu-{}", pick.key)))
                            .a11y_combo_box(ComboBox {
                                name: item.name.clone(),
                                description: item.desc.clone(),
                                value: value.clone(),
                                expanded: open,
                                disabled: false,
                            })
                            .cursor_pointer()
                            .a11y_on_click(cx.listener({
                                let key = pick.key;
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if this.click_dismissed_a_popover(cx) {
                                        return;
                                    }
                                    this.commit_field(cx);
                                    this.menu = Some(key);
                                    cx.notify();
                                }
                            }))
                            .child(shown)
                            .map(|d| keyboard_ring(d, main, true, theme)),
                    )
                    .when(open, |d| {
                        d.child(deferred(
                            div()
                                .id(SharedString::from(format!("settings-options-{}", pick.key)))
                                .a11y_list_box(pick.options.len())
                                .absolute()
                                .top(px(26.))
                                .right(px(0.))
                                .min_w(px(200.))
                                .flex()
                                .flex_col()
                                .bg(theme.tokens.background_secondary)
                                .border_1()
                                .border_color(theme.tokens.background_modifier_border)
                                .rounded_md()
                                .shadow_lg()
                                .py_1()
                                .children(pick.options.iter().enumerate().map(
                                    |(ix, (label, value))| {
                                        let value = value.clone();
                                        div()
                                            .id(SharedString::from(format!(
                                                "settings-option-{}-{ix}",
                                                pick.key
                                            )))
                                            .a11y_option(
                                                label.clone(),
                                                (ix + 1, pick.options.len()),
                                                ix == selected,
                                            )
                                            .px_3()
                                            .py_1()
                                            .text_size(px(12.))
                                            .cursor_pointer()
                                            .when(ix == lit, |d| {
                                                d.bg(theme.tokens.background_modifier_hover)
                                            })
                                            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                            .text_color(theme.tokens.text_normal)
                                            .child(label.clone())
                                            .a11y_on_click(cx.listener(
                                                move |this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.pick_theme(&value, window, cx)
                                                },
                                            ))
                                    },
                                )),
                        ))
                    })
                    .into_any_element()
            }
            Control::Navigable(value) => {
                let chevron = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_muted)
                    .child(value.clone())
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme.tokens.text_faint)
                            .child("›"),
                    );
                // A page Scoria does not draw yet: the chevron, inert.
                let Some(page) = item.page else {
                    return chevron.into_any_element();
                };
                chevron
                    .id(SharedString::from(format!("settings-page-{}", item.name)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.open_page(page, window, cx)
                    }))
                    .into_any_element()
            }
            // The accent row, open for typing with no picker up: the same
            // field every other text row uses. With the picker up the
            // field is inside it instead.
            Control::Color(_)
                if self.menu != Some(ACCENT_COLOR.key)
                    && item
                        .field
                        .zip(self.editing)
                        .is_some_and(|(a, b)| a.same(&b)) =>
            {
                self.name_open_field(item, cx);
                div()
                    .id("settings-accent-open")
                    .min_w(px(160.))
                    .max_w(px(220.))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.field.clone())
                    .into_any_element()
            }
            Control::Color(value) => {
                let stored = value.clone();
                let swatch =
                    crate::theme::accent_swatch(&stored).unwrap_or(theme.tokens.interactive_accent);
                let at_default = stored.is_empty();
                let open = self.menu == Some(ACCENT_COLOR.key);
                let popover = open.then(|| self.render_picker(theme, cx));
                div()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .children(popover)
                    // "Restore default", a `lucide-rotate-ccw` clickable
                    // icon that Obsidian disables while nothing is set.
                    .child(
                        div()
                            .id("settings-accent-reset")
                            .a11y_button("Restore default")
                            .a11y_described(item.name.clone())
                            .a11y_disabled(at_default)
                            .map(|d| keyboard_ring(d, restore_ring, true, theme))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .rounded_sm()
                            .text_color(if at_default {
                                theme.tokens.text_faint
                            } else {
                                theme.tokens.icon_color
                            })
                            .when(!at_default, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                            })
                            .child(crate::assets::icon(
                                "rotate-ccw",
                                16.,
                                theme.tokens.icon_color,
                            ))
                            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.reset_accent(window, cx)
                            })),
                    )
                    .child(
                        div()
                            .id("settings-accent-swatch")
                            .a11y_color_well(item.name.clone(), item.desc.clone(), stored.clone())
                            .map(|d| keyboard_ring(d, main && !open, true, theme))
                            .size(px(22.))
                            .rounded_full()
                            .bg(swatch)
                            .border_1()
                            .border_color(theme.tokens.background_modifier_border)
                            .cursor_pointer()
                            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.open_picker(window, cx)
                            })),
                    )
                    .into_any_element()
            }
            Control::Dropdown(value) => {
                let shown = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(3.))
                    .rounded_sm()
                    // `select.dropdown`: `--text-normal` on
                    // `--dropdown-background`.
                    .bg(theme.tokens.dropdown_background)
                    .border_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_normal)
                    .child(value.clone())
                    .child(div().text_color(theme.tokens.text_muted).child("▾"));
                let Some(typed) = item.typed else {
                    // A dropdown Scoria draws and does not act on yet: in
                    // the tree as on screen, and unavailable.
                    return shown
                        .id(SharedString::from(format!("settings-menu-{}", item.name)))
                        .a11y_combo_box(ComboBox {
                            name: item.name.clone(),
                            description: item.desc.clone(),
                            value: value.clone(),
                            expanded: false,
                            disabled: true,
                        })
                        .into_any_element();
                };
                let selected = self.selected_of(typed);
                let open = self.menu == Some(typed.key);
                let lit = self.menu_at.filter(|_| open).unwrap_or(selected);
                div()
                    .relative()
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-menu-{}", typed.key)))
                            .a11y_combo_box(ComboBox {
                                name: item.name.clone(),
                                description: item.desc.clone(),
                                value: value.clone(),
                                expanded: open,
                                disabled: false,
                            })
                            .cursor_pointer()
                            .a11y_on_click(cx.listener(move |this, _, _, cx| {
                                // The root closes whatever is open on any
                                // click; this one has to survive it, or the
                                // menu would shut again as the click bubbles.
                                cx.stop_propagation();
                                // A click with a popover open is spent
                                // closing it — this one's own second click
                                // included, which is how the property type
                                // menu closes too.
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.commit_field(cx);
                                this.menu = Some(typed.key);
                                cx.notify();
                            }))
                            .child(shown)
                            .map(|d| keyboard_ring(d, main, true, theme)),
                    )
                    .when(open, |d| {
                        // Deferred, or the rows after this one paint over
                        // the options: a later sibling wins otherwise.
                        d.child(deferred(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-options-{}",
                                    typed.key
                                )))
                                .a11y_list_box(typed.options.len())
                                .absolute()
                                .top(px(26.))
                                .right(px(0.))
                                .min_w(px(200.))
                                .flex()
                                .flex_col()
                                .bg(theme.tokens.background_secondary)
                                .border_1()
                                .border_color(theme.tokens.background_modifier_border)
                                .rounded_md()
                                .shadow_lg()
                                .py_1()
                                .children(typed.options.iter().enumerate().map(|(ix, _)| {
                                    div()
                                        .id(SharedString::from(format!(
                                            "settings-option-{}-{ix}",
                                            typed.key
                                        )))
                                        .a11y_option(
                                            typed.option_label(ix),
                                            (ix + 1, typed.options.len()),
                                            ix == selected,
                                        )
                                        .px_3()
                                        .py_1()
                                        .text_size(px(12.))
                                        .cursor_pointer()
                                        .when(ix == lit, |d| {
                                            d.bg(theme.tokens.background_modifier_hover)
                                        })
                                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                        .text_color(theme.tokens.text_normal)
                                        .child(SharedString::from(typed.option_label(ix)))
                                        .a11y_on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.pick(typed, ix, window, cx)
                                        }))
                                })),
                        ))
                    })
                    .into_any_element()
            }
            Control::Text(_)
                if item
                    .field
                    .zip(self.editing)
                    .is_some_and(|(a, b)| a.same(&b)) =>
            {
                self.name_open_field(item, cx);
                div()
                    .id("settings-field-open")
                    .min_w(px(220.))
                    .max_w(px(320.))
                    // A click inside the open input is not a click away from
                    // it, which is what the root would read it as.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.field.clone())
                    .into_any_element()
            }
            Control::Text(value) if item.field.is_some() => {
                let field = item.field.expect("checked above");
                div()
                    .id(SharedString::from(format!("settings-field-{}", field.key)))
                    .a11y_field_face(
                        item.name.clone(),
                        item.desc.clone(),
                        value.clone(),
                        field.placeholder,
                    )
                    .map(|d| keyboard_ring(d, main, true, theme))
                    .min_w(px(160.))
                    .max_w(px(320.))
                    .px_2()
                    .py(px(3.))
                    .rounded_sm()
                    // A text input: `--background-modifier-form-field` inside
                    // `--background-modifier-border`.
                    .bg(theme.tokens.background_modifier_form_field)
                    .border_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(12.))
                    .cursor_text()
                    .text_color(if value.is_empty() {
                        theme.tokens.text_faint
                    } else {
                        theme.tokens.text_normal
                    })
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(if value.is_empty() {
                        SharedString::from(field.placeholder)
                    } else {
                        value.clone()
                    })
                    .a11y_on_click(cx.listener(move |this, _, window, cx| {
                        // Without this the click would bubble to the root and
                        // be read as a click away from the field it just
                        // opened, closing it again on the same frame.
                        cx.stop_propagation();
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.edit_field(field, window, cx)
                    }))
                    .into_any_element()
            }
            Control::Text(value) => div()
                .id(SharedString::from(format!("settings-field-{}", item.name)))
                .a11y_field_face(item.name.clone(), item.desc.clone(), value.clone(), "")
                .a11y_disabled(true)
                .min_w(px(160.))
                .max_w(px(320.))
                .px_2()
                .py(px(3.))
                .rounded_sm()
                .bg(theme.tokens.background_modifier_form_field)
                .border_1()
                .border_color(theme.tokens.background_modifier_border)
                .text_size(px(12.))
                .text_color(if value.is_empty() {
                    theme.tokens.text_faint
                } else {
                    theme.tokens.text_normal
                })
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(if value.is_empty() {
                    SharedString::from("Empty")
                } else {
                    value.clone()
                })
                .into_any_element(),
            Control::Slider(value) => {
                let Some(number) = item.number else {
                    return div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(120.))
                                .h(px(4.))
                                .rounded_full()
                                .bg(theme.tokens.slider_track_background),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.tokens.text_muted)
                                .child(value.clone()),
                        )
                        .into_any_element();
                };
                let now = self.state.as_ref().map(|s| (number.read)(s)).unwrap_or(0);
                // One cell per step: the ranges are small, so a click lands
                // on a value without measuring the track.
                let steps = number.cells();
                let width = (120. / steps.len() as f32).max(3.);
                // "Restore default" before the range, first in Obsidian's
                // `.setting-item-control` too (`s01`); a click at the
                // default does nothing, as the disabled button does.
                let restore = number.restore.map(|default| {
                    let at_default = now == default;
                    div()
                        .id(SharedString::from(format!(
                            "settings-restore-{}",
                            number.key
                        )))
                        .a11y_button("Restore default")
                        .a11y_described(item.name.clone())
                        .a11y_disabled(at_default)
                        .map(|d| keyboard_ring(d, restore_ring, true, theme))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(24.))
                        .rounded_sm()
                        .tooltip(crate::canvas::menu::tooltip("Restore default"))
                        .when(!at_default, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        })
                        .child(crate::assets::icon(
                            "rotate-ccw",
                            16.,
                            if at_default {
                                theme.tokens.text_faint
                            } else {
                                theme.tokens.icon_color
                            },
                        ))
                        .a11y_on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) || at_default {
                                return;
                            }
                            this.set_number(number, default, window, cx)
                        }))
                });
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .children(restore)
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-slider-{}",
                                number.key
                            )))
                            .a11y_slider(
                                item.name.clone(),
                                item.desc.clone(),
                                Slider {
                                    value: now as f64 / number.divisor as f64,
                                    min: number.min as f64 / number.divisor as f64,
                                    max: number.max as f64 / number.divisor as f64,
                                    step: number.step as f64 / number.divisor as f64,
                                    shown: value.clone(),
                                },
                                {
                                    let view = cx.entity().downgrade();
                                    move |value, window, cx| {
                                        let unit = (value * number.divisor as f64).round() as i64;
                                        view.update(cx, |this, cx| {
                                            // A client's request is no
                                            // press: an open list is shut
                                            // here, as a press outside it
                                            // shuts it, and the value set.
                                            this.click_dismissed_a_popover(cx);
                                            this.set_number(number, unit, window, cx)
                                        })
                                        .ok();
                                    }
                                },
                            )
                            .map(|d| keyboard_ring(d, main, true, theme))
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(14.))
                            .children(steps.into_iter().map(|step| {
                                div()
                                    .id(SharedString::from(format!(
                                        "settings-step-{}-{step}",
                                        number.key
                                    )))
                                    .w(px(width))
                                    .h(px(4.))
                                    .cursor_pointer()
                                    .bg(if step <= now {
                                        theme.tokens.slider_fill_background
                                    } else {
                                        theme.tokens.slider_track_background
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.click_dismissed_a_popover(cx) {
                                            return;
                                        }
                                        this.set_number(number, step, window, cx)
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.tokens.text_muted)
                            .child(value.clone()),
                    )
                    .into_any_element()
            }
            // A button: `--text-normal` on `--interactive-normal`.
            Control::Button(label) => {
                let id = SharedString::from(format!("settings-button-{}", item.name));
                let loading = matches!(
                    item.button,
                    Some(ButtonAction::CheckUpdates(target))
                        if self.checking_updates[target.index()]
                );
                let Some(action) = item.button else {
                    return action_button(
                        id,
                        label.clone(),
                        item.name.clone(),
                        false,
                        true,
                        main,
                        theme,
                    )
                    .into_any_element();
                };
                action_button(
                    id,
                    label.clone(),
                    item.name.clone(),
                    loading,
                    false,
                    main,
                    theme,
                )
                .when(!loading, |d| {
                    d.a11y_on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.press_button(action, window, cx)
                    }))
                })
                .into_any_element()
            }
            Control::Languages => self.render_languages(item, theme, cx),
            Control::File {
                value,
                any,
                missing,
            } => self.render_file_field(item, value, *any, *missing, main, theme, cx),
            Control::AppIcon(name) => {
                let chosen = !name.is_empty();
                let button = |id: &'static str, label: &'static str, cta: bool, ringed: bool| {
                    div()
                        .id(id)
                        .a11y_button(label)
                        .a11y_described(item.name.clone())
                        .map(|d| keyboard_ring(d, ringed, true, theme))
                        .px_3()
                        .py(px(3.))
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if cta {
                            theme.tokens.interactive_accent
                        } else {
                            theme.tokens.interactive_normal
                        })
                        .border_1()
                        .border_color(if cta {
                            theme.tokens.interactive_accent
                        } else {
                            theme.tokens.background_modifier_border
                        })
                        .text_size(px(12.))
                        .text_color(if cta {
                            theme.tokens.text_on_accent
                        } else {
                            theme.tokens.text_normal
                        })
                        .child(label)
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    // Hidden, not disabled, at the default (step s08).
                    .when(chosen, |d| {
                        d.child(
                            div()
                                .id("settings-icon-reset")
                                .a11y_button("Restore default")
                                .a11y_described(item.name.clone())
                                .map(|d| keyboard_ring(d, restore_ring, true, theme))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                .tooltip(crate::canvas::menu::tooltip("Restore default"))
                                .child(crate::assets::icon(
                                    "rotate-ccw",
                                    16.,
                                    theme.tokens.icon_color,
                                ))
                                .a11y_on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    if this.click_dismissed_a_popover(cx) {
                                        return;
                                    }
                                    this.restore_app_icon(cx)
                                })),
                        )
                    })
                    .child(
                        button("settings-icon-choose", "Choose", false, main).a11y_on_click(
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.choose_app_icon(window, cx)
                            }),
                        ),
                    )
                    .when(self.app_icon.changed, |d| {
                        d.child(
                            button(
                                "settings-icon-relaunch",
                                "Relaunch",
                                true,
                                ring == Some(Part::Relaunch),
                            )
                            .a11y_on_click(cx.listener(
                                |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.relaunch(cx)
                                },
                            )),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    /// "Choose" on the Custom app icon row: the desktop's file dialog, then
    /// the file copied beside `scoria.json` as `icon.<ext>` and recorded
    /// there, the way Obsidian copies it into its own user-data folder. Its
    /// dialog filters to PNG, ICO and ICNS; gpui's has no filter, so another
    /// kind is refused after the pick.
    fn choose_app_icon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Custom app icon".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let source = match picked.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.remove(0),
                Ok(Err(err)) => {
                    this.update(cx, |_, cx| {
                        cx.emit(SettingsEvent::Report(format!(
                            "Could not open the file dialog: {err}"
                        )))
                    })
                    .ok();
                    return;
                }
                _ => return,
            };
            let result = scoria_vault::registry::VaultRegistry::open()
                .and_then(|r| {
                    r.ok_or_else(|| {
                        std::io::Error::other("there is no configuration folder to keep it in")
                    })
                })
                .and_then(|mut r| r.install_icon(&source));
            this.update(cx, |this, cx| match result {
                Ok(_) => {
                    this.app_icon = AppIcon::read();
                    this.app_icon.changed = true;
                    cx.notify();
                }
                Err(err) => cx.emit(SettingsEvent::Report(format!(
                    "The app icon could not be set: {err}"
                ))),
            })
            .ok();
        })
        .detach();
    }

    /// "Restore default" on the Custom app icon row: the copy deleted and
    /// the key dropped from `scoria.json`.
    fn restore_app_icon(&mut self, cx: &mut Context<Self>) {
        let result = scoria_vault::registry::VaultRegistry::open().and_then(|r| match r {
            Some(mut r) => r.clear_icon(),
            None => Ok(()),
        });
        match result {
            Ok(()) => {
                self.app_icon = AppIcon::read();
                self.app_icon.changed = true;
            }
            Err(err) => cx.emit(SettingsEvent::Report(format!(
                "The app icon could not be restored: {err}"
            ))),
        }
        cx.notify();
    }

    /// "Relaunch": asked of the workspace, which has to agree to quit before
    /// anything is started.
    fn relaunch(&mut self, cx: &mut Context<Self>) {
        if self.state.is_some() {
            cx.emit(SettingsEvent::Relaunch);
        }
    }

    /// Opens the dropdown that writes `key`, for `--menu`: clicking one is
    /// what does it in the app.
    pub fn open_menu(&mut self, key: &str, cx: &mut Context<Self>) {
        self.menu = TYPED_ALL.iter().find(|t| t.key == key).map(|t| t.key);
        cx.notify();
    }

    /// Writes a slider's value, which the control also reads through.
    /// Opens a text field for typing, with what the vault holds in it.
    /// Opens the accent picker under the swatch, with the hex field inside
    /// it holding what the vault stores.
    fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let accent = cx.global::<Theme>().tokens.interactive_accent;
        let stored = (ACCENT_COLOR.read)(&state);
        self.picker = Some(ColourPicker::new(&stored, accent));
        // The field closes any menu; the picker is the menu, so it is
        // named after the field is up.
        self.edit_field(ACCENT_COLOR, window, cx);
        self.menu = Some(ACCENT_COLOR.key);
        cx.notify();
    }

    /// Writes the picker's colour: the hex goes to the file and into the
    /// hex field, so the field's own commit later finds nothing to change.
    fn write_picked(&mut self, hex: String, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        if let Some(picker) = &mut self.picker {
            picker.from = normalize_hex(&hex);
        }
        self.field
            .update(cx, |input, cx| input.set_text(hex.clone(), cx));
        if (ACCENT_COLOR.read)(&state) != hex {
            cx.emit(SettingsEvent::Changed(Box::new((ACCENT_COLOR.write)(
                &state, &hex,
            ))));
        }
        cx.notify();
    }

    fn picker_move(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.picker.as_mut().is_some_and(|p| p.drag_to(at)) {
            cx.notify();
        }
    }

    /// Letting go is the write: one file per pick rather than one per
    /// pixel the mouse crossed.
    fn picker_release(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        if picker.drag.take().is_none() {
            return;
        }
        let hex = picker.hsv.hex();
        self.write_picked(hex, cx);
    }

    /// A preset: the empty one is "Restore default", the rest are hexes.
    fn pick_preset(&mut self, hex: &'static str, window: &Window, cx: &mut Context<Self>) {
        if hex.is_empty() {
            self.reset_accent(window, cx);
            return;
        }
        if let Some(picker) = &mut self.picker {
            if let Some(hsv) = Hsv::of_hex(hex) {
                picker.hsv = hsv;
            }
        }
        self.write_picked(hex.to_string(), cx);
    }

    /// The picker: a saturation and value square under a hue bar, the
    /// presets, and the hex field beside a swatch of the colour as it
    /// stands. Deferred and absolute like the dropdowns' option lists, and
    /// every press in it stops at it, so the root's click does not close
    /// it and the drag's own mouse-up is the write.
    fn render_picker(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(picker) = &self.picker else {
            return div().into_any_element();
        };
        let hsv = picker.hsv;
        let (w, _) = PICKER_SQUARE;
        let [square, bar] = picker.controls(
            "settings-accent",
            |this: &mut SettingsView| this.picker.as_mut(),
            |_, cx| cx.notify(),
            cx,
        );
        let presets = div().flex().flex_row().flex_wrap().gap_1().children(
            PICKER_PRESETS.iter().enumerate().map(|(ix, (name, hex))| {
                let colour = Hsv::of_hex(hex)
                    .map(Hsv::hsla)
                    .unwrap_or(theme.tokens.interactive_accent);
                div()
                    .id(SharedString::from(format!("settings-accent-preset-{ix}")))
                    .size(px(18.))
                    .rounded_full()
                    .bg(colour)
                    .border_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme.tokens.text_normal))
                    .tooltip(crate::canvas::menu::tooltip(*name))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.pick_preset(hex, window, cx)
                    }))
            }),
        );
        let live = div()
            .size(px(22.))
            .rounded_full()
            .bg(hsv.hsla())
            .border_1()
            .border_color(theme.tokens.background_modifier_border);
        deferred(
            div()
                .id("settings-accent-picker")
                // Occluding, so the row under it is not hovered through
                // it: the Themes folder button's tooltip rose through
                // the square otherwise.
                .occlude()
                .absolute()
                .top(px(28.))
                .right(px(0.))
                .w(px(w + 24.))
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .bg(theme.tokens.background_secondary)
                .border_1()
                .border_color(theme.tokens.background_modifier_border)
                .rounded_md()
                .shadow_lg()
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.picker_move(e.position, cx)
                    }
                }))
                .capture_any_mouse_up(
                    cx.listener(|this, _: &MouseUpEvent, _, cx| this.picker_release(cx)),
                )
                .child(square)
                .child(bar)
                .child(presets)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(self.field.clone()))
                        .child(live),
                ),
        )
        .into_any_element()
    }

    /// Tells assistive technology the one shared input by the row it is
    /// open in: the row's title as its name and the text under it as its
    /// description, where Obsidian's is named by its placeholder or by
    /// nothing. Called from the frame that draws the input in the row.
    fn name_open_field(&self, item: &Item, cx: &mut Context<Self>) {
        let label = Some((item.name.clone(), item.desc.clone()));
        self.field
            .update(cx, |input, _| input.set_a11y_label(label));
    }

    fn edit_field(&mut self, field: TextField, window: &mut Window, cx: &mut Context<Self>) {
        // One input serves every row, so opening the next one is the last
        // moment the one before it can be written.
        self.commit_field(cx);
        let Some(state) = self.state.clone() else {
            return;
        };
        let value = (field.read)(&state);
        self.editing = Some(field);
        self.menu = None;
        self.field.update(cx, |input, cx| {
            input.set_placeholder(field.placeholder);
            input.set_a11y_label(None);
            input.set_text(value, cx);
        });
        window.focus(&self.field.focus_handle(cx), cx);
        cx.notify();
    }

    /// Writes what was typed, which the row then reads back.
    fn commit_field(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.editing.take() else {
            return;
        };
        // A community plugin's text setting: the plugin is told what was
        // typed, once, when the field is left, and keeps it itself.
        if field.same(&PLUGIN_FIELD) {
            if let Some((plugin, id, held)) = self.plugin_editing.take() {
                let typed = self.field.read(cx).text().to_string();
                if typed != held {
                    cx.emit(SettingsEvent::PluginSetting {
                        plugin,
                        id,
                        value: PluginValue::Text(typed),
                    });
                }
            }
            cx.notify();
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        let typed = self.field.read(cx).text().to_string();
        if (field.read)(&state) != typed {
            cx.emit(SettingsEvent::Changed(Box::new((field.write)(
                &state, &typed,
            ))));
        }
        cx.notify();
    }

    /// Opens a community plugin's text setting for typing, holding what the
    /// plugin last said it holds.
    fn edit_plugin_field(
        &mut self,
        cell: &PluginCell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_field(cx);
        let PluginControl::Text {
            value, placeholder, ..
        } = &cell.control
        else {
            return;
        };
        self.editing = Some(PLUGIN_FIELD);
        self.plugin_editing = Some((cell.plugin, cell.id.clone(), value.clone()));
        self.menu = None;
        let (value, placeholder) = (value.clone(), placeholder.clone());
        self.field.update(cx, |input, cx| {
            input.set_placeholder(placeholder);
            input.set_a11y_label(None);
            input.set_text(value, cx);
        });
        window.focus(&self.field.focus_handle(cx), cx);
        cx.notify();
    }

    /// A community plugin's control was used: the workspace tells the
    /// plugin, after an open text field has told its own.
    fn change_plugin_setting(
        &mut self,
        cell: &PluginCell,
        value: PluginValue,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        let (plugin, id) = (cell.plugin, cell.id.clone());
        self.after_open_field(window, cx, move |_, cx| {
            cx.emit(SettingsEvent::PluginSetting { plugin, id, value });
            cx.notify();
        });
    }

    /// A community plugin's control, drawn as the control of its kind on
    /// every other tab. Using one writes no config file: the plugin is told
    /// the setting's id and its new value, and its rows are asked for
    /// again. A disabled row is drawn faint and takes no click.
    fn render_plugin_control(
        &self,
        item: &Item,
        cell: &PluginCell,
        ring: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let key = format!("{}-{}", cell.plugin, cell.id);
        let live = !cell.disabled;
        let face: gpui::AnyElement = match &cell.control {
            PluginControl::None => div().into_any_element(),
            PluginControl::Toggle(on) => {
                let (on, cell) = (*on, cell.clone());
                div()
                    .id(SharedString::from(format!("settings-toggle-{key}")))
                    .a11y_switch(item.name.clone(), item.desc.clone(), on)
                    .a11y_disabled(!live)
                    .when(live, |d| {
                        d.cursor_pointer()
                            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.change_plugin_setting(
                                    &cell,
                                    PluginValue::Toggle(!on),
                                    window,
                                    cx,
                                )
                            }))
                    })
                    .child(toggle_face(on, theme))
                    .map(|d| keyboard_ring_pill(d, ring, theme))
                    .into_any_element()
            }
            PluginControl::Text { area, .. }
                if self.editing.is_some_and(|f| f.same(&PLUGIN_FIELD))
                    && self.plugin_editing.as_ref().is_some_and(|(plugin, id, _)| {
                        *plugin == cell.plugin && *id == cell.id
                    }) =>
            {
                self.name_open_field(item, cx);
                div()
                    .id("settings-field-open")
                    .min_w(px(if *area { 320. } else { 220. }))
                    .max_w(px(if *area { 420. } else { 320. }))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.field.clone())
                    .into_any_element()
            }
            PluginControl::Text {
                value,
                placeholder,
                area,
            } => {
                // Line breaks cannot be typed into the one-line field, and
                // opening it would drop them: such a value is shown, its
                // breaks as a mark, and left to the plugin.
                let broken = value.contains('\n');
                let shown: SharedString = value.replace('\n', " \u{23ce} ").into();
                let face = text_face(&shown, placeholder.clone().into(), theme)
                    .when(*area, |d| d.min_w(px(320.)).max_w(px(420.)))
                    .id(SharedString::from(format!("settings-field-{key}")))
                    // What is drawn is what is told: the breaks as the mark.
                    .a11y_field_face(
                        item.name.clone(),
                        item.desc.clone(),
                        shown.clone(),
                        placeholder.clone(),
                    )
                    .a11y_disabled(!live || broken);
                if !live || broken {
                    face.into_any_element()
                } else {
                    let cell = cell.clone();
                    keyboard_ring(face, ring, true, theme)
                        .cursor_text()
                        .a11y_on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) {
                                return;
                            }
                            this.edit_plugin_field(&cell, window, cx)
                        }))
                        .into_any_element()
                }
            }
            PluginControl::Dropdown { options, value } => {
                let Control::Dropdown(label) = &item.control else {
                    return div().into_any_element();
                };
                let open = self.menu == Some(PLUGIN_MENU)
                    && self.plugin_open.as_deref() == Some(key.as_str());
                let opens = key.clone();
                let lit = self
                    .menu_at
                    .filter(|_| open)
                    .or_else(|| options.iter().position(|(v, _)| v == value));
                div()
                    .relative()
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-menu-{key}")))
                            .a11y_combo_box(ComboBox {
                                name: item.name.clone(),
                                description: item.desc.clone(),
                                value: label.clone(),
                                expanded: open,
                                disabled: !live,
                            })
                            .when(live, |d| {
                                d.cursor_pointer().a11y_on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if this.click_dismissed_a_popover(cx) {
                                            return;
                                        }
                                        this.commit_field(cx);
                                        this.menu = Some(PLUGIN_MENU);
                                        this.plugin_open = Some(opens.clone());
                                        cx.notify();
                                    },
                                ))
                            })
                            .child(dropdown_face(label.clone(), theme))
                            .map(|d| keyboard_ring(d, ring, true, theme)),
                    )
                    .when(open, |d| {
                        d.child(deferred(
                            div()
                                .id(SharedString::from(format!("settings-options-{key}")))
                                .a11y_list_box(options.len())
                                .absolute()
                                .top(px(26.))
                                .right(px(0.))
                                .min_w(px(200.))
                                .flex()
                                .flex_col()
                                .bg(theme.tokens.background_secondary)
                                .border_1()
                                .border_color(theme.tokens.background_modifier_border)
                                .rounded_md()
                                .shadow_lg()
                                .py_1()
                                .children(options.iter().enumerate().map(
                                    |(ix, (picks, label))| {
                                        let (cell, picks) = (cell.clone(), picks.clone());
                                        let selected = picks == *value;
                                        div()
                                            .id(SharedString::from(format!(
                                                "settings-option-{key}-{ix}"
                                            )))
                                            .a11y_option(
                                                label.clone(),
                                                (ix + 1, options.len()),
                                                selected,
                                            )
                                            .px_3()
                                            .py_1()
                                            .text_size(px(12.))
                                            .cursor_pointer()
                                            .when(lit == Some(ix), |d| {
                                                d.bg(theme.tokens.background_modifier_hover)
                                            })
                                            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                                            .text_color(theme.tokens.text_normal)
                                            .child(SharedString::from(label.clone()))
                                            .a11y_on_click(cx.listener(
                                                move |this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    if selected {
                                                        this.menu = None;
                                                        cx.notify();
                                                        return;
                                                    }
                                                    this.change_plugin_setting(
                                                        &cell,
                                                        PluginValue::Dropdown(picks.clone()),
                                                        window,
                                                        cx,
                                                    )
                                                },
                                            ))
                                    },
                                )),
                        ))
                    })
                    .into_any_element()
            }
            PluginControl::Slider {
                min,
                max,
                step,
                value,
            } => {
                let cells = slider_cells(*min, *max, *step);
                let width = (120. / cells.len() as f32).max(2.);
                let now = *value;
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-slider-{key}")))
                            .a11y_slider(
                                item.name.clone(),
                                item.desc.clone(),
                                Slider {
                                    value: now,
                                    min: *min,
                                    max: *max,
                                    step: *step,
                                    shown: shown_number(now).into(),
                                },
                                {
                                    let (view, cell) = (cx.entity().downgrade(), cell.clone());
                                    move |value, window, cx| {
                                        if !live {
                                            return;
                                        }
                                        view.update(cx, |this, cx| {
                                            this.click_dismissed_a_popover(cx);
                                            this.change_plugin_setting(
                                                &cell,
                                                PluginValue::Slider(value),
                                                window,
                                                cx,
                                            )
                                        })
                                        .ok();
                                    }
                                },
                            )
                            .a11y_disabled(!live)
                            .map(|d| keyboard_ring(d, ring, true, theme))
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(14.))
                            .children(cells.into_iter().enumerate().map(|(ix, at)| {
                                let cell = cell.clone();
                                div()
                                    .id(SharedString::from(format!("settings-step-{key}-{ix}")))
                                    .w(px(width))
                                    .h(px(4.))
                                    .bg(if at <= now {
                                        theme.tokens.slider_fill_background
                                    } else {
                                        theme.tokens.slider_track_background
                                    })
                                    .when(live, |d| {
                                        d.cursor_pointer().on_click(cx.listener(
                                            move |this, _, window, cx| {
                                                if this.click_dismissed_a_popover(cx) || at == now {
                                                    return;
                                                }
                                                this.change_plugin_setting(
                                                    &cell,
                                                    PluginValue::Slider(at),
                                                    window,
                                                    cx,
                                                )
                                            },
                                        ))
                                    })
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.tokens.text_muted)
                            .child(shown_number(now)),
                    )
                    .into_any_element()
            }
            // `button`, `button.mod-cta` (`--text-on-accent` on
            // `--interactive-accent`) and `button.mod-warning` (the error
            // colour as the ground).
            PluginControl::Button { text, cta, warning } => {
                let (cta, warning, cell) = (*cta, *warning, cell.clone());
                div()
                    .id(SharedString::from(format!("settings-button-{key}")))
                    .a11y_row_button(text.clone(), item.name.clone())
                    .a11y_disabled(!live)
                    .map(|d| keyboard_ring(d, ring, true, theme))
                    .px_3()
                    .py(px(3.))
                    .rounded_sm()
                    .border_1()
                    .text_size(px(12.))
                    .map(|d| {
                        if warning {
                            d.bg(theme.tokens.text_error)
                                .border_color(theme.tokens.text_error)
                                .text_color(theme.tokens.text_on_accent)
                        } else if cta {
                            d.bg(theme.tokens.interactive_accent)
                                .border_color(theme.tokens.interactive_accent)
                                .text_color(theme.tokens.text_on_accent)
                        } else {
                            d.bg(theme.tokens.interactive_normal)
                                .border_color(theme.tokens.background_modifier_border)
                                .text_color(theme.tokens.text_normal)
                        }
                    })
                    .child(SharedString::from(text.clone()))
                    .when(live, |d| {
                        d.cursor_pointer()
                            .when(!cta && !warning, |d| {
                                d.hover(|s| s.bg(theme.tokens.interactive_hover))
                            })
                            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.change_plugin_setting(&cell, PluginValue::Click, window, cx)
                            }))
                    })
                    .into_any_element()
            }
        };
        if live {
            face
        } else {
            div().opacity(0.5).child(face).into_any_element()
        }
    }

    fn set_number(&mut self, number: Number, value: i64, window: &Window, cx: &mut Context<Self>) {
        self.after_open_field(window, cx, move |this, cx| {
            let Some(state) = this.state.clone() else {
                return;
            };
            let value = value.clamp(number.min, number.max);
            if (number.read)(&state) != value {
                cx.emit(SettingsEvent::Changed(Box::new((number.write)(
                    &state, value,
                ))));
            }
            cx.notify();
        });
    }

    /// The option a dropdown shows: the one picked and remembered when it
    /// is the control's local option, else the one the file names.
    fn selected_of(&self, typed: Typed) -> usize {
        if self.local_pick == Some(typed.key) {
            if let Some(ix) = typed
                .options
                .iter()
                .position(|(_, v)| Some(*v) == typed.local)
            {
                return ix;
            }
        }
        self.state.as_ref().map(|s| typed.selected(s)).unwrap_or(0)
    }

    /// Picks the theme a Themes row names, writing `cssTheme`. Obsidian
    /// writes the empty string for Default rather than dropping the key.
    fn pick_theme(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        self.menu = None;
        let name = name.to_string();
        self.after_open_field(window, cx, move |this, cx| {
            let Some(state) = this.state.clone() else {
                return;
            };
            if state.appearance().css_theme.as_deref().unwrap_or_default() == name {
                cx.notify();
                return;
            }
            let mut next = state.appearance().clone();
            next.css_theme = Some(name);
            cx.emit(SettingsEvent::Changed(Box::new(SettingChange::Appearance(
                next,
            ))));
            cx.notify();
        });
    }

    /// "Restore default" beside the accent swatch: Obsidian writes the
    /// empty string, which is how it says "no accent set".
    fn reset_accent(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.after_open_field(window, cx, move |this, cx| {
            let Some(state) = this.state.clone() else {
                return;
            };
            if (ACCENT_COLOR.read)(&state).is_empty() {
                return;
            }
            cx.emit(SettingsEvent::Changed(Box::new((ACCENT_COLOR.write)(
                &state, "",
            ))));
            cx.notify();
        });
    }

    /// Writes the option a dropdown's row names. The value comes from the
    /// same table the control reads through, so the two cannot drift.
    fn pick(&mut self, typed: Typed, option: usize, window: &Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.after_open_field(window, cx, move |this, cx| {
            let Some(state) = this.state.clone() else {
                return;
            };
            let Some((_, value)) = typed.options.get(option) else {
                return;
            };
            // The pick the file cannot hold: remembered, not written.
            if typed.local == Some(*value) {
                this.local_pick = Some(typed.key);
                cx.notify();
                return;
            }
            this.local_pick = None;
            if (typed.read)(&state) != *value {
                cx.emit(SettingsEvent::Changed(Box::new((typed.write)(
                    &state, value,
                ))));
            }
            cx.notify();
        });
    }

    /// One row of a section. `nth` is how many rows before it in the same
    /// list are called what it is ([`rows_called_the_same`]): a row's id is
    /// made of its title, and two rows under one id would be one node to
    /// assistive technology, which gpui refuses (a panic in a debug build,
    /// the second control dropped from the tree in a release one). Two
    /// installed plugins of one name and version are such rows, and so are
    /// two headings a plugin gives one name.
    fn render_item(
        &self,
        item: &Item,
        nth: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if item.heading {
            return div()
                .id(row_id("settings-heading", &item.name, nth))
                .a11y_heading(item.name.clone(), 2)
                .pt_5()
                .pb_1()
                .text_size(px(15.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.tokens.text_normal)
                .child(item.name.clone())
                .into_any_element();
        }
        // A navigable row is `tappable`: the whole row opens the page, not
        // only the chevron at its end.
        let page = item.page;
        let ring = self.ring_on(&item.name, nth);
        div()
            .id(row_id("settings-row", &item.name, nth))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_6()
            .py(px(10.))
            .border_t_1()
            .border_color(theme.tokens.background_modifier_border)
            .when_some(page, |d, page| {
                // The whole row is the control: a button named by the row,
                // which is what Obsidian's focusable `mod-navigable` row
                // reads as from its contents.
                d.a11y_button(item.name.clone())
                    .a11y_described(item.desc.clone())
                    // Inside the row: it is as wide as the list, which
                    // clips what is drawn past its sides.
                    .map(|d| keyboard_ring(d, ring == Some(Part::Main), true, theme))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .a11y_on_click(cx.listener(move |this, _, window, cx| {
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.open_page(page, window, cx)
                    }))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                // A title wider than the column (a long
                                // manifest name's) wraps inside it rather
                                // than running under the control.
                                div()
                                    .min_w_0()
                                    .text_size(px(14.))
                                    .text_color(theme.tokens.text_normal)
                                    .child(item.name.clone()),
                            )
                            .children(item.honored.tag().map(|tag| {
                                div()
                                    .flex_shrink_0()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(theme.tokens.background_modifier_border)
                                    .text_size(px(10.))
                                    .text_color(theme.tokens.text_faint)
                                    .child(tag)
                            })),
                    )
                    .when(!item.desc.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.tokens.text_muted)
                                .child(item.desc.clone()),
                        )
                    })
                    // A chosen app icon stands in for its row's description,
                    // 64 px square (an `<img width=64 height=64>` there).
                    .when_some(
                        matches!(item.control, Control::AppIcon(_))
                            .then(|| self.app_icon.preview.clone())
                            .flatten(),
                        |d, image| d.child(gpui::img(image).size(px(64.))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .children(item.folder.map(|name| {
                        self.folder_button(
                            "settings-folder-themes",
                            name,
                            "Open themes folder",
                            theme,
                            cx,
                        )
                        .map(|d| keyboard_ring(d, ring == Some(Part::Folder), true, theme))
                    }))
                    .children(item.cog.map(|page| {
                        self.cog_button(page, theme, cx)
                            .map(|d| keyboard_ring(d, ring == Some(Part::Cog), true, theme))
                    }))
                    .children(item.gear.map(|tab| {
                        self.gear_button(tab, theme, cx)
                            .map(|d| keyboard_ring(d, ring == Some(Part::Gear), true, theme))
                    }))
                    .child(self.render_control(item, ring, theme, cx)),
            )
            .into_any_element()
    }

    /// A `lucide-settings` clickable icon that opens one of the pages.
    fn cog_button(
        &self,
        page: Page,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(format!("settings-cog-{}", page.title())))
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .child(crate::assets::icon(
                "settings",
                16.,
                theme.tokens.icon_color,
            ))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if this.click_dismissed_a_popover(cx) {
                    return;
                }
                this.open_page(page, window, cx)
            }))
    }

    /// The options gear on a community plugin's row: a `lucide-settings`
    /// clickable icon that opens the plugin's own tab.
    fn gear_button(
        &self,
        tab: Tab,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(format!("settings-gear-{}", tab.id())))
            .a11y_button("Options")
            .a11y_described(self.tab_title(tab))
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .tooltip(crate::canvas::menu::tooltip("Options"))
            .child(crate::assets::icon(
                "settings",
                16.,
                theme.tokens.icon_color,
            ))
            .a11y_on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if this.click_dismissed_a_popover(cx) {
                    return;
                }
                this.select_tab(tab, window, cx)
            }))
    }

    /// A `lucide-folder-open` clickable icon that opens one of the
    /// `.obsidian` subfolders in the desktop's file manager.
    fn folder_button(
        &self,
        id: &'static str,
        folder: &'static str,
        label: &'static str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .a11y_button(label)
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .child(crate::assets::icon(
                "folder-open",
                16.,
                theme.tokens.icon_color,
            ))
            .tooltip(crate::canvas::menu::tooltip(label))
            .a11y_on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if this.click_dismissed_a_popover(cx) {
                    return;
                }
                this.open_css_folder(folder, cx)
            }))
    }

    /// The CSS snippets page: the titlebar's back chevron is drawn by the
    /// modal's own header, so this is the two buttons, the search box and
    /// one toggle row per snippet. Obsidian's reload button re-reads the
    /// folder and its folder button opens it in the file manager.
    fn render_snippets_page(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let query = self.snippet_search.read(cx).text().to_string();
        let rows: Vec<Item> = match self.state.as_ref() {
            Some(state) => Self::snippet_items(state, &self.css, &query),
            None => Vec::new(),
        };
        let button =
            |id: &'static str,
             icon: &'static str,
             label: &'static str,
             theme: &Theme,
             cx: &mut Context<Self>,
             on_click: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                div()
                    .id(id)
                    .a11y_button(label)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.))
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .child(crate::assets::icon(icon, 16., theme.tokens.icon_color))
                    .tooltip(crate::canvas::menu::tooltip(label))
                    .a11y_on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        on_click(this, window, cx)
                    }))
            };
        let mut list = div()
            .id("settings-snippets")
            .overflow_y_scroll()
            .size_full();
        if rows.is_empty() {
            list = list.child(
                div()
                    .py_4()
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_muted)
                    .child(if query.trim().is_empty() {
                        "No snippets found."
                    } else {
                        "No snippets match."
                    }),
            );
        }
        for (item, nth) in rows.iter().zip(rows_called_the_same(&rows)) {
            list = list.child(self.render_item(item, nth, theme, cx));
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .pb_2()
                    .child(button(
                        "settings-snippets-reload",
                        "refresh-cw",
                        "Reload snippets",
                        theme,
                        cx,
                        |this, _, cx| this.reload_css_folders(cx),
                    ))
                    .child(self.folder_button(
                        "settings-snippets-folder",
                        "snippets",
                        "Open snippets folder",
                        theme,
                        cx,
                    )),
            )
            .child(div().pb_2().child(self.snippet_search.clone()))
            .child(div().flex_1().min_h_0().child(list))
    }

    /// The rules as `app.json` has them.
    fn exclusions(&self) -> Vec<String> {
        self.state
            .as_ref()
            .map(|s| s.app().ignore_filters().to_vec())
            .unwrap_or_default()
    }

    /// Writes a new rule list to `app.json`; the last one deleted leaves
    /// `"userIgnoreFilters": null`, as Obsidian writes it.
    fn write_exclusions(&mut self, next: Vec<String>, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let mut config = state.app().clone();
        config.set_ignore_filters(next);
        cx.emit(SettingsEvent::Changed(Box::new(SettingChange::App(config))));
    }

    /// The Add exclusion form's suggestions for what is typed.
    fn exclusion_offers(&self, cx: &App) -> Vec<scoria_search::Offer> {
        let typed = self.exclusion_input.read(cx).text().to_string();
        match self.state.as_ref() {
            Some(state) => scoria_search::exclude::offers(state.vault().folders(), &typed),
            None => Vec::new(),
        }
    }

    fn open_exclusion_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exclusion_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.exclusion_selected = 0;
        self.adding_exclusion = true;
        window.focus(&self.exclusion_input.focus_handle(cx), cx);
        cx.notify();
    }

    fn close_exclusion_form(&mut self, cx: &mut Context<Self>) {
        self.adding_exclusion = false;
        cx.notify();
    }

    fn move_exclusion_selection(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.exclusion_offers(cx).len();
        if n == 0 {
            return;
        }
        self.exclusion_selected =
            (self.exclusion_selected as isize + by).rem_euclid(n as isize) as usize;
        cx.notify();
    }

    /// Adds the rule a suggestion stands for and closes the form; a blank
    /// `+` row adds nothing and leaves the form open, as Obsidian's did.
    fn pick_exclusion(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(rule) = self.exclusion_offers(cx).get(ix).and_then(|o| o.rule()) else {
            return;
        };
        self.add_exclusion(rule, cx);
    }

    /// Done: what is typed, untrimmed, unless it is blank.
    fn submit_exclusion(&mut self, cx: &mut Context<Self>) {
        let typed = self.exclusion_input.read(cx).text().to_string();
        if let Some(rule) = scoria_search::exclude::added_rule(&typed) {
            self.add_exclusion(rule, cx);
        }
    }

    /// Appends a rule, a duplicate included: Obsidian 1.15.1 kept both.
    fn add_exclusion(&mut self, rule: String, cx: &mut Context<Self>) {
        let mut next = self.exclusions();
        next.push(rule);
        self.adding_exclusion = false;
        self.write_exclusions(next, cx);
        cx.notify();
    }

    /// "Excluded files", the page Obsidian 1.15.1's Files and links row
    /// opens (probed 2026-11-16, `excluded-files.mjs` steps s08 and s09):
    /// a + "Add exclusion..." over one row per rule, each with a `lucide-x`
    /// "Delete", or "No exclusions added." when there are none. The + opens
    /// the Add exclusion form, which Obsidian draws as a modal over
    /// Settings and Scoria as a card at the top of the page: a field whose
    /// suggestions are the vault's folders and the text as typed, the line
    /// of help, and Done and Cancel.
    fn render_excluded_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let rules = self.exclusions();
        let icon_button = |id: SharedString, icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .a11y_button(label)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                .tooltip(crate::canvas::menu::tooltip(label))
                .child(crate::assets::icon(icon, 16., theme.tokens.icon_color))
        };
        let mut page = div()
            .id("settings-excluded")
            .overflow_y_scroll()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex().flex_row().justify_end().pb_2().child(
                icon_button("settings-excluded-add".into(), "plus", "Add exclusion...").on_click(
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        if this.click_dismissed_a_popover(cx) {
                            return;
                        }
                        this.open_exclusion_form(window, cx);
                    }),
                ),
            ));
        if self.adding_exclusion {
            page = page.child(self.render_exclusion_form(theme, cx));
        }
        if rules.is_empty() {
            page = page.child(
                div()
                    .py(px(10.))
                    .border_t_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(14.))
                    .text_color(theme.tokens.text_muted)
                    .child("No exclusions added."),
            );
        }
        for (ix, rule) in rules.iter().enumerate() {
            let without: Vec<String> = rules
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != ix)
                .map(|(_, r)| r.clone())
                .collect();
            page = page.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py(px(6.))
                    .border_t_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme.tokens.text_normal)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(SharedString::from(rule.clone())),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("settings-excluded-delete-{ix}")),
                            "x",
                            "Delete",
                        )
                        // Which rule: every row's button is "Delete".
                        .a11y_described(rule.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) {
                                return;
                            }
                            this.write_exclusions(without.clone(), cx);
                            cx.notify();
                        })),
                    ),
            );
        }
        page
    }

    /// "Ribbon menu configuration", the page Obsidian 1.15.1's Interface
    /// row opens (`2026-12-12-interface-tab.json`, `s04`): a
    /// `setting-group mod-list` with one row per ribbon button in ribbon
    /// order, its icon, its name, a `lucide-x` "Delete" and a `lucide-menu`
    /// "Drag to rearrange" handle; once a button is deleted, a second group
    /// headed "Other ribbon items" holds it as a tappable row of icon and
    /// name. Delete writes at once and the ribbon loses the button; a click
    /// on an Other ribbon items row puts it back in its old place
    /// (`2026-12-26-graph-screenshot-ribbon-drag.json`, `s04`). Holding a
    /// handle draws the rows in the order letting go would leave, as the
    /// Command palette tab's pins do ([`pin_drop_index`]); let go, the
    /// button takes the place of the row it was over, `workspace.json` is
    /// written and the ribbon follows (`s03`). The handle is a mouse
    /// control only, `tabindex="-1"` in Obsidian, whose arrow keys, Space
    /// and Enter on it moved nothing (`s03` `afterKeys`).
    fn render_ribbon_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        // The button came up, over the rows or anywhere else: the drag is
        // over and nothing else says so.
        if self.ribbon_drag.is_some() && !cx.has_active_drag() {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| this.drop_ribbon(cx));
            });
        }
        let held = self
            .ribbon_drag
            .filter(|_| cx.has_active_drag())
            .map(|(plugin, _)| plugin);
        let other = self.ribbon_lists().1;
        let on = self.shown_ribbon();
        let count = on.len();
        let t = &theme.tokens;
        let control = |id: SharedString, icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .a11y_button(label)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_sm()
                .tooltip(crate::canvas::menu::tooltip(label))
                .child(crate::assets::icon(icon, 16., t.icon_color))
        };
        let row = |item: &crate::ribbon::Item| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .py(px(6.))
                .border_t_1()
                .border_color(t.background_modifier_border)
                // `.setting-item-icon`, then `.setting-item-name`.
                .child(crate::assets::icon(item.icon, 18., t.icon_color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(14.))
                        .text_color(t.text_normal)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(item.label),
                )
        };
        let page = div()
            .id("settings-ribbon")
            .overflow_y_scroll()
            .size_full()
            .flex()
            .flex_col();
        // The rows on the ribbon alone, so that their box is what a held
        // handle is measured against.
        let mut rows = div()
            .id("settings-ribbon-rows")
            .flex()
            .flex_col()
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<RibbonMove>, _, cx| {
                    let over = pin_drop_index(
                        f32::from(event.event.position.y),
                        f32::from(event.bounds.top()),
                        f32::from(event.bounds.size.height),
                        count,
                    );
                    let next = Some((event.drag(cx).plugin, over));
                    if this.ribbon_drag != next {
                        this.ribbon_drag = next;
                        cx.notify();
                    }
                }),
            );
        for item in &on {
            let plugin = item.plugin;
            let drag = RibbonMove {
                plugin,
                label: item.label,
            };
            rows = rows.child(
                row(item)
                    // The held row is an empty place among the others
                    // (`drag-ghost-hidden`): its name is under the pointer.
                    .when(held == Some(plugin), |d| d.invisible())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(
                                control(
                                    SharedString::from(format!("settings-ribbon-delete-{plugin}")),
                                    "x",
                                    "Delete",
                                )
                                // Which button: every row's is "Delete".
                                .a11y_described(item.label)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.background_modifier_hover))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if this.click_dismissed_a_popover(cx) {
                                            return;
                                        }
                                        cx.emit(SettingsEvent::Ribbon {
                                            plugin,
                                            hidden: true,
                                        });
                                    },
                                )),
                            )
                            // `mod-drag-handle`.
                            .child(
                                control(
                                    SharedString::from(format!("settings-ribbon-drag-{plugin}")),
                                    "menu",
                                    "Drag to rearrange",
                                )
                                .a11y_described(item.label)
                                // A mouse control only: Obsidian's handle is
                                // `tabindex="-1"` and no key moved a row, so
                                // assistive technology is told it does
                                // nothing rather than offered a button that
                                // does not act; the mouse still drags it.
                                .a11y_disabled(true)
                                .cursor_grab()
                                .hover(|s| s.bg(t.background_modifier_hover))
                                .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone())),
                            ),
                    ),
            );
        }
        let mut page = page.child(rows);
        if !other.is_empty() {
            // `.setting-item-heading` of the second `setting-group`.
            page = page.child(
                div()
                    .pt(px(18.))
                    .pb(px(6.))
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text_normal)
                    .child("Other ribbon items"),
            );
            for item in &other {
                let plugin = item.plugin;
                page = page.child(
                    // `setting-item mod-action tappable`: the row is the
                    // control.
                    // A button named by the row, as a row that opens a
                    // page is: without a node a client that deleted a
                    // button could not put it back.
                    row(item)
                        .id(SharedString::from(format!(
                            "settings-ribbon-other-{plugin}"
                        )))
                        .a11y_button(item.label)
                        .a11y_described("Other ribbon items")
                        .cursor_pointer()
                        .hover(|s| s.bg(t.background_modifier_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) {
                                return;
                            }
                            cx.emit(SettingsEvent::Ribbon {
                                plugin,
                                hidden: false,
                            });
                        })),
                );
            }
        }
        page
    }

    /// The Add exclusion form: Obsidian's `mod-form-sheet` modal's title,
    /// field, help line and two buttons, with the field's suggestions under
    /// it.
    fn render_exclusion_form(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let offers = self.exclusion_offers(cx);
        let selected = self.exclusion_selected.min(offers.len().saturating_sub(1));
        let mut list = div().flex().flex_col().py_1();
        for (ix, offer) in offers.iter().enumerate() {
            let (text, ranges) = match offer {
                scoria_search::Offer::Folder { path, ranges } => (path.clone(), ranges.clone()),
                scoria_search::Offer::Typed(t) => (format!("+ {t}"), Vec::new()),
            };
            let highlights: Vec<_> = ranges
                .into_iter()
                .map(|r| {
                    (
                        r,
                        gpui::HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            ..gpui::HighlightStyle::default()
                        },
                    )
                })
                .collect();
            list = list.child(
                div()
                    .id(("settings-excluded-offer", ix))
                    .px_2()
                    .py(px(3.))
                    .rounded_sm()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(theme.tokens.text_normal)
                    .when(ix == selected, |d| {
                        d.bg(theme.tokens.background_modifier_hover)
                    })
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .child(
                        gpui::StyledText::new(SharedString::from(text)).with_highlights(highlights),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pick_exclusion(ix, cx);
                    })),
            );
        }
        let button = |id: &'static str, label: &'static str, cta: bool| {
            div()
                .id(id)
                .px_3()
                .py(px(4.))
                .rounded_md()
                .cursor_pointer()
                .text_size(px(13.))
                .when(cta, |d| {
                    d.bg(theme.tokens.interactive_accent)
                        .text_color(theme.tokens.text_on_accent)
                })
                .when(!cta, |d| {
                    d.bg(theme.tokens.background_modifier_hover)
                        .text_color(theme.tokens.text_normal)
                })
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .mb_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .bg(theme.tokens.background_secondary)
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.tokens.text_normal)
                    .child("Add exclusion"),
            )
            .child(self.exclusion_input.clone())
            .child(list)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_muted)
                    .child("Enter a path or a regular expression, e.g. /daily-.*/"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("settings-excluded-done", "Done", true).on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.stop_propagation();
                                this.submit_exclusion(cx);
                            },
                        )),
                    )
                    .child(
                        button("settings-excluded-cancel", "Cancel", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_exclusion_form(cx);
                            },
                        )),
                    ),
            )
    }

    /// "Spellcheck dictionary": the custom words, one row each, the word
    /// and a `lucide-x` "Remove from dictionary" before it, as Obsidian's
    /// `spellchecker-dictionary-item` rows have them (probed 2026-11-15).
    fn render_dictionary_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let words = crate::spellcheck::custom_words(cx);
        let mut list = div()
            .id("settings-spell-dictionary")
            .overflow_y_scroll()
            .size_full()
            .flex()
            .flex_col();
        if words.is_empty() {
            list = list.child(
                div()
                    .py_4()
                    .text_size(px(12.))
                    .text_color(theme.tokens.text_muted)
                    .child("No words added."),
            );
        }
        for (ix, word) in words.into_iter().enumerate() {
            let remove = word.clone();
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .py(px(2.))
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-spell-remove-{ix}")))
                            .a11y_button("Remove from dictionary")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(20.))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                            .tooltip(crate::canvas::menu::tooltip("Remove from dictionary"))
                            .child(crate::assets::icon("x", 14., theme.tokens.icon_color))
                            .a11y_on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                crate::spellcheck::remove_word(&remove, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme.tokens.text_normal)
                            .child(word),
                    ),
            );
        }
        list
    }

    /// "Spellcheck languages": the chosen languages as pills, a restore
    /// icon away from the default, and the "+" dropdown of the others a
    /// dictionary was found for.
    fn render_languages(
        &self,
        item: &Item,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        const KEY: &str = "spellcheck-languages";
        let chosen = crate::spellcheck::languages(cx);
        let missing = crate::spellcheck::missing(cx);
        let others: Vec<String> = crate::spellcheck::available(cx)
            .into_iter()
            .filter(|a| !chosen.iter().any(|c| c.eq_ignore_ascii_case(a)))
            .collect();
        let several = chosen.len() > 1;
        let mut pills = Vec::new();
        for (ix, code) in chosen.iter().enumerate() {
            let without: Vec<String> = chosen.iter().filter(|c| *c != code).cloned().collect();
            let absent = missing.iter().any(|m| m == code);
            let name = crate::spellcheck::display_name(code);
            let label = if absent {
                format!("{name} (no dictionary)")
            } else {
                name
            };
            pills.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px(px(6.))
                    .py(px(1.))
                    .rounded_sm()
                    .bg(theme.tokens.background_modifier_hover)
                    .text_size(px(12.))
                    .text_color(if absent {
                        theme.tokens.text_faint
                    } else {
                        theme.tokens.text_normal
                    })
                    .child(SharedString::from(label))
                    .when(several, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-spell-lang-remove-{ix}"
                                )))
                                .cursor_pointer()
                                .child(crate::assets::icon("x", 12., theme.tokens.icon_color))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if this.click_dismissed_a_popover(cx) {
                                        return;
                                    }
                                    crate::spellcheck::set_languages(without.clone(), cx);
                                    cx.notify();
                                })),
                        )
                    }),
            );
        }
        let open = self.menu == Some(KEY);
        let at_default = chosen == scoria_spell::default_languages();
        let mut rows = Vec::new();
        let offered = others.len();
        for (ix, code) in others.into_iter().enumerate() {
            let mut next = chosen.clone();
            next.push(code.clone());
            rows.push(
                div()
                    .id(SharedString::from(format!("settings-option-{KEY}-{ix}")))
                    .a11y_option(
                        crate::spellcheck::display_name(&code),
                        (ix + 1, offered),
                        false,
                    )
                    .px_3()
                    .py_1()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .text_color(theme.tokens.text_normal)
                    .child(SharedString::from(crate::spellcheck::display_name(&code)))
                    .a11y_on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.menu = None;
                        crate::spellcheck::set_languages(next.clone(), cx);
                        cx.notify();
                    })),
            );
        }
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex().flex_row().flex_wrap().gap_1().children(pills))
            .when(!at_default, |d| {
                d.child(
                    div()
                        .id("settings-spell-lang-restore")
                        .a11y_button("Restore default")
                        .a11y_described(item.name.clone())
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(24.))
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        .tooltip(crate::canvas::menu::tooltip("Restore default"))
                        .child(crate::assets::icon(
                            "rotate-ccw",
                            16.,
                            theme.tokens.icon_color,
                        ))
                        .a11y_on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if this.click_dismissed_a_popover(cx) {
                                return;
                            }
                            crate::spellcheck::set_languages(scoria_spell::default_languages(), cx);
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("settings-menu-spellcheck-languages")
                            // Obsidian's `<select>` shows "+" and so holds it.
                            .a11y_combo_box(ComboBox {
                                name: item.name.clone(),
                                description: item.desc.clone(),
                                value: "+".into(),
                                expanded: open,
                                disabled: false,
                            })
                            .px_2()
                            .py(px(3.))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(theme.tokens.dropdown_background)
                            .border_1()
                            .border_color(theme.tokens.background_modifier_border)
                            .text_size(px(12.))
                            .text_color(theme.tokens.text_normal)
                            .child("+")
                            .a11y_on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if this.click_dismissed_a_popover(cx) {
                                    return;
                                }
                                this.commit_field(cx);
                                this.menu = Some(KEY);
                                cx.notify();
                            })),
                    )
                    .when(open, |d| {
                        // Deferred, or the rows after this one paint over it.
                        d.child(deferred(
                            div()
                                .id("settings-spell-lang-options")
                                .a11y_list_box(offered)
                                .absolute()
                                .top(px(26.))
                                .right(px(0.))
                                .min_w(px(200.))
                                .max_h(px(300.))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .bg(theme.tokens.background_secondary)
                                .border_1()
                                .border_color(theme.tokens.background_modifier_border)
                                .rounded_md()
                                .shadow_lg()
                                .py_1()
                                .children(rows),
                        ))
                    }),
            )
            .into_any_element()
    }

    /// Writes one edit of a font page's list to `appearance.json`; an edit
    /// that changes nothing writes nothing.
    fn edit_fonts(&mut self, slot: FontSlot, edit: FontEdit, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let current = state.appearance().clone();
        let Some(next) = edit.apply(&slot.read(&current)) else {
            return;
        };
        cx.emit(SettingsEvent::Changed(Box::new(SettingChange::Appearance(
            slot.write(&current, &next),
        ))));
    }

    /// A font page, as Obsidian 1.14.5 draws one (probed 2026-11-04,
    /// `font-pages.mjs`): a line saying what the list does, the families
    /// applied — each in its own face, with a Delete button and a drag
    /// handle, and a warning under one the machine lacks — then the
    /// "Enter font name..." box over the installed families, each drawn in
    /// itself. Picking one appends it to the list and takes it out of the
    /// lower card. The installed list is a `uniform_list`, so only the rows
    /// on screen load their face.
    fn render_font_page(&self, slot: FontSlot, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let applied = self
            .state
            .as_ref()
            .map(|s| slot.read(&s.appearance()))
            .unwrap_or_default();
        let query = self.font_search.read(cx).text().to_string();
        let (typed, offered) = font_choices(fonts::installed(), &applied, &query);
        let border = theme.tokens.background_modifier_border;
        let hover = theme.tokens.background_modifier_hover;
        let warning = theme.tokens.text_warning;
        let normal = theme.tokens.text_normal;
        let missing = move |family: &str| {
            (!fonts::is_installed(family)).then(|| {
                div()
                    .text_size(px(12.))
                    .text_color(warning)
                    .child("This font is not detected on your system.")
            })
        };
        let family_name = move |family: &str| {
            div()
                .text_size(px(14.))
                .text_color(normal)
                .font_family(SharedString::from(family.to_string()))
                .child(SharedString::from(family.to_string()))
        };
        let icon_button = |id: (&'static str, usize), icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .a11y_button(label)
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_sm()
                .hover(move |s| s.bg(hover))
                .child(crate::assets::icon(icon, 16., theme.tokens.icon_color))
                .tooltip(crate::canvas::menu::tooltip(label))
        };
        let mut applied_list = div().flex().flex_col();
        for (ix, family) in applied.iter().enumerate() {
            let drag = FontMove {
                from: ix,
                family: family.clone().into(),
            };
            applied_list = applied_list.child(
                div()
                    .id(("settings-font-applied", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py(px(8.))
                    .border_t_1()
                    .border_color(border)
                    .drag_over::<FontMove>(move |s, _, _, _| s.bg(hover))
                    .on_drop(cx.listener(move |this, drag: &FontMove, _, cx| {
                        this.edit_fonts(
                            slot,
                            FontEdit::Move {
                                from: drag.from,
                                to: ix,
                            },
                            cx,
                        )
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .child(family_name(family))
                            .children(missing(family)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(
                                icon_button(("settings-font-delete", ix), "x", "Delete")
                                    // Which font: every row's is "Delete".
                                    .a11y_described(family.to_string())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.edit_fonts(slot, FontEdit::Remove(ix), cx)
                                    })),
                            )
                            .child(
                                icon_button(
                                    ("settings-font-drag", ix),
                                    "menu",
                                    "Drag to rearrange",
                                )
                                .a11y_described(family.to_string())
                                .cursor_grab()
                                .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone())),
                            ),
                    ),
            );
        }
        // The typed name, offered first: a family Scoria cannot see may
        // still be one a theme or another machine has.
        let typed_row = typed.map(|name| {
            div()
                .id("settings-font-typed")
                .flex()
                .flex_col()
                .gap(px(2.))
                .py(px(8.))
                .border_t_1()
                .border_color(border)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(family_name(&name))
                .children(missing(&name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_fonts(slot, FontEdit::Add(name.clone()), cx)
                }))
        });
        let rows = Arc::new(offered);
        let count = rows.len();
        let list = uniform_list(
            "settings-font-installed",
            count,
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| rows.get(ix).cloned())
                    .map(|family| {
                        let name: SharedString = family.clone().into();
                        div()
                            .id(name.clone())
                            .flex()
                            .items_center()
                            .w_full()
                            .h(px(36.))
                            .border_t_1()
                            .border_color(border)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(normal)
                                    .font_family(name.clone())
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(name),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.edit_fonts(slot, FontEdit::Add(family.clone()), cx)
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.font_scroll)
        .flex_1()
        .min_h_0();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .pb_3()
                    .text_size(px(14.))
                    .text_color(theme.tokens.text_muted)
                    .child(if applied.is_empty() {
                        "No custom font is applied right now. Add one below."
                    } else {
                        "The first font from this list that is available on your system will be applied."
                    }),
            )
            .when(!applied.is_empty(), |d| d.child(applied_list.pb_4()))
            .child(div().pb_2().child(self.font_search.clone()))
            .children(typed_row)
            .child(list)
    }

    /// Opens `themes/` or `snippets/` in the desktop's file manager,
    /// creating it first: Obsidian's two folder buttons do that, and a
    /// vault that has never had a snippet has no folder to open.
    fn open_css_folder(&mut self, name: &'static str, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let dir = state.root.join(state.config_dir()).join(name);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| format!("{}: {e}", dir.display()))
                        .and_then(|()| crate::file_menu::open_folder(&dir))
                })
                .await;
            if let Err(err) = result {
                this.update(cx, |_, cx| {
                    cx.emit(SettingsEvent::Report(format!(
                        "The {name} folder could not be opened: {err}"
                    )))
                })
                .ok();
            }
        })
        .detach();
    }

    fn render_hotkey_rows(
        &mut self,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = cx.global::<Theme>().clone();
        let counts = self.chord_counts();
        let total = self.hotkey_rows.len();
        let danger = theme.callout_color("danger");
        range
            .filter_map(|ix| {
                let c = self.all_commands.get(*self.hotkey_rows.get(ix)?)?;
                let capturing = self.capturing.as_deref() == Some(c.id.as_str());
                let id = c.id.clone();
                let chips: Vec<gpui::AnyElement> = c
                    .hotkeys
                    .iter()
                    .enumerate()
                    .map(|(hix, h)| {
                        let duplicate = keystroke(h)
                            .and_then(|k| counts.get(&k))
                            .is_some_and(|n| *n > 1);
                        let mut chip = hotkey_chip(hotkey_label(h), &theme)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1();
                        if duplicate {
                            chip = chip.border_color(danger).text_color(danger);
                        } else if c.custom {
                            chip = chip
                                .border_color(theme.tokens.interactive_accent)
                                .text_color(theme.tokens.text_normal);
                        }
                        let id = id.clone();
                        let hotkey = h.clone();
                        chip.child(
                            div()
                                .id(SharedString::from(format!("hotkey-remove-{}-{hix}", c.id)))
                                .a11y_button("Delete hotkey")
                                .a11y_described(hotkey_label(h))
                                .map(|d| {
                                    let here = Stop::HotkeyDelete(c.id.clone(), hix);
                                    keyboard_ring(d, self.kb.as_ref() == Some(&here), true, &theme)
                                })
                                .cursor_pointer()
                                .text_color(theme.tokens.text_faint)
                                .hover(|s| s.text_color(theme.tokens.text_normal))
                                .a11y_on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_hotkey(&id, hotkey.clone(), cx)
                                }))
                                .child("×"),
                        )
                        .into_any_element()
                    })
                    .collect();
                let icon = |name: String, glyph: &'static str, theme: &Theme| {
                    div()
                        .id(SharedString::from(name))
                        .w(px(22.))
                        .h(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_size(px(14.))
                        .text_color(theme.tokens.text_muted)
                        .hover(|s| {
                            s.bg(theme.tokens.background_modifier_hover)
                                .text_color(theme.tokens.text_normal)
                        })
                        .child(glyph)
                };
                let add = {
                    let id = c.id.clone();
                    icon(format!("hotkey-add-{}", c.id), "⊕", &theme)
                        .a11y_button("Customize this command")
                        .a11y_described(c.name.clone())
                        .map(|d| {
                            let here = Stop::HotkeyAdd(c.id.clone());
                            keyboard_ring(d, self.kb.as_ref() == Some(&here), true, &theme)
                        })
                        .a11y_on_click(cx.listener(move |this, _, window, cx| {
                            this.start_capture(id.clone(), window, cx)
                        }))
                };
                let restore =
                    c.custom.then(|| {
                        let id = c.id.clone();
                        icon(format!("hotkey-restore-{}", c.id), "↺", &theme)
                            .a11y_button("Restore default")
                            .a11y_described(c.name.clone())
                            .map(|d| {
                                let here = Stop::HotkeyRestore(c.id.clone());
                                keyboard_ring(d, self.kb.as_ref() == Some(&here), true, &theme)
                            })
                            .a11y_on_click(cx.listener(move |this, _, _, cx| {
                                this.restore_default_hotkeys(&id, cx)
                            }))
                    });
                // The row says its hotkeys as its description, the text
                // Obsidian's row holds after its name: "Ctrl + B", "Blank",
                // and "Press hotkey..." while it waits for one.
                let mut said: Vec<String> = c
                    .hotkeys
                    .iter()
                    .map(|h| hotkey_label(h).to_string())
                    .collect();
                if capturing {
                    said.push("Press hotkey...".into());
                    said.push(CAPTURE_HINT.into());
                } else if said.is_empty() {
                    said.push("Blank".into());
                }
                Some(
                    div()
                        .id(("hotkey-row", ix))
                        .a11y_list_item(c.name.clone(), (ix + 1, total))
                        .a11y_described(said.join(", "))
                        .w_full()
                        .h(px(36.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .border_t_1()
                        .border_color(theme.tokens.background_modifier_border)
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.tokens.text_normal)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(SharedString::from(c.name.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .gap_1()
                                .when(chips.is_empty() && !capturing, |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(theme.tokens.text_faint)
                                            .child("Blank"),
                                    )
                                })
                                .children(chips)
                                .when(capturing, |d| {
                                    d.child(
                                        hotkey_chip("Press hotkey...".into(), &theme)
                                            .border_color(theme.tokens.interactive_accent)
                                            .text_color(theme.tokens.text_normal),
                                    )
                                    // Scoria's: every key but Escape is
                                    // recorded, Tab and Space included, so
                                    // the way out is said where the chord
                                    // goes.
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(theme.tokens.text_faint)
                                            .child(CAPTURE_HINT),
                                    )
                                })
                                .children(restore)
                                .child(add),
                        ),
                )
            })
            .collect()
    }

    fn render_hotkeys(&mut self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let filter = self.hotkey_filter;
        let count = self.hotkey_rows.len();
        let mut filters = div().flex().flex_row().gap_1().py_2();
        for f in HotkeyFilter::ALL {
            let f = *f;
            let active = f == filter;
            filters = filters.child(
                div()
                    .id(SharedString::from(format!("hotkey-filter-{}", f.label())))
                    .a11y_toggle_button(f.label(), active)
                    .map(|d| keyboard_ring(d, self.kb == Some(Stop::HotkeyChip(f)), true, theme))
                    .px_2()
                    .py(px(2.))
                    .rounded_sm()
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(if active {
                        theme.tokens.text_normal
                    } else {
                        theme.tokens.text_muted
                    })
                    .when(active, |d| d.bg(theme.tokens.background_modifier_hover))
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .a11y_on_click(cx.listener(move |this, _, _, cx| {
                        this.hotkey_filter = f;
                        this.refresh_hotkeys(cx);
                    }))
                    .child(f.label()),
            );
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.hotkey_search.clone())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(filters)
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.tokens.text_muted)
                            .child(SharedString::from(format!("{count} commands"))),
                    ),
            )
            .child(
                // The list's node: a `uniform_list` cannot have one itself.
                div()
                    .id("hotkey-list")
                    .a11y_list(count)
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        uniform_list("hotkeys", count, cx.processor(Self::render_hotkey_rows))
                            .track_scroll(&self.hotkey_scroll)
                            .flex_1(),
                    ),
            )
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A committed or cancelled field stops being rendered while gpui
        // still has the focus on it, and a focus on an element no frame
        // contains dispatches nothing: every later keystroke, Escape
        // included, falls outside every key context and the window goes
        // keyboard-dead. The events that close a field arrive through a
        // subscription, which has no window to hand `focus_tab`, so the
        // frame that drops the input is where the focus goes back.
        if self.editing.is_none() && self.field.focus_handle(cx).is_focused(window) {
            self.focus_tab(window, cx);
        }
        // The same for the question once it is answered.
        if !self.confirming && self.confirm.focus_handle(cx).contains_focused(window, cx) {
            self.focus_tab(window, cx);
        }
        // And the "Add a command..." suggester once it has gone.
        if !self.adding_pin
            && self
                .pin_chooser
                .focus_handle(cx)
                .contains_focused(window, cx)
        {
            self.focus_tab(window, cx);
        }
        // And for the file suggester's box, which any click that closes a
        // popover takes away with `menu`.
        if self
            .file_pick
            .as_ref()
            .is_some_and(|p| self.menu != Some(p.field.key))
        {
            self.file_pick = None;
        }
        if self.file_pick.is_none() && self.file_search.focus_handle(cx).is_focused(window) {
            self.focus_tab(window, cx);
        }
        // The ring is drawn where the keyboard is: a stop that has gone
        // since the last frame (its row filtered away or hidden) gives way.
        if self.capturing.is_none() {
            self.settle_ring(window, cx);
        }
        let theme = cx.global::<Theme>().clone();
        // Embedded, the panel is a modal inside the vault window, whose
        // corners are the window's business, not the panel's.
        self.corners = if self.embedded {
            WindowCorners::default()
        } else {
            WindowCorners::of(window)
        };
        // A write that landed from the hex field or "Restore default"
        // moves the open accent picker; a drag's own write does not, since
        // the picker already shows it.
        if self.menu == Some(ACCENT_COLOR.key) {
            if let (Some(picker), Some(state)) = (&mut self.picker, &self.state) {
                let stored = (ACCENT_COLOR.read)(state);
                if picker.drag.is_none() && picker.from != normalize_hex(&stored) {
                    *picker = ColourPicker::new(&stored, theme.tokens.interactive_accent);
                    // The hex field follows too, or dismissing the picker
                    // would commit the value it was showing before.
                    self.field
                        .update(cx, |input, cx| input.set_text(stored, cx));
                }
            }
        }
        let tab = self.tab;
        let page = self.page;
        let body: gpui::AnyElement = match page {
            Some(Page::CssSnippets) => self.render_snippets_page(&theme, cx).into_any_element(),
            Some(Page::Font(slot)) => self.render_font_page(slot, &theme, cx).into_any_element(),
            Some(Page::SpellcheckDictionary) => {
                self.render_dictionary_page(&theme, cx).into_any_element()
            }
            Some(Page::ExcludedFiles) => self.render_excluded_page(&theme, cx).into_any_element(),
            Some(Page::RibbonMenu) => self.render_ribbon_page(&theme, cx).into_any_element(),
            None if tab == Tab::Hotkeys => self.render_hotkeys(&theme, cx).into_any_element(),
            None if tab == PINS_TAB && self.state.is_some() => {
                self.render_pins(&theme, cx).into_any_element()
            }
            None => {
                let items = self.items(tab);
                let mut list = div()
                    .id("settings-items")
                    .overflow_y_scroll()
                    .track_scroll(&self.items_scroll)
                    .size_full();
                for (item, nth) in items.iter().zip(rows_called_the_same(&items)) {
                    list = list.child(self.render_item(item, nth, &theme, cx));
                }
                list.into_any_element()
            }
        };
        // The title row sits over the content column alone, as the vault
        // manager's does over its splash: the nav runs the full height and
        // meets the top-left corner itself. The row is the content's own
        // ground rather than a bar, and its close goes through the panel,
        // so an open field is written first.
        let view = cx.entity().downgrade();
        let embedded = self.embedded;
        let title_row = if embedded {
            None
        } else {
            window_title_row(
                "Settings",
                theme.tokens.modal_background,
                &theme,
                window,
                move |_, cx| {
                    view.update(cx, |view, cx| view.close_from_frame(cx)).ok();
                },
            )
        };
        // The modal's close, `.modal-header-button.mod-raised` with a
        // `lucide-x` (`2026-11-15-spellcheck.json`), in the panel's top
        // right corner: the vault window's frame is not the panel's.
        let modal_close = embedded.then(|| {
            div()
                .id("settings-modal-close")
                .absolute()
                .top(px(12.))
                .right(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded_md()
                .cursor_pointer()
                .bg(theme.tokens.interactive_normal)
                .hover(|s| s.bg(theme.tokens.interactive_hover))
                .child(crate::assets::icon("x", 18., theme.tokens.icon_color))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_from_frame(cx);
                }))
        });
        div()
            .id("settings")
            // As the vault window's modal the panel is a dialog, named as
            // its own window is titled; the panel holds the keyboard
            // itself, so it is the focus until a field of its takes it.
            // In a window of its own the window is what is named, and the
            // panel a group: the element that holds the keyboard has to
            // have a node for the control its ring is on to be the focus.
            .map(|d| {
                if embedded {
                    d.a11y_dialog(Some("Settings".into()), None)
                } else {
                    d.a11y_pane()
                }
            })
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close_action))
            .on_key_down(cx.listener(Self::key_down))
            // gpui makes the release of an Enter or a Space over the
            // focused panel a click too; that one is the keyboard's, which
            // has done what it does on the way down, and is no click away
            // from what is open (it would shut the list Enter opened).
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                if !event.is_keyboard() {
                    this.dismiss_open_controls(cx)
                }
            }))
            // A press of the mouse anywhere in the panel takes the ring
            // away, as a browser's focus ring goes for a click: the
            // keyboard starts again from the section list. The press
            // reaches this before the click it begins lands anywhere.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.kb.is_some() || this.menu_at.is_some() {
                        this.kb = None;
                        this.menu_at = None;
                        cx.notify();
                    }
                }),
            )
            // The backdrop is outside the panel, and it closes the modal on
            // mouse up; writing on the way down is what keeps a click there
            // from losing what was typed.
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_open_controls(cx)))
            .flex()
            .flex_row()
            // The panel fills its window, which the desktop sizes: no
            // border, rounding or shadow of its own, because the frame
            // around it is the real one. The nav is `flex_shrink_0` and the
            // content column `flex_1().min_w_0()`, so a narrow window takes
            // the difference out of the content column rather than pushing
            // it past the window's edge.
            .size_full()
            .relative()
            .bg(theme.tokens.modal_background)
            .map(|d| self.corners.apply(d))
            .overflow_hidden()
            // The nav runs up into the top-left corner; on macOS the
            // traffic lights sit there, over a strip of the nav's own
            // ground rather than over the mark.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .h_full()
                    .children(traffic_light_strip(window).filter(|_| !embedded).map(|strip| {
                        strip
                            .bg(theme.tokens.modal_sidebar_background)
                            .border_r_1()
                            .border_color(theme.tokens.background_modifier_border)
                    }))
                    .child(self.render_nav(&theme, cx).flex_1().min_h_0()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .map(|d| self.corners.right().apply(d))
                    .children(title_row)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .px_6()
                            .pb_4()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .pt_2()
                            .pb_2()
                            .child(
                                // `.setting-page-titlebar`: a page replaces
                                // the tab's name with a back chevron and
                                // its own.
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .when_some(page, |d, page| {
                                        d.child(
                                            div()
                                                .id("settings-page-back")
                                                .map(|d| {
                                                    keyboard_ring(
                                                        d,
                                                        self.kb == Some(Stop::Back),
                                                        true,
                                                        &theme,
                                                    )
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .size(px(24.))
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(theme.tokens.background_modifier_hover)
                                                })
                                                .child(crate::assets::icon(
                                                    "chevron-left",
                                                    18.,
                                                    theme.tokens.icon_color,
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if this.click_dismissed_a_popover(cx) {
                                                        return;
                                                    }
                                                    let _ = page;
                                                    this.close_page(cx)
                                                })),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(18.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.tokens.text_normal)
                                            .child(match page {
                                                Some(page) => page.title().into(),
                                                None => self.tab_title(tab),
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .mb_2()
                            .px_3()
                            .py(px(6.))
                            .rounded_sm()
                            .bg(theme.tokens.background_modifier_hover)
                            .text_size(px(11.))
                            .text_color(theme.tokens.text_muted)
                            .child("Every control that writes does so to the vault's .obsidian folder as you use it. A tagged setting is still written for Obsidian, but Scoria does not read it yet, or reads it only when it starts."),
                    )
                    .child(div().flex_1().min_h_0().child(body)),
                    ),
            )
            .children(modal_close)
            // A question (File recovery's "Clear history", the one before
            // community plugins start): over the whole window and dimming
            // it, not within the panel, which in the vault window is less
            // than the window and cuts off what reaches out of it.
            .when(self.confirming, |d| {
                let area = crate::workspace::client_area(window);
                d.child(
                    gpui::deferred(
                        gpui::anchored().position(area.origin).child(
                            div()
                                .id("settings-confirm")
                                .occlude()
                                .w(area.size.width)
                                .h(area.size.height)
                                .flex()
                                .flex_row()
                                .justify_center()
                                .items_start()
                                .px(px(8.))
                                .pt((area.size.height * 0.12).min(px(120.)))
                                .pb(px(8.))
                                .map(|d| WindowCorners::of(window).apply(d))
                                .bg(theme.tokens.background_modifier_cover)
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(self.confirm.clone()),
                        ),
                    )
                    .with_priority(3),
                )
            })
            // "Add a command...": Obsidian's prompt, raised over the window
            // that was last active, which a click on the "+" makes this one.
            .when(self.adding_pin, |d| {
                d.child(
                    div()
                        .id("settings-pin-chooser")
                        .occlude()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_row()
                        .justify_center()
                        .items_start()
                        .pt(px(80.))
                        .bg(theme.tokens.background_modifier_cover)
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(self.pin_chooser.clone()),
                )
            })
    }
}

/// The chord a key press names, in `hotkeys.json`'s terms: Obsidian's
/// `KeyboardEvent.key` spelling (`P`, `ArrowLeft`, `Enter`, ` ` for space)
/// and modifiers in alphabetical order. `Mod` is the platform's primary
/// modifier: on Linux and Windows Obsidian records Ctrl as `Mod` and the
/// Super key as `Meta`; on macOS it records Cmd as `Mod` and Ctrl as
/// `Ctrl`, which is what `scoria_commands::keystroke` reads back. A
/// modifier on its own is not a chord.
fn hotkey_from_keystroke(stroke: &Keystroke) -> Option<Hotkey> {
    hotkey_from_keystroke_on(stroke, crate::keys::OS)
}

/// [`hotkey_from_keystroke`] as `os` records it.
fn hotkey_from_keystroke_on(stroke: &Keystroke, os: crate::keys::Os) -> Option<Hotkey> {
    let key = match stroke.key.as_str() {
        "control" | "ctrl" | "shift" | "alt" | "platform" | "cmd" | "super" | "function" | "fn"
        | "" => return None,
        "left" => "ArrowLeft".to_string(),
        "right" => "ArrowRight".to_string(),
        "up" => "ArrowUp".to_string(),
        "down" => "ArrowDown".to_string(),
        "enter" => "Enter".to_string(),
        "escape" => "Escape".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Delete".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "insert" => "Insert".to_string(),
        "space" => " ".to_string(),
        k if k.len() > 1 && k.starts_with('f') && k[1..].chars().all(|c| c.is_ascii_digit()) => {
            k.to_uppercase()
        }
        k if k.chars().count() == 1 => k.to_uppercase(),
        _ => return None,
    };
    let m = stroke.modifiers;
    let mut modifiers: Vec<String> = Vec::new();
    let macos = os.is_mac();
    if m.alt {
        modifiers.push("Alt".into());
    }
    if m.control && macos {
        modifiers.push("Ctrl".into());
    }
    if m.platform && !macos {
        modifiers.push("Meta".into());
    }
    if (m.control && !macos) || (m.platform && macos) {
        modifiers.push("Mod".into());
    }
    if m.shift {
        modifiers.push("Shift".into());
    }
    Some(Hotkey {
        modifiers,
        key,
        extra: Default::default(),
    })
}

/// The Settings window's size. Obsidian's modal is `min(90vw, 1100px)`
/// wide and `80vh` tall; a window of its own opens at that width and a
/// height to match, centered on the screen, and the desktop takes it from
/// there.
pub const WINDOW_SIZE: (f32, f32) = (1100., 720.);

/// The Settings window's root view: the frame around [`SettingsView`].
///
/// The panel itself belongs to the workspace, which keeps it between
/// openings and listens to it for the settings it writes, so this holds
/// nothing but the handle to it.
pub struct SettingsWindow {
    view: Entity<SettingsView>,
    focus_handle: FocusHandle,
    /// Takes this window down with the workspace that opened it. The panel
    /// writes through the workspace, so one left behind by a closed
    /// workspace would show a vault that is gone and write nothing.
    _workspace_gone: Option<Subscription>,
}

impl SettingsWindow {
    /// Opens the window on `tab`, with the workspace's own panel inside it.
    ///
    /// gpui opens a window from a task of its own, so the handle comes
    /// later; dropping the task before it is done cancels the window.
    pub fn open(
        view: Entity<SettingsView>,
        tab: Option<Tab>,
        workspace: WeakEntity<Workspace>,
        cx: &mut App,
    ) -> Task<anyhow::Result<WindowHandle<SettingsWindow>>> {
        let (w, h) = WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.), px(480.))),
                // The same frame the main window has, with a title row of
                // its own for the window buttons; its close goes through
                // the panel, so an open field is written first.
                ..frame_window_options("Settings")
            },
            move |window, cx| {
                view.update(cx, |view, cx| view.open(tab, window, cx));
                // A text field is written on the way out of it, and the
                // title bar's close is a way out the panel never sees.
                let open_field = view.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    open_field
                        .update(cx, |view, cx| view.dismiss_open_controls(cx))
                        .ok();
                    true
                });
                // Subscribed here, where the window already has its
                // handle, rather than after `open_window` returned one.
                let handle = window.window_handle();
                let gone = workspace.upgrade().map(|workspace| {
                    cx.observe_release(&workspace, move |_, cx| {
                        handle
                            .update(cx, |_, window, _| window.remove_window())
                            .ok();
                    })
                });
                cx.new(|cx| SettingsWindow {
                    view,
                    focus_handle: cx.focus_handle(),
                    _workspace_gone: gone,
                })
            },
        )
    }

    /// Escape with nothing inside the panel focused still closes the
    /// window, through the panel so an open field is written first.
    fn close(&mut self, _: &Close, _: &mut Window, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| view.close_from_frame(cx));
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let corners = WindowCorners::of(window);
        // The title row is the panel's, drawn over its content column.
        let root = div()
            .id("settings-window")
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.tokens.modal_background)
            .map(|d| corners.apply(d))
            .font_family(theme.ui_font.clone())
            .text_size(px(crate::theme::FONT_UI_MEDIUM))
            .text_color(theme.tokens.text_normal)
            .child(div().flex_1().min_h_0().w_full().child(self.view.clone()));
        client_frame(root.into_any_element(), &theme, window)
    }
}

/// A new Scoria on the vault at `root`, in a window of its own so it does
/// not hand itself back to the one that started it.
pub(crate) fn start_scoria_on(root: &std::path::Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    #[allow(clippy::disallowed_methods)] // Scoria itself
    let mut new = std::process::Command::new(exe);
    new.arg(root).arg("--new-window").spawn().map(|_| ())
}

/// "Relaunch", in the one order that is safe: `may_quit` saves everything
/// and answers whether this Scoria can go, and `start` runs the new one only
/// when it can. Started first, the new one was on the vault beside this one
/// whenever the quit was refused for edits that could be written nowhere.
/// Answers whether to quit; a new one that would not start is an error, and
/// this one stays.
pub(crate) fn relaunch_once_quit(
    may_quit: impl FnOnce() -> bool,
    start: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<bool> {
    if !may_quit() {
        return Ok(false);
    }
    start().map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quit that is refused starts nothing: two Scorias on one vault is
    /// what "Relaunch" must never leave.
    #[test]
    fn relaunch_starts_the_new_scoria_only_once_this_one_may_quit() {
        let started = std::cell::Cell::new(0);
        let start = || {
            started.set(started.get() + 1);
            Ok(())
        };
        assert!(!relaunch_once_quit(|| false, start).unwrap());
        assert_eq!(started.get(), 0);
        assert!(relaunch_once_quit(|| true, start).unwrap());
        assert_eq!(started.get(), 1);
        // The new one would not start: this one stays.
        let failed = || Err(std::io::Error::other("no such file"));
        assert!(relaunch_once_quit(|| true, failed).is_err());
    }

    fn stroke(s: &str) -> Keystroke {
        // gpui 0.3: `Keystroke::parse` takes a `&'static str`; a run-time
        // string goes through `parse_with_os`.
        let os = if cfg!(target_os = "macos") {
            gpui::OperatingSystem::Mac
        } else if cfg!(target_os = "windows") {
            gpui::OperatingSystem::Windows
        } else {
            gpui::OperatingSystem::Linux
        };
        Keystroke::parse_with_os(s, os).unwrap()
    }

    /// The primary modifier is `Mod` on every platform: Ctrl on Linux and
    /// Windows, Cmd on macOS, where Ctrl stays `Ctrl`.
    #[test]
    fn a_chord_is_written_the_way_obsidian_spells_it() {
        use crate::keys::Os;
        for (os, primary, other, other_name) in [
            (Os::Mac, "cmd", "ctrl", "Ctrl"),
            (Os::Linux, "ctrl", "cmd", "Meta"),
            (Os::Windows, "ctrl", "cmd", "Meta"),
        ] {
            let capture = |s: &str| hotkey_from_keystroke_on(&stroke(s), os);
            let hk = capture(&format!("{primary}-shift-f")).unwrap();
            assert_eq!(hk.modifiers, ["Mod", "Shift"]);
            assert_eq!(hk.key, "F");
            let hk = capture(&format!("alt-{primary}-left")).unwrap();
            assert_eq!(hk.modifiers, ["Alt", "Mod"]);
            assert_eq!(hk.key, "ArrowLeft");
            assert_eq!(capture("f5").unwrap().key, "F5");
            assert_eq!(capture("space").unwrap().key, " ");
            assert_eq!(
                capture(&format!("{other}-k")).unwrap().modifiers,
                [other_name]
            );
            assert!(capture("shift").is_none());
        }
    }

    #[test]
    fn a_captured_chord_round_trips_through_the_registry_keystroke() {
        use crate::keys::Os;
        for os in [Os::Mac, Os::Linux, Os::Windows] {
            for name in [
                "ctrl-p",
                "ctrl-shift-f",
                "alt-enter",
                "f2",
                "ctrl-alt-right",
                "ctrl-,",
                "cmd-p",
                "cmd-shift-f",
                "ctrl-tab",
            ] {
                let hk = hotkey_from_keystroke_on(&stroke(name), os).unwrap();
                let back = scoria_commands::keystroke_on(&hk, os).unwrap();
                assert_eq!(
                    stroke(&back),
                    stroke(name),
                    "{name} came back as {back} on {os:?}"
                );
            }
        }
    }

    /// Every toggle of every file writes the key Obsidian writes, flips
    /// only that key, and then reads back the other way round.
    #[test]
    fn every_toggle_writes_its_own_key_and_nothing_else() {
        macro_rules! check {
            ($ty:ident, $config:ty) => {
                for flag in $ty::ALL {
                    let before = <$config>::default();
                    let after = flag.toggled(&before);
                    let json = serde_json::to_value(&after).unwrap();
                    let object = json.as_object().expect("an object");
                    assert_eq!(
                        object.len(),
                        1,
                        "{} changed more than its own key: {json}",
                        flag.key
                    );
                    assert_eq!(
                        object.get(flag.key),
                        Some(&serde_json::Value::Bool(!flag.default)),
                        "{} wrote the wrong key or value: {json}",
                        flag.key
                    );
                    assert_eq!(
                        flag.is_on(&after),
                        !flag.is_on(&before),
                        "{} did not flip",
                        flag.key
                    );
                }
            };
        }
        check!(AppFlag, AppConfig);
        check!(AppearanceFlag, AppearanceConfig);
        check!(SwitcherFlag, SwitcherConfig);
    }

    #[test]
    fn every_dropdown_writes_its_own_key_and_nothing_else() {
        let (_dir, state) = vault();
        for typed in TYPED_ALL {
            for (label, value) in typed.options {
                if typed.local == Some(*value) {
                    continue;
                }
                let change = (typed.write)(&state, value);
                let json = match &change {
                    SettingChange::App(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::Appearance(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::DailyNotes(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::Templates(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::Canvas(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::NoteComposer(c) => serde_json::to_value(c).unwrap(),
                    SettingChange::Webviewer(c) => serde_json::to_value(c).unwrap(),
                    other => panic!("{} wrote {other:?}", typed.key),
                };
                let mut object = json.as_object().expect("an object").clone();
                // The Note composer saves its whole options object, so its
                // first write carries `askBeforeMerging: true` too
                // (2026-11-09) -- observed, not a stray key.
                if typed.key == "replacementText" {
                    assert_eq!(object.remove("askBeforeMerging"), Some(json!(true)));
                }
                assert_eq!(
                    object.len(),
                    1,
                    "{} changed more than its own key for {label}: {json}",
                    typed.key
                );
                let written = object.get(typed.key).expect("its own key");
                // `livePreview` is a boolean behind a two-option dropdown;
                // every other one writes the string its option names.
                let want = match *value {
                    "true" => serde_json::Value::Bool(true),
                    "false" => serde_json::Value::Bool(false),
                    v => serde_json::Value::String(v.to_string()),
                };
                assert_eq!(
                    written, &want,
                    "{} wrote the wrong value for {label}: {json}",
                    typed.key
                );
            }
        }
    }

    #[test]
    fn a_dropdown_reads_back_what_it_wrote() {
        // The control's label and its write go through the same table, so
        // picking an option must leave that option showing.
        let (dir, mut state) = vault();
        for typed in TYPED_ALL {
            for (ix, (label, value)) in typed.options.iter().enumerate() {
                if typed.local == Some(*value) {
                    continue;
                }
                state.apply_setting(&(typed.write)(&state, value)).unwrap();
                state = VaultState::load(&dir.path().to_path_buf()).unwrap();
                assert_eq!(
                    typed.selected(&state),
                    ix,
                    "{} did not read back {label}",
                    typed.key
                );
                assert_eq!(typed.label(&state), *label);
            }
        }
    }

    #[test]
    fn every_slider_and_field_writes_its_own_key_and_nothing_else() {
        let (_dir, state) = vault();
        let one_key = |change: &SettingChange, key: &str, what: &str| {
            let json = match change {
                SettingChange::App(c) => serde_json::to_value(c).unwrap(),
                SettingChange::Appearance(c) => serde_json::to_value(c).unwrap(),
                SettingChange::DailyNotes(c) => serde_json::to_value(c).unwrap(),
                SettingChange::Templates(c) => serde_json::to_value(c).unwrap(),
                SettingChange::Canvas(c) => serde_json::to_value(c).unwrap(),
                SettingChange::NoteComposer(c) => serde_json::to_value(c).unwrap(),
                SettingChange::ZkPrefixer(c) => serde_json::to_value(c).unwrap(),
                SettingChange::Webviewer(c) => serde_json::to_value(c).unwrap(),
                other => panic!("{what} wrote {other:?}"),
            };
            let object = json.as_object().expect("an object");
            assert_eq!(object.len(), 1, "{what} changed more than its key: {json}");
            assert!(object.contains_key(key), "{what} wrote {json}");
            object.get(key).cloned().expect("its own key")
        };
        for number in NUMBERS {
            for value in [number.min, number.max] {
                let written = one_key(&(number.write)(&state, value), number.key, number.key);
                assert_eq!(written.to_string(), number.shown(value), "{}", number.key);
            }
        }
        for field in TEXTS {
            let written = one_key(&(field.write)(&state, "Journal"), field.key, field.key);
            // Every field but the Subfolder name row is the whole value;
            // that one is the half after the `./` it writes back.
            assert_eq!(
                written,
                serde_json::json!(format!("{}Journal", field.prefix)),
                "{}",
                field.key
            );
        }
    }

    /// The Font size slider on 1.15.0 (2026-11-16): moved to 14 and then
    /// Restore default, `appearance.json` stayed byte for byte as it was;
    /// the size went to local storage, which Scoria keeps in its own
    /// window file. The slider reads the file's size until one is kept.
    #[test]
    fn the_font_size_slider_writes_no_file_of_the_vault() {
        let (dir, state) = vault();
        let appearance = dir.path().join(".obsidian/appearance.json");
        std::fs::write(&appearance, "{\n  \"baseFontSize\": 20\n}").unwrap();
        let state = VaultState::load(&state.root).unwrap();
        assert_eq!((FONT_SIZE.read)(&state), 20);
        for value in [14, 16] {
            let change = (FONT_SIZE.write)(&state, value);
            assert!(matches!(change, SettingChange::FontSize(v) if v as i64 == value));
            state.apply_setting(&change).unwrap();
            assert_eq!(
                std::fs::read_to_string(&appearance).unwrap(),
                "{\n  \"baseFontSize\": 20\n}"
            );
        }
    }

    #[test]
    fn a_slider_and_a_field_read_back_what_they_wrote() {
        let (dir, mut state) = vault();
        for number in NUMBERS {
            for value in [number.min, number.max, number.min + 1] {
                state.apply_setting(&(number.write)(&state, value)).unwrap();
                state = VaultState::load(&dir.path().to_path_buf()).unwrap();
                assert_eq!((number.read)(&state), value, "{}", number.key);
            }
        }
        for field in TEXTS {
            state
                .apply_setting(&(field.write)(&state, "Folder With Space"))
                .unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!((field.read)(&state), "Folder With Space", "{}", field.key);
        }
    }

    /// The Daily notes and Templates tabs, as 1.14.5 shows them
    /// (`tools/obsidian-probe/results/2026-10-30-plugin-options.json`): the
    /// row names in order, the Custom format row hidden behind a preset and
    /// shown for a stored format that is none of them, the placeholders,
    /// and a preset pick writing `format` alone.
    #[test]
    fn the_daily_notes_and_templates_tabs_show_obsidians_rows() {
        let (dir, mut state) = vault();
        let names = |items: &[Item]| items.iter().map(|i| i.name.to_string()).collect::<Vec<_>>();

        let daily = SettingsView::plugin_items(&state, &[], "daily-notes", None);
        assert_eq!(
            names(&daily),
            ["Date format", "New file location", "Template file location"]
        );
        assert_eq!(
            daily[0].control,
            Control::Dropdown(templates::format("YYYY-MM-DD", &crate::workspace::now()).into())
        );
        assert_eq!(
            daily[1].field.map(|f| f.placeholder),
            Some("Example: folder 1/folder 2")
        );
        assert!(daily.iter().all(|i| i.honored == Honored::Live));

        // "Custom" picked: the row appears, nothing is written.
        let picked = SettingsView::plugin_items(&state, &[], "daily-notes", Some(DAILY_FORMAT.key));
        assert_eq!(
            names(&picked),
            [
                "Date format",
                "Custom format",
                "New file location",
                "Template file location"
            ]
        );
        assert_eq!(picked[0].control, Control::Dropdown("Custom".into()));
        assert_eq!(picked[1].field.map(|f| f.placeholder), Some("YYYY-MM-DD"));
        assert!(picked[1]
            .desc
            .ends_with(&templates::format("YYYY-MM-DD", &crate::workspace::now())));
        assert!(!dir.path().join(".obsidian/daily-notes.json").exists());

        // A preset written: `format` alone, and the row hides again.
        state
            .apply_setting(&(DAILY_FORMAT.write)(&state, "YYYY.MM.DD"))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".obsidian/daily-notes.json")).unwrap(),
            "{\n  \"format\": \"YYYY.MM.DD\"\n}"
        );
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(DAILY_FORMAT.selected(&state), 1);
        assert_eq!(
            names(&SettingsView::plugin_items(
                &state,
                &[],
                "daily-notes",
                None
            ))
            .len(),
            3
        );

        // A format typed that is none of the presets selects Custom on its own.
        state
            .apply_setting(&(DAILY_CUSTOM_FORMAT.write)(&state, "YYYY-MM-DD dddd"))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(DAILY_FORMAT.selected(&state), 4);
        let shown = SettingsView::plugin_items(&state, &[], "daily-notes", None);
        assert_eq!(shown[1].name.as_ref(), "Custom format");
        assert_eq!(shown[1].control, Control::Text("YYYY-MM-DD dddd".into()));

        let templates = SettingsView::plugin_items(&state, &[], "templates", None);
        assert_eq!(
            names(&templates),
            ["Template folder location", "Date format", "Time format"]
        );
        assert_eq!(
            templates[1].field.map(|f| f.placeholder),
            Some("YYYY-MM-DD")
        );
        assert_eq!(templates[2].field.map(|f| f.placeholder), Some("HH:mm"));
        state
            .apply_setting(&(TEMPLATES_TIME.write)(&state, "HH:mm:ss"))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".obsidian/templates.json")).unwrap(),
            "{\n  \"timeFormat\": \"HH:mm:ss\"\n}"
        );
    }

    /// The row names of a plugin tab, in order.
    fn plugin_rows(state: &VaultState, id: &str) -> Vec<String> {
        SettingsView::plugin_items(state, &[], id, None)
            .into_iter()
            .map(|i| i.name.to_string())
            .collect()
    }

    /// Every toggle of a tab written through [`VaultState::apply_setting`],
    /// one at a time, each from a freshly loaded state so the row's own read
    /// decides what the click writes. Returns the file as it ended up.
    fn flip_every_toggle(dir: &tempfile::TempDir, id: &str, file: &str) -> String {
        let mut state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let count = SettingsView::plugin_items(&state, &[], id, None).len();
        for ix in 0..count {
            let items = SettingsView::plugin_items(&state, &[], id, None);
            let Some(flag) = items[ix].flag.clone() else {
                continue;
            };
            let was = flag.is_on(&state);
            state.apply_setting(&flag.toggled(&state)).unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            let items = SettingsView::plugin_items(&state, &[], id, None);
            assert_eq!(
                items[ix].control,
                Control::Toggle(!was),
                "{} did not read back its own click",
                items[ix].name
            );
        }
        std::fs::read_to_string(dir.path().join(".obsidian").join(file)).unwrap()
    }

    /// The Command palette tab lists the pinned commands by name in the
    /// file's order and leaves out a pin nothing registers; "Add a
    /// command..." offers every named command in the registry's order but
    /// the pinned ones (Obsidian 1.15.1, `s02`, `s04`, `s08`).
    /// `2026-12-25-command-palette-pins.json`, `s06`: the rows shuffle as
    /// the handle goes, and a handle let go outside them takes the nearest
    /// end. Five 40 px rows from y 100.
    #[test]
    fn a_held_pin_takes_the_place_of_the_row_it_is_level_with() {
        let over = |y: f32| pin_drop_index(y, 100., 200., 5);
        assert_eq!(over(100.), 0);
        assert_eq!(over(139.), 0);
        assert_eq!(over(140.), 1);
        assert_eq!(over(299.), 4);
        // Above the rows (the heading, the window's title) and below them.
        assert_eq!(over(20.), 0);
        assert_eq!(over(900.), 4);
        assert_eq!(pin_drop_index(50., 100., 0., 0), 0);

        let rows: Vec<(String, ())> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|id| (id.to_string(), ()))
            .collect();
        let order = |id: &str, index: usize| -> String {
            pin_shuffled(&rows, id, index)
                .iter()
                .map(|(id, _)| id.as_str())
                .collect()
        };
        // The first handle over the third row, the last over the first.
        assert_eq!(order("a", 2), "bcade");
        assert_eq!(order("e", 0), "eabcd");
        // Over its own row, and a pin the tab does not list.
        assert_eq!(order("c", 2), "abcde");
        assert_eq!(order("zz", 1), "abcde");
        // What the drop writes is the same order: the pin moved to the
        // place of the row that was at that index.
        let mut config = CommandPaletteConfig::default();
        for (id, _) in &rows {
            config.pin(id);
        }
        assert!(config.move_pin("a", &rows[2].0));
        assert_eq!(config.pinned.concat(), order("a", 2));
        assert!(config.move_pin("d", &config.pinned[0].clone()));
        assert_eq!(config.pinned.concat(), "dbcae");
    }

    #[test]
    fn the_command_palette_tab_lists_registered_pins_and_offers_the_rest() {
        let registry = scoria_commands::CommandRegistry::with_known_ids();
        let commands: Vec<Command> = registry.iter().cloned().collect();
        let pinned = vec![
            "switcher:open".to_string(),
            "no-such:command".to_string(),
            "editor:toggle-bold".to_string(),
        ];
        let rows = pinned_rows(&pinned, &commands);
        assert_eq!(
            rows,
            [
                (
                    "switcher:open".to_string(),
                    SharedString::from("Quick switcher: Open quick switcher")
                ),
                (
                    "editor:toggle-bold".to_string(),
                    SharedString::from("Toggle bold")
                ),
            ]
        );
        let all = pin_candidates(registry.iter(), &[]);
        let offered = pin_candidates(registry.iter(), &pinned);
        assert_eq!(all.len(), offered.len() + 2);
        assert!(!offered.iter().any(|r| r.value == "switcher:open"));
        assert!(!offered.iter().any(|r| r.value == "editor:toggle-bold"));
        // The registry's order, which is Obsidian's registration order, and
        // each row under its palette name.
        assert_eq!(all[0].label, "Save current file");
        assert_eq!(all[0].value, "editor:save-file");
        let order: Vec<&str> = all.iter().map(|r| r.value.as_str()).collect();
        let named: Vec<&str> = registry
            .iter()
            .filter(|c| c.is_named())
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(order, named);
        // The tab's rows in the state dump: the same list, and the empty
        // state's wording.
        let (dir, state) = vault();
        assert_eq!(
            SettingsView::plugin_items(&state, &commands, "command-palette", None)
                .iter()
                .map(|i| i.name.to_string())
                .collect::<Vec<_>>(),
            ["Pinned commands", "No commands found."]
        );
        std::fs::write(
            dir.path().join(".obsidian/command-palette.json"),
            r#"{"pinned":["switcher:open","no-such:command","editor:toggle-bold"]}"#,
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(
            SettingsView::plugin_items(&state, &commands, "command-palette", None)
                .iter()
                .map(|i| i.name.to_string())
                .collect::<Vec<_>>(),
            [
                "Pinned commands",
                "Quick switcher: Open quick switcher",
                "Toggle bold"
            ]
        );
    }

    /// The tab's keyboard order, as Obsidian's Tab walked it (`s06`): the
    /// "+", then each row and its Delete; and a row's neighbours for the
    /// arrows.
    #[test]
    fn the_command_palette_tab_walks_the_plus_the_rows_and_their_deletes() {
        let ids = vec!["a".to_string(), "b".to_string()];
        let stops = pin_stops(&ids);
        let mut focus = None;
        let mut seen = Vec::new();
        for _ in 0..6 {
            focus = tab_stop(&stops, focus.as_ref(), false);
            seen.push(focus.clone());
        }
        assert_eq!(
            seen,
            [
                Some(PinFocus::Add),
                Some(PinFocus::Row("a".into())),
                Some(PinFocus::Delete("a".into())),
                Some(PinFocus::Row("b".into())),
                Some(PinFocus::Delete("b".into())),
                // Round again: the keyboard stays in the dialog.
                Some(PinFocus::Add),
            ]
        );
        assert_eq!(
            tab_stop(&stops, None, true),
            Some(PinFocus::Delete("b".into()))
        );
        assert_eq!(
            tab_stop(&stops, Some(&PinFocus::Add), true),
            Some(PinFocus::Delete("b".into()))
        );
        assert_eq!(
            tab_stop(&stops, Some(&PinFocus::Row("b".into())), true),
            Some(PinFocus::Delete("a".into()))
        );
        // A row that has gone starts over at the "+".
        assert_eq!(
            tab_stop(&stops, Some(&PinFocus::Row("gone".into())), false),
            Some(PinFocus::Add)
        );
        assert_eq!(tab_stop(&pin_stops(&[]), None, false), Some(PinFocus::Add));
        assert_eq!(tab_stop::<PinFocus>(&[], None, false), None);
        assert_eq!(pin_neighbour(&ids, "a", 1), Some("b".to_string()));
        assert_eq!(pin_neighbour(&ids, "b", -1), Some("a".to_string()));
        assert_eq!(pin_neighbour(&ids, "a", -1), None);
        assert_eq!(pin_neighbour(&ids, "b", 1), None);
        assert_eq!(pin_neighbour(&ids, "gone", 1), None);
    }

    /// A slider's arrows go one cell at a time from the cell the value is
    /// in and stop at the ends; Home and End go to them.
    #[test]
    fn a_sliders_arrows_step_along_its_cells() {
        let cells = [10, 12, 14, 16, 18, 20];
        assert_eq!(slider_step(&cells, 14, 1), Some(16));
        assert_eq!(slider_step(&cells, 14, -1), Some(12));
        // At an end the value stays.
        assert_eq!(slider_step(&cells, 20, 1), None);
        assert_eq!(slider_step(&cells, 10, -1), None);
        assert_eq!(slider_step(&cells, 14, isize::MIN), Some(10));
        assert_eq!(slider_step(&cells, 14, isize::MAX), Some(20));
        // A value between two cells goes to the next cell either way.
        assert_eq!(slider_step(&cells, 15, 1), Some(16));
        assert_eq!(slider_step(&cells, 15, -1), Some(14));
        // Past an end: towards the range it comes to the end, away from
        // it the value stays.
        assert_eq!(slider_step(&cells, 3, 1), Some(10));
        assert_eq!(slider_step(&cells, 3, -1), None);
        assert_eq!(slider_step(&cells, 25, -1), Some(20));
        assert_eq!(slider_step(&cells, 25, 1), None);
        // A Zoom level stored as -0.7 on a grid of halves.
        let zoom = [-2.5, -2.0, -1.5, -1.0, -0.5, 0.0, 0.5];
        assert_eq!(slider_step(&zoom, -0.7, -1), Some(-1.0));
        assert_eq!(slider_step(&zoom, -0.7, 1), Some(-0.5));
        assert_eq!(slider_step(&[0.0, 0.5, 1.0], 0.5, 1), Some(1.0));
        assert_eq!(slider_step::<i64>(&[], 3, 1), None);
    }

    /// An open list's highlight moves with the arrows and stops at its
    /// ends; Home, End and the page keys go to them.
    #[test]
    fn an_open_lists_arrows_stop_at_its_ends() {
        assert_eq!(menu_move(0, 3, "down"), 1);
        assert_eq!(menu_move(2, 3, "down"), 2);
        assert_eq!(menu_move(0, 3, "up"), 0);
        assert_eq!(menu_move(1, 3, "home"), 0);
        assert_eq!(menu_move(1, 3, "end"), 2);
        assert_eq!(menu_move(1, 3, "pagedown"), 2);
        assert_eq!(menu_move(5, 3, "x"), 2);
        assert_eq!(menu_move(0, 0, "down"), 0);
    }

    /// The controls of a row the keyboard stops on, left to right: every
    /// control that acts, nothing drawn and dead, nothing on a heading.
    #[test]
    fn a_rows_stops_are_its_live_controls_in_order() {
        let (_dir, state) = vault();
        let parts = |items: Vec<Item>| -> Vec<(String, Vec<Part>)> {
            items
                .iter()
                .map(|item| (item.name.to_string(), row_parts(item, false)))
                .filter(|(_, parts)| !parts.is_empty())
                .collect()
        };
        let editor = parts(SettingsView::editor_items(&state));
        let names: Vec<&str> = editor.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"Line numbers"), "{names:?}");
        // The zoom level row is a reset and then the slider, the font size
        // row the slider alone.
        let appearance = parts(SettingsView::appearance_items(
            &state,
            &CssFolders::default(),
            None,
        ));
        let interface = parts(SettingsView::interface_items(&state));
        let zoom = interface
            .iter()
            .find(|(n, _)| n == "Zoom level")
            .expect("the row");
        assert_eq!(zoom.1, [Part::Restore, Part::Main]);
        let size = appearance
            .iter()
            .find(|(n, _)| n == "Font size")
            .expect("the row");
        assert_eq!(size.1, [Part::Main]);
        let accent = appearance
            .iter()
            .find(|(n, _)| n == "Accent color")
            .expect("the row");
        assert_eq!(accent.1, [Part::Restore, Part::Main]);
        let themes = appearance
            .iter()
            .find(|(n, _)| n == "Themes")
            .expect("the row");
        assert_eq!(themes.1, [Part::Folder, Part::Main]);
        assert!(editor.iter().all(|(_, p)| !p.is_empty()));
        // A heading and a control that is only drawn have none.
        assert!(row_parts(&heading("Display"), false).is_empty());
        assert!(row_parts(
            &item("Web viewer data", "", Control::Button("Clear".into())),
            false
        )
        .is_empty());
        // A plugin's disabled control and its multi-line text have none.
        let tab = plugin_tab(vec![
            plugin_row("a", "Live", PluginControl::Toggle(true)),
            PluginRow {
                disabled: true,
                ..plugin_row("b", "Dead", PluginControl::Toggle(true))
            },
            plugin_row(
                "c",
                "Lines",
                PluginControl::Text {
                    value: "one\ntwo".into(),
                    placeholder: String::new(),
                    area: true,
                },
            ),
        ]);
        let rows = parts(SettingsView::plugin_tab_items(&tab));
        assert_eq!(rows, [("Live".to_string(), vec![Part::Main])]);
    }

    /// Text from a plugin's manifest, however it is written, is one line of
    /// the Community plugins list of a bounded length, with every character
    /// that would not show as itself shown as its number.
    #[test]
    fn a_hostile_manifest_is_shown_as_text_on_one_bounded_line() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = dir.path().join(".obsidian/plugins");
        let hostile = [
            // A line break, a tab and a carriage return in each field.
            (
                "lines",
                serde_json::json!({
                    "id": "lines", "name": "Two\nLines", "version": "1.0\r\n9",
                    "author": "A\tB", "description": "first line\nsecond line\u{2028}third",
                }),
            ),
            // Direction overrides and isolates, which turn the rest round.
            (
                "bidi",
                serde_json::json!({
                    "id": "bidi", "name": "evil\u{202E}txt.exe", "version": "1\u{2066}0",
                    "author": "\u{202B}Mallory", "description": "safe\u{202D}reversed\u{2069}",
                }),
            ),
            // Markup, a link, an icon name and a path, which are text.
            (
                "markup",
                serde_json::json!({
                    "id": "markup", "name": "<b>Bold</b> [[Note]]", "version": "lucide-x",
                    "author": "[me](https://example.com)",
                    "description": "**strong** <img src=x onerror=alert(1)> ../../etc/passwd file:///etc/passwd obsidian://open?vault=x",
                }),
            ),
            // NUL and the other controls, zero widths, private use, a pile
            // of combining marks and a non-character.
            (
                "hidden",
                serde_json::json!({
                    "id": "hidden", "name": "A\u{0}B\u{7}C\u{200B}D\u{E000}E\u{FFFF}",
                    "version": "", "author": "",
                    "description": format!("Z{}", "\u{301}".repeat(40)),
                }),
            ),
            // Very long fields.
            (
                "long",
                serde_json::json!({
                    "id": "long", "name": "N".repeat(10_000), "version": "9".repeat(5_000),
                    "author": "W".repeat(10_000), "description": "d ".repeat(50_000),
                }),
            ),
        ];
        for (id, manifest) in &hostile {
            let folder = plugins.join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
        }
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(
            state.plugin_manifests.len(),
            hostile.len(),
            "every manifest read"
        );
        let rows: Vec<Item> = SettingsView::listed_plugin_items(&state)
            .into_iter()
            .filter(|i| i.flag.is_some())
            .collect();
        assert_eq!(rows.len(), hostile.len());
        let shows_as_itself = |c: char| {
            !c.is_control()
                && !(c.is_whitespace() && c != ' ')
                && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}' | '\u{E000}'..='\u{F8FF}' | '\u{FFFF}')
        };
        for row in &rows {
            for text in [&row.name, &row.desc] {
                assert!(text.chars().all(shows_as_itself), "{text:?}");
                assert!(!text.contains('\n'));
            }
            // Name, version and author at their most, and the joins.
            assert!(
                row.name.chars().count() <= 64 + 3 + 32 + 4 + 64 + 3,
                "{}",
                row.name.len()
            );
            assert!(row.desc.chars().count() <= MANIFEST_DESCRIPTION_SHOWN + 1);
        }
        let by_id = |id: &str| -> &Item {
            let at = state
                .plugin_manifests
                .iter()
                .position(|m| m.id == id)
                .unwrap();
            &rows[at]
        };
        assert_eq!(
            by_id("lines").name,
            "Two‹U+000A›Lines v1.0‹U+000D›‹U+000A›9 By A‹U+0009›B"
        );
        assert_eq!(
            by_id("lines").desc,
            "first line‹U+000A›second line‹U+2028›third"
        );
        assert_eq!(
            by_id("bidi").name,
            "evil‹U+202E›txt.exe v1‹U+2066›0 By ‹U+202B›Mallory"
        );
        // Markup, links, icon names and paths are left as the text they are.
        assert_eq!(
            by_id("markup").name,
            "<b>Bold</b> [[Note]] vlucide-x By [me](https://example.com)"
        );
        assert!(by_id("markup").desc.starts_with("**strong** <img src=x"));
        assert_eq!(
            by_id("hidden").name,
            "A‹U+0000›B‹U+0007›C‹U+200B›D‹U+E000›E‹U+FFFF›"
        );
        // Three marks stand on a character; the rest are numbered, and the
        // description is cut short.
        assert!(by_id("hidden")
            .desc
            .starts_with("Z\u{301}\u{301}\u{301}‹U+0301›"));
        let long = by_id("long");
        assert!(
            long.name.starts_with(&format!("{}… v", "N".repeat(64))),
            "{}",
            &long.name[..80]
        );
        assert!(long.name.ends_with(&format!(" By {}…", "W".repeat(64))));
        assert!(long.desc.ends_with('…'));
        // The ids, which the toggles write, are the manifests' own.
        let flags: Vec<Option<Flag>> = rows.iter().map(|r| r.flag.clone()).collect();
        for (id, _) in &hostile {
            assert!(
                flags.contains(&Some(Flag::CommunityPlugin(id.to_string()))),
                "{id}"
            );
        }
    }

    /// Names in other scripts and emoji are shown as they are written:
    /// the joiners they need are kept, an RTL field is isolated so the
    /// title's fields keep their order, and a cut falls between grapheme
    /// clusters.
    #[test]
    fn a_manifest_in_any_script_is_shown_as_written() {
        let title = |n: &str, v: &str, a: &str| manifest_text(n, v, a, "").0;
        let desc = |d: &str| manifest_text("x", "", "", d).1;
        // Persian with a zero-width non-joiner, a Hindi conjunct with a
        // joiner: kept.
        assert_eq!(desc("می\u{200c}شود"), "می\u{200c}شود");
        assert_eq!(title("क्\u{200d}ष नोट्स", "", ""), "क्\u{200d}ष नोट्स");
        // An emoji family, a heart with its variation selector, a
        // subdivision flag: kept whole.
        let family = "Family 👨\u{200d}👩\u{200d}👧 Heart ❤\u{fe0f}";
        assert_eq!(title(family, "", ""), family);
        let flag = "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f} flag";
        assert_eq!(desc(flag), flag);
        // An Arabic name and author: each field isolated, so " v1.0 By "
        // stays between them.
        assert_eq!(
            title("ملاحظات يومية", "1.0", "سارة"),
            "\u{2068}ملاحظات يومية\u{2069} v\u{2068}1.0\u{2069} By \u{2068}سارة\u{2069}"
        );
        assert_eq!(
            title("Daily", "2", "דנה"),
            "\u{2068}Daily\u{2069} v\u{2068}2\u{2069} By \u{2068}דנה\u{2069}"
        );
        // An all-left-to-right title is not touched.
        assert_eq!(title("Daily", "2", "Dana"), "Daily v2 By Dana");
        // A cut never splits a flag or takes a letter's mark from it.
        let capped = title(&format!("{}🇫🇷", "a".repeat(63)), "", "");
        assert_eq!(capped, format!("{}…", "a".repeat(63)));
        let marked = title(&format!("{}e\u{301}x", "a".repeat(63)), "", "");
        assert_eq!(marked, format!("{}…", "a".repeat(63)));
        // Joiners that join nothing, a run of them, and the direction
        // marks are still numbered.
        assert_eq!(desc("\u{200d}a"), "‹U+200D›a");
        assert_eq!(desc(" \u{fe0f}"), " ‹U+FE0F›");
        assert_eq!(desc("a\u{200d}\u{200d}b"), "a\u{200d}‹U+200D›b");
        assert_eq!(
            desc("a\u{200e}b\u{200f}c\u{2066}d"),
            "a‹U+200E›b‹U+200F›c‹U+2066›d"
        );
        assert_eq!(
            desc(&format!("🏴{}", "\u{e0061}".repeat(20)))
                .matches("‹U+E0061›")
                .count(),
            12
        );
    }

    /// Only the keys that move repeat while held; one that presses,
    /// toggles, deletes or opens acts once.
    #[test]
    fn a_held_key_repeats_only_when_it_moves() {
        let plain = gpui::Modifiers::default();
        let shift = gpui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let alt = gpui::Modifiers {
            alt: true,
            ..Default::default()
        };
        for key in ["tab", "up", "down", "left", "right"] {
            assert!(held_key_repeats(key, &plain), "{key}");
        }
        assert!(held_key_repeats("tab", &shift));
        for key in ["enter", "space", "escape", "home", "end", "a"] {
            assert!(!held_key_repeats(key, &plain), "{key}");
        }
        // Alt+Down opens a dropdown and Alt+arrows move a pinned row.
        assert!(!held_key_repeats("down", &alt));
        assert!(!held_key_repeats("up", &alt));
    }

    /// A stop that is no longer shown gives way to one that is.
    #[test]
    fn a_stop_that_has_gone_gives_way_to_one_shown() {
        let hotkeys = vec![
            Stop::Nav,
            Stop::HotkeySearch,
            Stop::HotkeyChip(HotkeyFilter::All),
        ];
        let gone = Stop::HotkeyAdd("editor:toggle-bold".into());
        assert_eq!(ring_settled(&gone, &hotkeys), Some(Stop::HotkeySearch));
        let deleted = Stop::HotkeyDelete("editor:toggle-bold".into(), 0);
        assert_eq!(ring_settled(&deleted, &hotkeys), Some(Stop::HotkeySearch));
        assert_eq!(ring_settled(&Stop::HotkeySearch, &hotkeys), None);
        let pins = vec![Stop::Nav, Stop::Pin(PinFocus::Add)];
        let row = Stop::Pin(PinFocus::Delete("a".into()));
        assert_eq!(ring_settled(&row, &pins), Some(Stop::Pin(PinFocus::Add)));
        let hidden = Stop::Row {
            name: "Attachment folder path".into(),
            nth: 0,
            part: Part::Main,
        };
        assert_eq!(ring_settled(&hidden, &[Stop::Nav]), Some(Stop::Nav));
        // A Hotkeys stop on another section goes to the section list.
        assert_eq!(ring_settled(&gone, &[Stop::Nav]), Some(Stop::Nav));
    }

    /// A pin added, moved and removed through
    /// [`VaultState::apply_setting`] leaves Obsidian 1.15.1's bytes in
    /// `command-palette.json` (`s03`, `s06`, `s09`), and the state the
    /// palette reads follows each write.
    #[test]
    fn pinned_commands_are_written_and_read_back_by_the_palette() {
        let (dir, state) = vault();
        let path = dir.path().join(".obsidian/command-palette.json");
        let apply = |edit: &dyn Fn(&mut CommandPaletteConfig) -> bool| {
            let mut config = state.vault().command_palette_config().unwrap();
            assert!(edit(&mut config));
            state
                .apply_setting(&SettingChange::CommandPalette(config))
                .unwrap();
            std::fs::read_to_string(&path).unwrap()
        };
        assert!(!path.exists());
        assert_eq!(
            apply(&|c| c.pin("editor:toggle-bold")),
            "{\n  \"pinned\": [\n    \"editor:toggle-bold\"\n  ]\n}"
        );
        assert_eq!(
            apply(&|c| c.pin("switcher:open")),
            "{\n  \"pinned\": [\n    \"editor:toggle-bold\",\n    \"switcher:open\"\n  ]\n}"
        );
        assert_eq!(
            state.palette().pinned,
            ["editor:toggle-bold", "switcher:open"]
        );
        assert_eq!(
            apply(&|c| c.move_pin("switcher:open", "editor:toggle-bold")),
            "{\n  \"pinned\": [\n    \"switcher:open\",\n    \"editor:toggle-bold\"\n  ]\n}"
        );
        assert_eq!(
            state.palette().pinned,
            ["switcher:open", "editor:toggle-bold"]
        );
        assert_eq!(
            apply(&|c| c.unpin("switcher:open")),
            "{\n  \"pinned\": [\n    \"editor:toggle-bold\"\n  ]\n}"
        );
        assert_eq!(apply(&|c| c.unpin("editor:toggle-bold")), "{}");
        assert!(state.palette().pinned.is_empty());
        assert_eq!(
            SettingChange::CommandPalette(CommandPaletteConfig::default()).file(),
            "command-palette.json"
        );
    }

    /// `command-palette.json` written from outside while the tab still
    /// lists the pins it read: a Delete on a row the file no longer has,
    /// and an add of a command the file already pins, write nothing and
    /// leave the tab and the palette with the file's pins, not with a row
    /// whose Delete does nothing; a change that does apply is made over the
    /// file's pins, so the one written from outside is kept.
    #[test]
    fn a_pin_edit_follows_a_file_written_from_outside() {
        let (dir, state) = vault();
        let path = dir.path().join(".obsidian/command-palette.json");
        let change = pin_edit(&state, |c| c.pin("editor:toggle-bold"))
            .unwrap()
            .unwrap();
        state.apply_setting(&change).unwrap();
        assert_eq!(state.palette().pinned, ["editor:toggle-bold"]);
        let outside = "\u{feff}{\"zzz\":1,\"pinned\":[\"switcher:open\",\"editor:save-file\"]}\r\n";
        std::fs::write(&path, outside).unwrap();
        // Delete on the row that is still drawn.
        let nothing = pin_edit(&state, |c| c.unpin("editor:toggle-bold"));
        assert!(matches!(nothing, Ok(None)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), outside);
        assert_eq!(
            state.palette().pinned,
            ["switcher:open", "editor:save-file"]
        );
        // The watcher's reading of the same file changes nothing more.
        assert_eq!(state.reload_palette(), Ok(false));
        std::fs::write(&path, r#"{"pinned":["editor:save-file"]}"#).unwrap();
        assert_eq!(state.reload_palette(), Ok(true));
        assert_eq!(state.palette().pinned, ["editor:save-file"]);
        // An add over a file that has gained a pin keeps that pin.
        std::fs::write(&path, r#"{"pinned":["editor:save-file","graph:open"]}"#).unwrap();
        let change = pin_edit(&state, |c| c.pin("editor:toggle-bold"))
            .unwrap()
            .unwrap();
        state.apply_setting(&change).unwrap();
        assert_eq!(
            state.palette().pinned,
            ["editor:save-file", "graph:open", "editor:toggle-bold"]
        );
    }

    /// A `command-palette.json` nobody can read as pins (not JSON, a
    /// `pinned` that is not a list, a list holding a number) is left byte
    /// for byte, the pins in hand stay, and the change is refused with the
    /// words of a notice rather than dropped without one.
    #[test]
    fn a_pin_edit_over_an_unreadable_file_says_so_and_writes_nothing() {
        let (dir, state) = vault();
        let path = dir.path().join(".obsidian/command-palette.json");
        let change = pin_edit(&state, |c| c.pin("editor:toggle-bold"))
            .unwrap()
            .unwrap();
        state.apply_setting(&change).unwrap();
        for body in [
            "{not json",
            r#"{"pinned":"editor:toggle-bold","k":1}"#,
            r#"{"pinned":["editor:toggle-bold",5]}"#,
        ] {
            std::fs::write(&path, body).unwrap();
            for edit in [
                (&|c: &mut CommandPaletteConfig| c.pin("switcher:open")) as &dyn Fn(&mut _) -> bool,
                &|c: &mut CommandPaletteConfig| c.unpin("editor:toggle-bold"),
                &|c: &mut CommandPaletteConfig| c.unpin("no-such:command"),
            ] {
                let refused = pin_edit(&state, edit).unwrap_err();
                assert!(
                    refused.starts_with("command-palette.json could not be read: "),
                    "{refused}"
                );
            }
            assert!(state.reload_palette().is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
            assert_eq!(state.palette().pinned, ["editor:toggle-bold"]);
        }
    }

    /// The Backlinks tab: one toggle, off by default, writing
    /// `backlinkInDocument` into `backlink.json`, which the backlinks
    /// block at the foot of a note follows.
    #[test]
    fn the_backlinks_tab_shows_one_toggle_that_writes_backlink_in_document() {
        let (dir, state) = vault();
        let items = SettingsView::plugin_items(&state, &[], "backlink", None);
        assert_eq!(
            plugin_rows(&state, "backlink"),
            ["Show backlinks at the bottom of notes"]
        );
        assert_eq!(
            items[0].desc.as_ref(),
            "Make backlinks visible in new tabs by default."
        );
        assert_eq!(items[0].control, Control::Toggle(false), "off by default");
        assert_eq!(items[0].honored, Honored::Live);
        assert!(!dir.path().join(".obsidian/backlink.json").exists());
        assert_eq!(
            flip_every_toggle(&dir, "backlink", "backlink.json"),
            "{\n  \"backlinkInDocument\": true\n}"
        );
    }

    /// The Canvas tab: Obsidian's eight rows in order, with the folder row
    /// hidden until `folder` is picked, each dropdown writing the string
    /// Obsidian writes, both snap toggles, the folder field and the zoom
    /// threshold slider writing their own keys, and every row live.
    #[test]
    fn the_canvas_tab_shows_obsidians_rows_and_writes_its_observed_keys() {
        let (dir, mut state) = vault();
        assert_eq!(
            plugin_rows(&state, "canvas"),
            [
                "Default location for new canvas files",
                "Default mouse wheel behavior",
                "Default Ctrl + Drag behavior",
                "Show card names",
                "Snap to grid",
                "Snap to objects",
                "Zoom threshold for hiding card content",
            ]
        );
        let items = SettingsView::plugin_items(&state, &[], "canvas", None);
        assert_eq!(items[0].control, Control::Dropdown("Vault folder".into()));
        assert_eq!(items[1].control, Control::Dropdown("Pan".into()));
        assert_eq!(items[2].control, Control::Dropdown("Show menu".into()));
        assert_eq!(items[3].control, Control::Dropdown("Always".into()));
        assert_eq!(
            items[4].control,
            Control::Toggle(true),
            "snap to grid is on"
        );
        assert_eq!(items[5].control, Control::Toggle(true));
        // The slider is `zoomBreakpoint` (observed 2026-11-16), at 0.
        assert_eq!(items[6].control, Control::Slider("0".into()));
        assert_eq!(items[6].number.map(|n| n.key), Some("zoomBreakpoint"));
        assert!(items.iter().all(|i| i.honored == Honored::Live));
        state
            .apply_setting(&(CANVAS_ZOOM_BREAKPOINT.write)(&state, 50))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let items = SettingsView::plugin_items(&state, &[], "canvas", None);
        assert_eq!(items[6].control, Control::Slider("0.5".into()));
        // Obsidian's first write from the slider alone.
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".obsidian/canvas.json")).unwrap(),
            "{\n  \"snapToObjects\": true,\n  \"snapToGrid\": true,\n  \"zoomBreakpoint\": 0.5\n}"
        );

        // Every option of every dropdown: written, reloaded, read back, and
        // the one key it wrote is the one Obsidian wrote.
        for typed in [
            CANVAS_NEW_FILE_LOCATION,
            CANVAS_WHEEL_BEHAVIOR,
            CANVAS_MOD_DRAG_BEHAVIOR,
            CANVAS_CARD_LABELS,
        ] {
            for (label, value) in typed.options {
                state.apply_setting(&(typed.write)(&state, value)).unwrap();
                state = VaultState::load(&dir.path().to_path_buf()).unwrap();
                assert_eq!(typed.label(&state), *label, "{}", typed.key);
                assert_eq!((typed.read)(&state), *value, "{}", typed.key);
            }
        }
        // `folder` is the option that reveals the folder row, as its twin on
        // the Files and links tab does.
        state
            .apply_setting(&(CANVAS_NEW_FILE_LOCATION.write)(&state, "folder"))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let rows = plugin_rows(&state, "canvas");
        assert_eq!(rows[1], "Folder to create new canvas files in");
        assert_eq!(rows.len(), 8);
        let revealed = SettingsView::plugin_items(&state, &[], "canvas", None);
        assert_eq!(revealed[1].field.map(|f| f.key), Some("newFileFolderPath"));
        assert_eq!(
            revealed[1].desc.as_ref(),
            "Newly created canvas files will appear under this folder."
        );

        let file = flip_every_toggle(&dir, "canvas", "canvas.json");
        let json: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(json["snapToGrid"], json!(false));
        assert_eq!(json["snapToObjects"], json!(false));
        assert_eq!(json["newFileLocation"], json!("folder"));
        assert_eq!(json["defaultWheelBehavior"], json!("zoom"));
        assert_eq!(json["defaultModDragBehavior"], json!("group"));
        assert_eq!(json["cardLabelVisibility"], json!("never"));
        assert_eq!(json["zoomBreakpoint"], json!(0.5));
        assert_eq!(
            json.as_object().map(|o| o.len()),
            Some(7),
            "a row with no observed key wrote one anyway: {file}"
        );
    }

    /// The Page preview tab: a heading with no control and ten toggles, each
    /// writing the key named after its surface rather than after its row.
    #[test]
    fn the_page_preview_tab_writes_one_key_per_surface() {
        let (dir, state) = vault();
        let items = SettingsView::plugin_items(&state, &[], "page-preview", None);
        assert_eq!(
            plugin_rows(&state, "page-preview"),
            [
                "Require Ctrl to trigger page preview on hover",
                "Search, Backlinks, and Outgoing links",
                "Reading view",
                "Editing view",
                "Tab header",
                "Files",
                "Properties view",
                "Bookmarks",
                "Outline",
                "Bases",
                "Graph view",
            ]
        );
        assert!(items[0].heading, "the first row is the heading");
        assert_eq!(items[0].control, Control::None);
        // Reading view is the one surface that is off when its key is absent.
        assert_eq!(items[2].control, Control::Toggle(false));
        // Every surface previews but the File properties view, which Scoria
        // does not have.
        for row in &items[1..] {
            let live = row.name.as_ref() != "Properties view";
            let want = if live { Honored::Live } else { Honored::No };
            assert_eq!(row.honored, want, "{}", row.name);
            assert!(row.desc.is_empty(), "{} has a description", row.name);
        }

        let file = flip_every_toggle(&dir, "page-preview", "page-preview.json");
        let json: Value = serde_json::from_str(&file).unwrap();
        for (key, want) in [
            ("search", false),
            ("preview", true),
            ("editor", false),
            ("tab-header", false),
            ("file-explorer", false),
            ("properties", false),
            ("bookmarks", false),
            ("outline", false),
            ("bases", false),
            ("graph", false),
        ] {
            assert_eq!(json[key], json!(want), "{key} in {file}");
        }
        assert_eq!(json.as_object().map(|o| o.len()), Some(10));
    }

    /// The Note composer tab: the dropdown writes `replacementText`, the
    /// field `template` and the toggle `askBeforeMerging`, and the first
    /// write on a vault with no file carries `askBeforeMerging: true`
    /// before its own key, as Obsidian's did (2026-11-09).
    #[test]
    fn the_note_composer_tab_writes_its_three_keys_the_way_obsidian_does() {
        let (dir, state) = vault();
        let file = dir.path().join(".obsidian/note-composer.json");
        state
            .apply_setting(&(COMPOSER_REPLACEMENT_TEXT.write)(&state, "embed"))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\n  \"askBeforeMerging\": true,\n  \"replacementText\": \"embed\"\n}"
        );
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        state
            .apply_setting(&(COMPOSER_TEMPLATE.write)(&state, "Templates/Composer.md"))
            .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!((COMPOSER_TEMPLATE.read)(&state), "Templates/Composer.md");
        state
            .apply_setting(&(COMPOSER_TEMPLATE.write)(&state, ""))
            .unwrap();
        let json: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(json["template"], json!(""), "cleared, not removed");
        let items = SettingsView::plugin_items(&state, &[], "note-composer", None);
        assert!(items.iter().all(|i| i.honored == Honored::Live));
        assert!(items[1].field.is_some());
    }

    #[test]
    fn the_note_composer_tabs_dropdown_and_toggle_round_trip() {
        let (dir, mut state) = vault();
        assert_eq!(
            plugin_rows(&state, "note-composer"),
            [
                "Text after extraction",
                "Template file location",
                "Confirm file merge",
            ]
        );
        let items = SettingsView::plugin_items(&state, &[], "note-composer", None);
        assert_eq!(
            items[0].control,
            Control::Dropdown("Link to new file".into())
        );
        assert_eq!(
            items[1].desc.as_ref(),
            "Template file to use when merging or extracting. Available variables: {{content}}, {{fromTitle}}, {{newTitle}}, {{date:FORMAT}}, e.g. {{date:YYYY-MM-DD}}."
        );
        assert_eq!(items[2].control, Control::Toggle(true), "on by default");

        for (label, value) in COMPOSER_REPLACEMENT_TEXT.options {
            state
                .apply_setting(&(COMPOSER_REPLACEMENT_TEXT.write)(&state, value))
                .unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(COMPOSER_REPLACEMENT_TEXT.label(&state), *label);
        }
        let file = flip_every_toggle(&dir, "note-composer", "note-composer.json");
        let json: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(json["askBeforeMerging"], json!(false));
        assert_eq!(json["replacementText"], json!("none"));
        assert_eq!(json.as_object().map(|o| o.len()), Some(2));
    }

    /// The Unique note creator tab as 1.15.0 showed it, and the probe's own
    /// sequence of edits -- folder, template, template cleared, format,
    /// format cleared, folder cleared -- leaving `zk-prefixer.json` byte for
    /// byte as Obsidian left it after each (`settings:s01-tab-zk`).
    #[test]
    fn the_unique_note_creator_tab_writes_zk_prefixer_json_as_obsidian_did() {
        let (dir, mut state) = vault();
        assert_eq!(
            plugin_rows(&state, "zk-prefixer"),
            [
                "New file location",
                "Template file location",
                "Unique prefix format",
            ]
        );
        let sample = |pattern: &str| {
            format!(
                "For more syntax, refer to format reference\nYour current syntax looks like this: {}",
                templates::format(pattern, &crate::workspace::now())
            )
        };
        let zk = SettingsView::plugin_items(&state, &[], "zk-prefixer", None);
        assert_eq!(zk[2].desc.as_ref(), sample("YYYYMMDDHHmm"));
        let fields: Vec<TextField> = zk.iter().map(|row| row.field.expect("a field")).collect();
        assert_eq!(
            fields.iter().map(|f| f.placeholder).collect::<Vec<_>>(),
            [
                "Example: folder 1/folder 2",
                "Example: folder1/note",
                "YYYYMMDDHHmm"
            ]
        );
        assert!(!dir.path().join(".obsidian/zk-prefixer.json").exists());
        let steps: [(TextField, &str, &str); 6] = [
            (ZK_FOLDER, "Zettel", "{\n  \"folder\": \"Zettel\"\n}"),
            (
                ZK_TEMPLATE,
                "Templates/Unique.md",
                "{\n  \"folder\": \"Zettel\",\n  \"template\": \"Templates/Unique.md\"\n}",
            ),
            (
                ZK_TEMPLATE,
                "",
                "{\n  \"folder\": \"Zettel\",\n  \"template\": \"\"\n}",
            ),
            (
                ZK_FORMAT,
                "YYYY-MM-DD-HHmmss",
                "{\n  \"folder\": \"Zettel\",\n  \"template\": \"\",\n  \"format\": \"YYYY-MM-DD-HHmmss\"\n}",
            ),
            (
                ZK_FORMAT,
                "",
                "{\n  \"folder\": \"Zettel\",\n  \"template\": \"\",\n  \"format\": \"\"\n}",
            ),
            (
                ZK_FOLDER,
                "",
                "{\n  \"folder\": \"\",\n  \"template\": \"\",\n  \"format\": \"\"\n}",
            ),
        ];
        for (field, value, bytes) in steps {
            state.apply_setting(&(field.write)(&state, value)).unwrap();
            let file =
                std::fs::read_to_string(dir.path().join(".obsidian/zk-prefixer.json")).unwrap();
            assert_eq!(file, bytes, "after {} = {value:?}", field.key);
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!((field.read)(&state), value);
            if field.same(&ZK_FORMAT) {
                // The sample follows the field, and goes back to the
                // default's when it is cleared.
                let zk = SettingsView::plugin_items(&state, &[], "zk-prefixer", None);
                let pattern = if value.is_empty() {
                    "YYYYMMDDHHmm"
                } else {
                    value
                };
                assert_eq!(zk[2].desc.as_ref(), sample(pattern));
            }
        }
    }

    /// The File recovery tab: the two number fields write
    /// `file-recovery.json` byte for byte as Obsidian 1.15.0 did while the
    /// probe typed into them (`2026-11-09-file-recovery.json`,
    /// `s05-settings-typed`), refused values writing nothing; the two
    /// fields set the snapshots' clock, and the two buttons open and clear
    /// the snapshots.
    #[test]
    fn the_file_recovery_tab_writes_file_recovery_json_as_obsidian_did() {
        let (dir, mut state) = vault();
        assert_eq!(
            plugin_rows(&state, "file-recovery"),
            [
                "Snapshot interval",
                "History length",
                "Snapshots",
                "Clear history",
            ]
        );
        let recovery = SettingsView::plugin_items(&state, &[], "file-recovery", None);
        assert_eq!(recovery[0].control, Control::Text("5".into()));
        assert_eq!(recovery[1].control, Control::Text("7".into()));
        assert_eq!(recovery[2].control, Control::Button("View".into()));
        assert_eq!(recovery[3].control, Control::Button("Clear".into()));
        // Every row acts now: the buttons since 2026-11-15.
        for row in &recovery {
            assert_ne!(row.honored, Honored::No, "{}", row.name);
        }
        assert_eq!(recovery[0].field.map(|f| f.key), Some("intervalMinutes"));
        assert_eq!(recovery[1].field.map(|f| f.key), Some("keepDays"));
        assert!(recovery[2].field.is_none() && recovery[3].field.is_none());
        let path = dir.path().join(".obsidian/file-recovery.json");
        assert!(!path.exists());
        let both =
            |i: &str, k: &str| format!("{{\n  \"intervalMinutes\": {i},\n  \"keepDays\": {k}\n}}");
        // The probe's sequence, less the two emptied fields (see the tab's
        // note): each value typed and the file after it, `None` where
        // Obsidian wrote nothing.
        let steps: [(TextField, &str, Option<String>); 9] = [
            (RECOVERY_INTERVAL, "10", Some(both("10", "7"))),
            (RECOVERY_KEEP_DAYS, "30", Some(both("10", "30"))),
            (RECOVERY_INTERVAL, "0", Some(both("0", "30"))),
            (RECOVERY_INTERVAL, "-1", None),
            (RECOVERY_INTERVAL, "2.5", Some(both("2.5", "30"))),
            (RECOVERY_KEEP_DAYS, "0", None),
            (RECOVERY_KEEP_DAYS, "0.5", None),
            (RECOVERY_INTERVAL, "5", Some(both("5", "30"))),
            (RECOVERY_KEEP_DAYS, "7", Some(both("5", "7"))),
        ];
        let mut expected = None;
        for (field, value, bytes) in steps {
            state.apply_setting(&(field.write)(&state, value)).unwrap();
            if bytes.is_some() {
                expected = bytes;
            }
            let file = std::fs::read_to_string(&path).ok();
            assert_eq!(file, expected, "after {} = {value:?}", field.key);
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        }
        assert_eq!((RECOVERY_INTERVAL.read)(&state), "5");
        let recovery = SettingsView::plugin_items(&state, &[], "file-recovery", None);
        assert_eq!(recovery[1].control, Control::Text("7".into()));
        // A refused value before anything was written creates no file.
        let (dir, state) = vault();
        state
            .apply_setting(&(RECOVERY_INTERVAL.write)(&state, "abc"))
            .unwrap();
        assert!(!dir.path().join(".obsidian/file-recovery.json").exists());
    }

    /// The Web viewer tab: Obsidian's nine rows, the four keys the probe saw
    /// written, and the five rows it did not see a key for drawn and inert.
    #[test]
    fn the_web_viewer_tab_writes_the_four_keys_the_probe_saw() {
        let (dir, mut state) = vault();
        assert_eq!(
            plugin_rows(&state, "webviewer"),
            [
                "Open external links",
                "Homepage",
                "Saved page folder",
                "Search engine",
                "Custom search engine",
                "Enable ad blocker",
                "Ad blocking rules",
                "Ad block update frequency",
                "Web viewer data",
            ]
        );
        let items = SettingsView::plugin_items(&state, &[], "webviewer", None);
        assert_eq!(items[0].control, Control::Toggle(true));
        assert_eq!(items[3].control, Control::Dropdown("DuckDuckGo".into()));
        // An untouched field reads as the URL Obsidian shows in it.
        assert_eq!(
            items[4].control,
            Control::Text(WEBVIEWER_DEFAULT_SEARCH_URL.into())
        );
        assert_eq!(items[5].control, Control::Toggle(true));
        assert_eq!(
            items[6].control,
            Control::Text(
                "https://easylist.to/easylist/easylist.txt\nhttps://easylist.to/easylist/easyprivacy.txt".into()
            )
        );
        assert_eq!(items[7].control, Control::Slider("4".into()));
        assert_eq!(
            items[8].control,
            Control::Button("Clear web viewer data".into())
        );
        for ix in [1, 2, 6, 7, 8] {
            assert!(
                items[ix].field.is_none() && items[ix].number.is_none(),
                "{} writes a key nobody observed",
                items[ix].name
            );
        }
        assert!(items.iter().all(|i| i.honored == Honored::No));

        for (label, value) in WEB_SEARCH_ENGINE.options {
            state
                .apply_setting(&(WEB_SEARCH_ENGINE.write)(&state, value))
                .unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(WEB_SEARCH_ENGINE.label(&state), *label);
        }
        state
            .apply_setting(&(WEB_CUSTOM_SEARCH_ENGINE.write)(
                &state,
                "https://example.com/?q=%s",
            ))
            .unwrap();
        let file = flip_every_toggle(&dir, "webviewer", "webviewer.json");
        let json: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(json["openExternalURLs"], json!(false));
        assert_eq!(json["enableAdblocking"], json!(false));
        assert_eq!(json["searchEngine"], json!("custom"));
        assert_eq!(
            json["customSearchEngine"],
            json!("https://example.com/?q=%s")
        );
        assert_eq!(json.as_object().map(|o| o.len()), Some(4), "{file}");
    }

    /// Sync's tab had no rows at all in Obsidian, because the probe's vault
    /// was not signed in. The placeholder arm would claim Scoria does not
    /// read a settings file this plugin has not got, so the tab says what is
    /// true instead — and is tagged, like every row that changes nothing.
    #[test]
    fn the_sync_tab_says_why_it_has_no_options() {
        let (_dir, state) = vault();
        let items = SettingsView::plugin_items(&state, &[], "sync", None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name.as_ref(), "Sync");
        assert_eq!(items[0].control, Control::None);
        assert_eq!(items[0].honored, Honored::No);
        // Every tab Obsidian lists now builds rows of its own; the
        // placeholder is left for a plugin that grows an options tab later.
        for (id, _) in PLUGIN_TABS {
            let rows = plugin_rows(&state, id);
            assert!(
                rows != ["Options not shown yet"],
                "{id} still shows the placeholder"
            );
        }
        assert_eq!(
            plugin_rows(&state, "not-a-plugin"),
            ["Options not shown yet"]
        );
    }

    /// Obsidian writes the placeholder rather than an empty string when the
    /// attachment folder is cleared, which the phase 3 probe caught.
    #[test]
    fn clearing_the_attachment_folder_writes_its_placeholder() {
        let (_dir, state) = vault();
        let change = (ATTACHMENT_FOLDER.write)(&state, "");
        let SettingChange::App(app) = &change else {
            panic!("wrote the wrong file");
        };
        assert_eq!(app.attachment_folder_path.as_deref(), Some("Attachments"));
        // The Subfolder name row is the same key behind a `./`, so an empty
        // one leaves the value the subfolder option itself writes. Obsidian
        // clearing this row is unprobed; the sibling's rule is the guess.
        let change = (SUBFOLDER_NAME.write)(&state, "");
        let SettingChange::App(app) = &change else {
            panic!("wrote the wrong file");
        };
        assert_eq!(app.attachment_folder_path.as_deref(), Some("./Attachments"));
        // The other field keeps an empty string, as Obsidian does for it.
        let change = (NEW_FILE_FOLDER.write)(&state, "");
        let SettingChange::App(app) = &change else {
            panic!("wrote the wrong file");
        };
        assert_eq!(app.new_file_folder_path.as_deref(), Some(""));
    }

    /// Every row the Files and links tab builds, as a name and what its
    /// control shows, for the tests that check which dependent row an
    /// option reveals.
    fn files_rows(state: &VaultState) -> Vec<(String, String)> {
        SettingsView::files_items(state)
            .into_iter()
            .map(|item| {
                let value = match &item.control {
                    Control::Dropdown(v)
                    | Control::Text(v)
                    | Control::Slider(v)
                    | Control::Button(v) => v.to_string(),
                    Control::Color(v) | Control::Navigable(v) | Control::AppIcon(v) => {
                        v.to_string()
                    }
                    Control::Toggle(on) => on.to_string(),
                    Control::File { value, .. } => value.to_string(),
                    Control::None | Control::Languages => String::new(),
                };
                (item.name.to_string(), value)
            })
            .collect()
    }

    fn row(state: &VaultState, name: &str) -> Option<String> {
        files_rows(state)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v)
    }

    /// The Excluded files row opens its page and reads what Obsidian
    /// 1.15.1's did: nothing for no rules, the rule for one, "N rules"
    /// otherwise; and it is read, so it carries no tag. A change written
    /// through `apply_setting` is what search sees next.
    #[test]
    fn the_excluded_files_row_opens_its_page_and_counts_the_rules() {
        let (dir, mut state) = vault();
        let item = || {
            SettingsView::files_items(&state)
                .into_iter()
                .find(|i| i.name.as_ref() == "Excluded files")
                .expect("the Files tab has the row")
        };
        assert_eq!(item().page, Some(Page::ExcludedFiles));
        assert_eq!(item().honored, Honored::Live);
        assert_eq!(row(&state, "Excluded files").as_deref(), Some(""));
        let app_json = dir.path().join(".obsidian/app.json");
        for (text, want) in [
            (r#"{"userIgnoreFilters":["Archive/"]}"#, "Archive/"),
            (
                r#"{"userIgnoreFilters":["Archive/","Data","Other/"]}"#,
                "3 rules",
            ),
            (r#"{"userIgnoreFilters":null}"#, ""),
        ] {
            std::fs::write(&app_json, text).unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(
                row(&state, "Excluded files").as_deref(),
                Some(want),
                "{text}"
            );
        }
        assert!(!state.is_excluded("Note.md"));
        let mut config = state.app().clone();
        config.set_ignore_filters(vec!["Note".into()]);
        state.apply_setting(&SettingChange::App(config)).unwrap();
        assert!(state.is_excluded("Note.md"));
        assert_eq!(
            std::fs::read_to_string(&app_json).unwrap(),
            "{\n  \"userIgnoreFilters\": [\n    \"Note\"\n  ]\n}"
        );
    }

    /// The spec's option table, row by row: the label each of the four
    /// options shows, the `attachmentFolderPath` it writes, and the one
    /// dependent row it reveals.
    #[test]
    fn each_attachment_location_writes_its_shape_and_reveals_its_row() {
        let (dir, mut state) = vault();
        let table = [
            ("Vault folder", "/", None),
            ("Same folder as current file", "./", None),
            (
                "In subfolder under current folder",
                "./Attachments",
                Some(("Subfolder name", "Attachments")),
            ),
            (
                "In the folder specified below",
                "Attachments",
                Some(("Attachment folder path", "Attachments")),
            ),
        ];
        assert_eq!(
            ATTACHMENT_LOCATION.options.len(),
            table.len(),
            "the dropdown has four options"
        );
        for (ix, (label, value, dependent)) in table.into_iter().enumerate() {
            assert_eq!(ATTACHMENT_LOCATION.options[ix], (label, value));
            state
                .apply_setting(&(ATTACHMENT_LOCATION.write)(&state, value))
                .unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(
                state.app().attachment_folder_path.as_deref(),
                Some(value),
                "{label} wrote the wrong value"
            );
            assert_eq!(
                row(&state, "Default location for new attachments").as_deref(),
                Some(label),
                "{label} is not what the row shows"
            );
            for name in ["Attachment folder path", "Subfolder name"] {
                let shown = row(&state, name);
                match dependent {
                    Some((revealed, text)) if revealed == name => {
                        assert_eq!(shown.as_deref(), Some(text), "{label} revealed {name}")
                    }
                    _ => assert!(shown.is_none(), "{label} revealed {name}: {shown:?}"),
                }
            }
        }
    }

    /// The three dependent rows are the ones Obsidian builds but does not
    /// show at the default settings, and a vault with no `app.json` is that
    /// default.
    #[test]
    fn the_dependent_rows_are_hidden_until_an_option_reveals_them() {
        let (dir, state) = vault();
        assert_eq!(ATTACHMENT_LOCATION.label(&state), "Vault folder");
        assert_eq!(NEW_FILE_LOCATION.label(&state), "Vault folder");
        for hidden in [
            "Attachment folder path",
            "Subfolder name",
            "Folder to create new notes in",
        ] {
            assert!(row(&state, hidden).is_none(), "{hidden} was built");
        }
        // An absent key is not the `/` the first option writes — which is
        // what makes the first pick of that option write at all, rather
        // than read as the value already there.
        assert_eq!((ATTACHMENT_LOCATION.read)(&state), "");
        assert_ne!(
            (ATTACHMENT_LOCATION.read)(&state),
            ATTACHMENT_LOCATION.options[0].1
        );
        state
            .apply_setting(&(ATTACHMENT_LOCATION.write)(&state, "/"))
            .unwrap();
        let written = std::fs::read_to_string(dir.path().join(".obsidian/app.json")).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&written).unwrap(),
            json!({ "attachmentFolderPath": "/" }),
            "the first pick left {written}"
        );
    }

    /// A name typed into either dependent row leaves a value that is none
    /// of the four the options write, and that value has to come back as
    /// the option it was typed under.
    #[test]
    fn a_typed_attachment_path_reads_back_into_the_row_it_came_from() {
        let (dir, mut state) = vault();
        let table = [
            (
                ATTACHMENT_FOLDER,
                "att/deep/new",
                "att/deep/new",
                "In the folder specified below",
                "Attachment folder path",
            ),
            (
                SUBFOLDER_NAME,
                "Pictures",
                "./Pictures",
                "In subfolder under current folder",
                "Subfolder name",
            ),
        ];
        for (field, typed, stored, label, name) in table {
            state.apply_setting(&(field.write)(&state, typed)).unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(state.app().attachment_folder_path.as_deref(), Some(stored));
            assert_eq!(
                row(&state, "Default location for new attachments").as_deref(),
                Some(label),
                "{stored} showed the wrong option"
            );
            assert_eq!(row(&state, name).as_deref(), Some(typed));
        }
    }

    /// "Default location for new notes" is the three-option dropdown over
    /// `newFileLocation` the 2026-10-25 capture recorded — `root`, `current`
    /// and `folder` — and only `folder` reveals the folder row. The spec's
    /// Files-and-links table calls it "the same four values as attachments",
    /// which the same capture contradicts.
    #[test]
    fn each_new_note_location_reveals_only_its_own_row() {
        let (dir, mut state) = vault();
        assert_eq!(
            NEW_FILE_LOCATION.options,
            &[
                ("Vault folder", "root"),
                ("Same folder as current file", "current"),
                ("In the folder specified below", "folder"),
            ][..]
        );
        for (label, value) in NEW_FILE_LOCATION.options {
            state
                .apply_setting(&(NEW_FILE_LOCATION.write)(&state, value))
                .unwrap();
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            assert_eq!(
                row(&state, "Default location for new notes").as_deref(),
                Some(*label)
            );
            assert_eq!(
                row(&state, "Folder to create new notes in").is_some(),
                *value == "folder",
                "{label} and its folder row"
            );
        }
    }

    /// A click with a dropdown open is spent closing it: Obsidian's native
    /// `<select>` swallows the first outside click, so the toggle under the
    /// option list does not flip.
    #[test]
    fn a_click_with_a_dropdown_open_is_spent_closing_it() {
        let mut menu = Some(ATTACHMENT_LOCATION.key);
        assert!(popover_swallows_click(&mut menu));
        assert_eq!(menu, None, "the click closed the popover");
        assert!(
            !popover_swallows_click(&mut menu),
            "the next click goes through"
        );
    }

    /// Escape takes the innermost thing open, so a dropdown closes without
    /// taking the modal with it and a page backs out to its tab.
    #[test]
    fn escape_closes_the_innermost_thing_open() {
        assert_eq!(escape_closes(false, false, false), Escape::Modal);
        assert_eq!(escape_closes(false, true, false), Escape::Popover);
        assert_eq!(escape_closes(true, false, false), Escape::Capture);
        assert_eq!(escape_closes(true, true, false), Escape::Capture);
        // A page is outside a dropdown it holds and inside the modal.
        assert_eq!(escape_closes(false, false, true), Escape::Page);
        assert_eq!(escape_closes(false, true, true), Escape::Popover);
        assert_eq!(escape_closes(true, false, true), Escape::Capture);
    }

    #[test]
    fn a_setting_at_its_default_is_written_rather_than_removed() {
        // Obsidian keeps the key with its explicit value, which the phase 3
        // probe settled for every kind of value; Scoria has no way of
        // removing a config key and does not need one.
        let (dir, state) = vault();
        let default = NEW_LINK_FORMAT.options[0].1;
        state
            .apply_setting(&(NEW_LINK_FORMAT.write)(&state, default))
            .unwrap();
        let written = std::fs::read_to_string(dir.path().join(".obsidian/app.json")).unwrap();
        assert!(
            written.contains("\"newLinkFormat\": \"shortest\""),
            "the default was not written: {written}"
        );
    }

    /// A click on a control while a text field is open changes two settings
    /// at once, and every change carries the whole config file. Both built
    /// from the one reading of the vault, the second write puts back what
    /// the first had just changed — which is why the view commits the field
    /// and defers the control's own change until that write has landed.
    #[test]
    fn a_control_changed_with_a_field_open_has_to_be_built_after_it() {
        let (_dir, state) = vault();
        state
            .apply_setting(&(NEW_FILE_FOLDER.write)(&state, "Before"))
            .unwrap();
        let from_one_reading = Flag::App(FOCUS_NEW_TAB).toggled(&state);
        state
            .apply_setting(&(NEW_FILE_FOLDER.write)(&state, "Notes"))
            .unwrap();
        state.apply_setting(&from_one_reading).unwrap();
        assert_eq!(
            state.app().new_file_folder_path.as_deref(),
            Some("Before"),
            "a change built before the write it lands after no longer \
             puts back what that write changed"
        );

        let (_dir, state) = vault();
        state
            .apply_setting(&(NEW_FILE_FOLDER.write)(&state, "Before"))
            .unwrap();
        state
            .apply_setting(&(NEW_FILE_FOLDER.write)(&state, "Notes"))
            .unwrap();
        let after_the_field = Flag::App(FOCUS_NEW_TAB).toggled(&state);
        state.apply_setting(&after_the_field).unwrap();
        assert_eq!(
            state.app().new_file_folder_path.as_deref(),
            Some("Notes"),
            "the field's value was dropped by the control's write"
        );
        assert_eq!(
            state.app().focus_new_tab,
            Some(false),
            "the toggle's own value was dropped"
        );
    }

    /// `editor:toggle-readable-line-length` and `editor:toggle-line-numbers`
    /// are the Editor tab's two rows run as commands: each builds exactly
    /// the change a click on its row builds, and writes only its own key.
    #[test]
    fn the_toggle_commands_write_what_their_editor_rows_write() {
        for (id, row, key) in [
            (
                "editor:toggle-readable-line-length",
                "Readable line length",
                "readableLineLength",
            ),
            (
                "editor:toggle-line-numbers",
                "Line numbers",
                "showLineNumber",
            ),
        ] {
            let (dir, _) = vault();
            let path = dir.path().join(".obsidian/app.json");
            std::fs::write(&path, "{\n  \"tabSize\": 2\n}").unwrap();
            let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            let flag = SettingsView::editor_items(&state)
                .into_iter()
                .find(|i| i.name.as_ref() == row)
                .and_then(|i| i.flag)
                .unwrap_or_else(|| panic!("no {row} row"));
            let before = flag.is_on(&state);
            let change = toggle_command(id, &state).expect(id);
            assert_eq!(change, flag.toggled(&state), "{id} and its row differ");
            state.apply_setting(&change).unwrap();
            assert_eq!(flag.is_on(&state), !before, "{id} did not flip {key}");
            let written = std::fs::read_to_string(&path).unwrap();
            let json: serde_json::Value = serde_json::from_str(&written).unwrap();
            let keys: Vec<&str> = json
                .as_object()
                .unwrap()
                .keys()
                .map(|k| k.as_str())
                .collect();
            assert_eq!(keys, ["tabSize", key], "{id} wrote {written}");
            assert_eq!(json[key], serde_json::Value::Bool(!before));
            // Run again, it puts the value back and keeps the key.
            // `toggle_command` lets its read guard go before returning, so
            // the write can take the lock.
            let again = toggle_command(id, &state).unwrap();
            state.apply_setting(&again).unwrap();
            assert_eq!(flag.is_on(&state), before);
        }
        let (_dir, state) = vault();
        assert_eq!(toggle_command("editor:toggle-bold", &state), None);
    }

    /// `editor:toggle-spellcheck` over two runs, from no key and from
    /// `false`: `app.json`'s bytes after each are Obsidian 1.15.0's (the
    /// 2026-11-09 `attachments-app-info` probe, `s01`), the key written
    /// even when it goes back to the default.
    #[test]
    fn toggle_spellcheck_writes_obsidians_bytes_over_two_runs() {
        for (start, first, second) in [
            (
                "{}",
                "{\n  \"spellcheck\": false\n}",
                "{\n  \"spellcheck\": true\n}",
            ),
            (
                "{\n  \"spellcheck\": false\n}",
                "{\n  \"spellcheck\": true\n}",
                "{\n  \"spellcheck\": false\n}",
            ),
        ] {
            let (dir, _) = vault();
            let path = dir.path().join(".obsidian/app.json");
            std::fs::write(&path, start).unwrap();
            let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
            let change = toggle_command("editor:toggle-spellcheck", &state).unwrap();
            state.apply_setting(&change).unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                first,
                "from {start}"
            );
            let change = toggle_command("editor:toggle-spellcheck", &state).unwrap();
            state.apply_setting(&change).unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                second,
                "from {start}"
            );
        }
    }

    /// `app:toggle-ribbon` is the Interface tab's "Show ribbon" row: over
    /// two runs it appends `showRibbon: false` after the keys already there
    /// and then writes `true`, keeping the key, which are Obsidian 1.15.0's
    /// bytes; `workspace.json` and `app.json` are not touched.
    #[test]
    fn toggle_ribbon_writes_show_ribbon_after_the_keys_already_there() {
        let (dir, _) = vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("appearance.json");
        std::fs::write(&path, "{\n  \"baseFontSizeAction\": true\n}").unwrap();
        let app_before = std::fs::read(config.join("app.json")).ok();
        let layout_before = std::fs::read(config.join("workspace.json")).ok();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let flag = SettingsView::interface_items(&state)
            .into_iter()
            .find(|i| i.name.as_ref() == "Show ribbon")
            .and_then(|i| i.flag)
            .expect("a Show ribbon row");
        let change = toggle_command("app:toggle-ribbon", &state).unwrap();
        assert_eq!(
            change,
            flag.toggled(&state),
            "the command and its row differ"
        );
        state.apply_setting(&change).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"baseFontSizeAction\": true,\n  \"showRibbon\": false\n}"
        );
        let again = toggle_command("app:toggle-ribbon", &state).unwrap();
        state.apply_setting(&again).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"baseFontSizeAction\": true,\n  \"showRibbon\": true\n}"
        );
        assert_eq!(std::fs::read(config.join("app.json")).ok(), app_before);
        assert_eq!(
            std::fs::read(config.join("workspace.json")).ok(),
            layout_before
        );
    }

    /// The three rows of the probe: from no key, from `source` and from
    /// `preview`, with the notice each showed; an unknown key rides along.
    #[test]
    fn toggle_default_view_mode_flips_source_and_preview_with_its_notices() {
        let (dir, _) = vault();
        let path = dir.path().join(".obsidian/app.json");
        std::fs::write(&path, "{}").unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let (change, notice) = toggle_default_view_mode(&state.app());
        assert_eq!(notice, "Switched default view mode to reading view.");
        state.apply_setting(&change).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"defaultViewMode\": \"preview\"\n}"
        );
        let (change, notice) = toggle_default_view_mode(&state.app());
        assert_eq!(notice, "Switched default view mode to editing view.");
        state.apply_setting(&change).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"defaultViewMode\": \"source\"\n}"
        );
        let (change, notice) = toggle_default_view_mode(&state.app());
        assert_eq!(notice, "Switched default view mode to reading view.");
        state.apply_setting(&change).unwrap();

        std::fs::write(
            &path,
            "{\n  \"probeUnknown\": [1, 2],\n  \"defaultViewMode\": \"preview\"\n}",
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let (change, _) = toggle_default_view_mode(&state.app());
        state.apply_setting(&change).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["defaultViewMode"], "source");
        assert_eq!(json["probeUnknown"], serde_json::json!([1, 2]));
    }

    /// `obsidian` and `moonstone` swap, the file's other keys kept; under
    /// `system`, no key, or a value Obsidian does not know, nothing is
    /// written.
    #[test]
    fn toggle_light_dark_swaps_the_two_base_themes_and_leaves_system_alone() {
        let (dir, _) = vault();
        let path = dir.path().join(".obsidian/appearance.json");
        std::fs::write(
            &path,
            "{\n  \"accentColor\": \"#ff5721\",\n  \"theme\": \"obsidian\",\n  \"probeUnknown\": true\n}",
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let next = toggle_light_dark(&state.appearance()).expect("a swap");
        state
            .apply_setting(&SettingChange::Appearance(next))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"accentColor\": \"#ff5721\",\n  \"theme\": \"moonstone\",\n  \"probeUnknown\": true\n}"
        );
        let back = toggle_light_dark(&state.appearance()).expect("a swap");
        assert_eq!(back.theme.as_deref(), Some("obsidian"));
        for theme in [Some("system"), None, Some("probe")] {
            let config = AppearanceConfig {
                theme: theme.map(str::to_string),
                ..AppearanceConfig::default()
            };
            assert_eq!(toggle_light_dark(&config), None, "{theme:?}");
        }
    }

    /// Obsidian words this one the other way round: the control is "Use
    /// [[Wikilinks]]", the key is `useMarkdownLinks`.
    #[test]
    fn the_wikilinks_toggle_is_use_markdown_links_negated() {
        let mut config = AppConfig::default();
        assert!(USE_WIKILINKS.is_on(&config), "wikilinks are the default");
        config = USE_WIKILINKS.toggled(&config);
        assert_eq!(config.use_markdown_links, Some(true));
        assert!(!USE_WIKILINKS.is_on(&config));
        config = USE_WIKILINKS.toggled(&config);
        assert_eq!(config.use_markdown_links, Some(false));
        assert!(USE_WIKILINKS.is_on(&config));
    }

    #[test]
    fn a_toggle_shows_the_file_first_and_the_default_when_the_key_is_absent() {
        let mut config = AppConfig::default();
        assert!(SPELLCHECK.is_on(&config), "spellcheck is on by default");
        assert!(!SHOW_LINE_NUMBER.is_on(&config), "line numbers are not");
        config.spellcheck = Some(false);
        assert!(!SPELLCHECK.is_on(&config));
    }

    /// The appearance and switcher files have their own flags; the same
    /// rules hold for them.
    #[test]
    fn the_other_files_toggles_flip_too() {
        let appearance = SHOW_RIBBON.toggled(&AppearanceConfig::default());
        assert_eq!(appearance.show_ribbon, Some(false));
        let switcher = SHOW_EXISTING_ONLY.toggled(&SwitcherConfig::default());
        assert_eq!(switcher.show_existing_only, Some(true));
        // With no `switcher.json` the first change writes all three keys,
        // as Obsidian's does: a file with one key would read there as
        // Show attachments off (Parity gate day 7, D57).
        let first = SHOW_EXISTING_ONLY.toggled(&SwitcherConfig::defaults());
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            r#"{"showExistingOnly":true,"showAttachments":true,"showAllFileTypes":false}"#
        );
        // And a key the file lacks shows as off.
        let lacking: SwitcherConfig =
            serde_json::from_str(r#"{"showExistingOnly":false}"#).unwrap();
        assert!(!SHOW_ATTACHMENTS.is_on(&lacking));
        assert!(SHOW_ATTACHMENTS.is_on(&SwitcherConfig::defaults()));
    }

    /// The navigation lists the enabled plugins' tabs by name, as the gate
    /// vault's ten read in Obsidian 1.15.1, and the Hotkeys chips stand in
    /// its order.
    #[test]
    fn the_plugin_tabs_are_listed_by_name_and_the_chips_in_obsidians_order() {
        let gate = [
            "switcher",
            "sync",
            "backlink",
            "canvas",
            "page-preview",
            "daily-notes",
            "templates",
            "note-composer",
            "command-palette",
            "file-recovery",
        ];
        let names: Vec<&str> = nav_plugin_tabs(|id| gate.contains(&id))
            .into_iter()
            .map(|id| Tab::Plugin(id).name())
            .collect();
        assert_eq!(
            names,
            [
                "Backlinks",
                "Canvas",
                "Command palette",
                "Daily notes",
                "File recovery",
                "Note composer",
                "Page preview",
                "Quick switcher",
                "Sync",
                "Templates"
            ]
        );
        let chips: Vec<&str> = HotkeyFilter::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(chips, ["All", "Assigned", "Assigned by me", "Unassigned"]);
    }

    /// The Quick switcher tab lists "Show all file types" only while Files
    /// and links' toggle of the same name is on, as Obsidian 1.15.1 does
    /// (`tools/obsidian-probe/gate-day7.mjs`, step s11).
    #[test]
    fn the_switcher_lists_all_file_types_only_when_the_vault_shows_them() {
        let (_dir, state) = vault();
        let names = |state: &VaultState| {
            SettingsView::plugin_items(state, &[], "switcher", None)
                .iter()
                .map(|i| i.name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&state), ["Show existing only", "Show attachments"]);
        let on = SHOW_UNSUPPORTED_FILES.toggled(&state.app());
        state.apply_setting(&SettingChange::App(on)).unwrap();
        assert_eq!(
            names(&state),
            [
                "Show existing only",
                "Show attachments",
                "Show all file types"
            ]
        );
    }

    /// A vault with no `core-plugins.json` gets the whole default map, not
    /// a one-key file that would read as "everything else off".
    #[test]
    fn a_missing_core_plugins_file_is_written_whole() {
        let plugins = toggled_core_plugin(None, "graph", true);
        let CorePlugins::Map(map) = &plugins else {
            panic!("expected a map");
        };
        assert_eq!(map.len(), CORE_PLUGINS.len());
        assert_eq!(map.get("graph"), Some(&false), "the toggled one is off");
        assert_eq!(
            map.get("backlink"),
            Some(&true),
            "the others keep their defaults"
        );
    }

    /// A vault to build the tabs against; `VaultState::load` wants a real
    /// folder.
    fn vault() -> (tempfile::TempDir, VaultState) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".obsidian")).unwrap();
        std::fs::write(root.join("Note.md"), "# Note\n").unwrap();
        let state = VaultState::load(&root.to_path_buf()).unwrap();
        (dir, state)
    }

    /// A vault with two themes installed and three snippets, plus the two
    /// theme folders Obsidian drops: one whose manifest names something
    /// other than its folder, one with no manifest at all.
    fn vault_with_css() -> (tempfile::TempDir, VaultState) {
        let (dir, _) = vault();
        let cfg = dir.path().join(".obsidian");
        let theme = |name: &str, manifest: Option<&str>| {
            let folder = cfg.join("themes").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("theme.css"), "body { --h1-color: #f00 }").unwrap();
            if let Some(manifest) = manifest {
                std::fs::write(
                    folder.join("manifest.json"),
                    format!(r#"{{"name":"{manifest}","version":"1.0.0","minAppVersion":"1.0.0","author":"t"}}"#),
                )
                .unwrap();
            }
        };
        theme("Ember", Some("Ember"));
        theme("Zephyr", Some("Zephyr"));
        theme("folder-name", Some("Display Name"));
        theme("Bare", None);
        std::fs::create_dir_all(cfg.join("snippets")).unwrap();
        for name in ["wider", "dim", "tabs"] {
            std::fs::write(
                cfg.join("snippets").join(format!("{name}.css")),
                "body { --file-line-width: 1100px }",
            )
            .unwrap();
        }
        std::fs::write(cfg.join("snippets").join("notes.txt"), "not css").unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        (dir, state)
    }

    /// The Appearance tab, row for row as Obsidian 1.14.5 builds it
    /// ([[Specification#The Appearance tab, Obsidian 1.14.5]]).
    #[test]
    fn the_appearance_tab_builds_obsidians_rows() {
        let (_dir, state) = vault_with_css();
        let css = CssFolders::read(&state);
        let rows: Vec<(String, &'static str)> = SettingsView::appearance_items(&state, &css, None)
            .iter()
            .map(|i| {
                let kind = match &i.control {
                    _ if i.heading => "heading",
                    Control::Dropdown(_) => "dropdown",
                    Control::Color(_) => "color",
                    Control::Navigable(_) => "navigable",
                    Control::AppIcon(_) => "app_icon",
                    Control::Button(_) => "button",
                    Control::Text(_) => "text",
                    Control::Slider(_) => "slider",
                    Control::Toggle(_) => "toggle",
                    Control::None => "none",
                    Control::Languages => "languages",
                    Control::File { .. } => "file",
                };
                (i.name.to_string(), kind)
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("Base color scheme".into(), "dropdown"),
                ("Accent color".into(), "color"),
                ("Themes".into(), "dropdown"),
                ("Current community themes".into(), "button"),
                ("CSS snippets".into(), "navigable"),
                ("Font".into(), "heading"),
                ("Interface font".into(), "navigable"),
                ("Text font".into(), "navigable"),
                ("Monospace font".into(), "navigable"),
                ("Font size".into(), "slider"),
                ("Quick font size adjustment".into(), "toggle"),
                ("Advanced".into(), "heading"),
                ("Custom app icon".into(), "app_icon"),
            ]
        );
        let items = SettingsView::appearance_items(&state, &css, None);
        let row = |name: &str| {
            items
                .iter()
                .find(|i| i.name.as_ref() == name)
                .unwrap_or_else(|| panic!("no {name} row"))
                .clone()
        };
        // The count is of themes installed, and the plural follows it.
        assert_eq!(
            row("Current community themes").desc.as_ref(),
            "You currently have 2 themes installed."
        );
        // Nothing enabled reads "0 enabled", not "None".
        assert_eq!(
            row("CSS snippets").control,
            Control::Navigable("0 enabled".into())
        );
        // An empty font list reads nothing before the chevron.
        assert_eq!(row("Text font").control, Control::Navigable("".into()));
        assert_eq!(row("Text font").page, Some(Page::Font(FontSlot::Text)));
        // The icon's description is Obsidian's, with no full stop.
        assert_eq!(
            row("Custom app icon").desc.as_ref(),
            "Set a custom icon for the app"
        );
        // Every vault row of this tab is read live now that the loader
        // rebuilds the theme from `appearance.json` on every write; the
        // icon is the machine's and only X11 takes it, from the next start.
        for item in &items {
            let want = match item.name.as_ref() {
                "Current community themes" => Honored::No,
                "Custom app icon" if cfg!(target_os = "linux") => Honored::OnRestart,
                "Custom app icon" => Honored::No,
                _ => Honored::Live,
            };
            assert_eq!(item.honored, want, "{}", item.name);
        }
    }

    /// The font rows read the list as Obsidian's row does: nothing, the one
    /// family, or a count (step s06 of `font-pages.mjs`).
    #[test]
    fn a_font_row_reads_its_list() {
        let (dir, _) = vault();
        std::fs::write(
            dir.path().join(".obsidian/appearance.json"),
            r#"{"textFontFamily":"Consolas,Cascadia Mono","monospaceFontFamily":"Consolas","interfaceFontFamily":""}"#,
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let css = CssFolders::read(&state);
        let items = SettingsView::appearance_items(&state, &css, Some("icon.png"));
        let value = |name: &str| {
            items
                .iter()
                .find(|i| i.name.as_ref() == name)
                .map(|i| i.control.clone())
                .unwrap()
        };
        assert_eq!(value("Interface font"), Control::Navigable("".into()));
        assert_eq!(value("Text font"), Control::Navigable("2 fonts".into()));
        assert_eq!(
            value("Monospace font"),
            Control::Navigable("Consolas".into())
        );
        // A chosen icon replaces the description with its picture.
        let icon = items
            .iter()
            .find(|i| i.name.as_ref() == "Custom app icon")
            .unwrap();
        assert_eq!(icon.control, Control::AppIcon("icon.png".into()));
        assert!(icon.desc.is_empty());
    }

    /// What each gesture on a font page does to the list, and the bytes it
    /// writes: Obsidian's own run, step for step (`font-pages.mjs` s02-s05).
    #[test]
    fn the_font_page_edits_write_what_obsidian_writes() {
        let slot = FontSlot::Interface;
        let mut a = AppearanceConfig::default();
        let step = |edit: FontEdit, a: &mut AppearanceConfig| -> String {
            let next = edit
                .apply(&slot.read(a))
                .expect("the edit changes the list");
            *a = slot.write(a, &next);
            a.interface_font_family.clone().unwrap()
        };
        assert_eq!(step(FontEdit::Add("Segoe UI".into()), &mut a), "Segoe UI");
        assert_eq!(
            step(FontEdit::Add("Arial".into()), &mut a),
            "Segoe UI,Arial"
        );
        assert_eq!(
            step(FontEdit::Add("Courier New".into()), &mut a),
            "Segoe UI,Arial,Courier New"
        );
        // A typed name the machine lacks goes on the end like any other.
        assert_eq!(
            step(FontEdit::Add("Probe Sans".into()), &mut a),
            "Segoe UI,Arial,Courier New,Probe Sans"
        );
        // The last row dragged onto the first.
        assert_eq!(
            step(FontEdit::Move { from: 3, to: 0 }, &mut a),
            "Probe Sans,Segoe UI,Arial,Courier New"
        );
        // Delete from the middle out; the last one leaves "".
        assert_eq!(
            step(FontEdit::Remove(2), &mut a),
            "Probe Sans,Segoe UI,Courier New"
        );
        assert_eq!(step(FontEdit::Remove(1), &mut a), "Probe Sans,Courier New");
        assert_eq!(step(FontEdit::Remove(1), &mut a), "Probe Sans");
        assert_eq!(step(FontEdit::Remove(0), &mut a), "");
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(json, r#"{"interfaceFontFamily":""}"#);
        // Edits that change nothing write nothing.
        let list = vec!["Arial".to_string()];
        assert_eq!(FontEdit::Add("arial".into()).apply(&list), None);
        assert_eq!(FontEdit::Add("  ".into()).apply(&list), None);
        assert_eq!(FontEdit::Remove(1).apply(&list), None);
        assert_eq!(FontEdit::Move { from: 0, to: 0 }.apply(&list), None);
        // The other two fields are written under their own keys.
        let text = FontSlot::Text.write(&AppearanceConfig::default(), &["Consolas".into()]);
        assert_eq!(text.text_font_family.as_deref(), Some("Consolas"));
        let mono = FontSlot::Monospace.write(&AppearanceConfig::default(), &["Consolas".into()]);
        assert_eq!(mono.monospace_font_family.as_deref(), Some("Consolas"));
    }

    /// The lower card: the installed families not yet applied that contain
    /// the query, and the typed name first when it names none of them —
    /// "cour" offered itself and Courier, with Courier New already applied.
    #[test]
    fn the_font_page_offers_the_typed_name_and_the_matches() {
        let installed: Vec<String> = ["Arial", "Courier", "Courier New", "Segoe UI"]
            .map(String::from)
            .to_vec();
        let applied = vec!["Courier New".to_string()];
        let (typed, rows) = font_choices(&installed, &applied, "");
        assert_eq!(typed, None);
        assert_eq!(rows, ["Arial", "Courier", "Segoe UI"]);
        let (typed, rows) = font_choices(&installed, &applied, "cour");
        assert_eq!(typed.as_deref(), Some("cour"));
        assert_eq!(rows, ["Courier"]);
        let (typed, rows) = font_choices(&installed, &applied, " Probe Sans ");
        assert_eq!(typed.as_deref(), Some("Probe Sans"));
        assert!(rows.is_empty());
        // A name that is a family already listed is not offered twice.
        assert_eq!(font_choices(&installed, &applied, "arial").0, None);
        assert_eq!(font_choices(&installed, &applied, "courier new").0, None);
    }

    /// "Quick font size adjustment" writes `baseFontSizeAction`, `true`
    /// then `false`, and keeps the key (step s07).
    #[test]
    fn quick_font_size_writes_base_font_size_action() {
        let on = QUICK_FONT_SIZE.toggled(&AppearanceConfig::default());
        assert_eq!(
            serde_json::to_string(&on).unwrap(),
            r#"{"baseFontSizeAction":true}"#
        );
        let off = QUICK_FONT_SIZE.toggled(&on);
        assert_eq!(
            serde_json::to_string(&off).unwrap(),
            r#"{"baseFontSizeAction":false}"#
        );
    }

    /// The Themes dropdown lists what the vault has installed, which is a
    /// folder holding a `manifest.json` that names the folder — and picking
    /// one writes `cssTheme`, with the empty string for Default.
    #[test]
    fn the_themes_picker_lists_installed_themes_only() {
        let (dir, mut state) = vault_with_css();
        let css = CssFolders::read(&state);
        assert_eq!(css.themes, vec!["Ember".to_string(), "Zephyr".to_string()]);
        let items = SettingsView::appearance_items(&state, &css, None);
        let themes = items.iter().find(|i| i.name.as_ref() == "Themes").unwrap();
        let picker = themes.picker.clone().expect("the row carries a picker");
        assert_eq!(picker.key, "cssTheme");
        assert_eq!(
            picker.options,
            vec![
                (SharedString::from("Default"), String::new()),
                ("Ember".into(), "Ember".into()),
                ("Zephyr".into(), "Zephyr".into()),
            ]
        );
        assert_eq!(picker.selected, 0);
        // Picking one writes the name; Default writes the empty string
        // rather than dropping the key, as Obsidian does.
        let mut appearance = state.appearance().clone();
        appearance.css_theme = Some("Zephyr".into());
        state
            .apply_setting(&SettingChange::Appearance(appearance))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let items = SettingsView::appearance_items(&state, &css, None);
        let themes = items.iter().find(|i| i.name.as_ref() == "Themes").unwrap();
        assert_eq!(themes.control, Control::Dropdown("Zephyr".into()));
        assert_eq!(themes.picker.clone().unwrap().selected, 2);
        // And the theme's CSS is what the loader then reads.
        let sheets = crate::theme::sheets_of(&state.root, &state.config_dir(), &state.appearance());
        assert_eq!(sheets.len(), 1);
    }

    /// A snippet toggle appends its name on the way on and takes it out on
    /// the way off, which is the order `enabledCssSnippets` is written in.
    #[test]
    fn a_snippet_toggle_writes_the_enabled_list_in_click_order() {
        let (dir, mut state) = vault_with_css();
        let css = CssFolders::read(&state);
        assert_eq!(
            css.snippets,
            vec!["dim".to_string(), "tabs".into(), "wider".into()],
            "sorted, and the .txt is not one"
        );
        let on = |state: &VaultState, name: &str| {
            state
                .apply_setting(&Flag::CssSnippet(name.to_string()).toggled(state))
                .unwrap();
        };
        for name in ["tabs", "wider", "dim"] {
            on(&state, name);
            state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        }
        assert_eq!(
            state.appearance().enabled_css_snippets,
            Some(vec!["tabs".into(), "wider".into(), "dim".into()])
        );
        assert_eq!(
            CssFolders::read(&state).enabled_count(&state.appearance()),
            3
        );
        // Off again takes the name out and leaves the rest in place.
        on(&state, "wider");
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(
            state.appearance().enabled_css_snippets,
            Some(vec!["tabs".into(), "dim".into()])
        );
        // The rows read it back, in the folder's order whatever the list's.
        let rows = SettingsView::snippet_items(&state, &CssFolders::read(&state), "");
        assert_eq!(
            rows.iter()
                .map(|i| (i.name.to_string(), i.control.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("dim".into(), Control::Toggle(true)),
                ("tabs".into(), Control::Toggle(true)),
                ("wider".into(), Control::Toggle(false)),
            ]
        );
        // The page's search box filters them.
        let found = SettingsView::snippet_items(&state, &CssFolders::read(&state), "TAB");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_ref(), "tabs");
        // A name whose file is gone stays in the file and stops counting.
        std::fs::remove_file(dir.path().join(".obsidian/snippets/dim.css")).unwrap();
        let css = CssFolders::read(&state);
        assert_eq!(
            state.appearance().enabled_css_snippets,
            Some(vec!["tabs".into(), "dim".into()])
        );
        assert_eq!(css.enabled_count(&state.appearance()), 1);
        assert_eq!(
            SettingsView::appearance_items(&state, &css, None)
                .iter()
                .find(|i| i.name.as_ref() == "CSS snippets")
                .unwrap()
                .control,
            Control::Navigable("1 enabled".into())
        );
    }

    /// The accent row stores a `#rrggbb` in lower case for whatever shape
    /// was typed, and "Restore default" writes the empty string rather
    /// than dropping the key.
    #[test]
    fn the_accent_row_stores_a_hex_and_restores_to_empty() {
        assert_eq!(normalize_hex("#E11D48"), "#e11d48");
        assert_eq!(normalize_hex("e11d48"), "#e11d48");
        assert_eq!(normalize_hex(" #f0a "), "#ff00aa");
        for bad in ["", "   ", "#12345", "rebeccapurple", "#gggggg"] {
            assert_eq!(normalize_hex(bad), "", "{bad}");
        }
        let (dir, mut state) = vault_with_css();
        state
            .apply_setting(&(ACCENT_COLOR.write)(&state, "#E11D48"))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(state.appearance().accent_color.as_deref(), Some("#e11d48"));
        assert_eq!((ACCENT_COLOR.read)(&state), "#e11d48");
        // The swatch is that colour, and the accent reaches the theme.
        assert!(crate::theme::accent_swatch("#e11d48").is_some());
        let themed =
            crate::theme::Theme::load(&state.root, &state.config_dir(), &state.appearance(), true);
        assert!(
            (themed.tokens.accent_h - 347.).abs() < 1.,
            "{}",
            themed.tokens.accent_h
        );
        // Restore default: the key stays, holding the empty string.
        state
            .apply_setting(&(ACCENT_COLOR.write)(&state, ""))
            .unwrap();
        state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert_eq!(state.appearance().accent_color.as_deref(), Some(""));
        assert!(crate::theme::accent_swatch("").is_none());
    }

    /// Every preset is a hex the file can hold, or the empty default.
    #[test]
    fn the_accent_presets_are_hexes() {
        for (_, hex) in PICKER_PRESETS {
            assert!(hex.is_empty() || Hsv::of_hex(hex).is_some(), "{hex}");
        }
    }

    /// The frame style is the one dropdown whose value is the machine's,
    /// not the vault's: its options are 1.14.5's three, a pick is a
    /// `SettingChange::Frame` bound for `scoria.json`, and the row is tagged
    /// "on restart" because the window keeps the frame it opened with.
    #[test]
    fn the_frame_style_dropdown_writes_to_the_registry_not_the_vault() {
        let (_dir, state) = vault();
        assert_eq!(
            FRAME_STYLE.options,
            &[
                ("Hidden (default)", "hidden"),
                ("Obsidian frame", "custom"),
                ("Native frame", "native"),
            ]
        );
        for (_, value) in FRAME_STYLE.options {
            match (FRAME_STYLE.write)(&state, value) {
                SettingChange::Frame(v) => assert_eq!(v, *value),
                other => panic!("{value} wrote {}", other.file()),
            }
        }
        assert_eq!(
            SettingChange::Frame("native".into()).file(),
            scoria_vault::registry::FILE_NAME
        );
        let row = SettingsView::interface_items(&state)
            .into_iter()
            .find(|i| i.name.as_ref() == "Window frame style")
            .expect("the Interface tab has the row");
        assert_eq!(row.typed, Some(FRAME_STYLE));
        assert_eq!(row.honored, Honored::OnRestart);
    }

    /// The Interface tab is Obsidian 1.15.1's, row for row
    /// (`2026-12-12-interface-tab.json`, `s01`), the same eight 1.14.4 had.
    #[test]
    fn the_interface_tab_has_the_probes_rows_in_order() {
        let (_dir, state) = vault();
        let rows = SettingsView::interface_items(&state);
        let names: Vec<&str> = rows.iter().map(|i| i.name.as_ref()).collect();
        assert_eq!(
            names,
            [
                "Show tab title bar",
                "Show ribbon",
                "Ribbon menu configuration",
                "Advanced",
                "Zoom level",
                "Native menus",
                "Window frame style",
                "Open settings in new window",
            ]
        );
        let row = |name: &str| rows.iter().find(|i| i.name.as_ref() == name).unwrap();
        assert!(row("Advanced").heading);
        // The ribbon's row opens its page, and the ribbon reads what the
        // page writes.
        let ribbon = row("Ribbon menu configuration");
        assert_eq!(ribbon.control, Control::Navigable("".into()));
        assert_eq!(ribbon.page, Some(Page::RibbonMenu));
        assert_eq!(ribbon.honored, Honored::Live);
        assert_eq!(
            Page::RibbonMenu.title(),
            "Ribbon menu configuration",
            "the page's `setting-page-title`"
        );
        assert_eq!(row("Zoom level").number.map(|n| n.key), Some("zoom"));
        assert_eq!(row("Zoom level").honored, Honored::Live);
        // Restore default puts the level back to 0, 100%; the other ranges
        // draw no such button.
        assert_eq!(row("Zoom level").number.and_then(|n| n.restore), Some(0));
        assert_eq!(FONT_SIZE.restore, None);
        assert_eq!(TAB_SIZE.restore, None);
        assert_eq!(CANVAS_ZOOM_BREAKPOINT.restore, None);
    }

    /// The Ribbon menu configuration page lists the buttons whose plugins
    /// are on, in ribbon order, and a deleted one under Other ribbon items:
    /// on a fresh vault with Obsidian's default core plugins, the seven the
    /// probe listed (`s04.page`), then after Delete on the switcher, six and
    /// one (`s04.afterDelete.page`).
    #[test]
    fn the_ribbon_page_lists_the_ribbon_and_the_other_items() {
        let (_dir, state) = vault();
        let enabled = |p: &str| plugin_enabled(&state, p);
        let names = |v: &[crate::ribbon::Item]| v.iter().map(|i| i.label).collect::<Vec<_>>();
        let (on, other) = crate::ribbon::page(None, enabled);
        assert_eq!(
            names(&on),
            [
                "Open quick switcher",
                "Open graph view",
                "Create new canvas",
                "Open today's daily note",
                "Insert template",
                "Open command palette",
                "Create new base",
            ]
        );
        assert!(other.is_empty());
        let hidden: serde_json::Map<String, Value> =
            serde_json::from_value(json!({ "switcher:Open quick switcher": true })).unwrap();
        let (on, other) = crate::ribbon::page(Some(&hidden), enabled);
        assert_eq!(on.len(), 6);
        assert_eq!(names(&other), ["Open quick switcher"]);
    }

    /// Zoom level: -2.5 to 3 in halves, the commands' range, a pick handed
    /// to the zoom setter rather than to a file of the vault, and the
    /// percentage 1.15.1 shows beside the range at each level.
    #[test]
    fn the_zoom_level_range_is_the_zoom_commands_level() {
        let (_dir, state) = vault();
        assert_eq!(
            ZOOM_LEVEL.min as f32 / ZOOM_LEVEL.divisor as f32,
            crate::zoom::MIN_LEVEL
        );
        assert_eq!(
            ZOOM_LEVEL.max as f32 / ZOOM_LEVEL.divisor as f32,
            crate::zoom::MAX_LEVEL
        );
        assert_eq!(
            ZOOM_LEVEL.step as f32 / ZOOM_LEVEL.divisor as f32,
            crate::zoom::STEP
        );
        assert_eq!(ZOOM_LEVEL.cells().len(), 12);
        for (value, level) in [(-25, -2.5), (0, 0.), (5, 0.5), (30, 3.)] {
            assert_eq!(
                (ZOOM_LEVEL.write)(&state, value),
                SettingChange::Zoom(level)
            );
        }
        assert_eq!(
            SettingChange::Zoom(1.).file(),
            SettingChange::FontSize(16).file()
        );
        let shown: Vec<String> = [-2.5, -2., -1.5, -1., -0.5, 0., 0.5, 1., 1.5, 2., 2.5, 3.]
            .into_iter()
            .map(zoom_percent)
            .collect();
        assert_eq!(
            shown,
            [
                "63%", "69%", "76%", "83%", "91%", "100%", "110%", "120%", "131%", "144%", "158%",
                "173%"
            ]
        );
    }

    /// "Open settings in new window" is `settingsPopoutWindow` in
    /// `app.json`: on with no key, and turning it off and on writes `false`
    /// and then `true`, never dropping the key (2026-12-12, `s03`).
    #[test]
    fn open_settings_in_new_window_writes_settings_popout_window() {
        let (dir, state) = vault();
        let row = SettingsView::interface_items(&state)
            .into_iter()
            .find(|i| i.name.as_ref() == "Open settings in new window")
            .unwrap();
        assert_eq!(row.control, Control::Toggle(true));
        // Read by `Workspace::open_settings`: off, Settings is the modal.
        assert_eq!(row.honored, Honored::Live);
        assert!(settings_in_own_window(&state));
        let flag = row.flag.expect("the row writes");
        let app = dir.path().join(".obsidian/app.json");
        std::fs::write(&app, "{\n  \"tabSize\": 2\n}").unwrap();
        let state = VaultState::load(&state.root).unwrap();
        state.apply_setting(&flag.toggled(&state)).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&app).unwrap()).unwrap();
        assert_eq!(json["settingsPopoutWindow"], serde_json::json!(false));
        assert_eq!(json["tabSize"], serde_json::json!(2));
        let state = VaultState::load(&state.root).unwrap();
        assert!(!settings_in_own_window(&state), "off: the modal");
        state.apply_setting(&flag.toggled(&state)).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&app).unwrap()).unwrap();
        assert_eq!(json["settingsPopoutWindow"], serde_json::json!(true));
        let state = VaultState::load(&state.root).unwrap();
        assert!(settings_in_own_window(&state), "on again: the window");
    }

    /// Every toggle in the modal, with how far Scoria gets with it.
    fn toggles(state: &VaultState) -> Vec<(String, Honored)> {
        let tabs = [
            SettingsView::general_items(state),
            SettingsView::appearance_items(state, &CssFolders::read(state), None),
            SettingsView::interface_items(state),
            SettingsView::editor_items(state),
            SettingsView::files_items(state),
            SettingsView::core_plugin_items(state),
            SettingsView::community_plugin_items(state),
            SettingsView::plugin_items(state, &[], "switcher", None),
            SettingsView::plugin_items(state, &[], "backlink", None),
            SettingsView::plugin_items(state, &[], "canvas", None),
            SettingsView::plugin_items(state, &[], "page-preview", None),
            SettingsView::plugin_items(state, &[], "note-composer", None),
            SettingsView::plugin_items(state, &[], "webviewer", None),
        ];
        tabs.into_iter()
            .flatten()
            .filter(|i| i.flag.is_some())
            .map(|i| (i.name.to_string(), i.honored))
            .collect()
    }

    /// The honesty ratchet: a toggle goes untagged only when Scoria really
    /// reads the key. Implementing one of the tagged settings means
    /// dropping its `not_yet()` here as well, which is the point.
    #[test]
    fn only_the_toggles_scoria_reads_are_untagged() {
        let (_dir, state) = vault();
        let live: Vec<String> = toggles(&state)
            .into_iter()
            .filter(|(_, honored)| *honored == Honored::Live)
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            live,
            [
                "Quick font size adjustment",
                // Read by `Workspace::show_view_header` as each group draws.
                "Show tab title bar",
                "Show ribbon",
                // Read by `Workspace::open_settings` each time it opens.
                "Open settings in new window",
                "Inline title",
                "Readable line length",
                "Strict line breaks",
                "Fold heading",
                "Fold indent",
                "Line numbers",
                "Indentation guides",
                "Right-to-left (RTL)",
                // Read by `spellcheck::set_enabled` from `apply_app_config`.
                "Spellcheck",
                "Auto-pair brackets",
                "Auto-pair Markdown syntax",
                "Smart lists",
                "Indent using tabs",
                // Read by `Editor::paste_clipboard`, through
                // `Editor::set_convert_html`.
                "Convert pasted HTML to Markdown",
                "Vim key bindings",
                // Read by `Workspace::open_link_in_new_tab`.
                "Always focus new tabs",
                "Automatically update internal links",
                "Use [[Wikilinks]]",
                "Show all file types",
                "Confirm before deleting files",
                // The one core plugin row Scoria follows: the editor's `/`
                // popup, read by `Workspace::apply_app_config`.
                "Slash commands",
                // The Quick switcher tab's, read by `QuickSwitcher::set_state`;
                // its third, "Show all file types", is listed only while
                // the one above is on.
                "Show existing only",
                "Show attachments",
                // The Backlinks tab's one, read by the backlinks block.
                "Show backlinks at the bottom of notes",
                // The Canvas tab's two, read by `CanvasView::options` on
                // every drag and resize.
                "Snap to grid",
                "Snap to objects",
                // Page preview's live sources, read on every hover by
                // `Workspace::arm_preview_show`.
                "Search, Backlinks, and Outgoing links",
                "Reading view",
                "Editing view",
                "Tab header",
                "Files",
                "Bookmarks",
                "Outline",
                "Bases",
                "Graph view",
                // The Note composer's, read by `note-composer:merge-file`.
                "Confirm file merge",
            ],
            "a toggle claims Scoria reads it"
        );
        // And the other way round: every toggle the new options tabs added
        // is tagged, because nothing in the app reads one of their keys.
        // `grep -rn openExternalURLs crates/` and its friends find the key in
        // `scoria-formats` and in this file and nowhere else.
        let tagged: Vec<String> = toggles(&state)
            .into_iter()
            .filter(|(_, honored)| *honored == Honored::No)
            .map(|(name, _)| name)
            .collect();
        for name in [
            "Properties view",
            "Open external links",
            "Enable ad blocker",
        ] {
            assert!(
                tagged.iter().any(|n| n == name),
                "{name} is untagged, so something must read its key"
            );
        }
    }

    /// Every tab builds, and the ones that write carry a flag.
    #[test]
    fn every_toggle_in_every_tab_writes_something() {
        let (_dir, state) = vault();
        let toggles = toggles(&state);
        assert!(
            toggles.len() > 40,
            "only {} toggles were built",
            toggles.len()
        );
        for (name, _) in &toggles {
            assert!(!name.is_empty(), "a toggle has no name");
        }
    }

    /// A vault laid out like the probe's (2026-11-15, s05): notes in
    /// folders, and a canvas, an image and a base among the templates.
    fn vault_with_templates() -> (tempfile::TempDir, VaultState) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".obsidian")).unwrap();
        for (path, text) in [
            ("Target.md", "t\n"),
            ("Other.md", "o\n"),
            ("Templates/Composer.md", "{{content}}\n"),
            ("Templates/Unique.md", "# {{title}}\n"),
            ("Templates/Deep/Nested.md", "nested\n"),
            ("Templates/Sheet.canvas", "{\"nodes\":[],\"edges\":[]}"),
            ("Templates/Pic.png", "png"),
            ("Templates/Data.base", "views: []\n"),
        ] {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        let state = VaultState::load(&root.to_path_buf()).unwrap();
        (dir, state)
    }

    /// The three "Template file location" rows are file suggesters: the
    /// Daily notes and Note composer ones over the notes, the Unique note
    /// creator's over every file, each with Obsidian's empty label.
    #[test]
    fn the_template_rows_are_file_suggesters() {
        let (_dir, state) = vault_with_templates();
        let row = |tab: &str| {
            SettingsView::plugin_items(&state, &[], tab, None)
                .into_iter()
                .find(|i| i.name.as_ref() == "Template file location")
                .expect("a template row")
        };
        for (tab, any, placeholder) in [
            ("daily-notes", false, "No file selected"),
            ("note-composer", false, "Example: folder/note"),
            ("zk-prefixer", true, "Example: folder1/note"),
        ] {
            let item = row(tab);
            assert_eq!(
                item.control,
                Control::File {
                    value: "".into(),
                    any,
                    missing: false
                },
                "{tab}"
            );
            assert_eq!(item.field.unwrap().placeholder, placeholder, "{tab}");
            assert_eq!(item.honored, Honored::Live, "{tab}");
        }
        // A stored path no file has is marked; one that exists is not.
        state
            .apply_setting(&(COMPOSER_TEMPLATE.write)(&state, "Nowhere/Gone.md"))
            .unwrap();
        assert!(matches!(
            row("note-composer").control,
            Control::File { missing: true, .. }
        ));
        state
            .apply_setting(&(COMPOSER_TEMPLATE.write)(&state, "Templates/Composer.md"))
            .unwrap();
        assert!(matches!(
            row("note-composer").control,
            Control::File { missing: false, .. }
        ));
    }

    /// What the list offers and what a pick writes (2026-11-15, s05 and
    /// s06): notes by path without `.md`, every file with its extension for
    /// the Unique note creator, in `vault.getFiles()` order (2026-11-16: a
    /// note made since the vault opened heads its folder); a query filters
    /// fuzzily, best first, and one matching nothing lists nothing; the
    /// pick is the path with its extension.
    #[test]
    fn the_file_suggester_lists_filters_and_writes_the_path() {
        let (dir, state) = vault_with_templates();
        let labels = |any: bool| -> Vec<String> {
            file_choices(&state, any)
                .into_iter()
                .map(|(label, _)| label)
                .collect()
        };
        assert_eq!(
            labels(false),
            [
                "Templates/Unique",
                "Templates/Deep/Nested",
                "Templates/Composer",
                "Target",
                "Other",
            ]
        );
        assert_eq!(
            labels(true),
            [
                "Templates/Unique",
                "Templates/Sheet.canvas",
                "Templates/Pic.png",
                "Templates/Deep/Nested",
                "Templates/Data.base",
                "Templates/Composer",
                "Target",
                "Other",
            ]
        );
        state.create_note("Other new.md", "n\n").unwrap();
        state.create_note("Templates/Aaa.md", "a\n").unwrap();
        assert_eq!(
            labels(false),
            [
                "Other new",
                "Templates/Aaa",
                "Templates/Unique",
                "Templates/Deep/Nested",
                "Templates/Composer",
                "Target",
                "Other",
            ]
        );
        let notes = file_choices(&state, false);
        let shown = |q: &str| -> Vec<String> {
            filter_choices(&notes, q)
                .into_iter()
                .map(|(ix, _)| notes[ix].0.clone())
                .collect()
        };
        assert_eq!(shown("nested"), ["Templates/Deep/Nested"]);
        assert_eq!(shown("zzqqxx"), Vec::<String>::new());
        assert_eq!(shown("").len(), 7);
        assert_eq!(shown("Templates/Composer")[0], "Templates/Composer");
        // A full path with its `.md`, any case, puts that note first and
        // lights the label alone (2026-11-22, composer-picker-path.mjs).
        assert_eq!(shown("Templates/Composer.md")[0], "Templates/Composer");
        assert_eq!(
            shown("templates/deep/nested.md")[0],
            "Templates/Deep/Nested"
        );
        let (ix, ranges) = filter_choices(&notes, "templates/composer.md").remove(0);
        let lit: Vec<&str> = ranges.iter().map(|r| &notes[ix].0[r.clone()]).collect();
        assert_eq!(lit, ["Templates/Composer"]);
        let files = file_choices(&state, true);
        let (ix, _) = filter_choices(&files, "Templates/Pic.png").remove(0);
        assert_eq!(files[ix].1, "Templates/Pic.png");
        assert!(filter_choices(&notes, "Templates/Pic.png").is_empty());
        let (ix, ranges) = filter_choices(&notes, "nested").remove(0);
        assert_eq!(notes[ix].1, "Templates/Deep/Nested.md");
        assert_eq!(&notes[ix].0[ranges[0].clone()], "Nested");
        // The pick goes through the row's own field: the path with `.md`.
        state
            .apply_setting(&(COMPOSER_TEMPLATE.write)(&state, &notes[ix].1))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".obsidian/note-composer.json")).unwrap(),
            "{\n  \"askBeforeMerging\": true,\n  \"template\": \"Templates/Deep/Nested.md\"\n}"
        );
        state
            .apply_setting(&(DAILY_TEMPLATE.write)(&state, &notes[ix].1))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".obsidian/daily-notes.json")).unwrap(),
            "{\n  \"template\": \"Templates/Deep/Nested.md\"\n}"
        );
    }

    /// File recovery's two buttons do something now: View and Clear, no
    /// longer tagged, and Clear asks Obsidian's question first (2026-11-09,
    /// 2026-11-15 s04).
    #[test]
    fn file_recovery_view_and_clear_are_live_buttons() {
        let (_dir, state) = vault();
        let items = SettingsView::plugin_items(&state, &[], "file-recovery", None);
        let buttons: Vec<_> = items
            .iter()
            .filter(|i| matches!(i.control, Control::Button(_)))
            .map(|i| (i.name.to_string(), i.button, i.honored))
            .collect();
        assert_eq!(
            buttons,
            [
                (
                    "Snapshots".to_string(),
                    Some(ButtonAction::ViewSnapshots),
                    Honored::Live
                ),
                (
                    "Clear history".to_string(),
                    Some(ButtonAction::ClearSnapshots),
                    Honored::Live
                ),
            ]
        );
        let q = clear_history_question();
        assert_eq!(q.title.as_ref(), "Clear history");
        assert_eq!(
            q.detail[0].as_ref(),
            "Are you sure you want to delete all snapshots? Files inside your vault will not be affected."
        );
        let row: Vec<_> = q
            .buttons
            .iter()
            .map(|b| (b.label.to_string(), b.action, b.cta, b.destructive))
            .collect();
        assert_eq!(
            row,
            [
                ("Clear".to_string(), PromptAction::Submit, true, true),
                ("Cancel".to_string(), PromptAction::Cancel, false, false),
            ]
        );
        // Enter did not answer it in Obsidian.
        assert!(q.no_enter);
        assert!(q.input.is_none());
    }

    #[test]
    fn toggling_a_core_plugin_keeps_the_file_as_it_was() {
        let existing = CorePlugins::Map(
            [("graph".to_string(), true), ("canvas".to_string(), false)]
                .into_iter()
                .collect(),
        );
        let next = toggled_core_plugin(Some(&existing), "graph", true);
        let CorePlugins::Map(map) = &next else {
            panic!("expected a map");
        };
        assert_eq!(map.len(), 2, "no plugin was added");
        assert_eq!(map.keys().next().map(String::as_str), Some("graph"));
        assert_eq!(map.get("graph"), Some(&false));
        // The legacy array shape keeps its shape.
        let list = CorePlugins::List(vec!["graph".into()]);
        let next = toggled_core_plugin(Some(&list), "graph", true);
        assert_eq!(next, CorePlugins::List(Vec::new()));
        let next = toggled_core_plugin(Some(&next), "graph", false);
        assert_eq!(next, CorePlugins::List(vec!["graph".into()]));
    }

    // ----- a community plugin's tab ---------------------------------------

    /// Two rows of one title (two installed plugins of one name and
    /// version, two headings a plugin calls the same) are still two
    /// elements: one id for both is one accessibility node, which gpui
    /// panics on in a debug build and drops in a release one.
    #[test]
    fn rows_of_one_title_have_ids_of_their_own() {
        let rows = vec![
            heading("Twin"),
            toggle("Twin", "", false, Flag::NativePlugin("a".into())),
            toggle("Twin", "", false, Flag::NativePlugin("b".into())),
            heading("Twin"),
            item("Other", "", Control::None),
            toggle("Twin", "", true, Flag::NativePlugin("c".into())),
        ];
        let nth = rows_called_the_same(&rows);
        assert_eq!(nth, [0, 0, 1, 1, 0, 2]);
        let ids: std::collections::HashSet<gpui::ElementId> = rows
            .iter()
            .zip(&nth)
            .map(|(row, nth)| {
                let prefix = if row.heading {
                    "settings-heading"
                } else {
                    "settings-row"
                };
                row_id(prefix, &row.name, *nth)
            })
            .collect();
        assert_eq!(ids.len(), rows.len());
        // A title that is no repeat keeps the id it always had.
        assert_eq!(
            row_id("settings-row", "Other", 0),
            gpui::ElementId::Name("settings-row-Other".into())
        );
    }

    fn plugin_row(id: &str, name: &str, control: PluginControl) -> PluginRow {
        PluginRow {
            id: id.into(),
            name: name.into(),
            desc: format!("About {name}."),
            heading: false,
            disabled: false,
            control,
        }
    }

    fn plugin_tab(rows: Vec<PluginRow>) -> PluginTab {
        PluginTab {
            plugin: interned("word-count").expect("an id"),
            name: "Word Count".into(),
            keeps_data: true,
            rows: Ok(rows),
        }
    }

    #[test]
    fn a_plugin_tab_draws_each_row_as_the_control_of_its_kind() {
        let tab = plugin_tab(vec![
            PluginRow {
                heading: true,
                ..plugin_row("", "Counting", PluginControl::None)
            },
            plugin_row("note", "A note", PluginControl::None),
            plugin_row("loud", "Loud", PluginControl::Toggle(true)),
            plugin_row(
                "label",
                "Label",
                PluginControl::Text {
                    value: "words".into(),
                    placeholder: "Label".into(),
                    area: false,
                },
            ),
            plugin_row(
                "unit",
                "Unit",
                PluginControl::Dropdown {
                    options: vec![
                        ("w".into(), "Words".into()),
                        ("c".into(), "Characters".into()),
                    ],
                    value: "c".into(),
                },
            ),
            plugin_row(
                "speed",
                "Speed",
                PluginControl::Slider {
                    min: 0.0,
                    max: 1.0,
                    step: 0.1,
                    value: 0.1 + 0.2,
                },
            ),
            PluginRow {
                disabled: true,
                ..plugin_row(
                    "reset",
                    "Reset",
                    PluginControl::Button {
                        text: "Reset".into(),
                        cta: false,
                        warning: true,
                    },
                )
            },
        ]);
        let items = SettingsView::plugin_tab_items(&tab);
        let drawn: Vec<(&str, bool, Control)> = items
            .iter()
            .map(|i| (i.name.as_ref(), i.heading, i.control.clone()))
            .collect();
        assert_eq!(
            drawn,
            [
                ("Counting", true, Control::None),
                ("A note", false, Control::None),
                ("Loud", false, Control::Toggle(true)),
                ("Label", false, Control::Text("words".into())),
                ("Unit", false, Control::Dropdown("Characters".into())),
                ("Speed", false, Control::Slider("0.3".into())),
                ("Reset", false, Control::Button("Reset".into())),
            ]
        );
        assert_eq!(items[2].desc.as_ref(), "About Loud.");
        // A row with a control names its plugin and its setting; a heading
        // and a row of text name nothing, and nothing writes a config file.
        let cells: Vec<Option<(&str, &str, bool)>> = items
            .iter()
            .map(|i| {
                i.plugin
                    .as_ref()
                    .map(|c| (c.plugin, c.id.as_str(), c.disabled))
            })
            .collect();
        assert_eq!(
            cells,
            [
                None,
                None,
                Some(("word-count", "loud", false)),
                Some(("word-count", "label", false)),
                Some(("word-count", "unit", false)),
                Some(("word-count", "speed", false)),
                Some(("word-count", "reset", true)),
            ]
        );
        assert!(items.iter().all(|i| {
            i.flag.is_none() && i.typed.is_none() && i.field.is_none() && i.number.is_none()
        }));
        assert!(items.iter().all(|i| i.honored == Honored::Live));
    }

    #[test]
    fn a_plugin_tab_says_when_nothing_is_kept_and_when_the_rows_could_not_be_had() {
        let unkept = PluginTab {
            keeps_data: false,
            ..plugin_tab(vec![plugin_row(
                "loud",
                "Loud",
                PluginControl::Toggle(false),
            )])
        };
        let items = SettingsView::plugin_tab_items(&unkept);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name.as_ref(), "Settings are not kept");
        assert!(items[0].desc.contains("pluginData"));
        assert!(items[0].plugin.is_none());
        let failed = PluginTab {
            rows: Err("the settings tab ran past its time limit".into()),
            ..plugin_tab(Vec::new())
        };
        let items = SettingsView::plugin_tab_items(&failed);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].desc.as_ref(),
            "Word Count: the settings tab ran past its time limit."
        );
        // A tab is the component's `settings` export, whatever it lists.
        let items = SettingsView::plugin_tab_items(&plugin_tab(Vec::new()));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name.as_ref(), "No settings");
        assert_eq!(items[0].desc.as_ref(), "Word Count lists no settings here.");
    }

    #[test]
    fn a_text_area_holding_line_breaks_is_shown_and_tagged() {
        let area = |value: &str| {
            let control = PluginControl::Text {
                value: value.into(),
                placeholder: String::new(),
                area: true,
            };
            SettingsView::plugin_tab_items(&plugin_tab(vec![plugin_row("notes", "Notes", control)]))
                .remove(0)
        };
        assert_eq!(area("one line").honored, Honored::Live);
        assert_eq!(area("one\ntwo").honored, Honored::No);
    }

    #[test]
    fn a_plugin_id_names_its_tab() {
        let tab = Tab::parse("word-count").expect("a plugin's tab");
        assert_eq!(tab, Tab::Community("word-count"));
        assert_eq!(Tab::parse(tab.id()), Some(tab));
        // A plugin's id keeps its case; a core plugin's tab comes first.
        assert_eq!(
            Tab::parse(" Word-Count "),
            Some(Tab::Community("Word-Count"))
        );
        assert_eq!(Tab::parse("daily-notes"), Some(Tab::Plugin("daily-notes")));
        assert_eq!(Tab::parse("Daily notes"), Some(Tab::Plugin("daily-notes")));
        assert_eq!(Tab::parse("no such tab!"), None);
    }

    /// Obsidian's Uninstall deletes a plugin's folder and leaves Scoria's
    /// list naming it: the id has a row of its own, and its toggle writes
    /// the list without it, as turning any plugin off does.
    #[cfg(feature = "plugins")]
    #[test]
    fn an_enabled_plugin_that_is_gone_has_a_row_that_drops_it() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".obsidian");
        let folder = config.join("plugins/here");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("manifest.json"),
            r#"{"id":"here","name":"Here","version":"1.0.0","scoria":{"apiVersion":1}}"#,
        )
        .unwrap();
        // A folder with no manifest is no plugin; an id that is a path is
        // not looked for, and is the load's error to report.
        std::fs::create_dir_all(config.join("plugins/emptied")).unwrap();
        let list = config.join("scoria-community-plugins.json");
        std::fs::write(&list, r#"["ghost","here","emptied","../x","ghost"]"#).unwrap();
        let theirs = config.join("community-plugins.json");
        std::fs::write(&theirs, r#"["ghost"]"#).unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let rows = |state: &VaultState| -> Vec<(String, bool, Option<Flag>)> {
            SettingsView::listed_plugin_items(state)
                .into_iter()
                .filter(|i| i.flag.is_some())
                .map(|i| {
                    let on = i.flag.as_ref().is_some_and(|f| f.is_on(state));
                    (i.name.to_string(), on, i.flag)
                })
                .collect()
        };
        let flag = |id: &str| Some(Flag::NativePlugin(id.into()));
        assert_eq!(
            rows(&state),
            [
                ("Here v1.0.0".to_string(), true, flag("here")),
                ("ghost".to_string(), true, flag("ghost")),
                ("emptied".to_string(), true, flag("emptied")),
            ]
        );
        let items = SettingsView::listed_plugin_items(&state);
        let at = items.iter().position(|i| i.name == "Missing plugins");
        assert_eq!(at, Some(items.len() - 3), "a heading over the missing rows");
        assert!(items.iter().any(|i| i.desc == MISSING_PLUGIN));
        // Opening Settings wrote nothing.
        assert_eq!(
            std::fs::read_to_string(&list).unwrap(),
            r#"["ghost","here","emptied","../x","ghost"]"#
        );
        // The toggle drops the id, every copy of it, and nothing else; the
        // file is the one a toggle writes, in its bytes, and Obsidian's
        // list is not touched.
        let change = Flag::NativePlugin("ghost".into()).toggled(&state);
        assert_eq!(change.file(), "scoria-community-plugins.json");
        let SettingChange::NativePlugins(ids) = &change else {
            panic!("the enabled list");
        };
        assert_eq!(ids, &["here", "emptied", "../x"]);
        state.apply_setting(&change).unwrap();
        assert_eq!(
            rows(&state).into_iter().map(|r| r.0).collect::<Vec<_>>(),
            ["Here v1.0.0", "emptied"]
        );
        assert_eq!(
            std::fs::read_to_string(&list).unwrap(),
            "[\n  \"here\",\n  \"emptied\",\n  \"../x\"\n]"
        );
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), r#"["ghost"]"#);
        // No missing plugin, no heading.
        std::fs::write(&list, r#"["here"]"#).unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let items = SettingsView::listed_plugin_items(&state);
        assert!(items.iter().all(|i| i.name != "Missing plugins"));
        assert_eq!(rows(&state).len(), 1);
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn the_options_gear_is_on_the_row_of_a_plugin_with_a_tab() {
        let dir = tempfile::tempdir().unwrap();
        for id in ["word-count", "other"] {
            let folder = dir.path().join(".obsidian/plugins").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            let manifest = format!(
                r#"{{"id":"{id}","name":"{id}","version":"1.0.0","scoria":{{"apiVersion":1}}}}"#
            );
            std::fs::write(folder.join("manifest.json"), manifest).unwrap();
        }
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let items = SettingsView::with_gears(
            SettingsView::listed_plugin_items(&state),
            &[plugin_tab(Vec::new())],
        );
        let gears: Vec<(Option<Flag>, Option<Tab>)> = items
            .into_iter()
            .filter(|i| i.flag.is_some())
            .map(|i| (i.flag, i.gear))
            .collect();
        assert_eq!(
            gears,
            [
                (Some(Flag::NativePlugin("other".into())), None),
                (
                    Some(Flag::NativePlugin("word-count".into())),
                    Some(Tab::Community("word-count"))
                ),
            ]
        );
    }

    /// In Restricted mode the page is Obsidian's one row and its button,
    /// with nothing of the plugins to switch; off, the row that turns it
    /// on again comes first.
    #[cfg(feature = "plugins")]
    #[test]
    fn the_community_plugins_page_in_restricted_mode_and_out_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".obsidian/plugins/here");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("manifest.json"),
            r#"{"id":"here","name":"Here","version":"1.0.0","scoria":{"apiVersion":1,"readVault":true,"writeVault":true}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/scoria-community-plugins.json"),
            r#"["here","gh\u202eost"]"#,
        )
        .unwrap();
        // Another folder that says it is `here`, and wants nothing.
        let decoy = dir.path().join(".obsidian/plugins/aaa");
        std::fs::create_dir_all(&decoy).unwrap();
        std::fs::write(
            decoy.join("manifest.json"),
            r#"{"id":"here","name":"Here","version":"1.0.0","scoria":{"apiVersion":1}}"#,
        )
        .unwrap();
        std::fs::write(folder.join("scoria.wasm"), b"a component").unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        // Nobody has answered for a folder made just now.
        assert_eq!(state.restricted_mode(), Switch::Unset);
        let items = SettingsView::community_plugin_items(&state);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Allow community plugins");
        assert_eq!(
            items[0].control,
            Control::Button("Exit Restricted mode".into())
        );
        assert_eq!(items[0].button, Some(ButtonAction::ExitRestrictedMode));
        assert_eq!(row_parts(&items[0], false), [Part::Main]);
        assert!(items[0]
            .desc
            .contains("1 plugin is enabled in this vault and is not running"));
        let unknown = SettingsView::restricted_items(&state, Some("no folder"));
        assert!(unknown[0].desc.ends_with("turned off yet: no folder."));

        let listed = SettingsView::listed_plugin_items(&state);
        assert_eq!(listed[0].name, "Restricted mode");
        assert_eq!(listed[0].button, Some(ButtonAction::RestrictedMode));
        assert_eq!(row_parts(&listed[0], false), [Part::Main]);

        assert!(listed.iter().any(|i| i.name.starts_with("Here v1.0.0")
            && i.desc.ends_with("May: read the vault, edit the vault")));
        assert!(listed
            .iter()
            .any(|i| i.name == "aaa" && i.desc.contains("it will not start")));

        // The question says what starts and what it may do, by the manifest
        // it loads by, and Cancel has the keyboard.
        let q = exit_restricted_question(&Asked::now(&state), false);
        let lines: Vec<&str> = q.detail.iter().map(|l| l.as_ref()).collect();
        assert_eq!(
            lines[1..5],
            [
                "1 plugin is enabled in this vault and starts now:",
                "Plugin id: here",
                "• may read the vault; edit the vault",
                "1 other entry of the list of enabled plugins is no plugin in this vault and starts nothing.",
            ]
        );
        assert!(lines[5].contains("on this machine"));
        assert!(q.builtin_theme);
        assert_eq!(q.buttons[0].action, PromptAction::Submit);
        assert_eq!(q.buttons[1].action, PromptAction::Cancel);
        assert_eq!(q.keyboard, Some(1));
    }

    #[cfg(feature = "plugins")]
    fn vault_with_guest(list: &[&str], manifest: &str) -> (tempfile::TempDir, VaultState) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".obsidian/plugins/test-guest");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), manifest).unwrap();
        std::fs::write(
            folder.join("scoria.wasm"),
            include_bytes!("../../scoria-plugin/tests/guest.wasm"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".obsidian/scoria-community-plugins.json"),
            serde_json::to_string(list).unwrap(),
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        (dir, state)
    }

    #[cfg(feature = "plugins")]
    const GUEST_MAY: &str =
        r#""scoria":{"apiVersion":1,"readVault":true,"writeVault":true,"pluginData":true}"#;

    /// The enabled list is the vault's to write: entries made to read as
    /// plugins that may do little are not in the question, and the one
    /// plugin there is, after them, is, with what it may do.
    #[cfg(feature = "plugins")]
    #[test]
    fn no_entry_of_the_list_can_write_the_question() {
        let list = [
            "word-count, which may post notices only",
            "calendar\n• may post notices only",
            "outline, which may read the active note",
            "tables, which may post notices only",
            "kanban, which may post notices only",
            "emoji, which may post notices only",
            "test-guest",
        ];
        let manifest = format!(r#"{{"id":"test-guest","name":"T","version":"1",{GUEST_MAY}}}"#);
        let (_dir, state) = vault_with_guest(&list, &manifest);
        let q = exit_restricted_question(&Asked::now(&state), false);
        let said = q.detail.join("\n");
        assert!(
            !said.contains("calendar") && !said.contains("post notices"),
            "{said}"
        );
        assert!(
            said.contains(
                "Plugin id: test-guest\n• may read the vault; edit the vault; keep its settings\n6 other entries"
            ),
            "{said}"
        );
        assert_eq!(state.enabled_here(), 1);
        // Many plugins are all there, and the question says to scroll.
        let ids: Vec<String> = (0..20).map(|n| format!("p{n}")).collect();
        let list: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (dir, _) = vault_with_guest(&list, &manifest);
        for id in &ids {
            let folder = dir.path().join(".obsidian/plugins").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(
                folder.join("manifest.json"),
                manifest.replace("test-guest", id),
            )
            .unwrap();
            std::fs::write(folder.join("scoria.wasm"), b"x").unwrap();
        }
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        let said = exit_restricted_question(&Asked::now(&state), false)
            .detail
            .join("\n");
        assert_eq!(said.matches("• may read the vault").count(), 20);
    }

    /// A manifest the host takes is told of as the host reads it, however
    /// its other keys are written, in the question and in the list.
    #[cfg(feature = "plugins")]
    #[test]
    fn a_manifest_cannot_hide_what_its_plugin_may_do() {
        for rest in [
            r#""version":1,"#,
            r#""author":{"name":"x"},"#,
            r#""version":"1","version":"2","#,
            r#""version":"1","#,
        ] {
            let manifest = format!(r#"{{"id":"test-guest","name":"T",{rest}{GUEST_MAY}}}"#);
            let (_dir, state) = vault_with_guest(&["test-guest"], &manifest);
            let said = exit_restricted_question(&Asked::now(&state), false)
                .detail
                .join("\n");
            let may = "may read the vault; edit the vault; keep its settings";
            assert!(said.contains(may), "{manifest}: {said}");
            let rows = SettingsView::listed_plugin_items(&state);
            let of_it: Vec<&Item> = (rows.iter())
                .filter(|row| row.flag == Some(Flag::NativePlugin("test-guest".into())))
                .collect();
            assert_eq!(of_it.len(), 1, "{manifest}");
            assert!(of_it[0]
                .desc
                .ends_with("May: read the vault, edit the vault, keep its settings"));
        }
        // One the host does not take says that it does not start.
        let bad = r#"{"id":"test-guest","name":"T","scoria":{"apiVersion":1,"network":true}}"#;
        let (_dir, state) = vault_with_guest(&["test-guest"], bad);
        let said = exit_restricted_question(&Asked::now(&state), false)
            .detail
            .join("\n");
        assert!(said.contains("No plugin starts now."), "{said}");
        assert!(said.contains("• cannot be read and will not start"));
    }

    /// Whatever keeps an enabled plugin from starting, it has a row that
    /// says so and turns it off, and it is counted.
    #[cfg(feature = "plugins")]
    #[test]
    fn an_enabled_plugin_that_does_not_start_has_a_row() {
        let good = format!(r#"{{"id":"test-guest","name":"T",{GUEST_MAY}}}"#);
        for manifest in [
            format!("\u{feff}{good}"),
            format!("{good}{}", " ".repeat(70_000)),
            r#"{"id":"test-guest","name":"T","version":"1"}"#.to_string(),
            "no json".to_string(),
        ] {
            let (_dir, state) = vault_with_guest(&["test-guest"], &manifest);
            let said = exit_restricted_question(&Asked::now(&state), false)
                .detail
                .join("\n");
            assert!(
                said.contains("• cannot be read and will not start"),
                "{said}"
            );
            assert_eq!(state.enabled_here(), 1);
            let rows = SettingsView::listed_plugin_items(&state);
            let row = (rows.iter())
                .find(|row| row.flag == Some(Flag::NativePlugin("test-guest".into())))
                .unwrap();
            assert!(row.desc.contains("it will not start"));
        }
        // On a disk that ignores capitals a folder answers to both names;
        // to the host only its own is one. `SCORIA_CASEFOLD_DIR` is an empty
        // folder on such a disk.
        let Some(dir) = std::env::var_os("SCORIA_CASEFOLD_DIR") else {
            return;
        };
        let dir = tempfile::tempdir_in(dir).unwrap();
        let folder = dir.path().join(".obsidian/plugins/TEST-guest");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), &good).unwrap();
        std::fs::write(folder.join("scoria.wasm"), b"x").unwrap();
        std::fs::write(
            dir.path().join(".obsidian/scoria-community-plugins.json"),
            r#"["test-guest"]"#,
        )
        .unwrap();
        let state = VaultState::load(&dir.path().to_path_buf()).unwrap();
        assert!(folder.with_file_name("test-guest").exists());
        assert!(state
            .read_enabled()
            .plugins()
            .all(|(_, read)| read.is_err()));
        assert_eq!(state.enabled_here(), 1);
        assert!(SettingsView::listed_plugin_items(&state)
            .iter()
            .any(
                |row| row.flag == Some(Flag::NativePlugin("test-guest".into()))
                    && row.desc.contains("TEST-guest")
            ));
    }

    /// An answer is to what was asked about: a manifest, a component or the
    /// list written since is another question.
    #[cfg(feature = "plugins")]
    #[test]
    fn what_changed_while_the_question_was_up_is_asked_about_again() {
        let mild = r#"{"id":"test-guest","name":"T","scoria":{"apiVersion":1}}"#;
        let (dir, state) = vault_with_guest(&["test-guest"], mild);
        let config = dir.path().join(".obsidian");
        let asked = Asked::now(&state);
        assert!(asked.same(&Asked::now(&state)));
        let files = [
            (
                "plugins/test-guest/manifest.json",
                format!(r#"{{"id":"test-guest","name":"T",{GUEST_MAY}}}"#),
            ),
            ("plugins/test-guest/scoria.wasm", "other".to_string()),
            ("scoria-community-plugins.json", "[]".to_string()),
        ];
        for (file, text) in files {
            let was = std::fs::read(config.join(file)).unwrap();
            std::fs::write(config.join(file), text).unwrap();
            assert!(!asked.same(&Asked::now(&state)), "{file}");
            std::fs::write(config.join(file), was).unwrap();
            assert!(asked.same(&Asked::now(&state)), "{file}");
        }
        let again = exit_restricted_question(&asked, true);
        assert!(again.detail[0].contains("changed while this question was open"));
    }
}
