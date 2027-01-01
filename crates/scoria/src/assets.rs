//! What the binary carries with it: the icons the shell draws, the logo it
//! signs the window with, and the interface font it falls back to.
//!
//! The icons are Lucide's (ISC, `assets/icons/LICENSE`), fetched from the
//! Lucide repository rather than from any Obsidian bundle; Obsidian names
//! the Lucide icon each control uses in its DOM (`svg.lucide-search`), and
//! that name is what [`icon`] takes. Two of the names Obsidian uses are its
//! own drawings rather than Lucide's — `links-coming-in` and
//! `links-going-out` on the right dock's Backlinks and Outgoing links tabs —
//! so Scoria draws its own under the same names: Lucide's chain at the top
//! left with a horizontal arrow beneath it, pointing in or out. The ribbon's
//! Random note and Unique note buttons are two more (2026-11-09): `dice` is
//! Lucide's `dice-3` under Obsidian's name, and `sheets-in-box` is Scoria's
//! own, two sheets over a tray with Lucide's plus at its corner.
//! `bookmark-filled` is Lucide's `bookmark` with `fill="currentColor"`: the
//! view header's "Bookmarked" action is that icon filled and stroked in the
//! accent (2026-11-07), and gpui paints an SVG's fill only where it has one.
//! `wand-2` and `x-square` are Lucide's `wand-sparkles` and `square-x` under the
//! older names Obsidian's DOM gives them (the graph's timelapse button, the
//! presentation's close button, 2026-11-11). The Lucide files were fetched
//! at different times and no one Lucide tag holds them all; the ones added
//! on 2026-12-25 for the commands' rows are from tag 1.96.0, two from
//! 0.577.0 (the note in the list below). `rectangle-vertical-double` is
//! another of Obsidian's own names (the PDF view's two-page spreads,
//! 2026-11-15), drawn here as two of Lucide's narrow rectangles side by side. The font is Inter (SIL OFL,
//! `assets/fonts/LICENSE-Inter.txt`), the family at the head of Obsidian's
//! own interface and text font stacks, in the static faces the pinned gpui
//! can pick weights from (a variable font renders every weight as regular).
//! Beside it rides one face of Rubik (SIL OFL, `assets/fonts/LICENSE-Rubik.txt`),
//! the Black weight as a static instance of the variable file, chosen for the
//! product name under the mark: as heavy as the Gibson Anya set the wordmark
//! in, with rounder corners and a blockier set. It signs that name and nothing else.
//! The logo is Anya's; see `docs/img/marks/` for the master.

use anyhow::Result;
use gpui::{img, px, svg, AssetSource, Hsla, Img, SharedString, Styled, Svg};
use std::borrow::Cow;

/// The asset source handed to gpui: every path `svg().path(..)` and
/// `img(..)` can name.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*
        ];
    };
}

icons!(
    "align-left",
    "align-start-vertical",
    "archive",
    "arrow-down",
    "arrow-down-left",
    "arrow-left",
    "arrow-left-right",
    "arrow-right",
    "arrow-up",
    "arrow-up-narrow-wide",
    "arrow-up-right",
    "book-open",
    "bug",
    "binary",
    "bookmark",
    "calendar",
    "case-sensitive",
    "circle-check",
    "circle-help",
    "circle-plus",
    "clipboard",
    "clipboard-check",
    "clipboard-list",
    "clipboard-type",
    "clock",
    "check",
    "chevron-down",
    "chevron-right",
    "chevron-up",
    "chevrons-down-up",
    "chevrons-up-down",
    "code",
    "code-xml",
    "copy",
    "dice",
    "mic",
    "ellipsis",
    "ellipsis-vertical",
    "external-link",
    "file-pen-line",
    "file-plus",
    "file-question",
    "file-search",
    "file",
    "file-text",
    "file-audio",
    "film",
    "files",
    "flame",
    "flask-conical",
    "folder-closed",
    "folder-open",
    "folder-search",
    "folder-tree",
    "folder-plus",
    "forward",
    "gallery-vertical",
    "git-branch-plus",
    "git-fork",
    "git-merge",
    "heading",
    "image",
    "info",
    "layers",
    "kanban-square",
    "layout-dashboard",
    "layout-grid",
    "layout-list",
    "layout-template",
    "link",
    "links-coming-in",
    "links-going-out",
    "list",
    "list-start",
    "lock",
    "maximize",
    "maximize-2",
    "menu",
    "minus",
    "move-horizontal",
    "move-vertical",
    "palette",
    "panel-left",
    "panel-right",
    "panels-top-left",
    "pen-line",
    "pencil",
    "picture-in-picture",
    "picture-in-picture-2",
    "pin",
    "play",
    "circle-play",
    "pause",
    "plus",
    "quote",
    "rectangle-vertical",
    "rectangle-vertical-double",
    "redo-2",
    "refresh-cw",
    "repeat",
    "rotate-ccw",
    "scissors",
    "search",
    "separator-horizontal",
    "separator-vertical",
    "settings",
    "sheets-in-box",
    "sliders-horizontal",
    "sticky-note",
    "square",
    "square-check",
    "square-dashed",
    "square-pen",
    "table",
    "tags",
    "terminal",
    "text",
    "trash-2",
    "triangle-alert",
    "type",
    "undo-2",
    "unlink",
    "volume-2",
    "volume-x",
    "x",
    "zap",
    "zoom-in",
    "zoom-out",
    "text-align-start",
    "arrow-up-down",
    "stretch-horizontal",
    "list-filter",
    "grip-vertical",
    "eye-off",
    "square-function",
    "file-down",
    "chevron-left",
    "layers-2",
    "mouse-pointer-click",
    "calendar-range",
    "calculator",
    "group",
    "eraser",
    "arrow-down-wide-narrow",
    "circle-x",
    "circle-check-big",
    "bookmark-plus",
    "folder",
    "globe-2",
    "toy-brick",
    "wrench",
    "bookmark-filled",
    "grip-horizontal",
    "wand-2",
    // The property menu's "Automatic" row (2026-12-07).
    "loader",
    "x-square",
    // The editor menu's Format, Paragraph and Insert rows and their
    // submenus (2026-11-16). Obsidian's `code-2`, `check-square`,
    // `file-signature` and `sigma-square` are Lucide's older names of
    // `code-xml`, `square-check`, `file-pen-line` and `square-sigma`.
    "paintbrush",
    "pilcrow",
    "list-plus",
    "bold",
    "italic",
    "strikethrough",
    "highlighter",
    "code-xml",
    "sigma",
    "percent",
    "list-ordered",
    "heading-1",
    "heading-2",
    "heading-3",
    "heading-4",
    "heading-5",
    "heading-6",
    "file-pen-line",
    "square-sigma",
    // The Search result menu's Copy path submenu (2026-11-22): `link`,
    // Lucide's `hard-drive`, and `vault`, which Obsidian draws as its own
    // icon (`svg.vault`, no `lucide-` class) and Scoria as Lucide's `vault`.
    "hard-drive",
    "vault",
    // The editor menu's Edit link and Edit tag rows (2026-12-24).
    "text-cursor-input",
    // A table's menu (2026-12-25). Obsidian's `arrow-down-az` and
    // `arrow-up-za` are Lucide's `arrow-down-a-z` and `arrow-up-z-a`, and
    // its `align-center` and `align-right` Lucide's `text-align-center`
    // and `text-align-end`, as `align-left` is `text-align-start`.
    "panel-top-close",
    "panel-bottom-close",
    "panel-left-close",
    "panel-right-close",
    "align-center",
    "align-right",
    "arrow-down-az",
    "arrow-up-za",
    // The icons commands name that the bundle lacked (2026-12-25), from
    // Lucide's tag 1.96.0. Obsidian's `history`, `indent`, `outdent`,
    // `stop-circle` and `terminal-square` are Lucide's older names of
    // `rotate-ccw-clock`, `list-indent-increase`, `list-indent-decrease`,
    // `circle-stop` and `square-terminal` ([`command_icon`]).
    // `fold-vertical` and `unfold-vertical` are from tag 0.577.0: Lucide
    // has since redrawn them under other names, without the stems.
    "calendar-days",
    "calendar-minus",
    "calendar-plus",
    "circle-stop",
    "corner-right-down",
    "corner-right-up",
    "diff",
    "file-input",
    "fold-vertical",
    "glasses",
    "globe",
    "list-indent-decrease",
    "list-indent-increase",
    "minimize-2",
    "monitor",
    "move",
    "navigation",
    "package-x",
    "paperclip",
    "rotate-ccw-clock",
    "rotate-cw",
    "ruler",
    "save",
    "send",
    "shapes",
    "square-terminal",
    "tag",
    "unfold-vertical",
    "wand",
);

/// The logo, the one bundled asset that is not a monochrome icon. It is
/// loaded through [`img`] rather than [`svg`] because gpui draws an `svg()`
/// as a single-colour mask and rasterizes an `img()` through resvg, which is
/// what keeps the mark's five colours apart.
const LOGO: (&str, &[u8]) = ("logo.svg", include_bytes!("../assets/logo.svg"));

/// The mark's width over its height. Setting both axes from it keeps the
/// aspect ratio off the layout's hands. The `viewBox` it comes from is
/// 603.3067 x 430.8733, which is finer than an `f32` holds, so the ratio
/// is written out rather than divided here.
const LOGO_ASPECT: f32 = 1.400_195_2;

/// Every path [`Assets`] answers to.
fn bundled() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
    ICONS.iter().chain(std::iter::once(&LOGO))
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(bundled()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(bundled()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

/// Inter's static faces and Rubik's Black, registered with the text system
/// at startup so the families resolve on a machine that does not have them
/// installed.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(RUBIK_BLACK),
        Cow::Borrowed(INTER_REGULAR),
        Cow::Borrowed(INTER_ITALIC),
        Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Medium.ttf")),
        Cow::Borrowed(INTER_SEMIBOLD),
        Cow::Borrowed(INTER_BOLD),
        Cow::Borrowed(INTER_BOLD_ITALIC),
    ]
}

const RUBIK_BLACK: &[u8] = include_bytes!("../assets/fonts/Rubik-Black.ttf");
const INTER_ITALIC: &[u8] = include_bytes!("../assets/fonts/Inter-Italic.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");
const INTER_BOLD_ITALIC: &[u8] = include_bytes!("../assets/fonts/Inter-BoldItalic.ttf");

/// The faces the exports set their text in: the same files the text
/// system has, handed to `scoria-export` as bytes.
pub fn export_fonts() -> scoria_export::FontFiles {
    scoria_export::FontFiles {
        regular: INTER_REGULAR,
        italic: INTER_ITALIC,
        bold: INTER_BOLD,
        bold_italic: INTER_BOLD_ITALIC,
        semibold: INTER_SEMIBOLD,
        display: RUBIK_BLACK,
    }
}

/// The faces Mermaid diagrams are measured in (`scoria-mermaid`): Inter,
/// as Obsidian draws them, its bold at the `--bold-weight` of 600.
pub fn mermaid_fonts() -> scoria_mermaid::Fonts {
    scoria_mermaid::Fonts {
        regular: INTER_REGULAR,
        bold: Some(INTER_SEMIBOLD),
        italic: Some(INTER_ITALIC),
        bold_italic: Some(INTER_BOLD_ITALIC),
        mono: None,
    }
}

/// The mark's SVG, which Export as image draws in its logo strip.
pub fn logo_svg() -> &'static [u8] {
    LOGO.1
}

/// Inter Regular's bytes: registered by [`fonts`], and outlined by hand for
/// a stacked tab's title, which is drawn on its side.
pub const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");

/// The interface family [`fonts`] registers.
pub const FONT_FAMILY: &str = "Inter";

/// The display family [`fonts`] registers, in its Black weight only: the
/// product name under the mark is set in it, the way Anya's wordmark is.
pub const DISPLAY_FONT_FAMILY: &str = "Rubik";

/// A Lucide icon by name, `size` pixels square, painted in `color`.
/// Obsidian's icons are 16 px with a 2 px stroke on a 24-unit grid, which is
/// Lucide's own drawing, so a 16 px box here is the same picture.
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

/// The bundled Lucide icon of that name, for a name that comes from
/// outside (a community plugin's menu row): `None` when the app does not
/// bundle it. A `lucide-` in front, as Obsidian's own icon ids have it, is
/// taken off.
#[cfg_attr(not(feature = "plugins"), allow(dead_code))]
pub fn bundled_icon(name: &str) -> Option<&'static str> {
    let name = name.strip_prefix("lucide-").unwrap_or(name);
    ICONS.iter().find_map(|(path, _)| {
        let bundled = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
        (bundled == name).then_some(bundled)
    })
}

/// The bundled icon to draw for a command, given the icon Obsidian draws
/// for it (`Command::icon`, a svg class such as `lucide-bold`): the Lucide
/// icon of that name, under the name the bundle has it by when Lucide has
/// renamed it since. A command with no icon of its own gets Obsidian's
/// question mark glyph there, for which Lucide's `circle-help` stands in
/// as it does on the Help button; Obsidian's own `vault`, `dice-glyph` and
/// `heading-glyph` are the bundle's `vault`, `dice` and `heading`. `None`
/// for an icon the app does not bundle, whose place is left empty.
pub fn command_icon(icon: Option<&str>) -> Option<&'static str> {
    let Some(icon) = icon else {
        return Some("circle-help");
    };
    let name = match icon.strip_prefix("lucide-").unwrap_or(icon) {
        "question-mark-glyph" => "circle-help",
        "dice-glyph" => "dice",
        "heading-glyph" => "heading",
        // Lucide's names of Obsidian's day and the bundle's.
        "check-square" => "square-check",
        "code-2" => "code-xml",
        "edit-3" => "pen-line",
        "file-signature" => "file-pen-line",
        "history" => "rotate-ccw-clock",
        "indent" => "list-indent-increase",
        "outdent" => "list-indent-decrease",
        "stop-circle" => "circle-stop",
        "terminal-square" => "square-terminal",
        "layout" => "panels-top-left",
        "play-circle" => "circle-play",
        "plus-circle" => "circle-plus",
        "sigma-square" => "square-sigma",
        other => other,
    };
    bundled_icon(name)
}

/// The Lucide icon Obsidian draws in a callout's title row, by canonical
/// callout type (see [`scoria_markdown::canonical_callout_type`]). The
/// pairing was read from the rendered `.callout-icon svg`'s own class in
/// Obsidian 1.14.5; the table is in `docs/scoria/Specification.md` under
/// "The lucide icon and colour of every built-in callout type". Two of the
/// names Obsidian leaves there are Lucide's older ones, and the drawing is
/// bundled under its current name instead: `check-circle-2` is
/// `circle-check`, `alert-triangle` is `triangle-alert`. A type Obsidian
/// does not know keeps its own name in the DOM but takes `note`'s pencil,
/// which it already has by the time it arrives here — the canonical type of
/// anything unrecognized is `note`.
pub fn callout_icon(kind: &str) -> &'static str {
    match kind {
        "abstract" => "clipboard-list",
        "info" => "info",
        "todo" => "circle-check",
        "tip" => "flame",
        "success" => "check",
        "question" => "circle-help",
        "warning" => "triangle-alert",
        "failure" => "x",
        "danger" => "zap",
        "bug" => "bug",
        "example" => "list",
        "quote" => "quote",
        _ => "pencil",
    }
}

/// The Scoria mark, `width` pixels wide and in its own colours.
pub fn logo(width: f32) -> Img {
    img(LOGO.0)
        .w(px(width))
        .h(px(width / LOGO_ASPECT))
        .flex_shrink_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icons of the rows the pins probe read, a renamed one, a command
    /// with none and one the bundle lacks.
    #[test]
    fn a_command_draws_the_bundled_icon_obsidian_names_for_it() {
        assert_eq!(command_icon(Some("lucide-bold")), Some("bold"));
        assert_eq!(command_icon(Some("lucide-git-fork")), Some("git-fork"));
        assert_eq!(
            command_icon(Some("lucide-check-square")),
            Some("square-check")
        );
        assert_eq!(command_icon(Some("vault")), Some("vault"));
        assert_eq!(command_icon(Some("dice-glyph")), Some("dice"));
        assert_eq!(command_icon(None), Some("circle-help"));
        assert_eq!(command_icon(Some("lucide-navigation")), Some("navigation"));
        assert_eq!(
            command_icon(Some("lucide-history")),
            Some("rotate-ccw-clock")
        );
        assert_eq!(command_icon(Some("bracket-glyph")), None);
    }

    /// Every command of the registry, walked: its row draws a bundled file
    /// that loads, the question mark when it registers no icon, and an
    /// empty place only for the two glyphs listed here, Obsidian's own
    /// drawings with no Lucide stand-in ([[Specification#Not settled: pinned commands in
    /// Settings]]). An icon added to `icons.txt` that is not in the bundle
    /// fails here rather than leaving a hole nobody chose, and so does a
    /// name in this list once its file is there.
    #[test]
    fn every_commands_icon_is_bundled_or_a_known_gap() {
        const NOT_BUNDLED: &[&str] = &["box-glyph", "bracket-glyph"];
        let registry = scoria_commands::CommandRegistry::with_known_ids();
        let mut gaps = std::collections::BTreeSet::new();
        let mut walked = 0;
        for command in registry.iter() {
            walked += 1;
            match command_icon(command.icon) {
                Some(name) => {
                    let path = format!("icons/{name}.svg");
                    let bytes = Assets.load(&path).expect("loads").expect("is bundled");
                    assert!(
                        std::str::from_utf8(&bytes).is_ok_and(|s| s.contains("<svg")),
                        "{}: {path} is not an svg",
                        command.id
                    );
                    if command.icon.is_none() {
                        assert_eq!(name, "circle-help", "{}", command.id);
                    }
                }
                None => {
                    let icon = command.icon.expect("no icon is the question mark");
                    assert!(
                        NOT_BUNDLED.contains(&icon),
                        "{} names {icon}, which is not bundled",
                        command.id
                    );
                    gaps.insert(icon);
                }
            }
        }
        assert!(walked > 200, "the registry's commands: {walked}");
        let listed: std::collections::BTreeSet<&str> = NOT_BUNDLED.iter().copied().collect();
        assert_eq!(
            gaps, listed,
            "a listed icon is bundled now, or no command names it"
        );
        // A line of `icons.txt` for an id nothing registers is never asked
        // for, and one icon per id is what the table holds.
        let ids: Vec<&str> = scoria_commands::COMMAND_ICONS
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| l.split_once('\t').expect("id<TAB>icon").0)
            .collect();
        let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(ids.len(), unique.len(), "an id is listed twice");
        for id in ids {
            assert!(registry.get(id).is_some(), "{id} is not a command");
        }
    }

    #[test]
    fn every_bundled_icon_loads_and_is_an_svg() {
        for (path, _) in ICONS {
            let bytes = Assets.load(path).unwrap().expect(path);
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(text.contains("<svg"), "{path} is not an svg");
            assert!(
                text.contains("viewBox=\"0 0 24 24\""),
                "{path} is not on Lucide's 24-unit grid"
            );
        }
    }

    #[test]
    fn every_callout_type_draws_the_icon_obsidian_draws() {
        // The whole of the probe's table, aliases and all, plus a type
        // Obsidian does not know: it falls back to note's pencil.
        let table = [
            ("note", "pencil"),
            ("abstract", "clipboard-list"),
            ("summary", "clipboard-list"),
            ("tldr", "clipboard-list"),
            ("info", "info"),
            ("todo", "circle-check"),
            ("tip", "flame"),
            ("hint", "flame"),
            ("important", "flame"),
            ("success", "check"),
            ("check", "check"),
            ("done", "check"),
            ("question", "circle-help"),
            ("help", "circle-help"),
            ("faq", "circle-help"),
            ("warning", "triangle-alert"),
            ("caution", "triangle-alert"),
            ("attention", "triangle-alert"),
            ("failure", "x"),
            ("fail", "x"),
            ("missing", "x"),
            ("danger", "zap"),
            ("error", "zap"),
            ("bug", "bug"),
            ("example", "list"),
            ("quote", "quote"),
            ("cite", "quote"),
            ("nosuchtype", "pencil"),
        ];
        for (written, want) in table {
            let name = callout_icon(scoria_markdown::canonical_callout_type(written));
            assert_eq!(name, want, "[!{written}]");
            let path = format!("icons/{name}.svg");
            assert!(
                Assets.load(&path).unwrap().is_some(),
                "{path} is not bundled"
            );
        }
        // The fold chevron, drawn in both states.
        for name in ["chevron-down", "chevron-right"] {
            assert!(Assets.load(&format!("icons/{name}.svg")).unwrap().is_some());
        }
    }

    #[test]
    fn the_logo_loads_and_keeps_its_own_colours() {
        let bytes = Assets.load(LOGO.0).unwrap().expect("logo.svg");
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("<svg"), "the logo is not an svg");
        // Five fills and no others, which is the whole reason it goes through
        // img() instead of svg(): the two near-blacks are the outline and the
        // vesicles, and neither is #000, so a mark drawn as a single-colour
        // mask would lose the drawing.
        for colour in ["#ee3300", "#ff5721", "#ff6f21", "#231f20", "#221f1f"] {
            assert!(text.contains(colour), "the logo lost {colour}");
        }
        // Flat on purpose: nothing is stroked and nothing is shaded, so the
        // mark is the same drawing at 16 px as at 1024.
        assert!(!text.contains("linearGradient"), "the logo grew a gradient");
        assert!(!text.contains("stroke="), "the logo grew a stroke");
        assert!(Assets.list("").unwrap().iter().any(|p| p == LOGO.0));
    }

    #[test]
    fn listing_filters_by_prefix() {
        assert!(Assets.list("icons/").unwrap().len() == ICONS.len());
        assert!(Assets.list("fonts/").unwrap().is_empty());
        assert!(Assets.load("icons/no-such-icon.svg").unwrap().is_none());
    }

    /// A plugin's icon name is drawn only when the app bundles it.
    #[test]
    fn a_bundled_icon_is_found_by_its_name() {
        assert_eq!(bundled_icon("bookmark"), Some("bookmark"));
        assert_eq!(bundled_icon("lucide-bookmark"), Some("bookmark"));
        assert_eq!(bundled_icon("no-such-icon"), None);
        assert_eq!(bundled_icon(""), None);
    }

    #[test]
    fn the_fonts_are_truetype() {
        for bytes in fonts() {
            // A TrueType face starts with the 0x00010000 sfnt version.
            assert_eq!(&bytes[..4], &[0, 1, 0, 0]);
        }
    }
}
