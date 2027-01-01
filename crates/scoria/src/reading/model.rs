//! Reading-view model: an owned render tree built from the shared parser's
//! [`Document`], so the view can hold it across frames without borrowing the
//! note text. Mirrors what `scoria_markdown::render_html` emits (the same
//! tree, the same footnote numbering, the same embed rules) but as data a
//! GPUI element tree can be built from: paragraphs become runs of styled
//! text with clickable ranges, embeds are resolved and inlined recursively,
//! and footnote definitions are gathered at the end.

use scoria_formats::properties::Property;
use scoria_formats::FileKind;
use scoria_markdown::{
    canonical_callout_type, html::has_scheme, html::percent_decode, parse, plain_text, Alignment,
    Block, BlockKind, Document, Fold, HighlightColor, Inline, InlineKind, LinkKind, ListItem,
    ListKind, Subpath,
};
use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;

/// Embedded notes nest at most this deep; Obsidian stops at a similar depth.
pub const MAX_EMBED_DEPTH: usize = 4;

/// The embedded bases named while building one model.
///
/// A base is drawn by a live view of its own (`bases::embed`), so the model
/// keeps nothing of its rows; what it settles here is whether the file is
/// there — asked once per path however many times a note names it, keyed
/// case-insensitively like every other vault path — and the **ordinal** of
/// each embed among the ones naming the same base and view, so the same
/// `![[x.base]]` written twice is two views rather than one drawn twice.
#[derive(Default)]
struct BaseCache {
    exists: RefCell<Vec<(String, bool)>>,
    counts: RefCell<Vec<(EmbedKey, usize)>>,
    /// The same ordinal for audio and video embeds, by lowercased path:
    /// each `![[x.mp3]]` of a note is a player of its own.
    media: RefCell<Vec<(String, usize)>>,
}

/// A base and view as the ordinals are counted: lowercased, like every
/// other vault path comparison.
type EmbedKey = (String, Option<String>);

impl BaseCache {
    fn resolve(
        &self,
        path: &str,
        view: Option<&str>,
        vault: &dyn EmbedSource,
    ) -> Option<crate::bases::EmbeddedBase> {
        // The borrow ends before the ask: nothing is held across it.
        let known = self
            .exists
            .borrow()
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(path))
            .map(|(_, exists)| *exists);
        let exists = match known {
            Some(exists) => exists,
            None => {
                let exists = vault.has_base(path);
                self.exists.borrow_mut().push((path.to_string(), exists));
                exists
            }
        };
        if !exists {
            return None;
        }
        let key = (path.to_lowercase(), view.map(str::to_lowercase));
        let mut counts = self.counts.borrow_mut();
        let nth = match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                counts.push((key, 0));
                0
            }
        };
        Some(crate::bases::EmbeddedBase {
            path: path.to_string(),
            view: view.map(str::to_string),
            nth,
        })
    }
}

impl BaseCache {
    /// The ordinal of this embed of `path` among the model's embeds of it.
    fn media_nth(&self, path: &str) -> usize {
        let key = path.to_lowercase();
        let mut media = self.media.borrow_mut();
        match media.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                media.push((key, 0));
                0
            }
        }
    }
}

/// What the model builder needs from the vault to resolve embeds.
pub trait EmbedSource {
    /// Resolves a link body written in `source_path` to a vault path.
    fn resolve(&self, linktext: &str, source_path: &str) -> Option<String>;
    /// Reads a markdown file's text.
    fn read(&self, path: &str) -> Option<String>;
    /// Absolute path of a vault file, for images.
    fn absolute(&self, path: &str) -> PathBuf;
    /// Whether the `.base` at `path` can be read. An embedded base is drawn
    /// by a live view that reads the file itself (`bases::embed`), so this
    /// is all the model asks; the default answers no, which is what a source
    /// with no vault behind it (a test's stub) has to answer.
    fn has_base(&self, _path: &str) -> bool {
        false
    }
    /// The pixel size of the image at vault path `path`, from its header
    /// alone: what an image flowing with text is sized by before gpui has
    /// decoded it. `None` when the file cannot be read as an image.
    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        image::image_dimensions(self.absolute(path)).ok()
    }
    /// A fenced block a plugin's code-block processor renders: the Markdown
    /// to draw in its place, or the message to draw beside its source.
    /// `None` when no plugin claims `language`, which is all a source with
    /// no plugins behind it can answer.
    fn process_code(
        &self,
        _language: &str,
        _source: &str,
        _source_path: &str,
    ) -> Option<Result<String, String>> {
        None
    }
}

/// Formatting that applies to a run of text; several may apply at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub highlight: bool,
    /// One of the six colours a `==🔴word==` highlight names, or none for
    /// the plain `==word==`.
    pub highlight_color: Option<HighlightColor>,
    pub code: bool,
    pub link: bool,
    pub tag: bool,
    pub math: bool,
    pub footnote: bool,
    /// Raw HTML the model cannot map onto a style: drawn as muted source.
    pub html: bool,
    /// `<u>`: underlined in the text colour, where a link is underlined in
    /// the link colour.
    pub underline: bool,
    /// `<kbd>`: drawn the way inline code is, at `--code-size` (seven
    /// eighths of the text around it: 14 px over a 16 px body).
    pub kbd: bool,
    /// `<code>` written as HTML, which sets `code` too: in the reading view
    /// it takes `--code-size` as `kbd` does, where Markdown's backticks are
    /// `code` alone. Live Preview's widget draws it as `mono` instead.
    pub html_code: bool,
    /// `<samp>` and `<tt>` (and `<code>` in Live Preview's widget):
    /// Chromium's `monospace` at the text's own size, with no box.
    pub mono: bool,
    /// `<sup>` and `<sub>`: five sixths of the size around them, raised a
    /// third of that size plus a pixel or lowered a fifth plus a pixel
    /// ([`InlineStyle::script`]). Drawn over a placeholder, since a gpui
    /// text run can neither change size nor leave the baseline.
    pub sup: bool,
    pub sub: bool,
    /// `<small>` (five sixths) and `<big>` (six fifths), on the baseline.
    pub small: bool,
    pub big: bool,
    /// A colour from an inline `style` (`color`) or `<font color>`, and a
    /// `background-color`.
    pub color: Option<CssColor>,
    pub background: Option<CssColor>,
}

/// A colour an inline `style` gives a run: a literal, read with the note,
/// or a value that names a custom property (`var(--text-accent)`,
/// `var(--x, red)`, `rgba(var(--mono-rgb-100), 0.5)`), kept as written and
/// read against the theme's table whenever the run is painted, so that it
/// follows the theme and the light/dark mode as Obsidian's computed style
/// does (probe of 2026-11-15: the theme's accent, following the theme).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CssColor {
    /// `0xRRGGBBAA`.
    Rgba(u32),
    /// The declaration's value, interned so that the style stays `Copy`.
    Var(&'static str),
}

impl CssColor {
    /// The colour as `0xRRGGBBAA` against the custom properties `vars`.
    /// `None` when a `var()` neither resolves nor falls back to a colour:
    /// CSS then makes the declaration invalid at computed-value time, and
    /// the run keeps the colour it would have had without it.
    pub fn resolve(self, vars: &crate::theme::value::Table) -> Option<u32> {
        match self {
            CssColor::Rgba(c) => Some(c),
            CssColor::Var(value) => color_against(value, vars),
        }
    }
}

/// How a run set at another size than its paragraph sits: the size as a
/// fraction of the paragraph's, and how far its baseline rises above the
/// paragraph's as a fraction of the paragraph's size plus whole pixels
/// (negative to lower it). Chromium's `vertical-align: super` raises by a
/// third of the parent's size plus one pixel and `sub` lowers by a fifth
/// plus one; `font-size: smaller` is five sixths and `larger` six fifths
/// (Obsidian 1.15.0, probe of 2026-11-15: 13.333 px raised 6.328 px over a
/// 16 px body, lowered 4.187 px; 8.797 px over a 23.392 px heading).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Script {
    pub scale: f32,
    pub rise_em: f32,
    pub rise_px: f32,
}

impl Script {
    /// The size and the rise, in pixels, over a paragraph set at `size`.
    pub fn at(&self, size: f32) -> (f32, f32) {
        let rise = if self.rise_em == 0. {
            0.
        } else {
            size * self.rise_em + self.rise_px
        };
        (size * self.scale, rise)
    }
}

impl InlineStyle {
    pub fn is_plain(&self) -> bool {
        *self == InlineStyle::default()
    }

    /// Whether the run is set in the monospace family: inline code,
    /// `<kbd>`, `<samp>` and `<tt>`, and raw HTML shown as its source.
    pub fn monospace(&self) -> bool {
        self.code || self.kbd || self.mono || self.html
    }

    /// The run's size and baseline when it is not the paragraph's: `<sup>`
    /// and `<sub>` (and a footnote reference, which Obsidian renders as a
    /// `<sup>`), `<small>` and `<big>`, and `<kbd>` or an HTML `<code>` at
    /// `--code-size`, seven eighths of the size around them (14 px over the
    /// 16 px body, 13.125 px over 15 px), which compounds with the others:
    /// a `<kbd>` in a `<sup>` is seven eighths of the superscript's size.
    /// One level only otherwise: a `<sup>` inside a `<sup>` is drawn as one.
    pub fn script(&self) -> Option<Script> {
        let code = if self.kbd || self.html_code {
            7. / 8.
        } else {
            1.
        };
        match self.shifted() {
            Some(sc) => Some(Script {
                scale: sc.scale * code,
                ..sc
            }),
            None => (code != 1.).then_some(Script {
                scale: code,
                rise_em: 0.,
                rise_px: 0.,
            }),
        }
    }

    /// [`InlineStyle::script`] before the code size.
    fn shifted(&self) -> Option<Script> {
        let scale = if self.big && !(self.small || self.sup || self.sub) {
            6. / 5.
        } else {
            5. / 6.
        };
        if self.sup || self.footnote {
            Some(Script {
                scale,
                rise_em: 1. / 3.,
                rise_px: 1.,
            })
        } else if self.sub {
            Some(Script {
                scale,
                rise_em: -1. / 5.,
                rise_px: -1.,
            })
        } else if self.small || self.big {
            Some(Script {
                scale,
                rise_em: 0.,
                rise_px: 0.,
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// A wikilink body or a vault-relative markdown link destination,
    /// resolved by the workspace relative to the note it appears in.
    Internal(String),
    External(String),
    Tag(String),
    /// Jump to footnote number `n` at the bottom of the note.
    Footnote(usize),
}

/// One line-wrapped run of inline content.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RichText {
    /// Unique within one model, for GPUI element ids.
    pub id: usize,
    pub text: String,
    /// Non-overlapping styled byte ranges in order; gaps are plain.
    pub runs: Vec<(Range<usize>, InlineStyle)>,
    pub links: Vec<(Range<usize>, LinkTarget)>,
    /// Images that flow with the text, in order: each stands at one
    /// [`IMAGE_PLACEHOLDER`] in `text`, whose bytes the range covers. A
    /// link whose range covers the placeholder is the image's link too
    /// (`[![badge](https://…)](https://…)` is a picture that is a link).
    /// Obsidian puts such an image inside its paragraph, heading or cell,
    /// between the words ([[Specification#Image embeds that share a line with text]]).
    /// An embed that is no picture ([`Embed::is_inline_image`]) stands here
    /// too when it was written in a heading, a table cell, a callout's
    /// title or inside emphasis: a block between the words before its
    /// placeholder and the words after.
    pub images: Vec<(Range<usize>, Embed)>,
}

/// What an inline image stands as in [`RichText::text`]: U+FFFC OBJECT
/// REPLACEMENT CHARACTER, which no note text means anything by.
pub const IMAGE_PLACEHOLDER: char = '\u{fffc}';

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Text(RichText),
    Embed(Embed),
    /// `$$x$$` written inside a paragraph: display math, drawn as its own
    /// centred block the way MathJax's `display="true"` container is.
    Math(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Embed {
    pub kind: EmbedKind,
    /// The link body as written, for opening the target.
    pub link: String,
    pub alt: String,
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// A vault image's own size in pixels, read from the file's header for
    /// an image that flows with text, whose box has to be known before the
    /// picture is decoded (a table's columns are measured from it). `None`
    /// for every other embed, and where the header did not tell.
    pub natural: Option<(f32, f32)>,
}

impl Embed {
    /// Whether this embed is drawn as a picture, or as the box a missing
    /// picture leaves: what flows with the text around it when the two
    /// share a line. A note, a PDF, a base, audio or video sharing a line
    /// with text is still a block of its own.
    pub fn is_inline_image(&self) -> bool {
        match &self.kind {
            EmbedKind::Image(_) | EmbedKind::Remote(_) => true,
            EmbedKind::Missing => {
                FileKind::from_path(scoria_markdown::parse_linktext(&self.link).path)
                    == FileKind::Image
            }
            _ => false,
        }
    }

    /// The box the picture takes before the room it is given caps it.
    pub fn image_box(&self) -> Option<(f32, f32)> {
        image_box(self.width, self.height, self.natural)
    }
}

/// An image's box from its size hint and its own size: `|WxH` is exactly
/// that box, `|W` or a lone height keeps the picture's ratio, and no hint
/// is the picture's own size. `None` when nothing tells (a remote image
/// with no hint, which is sized when it has loaded).
pub fn image_box(
    width: Option<f32>,
    height: Option<f32>,
    natural: Option<(f32, f32)>,
) -> Option<(f32, f32)> {
    let ratio = natural.filter(|(w, h)| *w > 0. && *h > 0.);
    match (width, height, ratio) {
        (Some(w), Some(h), _) => Some((w, h)),
        (Some(w), None, Some((nw, nh))) => Some((w, w * nh / nw)),
        (None, Some(h), Some((nw, nh))) => Some((h * nw / nh, h)),
        (None, None, Some(n)) => Some(n),
        _ => None,
    }
}

/// `size` scaled down, its ratio kept, to be no wider than `max`: the
/// `max-width: 100%` every image in a note has.
pub fn fit_width((w, h): (f32, f32), max: f32) -> (f32, f32) {
    if w > max && w > 0. && max > 0. {
        (max, h * max / w)
    } else {
        (w, h)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EmbedKind {
    Image(PathBuf),
    Note {
        path: String,
        /// `Note`, `Note > Heading`, or `Note > ^id`.
        title: String,
        blocks: Vec<RBlock>,
    },
    /// A `.base`: the path, the view its subpath names and its ordinal in
    /// the note. The rows are the live view's (`bases::embed`).
    Base(crate::bases::EmbeddedBase),
    /// A `.pdf`: the path and the subpath, nothing read. The pages come
    /// from the document cache when the embed is drawn (`pdf::embed`).
    Pdf(crate::pdf::embed::PdfEmbed),
    /// A `.canvas`: its minimap under its name, read when the note is
    /// built (`canvas::minimap`). Not a live canvas: Obsidian's is a picture.
    Canvas(crate::canvas::minimap::CanvasEmbed),
    /// An audio file: the player (`media`), nothing read here.
    Audio(crate::media::MediaEmbed),
    /// A video file: the card Scoria draws in place of a player (`media`).
    Video(crate::media::MediaEmbed),
    /// `![alt](https://...)`: an `http:` or `https:` image, fetched with
    /// no prompt and drawn when it arrives; a failed load shows the alt
    /// text ([[Specification#Observed remote image behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
    /// The URL as written. A wikilink naming a URL is not one of these: it
    /// is a missing file, and nothing is requested.
    Remote(String),
    /// The target file does not exist.
    Missing,
    /// The target exists but Scoria cannot render it inline yet.
    Unsupported(FileKind),
    TooDeep,
}

/// Calls `f` on every embed in `blocks`, in document order, descending into
/// embedded notes, quotes, callouts, lists and footnotes: the walk the
/// control socket's dumps and the canvas's dependency lists share.
pub fn each_embed<'a>(blocks: &'a [RBlock], f: &mut dyn FnMut(&'a Embed)) {
    // An embed standing in a text (a picture among the words, a note in a
    // heading or a cell) is an embed like any other: listed where its text
    // is, and a note descended into.
    fn inline<'a>(text: &'a RichText, f: &mut dyn FnMut(&'a Embed)) {
        for (_, embed) in &text.images {
            f(embed);
            if let EmbedKind::Note { blocks, .. } = &embed.kind {
                each_embed(blocks, f);
            }
        }
    }
    for block in blocks {
        match block {
            RBlock::Paragraph(segments) => {
                for segment in segments {
                    match segment {
                        Segment::Embed(embed) => {
                            f(embed);
                            if let EmbedKind::Note { blocks, .. } = &embed.kind {
                                each_embed(blocks, f);
                            }
                        }
                        Segment::Text(text) => inline(text, f),
                        Segment::Math(_) => {}
                    }
                }
            }
            RBlock::Heading { text, .. } => inline(text, f),
            RBlock::Table { header, rows, .. } => {
                for cell in header.iter().chain(rows.iter().flatten()) {
                    inline(cell, f);
                }
            }
            RBlock::Callout {
                title, children, ..
            } => {
                inline(title, f);
                each_embed(children, f);
            }
            RBlock::Quote(children) => each_embed(children, f),
            RBlock::List { items, .. } => {
                for item in items {
                    each_embed(&item.children, f);
                }
            }
            RBlock::Footnotes(notes) => {
                for (_, body) in notes {
                    each_embed(body, f);
                }
            }
            _ => {}
        }
    }
}

/// Where a task's `[ ]` marker sits in the note: a zero-based line and the
/// byte column inside it. The editor's buffer drops a BOM and rewrites
/// `\r\n`, so a byte offset into the file is not one of its offsets, but
/// every line of the file is still a line of the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskMarker {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RItem {
    pub task: Option<char>,
    /// Where the three bytes `[`, status, `]` are, for a task of the note
    /// itself. An item that came out of an embed has none: its bytes
    /// belong to another file, so clicking it must not write this one.
    pub marker: Option<TaskMarker>,
    pub number: Option<u64>,
    pub children: Vec<RBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RBlock {
    /// The properties block. The entries are the parsed frontmatter with
    /// their byte spans; the renderer resolves each key's type against the
    /// vault's `types.json` and builds the rows, because the same block is
    /// drawn read-only in the reading view and editable in Live Preview.
    Properties(Vec<Property>),
    Paragraph(Vec<Segment>),
    Heading {
        level: u8,
        text: RichText,
        plain: String,
    },
    ThematicBreak,
    Code {
        /// Unique within one model, for GPUI element ids.
        id: usize,
        language: Option<String>,
        text: String,
        /// What the copy button writes: the body with `\n` endings and
        /// exactly one trailing newline removed, as Obsidian's copies.
        copy: String,
        /// A raw `<pre>` wraps its lines (observed: `white-space: pre-wrap`,
        /// no sideways scroll), where a fence keeps its columns.
        wrap: bool,
        /// Whether the block carries a copy button: a fence always, a raw
        /// `<pre>` only with a `<code>` child (observed).
        copyable: bool,
    },
    /// A raw `<details>`: its `<summary>` as the row that folds the rest,
    /// open when the tag says `open`.
    Details {
        /// The summary's own text id, which is also the fold's.
        id: usize,
        open: bool,
        summary: RichText,
        body: Vec<RBlock>,
    },
    Html(String),
    Quote(Vec<RBlock>),
    Callout {
        /// Canonical type, one of Obsidian's built-ins.
        kind: &'static str,
        fold: Option<bool>,
        title: RichText,
        children: Vec<RBlock>,
    },
    List {
        tight: bool,
        items: Vec<RItem>,
    },
    Table {
        alignments: Vec<Alignment>,
        header: Vec<RichText>,
        rows: Vec<Vec<RichText>>,
        /// The bytes each cell stands for, the header row first, so Live
        /// Preview can edit a cell in place.
        spans: Vec<Vec<Range<usize>>>,
        /// What only a raw `<table>` has: a `<caption>`, and cells that span
        /// columns or rows. `None` for a Markdown table.
        html: Option<Box<HtmlTableExtras>>,
    },
    Math(String),
    /// `(number, body)` in reference order, rendered after a rule.
    Footnotes(Vec<(usize, Vec<RBlock>)>),
    /// A fence a plugin's code-block processor rendered: the Markdown it
    /// returned, built like an embedded note's, in the block's place.
    Processed(Vec<RBlock>),
    /// A fence whose processor failed: the block's source, drawn with the
    /// plugin's message as a formula that does not parse is drawn.
    ProcessorError {
        source: String,
        message: String,
    },
}

/// A raw `<table>`'s caption and cell spans.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HtmlTableExtras {
    /// The `<caption>`: centred over the table, as wide as it, wrapping
    /// (Obsidian 1.15.0, probe of 2026-11-15).
    pub caption: Option<RichText>,
    /// `caption-side: bottom` in the caption's `style`.
    pub caption_bottom: bool,
    /// Where each cell sits when a `colspan` or `rowspan` makes the grid
    /// other than one cell per column, the header row first and then
    /// `rows`, one entry per cell the row has (the rows are not padded
    /// then). Empty when every cell spans one column and one row.
    pub places: Vec<Vec<CellPlace>>,
    /// The number of columns `places` lays the cells out in.
    pub columns: usize,
}

/// One cell of a raw table with spans: its first column, how many columns
/// and rows it covers (resolved: `colspan="0"` is one, `rowspan="0"` and a
/// span past the last row run to the end of the cell's section, and a
/// `colspan` past the last column stops there), and its own `align`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPlace {
    pub col: usize,
    pub colspan: usize,
    pub rowspan: usize,
    pub align: Alignment,
}

/// A built note.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    pub blocks: Vec<RBlock>,
    /// Source byte offset where each top-level block starts, for mapping
    /// cache positions (outline, backlinks) to list items. One entry per
    /// block in `blocks`, built from the same list: a comment or a
    /// footnote definition is dropped from both or from neither, or every
    /// jump past one lands on the wrong block.
    pub starts: Vec<usize>,
    /// Source byte offset of footnote `n`'s definition, `n - 1` indexed, in
    /// the order the Footnotes section lists them. A footnote written
    /// inline has no definition of its own and carries the offset of the
    /// reference instead.
    pub footnotes: Vec<usize>,
    /// Every remote image the model draws, in order, with the top-level
    /// block it is in: what a reading view asks for again when it opens the
    /// note, and, on a rebuild, for the blocks whose source changed
    /// ([`changed_remote_images`]).
    pub remote: Vec<RemoteImage>,
}

/// One remote image of a [`Model`]: its URL and a hash of the source of
/// the top-level block that holds it (for the Footnotes section, which has
/// no one span, of the built section).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteImage {
    pub url: String,
    pub block: u64,
}

/// The remote images of `new` that a reading view rebuilt from `old` draws
/// afresh: those in a top-level block whose source changed, or that is new.
/// An unchanged block keeps its images: Obsidian 1.15.1 asked again for a
/// failed image when the paragraph holding it changed, not when another
/// part of the note did.
pub fn changed_remote_images<'a>(old: &Model, new: &'a Model) -> Vec<&'a str> {
    new.remote
        .iter()
        .filter(|r| !old.remote.contains(r))
        .map(|r| r.url.as_str())
        .collect()
}

/// The remote images of `blocks`, wherever they stand: a paragraph, a
/// heading, a cell, a quote, a list, a callout, a footnote, an embedded
/// note.
pub fn remote_urls(blocks: &[RBlock], out: &mut Vec<String>) {
    fn embed(e: &Embed, out: &mut Vec<String>) {
        match &e.kind {
            EmbedKind::Remote(url) => out.push(url.clone()),
            EmbedKind::Note { blocks, .. } => remote_urls(blocks, out),
            _ => {}
        }
    }
    fn rich(t: &RichText, out: &mut Vec<String>) {
        for (_, e) in &t.images {
            embed(e, out);
        }
    }
    for block in blocks {
        match block {
            RBlock::Paragraph(segments) => {
                for segment in segments {
                    match segment {
                        Segment::Text(t) => rich(t, out),
                        Segment::Embed(e) => embed(e, out),
                        Segment::Math(_) => {}
                    }
                }
            }
            RBlock::Heading { text, .. } => rich(text, out),
            RBlock::Details { summary, body, .. } => {
                rich(summary, out);
                remote_urls(body, out);
            }
            RBlock::Quote(children) | RBlock::Processed(children) => remote_urls(children, out),
            RBlock::Callout {
                title, children, ..
            } => {
                rich(title, out);
                remote_urls(children, out);
            }
            RBlock::List { items, .. } => {
                for item in items {
                    remote_urls(&item.children, out);
                }
            }
            RBlock::Table {
                header, rows, html, ..
            } => {
                if let Some(caption) = html.as_ref().and_then(|h| h.caption.as_ref()) {
                    rich(caption, out);
                }
                for cell in header.iter().chain(rows.iter().flatten()) {
                    rich(cell, out);
                }
            }
            RBlock::Footnotes(notes) => {
                for (_, body) in notes {
                    remote_urls(body, out);
                }
            }
            RBlock::Properties(_)
            | RBlock::ThematicBreak
            | RBlock::Code { .. }
            | RBlock::Html(_)
            | RBlock::Math(_)
            | RBlock::ProcessorError { .. } => {}
        }
    }
}

/// [`Model::remote`] for top-level `blocks`, each with its source `span`
/// in `text` (`None` for the Footnotes section).
fn remote_images(
    blocks: &[RBlock],
    spans: &[Option<Range<usize>>],
    text: &str,
) -> Vec<RemoteImage> {
    use std::hash::{Hash, Hasher};
    let mut out = Vec::new();
    for (block, span) in blocks.iter().zip(spans) {
        let mut urls = Vec::new();
        remote_urls(std::slice::from_ref(block), &mut urls);
        if urls.is_empty() {
            continue;
        }
        let mut h = std::hash::DefaultHasher::new();
        match span.as_ref().and_then(|s| text.get(s.clone())) {
            Some(source) => source.hash(&mut h),
            None => format!("{block:?}").hash(&mut h),
        }
        let hash = h.finish();
        out.extend(urls.into_iter().map(|url| RemoteImage { url, block: hash }));
    }
    out
}

impl Model {
    /// Index of the top-level block containing byte `offset`.
    pub fn block_at(&self, offset: usize) -> Option<usize> {
        if self.starts.is_empty() {
            return None;
        }
        Some(match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(0) => 0,
            Err(i) => i - 1,
        })
    }
}

/// Rendering settings that come from `app.json` and `core-plugins.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildOptions {
    /// Obsidian's "Strict line breaks": a single newline inside a paragraph
    /// is a space rather than a line break.
    pub strict_line_breaks: bool,
    /// Whether the Canvas core plugin is disabled in `core-plugins.json`.
    pub canvas_disabled: bool,
    /// Whether the Bases core plugin is disabled in `core-plugins.json`.
    pub bases_disabled: bool,
}

/// Builds the model for `text`, the content of `source_path`, with the default settings.
#[cfg(test)]
pub fn build(source_path: &str, text: &str, vault: &dyn EmbedSource) -> Model {
    build_with(source_path, text, vault, BuildOptions::default())
}

/// Builds the model for `text`, the content of `source_path`.
pub fn build_with(
    source_path: &str,
    text: &str,
    vault: &dyn EmbedSource,
    opts: BuildOptions,
) -> Model {
    let doc = parse(text);
    let bases = BaseCache::default();
    let mut b = Builder {
        vault,
        source_path,
        text: doc.source,
        opts,
        depth: 0,
        next_id: 0,
        footnotes: FootnoteState::default(),
        line_starts: None,
        bases: &bases,
    };
    b.footnotes.definitions = collect_definitions(&doc.blocks);
    let (mut blocks, mut spans) = b.blocks_with_spans(&doc.blocks);
    let mut starts: Vec<usize> = spans.iter().flatten().map(|s| s.start).collect();
    let mut footnotes = Vec::new();
    if let Some((section, offsets)) = b.footnote_section(&doc) {
        // The appended section needs a start of its own, or an offset
        // inside a definition resolves past the end of the list.
        starts.push(offsets.iter().copied().min().unwrap_or(doc.source.len()));
        blocks.push(section);
        spans.push(None);
        footnotes = offsets;
    }
    let remote = remote_images(&blocks, &spans, doc.source);
    Model {
        blocks,
        starts,
        footnotes,
        remote,
    }
}

/// Builds one part of `text`, the content of `source_path`: the section
/// under a heading path (`#A#B`, from the heading to the next of the same
/// or a higher level) or the one block carrying an id (`#^id`). `None`
/// when the note has no such heading or block. A canvas file card with a
/// `subpath` shows exactly this, so unlike an embedded section it is built
/// at depth 0: its task markers are positions in the note itself and its
/// embeds nest as deep as the note's own would.
pub(crate) fn build_section(
    source_path: &str,
    text: &str,
    subpath: &Subpath<'_>,
    vault: &dyn EmbedSource,
    opts: BuildOptions,
) -> Option<Model> {
    let doc = parse(text);
    let selected: Vec<Block<'_>> = match subpath {
        Subpath::Headings(names) => section(&doc.blocks, names)?.to_vec(),
        Subpath::Block(id) => vec![block_by_id(&doc.blocks, id)?.clone()],
    };
    let bases = BaseCache::default();
    let mut b = Builder {
        vault,
        source_path,
        text: doc.source,
        opts,
        depth: 0,
        next_id: 0,
        footnotes: FootnoteState::default(),
        line_starts: None,
        bases: &bases,
    };
    b.footnotes.definitions = collect_definitions(&doc.blocks);
    let (mut blocks, mut spans) = b.blocks_with_spans(&selected);
    let mut starts: Vec<usize> = spans.iter().flatten().map(|s| s.start).collect();
    let mut footnotes = Vec::new();
    if let Some((section, offsets)) = b.footnote_section(&doc) {
        starts.push(offsets.iter().copied().min().unwrap_or(doc.source.len()));
        blocks.push(section);
        spans.push(None);
        footnotes = offsets;
    }
    let remote = remote_images(&blocks, &spans, doc.source);
    Some(Model {
        blocks,
        starts,
        footnotes,
        remote,
    })
}

/// The language of a fence: the first word of its info string.
fn fence_language(info: Option<&str>) -> Option<&str> {
    info.and_then(|i| i.split_whitespace().next())
}

/// A fence's content with `\n` endings.
fn lf_endings(content: &str) -> std::borrow::Cow<'_, str> {
    if content.contains('\r') {
        content.replace("\r\n", "\n").into()
    } else {
        content.into()
    }
}

/// The part of a note a canvas card with a `subpath` edits in place, as byte
/// offsets into `text` (the note with `\n` line endings): under a heading
/// path, the lines after the heading's own up to the next heading of the
/// same or a higher level, with the heading's text as the title; for a
/// block id, the block alone and no title. `None` when the note has no such
/// heading or block. The same blocks [`build_section`] draws, so the card
/// edits what it shows (less the heading line, which Obsidian keeps out of
/// the editor too).
pub(crate) fn section_span(text: &str, subpath: &Subpath<'_>) -> Option<(String, Range<usize>)> {
    let doc = parse(text);
    match subpath {
        Subpath::Headings(names) => {
            let blocks = section(&doc.blocks, names)?;
            let heading = blocks.first()?;
            let title = match &heading.kind {
                BlockKind::Heading { content, .. } => scoria_markdown::plain_text(content),
                _ => String::new(),
            };
            // The slice is the tail of `doc.blocks` it was cut from: what
            // follows its last block, at any depth of the path, is the next
            // heading that ends the section.
            let last_end = blocks.last()?.span.end;
            let next = doc
                .blocks
                .iter()
                .map(|b| b.span.start)
                .find(|start| *start >= last_end && *start > heading.span.start);
            Some((
                title.trim().to_string(),
                scoria_canvas::note_edit::heading_body(
                    text,
                    heading.span.start..heading.span.end,
                    next,
                ),
            ))
        }
        Subpath::Block(id) => {
            let block = block_by_id(&doc.blocks, id)?;
            Some((String::new(), block.span.start..block.span.end))
        }
    }
}

/// A top-level block Live Preview renders in place of its source lines:
/// a table, a math block, a fence a plugin renders, or a paragraph that is
/// one embed.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// Byte span of the block in the note (newline after it excluded).
    pub span: Range<usize>,
    pub block: RBlock,
    /// An embed with words before it on its line (or in a heading's line):
    /// the words are a row above the embed, which then takes the line's
    /// whole width.
    pub before: bool,
    /// An embed with words after it on its line: they are a row below it.
    pub after: bool,
}

impl Widget {
    /// A widget that stands in place of all it spans.
    fn whole(span: Range<usize>, block: RBlock) -> Widget {
        Widget {
            span,
            block,
            before: false,
            after: false,
        }
    }
}

/// The blocks of `doc` (the content of `source_path`) that Live Preview
/// shows as widgets, built with ids unique among them.
pub fn build_widgets(
    source_path: &str,
    doc: &Document<'_>,
    vault: &dyn EmbedSource,
    opts: BuildOptions,
) -> Vec<Widget> {
    let bases = BaseCache::default();
    let mut b = Builder {
        vault,
        source_path,
        text: doc.source,
        opts,
        depth: 0,
        next_id: 0,
        footnotes: FootnoteState::default(),
        line_starts: None,
        bases: &bases,
    };
    b.footnotes.definitions = collect_definitions(&doc.blocks);
    let mut out = Vec::new();
    for block in &doc.blocks {
        let widget = match &block.kind {
            // The properties block is a widget so Live Preview can draw it as
            // an editable table instead of raw YAML.
            BlockKind::Yaml { .. } => true,
            // An indented table stays lines, as in Obsidian's Live Preview.
            BlockKind::Table { .. } => {
                scoria_text::table::edited_in_place(doc.source, block.span.start)
            }
            BlockKind::Math { .. } => true,
            // A rendered fence (see `fence_widget`); any other stays lines.
            BlockKind::CodeBlock { .. } => {
                if let Some(built) = fence_widget(&mut b, block) {
                    out.push(Widget::whole(block.span.start..block.span.end, built));
                }
                continue;
            }
            // A callout is drawn as the same tinted block the reading view
            // draws; a cursor inside it still brings its source lines back.
            BlockKind::Callout { .. } => true,
            // Only the raw HTML the renderer can actually draw earns a
            // widget. Anything else -- a comment, a script, a bare `<div>` --
            // would fold its source lines away to show the same muted text.
            BlockKind::HtmlBlock { content } => {
                html_images(content).is_some() || html_block_renders(content)
            }
            BlockKind::Paragraph { content } => {
                if is_lone_embed(content) {
                    true
                } else {
                    line_embed_widgets(&mut b, content, false, true, &mut out);
                    false
                }
            }
            // A heading stays a line; a note embedded in it is drawn in
            // the line, under the heading's words.
            BlockKind::Heading { content, .. } => {
                line_embed_widgets(&mut b, content, true, false, &mut out);
                false
            }
            // A footnote's definition is lines too.
            BlockKind::FootnoteDefinition { children, .. } => {
                for child in children {
                    if let BlockKind::Paragraph { content } = &child.kind {
                        line_embed_widgets(&mut b, content, false, false, &mut out);
                    }
                }
                false
            }
            // An image alone in a list item or a quote is drawn on the
            // marker's own line, which stays painted beside it.
            BlockKind::List { .. } | BlockKind::BlockQuote { .. } => {
                nested_widgets(&mut b, block, false, &mut out);
                false
            }
            _ => false,
        };
        if !widget {
            continue;
        }
        if let Some(built) = b.block(block, false) {
            out.push(Widget::whole(block.span.start..block.span.end, built));
        }
    }
    out
}

/// The pictures Live Preview draws in its lines, by the source text of the
/// `![[…]]` or `![…](…)` that names each: every picture of `doc` that the
/// reading view would let flow with text ([`Embed::is_inline_image`]), a
/// vault image with its size read from the file's header. Built with the
/// note's parse, off the UI thread, so drawing a line asks the vault
/// nothing. Keyed by text rather than by offset, so a line typed into
/// before the next parse still finds the pictures it holds.
pub fn line_pictures(
    source_path: &str,
    doc: &Document<'_>,
    vault: &dyn EmbedSource,
    opts: BuildOptions,
) -> std::collections::HashMap<String, Embed> {
    fn walk(
        b: &mut Builder<'_>,
        inlines: &[Inline<'_>],
        out: &mut std::collections::HashMap<String, Embed>,
    ) {
        for inline in inlines {
            if is_image_syntax(inline) {
                let Some(src) = b.text.get(inline.span.start..inline.span.end) else {
                    continue;
                };
                if !out.contains_key(src) {
                    if let Some(embed) = b.inline_image(inline) {
                        out.insert(src.to_string(), embed);
                    }
                }
                continue;
            }
            match &inline.kind {
                InlineKind::Emphasis(c)
                | InlineKind::Strong(c)
                | InlineKind::Strikethrough(c)
                | InlineKind::Highlight { children: c, .. }
                | InlineKind::Link { children: c, .. } => walk(b, c, out),
                _ => {}
            }
        }
    }
    let bases = BaseCache::default();
    let mut b = Builder {
        vault,
        source_path,
        text: doc.source,
        opts,
        depth: 0,
        next_id: 0,
        footnotes: FootnoteState::default(),
        line_starts: None,
        bases: &bases,
    };
    let mut out = std::collections::HashMap::new();
    for run in scoria_markdown::inline_runs(&doc.blocks) {
        walk(&mut b, run, &mut out);
    }
    out
}

/// `text` without the line breaks at either end, its ranges moved with it.
fn trim_breaks(text: &mut RichText) {
    let end = text.text.trim_end_matches('\n').len();
    let start = end - text.text[..end].trim_start_matches('\n').len();
    if start == 0 && end == text.text.len() {
        return;
    }
    let clip =
        |r: &Range<usize>| r.start.clamp(start, end) - start..r.end.clamp(start, end) - start;
    text.text = text.text[start..end].to_string();
    text.runs = text
        .runs
        .iter()
        .map(|(r, s)| (clip(r), *s))
        .filter(|(r, _)| !r.is_empty())
        .collect();
    text.links = text
        .links
        .iter()
        .map(|(r, l)| (clip(r), l.clone()))
        .filter(|(r, _)| !r.is_empty())
        .collect();
    for (r, _) in &mut text.images {
        *r = clip(r);
    }
}

/// An `![[…]]` or a `![…](…)`: what may name a picture.
fn is_image_syntax(inline: &Inline<'_>) -> bool {
    matches!(
        inline.kind,
        InlineKind::Wikilink { embed: true, .. } | InlineKind::Image { .. }
    )
}

/// Whether `content[ix]` has its line of the paragraph to itself: nothing
/// but blanks and comments between it and the line breaks either side. A
/// soft break joins lines under "Strict line breaks", so only a hard one
/// parts them there.
fn alone_on_line(content: &[Inline<'_>], ix: usize, strict: bool) -> bool {
    let parts = |i: &&Inline<'_>| match i.kind {
        InlineKind::HardBreak => true,
        InlineKind::SoftBreak => !strict,
        _ => false,
    };
    let blank = |i: &Inline<'_>| match &i.kind {
        InlineKind::Text(t) => t.trim().is_empty(),
        InlineKind::Comment(_) => true,
        _ => false,
    };
    content[..ix]
        .iter()
        .rev()
        .take_while(|i| !parts(i))
        .all(blank)
        && content[ix + 1..]
            .iter()
            .take_while(|i| !parts(i))
            .all(blank)
}

/// A paragraph that is one embed and nothing else, which Live Preview
/// draws as the embed in place of its source.
fn is_lone_embed(content: &[Inline<'_>]) -> bool {
    matches!(content, [one] if is_embed(one))
}

/// An inline Live Preview can draw as an embed.
fn is_embed(inline: &Inline<'_>) -> bool {
    match &inline.kind {
        InlineKind::Wikilink { embed, .. } => *embed,
        InlineKind::Image {
            kind: LinkKind::Inline,
            ..
        } => true,
        InlineKind::Image {
            kind: LinkKind::Reference,
            destination,
            ..
        } => crate::remote::is_remote(destination),
        _ => false,
    }
}

/// The widgets of a paragraph that is more than one embed, of a heading
/// (`heading`) and of a footnote's definition: the embeds in its lines.
///
/// An embed that has a source line to itself is drawn in that line's place,
/// the paragraph's other lines staying text: Obsidian draws
/// `![[Map.canvas]]` followed by `#tag` on the next line as the canvas over
/// the tag (Parity gate day 2). An embed that shares its line with words is
/// drawn in the line as well, a block between them: the words before it a
/// row above, the embed across the line's width, the words after it a row
/// below ([[Specification#Note embeds in headings, cells, callout titles and beside text, Obsidian 1.15.1]]).
/// The widget spans the embed alone; `before` and `after` say which rows it
/// has. A picture sharing its line is not one of these: it is drawn among
/// the words ([`line_pictures`]). One widget to a line: a second embed on a
/// line that has one stays the link it was. `lone_pictures` is the top
/// level's rule that a picture alone on a line of its paragraph is a widget
/// too; anywhere else every picture is the line's own.
fn line_embed_widgets(
    b: &mut Builder<'_>,
    content: &[Inline<'_>],
    heading: bool,
    lone_pictures: bool,
    out: &mut Vec<Widget>,
) {
    let text = b.text;
    let breaks = |i: &&Inline<'_>| match i.kind {
        InlineKind::HardBreak => true,
        // A source line ends at a soft break whatever "Strict line
        // breaks" says: these are the editor's lines, not the reader's.
        InlineKind::SoftBreak => true,
        _ => false,
    };
    let blank = |i: &Inline<'_>| match &i.kind {
        InlineKind::Text(t) => t.trim().is_empty(),
        InlineKind::Comment(_) => true,
        _ => false,
    };
    for (ix, inline) in content.iter().enumerate() {
        if !is_embed(inline) {
            continue;
        }
        let (start, end) = (inline.span.start, inline.span.end);
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[end..].find('\n').map_or(text.len(), |i| end + i);
        if out.last().is_some_and(|w| w.span.end > line_start) {
            continue;
        }
        let before = heading
            || !(content[..ix].iter().rev())
                .take_while(|i| !breaks(i))
                .all(blank);
        let after = !(content[ix + 1..].iter())
            .take_while(|i| !breaks(i))
            .all(blank);
        // What the parser left out of the inlines but is on the line: a
        // heading's closing hashes, a block id.
        let after = after && !text[end..line_end].trim().is_empty();
        let alone = Block {
            kind: BlockKind::Paragraph {
                content: vec![inline.clone()],
            },
            span: inline.span,
            id: None,
        };
        let Some(built) = b.block(&alone, false) else {
            continue;
        };
        if before || after || !lone_pictures {
            let drawn_in_line = match &built {
                RBlock::Paragraph(segments) => match segments.as_slice() {
                    [Segment::Embed(embed)] => embed.is_inline_image(),
                    _ => true,
                },
                _ => true,
            };
            if drawn_in_line {
                continue;
            }
        }
        out.push(Widget {
            span: start..end,
            block: built,
            before,
            after,
        });
    }
}

/// The widgets inside a list or a quote: every paragraph that is one embed,
/// at any depth of lists and quotes. Obsidian draws such an image on the
/// line its marker is on -- `- ![[pic.png]]` is one line as tall as the
/// picture, with the bullet at its foot -- and an image on a line of its
/// own inside a loose item at the item's indent
/// ([[Specification#Image embeds nested in lists and quotes, Obsidian 1.15.0]]).
/// The widget's span starts at the embed, not the line: the bytes before it
/// on the line are the marker the editor paints beside the widget. A
/// callout is a widget whole, so nothing inside one is looked at here.
///
/// A rendered fence ([`fence_widget`]) in a list item is a widget too, its
/// span from its opening backticks, so the indent before them stays on the
/// line; one under a quote, at any depth (`in_quote`), stays lines. Both as
/// Obsidian draws them
/// ([[Specification#Observed plugin code blocks in Live Preview, Obsidian 1.15.1]]).
fn nested_widgets(b: &mut Builder<'_>, block: &Block<'_>, in_quote: bool, out: &mut Vec<Widget>) {
    let (children, in_quote): (Vec<&Block<'_>>, bool) = match &block.kind {
        BlockKind::List { items, .. } => (
            items.iter().flat_map(|i| i.children.iter()).collect(),
            in_quote,
        ),
        BlockKind::BlockQuote { children } => (children.iter().collect(), true),
        _ => return,
    };
    for child in children {
        match &child.kind {
            BlockKind::Paragraph { content } if is_lone_embed(content) => {
                if let Some(built) = b.block(child, false) {
                    out.push(Widget::whole(child.span.start..child.span.end, built));
                }
            }
            // A paragraph of more than one embed: the embeds in its lines.
            BlockKind::Paragraph { content } => line_embed_widgets(b, content, false, false, out),
            BlockKind::CodeBlock { .. } if !in_quote => {
                if let Some(built) = fence_widget(b, child) {
                    out.push(Widget::whole(child.span.start..child.span.end, built));
                }
            }
            BlockKind::List { .. } | BlockKind::BlockQuote { .. } => {
                nested_widgets(b, child, in_quote, out)
            }
            _ => {}
        }
    }
}

/// What Live Preview draws for a fence it renders, or `None` for one it
/// leaves as lines. A fence a plugin's code-block processor claims is what
/// the plugin made of it, or its source under the message when the
/// processor failed, as the reading view draws either. The answer comes
/// from the cache the reading view fills, so a note open in both calls the
/// plugin once; and this runs with the parse, off the UI thread, so a slow
/// processor delays the widget and never a keystroke. The other is a
/// ```mermaid fence (`mermaid` itself cannot be claimed). Obsidian draws
/// both as `cm-preview-code-block cm-embed-block cm-lang-<language>` with
/// an Edit this block button.
fn fence_widget(b: &mut Builder<'_>, block: &Block<'_>) -> Option<RBlock> {
    let BlockKind::CodeBlock { info, content, .. } = &block.kind else {
        return None;
    };
    let language = fence_language(info.as_deref());
    if let Some(built) = language.and_then(|l| b.processed(l, content)) {
        return Some(built);
    }
    if scoria_mermaid::is_mermaid(language) {
        return b.block(block, false);
    }
    None
}

/// Builds the model of an embedded note or section with the given nesting.
///
/// Eight arguments, because an embed is built from the whole nesting it sits
/// in: the file it came from, its blocks, how deep it is, the id counter and
/// the base cache it shares with every sibling, the vault, and the options.
/// Bundling them into a struct would only move the same list one line down.
#[allow(clippy::too_many_arguments)]
fn build_embedded(
    source_path: &str,
    doc: &Document<'_>,
    blocks: &[Block<'_>],
    depth: usize,
    next_id: &mut usize,
    bases: &BaseCache,
    vault: &dyn EmbedSource,
    opts: BuildOptions,
) -> Vec<RBlock> {
    let mut b = Builder {
        vault,
        source_path,
        text: doc.source,
        opts,
        depth,
        next_id: *next_id,
        footnotes: FootnoteState::default(),
        line_starts: None,
        bases,
    };
    b.footnotes.definitions = collect_definitions(&doc.blocks);
    let mut out = b.blocks(blocks, false);
    // An embedded section is not jumped into, so its footnote offsets are
    // of no use to anyone.
    if let Some((section, _)) = b.footnote_section(doc) {
        out.push(section);
    }
    *next_id = b.next_id;
    out
}

#[derive(Default)]
struct FootnoteState {
    /// Labels present in the document (first definition wins).
    definitions: Vec<String>,
    /// Labels in order of first reference; index + 1 is the number.
    numbers: Vec<String>,
    /// Inline footnotes keyed by generated label.
    inline: Vec<(String, RichText)>,
}

fn collect_definitions(blocks: &[Block<'_>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    scoria_markdown::walk_blocks(blocks, &mut |b| {
        if let BlockKind::FootnoteDefinition { label, .. } = &b.kind {
            if !out.iter().any(|l| l == label) {
                out.push(label.to_string());
            }
        }
    });
    out
}

struct Builder<'v> {
    vault: &'v dyn EmbedSource,
    /// Shared with every nested builder of the same model, so an embedded
    /// base is resolved once however many times the note names it.
    bases: &'v BaseCache,
    source_path: &'v str,
    /// The whole note, so the properties block can carry file byte spans.
    text: &'v str,
    opts: BuildOptions,
    depth: usize,
    next_id: usize,
    footnotes: FootnoteState,
    /// Where each line of `text` starts, built the first time a task
    /// marker asks for its position.
    line_starts: Option<Vec<usize>>,
}

impl<'v> Builder<'v> {
    /// The line and column of a byte offset in the note.
    fn marker_at(&mut self, offset: usize) -> TaskMarker {
        let text = self.text;
        let starts = self.line_starts.get_or_insert_with(|| {
            std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        });
        let line = match starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        TaskMarker {
            line,
            col: offset - starts[line],
        }
    }

    fn id(&mut self) -> usize {
        self.next_id += 1;
        self.next_id
    }

    fn blocks(&mut self, blocks: &[Block<'_>], tight: bool) -> Vec<RBlock> {
        blocks.iter().filter_map(|b| self.block(b, tight)).collect()
    }

    /// The top level, where each block kept has to keep its source span
    /// too: `block` returns `None` for a comment and for a footnote
    /// definition, so deriving the offsets from the *parsed* list instead
    /// would leave the two lists one apart for every block dropped.
    fn blocks_with_spans(
        &mut self,
        blocks: &[Block<'_>],
    ) -> (Vec<RBlock>, Vec<Option<Range<usize>>>) {
        let mut out = Vec::new();
        let mut spans = Vec::new();
        for block in blocks {
            if let Some(built) = self.block(block, false) {
                out.push(built);
                spans.push(Some(block.span.start..block.span.end));
            }
        }
        (out, spans)
    }

    fn block(&mut self, block: &Block<'_>, _tight: bool) -> Option<RBlock> {
        Some(match &block.kind {
            BlockKind::Yaml { .. } => RBlock::Properties(
                scoria_cache::note_properties(self.text)
                    .map(|p| p.entries)
                    .unwrap_or_default(),
            ),
            BlockKind::Paragraph { content } => RBlock::Paragraph(self.segments(content)),
            BlockKind::Heading { level, content, .. } => RBlock::Heading {
                level: *level,
                text: self.rich(content),
                plain: plain_text(content).trim().to_string(),
            },
            BlockKind::ThematicBreak => RBlock::ThematicBreak,
            BlockKind::CodeBlock { info, content, .. } => {
                let language = fence_language(info.as_deref());
                if let Some(processed) = language.and_then(|l| self.processed(l, content)) {
                    return Some(processed);
                }
                // Obsidian renders and copies a code block with `\n`
                // endings whatever the file holds, and its copy button
                // drops exactly one trailing newline rather than trimming.
                let body = lf_endings(content);
                RBlock::Code {
                    id: self.id(),
                    language: language.map(str::to_string),
                    text: body.trim_end_matches('\n').to_string(),
                    copy: body.strip_suffix('\n').unwrap_or(&body).to_string(),
                    wrap: false,
                    copyable: true,
                }
            }
            // A block of nothing but comments and scripts draws nothing at
            // all. Obsidian's sanitizer takes a `<script>` out whole --
            // element and script text, with the text after it kept
            // ([[Specification#Sanitizer, 26 single-construct cases]]) --
            // and a comment is a comment node, which no DOM paints. Showing
            // either as muted source is the one case where the fallback is
            // not merely plain but wrong. (The comment half is the DOM's
            // definition rather than a probe's reading; no case covers it.)
            BlockKind::HtmlBlock { content } if html_block_is_invisible(content) => return None,
            BlockKind::HtmlBlock { content } => match html_images(content) {
                // Obsidian resolves a raw `<img src>` like a wikilink target
                // and renders the run of them as one block, so they go
                // through the same embeds a markdown image does.
                Some(imgs) => {
                    let mut segments = Vec::with_capacity(imgs.len());
                    for img in imgs {
                        let embed = if crate::remote::is_remote(&img.src) {
                            remote_embed(&img.src, img.alt, img.width, img.height)
                        } else {
                            self.embed(&img.src, img.alt, img.width, img.height)
                        };
                        segments.push(Segment::Embed(embed));
                    }
                    RBlock::Paragraph(segments)
                }
                None => self.html_block(content),
            },
            BlockKind::BlockQuote { children } => RBlock::Quote(self.blocks(children, false)),
            BlockKind::Callout {
                callout_type,
                fold,
                title,
                children,
            } => {
                let title = if title.is_empty() {
                    // Shared with the reading view's HTML and with Live
                    // Preview: this was a fourth copy of the derivation, and
                    // the only one that still left `-` in place, so a
                    // `[!bad-type]` callout read "Bad-type" here.
                    RichText {
                        id: self.id(),
                        text: scoria_markdown::callout_default_title(callout_type),
                        ..RichText::default()
                    }
                } else {
                    // The title is block-parsed; this view paints one run of
                    // rich text, so flatten the tree's inlines into it. A
                    // heading or a list written as a title therefore shows its
                    // text without the block styling Obsidian gives it -- see
                    // the callout block in docs/scoria/Specification.md.
                    let flat: Vec<Inline<'_>> = scoria_markdown::inline_runs(title)
                        .into_iter()
                        .flat_map(|run| run.iter().cloned())
                        .collect();
                    self.rich(&flat)
                };
                RBlock::Callout {
                    kind: canonical_callout_type(callout_type),
                    fold: fold.map(|f| f == Fold::Collapsed),
                    title,
                    children: self.blocks(children, false),
                }
            }
            BlockKind::List { kind, tight, items } => RBlock::List {
                tight: *tight,
                items: self.items(kind, items, *tight),
            },
            BlockKind::Table {
                alignments,
                header,
                rows,
            } => RBlock::Table {
                alignments: alignments.clone(),
                header: header.iter().map(|c| self.rich(&c.content)).collect(),
                rows: rows
                    .iter()
                    .map(|r| r.iter().map(|c| self.rich(&c.content)).collect())
                    .collect(),
                spans: std::iter::once(header)
                    .chain(rows.iter())
                    .map(|r| r.iter().map(|c| c.span.start..c.span.end).collect())
                    .collect(),
                html: None,
            },
            BlockKind::Math { content } => RBlock::Math(content.trim_matches('\n').to_string()),
            BlockKind::Comment { .. } | BlockKind::FootnoteDefinition { .. } => return None,
        })
    }

    /// A fence of `language` as the plugin claiming it renders it: the
    /// Markdown it returns built one level down, like an embed's, so its
    /// task boxes are not this note's and its own fences nest only as deep
    /// as embeds do. `None` when no plugin claims the language.
    fn processed(&mut self, language: &str, content: &str) -> Option<RBlock> {
        if self.depth + 1 >= MAX_EMBED_DEPTH {
            return None;
        }
        // The processor sees `\n` endings whatever the file holds, as the
        // code block it replaces is drawn with.
        let body = lf_endings(content);
        let source = body.strip_suffix('\n').unwrap_or(&body);
        Some(
            match self
                .vault
                .process_code(language, source, self.source_path)?
            {
                Ok(markdown) => {
                    let doc = parse(&markdown);
                    let mut next_id = self.next_id;
                    let blocks = build_embedded(
                        self.source_path,
                        &doc,
                        &doc.blocks,
                        self.depth + 1,
                        &mut next_id,
                        self.bases,
                        self.vault,
                        self.opts,
                    );
                    self.next_id = next_id;
                    RBlock::Processed(blocks)
                }
                Err(message) => RBlock::ProcessorError {
                    source: source.to_string(),
                    message,
                },
            },
        )
    }

    fn items(&mut self, kind: &ListKind, items: &[ListItem<'_>], tight: bool) -> Vec<RItem> {
        let mut number = match kind {
            ListKind::Ordered { start, .. } => Some(*start),
            ListKind::Bullet { .. } => None,
        };
        items
            .iter()
            .map(|item| {
                let n = number;
                if let Some(n) = number.as_mut() {
                    *n += 1;
                }
                let marker = item
                    .task_span
                    .filter(|_| self.depth == 0)
                    .map(|s| self.marker_at(s.start));
                RItem {
                    task: item.task,
                    marker,
                    number: n,
                    children: self.blocks(&item.children, tight),
                }
            })
            .collect()
    }

    /// A paragraph's content split into text runs and block-level embeds.
    fn segments(&mut self, content: &[Inline<'_>]) -> Vec<Segment> {
        let mut out = Vec::new();
        let mut acc = RichBuilder::default();
        let is_display_math =
            |inline: &Inline<'_>| matches!(inline.kind, InlineKind::Math { display: true, .. });
        let strict = self.opts.strict_line_breaks;
        for (ix, inline) in content.iter().enumerate() {
            // A picture sharing its line with anything else -- words, or
            // another picture -- flows with the text, as it does inside
            // Obsidian's `<p>`. One alone on its line is the block it was.
            if is_image_syntax(inline) && !alone_on_line(content, ix, strict) {
                if let Some(embed) = self.inline_image(inline) {
                    acc.image(embed);
                    continue;
                }
            }
            match &inline.kind {
                // The space on either side of a display block inside a
                // paragraph is the block's margin, not text to set: an HTML
                // renderer collapses it at the block's edge.
                InlineKind::Text(t)
                    if ix
                        .checked_sub(1)
                        .is_some_and(|p| is_display_math(&content[p]))
                        || content.get(ix + 1).is_some_and(is_display_math) =>
                {
                    let mut t: &str = t;
                    if ix
                        .checked_sub(1)
                        .is_some_and(|p| is_display_math(&content[p]))
                    {
                        t = t.trim_start();
                    }
                    if content.get(ix + 1).is_some_and(is_display_math) {
                        t = t.trim_end();
                    }
                    acc.push(t);
                }
                InlineKind::Wikilink { body, embed: true } => {
                    self.flush(&mut acc, &mut out);
                    let embed = self.wikilink_embed(body);
                    out.push(Segment::Embed(embed));
                }
                // `![alt|200x100](https://...)`: fetched and drawn, the size
                // read off the alt the way a vault image's is. A reference
                // image is fetched the same way (observed).
                InlineKind::Image {
                    destination,
                    kind: LinkKind::Inline | LinkKind::Reference,
                    children,
                    ..
                } if crate::remote::is_remote(destination) => {
                    self.flush(&mut acc, &mut out);
                    let (alt, width, height) = alias_parts(&plain_text(children));
                    out.push(Segment::Embed(remote_embed(
                        destination,
                        alt.unwrap_or_default(),
                        width,
                        height,
                    )));
                }
                InlineKind::Image {
                    destination,
                    kind: LinkKind::Inline,
                    children,
                    ..
                } if !has_scheme(destination) => {
                    self.flush(&mut acc, &mut out);
                    // `![alt|100](pic.png)` sizes the picture the way
                    // `![[pic.png|100]]` does: the alt is read as an alias.
                    let (alt, width, height) = alias_parts(&plain_text(children));
                    let dest = percent_decode(destination).into_owned();
                    let embed = self.embed(&dest, alt.unwrap_or_default(), width, height);
                    out.push(Segment::Embed(embed));
                }
                InlineKind::Math {
                    content,
                    display: true,
                } => {
                    self.flush(&mut acc, &mut out);
                    out.push(Segment::Math(content.to_string()));
                }
                _ => self.inline(inline, &mut acc),
            }
        }
        self.flush(&mut acc, &mut out);
        out
    }

    fn flush(&mut self, acc: &mut RichBuilder, out: &mut Vec<Segment>) {
        let mut text = std::mem::take(acc).finish(self.id());
        // The line break between words and an embed on its own line is the
        // block's edge, not an empty line: `item` over `![[pic.png]]` is
        // Obsidian's `item<br><img>`, the picture on the very next line.
        trim_breaks(&mut text);
        // Whitespace between two embeds would render as an empty line.
        if !text.text.trim().is_empty() {
            out.push(Segment::Text(text));
        }
    }

    fn rich(&mut self, content: &[Inline<'_>]) -> RichText {
        let mut acc = RichBuilder::default();
        for inline in content {
            self.inline(inline, &mut acc);
        }
        acc.finish(self.id())
    }

    /// Rich text from a run of raw HTML: the tags go through the same
    /// overlay inline HTML takes, the text between them has its entities
    /// decoded and its newlines read as spaces.
    fn rich_html(&mut self, html: &str) -> RichText {
        let id = self.id();
        rich_from_html(html, id)
    }

    /// A raw HTML block that is not a run of images: a `<pre>` as a wrapped
    /// code block, a `<details>` as a fold, a container (`<div>`, `<p>`,
    /// `<center>`, ...) as a paragraph of its content, and everything else
    /// as the muted source it was ([[Specification#Observed raw HTML behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
    fn html_block(&mut self, content: &str) -> RBlock {
        match classify_html_block(content) {
            HtmlBlockKind::Pre { text, code } => RBlock::Code {
                id: self.id(),
                language: None,
                copy: text.clone(),
                text,
                wrap: true,
                copyable: code,
            },
            HtmlBlockKind::Details {
                open,
                summary,
                body,
            } => {
                let summary = self.rich_html(&summary);
                let body = if body.trim().is_empty() {
                    Vec::new()
                } else {
                    let rich = self.rich_html(&body);
                    vec![RBlock::Paragraph(vec![Segment::Text(rich)])]
                };
                RBlock::Details {
                    id: summary.id,
                    open,
                    summary,
                    body,
                }
            }
            HtmlBlockKind::Container(inner) => {
                let rich = self.rich_html(&inner);
                RBlock::Paragraph(vec![Segment::Text(rich)])
            }
            HtmlBlockKind::Table(table) => self.html_table(table),
            HtmlBlockKind::Source => RBlock::Html(content.trim_end().to_string()),
        }
    }

    /// A raw `<table>` drawn as the table a Markdown one is: Obsidian gives
    /// both the same `div.el-table` and the same cell styles (probe of
    /// 2026-11-04). A `<th>` cell in a body row is bold, the header's
    /// weight; ragged rows are padded to the widest; the table has no
    /// cell spans, so Live Preview never edits it in place -- it is not a
    /// widget there at all.
    fn html_table(&mut self, table: HtmlTable) -> RBlock {
        let places = place_cells(&table);
        let spanned = places
            .iter()
            .flatten()
            .any(|p| p.colspan != 1 || p.rowspan != 1);
        let columns = if spanned {
            0
        } else {
            table
                .header
                .len()
                .max(table.rows.iter().map(Vec::len).max().unwrap_or(0))
        };
        let caption = table.caption.as_ref().map(|(html, _)| self.rich_html(html));
        let caption_bottom = table.caption.as_ref().is_some_and(|(_, b)| *b);
        let mut row_of = |cells: &[HtmlCell]| -> Vec<RichText> {
            let mut row: Vec<RichText> = cells
                .iter()
                .map(|c| {
                    let mut rich = self.rich_html(&c.html);
                    if c.head {
                        let len = rich.text.len();
                        rich.runs = embolden(std::mem::take(&mut rich.runs), len);
                    }
                    rich
                })
                .collect();
            while row.len() < columns {
                let id = self.id();
                row.push(RichText {
                    id,
                    ..RichText::default()
                });
            }
            row
        };
        let header = if table.header.is_empty() {
            Vec::new()
        } else {
            row_of(&table.header)
        };
        let rows: Vec<Vec<RichText>> = table.rows.iter().map(|r| row_of(r)).collect();
        let grid_columns = places
            .iter()
            .flatten()
            .map(|p| p.col + p.colspan)
            .max()
            .unwrap_or(0);
        let mut alignments = table.alignments;
        alignments.resize(columns.max(grid_columns), Alignment::None);
        let html = (spanned || caption.is_some()).then(|| {
            Box::new(HtmlTableExtras {
                caption,
                caption_bottom,
                places: if spanned { places } else { Vec::new() },
                columns: grid_columns,
            })
        });
        RBlock::Table {
            alignments,
            header,
            rows,
            spans: Vec::new(),
            html,
        }
    }

    fn inline(&mut self, inline: &Inline<'_>, acc: &mut RichBuilder) {
        // A picture in a heading, a table cell, a callout's title or a
        // link's text is drawn there, in the line, as Obsidian draws it.
        if is_image_syntax(inline) {
            if let Some(embed) = self.inline_image(inline) {
                acc.image(embed);
                return;
            }
        }
        match &inline.kind {
            InlineKind::Text(t) => acc.push(t),
            InlineKind::SoftBreak if self.opts.strict_line_breaks => acc.push(" "),
            InlineKind::SoftBreak | InlineKind::HardBreak => acc.push("\n"),
            InlineKind::Code(c) => acc.styled(|s| s.code = true, |a| a.push(c)),
            InlineKind::Html(h) => acc.html(h),
            InlineKind::Emphasis(c) => self.wrap(acc, c, |s| s.italic = true),
            InlineKind::Strong(c) => self.wrap(acc, c, |s| s.bold = true),
            InlineKind::Strikethrough(c) => self.wrap(acc, c, |s| s.strike = true),
            InlineKind::Highlight { color, children } => {
                let saved = acc.style;
                acc.style.highlight = true;
                acc.style.highlight_color = *color;
                for c in children {
                    self.inline(c, acc);
                }
                acc.style = saved;
            }
            InlineKind::Link {
                destination,
                kind,
                children,
                ..
            } => {
                let internal = matches!(kind, LinkKind::Inline | LinkKind::Reference)
                    && scoria_markdown::html::is_vault_destination(destination);
                let target = if internal {
                    LinkTarget::Internal(percent_decode(destination).into_owned())
                } else {
                    LinkTarget::External(destination.to_string())
                };
                let start = acc.len();
                if *kind == LinkKind::Autolink {
                    let shown = plain_text(children);
                    let shown = shown.strip_prefix("mailto:").unwrap_or(&shown).to_string();
                    acc.styled(|s| s.link = true, |a| a.push(&shown));
                    acc.link(start, target);
                } else {
                    // The same rule the HTML renderer follows: Obsidian ends a
                    // link at the first child that is a link of its own, and
                    // what comes after that child is not part of it. Without
                    // this the trailing text of `[md [[Links]] link](url)`
                    // would still be clickable through to the outer link.
                    let split = children
                        .iter()
                        .position(scoria_markdown::html::renders_as_anchor);
                    let head = split.unwrap_or(children.len());
                    self.wrap(acc, &children[..head], |s| s.link = true);
                    // A picture that is drawn as its address is a link on
                    // its own only, not inside another: one click opened both.
                    acc.links.retain(|(range, _)| range.start < start);
                    acc.link(start, target);
                    if let Some(at) = split {
                        for child in &children[at..] {
                            self.inline(child, acc);
                        }
                    }
                }
            }
            // `![](Note.md)` is the note embedded, as `![[Note]]` is.
            InlineKind::Image {
                destination,
                kind: LinkKind::Inline,
                children,
                ..
            } if !has_scheme(destination) => {
                let (alt, width, height) = alias_parts(&plain_text(children));
                let dest = percent_decode(destination).into_owned();
                let embed = self.embed(&dest, alt.unwrap_or_default(), width, height);
                acc.image(embed);
            }
            InlineKind::Image {
                destination,
                children,
                ..
            } => {
                // An image no picture is drawn for -- a reference to a vault
                // path, a `data:` or `file:` URL -- is the link it names.
                let start = acc.len();
                let alt = plain_text(children);
                let shown = if alt.is_empty() {
                    destination.to_string()
                } else {
                    alt
                };
                acc.styled(|s| s.link = true, |a| a.push(&shown));
                acc.link(start, LinkTarget::External(destination.to_string()));
            }
            // An embed that is not a picture reaches this walk where a
            // paragraph did not take it as a segment of its own: a heading,
            // a table cell, a callout's title, or inside emphasis. Obsidian
            // draws the note (or the box of a note not yet created) there
            // too, as a block between the words before it and the words
            // after ([[Specification#Note embeds in headings, cells, callout titles and beside text, Obsidian 1.15.1]]).
            // It is kept as a picture is, at a placeholder in the text, and
            // built as any embed is: the same depth limit, the same box for
            // a target that is not there.
            InlineKind::Wikilink { body, embed: true } => {
                let embed = self.wikilink_embed(body);
                acc.image(embed);
            }
            InlineKind::Wikilink { body, embed } => {
                let link = scoria_markdown::parse_linktext(body);
                let target = scoria_markdown::link_target(body).to_string();
                let shown = match link.alias {
                    // `![[pic.png|200]]`: the size hint is not display text.
                    Some(a) if *embed => {
                        alias_parts(a).0.unwrap_or_else(|| wikilink_display(&link))
                    }
                    Some(a) => a.to_string(),
                    None => wikilink_display(&link),
                };
                let start = acc.len();
                acc.styled(|s| s.link = true, |a| a.push(&shown));
                acc.link(start, LinkTarget::Internal(target));
            }
            InlineKind::Tag(name) => {
                let start = acc.len();
                acc.styled(
                    |s| s.tag = true,
                    |a| {
                        a.push("#");
                        a.push(name);
                    },
                );
                acc.link(start, LinkTarget::Tag(name.to_string()));
            }
            InlineKind::Math { content, .. } => {
                acc.styled(|s| s.math = true, |a| a.push(content));
            }
            InlineKind::Comment(_) => {}
            InlineKind::FootnoteReference(label) => {
                if self
                    .footnotes
                    .definitions
                    .iter()
                    .any(|l| l == label.as_ref())
                {
                    let n = self.footnote_number(label);
                    self.footnote_ref(acc, n);
                } else {
                    acc.push(label);
                }
            }
            InlineKind::InlineFootnote(children) => {
                let label = format!("inline-{}", self.footnotes.inline.len() + 1);
                let body = self.rich(children);
                self.footnotes.inline.push((label.clone(), body));
                let n = self.footnote_number(&label);
                self.footnote_ref(acc, n);
            }
        }
    }

    fn wrap(&mut self, acc: &mut RichBuilder, children: &[Inline<'_>], f: fn(&mut InlineStyle)) {
        let saved = acc.style;
        f(&mut acc.style);
        for c in children {
            self.inline(c, acc);
        }
        acc.style = saved;
    }

    fn footnote_number(&mut self, label: &str) -> usize {
        if let Some(i) = self.footnotes.numbers.iter().position(|l| l == label) {
            return i + 1;
        }
        self.footnotes.numbers.push(label.to_string());
        self.footnotes.numbers.len()
    }

    fn footnote_ref(&mut self, acc: &mut RichBuilder, n: usize) {
        let start = acc.len();
        acc.styled(|s| s.footnote = true, |a| a.push(&format!("[{n}]")));
        acc.link(start, LinkTarget::Footnote(n));
    }

    /// The Footnotes section, and where in the note each definition is
    /// written. A click on a reference reveals that offset, which is the
    /// definition's line in an editing mode and the Footnotes block in
    /// reading.
    fn footnote_section(&mut self, doc: &Document<'_>) -> Option<(RBlock, Vec<usize>)> {
        if self.footnotes.numbers.is_empty() {
            return None;
        }
        let labels = self.footnotes.numbers.clone();
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            let n = i + 1;
            let mut at = None;
            let body =
                if let Some((_, text)) = self.footnotes.inline.iter().find(|(l, _)| l == label) {
                    vec![RBlock::Paragraph(vec![Segment::Text(text.clone())])]
                } else {
                    let mut found = None;
                    scoria_markdown::walk_blocks(&doc.blocks, &mut |b| {
                        if found.is_none() {
                            if let BlockKind::FootnoteDefinition { label: l, children } = &b.kind {
                                if l == label {
                                    found = Some(children);
                                    at = Some(b.span.start);
                                }
                            }
                        }
                    });
                    match found {
                        Some(children) => self.blocks(children, false),
                        None => Vec::new(),
                    }
                };
            // An inline footnote is written where it is referenced, and a
            // label nothing defines has nowhere else to point either.
            offsets.push(at.unwrap_or(0));
            out.push((n, body));
        }
        Some((RBlock::Footnotes(out), offsets))
    }

    // ----- embeds --------------------------------------------------------------

    /// The picture an `![[…]]` or `![…](…)` names, built as a block embed
    /// of it would be and sized from the file's header, when it is one that
    /// flows with text ([`Embed::is_inline_image`]): a vault image, a remote
    /// one, or a missing image. `None` for anything else, which is not
    /// resolved any further here -- a note embed would be built whole for
    /// nothing -- and for a reference image of a vault path, which Obsidian
    /// leaves an unresolved `<img>` (the corpus's `![ref image][ref]`).
    fn inline_image(&mut self, inline: &Inline<'_>) -> Option<Embed> {
        let (link, alt, width, height) = match &inline.kind {
            InlineKind::Wikilink { body, embed: true } => {
                let parsed = scoria_markdown::parse_linktext(body);
                let (alt, width, height) = alias_parts(parsed.alias.unwrap_or(""));
                (
                    scoria_markdown::link_target(body).to_string(),
                    alt.unwrap_or_else(|| wikilink_display(&parsed)),
                    width,
                    height,
                )
            }
            InlineKind::Image {
                destination,
                kind,
                children,
                ..
            } => {
                let (alt, width, height) = alias_parts(&plain_text(children));
                let alt = alt.unwrap_or_default();
                if crate::remote::is_remote(destination)
                    && matches!(kind, LinkKind::Inline | LinkKind::Reference)
                {
                    return Some(remote_embed(destination, alt, width, height));
                }
                if *kind != LinkKind::Inline || has_scheme(destination) {
                    return None;
                }
                (percent_decode(destination).into_owned(), alt, width, height)
            }
            _ => return None,
        };
        let resolved = self.vault.resolve(&link, self.source_path);
        let named = resolved
            .as_deref()
            .unwrap_or(scoria_markdown::parse_linktext(&link).path);
        if FileKind::from_path(named) != FileKind::Image {
            return None;
        }
        let mut embed = self.embed(&link, alt, width, height);
        if let (EmbedKind::Image(_), Some(path)) = (&embed.kind, resolved.as_deref()) {
            embed.natural = self
                .vault
                .image_size(path)
                .map(|(w, h)| (w as f32, h as f32));
        }
        Some(embed).filter(Embed::is_inline_image)
    }

    fn wikilink_embed(&mut self, body: &str) -> Embed {
        let link = scoria_markdown::parse_linktext(body);
        let target = scoria_markdown::link_target(body);
        let (alt, width, height) = alias_parts(link.alias.unwrap_or(""));
        let alt = alt.unwrap_or_else(|| wikilink_display(&link));
        self.embed(target, alt, width, height)
    }

    fn embed(&mut self, link: &str, alt: String, width: Option<f32>, height: Option<f32>) -> Embed {
        let parsed = scoria_markdown::parse_linktext(link);
        let resolved = self.vault.resolve(link, self.source_path);
        let kind = match resolved {
            None => EmbedKind::Missing,
            Some(path) => match FileKind::from_path(&path) {
                FileKind::Image => EmbedKind::Image(self.vault.absolute(&path)),
                FileKind::Markdown => {
                    if self.depth + 1 >= MAX_EMBED_DEPTH {
                        EmbedKind::TooDeep
                    } else {
                        self.note_embed(&path, parsed.subpath.as_ref(), &wikilink_display(&parsed))
                    }
                }
                // A base nests no further: its rows are files, and a note
                // inside one is a row rather than an embed, so the depth
                // guard above has nothing to count here — and a note that
                // embeds a base listing that same note still terminates,
                // because a row is cells rather than another model. The
                // subpath is the view to show, `![[x.base#Cards]]`, which the
                // link parser reads as a heading.
                FileKind::Base if self.opts.bases_disabled => {
                    EmbedKind::Unsupported(FileKind::Base)
                }
                FileKind::Base => {
                    let view = match parsed.subpath.as_ref() {
                        Some(scoria_markdown::Subpath::Headings(names)) => {
                            names.first().map(|n| n.to_string())
                        }
                        _ => None,
                    };
                    match self.bases.resolve(&path, view.as_deref(), self.vault) {
                        Some(base) => EmbedKind::Base(base),
                        None => EmbedKind::Missing,
                    }
                }
                // A PDF is resolved and nothing more: the file is parsed by
                // the document cache when the embed is drawn, off the UI
                // thread. The subpath (`#page=3&height=400`) is the link's
                // own, not a heading, so it is read from the raw link text.
                FileKind::Pdf => {
                    let id = self.next_id;
                    self.next_id += 1;
                    EmbedKind::Pdf(crate::pdf::embed::PdfEmbed::new(
                        id,
                        path.clone(),
                        self.vault.absolute(&path),
                        link,
                        height,
                    ))
                }
                // A canvas is drawn as its minimap, which needs nothing but
                // the file's cards and edges: read and reduced here, as a
                // note embed is read here. It nests no further.
                FileKind::Canvas if self.opts.canvas_disabled => {
                    EmbedKind::Unsupported(FileKind::Canvas)
                }
                FileKind::Canvas => EmbedKind::Canvas(crate::canvas::minimap::CanvasEmbed::new(
                    &path,
                    self.vault.read(&path).as_deref(),
                )),
                FileKind::Audio | FileKind::Video => {
                    let id = self.next_id;
                    self.next_id += 1;
                    let media = crate::media::MediaEmbed {
                        id,
                        path: path.clone(),
                        absolute: self.vault.absolute(&path),
                        owner: self.source_path.to_string(),
                        nth: self.bases.media_nth(&path),
                    };
                    if FileKind::from_path(&path) == FileKind::Audio {
                        EmbedKind::Audio(media)
                    } else {
                        EmbedKind::Video(media)
                    }
                }
                other => EmbedKind::Unsupported(other),
            },
        };
        Embed {
            kind,
            link: link.to_string(),
            alt,
            width,
            height,
            natural: None,
        }
    }

    fn note_embed(&mut self, path: &str, subpath: Option<&Subpath<'_>>, title: &str) -> EmbedKind {
        let Some(text) = self.vault.read(path) else {
            return EmbedKind::Missing;
        };
        let doc = parse(&text);
        let selected: Vec<Block<'_>> = match subpath {
            None => doc
                .blocks
                .iter()
                .filter(|b| !matches!(b.kind, BlockKind::Yaml { .. }))
                .cloned()
                .collect(),
            Some(Subpath::Headings(names)) => match section(&doc.blocks, names) {
                Some(s) => s.to_vec(),
                None => return EmbedKind::Missing,
            },
            Some(Subpath::Block(id)) => match block_by_id(&doc.blocks, id) {
                Some(b) => vec![b.clone()],
                None => return EmbedKind::Missing,
            },
        };
        let mut next_id = self.next_id;
        let blocks = build_embedded(
            path,
            &doc,
            &selected,
            self.depth + 1,
            &mut next_id,
            self.bases,
            self.vault,
            self.opts,
        );
        self.next_id = next_id;
        let title = if title.is_empty() {
            path.trim_end_matches(".md").to_string()
        } else {
            title.to_string()
        };
        EmbedKind::Note {
            path: path.to_string(),
            title,
            blocks,
        }
    }
}

/// Rich text from a run of raw HTML, the tags through the inline overlay and
/// the text between them entity-decoded with its whitespace collapsed.
/// Markdown between the tags stays literal, which is what both a raw block
/// and Live Preview's inline widget show.
fn rich_from_html(html: &str, id: usize) -> RichText {
    rich_from_html_with(RichBuilder::default(), html, id)
}

fn rich_from_html_with(mut acc: RichBuilder, html: &str, id: usize) -> RichText {
    let mut rest = html.trim();
    while !rest.is_empty() {
        // A `<script>` or `<style>` holds raw text, which only its own
        // closer ends: `a<b` inside one is not a tag.
        if let Some(name) = acc.dropping {
            match find_ignore_ascii_case(rest, &format!("</{name}")) {
                Some(at) => {
                    rest = &rest[at..];
                    let end = rest.find('>').map(|i| i + 1).unwrap_or(rest.len());
                    acc.html(&rest[..end]);
                    rest = &rest[end..];
                    continue;
                }
                None => break,
            }
        }
        match rest.find('<') {
            Some(0) => {
                let end = rest.find('>').map(|i| i + 1).unwrap_or(rest.len());
                acc.html(&rest[..end]);
                rest = &rest[end..];
            }
            Some(at) => {
                acc.push(&html_text(&rest[..at]));
                rest = &rest[at..];
            }
            None => {
                acc.push(&html_text(rest));
                rest = "";
            }
        }
    }
    acc.finish(id)
}

/// What Live Preview draws in place of one inline HTML element (`<b>x</b>`,
/// opener to matching closer) while no cursor touches it: the element
/// rendered, its content literal -- `<b>**md**</b>` shows `**md**` in bold,
/// where the reading view parses it (probe of 2026-11-04,
/// [[Specification#Inline HTML in Live Preview]]). `None` keeps the source:
/// an element that renders nothing (`<script>`), carries a tag the overlay
/// cannot draw, or breaks the line (`<br>`), since one display line cannot
/// hold a second row.
///
/// The widget sits outside `.markdown-rendered`, so an HTML `<code>` in it
/// gets Chromium's own style and not inline code's: `monospace` at the
/// line's size with no box, as `<samp>` does (16 px where the reading
/// view's is 14 px on the code background, probe of 2026-11-15). `<kbd>`
/// is themed in both.
///
/// The widget keeps the pre-sanitizer handling of a tag outside the
/// subset -- muted, so `<foo>x</foo>` and `<script>` stay source here --
/// while the reading view drops or unwraps it: Live Preview's own
/// handling is left to its own change.
pub fn html_inline_widget(element: &str) -> Option<RichText> {
    let acc = RichBuilder {
        keep_unknown: true,
        ..RichBuilder::default()
    };
    let mut rich = rich_from_html_with(acc, element, 0);
    let drawable = !rich.text.trim().is_empty()
        && !rich.text.contains('\n')
        && !rich.runs.iter().any(|(_, s)| s.html);
    for (_, s) in &mut rich.runs {
        if s.html_code {
            s.code = false;
            s.html_code = false;
            s.mono = true;
        }
    }
    drawable.then_some(rich)
}

/// Accumulates text with a style stack into one [`RichText`].
#[derive(Default)]
struct RichBuilder {
    text: String,
    /// The style the Markdown nesting gives the next text; `wrap` and
    /// `styled` save and restore it around their children.
    style: InlineStyle,
    /// The raw HTML tags open at this point, innermost last. Kept apart from
    /// `style` because a tag's extent is not a Markdown node's: `*a <b>b*
    /// c</b>` closes the emphasis before the bold, and the overlay keeps
    /// each from restoring over the other.
    html: Vec<HtmlOpen>,
    /// Inside an element the sanitizer takes out with its content
    /// (`<script>`, `<style>`): its lowercase name, whose closer ends it.
    /// Nothing is set until then -- text, links, images -- and an element
    /// never closed runs to the end of the text.
    dropping: Option<&'static str>,
    /// Live Preview's widget: a tag outside the subset keeps its muted
    /// source instead of going through the sanitizer's drop or unwrap.
    keep_unknown: bool,
    runs: Vec<(Range<usize>, InlineStyle)>,
    links: Vec<(Range<usize>, LinkTarget)>,
    images: Vec<(Range<usize>, Embed)>,
}

/// What Obsidian's sanitizer does with an inline tag the overlay does not
/// draw ([[Specification#Sanitizer, 26 single-construct cases]], the
/// 2026-10-25 pass's table of which tags survive, and the 2026-11-04
/// reading view of `Unknown <foo>foo tag</foo> and <script>x</script> end`,
/// which rendered `Unknown foo tag and  end`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sanitized {
    /// `<script>`, `<style>`: the element and everything in it removed.
    Drop(&'static str),
    /// An unknown element (`<foo>`, `<not an autolink>`), `<object>`, and
    /// the void `<embed>`, `<link>` and `<meta>`: the tags removed, the
    /// content kept.
    Unwrap,
    /// A real HTML element the sanitizer keeps but the overlay cannot
    /// draw (`<iframe>`, `<input>`, `<q>`, ...), or a construct no probe
    /// has covered (a custom element's hyphenated name): muted source.
    Source,
}

/// Every element name the HTML standard defines, current and obsolete,
/// that [`HtmlTag`] does not map. Anything outside it and outside
/// `HtmlTag` is an unknown element, which the sanitizer unwraps.
const KNOWN_HTML_ELEMENTS: &[&str] = &[
    "abbr",
    "acronym",
    "address",
    "applet",
    "area",
    "aside",
    "audio",
    "base",
    "basefont",
    "bdi",
    "bdo",
    "bgsound",
    "blink",
    "blockquote",
    "body",
    "button",
    "canvas",
    "caption",
    "cite",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "details",
    "dfn",
    "dialog",
    "dir",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "iframe",
    "image",
    "img",
    "input",
    "isindex",
    "keygen",
    "label",
    "legend",
    "li",
    "listing",
    "main",
    "map",
    "marquee",
    "math",
    "menu",
    "menuitem",
    "meter",
    "multicol",
    "nav",
    "nextid",
    "nobr",
    "noembed",
    "noframes",
    "noscript",
    "ol",
    "optgroup",
    "option",
    "output",
    "param",
    "picture",
    "plaintext",
    "pre",
    "progress",
    "q",
    "rb",
    "rp",
    "rt",
    "rtc",
    "ruby",
    "search",
    "select",
    "slot",
    "source",
    "spacer",
    "summary",
    "svg",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "ul",
    "video",
    "wbr",
    "xmp",
];

impl Sanitized {
    /// The fate of a tag `HtmlTag::from_name` does not map.
    fn of(name: &str) -> Sanitized {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "script" => Sanitized::Drop("script"),
            "style" => Sanitized::Drop("style"),
            "object" | "embed" | "link" | "meta" => Sanitized::Unwrap,
            n if n.contains('-') => Sanitized::Source,
            n if KNOWN_HTML_ELEMENTS.contains(&n) => Sanitized::Source,
            _ => Sanitized::Unwrap,
        }
    }
}

/// One open raw HTML tag.
struct HtmlOpen {
    name: HtmlTag,
    /// What the tag's `style` attribute (or `<font color>`) lays over it.
    css: InlineCss,
    /// For `<a href>`: where its text started and what it points at,
    /// recorded as a link when the tag closes.
    link: Option<(usize, LinkTarget)>,
}

/// The inline HTML tags the reading model maps onto its own styles: the
/// part of the raw-HTML subset the spec records Obsidian keeping that a
/// flat `RichText` can carry. Anything else goes by [`Sanitized`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HtmlTag {
    Bold,
    Italic,
    Strike,
    Highlight,
    Underline,
    Kbd,
    Sup,
    Sub,
    Small,
    Big,
    /// `<code>` written as HTML: inline code's look at `--code-size`
    /// (probe of 2026-11-15).
    Code,
    /// `<samp>` and `<tt>`: Chromium's `font-family: monospace` and no
    /// more, which Obsidian's sheet leaves alone; `<var>`: Chromium's
    /// `font-style: italic` (the same probe's computed styles).
    Samp,
    Tt,
    Var,
    Anchor,
    /// `<span>`, `<div>`, `<font>`, ...: dropped, content kept.
    Transparent,
}

impl HtmlTag {
    fn from_name(name: &str) -> Option<HtmlTag> {
        Some(match name.to_ascii_lowercase().as_str() {
            "b" | "strong" => HtmlTag::Bold,
            "i" | "em" => HtmlTag::Italic,
            "s" | "del" | "strike" => HtmlTag::Strike,
            "mark" => HtmlTag::Highlight,
            "u" => HtmlTag::Underline,
            "kbd" => HtmlTag::Kbd,
            "sup" => HtmlTag::Sup,
            "sub" => HtmlTag::Sub,
            "small" => HtmlTag::Small,
            "big" => HtmlTag::Big,
            "code" => HtmlTag::Code,
            "samp" => HtmlTag::Samp,
            "tt" => HtmlTag::Tt,
            "var" => HtmlTag::Var,
            "a" => HtmlTag::Anchor,
            "span" | "div" | "font" | "center" | "p" | "section" | "article" | "ins" => {
                HtmlTag::Transparent
            }
            _ => return None,
        })
    }

    fn apply(self, s: &mut InlineStyle) {
        match self {
            HtmlTag::Bold => s.bold = true,
            HtmlTag::Italic => s.italic = true,
            HtmlTag::Strike => s.strike = true,
            HtmlTag::Highlight => s.highlight = true,
            HtmlTag::Underline => s.underline = true,
            HtmlTag::Kbd => s.kbd = true,
            HtmlTag::Sup => s.sup = true,
            HtmlTag::Sub => s.sub = true,
            HtmlTag::Small => s.small = true,
            HtmlTag::Big => s.big = true,
            HtmlTag::Code => {
                s.code = true;
                s.html_code = true;
            }
            HtmlTag::Samp | HtmlTag::Tt => s.mono = true,
            HtmlTag::Var => s.italic = true,
            // The link style belongs to an anchor with somewhere to go, so
            // `open_tag` sets it on the entry instead.
            HtmlTag::Anchor | HtmlTag::Transparent => {}
        }
    }
}

/// The part of an inline `style` attribute the reading model draws: the
/// text colour, the background, the weight, the slant and the line
/// (`text-decoration`), which map onto a text run's own style. Every other
/// property -- a size, a font, a box, `display` -- is dropped. A colour
/// that names a custom property is kept as written and read against the
/// theme when it is painted ([`CssColor::Var`]). `<font color>` is the
/// same colour by another spelling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct InlineCss {
    color: Option<CssColor>,
    background: Option<CssColor>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
}

impl InlineCss {
    fn from_attrs(attrs: &str, font: bool) -> InlineCss {
        let mut css = InlineCss::default();
        let Some(attrs) = html_attrs(attrs) else {
            return css;
        };
        for (name, value) in attrs {
            match name.as_str() {
                "style" => css.declarations(&value),
                // HTML's legacy colour attribute, which reads no `var()`.
                "color" if font => {
                    if let Some(c @ CssColor::Rgba(_)) = css_color(&value) {
                        css.color = Some(c);
                    }
                }
                _ => {}
            }
        }
        css
    }

    /// `prop: value; …`, later declarations winning, as in CSS.
    fn declarations(&mut self, style: &str) {
        for decl in style.split(';') {
            let Some((prop, value)) = decl.split_once(':') else {
                continue;
            };
            let prop = prop.trim().to_ascii_lowercase();
            // A custom property's name keeps its case (`--Accent` is not
            // `--accent`), so a colour is read as written.
            let raw = value.trim().trim_end_matches("!important").trim();
            let value = raw.to_ascii_lowercase();
            match prop.as_str() {
                "color" => {
                    if let Some(c) = css_color(raw) {
                        self.color = Some(c);
                    }
                }
                // The shorthand's colour, when it is the whole value.
                "background-color" | "background" => {
                    if let Some(c) = css_color(raw) {
                        self.background = Some(c);
                    }
                }
                "font-weight" => {
                    self.bold = match value.as_str() {
                        "bold" | "bolder" => Some(true),
                        "normal" | "lighter" => Some(false),
                        n => n.parse::<u32>().ok().map(|w| w >= 600),
                    }
                    .or(self.bold);
                }
                "font-style" => {
                    self.italic = match value.as_str() {
                        "italic" | "oblique" => Some(true),
                        "normal" => Some(false),
                        _ => self.italic,
                    };
                }
                "text-decoration" | "text-decoration-line" => {
                    let words: Vec<&str> = value.split_whitespace().collect();
                    if words.contains(&"none") {
                        self.underline = Some(false);
                        self.strike = Some(false);
                    } else {
                        if words.contains(&"underline") {
                            self.underline = Some(true);
                        }
                        if words.contains(&"line-through") {
                            self.strike = Some(true);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn apply(&self, s: &mut InlineStyle) {
        if let Some(c) = self.color {
            s.color = Some(c);
        }
        if let Some(c) = self.background {
            s.background = Some(c);
        }
        if let Some(b) = self.bold {
            s.bold = b;
        }
        if let Some(i) = self.italic {
            s.italic = i;
        }
        if let Some(u) = self.underline {
            s.underline = u;
        }
        if let Some(x) = self.strike {
            s.strike = x;
        }
    }
}

/// A CSS colour value: a hex literal, a named colour, `rgb()`/`rgba()`/
/// `hsl()`/`hsla()`, read by the theme loader's own value grammar, or a
/// value naming a custom property, kept for the theme to answer when the
/// run is painted. `None` for anything else (`currentcolor`, a gradient).
fn css_color(value: &str) -> Option<CssColor> {
    use crate::theme::value::Table;
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.to_ascii_lowercase().contains("var(") {
        return Some(CssColor::Var(intern(value)));
    }
    color_against(value, &Table::new()).map(CssColor::Rgba)
}

/// `value` as `0xRRGGBBAA`, its `var()`s read from `vars`.
fn color_against(value: &str, vars: &crate::theme::value::Table) -> Option<u32> {
    use crate::theme::value::{parse, Value};
    match vars.resolve(&parse(value)) {
        Value::Color(c) => {
            let rgba = gpui::Rgba::from(c);
            let byte = |v: f32| ((v.clamp(0., 1.) * 255.).round() as u32) & 0xff;
            Some(byte(rgba.r) << 24 | byte(rgba.g) << 16 | byte(rgba.b) << 8 | byte(rgba.a))
        }
        _ => None,
    }
}

/// One `&'static` copy of each distinct `var()` colour a note has written,
/// for [`CssColor::Var`]. The set only grows, by the colours typed into
/// `style` attributes over a session, which is a handful.
fn intern(value: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut seen = SEEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(v) = seen.get(value) {
        return v;
    }
    let v: &'static str = Box::leak(value.to_string().into_boxed_str());
    seen.insert(v);
    v
}

/// One inline HTML token as the parser hands it over: a whole tag, or a
/// comment, declaration or CDATA section.
enum HtmlToken<'a> {
    Open {
        name: &'a str,
        attrs: &'a str,
    },
    Close(&'a str),
    /// `<!-- -->`, `<!DOCTYPE>`, `<![CDATA[ ]]>`, `<?php ?>`: nothing shown.
    Comment,
}

fn html_token(raw: &str) -> Option<HtmlToken<'_>> {
    let inner = raw.strip_prefix('<')?.strip_suffix('>')?;
    if inner.starts_with(['!', '?']) {
        return Some(HtmlToken::Comment);
    }
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    // CommonMark's tag name: a letter, then letters, digits and `-`.
    let name_len = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if name_len == 0 || !rest.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let (name, attrs) = rest.split_at(name_len);
    Some(if closing {
        HtmlToken::Close(name)
    } else {
        HtmlToken::Open {
            name,
            attrs: attrs.trim().trim_end_matches('/'),
        }
    })
}

impl RichBuilder {
    fn len(&self) -> usize {
        self.text.len()
    }

    /// The style the next text takes: the Markdown style with every open
    /// HTML tag laid over it.
    fn effective(&self) -> InlineStyle {
        let mut s = self.style;
        for open in &self.html {
            open.name.apply(&mut s);
            open.css.apply(&mut s);
            if open.link.is_some() {
                s.link = true;
            }
        }
        s
    }

    fn push(&mut self, s: &str) {
        if s.is_empty() || self.dropping.is_some() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        let end = self.text.len();
        let style = self.effective();
        if style.is_plain() {
            return;
        }
        if let Some((range, last)) = self.runs.last_mut() {
            if *last == style && range.end == start {
                range.end = end;
                return;
            }
        }
        self.runs.push((start..end, style));
    }

    /// One inline HTML token. The tags the model understands become style,
    /// a break or a link; a comment vanishes; a closer with nothing open to
    /// close is ignored; and a tag outside the subset goes the way the
    /// sanitizer sends it ([`Sanitized`]): a `<script>` or `<style>` taken
    /// out with its content, an unknown element unwrapped, and a real
    /// element the overlay cannot draw left as muted source.
    fn html(&mut self, raw: &str) {
        if let Some(dropping) = self.dropping {
            // Raw text: only the element's own closer ends it.
            if let Some(HtmlToken::Close(name)) = html_token(raw) {
                if name.eq_ignore_ascii_case(dropping) {
                    self.dropping = None;
                }
            }
            return;
        }
        let muted = |a: &mut RichBuilder| a.styled(|s| s.html = true, |a| a.push(raw));
        match html_token(raw) {
            Some(HtmlToken::Comment) => {}
            Some(HtmlToken::Open { name, .. }) if name.eq_ignore_ascii_case("br") => {
                self.push("\n")
            }
            Some(HtmlToken::Open { name, attrs }) => match HtmlTag::from_name(name) {
                Some(tag) => self.open_tag(tag, attrs, name.eq_ignore_ascii_case("font")),
                None => match self.fate(name) {
                    Sanitized::Drop(element) => self.dropping = Some(element),
                    Sanitized::Unwrap => {}
                    Sanitized::Source => muted(self),
                },
            },
            Some(HtmlToken::Close(name)) => match HtmlTag::from_name(name) {
                Some(tag) => self.close_tag(tag),
                // A stray `</script>` or `</foo>` has nothing to end.
                None => match self.fate(name) {
                    Sanitized::Drop(_) | Sanitized::Unwrap => {}
                    Sanitized::Source => muted(self),
                },
            },
            None => muted(self),
        }
    }

    /// What becomes of a tag outside the subset: the sanitizer's verdict,
    /// or muted source for Live Preview's widget.
    fn fate(&self, name: &str) -> Sanitized {
        if self.keep_unknown {
            Sanitized::Source
        } else {
            Sanitized::of(name)
        }
    }

    fn open_tag(&mut self, name: HtmlTag, attrs: &str, font: bool) {
        let mut link = None;
        if name == HtmlTag::Anchor {
            // Obsidian keeps a raw anchor's href as written -- no vault
            // resolution, so even `href="Note.md"` is external -- and drops
            // a `javascript:` one altogether, leaving plain text.
            let href = html_attrs(attrs)
                .into_iter()
                .flatten()
                .find(|(n, _)| n == "href")
                .map(|(_, v)| v)
                .filter(|v| {
                    !v.is_empty()
                        && !v
                            .trim_start()
                            .to_ascii_lowercase()
                            .starts_with("javascript:")
                });
            link = href.map(|href| (self.text.len(), LinkTarget::External(href)));
        }
        let css = InlineCss::from_attrs(attrs, font);
        self.html.push(HtmlOpen { name, css, link });
    }

    /// Closes the innermost open tag of this name and whatever was opened
    /// inside it; a closer with no opener is dropped.
    fn close_tag(&mut self, name: HtmlTag) {
        let Some(at) = self.html.iter().rposition(|o| o.name == name) else {
            return;
        };
        let closed: Vec<HtmlOpen> = self.html.drain(at..).collect();
        for open in closed {
            if let Some((start, target)) = open.link {
                self.link(start, target);
            }
        }
    }

    /// The end of the text closes every tag still open, the way Obsidian
    /// closes `start <b>bold never closed` at the end of its paragraph.
    fn close_all(&mut self) {
        self.dropping = None;
        let open: Vec<HtmlOpen> = std::mem::take(&mut self.html);
        for open in open {
            if let Some((start, target)) = open.link {
                self.link(start, target);
            }
        }
    }

    fn styled(&mut self, f: impl FnOnce(&mut InlineStyle), body: impl FnOnce(&mut RichBuilder)) {
        let saved = self.style;
        f(&mut self.style);
        body(self);
        self.style = saved;
    }

    fn link(&mut self, start: usize, target: LinkTarget) {
        let end = self.text.len();
        if end > start {
            self.links.push((start..end, target));
        }
    }

    /// An image flowing with the text: its placeholder, which takes the
    /// style and the link open around it like any text would.
    fn image(&mut self, embed: Embed) {
        if self.dropping.is_some() {
            return;
        }
        let start = self.text.len();
        let mut buf = [0u8; 4];
        self.push(IMAGE_PLACEHOLDER.encode_utf8(&mut buf));
        self.images.push((start..self.text.len(), embed));
    }

    fn finish(mut self, id: usize) -> RichText {
        self.close_all();
        RichText {
            id,
            text: self.text,
            runs: self.runs,
            links: self.links,
            images: self.images,
        }
    }
}

/// A remote image's embed: the URL as written, nothing resolved.
fn remote_embed(url: &str, alt: String, width: Option<f32>, height: Option<f32>) -> Embed {
    let url = url.trim();
    Embed {
        kind: EmbedKind::Remote(url.to_string()),
        link: url.to_string(),
        alt,
        width,
        height,
        natural: None,
    }
}

/// The `|`-separated parts of an embed's alias, which is the alias of
/// `![[pic.png|alt|200x100]]` and the alt of `![alt|200x100](pic.png)`
/// alike: every part that reads as `W` or `WxH` claims the size (the last
/// one wins), and the parts that do not stay the alt, `|`-joined again.
/// Both spellings go through here so they cannot disagree.
fn alias_parts(alias: &str) -> (Option<String>, Option<f32>, Option<f32>) {
    let mut width = None;
    let mut height = None;
    let mut alt: Vec<&str> = Vec::new();
    for part in alias.split('|').map(str::trim) {
        match size_hint(part) {
            Some((w, h)) => {
                width = Some(w);
                height = h;
            }
            None if !part.is_empty() => alt.push(part),
            None => {}
        }
    }
    let alt = (!alt.is_empty()).then(|| alt.join("|"));
    (alt, width, height)
}

/// `200` or `200x100` → `(width, Some(height))`.
fn size_hint(s: &str) -> Option<(f32, Option<f32>)> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'x') {
        return None;
    }
    let mut parts = s.split('x');
    let w: f32 = parts.next()?.parse().ok()?;
    let h = match parts.next() {
        Some(h) => Some(h.parse().ok()?),
        None => None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((w, h))
}

/// Whether an HTML block would paint nothing: comments and `<script>`
/// elements, and the whitespace between them, and nothing else. An
/// unterminated comment or script swallows the rest of the block, as a
/// parser reading to the end of input does.
/// What a raw HTML block draws as.
#[derive(Debug, Clone, PartialEq, Eq)]
enum HtmlBlockKind {
    /// `<pre>…</pre>`: the literal text and whether a `<code>` child earns
    /// the copy button.
    Pre { text: String, code: bool },
    /// `<details [open]>`: the summary's HTML, the rest's HTML.
    Details {
        open: bool,
        summary: String,
        body: String,
    },
    /// A container the sanitizer keeps with its content: the inner HTML.
    Container(String),
    /// `<table>`: its cells, read as far as a flat grid can carry them.
    Table(HtmlTable),
    /// Anything else, drawn as source.
    Source,
}

/// A raw `<table>` as rows of cells' inner HTML.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct HtmlTable {
    /// The `<thead>` row, or a first row of nothing but `<th>`; empty when
    /// the table has neither.
    header: Vec<HtmlCell>,
    rows: Vec<Vec<HtmlCell>>,
    /// Per column, from the `align` attribute of the first row's cells.
    alignments: Vec<Alignment>,
    /// The `<caption>`'s inner HTML, and whether its `style` puts it below.
    caption: Option<(String, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HtmlCell {
    html: String,
    /// A `<th>` outside the header row, drawn bold.
    head: bool,
    /// `colspan` and `rowspan` as written (1 when absent or unreadable;
    /// 0 is kept, it means something).
    colspan: usize,
    rowspan: usize,
    align: Alignment,
}

/// Whether a raw HTML block renders as a Live Preview widget. Everything
/// that renders in the reading view does, but a `<table>`: Live Preview
/// leaves a raw table as highlighted source with the cursor anywhere
/// (probe of 2026-11-04), while `<div>`, `<pre>`, `<details>`, `<center>`
/// and `<p>` become `cm-html-embed` blocks.
fn html_block_renders(content: &str) -> bool {
    !matches!(
        classify_html_block(content),
        HtmlBlockKind::Source | HtmlBlockKind::Table(_)
    )
}

/// `runs` over a text of `len` bytes with bold laid over every byte, the
/// gaps between them included.
fn embolden(
    runs: Vec<(Range<usize>, InlineStyle)>,
    len: usize,
) -> Vec<(Range<usize>, InlineStyle)> {
    let bold = InlineStyle {
        bold: true,
        ..InlineStyle::default()
    };
    let mut out = Vec::new();
    let mut at = 0;
    for (range, mut style) in runs {
        if range.start > at {
            out.push((at..range.start, bold));
        }
        style.bold = true;
        at = range.end;
        out.push((range, style));
    }
    if at < len {
        out.push((at..len, bold));
    }
    out
}

/// Where each cell of `table` sits, the header row first: the table model's
/// slot-finding. A cell takes the first column of its row that no `rowspan`
/// above still covers; `rowspan="0"` and a span past the end stop at the end
/// of the cell's section (the header, or the body); and the table is as
/// wide as the last column a cell *starts* in, a wider `colspan` stopping
/// there (Obsidian 1.15.0, probe of 2026-11-15: `colspan="5"` over a
/// two-column table spans the two).
fn place_cells(table: &HtmlTable) -> Vec<Vec<CellPlace>> {
    let mut sections: Vec<(usize, usize)> = Vec::new();
    let head = usize::from(!table.header.is_empty());
    if head == 1 {
        sections.push((0, 1));
    }
    sections.push((head, head + table.rows.len()));
    let all: Vec<&Vec<HtmlCell>> = (!table.header.is_empty())
        .then_some(&table.header)
        .into_iter()
        .chain(table.rows.iter())
        .collect();
    // `taken[r]` holds the columns row `r` has lost to a span from above.
    let mut taken: Vec<Vec<bool>> = vec![Vec::new(); all.len()];
    let mut out: Vec<Vec<CellPlace>> = Vec::with_capacity(all.len());
    for (r, cells) in all.iter().enumerate() {
        let end = sections
            .iter()
            .find(|(a, b)| (*a..*b).contains(&r))
            .map(|(_, b)| *b)
            .unwrap_or(all.len());
        let mut col = 0;
        let mut row = Vec::with_capacity(cells.len());
        for cell in cells.iter() {
            while taken[r].get(col).copied().unwrap_or(false) {
                col += 1;
            }
            let colspan = cell.colspan.max(1);
            let rowspan = match cell.rowspan {
                0 => end - r,
                n => n.min(end - r),
            };
            for line in taken.iter_mut().skip(r).take(rowspan) {
                if line.len() < col + colspan {
                    line.resize(col + colspan, false);
                }
                for slot in &mut line[col..col + colspan] {
                    *slot = true;
                }
            }
            row.push(CellPlace {
                col,
                colspan,
                rowspan,
                align: cell.align,
            });
            col += colspan;
        }
        out.push(row);
    }
    let columns = out.iter().flatten().map(|p| p.col + 1).max().unwrap_or(0);
    for p in out.iter_mut().flatten() {
        p.colspan = p.colspan.min(columns - p.col);
    }
    out
}

/// The cells of a raw `<table>` block, or `None` for one this grid cannot
/// hold: a table nested in a cell, or one with no cell at all.
fn parse_html_table(html: &str) -> Option<HtmlTable> {
    let mut table = HtmlTable::default();
    let mut row: Option<(Vec<HtmlCell>, bool)> = None;
    let mut cell: Option<HtmlCell> = None;
    let mut in_head = false;
    let mut in_caption = false;
    let mut first_alignments: Option<Vec<Alignment>> = None;
    let mut depth = 0usize;
    let finish_cell = |cell: &mut Option<HtmlCell>,
                       row: &mut Option<(Vec<HtmlCell>, bool)>,
                       aligns: &mut Vec<Alignment>| {
        if let Some(c) = cell.take() {
            let (cells, _) = row.get_or_insert_with(|| (Vec::new(), false));
            aligns.push(c.align);
            cells.push(c);
        }
    };
    let mut row_aligns: Vec<Alignment> = Vec::new();
    let mut finish_row = |row: &mut Option<(Vec<HtmlCell>, bool)>,
                          row_aligns: &mut Vec<Alignment>,
                          table: &mut HtmlTable| {
        let aligns = std::mem::take(row_aligns);
        let Some((cells, head_section)) = row.take() else {
            return;
        };
        if cells.is_empty() {
            return;
        }
        if first_alignments.is_none() {
            first_alignments = Some(aligns);
        }
        let all_th = cells.iter().all(|c| c.head);
        if table.header.is_empty() && table.rows.is_empty() && (head_section || all_th) {
            table.header = cells
                .into_iter()
                .map(|c| HtmlCell { head: false, ..c })
                .collect();
        } else {
            table.rows.push(cells);
        }
    };
    let mut rest = html.trim();
    while !rest.is_empty() {
        let (token, text) = match rest.find('<') {
            Some(0) => {
                let end = rest.find('>').map(|i| i + 1).unwrap_or(rest.len());
                let token = &rest[..end];
                rest = &rest[end..];
                (Some(token), "")
            }
            Some(at) => {
                let text = &rest[..at];
                rest = &rest[at..];
                (None, text)
            }
            None => {
                let text = rest;
                rest = "";
                (None, text)
            }
        };
        let Some(token) = token else {
            if in_caption {
                if let Some((inner, _)) = table.caption.as_mut() {
                    inner.push_str(text);
                }
            } else if let Some(c) = cell.as_mut() {
                c.html.push_str(text);
            }
            continue;
        };
        let (name, closing, attrs) = match html_token(token) {
            Some(HtmlToken::Open { name, attrs }) => (name.to_ascii_lowercase(), false, attrs),
            Some(HtmlToken::Close(name)) => (name.to_ascii_lowercase(), true, ""),
            _ => (String::new(), false, ""),
        };
        if in_caption && !(name == "caption" && closing) && name != "table" {
            if let Some((inner, _)) = table.caption.as_mut() {
                inner.push_str(token);
            }
            continue;
        }
        match (name.as_str(), closing) {
            ("caption", false) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
                in_caption = true;
                // Only the first caption counts, as in a browser.
                if table.caption.is_none() {
                    let bottom = html_attrs(attrs)
                        .into_iter()
                        .flatten()
                        .find(|(n, _)| n == "style")
                        .is_some_and(|(_, v)| {
                            v.split(';').any(|d| {
                                d.split_once(':').is_some_and(|(p, v)| {
                                    p.trim().eq_ignore_ascii_case("caption-side")
                                        && v.trim().eq_ignore_ascii_case("bottom")
                                })
                            })
                        });
                    table.caption = Some((String::new(), bottom));
                }
            }
            ("caption", true) => in_caption = false,
            ("table", false) => {
                if depth > 0 {
                    return None;
                }
                depth += 1;
            }
            ("table", true) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
                break;
            }
            ("thead", open_or_close) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
                in_head = !open_or_close;
            }
            ("tbody" | "tfoot", _) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
                in_head = false;
            }
            ("tr", false) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
                row = Some((Vec::new(), in_head));
            }
            ("tr", true) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                finish_row(&mut row, &mut row_aligns, &mut table);
            }
            ("td" | "th", false) => {
                finish_cell(&mut cell, &mut row, &mut row_aligns);
                if row.is_none() {
                    row = Some((Vec::new(), in_head));
                }
                let attrs = html_attrs(attrs).unwrap_or_default();
                let attr = |key: &str| attrs.iter().find(|(n, _)| n == key).map(|(_, v)| v);
                let align = attr("align")
                    .map(|v| match v.to_ascii_lowercase().as_str() {
                        "left" => Alignment::Left,
                        "center" => Alignment::Center,
                        "right" => Alignment::Right,
                        _ => Alignment::None,
                    })
                    .unwrap_or(Alignment::None);
                // A span that does not read as a number is one, as in a
                // browser; HTML caps them at 1000 and 65534.
                let span = |key: &str, cap: usize| -> usize {
                    attr(key)
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                        .min(cap)
                };
                cell = Some(HtmlCell {
                    html: String::new(),
                    head: name == "th",
                    colspan: span("colspan", 1000),
                    rowspan: span("rowspan", 65534),
                    align,
                });
            }
            ("td" | "th", true) => finish_cell(&mut cell, &mut row, &mut row_aligns),
            _ => {
                if let Some(c) = cell.as_mut() {
                    c.html.push_str(token);
                }
            }
        }
    }
    finish_cell(&mut cell, &mut row, &mut row_aligns);
    finish_row(&mut row, &mut row_aligns, &mut table);
    if table.header.is_empty() && table.rows.is_empty() {
        return None;
    }
    table.alignments = first_alignments.unwrap_or_default();
    Some(table)
}

fn classify_html_block(content: &str) -> HtmlBlockKind {
    // A comment before the first tag says nothing about the block: the
    // inline overlay drops it on the way through.
    let mut trimmed = content.trim();
    while let Some(after) = trimmed.strip_prefix("<!--") {
        trimmed = match after.find("-->") {
            Some(end) => after[end + 3..].trim_start(),
            None => return HtmlBlockKind::Source,
        };
    }
    let Some(end) = trimmed.find('>') else {
        return HtmlBlockKind::Source;
    };
    let Some(HtmlToken::Open { name, attrs }) = html_token(&trimmed[..=end]) else {
        return HtmlBlockKind::Source;
    };
    let name = name.to_ascii_lowercase();
    let after = &trimmed[end + 1..];
    let inner = |closing: &str| -> &str {
        match find_ignore_ascii_case(after, closing) {
            Some(at) => &after[..at],
            None => after,
        }
    };
    match name.as_str() {
        "pre" => {
            let mut body = inner("</pre").trim_matches('\n').to_string();
            let mut code = false;
            if let Some(stripped) = strip_tag(&body, "code") {
                body = stripped;
                code = true;
            }
            HtmlBlockKind::Pre {
                text: decode_entities(&strip_tags(&body))
                    .trim_end_matches('\n')
                    .to_string(),
                code,
            }
        }
        "details" => {
            let open = attrs.split_whitespace().any(|a| {
                a.eq_ignore_ascii_case("open") || a.to_ascii_lowercase().starts_with("open=")
            });
            let inner = inner("</details").trim();
            let (summary, body) = match find_ignore_ascii_case(inner, "<summary") {
                Some(at) => {
                    let after_tag = inner[at..]
                        .find('>')
                        .map(|i| at + i + 1)
                        .unwrap_or(inner.len());
                    let rest = &inner[after_tag..];
                    match find_ignore_ascii_case(rest, "</summary") {
                        Some(close) => {
                            let tail = rest[close..]
                                .find('>')
                                .map(|i| close + i + 1)
                                .unwrap_or(rest.len());
                            (rest[..close].to_string(), rest[tail..].to_string())
                        }
                        None => (rest.to_string(), String::new()),
                    }
                }
                None => (String::from("Details"), inner.to_string()),
            };
            HtmlBlockKind::Details {
                open,
                summary,
                body,
            }
        }
        "div" | "p" | "center" | "span" | "font" | "small" | "big" | "section" | "article"
        | "ins" | "samp" | "var" | "tt" | "kbd" | "sup" | "sub" | "b" | "strong" | "i" | "em"
        | "u" | "mark" | "s" | "del" | "strike" | "a" => {
            HtmlBlockKind::Container(trimmed.to_string())
        }
        "table" => match parse_html_table(trimmed) {
            Some(table) => HtmlBlockKind::Table(table),
            None => HtmlBlockKind::Source,
        },
        _ => HtmlBlockKind::Source,
    }
}

/// `body` with one outer `<tag …>…</tag>` pair removed, when it starts with
/// the opener.
fn strip_tag(body: &str, tag: &str) -> Option<String> {
    let trimmed = body.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with(&format!("<{tag}")) {
        return None;
    }
    let open_end = trimmed.find('>')? + 1;
    let inner = &trimmed[open_end..];
    let close = format!("</{tag}");
    let cut = match find_ignore_ascii_case(inner, &close) {
        Some(at) => &inner[..at],
        None => inner,
    };
    Some(cut.trim_start_matches('\n').to_string())
}

/// Every tag removed, its content kept: what a `<pre>` shows for the live
/// markup inside it, as text.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        match rest[at..].find('>') {
            Some(end) => rest = &rest[at + end + 1..],
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text between tags: the entities a hand-written note uses decoded, and
/// the newlines HTML reads as spaces read as spaces.
fn html_text(raw: &str) -> String {
    let decoded = decode_entities(raw);
    // HTML collapses a run of whitespace, newlines included, to one space,
    // and keeps the one at a chunk's edge: `The ` before `<i>` stays `The `.
    let mut out = String::with_capacity(decoded.len());
    let mut in_space = false;
    for ch in decoded.chars() {
        if ch.is_whitespace() && ch != '\u{a0}' {
            if !in_space {
                out.push(' ');
                in_space = true;
            }
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out
}

/// The entities a hand-written note uses, decoded; everything else as it
/// was, newlines included (a `<pre>` keeps them).
fn decode_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let entity = tail.find(';').map(|i| &tail[..=i]);
        let decoded = match entity {
            Some("&amp;") => Some('&'),
            Some("&lt;") => Some('<'),
            Some("&gt;") => Some('>'),
            Some("&quot;") => Some('"'),
            Some("&apos;") | Some("&#39;") => Some('\''),
            Some("&nbsp;") => Some('\u{a0}'),
            Some(e) if e.starts_with("&#") => {
                let num = &e[2..e.len() - 1];
                let code = match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse::<u32>().ok(),
                };
                code.and_then(char::from_u32)
            }
            _ => None,
        };
        match (decoded, entity) {
            (Some(ch), Some(e)) => {
                out.push(ch);
                rest = &tail[e.len()..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn html_block_is_invisible(content: &str) -> bool {
    let mut rest = content.trim();
    let mut seen = false;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = match after.find("-->") {
                Some(end) => &after[end + 3..],
                // An unclosed comment runs to the end of the block.
                None => "",
            };
        } else if let Some(after) = script_open(rest) {
            rest = match find_ignore_ascii_case(after, "</script") {
                // Past the closing tag's own `>`, which may carry
                // whitespace before it (`</script >`).
                Some(end) => match after[end..].find('>') {
                    Some(gt) => &after[end + gt + 1..],
                    None => "",
                },
                None => "",
            };
        } else {
            return false;
        }
        seen = true;
        rest = rest.trim_start();
    }
    seen
}

/// The text after `<script ...>` when `rest` opens a script element.
fn script_open(rest: &str) -> Option<&str> {
    let after = rest
        .get(..7)
        .filter(|t| t.eq_ignore_ascii_case("<script"))?;
    let after = &rest[after.len()..];
    if !after.starts_with([' ', '\t', '\n', '\r', '/', '>']) {
        return None;
    }
    // Past the open tag, whose attributes may hold a `>` only inside
    // quotes; `split_tag` is the one place that rule lives.
    split_tag(after).map(|(_, tail)| tail)
}

/// `haystack.find(needle)` ignoring ASCII case, for a lower-case `needle`.
fn find_ignore_ascii_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack
        .as_bytes()
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// A raw `<img>` of an HTML block, with the attributes Obsidian honours.
struct HtmlImage {
    src: String,
    alt: String,
    width: Option<f32>,
    height: Option<f32>,
}

/// The images of an HTML block that holds nothing but `<img>` tags -- the
/// shape Obsidian renders as one `div.el-img` rather than as source. A
/// block with any other content, or an image pointing outside the vault,
/// gives `None` and keeps its raw text.
fn html_images(content: &str) -> Option<Vec<HtmlImage>> {
    let mut out = Vec::new();
    let mut rest = content.trim();
    while !rest.is_empty() {
        let after = match rest.get(..4) {
            // Only `<img` itself, not `<image>` or some longer tag name.
            Some(tag) if tag.eq_ignore_ascii_case("<img") => &rest[4..],
            _ => return None,
        };
        if !after.starts_with([' ', '\t', '\n', '\r', '/', '>']) {
            return None;
        }
        let (attrs, tail) = split_tag(after)?;
        out.push(html_image(attrs)?);
        rest = tail.trim_start();
    }
    (!out.is_empty()).then_some(out)
}

/// Splits a tag's attributes from the rest of the input at the `>` that
/// closes it, skipping any inside a quoted value.
fn split_tag(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    let mut quote = None;
    for (i, &c) in b.iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'>' => return Some((&s[..i], &s[i + 1..])),
            None => {}
        }
    }
    None
}

/// One `<img>`, from the text between `<img` and its `>`.
fn html_image(attrs: &str) -> Option<HtmlImage> {
    let mut src = None;
    let mut alt = String::new();
    let mut width = None;
    let mut height = None;
    for (name, value) in html_attrs(attrs.trim_end().trim_end_matches('/'))? {
        match name.as_str() {
            "src" => src = Some(value),
            "alt" => alt = value,
            // A raw dimension is CSS pixels; a `%` or a `calc()` is not
            // something the embed can carry, so the block stays source.
            "width" => width = Some(value.parse().ok()?),
            "height" => height = Some(value.parse().ok()?),
            _ => {}
        }
    }
    let src = src?;
    // A remote image is fetched, as Obsidian fetches a raw `<img>`'s; any
    // other scheme leaves the block as source.
    if src.is_empty() || (has_scheme(&src) && !crate::remote::is_remote(&src)) {
        return None;
    }
    // A URL is requested as written; a vault path is a file name.
    let src = if crate::remote::is_remote(&src) {
        src
    } else {
        percent_decode(&src).into_owned()
    };
    Some(HtmlImage {
        src,
        alt,
        width,
        height,
    })
}

/// A tag's attributes as lowercase name and raw value pairs. A malformed
/// run (an unterminated quote, a value with no name) gives `None`.
fn html_attrs(s: &str) -> Option<Vec<(String, String)>> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        if i == start {
            return None;
        }
        let name = s[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if b.get(i) == Some(&b'=') {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            match b.get(i) {
                Some(&q) if q == b'"' || q == b'\'' => {
                    i += 1;
                    let from = i;
                    while i < b.len() && b[i] != q {
                        i += 1;
                    }
                    if i >= b.len() {
                        return None;
                    }
                    value = s[from..i].to_string();
                    i += 1;
                }
                _ => {
                    let from = i;
                    while i < b.len() && !b[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    value = s[from..i].to_string();
                }
            }
        }
        out.push((name, value));
    }
    Some(out)
}

/// Display text of a wikilink without an alias: `Note`, `Note > Heading`, `Note > ^id`.
fn wikilink_display(link: &scoria_markdown::LinkText<'_>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !link.path.is_empty() {
        parts.push(link.path.to_string());
    }
    match &link.subpath {
        Some(Subpath::Headings(hs)) => parts.extend(hs.iter().map(|h| h.to_string())),
        Some(Subpath::Block(b)) => parts.push(format!("^{b}")),
        None => {}
    }
    parts.join(" > ")
}

fn heading_matches(block: &Block<'_>, name: &str) -> Option<u8> {
    if let BlockKind::Heading { level, content, .. } = &block.kind {
        if plain_text(content).trim().eq_ignore_ascii_case(name.trim()) {
            return Some(*level);
        }
    }
    None
}

/// The blocks under a heading path (`#A#B`): from the matched heading to
/// the next heading of the same or a higher level.
fn section<'b, 'a>(blocks: &'b [Block<'a>], names: &[&str]) -> Option<&'b [Block<'a>]> {
    let mut range: &[Block<'a>] = blocks;
    for name in names {
        let start = range
            .iter()
            .position(|b| heading_matches(b, name).is_some())?;
        let level = heading_matches(&range[start], name)?;
        let end = range[start + 1..]
            .iter()
            .position(|b| matches!(&b.kind, BlockKind::Heading { level: l, .. } if *l <= level))
            .map(|i| start + 1 + i)
            .unwrap_or(range.len());
        range = &range[start..end];
    }
    Some(range)
}

fn block_by_id<'b, 'a>(blocks: &'b [Block<'a>], id: &str) -> Option<&'b Block<'a>> {
    let mut found = None;
    scoria_markdown::walk_blocks(blocks, &mut |b| {
        if found.is_none() && b.id.is_some_and(|i| i.id.eq_ignore_ascii_case(id)) {
            found = Some(b);
        }
    });
    if found.is_some() {
        return found;
    }
    // A list item id lives on the item's first paragraph in the cache but
    // the block that carries it in the tree is the paragraph itself, which
    // `walk_blocks` visits; nothing more to do here.
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use scoria_formats::properties::Value as PropertyValue;
    use std::collections::HashMap;

    /// What Obsidian 1.15.1's card editor held for each card of the probe
    /// (`canvas-card-edit.mjs`, `block-and-sections`).
    #[test]
    fn a_cards_subpath_names_the_part_its_editor_holds() {
        use scoria_markdown::parse_linktext;
        let plan = "# Plan\n\nA note for the file card.\n\n## Goals\n\n- one\n- two\n\n## Risks\n\nA paragraph with a block id. ^risk1\n";
        let part = |text: &str, link: &str| {
            let sub = parse_linktext(link).subpath.unwrap();
            section_span(text, &sub).map(|(title, span)| (title, text[span].to_string()))
        };
        assert_eq!(
            part(plan, "#Goals"),
            Some(("Goals".into(), "\n- one\n- two\n\n".into()))
        );
        // The last section runs to the end of the note.
        assert_eq!(
            part(plan, "#Risks"),
            Some((
                "Risks".into(),
                "\nA paragraph with a block id. ^risk1\n".into()
            ))
        );
        // A block is the block alone, its id included, and has no title.
        assert_eq!(
            part(plan, "#^risk1"),
            Some((String::new(), "A paragraph with a block id. ^risk1".into()))
        );
        // A deeper heading is part of its section; the next of the same
        // level ends it.
        let deep = "intro\n\n# Top\n\ntop body\n\n## Sub\n\nsub body\n\n# Next\n\nnext body\n";
        assert_eq!(
            part(deep, "#Top"),
            Some(("Top".into(), "\ntop body\n\n## Sub\n\nsub body\n\n".into()))
        );
        assert_eq!(
            part(deep, "#Top#Sub"),
            Some(("Sub".into(), "\nsub body\n\n".into()))
        );
        assert_eq!(part(plan, "#Nowhere"), None);
        assert_eq!(part(plan, "#^none"), None);
    }

    struct Stub {
        files: HashMap<&'static str, &'static str>,
        /// How many times [`EmbedSource::base`] was asked, so a test can see
        /// that one model resolves a base once however often it is embedded.
        base_calls: std::cell::Cell<usize>,
    }

    impl EmbedSource for Stub {
        fn resolve(&self, linktext: &str, _source: &str) -> Option<String> {
            let target = scoria_markdown::parse_linktext(linktext).path;
            let target = if target.is_empty() { "Self" } else { target };
            self.files
                .keys()
                .find(|k| {
                    k.trim_end_matches(".md")
                        .eq_ignore_ascii_case(target.trim_end_matches(".md"))
                })
                .map(|k| k.to_string())
        }
        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).map(|s| s.to_string())
        }
        fn absolute(&self, path: &str) -> PathBuf {
            PathBuf::from("/vault").join(path)
        }
        /// Whether the stub has the base. `Broken.base` is a file the
        /// link resolver knows and the read still refuses, which is the
        /// other way an embed comes out `Missing`.
        fn has_base(&self, path: &str) -> bool {
            self.base_calls.set(self.base_calls.get() + 1);
            path != "Broken.base" && self.files.contains_key(path)
        }
        /// `pic.png` is 80 by 40.
        fn image_size(&self, path: &str) -> Option<(u32, u32)> {
            (path == "pic.png").then_some((80, 40))
        }
        /// A `chart` processor: `fail` fails, `nest` answers with another
        /// chart fence, anything else becomes a task naming the note.
        fn process_code(
            &self,
            language: &str,
            source: &str,
            source_path: &str,
        ) -> Option<Result<String, String>> {
            (language == "chart").then(|| match source {
                "fail" => Err("bad chart".to_string()),
                "nest" => Ok("```chart\nnest\n```\n".to_string()),
                _ => Ok(format!("- [ ] {source} in {source_path}\n")),
            })
        }
    }

    fn stub() -> Stub {
        Stub {
            files: HashMap::from([
                ("Self.md", "root"),
                (
                    "Other.md",
                    "---\ntitle: x\n---\n# A\nfirst\n## B\nsecond ^blk\n# C\nthird",
                ),
                ("Loop.md", "![[Loop]]"),
                ("pic.png", ""),
                ("Field.pdf", ""),
                ("Main.base", ""),
                ("Broken.base", ""),
                ("Nester.md", "![[Main.base]]"),
            ]),
            base_calls: std::cell::Cell::new(0),
        }
    }

    fn first_embed(block: &RBlock) -> &Embed {
        match block {
            RBlock::Paragraph(segs) => match &segs[0] {
                Segment::Embed(embed) => embed,
                other => panic!("not an embed: {other:?}"),
            },
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    fn para_text(block: &RBlock) -> &RichText {
        match block {
            RBlock::Paragraph(segs) => match &segs[0] {
                Segment::Text(t) => t,
                other => panic!("not text: {other:?}"),
            },
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    #[test]
    fn runs_merge_and_links_cover_their_text() {
        let m = build(
            "Self.md",
            "a **b *c*** [[Note|n]] #tag `x` https://e.com",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a b c n #tag x https://e.com");
        let bold = InlineStyle {
            bold: true,
            ..InlineStyle::default()
        };
        let bold_italic = InlineStyle {
            bold: true,
            italic: true,
            ..InlineStyle::default()
        };
        assert_eq!(t.runs[0], (2..4, bold));
        assert_eq!(t.runs[1], (4..5, bold_italic));
        assert!(t
            .runs
            .iter()
            .any(|(r, s)| s.link && &t.text[r.clone()] == "n"));
        assert!(t
            .runs
            .iter()
            .any(|(r, s)| s.code && &t.text[r.clone()] == "x"));
        assert_eq!(
            t.links,
            vec![
                (6..7, LinkTarget::Internal("Note".into())),
                (8..12, LinkTarget::Tag("tag".into())),
                (15..28, LinkTarget::External("https://e.com".into())),
            ]
        );
    }

    #[test]
    fn soft_breaks_become_newlines_and_comments_vanish() {
        let m = build("Self.md", "one\ntwo %%hidden%% three", &stub());
        assert_eq!(para_text(&m.blocks[0]).text, "one\ntwo  three");
        let strict = BuildOptions {
            strict_line_breaks: true,
            ..Default::default()
        };
        let m = build_with("Self.md", "one\ntwo  \nthree", &stub(), strict);
        assert_eq!(para_text(&m.blocks[0]).text, "one two\nthree");
    }

    #[test]
    fn disabled_canvas_and_bases_render_as_unsupported_embeds() {
        let mut v = stub();
        v.files.insert(
            "Board.canvas",
            r#"{"nodes":[{"id":"a","type":"text","text":"hi","x":0,"y":0,"width":100,"height":60}],"edges":[]}"#,
        );
        let opts = BuildOptions {
            canvas_disabled: true,
            bases_disabled: true,
            ..Default::default()
        };
        let m = build_with("Self.md", "![[Board.canvas]]\n\n![[Main.base]]\n", &v, opts);
        assert!(matches!(
            first_embed(&m.blocks[0]).kind,
            EmbedKind::Unsupported(FileKind::Canvas)
        ));
        assert!(matches!(
            first_embed(&m.blocks[1]).kind,
            EmbedKind::Unsupported(FileKind::Base)
        ));
    }

    #[test]
    fn embeds_split_paragraphs_and_resolve_recursively() {
        let m = build(
            "Self.md",
            "before ![[pic.png|200x100]] ![[Other#B]] ![[Other#^blk]] ![[Nope]] after",
            &stub(),
        );
        let RBlock::Paragraph(segs) = &m.blocks[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 5);
        // The picture shares its line with words, so it flows with them;
        // a note embed is a block wherever it is written.
        let Segment::Text(before) = &segs[0] else {
            panic!("{:?}", segs[0]);
        };
        assert_eq!(before.text, "before \u{fffc} ");
        match &before.images[..] {
            [(
                range,
                Embed {
                    kind: EmbedKind::Image(p),
                    width,
                    height,
                    natural,
                    ..
                },
            )] => {
                assert_eq!(range, &(7..10));
                assert_eq!(p, &PathBuf::from("/vault/pic.png"));
                assert_eq!((*width, *height), (Some(200.0), Some(100.0)));
                assert_eq!(*natural, Some((80., 40.)));
            }
            other => panic!("{other:?}"),
        }
        match &segs[1] {
            Segment::Embed(Embed {
                kind: EmbedKind::Note { title, blocks, .. },
                ..
            }) => {
                assert_eq!(title, "Other > B");
                assert!(matches!(&blocks[0], RBlock::Heading { plain, .. } if plain == "B"));
                assert_eq!(para_text(&blocks[1]).text, "second");
                assert_eq!(blocks.len(), 2, "section stops before # C");
            }
            other => panic!("{other:?}"),
        }
        match &segs[2] {
            Segment::Embed(Embed {
                kind: EmbedKind::Note { blocks, .. },
                ..
            }) => assert_eq!(para_text(&blocks[0]).text, "second"),
            other => panic!("{other:?}"),
        }
        // A missing note is no picture: still a block.
        assert!(matches!(
            &segs[3],
            Segment::Embed(Embed {
                kind: EmbedKind::Missing,
                ..
            })
        ));
        assert_eq!(para_text(&segs[4].as_text()).text, " after");
    }

    /// A note read from disk with a byte order mark draws its first line
    /// like any other: in the reading view, embedded whole or by its
    /// heading, and as the section a canvas file card or an export shows.
    #[test]
    fn a_bom_note_draws_its_first_heading() {
        const BOM: &str = "\u{feff}# Heading\nbody\n# Next\nmore\n";
        let mut s = stub();
        s.files.insert("Bom.md", BOM);
        let heading = |b: &RBlock| matches!(b, RBlock::Heading { plain, .. } if plain == "Heading");

        let m = build("Bom.md", BOM, &s);
        assert!(heading(&m.blocks[0]), "{:?}", m.blocks[0]);
        assert_eq!(m.starts[0], 3);

        let m = build("Self.md", "![[Bom]]\n\n![[Bom#Heading]]", &s);
        for block in &m.blocks[..2] {
            let EmbedKind::Note { blocks, .. } = &first_embed(block).kind else {
                panic!("{block:?}")
            };
            assert!(heading(&blocks[0]), "{blocks:?}");
        }
        let EmbedKind::Note { blocks, .. } = &first_embed(&m.blocks[1]).kind else {
            panic!()
        };
        assert_eq!(blocks.len(), 2, "the section stops before # Next");

        let sub = Subpath::Headings(vec!["Heading"]);
        let m = build_section("Bom.md", BOM, &sub, &s, BuildOptions::default()).unwrap();
        assert!(heading(&m.blocks[0]), "{:?}", m.blocks);
    }

    /// The text of a paragraph that is one run, and its pictures as
    /// `(placeholder offset, link)`.
    fn flowing(block: &RBlock) -> (&RichText, Vec<(usize, &str)>) {
        let RBlock::Paragraph(segs) = block else {
            panic!("{block:?}")
        };
        let [Segment::Text(text)] = segs.as_slice() else {
            panic!("one run of text: {segs:?}")
        };
        let images = text
            .images
            .iter()
            .map(|(r, e)| {
                assert_eq!(&text.text[r.clone()], "\u{fffc}");
                (r.start, e.link.as_str())
            })
            .collect();
        (text, images)
    }

    /// A picture at the start, in the middle or at the end of a line of
    /// words, two pictures side by side, a remote one and a missing one:
    /// each stays in its paragraph, at its place among the words, the way
    /// the corpus has `<img>` and the `mod-empty-attachment` span inside
    /// the `<p>` (`edge/Probe Embeds`).
    #[test]
    fn a_picture_sharing_its_line_flows_with_the_words() {
        let s = stub();
        let m = build(
            "Self.md",
            "![[pic.png]] starts\n\nin ![[pic.png|20]] the middle\n\nends ![[pic.png]]\n\n\
             ![[pic.png]] ![[pic.png|10x5]]\n\nremote ![ext|60x30](https://e.com/a.png) here\n\n\
             missing ![[nope.png]] here",
            &s,
        );
        let (t, imgs) = flowing(&m.blocks[0]);
        assert_eq!(t.text, "\u{fffc} starts");
        assert_eq!(imgs, [(0, "pic.png")]);
        let (t, imgs) = flowing(&m.blocks[1]);
        assert_eq!(t.text, "in \u{fffc} the middle");
        assert_eq!(imgs, [(3, "pic.png")]);
        // `|20` keeps the picture's own ratio: 80 by 40 drawn 20 by 10.
        assert_eq!(t.images[0].1.image_box(), Some((20., 10.)));
        let (t, imgs) = flowing(&m.blocks[2]);
        assert_eq!(t.text, "ends \u{fffc}");
        assert_eq!(imgs, [(5, "pic.png")]);
        let (t, imgs) = flowing(&m.blocks[3]);
        assert_eq!(t.text, "\u{fffc} \u{fffc}");
        assert_eq!(imgs.len(), 2);
        assert_eq!(t.images[1].1.image_box(), Some((10., 5.)));
        let (t, imgs) = flowing(&m.blocks[4]);
        assert_eq!(t.text, "remote \u{fffc} here");
        assert_eq!(imgs, [(7, "https://e.com/a.png")]);
        assert_eq!(
            t.images[0].1.kind,
            EmbedKind::Remote("https://e.com/a.png".into())
        );
        assert_eq!(t.images[0].1.image_box(), Some((60., 30.)));
        let (t, imgs) = flowing(&m.blocks[5]);
        assert_eq!(t.text, "missing \u{fffc} here");
        assert_eq!(imgs, [(8, "nope.png")]);
        assert_eq!(t.images[0].1.kind, EmbedKind::Missing);
        assert!(t.images[0].1.is_inline_image());
    }

    /// A picture alone on a line of its paragraph keeps the block it was,
    /// on its own row, as Obsidian's `<br><img>` draws it; one written
    /// after a list item's text on the item's next line (a lazy
    /// continuation) the same.
    #[test]
    fn a_picture_alone_on_its_line_is_still_a_block() {
        let m = build(
            "Self.md",
            "words\n![[pic.png]]\n\n- item\n  ![[pic.png]]",
            &stub(),
        );
        let RBlock::Paragraph(segs) = &m.blocks[0] else {
            panic!()
        };
        assert!(matches!(&segs[..], [Segment::Text(_), Segment::Embed(_)]));
        let RBlock::List { items, .. } = &m.blocks[1] else {
            panic!()
        };
        let RBlock::Paragraph(segs) = &items[0].children[0] else {
            panic!()
        };
        // The break before the picture is its edge, not an empty line.
        assert!(matches!(&segs[..], [Segment::Text(t), Segment::Embed(_)] if t.text == "item"));
        // Under "Strict line breaks" the two lines are one, and the
        // picture shares it.
        let strict = build_with(
            "Self.md",
            "words\n![[pic.png]]",
            &stub(),
            BuildOptions {
                strict_line_breaks: true,
                ..Default::default()
            },
        );
        let (t, _) = flowing(&strict.blocks[0]);
        assert_eq!(t.text, "words \u{fffc}");
    }

    /// Live Preview's pictures are every picture of the note by the source
    /// of its span -- in a paragraph, a heading, a cell, a list item or a
    /// link's text -- sized from the file; a note embed is none of them.
    #[test]
    fn live_preview_finds_every_picture_by_its_source() {
        let src = "# H ![[pic.png|20]]\n\ntext ![[pic.png]] [![b](https://e.com/b.png)](https://e.com)\n\n\
                   | ![a](pic.png) |\n| --- |\n| x |\n\n- ![[nope.png]] and ![[Other]]\n";
        let doc = parse(src);
        let found = line_pictures("Self.md", &doc, &stub(), BuildOptions::default());
        let mut keys: Vec<&str> = found.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "![[nope.png]]",
                "![[pic.png]]",
                "![[pic.png|20]]",
                "![a](pic.png)",
                "![b](https://e.com/b.png)"
            ]
        );
        assert_eq!(found["![[pic.png|20]]"].image_box(), Some((20., 10.)));
        assert_eq!(found["![[pic.png]]"].image_box(), Some((80., 40.)));
        assert_eq!(found["![[nope.png]]"].kind, EmbedKind::Missing);
    }

    /// A note, a PDF or a base sharing a line with words is still a block
    /// of its own: only pictures flow.
    #[test]
    fn only_pictures_flow_with_the_words() {
        let m = build("Self.md", "see ![[Other]] and ![[Field.pdf]] too", &stub());
        let RBlock::Paragraph(segs) = &m.blocks[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 5);
        assert!(segs.iter().all(|s| match s {
            Segment::Text(t) => t.images.is_empty(),
            _ => true,
        }));
    }

    /// A picture inside a link is drawn as the picture and keeps the link,
    /// whose range covers its placeholder: the README badge.
    #[test]
    fn a_picture_inside_a_link_is_a_linked_picture() {
        let m = build(
            "Self.md",
            "badge [![ci](https://e.com/b.svg)](https://e.com/ci) end",
            &stub(),
        );
        let (t, imgs) = flowing(&m.blocks[0]);
        assert_eq!(imgs, [(6, "https://e.com/b.svg")]);
        assert!(t
            .links
            .iter()
            .any(|(r, l)| r.contains(&6) && *l == LinkTarget::External("https://e.com/ci".into())));
    }

    /// Pictures in a heading, a table cell, a callout's title and a line of
    /// a callout's body are drawn there, among the words; a note embed in
    /// a cell is still the link to it. Every one is listed by `each_embed`.
    #[test]
    fn pictures_flow_in_headings_cells_and_callouts() {
        let m = build(
            "Self.md",
            "# See ![[pic.png|20]] here\n\n| a | b |\n| --- | --- |\n| ![[pic.png]] x | ![[Other]] |\n\n\
             > [!note] Title ![[pic.png|16]]\n> body ![[pic.png]] text\n\n- item ![[pic.png]] text",
            &stub(),
        );
        match &m.blocks[0] {
            RBlock::Heading { text, .. } => {
                assert_eq!(text.text, "See \u{fffc} here");
                assert_eq!(text.images.len(), 1);
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[1] {
            RBlock::Table { rows, .. } => {
                assert_eq!(rows[0][0].text, "\u{fffc} x");
                assert_eq!(rows[0][0].images[0].1.natural, Some((80., 40.)));
                // A note in a cell is the note, at a placeholder as well.
                assert_eq!(rows[0][1].text, "\u{fffc}");
                assert!(!rows[0][1].images[0].1.is_inline_image());
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[2] {
            RBlock::Callout {
                title, children, ..
            } => {
                assert_eq!(title.text, "Title \u{fffc}");
                let (t, _) = flowing(&children[0]);
                assert_eq!(t.text, "body \u{fffc} text");
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[3] {
            RBlock::List { items, .. } => {
                let (t, _) = flowing(&items[0].children[0]);
                assert_eq!(t.text, "item \u{fffc} text");
            }
            other => panic!("{other:?}"),
        }
        let mut seen = 0;
        each_embed(&m.blocks, &mut |e| {
            if e.is_inline_image() {
                seen += 1;
            }
        });
        assert_eq!(seen, 5);
    }

    /// The four spellings the 2026-12-24 probe wrote in each place
    /// (`tools/obsidian-probe/embeds-headings-cells.mjs`), and what each
    /// must come out as among the words: the picture, never its link.
    fn assert_four_spellings(texts: [&RichText; 4], label: &str) {
        let one = |t: &RichText| -> Embed {
            let [(range, embed)] = t.images.as_slice() else {
                panic!("{label}: one picture in {t:?}")
            };
            assert_eq!(&t.text[range.clone()], "\u{fffc}", "{label}");
            assert!(t.links.is_empty(), "{label}: no link left: {t:?}");
            embed.clone()
        };
        let own = one(texts[0]);
        assert_eq!(own.kind, EmbedKind::Image(PathBuf::from("/vault/pic.png")));
        assert_eq!(own.image_box(), Some((80., 40.)), "{label}: own size");
        let sized = one(texts[1]);
        assert_eq!(sized.image_box(), Some((100., 50.)), "{label}: `|100`");
        let markdown = one(texts[2]);
        assert_eq!(
            markdown.kind,
            EmbedKind::Image(PathBuf::from("/vault/pic.png"))
        );
        assert_eq!(markdown.alt, "alt", "{label}");
        let remote = one(texts[3]);
        assert_eq!(
            remote.kind,
            EmbedKind::Remote("https://e.com/r.png".into()),
            "{label}"
        );
    }

    /// Obsidian 1.15.1 draws every one of `![[pic.png]]`, `![[pic.png|100]]`,
    /// `![alt](pic.png)` and `![](https://…)` as the picture inside a
    /// heading, a table cell and a callout's title, among the words
    /// ([[Specification#Image embeds in headings, table cells and callout
    /// titles, Obsidian 1.15.1]]); a heading that is only the picture
    /// too. In a cell `|100` has to be written `\|100`: an unescaped pipe
    /// cuts the cell, the picture with it, as Obsidian cuts it.
    #[test]
    fn every_image_spelling_is_a_picture_in_headings_cells_and_callout_titles() {
        let r = "https://e.com/r.png";
        let src = format!(
            "# H1 ![[pic.png]] words\n\n## H2 ![[pic.png|100]] sized\n\n\
             ### H3 ![alt](pic.png) markdown\n\n#### H4 ![]({r}) remote\n\n# ![[pic.png]]\n\n\
             | Col A | Col B |\n| --- | --- |\n| cell ![[pic.png]] x | esc ![[pic.png\\|100]] y |\n\
             | md ![alt](pic.png) z | rem ![]({r}) w |\n| raw ![[pic.png|100]] v | last |\n\n\
             > [!note] T1 ![[pic.png]] words\n> body\n\n> [!tip] T2 ![[pic.png|100]] sized\n> body\n\n\
             > [!info] T3 ![alt](pic.png) markdown\n> body\n\n> [!warning] T4 ![]({r}) remote\n> body\n"
        );
        let m = build("Self.md", &src, &stub());
        let heading = |b: &RBlock| match b {
            RBlock::Heading { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        };
        let h: Vec<RichText> = m.blocks[..5].iter().map(heading).collect();
        assert_eq!(h[0].text, "H1 \u{fffc} words");
        assert_eq!(h[3].text, "H4 \u{fffc} remote");
        assert_four_spellings([&h[0], &h[1], &h[2], &h[3]], "heading");
        // A heading that is only the picture is the picture, not a block.
        assert_eq!(h[4].text, "\u{fffc}");
        assert_eq!(h[4].images.len(), 1);

        let RBlock::Table { rows, .. } = &m.blocks[5] else {
            panic!("{:?}", m.blocks[5])
        };
        assert_eq!(rows[0][0].text, "cell \u{fffc} x");
        assert_eq!(rows[0][1].text, "esc \u{fffc} y");
        assert_four_spellings([&rows[0][0], &rows[0][1], &rows[1][0], &rows[1][1]], "cell");
        // `![[pic.png|100]]` unescaped: the pipe ends the cell, so neither
        // half is a picture, and the row's third cell is past the header's
        // two and dropped -- `raw ![[pic.png` and `100]] v` (observed).
        assert_eq!(rows[2].len(), 2);
        assert_eq!(rows[2][0].text, "raw ![[pic.png");
        assert_eq!(rows[2][1].text, "100]] v");
        assert!(rows[2].iter().all(|c| c.images.is_empty()));

        let titles: Vec<RichText> = m.blocks[6..10]
            .iter()
            .map(|b| match b {
                RBlock::Callout { title, .. } => title.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(titles[0].text, "T1 \u{fffc} words");
        assert_four_spellings(
            [&titles[0], &titles[1], &titles[2], &titles[3]],
            "callout title",
        );
    }

    /// Live Preview draws a table and a callout as widgets built by the
    /// reading model, so the pictures in their cells and titles are the
    /// same flowing pictures; a heading stays a line of the editor, whose
    /// pictures come from [`line_pictures`] by their source.
    #[test]
    fn live_preview_pictures_in_headings_cells_and_callout_titles() {
        let src = "## H ![[pic.png|100]] x\n\n| a | b |\n| --- | --- |\n| ![[pic.png\\|100]] | ![alt](pic.png) |\n\n\
                   > [!tip] T ![](https://e.com/r.png) t\n> body\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 2, "the heading is a line, not a widget: {w:?}");
        let RBlock::Table { rows, .. } = &w[0].block else {
            panic!("{:?}", w[0].block)
        };
        assert_eq!(rows[0][0].images[0].1.image_box(), Some((100., 50.)));
        assert_eq!(rows[0][1].images[0].1.alt, "alt");
        let RBlock::Callout { title, .. } = &w[1].block else {
            panic!("{:?}", w[1].block)
        };
        assert_eq!(title.text, "T \u{fffc} t");
        assert_eq!(
            title.images[0].1.kind,
            EmbedKind::Remote("https://e.com/r.png".into())
        );
        let found = line_pictures("Self.md", &parse(src), &stub(), BuildOptions::default());
        assert_eq!(found["![[pic.png|100]]"].image_box(), Some((100., 50.)));
    }

    impl Segment {
        fn as_text(&self) -> RBlock {
            match self {
                Segment::Text(t) => RBlock::Paragraph(vec![Segment::Text(t.clone())]),
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn recursive_embeds_stop_at_the_depth_limit() {
        let m = build("Loop.md", "![[Loop]]", &stub());
        let mut depth = 0;
        let mut blocks = &m.blocks;
        loop {
            let RBlock::Paragraph(segs) = &blocks[0] else {
                panic!()
            };
            match &segs[0] {
                Segment::Embed(Embed {
                    kind: EmbedKind::Note { blocks: inner, .. },
                    ..
                }) => {
                    depth += 1;
                    blocks = inner;
                }
                Segment::Embed(Embed {
                    kind: EmbedKind::TooDeep,
                    ..
                }) => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(depth, MAX_EMBED_DEPTH - 1);
    }

    #[test]
    fn an_embedded_base_is_its_own_kind_wherever_it_is_written() {
        let stub = stub();
        // The same base twice, and once more inside an embedded note.
        let m = build(
            "Self.md",
            "![[Main.base]]\n\n![[Nester]]\n\n![[Main.base]]",
            &stub,
        );
        // The same base three times is three embeds, counted in document
        // order -- the one inside the embedded note is the second.
        for (ix, nth) in [(0, 0), (2, 2)] {
            match &first_embed(&m.blocks[ix]).kind {
                EmbedKind::Base(base) => {
                    assert_eq!(base.path, "Main.base");
                    assert_eq!(base.view, None);
                    assert_eq!(base.nth, nth);
                }
                other => panic!("{other:?}"),
            }
        }
        // A base inside an embedded note is a base there too: the note's own
        // depth bounds the nesting, and the base below it adds none.
        let EmbedKind::Note { blocks, .. } = &first_embed(&m.blocks[1]).kind else {
            panic!("the middle embed is a note")
        };
        match &first_embed(&blocks[0]).kind {
            EmbedKind::Base(base) => assert_eq!(base.nth, 1),
            other => panic!("{other:?}"),
        }
        // And whether the file is there was asked exactly once.
        assert_eq!(stub.base_calls.get(), 1);
    }

    /// `![[x.base#Cards]]` names the view to show; the ordinal counts per
    /// view, so a plain embed and a named one of the same base are each
    /// the first of their kind.
    #[test]
    fn a_base_embeds_subpath_names_its_view() {
        let stub = stub();
        let m = build(
            "Self.md",
            "![[Main.base#Cards]]\n\n![[Main.base]]\n\n![[Main.base#cards|alias]]",
            &stub,
        );
        let views: Vec<(Option<String>, usize)> = (0..3)
            .map(|ix| match &first_embed(&m.blocks[ix]).kind {
                EmbedKind::Base(base) => (base.view.clone(), base.nth),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            views,
            [
                (Some("Cards".to_string()), 0),
                (None, 0),
                (Some("cards".to_string()), 1),
            ]
        );
    }

    #[test]
    fn a_pdf_embed_carries_its_subpath_and_reads_nothing() {
        use crate::pdf::embed::DEFAULT_HEIGHT;
        let m = build(
            "Self.md",
            "![[Field.pdf]]\n\n![[Field.pdf#page=2]]\n\n![[Field.pdf#height=200|300x150]]\n\n\
             ![](Field.pdf#page=3)\n\n![[Nope.pdf]]",
            &stub(),
        );
        let pdf = |ix: usize| match &first_embed(&m.blocks[ix]).kind {
            EmbedKind::Pdf(pdf) => pdf.clone(),
            other => panic!("{other:?}"),
        };
        // The stub never read `Field.pdf` (it has no text to read): the
        // model carries the path and the subpath and nothing else.
        let plain = pdf(0);
        assert_eq!(plain.path, "Field.pdf");
        assert_eq!(plain.absolute, PathBuf::from("/vault/Field.pdf"));
        assert_eq!((plain.page, plain.height), (None, None));
        assert_eq!(plain.box_height(), DEFAULT_HEIGHT);
        // `#page=2` is the link's own subpath, not a heading: zero-based.
        assert_eq!(pdf(1).page, Some(1));
        // `#height=` wins over the alias size; the alias is still the alt.
        let sized = pdf(2);
        assert_eq!(sized.height, Some(200.0));
        assert_eq!(first_embed(&m.blocks[2]).width, Some(300.0));
        // The markdown image form reads the same subpath.
        assert_eq!(pdf(3).page, Some(2));
        // Every embed has an id of its own, so two of one file scroll apart.
        assert_ne!(pdf(0).id, pdf(1).id);
        assert!(matches!(first_embed(&m.blocks[4]).kind, EmbedKind::Missing));
    }

    #[test]
    fn a_canvas_embed_is_its_minimap_and_media_embeds_read_nothing() {
        let mut s = stub();
        s.files.insert(
            "Board.canvas",
            r#"{"nodes":[{"id":"a","type":"text","x":0,"y":0,"width":250,"height":60,"text":"A"}],"edges":[]}"#,
        );
        s.files.insert("Empty.canvas", "");
        s.files.insert("tone.mp3", "");
        s.files.insert("clip.mp4", "");
        let m = build(
            "Self.md",
            "![[Board.canvas]]\n\n![[Empty.canvas|400]]\n\n![[tone.mp3]]\n\n![[clip.mp4]]\n\n\
             ![[tone.mp3|300]]\n\n![[Gone.canvas]]",
            &s,
        );
        match &first_embed(&m.blocks[0]).kind {
            EmbedKind::Canvas(c) => {
                assert_eq!(
                    (c.path.as_str(), c.name.as_str()),
                    ("Board.canvas", "Board")
                );
                let map = c
                    .minimap
                    .as_ref()
                    .expect("a canvas with a card has a picture");
                assert_eq!(map.cards.len(), 1);
            }
            other => panic!("{other:?}"),
        }
        // An empty file is the title alone; the size hint changes nothing.
        match &first_embed(&m.blocks[1]).kind {
            EmbedKind::Canvas(c) => assert!(c.minimap.is_none()),
            other => panic!("{other:?}"),
        }
        let media = |ix: usize| match &first_embed(&m.blocks[ix]).kind {
            EmbedKind::Audio(a) => ("audio", a.clone()),
            EmbedKind::Video(v) => ("video", v.clone()),
            other => panic!("{other:?}"),
        };
        let (kind, audio) = media(2);
        assert_eq!(kind, "audio");
        assert_eq!(audio.absolute, PathBuf::from("/vault/tone.mp3"));
        assert_eq!(media(3).0, "video");
        // Two embeds of one file are two elements, and two players: the
        // ordinal tells them apart however the note is rebuilt.
        assert_ne!(media(4).1.id, audio.id);
        assert_eq!((audio.nth, media(4).1.nth, media(3).1.nth), (0, 1, 0));
        assert_eq!(audio.owner, "Self.md");
        assert!(matches!(first_embed(&m.blocks[5]).kind, EmbedKind::Missing));
    }

    #[test]
    fn each_embed_walks_into_embedded_notes() {
        let m = build("Self.md", "![[Nester]]\n\n> ![[Field.pdf]]", &stub());
        let mut seen = Vec::new();
        each_embed(&m.blocks, &mut |embed| seen.push(embed.link.clone()));
        assert_eq!(seen, vec!["Nester", "Main.base", "Field.pdf"]);
    }

    #[test]
    fn a_base_nothing_answers_for_is_missing_rather_than_empty() {
        let stub = stub();
        let m = build("Self.md", "![[Nope.base]]\n\n![[Broken.base]]", &stub);
        // A link that resolves to no file at all, and a file that exists and
        // still answers no base: both are the embed's `Missing`.
        assert!(matches!(first_embed(&m.blocks[0]).kind, EmbedKind::Missing));
        assert!(matches!(first_embed(&m.blocks[1]).kind, EmbedKind::Missing));
        // The miss is remembered too, so a second mention asks nothing again.
        let m = build("Self.md", "![[Broken.base]]\n\n![[Broken.base]]", &stub);
        assert!(matches!(first_embed(&m.blocks[1]).kind, EmbedKind::Missing));
        assert_eq!(stub.base_calls.get(), 2, "once per model, not per embed");
    }

    /// `blocks` drops a comment block; `starts` has to drop exactly the
    /// same one, or every jump past it lands a block out.
    #[test]
    fn a_block_comment_shifts_neither_list() {
        let plain = build("Self.md", "# One\n\nbody\n\n# Two\n", &stub());
        assert_eq!(plain.blocks.len(), plain.starts.len());
        let two = plain.starts[2];
        assert!(matches!(&plain.blocks[2], RBlock::Heading { plain, .. } if plain == "Two"));

        // The same note behind a block comment: one parsed block more, the
        // same built blocks, and "Two" still the third of them.
        let text = "%%\na block comment\n%%\n\n# One\n\nbody\n\n# Two\n";
        let with_comment = build("Self.md", text, &stub());
        assert_eq!(
            with_comment.blocks.len(),
            with_comment.starts.len(),
            "{:?}",
            with_comment.blocks
        );
        assert_eq!(with_comment.blocks.len(), plain.blocks.len());
        assert!(matches!(&with_comment.blocks[2], RBlock::Heading { plain, .. } if plain == "Two"));
        // The offsets moved by the comment's length, and `block_at` follows
        // them rather than the index the parsed list would have given.
        assert!(with_comment.starts[2] > two);
        assert_eq!(
            with_comment.block_at(text.find("# Two").unwrap()),
            Some(2),
            "a jump to Two has to land on Two"
        );
    }

    /// An offset inside a footnote definition belongs to the Footnotes
    /// section, which is appended after every parsed block and so needs a
    /// start of its own.
    #[test]
    fn an_offset_in_a_definition_resolves_to_the_footnotes_block() {
        let text = "a[^1] b\n\n# H\n\n[^1]: the note\n";
        let m = build("Self.md", text, &stub());
        assert_eq!(m.blocks.len(), m.starts.len());
        let last = m.blocks.len() - 1;
        assert!(matches!(m.blocks[last], RBlock::Footnotes(_)));
        let definition = text.find("[^1]: ").unwrap();
        assert_eq!(m.footnotes, vec![definition]);
        assert_eq!(m.block_at(definition), Some(last));
    }

    /// Clicking reference `n` reveals definition `n`, not the end of the
    /// note; an inline footnote has no definition and points at itself.
    #[test]
    fn each_footnote_knows_where_its_definition_is() {
        let text = "x[^b] y^[inline] z[^a]\n\n[^a]: A text\n[^b]: B text\n";
        let m = build("Self.md", text, &stub());
        assert_eq!(
            m.footnotes,
            vec![
                text.find("[^b]: ").unwrap(),
                0,
                text.find("[^a]: ").unwrap()
            ],
            "b is 1, the inline one is 2, a is 3"
        );
    }

    #[test]
    fn footnotes_number_by_first_reference_and_collect_at_the_end() {
        let m = build(
            "Self.md",
            "x[^b] y^[inline] z[^a] again[^b] none[^zz]\n\n[^a]: A text\n[^b]: B text",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x[1] y[2] z[3] again[1] nonezz");
        assert_eq!(
            t.links.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>(),
            vec![
                LinkTarget::Footnote(1),
                LinkTarget::Footnote(2),
                LinkTarget::Footnote(3),
                LinkTarget::Footnote(1)
            ]
        );
        let RBlock::Footnotes(notes) = m.blocks.last().unwrap() else {
            panic!("{:?}", m.blocks.last())
        };
        assert_eq!(notes.len(), 3);
        assert_eq!(para_text(&notes[0].1[0]).text, "B text");
        assert_eq!(para_text(&notes[1].1[0]).text, "inline");
        assert_eq!(para_text(&notes[2].1[0]).text, "A text");
    }

    #[test]
    fn properties_lists_and_callouts() {
        let m = build(
            "Self.md",
            "---\ntitle: T\ntags: [a, b]\n---\n> [!TIP]- Fold me\n> body\n\n1. one\n2. [x] two\n\n- [ ] task",
            &stub(),
        );
        let RBlock::Properties(entries) = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0])
        };
        assert_eq!(
            entries.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
            vec!["title", "tags"]
        );
        assert_eq!(entries[0].value, PropertyValue::Text("T".into()));
        assert_eq!(
            entries[1].value,
            PropertyValue::List(vec!["a".into(), "b".into()])
        );
        match &m.blocks[1] {
            RBlock::Callout {
                kind, fold, title, ..
            } => {
                assert_eq!(*kind, "tip");
                assert_eq!(*fold, Some(true));
                assert_eq!(title.text, "Fold me");
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[2] {
            RBlock::List { items, .. } => {
                assert_eq!(items[0].number, Some(1));
                assert_eq!(items[1].number, Some(2));
                assert_eq!(items[1].task, Some('x'));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(m.starts.len(), 4);
        assert_eq!(m.block_at(0), Some(0));
        assert_eq!(m.block_at(m.starts[2] + 3), Some(2));
    }

    #[test]
    fn task_markers_carry_the_line_and_stop_at_an_embed() {
        let vault = Stub {
            files: HashMap::from([("Tasks.md", "- [ ] inner\n")]),
            base_calls: std::cell::Cell::new(0),
        };
        let m = build(
            "Self.md",
            "---\na: 1\n---\n\n- [ ] alpha\n  - [x] beta\n\n![[Tasks]]\n",
            &vault,
        );
        let RBlock::List { items, .. } = &m.blocks[1] else {
            panic!("{:?}", m.blocks[1])
        };
        assert_eq!(items[0].marker, Some(TaskMarker { line: 4, col: 2 }));
        let RBlock::List { items: nested, .. } = &items[0].children[1] else {
            panic!("{:?}", items[0].children)
        };
        assert_eq!(nested[0].marker, Some(TaskMarker { line: 5, col: 4 }));
        // The embedded item's bytes are another file's, so it carries no
        // marker and the reading view leaves its box inert.
        let RBlock::Paragraph(segments) = m.blocks.last().unwrap() else {
            panic!("{:?}", m.blocks.last())
        };
        let Segment::Embed(embed) = &segments[0] else {
            panic!("{:?}", segments[0])
        };
        let EmbedKind::Note { blocks, .. } = &embed.kind else {
            panic!("{:?}", embed.kind)
        };
        let RBlock::List { items, .. } = &blocks[0] else {
            panic!("{blocks:?}")
        };
        assert_eq!(items[0].task, Some(' '));
        assert_eq!(items[0].marker, None);
    }

    #[test]
    fn a_code_block_copies_lf_text_with_one_newline_removed() {
        let m = build("Self.md", "```js\nlet x = 1;\n\n\n```\n", &stub());
        match &m.blocks[0] {
            RBlock::Code {
                language,
                text,
                copy,
                ..
            } => {
                assert_eq!(language.as_deref(), Some("js"));
                assert_eq!(text, "let x = 1;");
                assert_eq!(copy, "let x = 1;\n\n");
            }
            other => panic!("{other:?}"),
        }
        // A CRLF file renders and copies as LF, the way Obsidian does,
        // while the file keeps its own endings.
        let m = build("Self.md", "```\r\none\r\ntwo\r\n```\r\n", &stub());
        match &m.blocks[0] {
            RBlock::Code { text, copy, .. } => {
                assert_eq!(text, "one\ntwo");
                assert_eq!(copy, "one\ntwo");
            }
            other => panic!("{other:?}"),
        }
    }

    fn widgets(src: &str, vault: &dyn EmbedSource) -> Vec<Widget> {
        let doc = parse(src);
        build_widgets("Self.md", &doc, vault, BuildOptions::default())
    }

    /// An embed of a note in a cell of a table Live Preview edits is the
    /// note, drawn in the cell, and no link: nothing of the cell's text
    /// follows anywhere, so a press on the embed opens the cell and a right
    /// click has the table's rows alone, in a callout's table too
    /// (Obsidian 1.15.1, `table-menu.mjs` `t05`, `t08`; the note's content
    /// in the cell, `embeds-odd-places.mjs`). A link beside it stays one.
    /// The reading view and a heading have the same embed.
    #[test]
    fn an_embed_in_a_live_preview_cell_is_no_link() {
        let cells = |block: &RBlock| match block {
            RBlock::Table { rows, .. } => rows[0].clone(),
            RBlock::Callout { children, .. } => match &children[0] {
                RBlock::Table { rows, .. } => rows[0].clone(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        let is_the_note = |text: &RichText| {
            assert_eq!(text.text, "\u{fffc}");
            assert!(text.links.is_empty(), "{text:?}");
            let [(_, embed)] = text.images.as_slice() else {
                panic!("one embed: {text:?}")
            };
            assert_eq!(embed.link, "Other");
            assert!(matches!(embed.kind, EmbedKind::Note { .. }), "{embed:?}");
        };
        let src = "| a | b |\n| - | - |\n| ![[Other]] | [[Other]] |\n\n> [!note] T\n> | a | b |\n> | - | - |\n> | ![[Other]] | [[Other]] |\n\n# ![[Other]]\n";
        let w = widgets(src, &stub());
        for block in [&w[0].block, &w[1].block] {
            let row = cells(block);
            is_the_note(&row[0]);
            assert_eq!(
                row[1].links,
                vec![(0..5, LinkTarget::Internal("Other".to_string()))]
            );
        }
        let reading = build("Self.md", src, &stub());
        is_the_note(&cells(&reading.blocks[0])[0]);
        let RBlock::Heading { text, .. } = &reading.blocks[2] else {
            panic!("{:?}", reading.blocks[2])
        };
        is_the_note(text);
    }

    /// Obsidian 1.15.1, `table-callout-leftovers.mjs` `l05`: a table
    /// indented by one to three spaces stays lines of text in Live
    /// Preview, and the reading view draws it as the table it is.
    #[test]
    fn live_preview_leaves_an_indented_table_as_lines() {
        for pad in [" ", "  ", "   "] {
            let src = format!("Start.\n\n{pad}| a | b |\n{pad}| - | - |\n{pad}| 1 | 2 |\n\nEnd.\n");
            assert!(widgets(&src, &stub()).is_empty(), "{pad:?}");
            let reading = build("Self.md", &src, &stub());
            assert!(
                reading
                    .blocks
                    .iter()
                    .any(|b| matches!(b, RBlock::Table { .. })),
                "{pad:?}"
            );
        }
        assert_eq!(widgets("Start.\n\n| a |\n| - |\n", &stub()).len(), 1);
    }

    /// A note embed that shares its line with words is a Live Preview
    /// widget over the embed alone, which says whether words stand before
    /// it and after it: in a heading (always a row above, as Obsidian
    /// keeps the heading's line), a paragraph, a list item's continuation,
    /// a quote and a footnote's definition. A picture beside words is the
    /// line's own and no widget, and a line has one widget at most.
    #[test]
    fn live_preview_draws_a_note_embed_that_shares_its_line() {
        let src = "## H ![[Other]] tail\n\n\
                   para ![[Other#B]] tail\n\n\
                   - item\n  ![[Other]]\n- same ![[Nope]]\n\n\
                   > quote ![[Other#B]] tail\n\n\
                   Ref[^1]\n\n[^1]: fn ![[Other]] tail\n\n\
                   # ![[Other]]\n\n\
                   ## Closed ![[Other]] ##\n\n\
                   words ![[pic.png]] words\n\n\
                   two ![[Other]] and ![[Other#B]]\n";
        let w = widgets(src, &stub());
        let seen: Vec<(&str, bool, bool)> = w
            .iter()
            .map(|w| (&src[w.span.clone()], w.before, w.after))
            .collect();
        assert_eq!(
            seen,
            [
                ("![[Other]]", true, true),
                ("![[Other#B]]", true, true),
                ("![[Other]]", false, false),
                ("![[Nope]]", true, false),
                ("![[Other#B]]", true, true),
                ("![[Other]]", true, true),
                // A heading that is only the embed keeps its row above.
                ("![[Other]]", true, false),
                // Closing hashes are not words after it.
                ("![[Other]]", true, false),
                ("![[Other]]", true, true),
            ],
            "{w:?}"
        );
        // Each is the embed the reading view draws.
        let embed = |w: &Widget| first_embed(&w.block).clone();
        assert_eq!(embedded_text(&embed(&w[0])), "first");
        assert_eq!(embedded_text(&embed(&w[1])), "second");
        assert_eq!(embed(&w[3]).kind, EmbedKind::Missing);
        // A whole-line embed is the widget it always was.
        let lone = widgets("![[Other]]\n", &stub());
        assert_eq!(lone.len(), 1);
        assert!(!lone[0].before && !lone[0].after, "{lone:?}");
    }

    #[test]
    fn live_preview_makes_a_mermaid_fence_a_widget_and_no_other_code() {
        let src = "```mermaid\nflowchart LR\n  A --> B\n```\n\n```rust\nfn x() {}\n```\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 1, "{w:?}");
        let RBlock::Code { language, text, .. } = &w[0].block else {
            panic!("{:?}", w[0].block)
        };
        assert_eq!(language.as_deref(), Some("mermaid"));
        assert_eq!(text, "flowchart LR\n  A --> B");
        assert_eq!(
            &src[w[0].span.clone()],
            "```mermaid\nflowchart LR\n  A --> B\n```"
        );
    }

    /// A fence a plugin claims is a Live Preview widget over the fence's
    /// own lines, holding what the reading view draws for it; one that
    /// fails is a widget too, and a fence nobody claims stays lines.
    #[test]
    fn live_preview_makes_a_claimed_fence_a_widget() {
        let src =
            "top\n\n```chart\r\nsales\r\n```\n\n```chart\nfail\n```\n\n```rust\nfn x() {}\n```\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(&src[w[0].span.clone()], "```chart\r\nsales\r\n```");
        let reading = build("Self.md", "```chart\nsales\n```\n", &stub());
        assert!(matches!(w[0].block, RBlock::Processed(_)), "{w:?}");
        assert_eq!(w[0].block, reading.blocks[0]);
        assert_eq!(&src[w[1].span.clone()], "```chart\nfail\n```");
        assert_eq!(
            w[1].block,
            RBlock::ProcessorError {
                source: "fail".to_string(),
                message: "bad chart".to_string(),
            }
        );
    }

    /// A claimed fence or a Mermaid diagram in a list item is a widget from
    /// its backticks, the indent left on the line, as Obsidian draws it; one
    /// under a quote stays lines, a list in a quote included, and a fence
    /// nobody claims stays lines anywhere.
    #[test]
    fn live_preview_renders_a_fence_in_a_list_item_and_not_in_a_quote() {
        let src = "- item\n\n  ```chart\n  sales\n  ```\n\n- two\n\n  ```mermaid\n  graph LR\n  A --> B\n  ```\n\n- three\n\n  ```rust\n  x\n  ```\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(&src[w[0].span.clone()], "```chart\n  sales\n  ```");
        assert!(matches!(w[0].block, RBlock::Processed(_)), "{w:?}");
        assert!(src[w[1].span.clone()].starts_with("```mermaid\n"), "{w:?}");
        assert!(is_mermaid_code(&w[1].block), "{w:?}");
        for quoted in [
            "> ```chart\n> sales\n> ```\n",
            "> ```mermaid\n> graph LR\n> ```\n",
            "> - item\n>\n>   ```chart\n>   sales\n>   ```\n",
        ] {
            let w = widgets(quoted, &stub());
            assert!(w.is_empty(), "{quoted:?}: {w:?}");
        }
    }

    fn is_mermaid_code(block: &RBlock) -> bool {
        matches!(block, RBlock::Code { language: Some(l), .. } if l == "mermaid")
    }

    #[test]
    fn live_preview_makes_a_callout_a_widget() {
        let src = "top\n\n> [!warning]- Careful\n> body\n> more\n\n> plain quote\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 1, "the plain quote is not a widget: {w:?}");
        let RBlock::Callout {
            kind,
            fold,
            title,
            children,
        } = &w[0].block
        else {
            panic!("{:?}", w[0].block)
        };
        assert_eq!(*kind, "warning");
        assert_eq!(*fold, Some(true), "`-` opens collapsed, as in Obsidian");
        assert_eq!(title.text, "Careful");
        assert_eq!(children.len(), 1);
        // The span covers every line of the callout, so Live Preview folds
        // all three away behind the widget.
        assert_eq!(
            &src[w[0].span.clone()],
            "> [!warning]- Careful\n> body\n> more"
        );
    }

    #[test]
    fn an_image_html_block_becomes_an_image_widget() {
        let w = widgets("<img src=\"pic.png\" width=\"100\" alt=\"A\">\n", &stub());
        assert_eq!(w.len(), 1);
        let RBlock::Paragraph(segs) = &w[0].block else {
            panic!("{:?}", w[0].block)
        };
        match &segs[0] {
            Segment::Embed(Embed {
                kind: EmbedKind::Image(path),
                alt,
                width,
                height,
                ..
            }) => {
                assert_eq!(path, &PathBuf::from("/vault/pic.png"));
                assert_eq!(alt, "A");
                assert_eq!((*width, *height), (Some(100.0), None));
            }
            other => panic!("{other:?}"),
        }
        // Consecutive raw imgs are one block and render as one run of
        // images; a percent-escaped src is the vault path it decodes to.
        let m = build(
            "Self.md",
            "<img src='pic.png'/>\n<img src=pic%2Epng height=50>\n",
            &stub(),
        );
        let RBlock::Paragraph(segs) = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0])
        };
        assert_eq!(segs.len(), 2);
        assert!(matches!(
            &segs[1],
            Segment::Embed(Embed {
                kind: EmbedKind::Image(_),
                height: Some(h),
                ..
            }) if *h == 50.0
        ));
    }

    /// `![alt|WxH](https://...)` is a remote image with the size read off
    /// the alt as a vault image's is; a reference image and a raw `<img>`
    /// are fetched the same way, while a URL inside a wikilink is a missing
    /// file and a protocol-relative or `file:` destination is not remote
    /// ([[Specification#Observed remote image behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
    #[test]
    fn http_images_are_remote_embeds() {
        let m = build(
            "Self.md",
            "![alt|200x100](https://e.com/x.png)\n\n\
             ![a|200](http://h/x%20y.png \"title\")\n\n\
             ![ref alt][rr]\n\n\
             [rr]: HTTPS://e.com/r.png \"Ref\"\n\n\
             <img src=\"https://e.com/raw%20x.png\" width=\"40\" alt=\"raw\">\n\n\
             ![[https://e.com/x.png]]\n\n\
             ![p](//e.com/x.png)\n",
            &stub(),
        );
        let remote = |ix: usize| {
            let e = first_embed(&m.blocks[ix]);
            match &e.kind {
                EmbedKind::Remote(url) => (url.as_str(), e.alt.as_str(), e.width, e.height),
                other => panic!("block {ix}: {other:?}"),
            }
        };
        assert_eq!(
            remote(0),
            ("https://e.com/x.png", "alt", Some(200.), Some(100.))
        );
        // The URL is requested as written: no percent-decoding.
        assert_eq!(remote(1), ("http://h/x%20y.png", "a", Some(200.), None));
        assert_eq!(remote(2), ("HTTPS://e.com/r.png", "ref alt", None, None));
        assert_eq!(
            remote(3),
            ("https://e.com/raw%20x.png", "raw", Some(40.), None)
        );
        assert!(matches!(first_embed(&m.blocks[4]).kind, EmbedKind::Missing));
        // `//host` resolves against `app://` in Obsidian and loads nothing:
        // a vault path that names no file, never a request.
        assert!(matches!(first_embed(&m.blocks[5]).kind, EmbedKind::Missing));
        // Each stands alone in its paragraph, so Live Preview draws each.
        let src = "![alt](https://e.com/x.png)\n\n![r][rr]\n\n[rr]: https://e.com/r.png\n";
        let w = widgets(src, &stub());
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w
            .iter()
            .all(|w| matches!(&first_embed(&w.block).kind, EmbedKind::Remote(_))));
    }

    /// Every remote image of a note is in `Model::remote`, wherever it
    /// stands, with the block it is in; a vault image, a wikilink embed of
    /// a URL and a protocol-relative one are not (nothing is requested for
    /// them).
    #[test]
    fn the_model_lists_its_remote_images() {
        let src = "# Head ![h](https://e.com/h.png)\n\n\
                   Text ![p](http://e.com/p.png) and ![p2](http://e.com/p.png)\n\n\
                   | a | b |\n| - | - |\n| ![c](https://e.com/c.png) | x |\n\n\
                   - item\n  - ![l](https://e.com/l.png)\n\n\
                   > [!note] ![t](https://e.com/t.png)\n> ![q](https://e.com/q.png)\n\n\
                   ![[https://e.com/w.png]] ![v](pic.png) ![s](//e.com/s.png)\n";
        let m = build("Self.md", src, &stub());
        let urls: Vec<&str> = m.remote.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://e.com/h.png",
                "http://e.com/p.png",
                "http://e.com/p.png",
                "https://e.com/c.png",
                "https://e.com/l.png",
                "https://e.com/t.png",
                "https://e.com/q.png",
            ]
        );
        // The two in one paragraph share its block; the heading's is apart.
        assert_eq!(m.remote[1].block, m.remote[2].block);
        assert_ne!(m.remote[0].block, m.remote[1].block);
        let mut from_blocks = Vec::new();
        remote_urls(&m.blocks, &mut from_blocks);
        assert_eq!(from_blocks, urls);
    }

    /// A rebuild draws afresh only the remote images of a block whose source
    /// changed (or that is new): Obsidian's reading view asked again for a
    /// failed image when its paragraph changed and not when another line of
    /// the note did, nor when a block was added before it.
    #[test]
    fn a_rebuild_redraws_the_remote_images_of_changed_blocks() {
        let before = "Intro.\n\n![a](http://h/a.png)\n\nText ![b](http://h/b.png)\n";
        let old = build("Self.md", before, &stub());
        let same = build("Self.md", before, &stub());
        assert!(changed_remote_images(&old, &same).is_empty());
        // Another paragraph changed, and a block added above.
        let elsewhere = build(
            "Self.md",
            "# New\n\nIntro, changed.\n\n![a](http://h/a.png)\n\nText ![b](http://h/b.png)\n",
            &stub(),
        );
        assert!(changed_remote_images(&old, &elsewhere).is_empty());
        // The alt of one image changed: its block, and only its.
        let alt = build(
            "Self.md",
            "Intro.\n\n![a2](http://h/a.png)\n\nText ![b](http://h/b.png)\n",
            &stub(),
        );
        assert_eq!(changed_remote_images(&old, &alt), ["http://h/a.png"]);
        // Text typed beside the other image changes its paragraph.
        let beside = build(
            "Self.md",
            "Intro.\n\n![a](http://h/a.png)\n\nText, more ![b](http://h/b.png)\n",
            &stub(),
        );
        assert_eq!(changed_remote_images(&old, &beside), ["http://h/b.png"]);
        // A new image is drawn afresh too.
        let added = build(
            "Self.md",
            "Intro.\n\n![a](http://h/a.png)\n\nText ![b](http://h/b.png)\n\n![c](http://h/c.png)\n",
            &stub(),
        );
        assert_eq!(changed_remote_images(&old, &added), ["http://h/c.png"]);
    }

    /// An image alone in a list item or a quote is a widget of its own,
    /// spanning the embed and not the marker before it, at any depth; one
    /// sharing its paragraph with text is not, and nothing inside a
    /// callout is, the callout being a widget whole
    /// ([[Specification#Image embeds nested in lists and quotes, Obsidian 1.15.0]]).
    #[test]
    fn an_image_alone_in_a_list_item_or_quote_is_a_widget() {
        let src = "- ![[pic.png]]\n\
                   - text ![[pic.png]]\n\
                   - item\n\
                   \n  ![[pic.png|60]]\n\
                   \n1. ![x](pic.png)\n   - [ ] ![r](https://e.com/r.png)\n\
                   \n> ![[pic.png]]\n> > ![[pic.png]]\n\
                   \n> [!note]\n> ![[pic.png]]\n";
        let w = widgets(src, &stub());
        let shown: Vec<(&str, &str)> = w
            .iter()
            .map(|w| {
                let line_start = src[..w.span.start].rfind('\n').map_or(0, |i| i + 1);
                (&src[line_start..w.span.start], &src[w.span.clone()])
            })
            .collect();
        assert_eq!(
            shown,
            vec![
                ("- ", "![[pic.png]]"),
                ("  ", "![[pic.png|60]]"),
                ("1. ", "![x](pic.png)"),
                ("   - [ ] ", "![r](https://e.com/r.png)"),
                ("> ", "![[pic.png]]"),
                ("> > ", "![[pic.png]]"),
                ("", "> [!note]\n> ![[pic.png]]"),
            ]
        );
        assert!(matches!(first_embed(&w[1].block).width, Some(60.)));
        assert!(matches!(
            first_embed(&w[3].block).kind,
            EmbedKind::Remote(_)
        ));
    }

    /// An embed with a line to itself inside a longer paragraph is a widget
    /// over that line alone; one sharing its line with text is not.
    #[test]
    fn an_embed_on_its_own_line_of_a_paragraph_is_a_widget() {
        let src = "![[pic.png]]\n#day4 \n\nbefore\n  ![[pic.png|60]]\nafter ![[pic.png]]\n";
        let w = widgets(src, &stub());
        let shown: Vec<&str> = w.iter().map(|w| &src[w.span.clone()]).collect();
        assert_eq!(shown, vec!["![[pic.png]]", "![[pic.png|60]]"]);
        assert!(matches!(first_embed(&w[1].block).width, Some(60.)));
    }

    #[test]
    fn other_html_blocks_stay_source() {
        // A mixed block reaches the builder as the same `HtmlBlock` and is
        // not something the renderer can draw, so it keeps its raw text and
        // never folds its lines. (A comment, a script and a remote `<img>`
        // used to be in this list; the first two draw nothing at all now and
        // the last is fetched -- see the tests around this one.)
        let src = "<img src=\"pic.png\" width=\"50%\">\n";
        assert!(widgets(src, &stub()).is_empty(), "{src:?} became a widget");
        let m = build("Self.md", src, &stub());
        assert!(
            matches!(&m.blocks[0], RBlock::Html(_)),
            "{src:?} -> {:?}",
            m.blocks[0]
        );
    }

    /// A raw `<table>` is drawn as a table in the reading view -- the first
    /// row of `<th>` as the header, Markdown in a cell literal, `align` on
    /// the first row's cells as the column's alignment -- and stays source
    /// in Live Preview, which never makes a raw table a widget (probe of
    /// 2026-11-04).
    #[test]
    fn a_raw_table_is_a_table_in_reading_and_source_in_live_preview() {
        let src = "<table>\n<tr><th>H1</th><th align=\"right\">H2</th></tr>\n<tr><td>a</td><td><b>b</b> **md**</td></tr>\n</table>\n";
        assert!(widgets(src, &stub()).is_empty());
        let m = build("Self.md", src, &stub());
        let RBlock::Table {
            alignments,
            header,
            rows,
            spans,
            ..
        } = &m.blocks[0]
        else {
            panic!("{:?}", m.blocks[0]);
        };
        let texts = |row: &[RichText]| row.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(header), ["H1", "H2"]);
        assert_eq!(rows.len(), 1);
        assert_eq!(texts(&rows[0]), ["a", "b **md**"]);
        let bold = InlineStyle {
            bold: true,
            ..InlineStyle::default()
        };
        assert_eq!(rows[0][1].runs, vec![(0..1, bold)]);
        assert_eq!(alignments, &[Alignment::None, Alignment::Right]);
        assert!(spans.is_empty(), "a raw table is not edited in place");

        // No `<th>` row: no header, and a ragged row is padded to the
        // widest. `<thead>` makes its row the header whatever its cells.
        let m = build(
            "Self.md",
            "<table><tr><td>c</td></tr><tr><td>d</td><td>e</td></tr></table>\n",
            &stub(),
        );
        let RBlock::Table { header, rows, .. } = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0]);
        };
        assert!(header.is_empty());
        assert_eq!(texts(&rows[0]), ["c", ""]);
        assert_eq!(texts(&rows[1]), ["d", "e"]);
        let m = build(
            "Self.md",
            "<table border=\"1\"><thead><tr><td>L</td></tr></thead><tbody><tr><th>x</th></tr></tbody></table>\n",
            &stub(),
        );
        let RBlock::Table { header, rows, .. } = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0]);
        };
        assert_eq!(texts(header), ["L"]);
        // A `<th>` in the body is bold, the header's weight.
        assert_eq!(rows[0][0].runs, vec![(0..1, bold)]);

        // A table in a cell is more than the grid holds: source.
        let m = build(
            "Self.md",
            "<table><tr><td><table><tr><td>x</td></tr></table></td></tr></table>\n",
            &stub(),
        );
        assert!(matches!(&m.blocks[0], RBlock::Html(_)), "{:?}", m.blocks[0]);
    }

    /// Live Preview's inline element: rendered with its content literal,
    /// or nothing for what it cannot draw.
    #[test]
    fn an_inline_element_widget_keeps_its_content_literal() {
        let w = html_inline_widget("<b>**md** inside</b>").unwrap();
        assert_eq!(w.text, "**md** inside");
        assert!(w.runs.iter().all(|(_, s)| s.bold));
        assert_eq!(
            html_inline_widget("<b><i>both</i></b>").unwrap().text,
            "both"
        );
        assert!(html_inline_widget("<script>x</script>").is_none());
        assert!(html_inline_widget("<foo>x</foo>").is_none());
        assert!(html_inline_widget("<b>a<br>b</b>").is_none());
        assert!(html_inline_widget("<span></span>").is_none());
    }

    /// A raw `<pre>` is a wrapped code block whose copy button needs a
    /// `<code>` child; a `<details>` folds its summary over its body; a
    /// container keeps its content as a paragraph
    /// ([[Specification#`<pre>`]] and the sanitizer table).
    #[test]
    fn pre_details_and_containers_render_rather_than_showing_source() {
        let m = build(
            "Self.md",
            "<pre>**not bold** &amp; two  spaces\n  indented</pre>\n",
            &stub(),
        );
        match &m.blocks[0] {
            RBlock::Code {
                text,
                wrap,
                copyable,
                language,
                ..
            } => {
                assert_eq!(text, "**not bold** & two  spaces\n  indented");
                assert!(*wrap && !*copyable);
                assert_eq!(*language, None);
            }
            other => panic!("{other:?}"),
        }
        let m = build("Self.md", "<pre><code>let x = 1;\n</code></pre>\n", &stub());
        match &m.blocks[0] {
            RBlock::Code { text, copyable, .. } => {
                assert_eq!(text, "let x = 1;");
                assert!(*copyable);
            }
            other => panic!("{other:?}"),
        }
        let m = build(
            "Self.md",
            "<details open>\n<summary>More <b>here</b></summary>\nThe <i>body</i>.\n</details>\n",
            &stub(),
        );
        match &m.blocks[0] {
            RBlock::Details {
                open,
                summary,
                body,
                ..
            } => {
                assert!(*open);
                assert_eq!(summary.text, "More here");
                assert!(summary
                    .runs
                    .iter()
                    .any(|(r, s)| s.bold && &summary.text[r.clone()] == "here"));
                assert_eq!(body.len(), 1);
                match &body[0] {
                    RBlock::Paragraph(segments) => match &segments[0] {
                        Segment::Text(rich) => assert_eq!(rich.text, "The body."),
                        other => panic!("{other:?}"),
                    },
                    other => panic!("{other:?}"),
                }
            }
            other => panic!("{other:?}"),
        }
        let m = build(
            "Self.md",
            "<div class=\"x\">mixed <b>bold</b> &amp; plain</div>\n",
            &stub(),
        );
        match &m.blocks[0] {
            RBlock::Paragraph(segments) => match &segments[0] {
                Segment::Text(rich) => assert_eq!(rich.text, "mixed bold & plain"),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
        // Each of those is a widget in Live Preview; a table stays source.
        assert_eq!(widgets("<pre>x</pre>\n", &stub()).len(), 1);
        assert_eq!(
            widgets("<details><summary>s</summary>b</details>\n", &stub()).len(),
            1
        );
        assert_eq!(widgets("<center>c</center>\n", &stub()).len(), 1);
        assert!(widgets("<table><tr><td>c</td></tr></table>\n", &stub()).is_empty());
    }

    /// Obsidian's sanitizer takes a `<script>` out whole and keeps what
    /// follows it, and no DOM paints a comment node: either one drawn as
    /// muted source is the one case where that fallback is wrong rather
    /// than merely plain.
    #[test]
    fn a_comment_or_script_block_draws_nothing() {
        for src in [
            "<!-- a comment -->\n",
            "<!-- one --> <!-- two -->\n",
            "<script>window.x = 1</script>\n",
            "<script type=\"text/javascript\">a > b;</script>\n",
            "<script>a</script>\n<!-- and a comment -->\n",
            // Unterminated: the rest of the block goes with it, as a
            // parser reading to the end of its input does.
            "<!-- never closed\n",
            "<script>never closed\n",
            // The closing tag may carry whitespace before its `>`.
            "<script>x</script >\n",
        ] {
            let m = build("Self.md", src, &stub());
            assert!(m.blocks.is_empty(), "{src:?} -> {:?}", m.blocks);
            assert!(widgets(src, &stub()).is_empty(), "{src:?} became a widget");
        }
        // The text after a script is its own block and still renders, and
        // the block offsets stay in step with the blocks kept.
        let m = build("Self.md", "<script>x</script>\n\nafter\n", &stub());
        assert_eq!(m.blocks.len(), 1);
        assert!(
            matches!(&m.blocks[0], RBlock::Paragraph(_)),
            "{:?}",
            m.blocks[0]
        );
        assert_eq!(m.starts.len(), 1);
        // A comment beside a container drops out and the container draws
        // its content, the way the inline overlay reads a comment.
        for src in [
            "<!-- a comment --><div>x</div>\n",
            "<div>x</div>\n<!-- a comment -->\n",
        ] {
            let m = build("Self.md", src, &stub());
            match &m.blocks[0] {
                RBlock::Paragraph(segments) => match &segments[0] {
                    Segment::Text(rich) => assert_eq!(rich.text.trim(), "x", "{src:?}"),
                    other => panic!("{src:?} -> {other:?}"),
                },
                other => panic!("{src:?} -> {other:?}"),
            }
        }
    }

    #[test]
    fn markdown_image_size_hints_match_the_wikilink_form() {
        let m = build(
            "Self.md",
            "![a|100](pic.png)\n\n![a|200x100](pic.png)\n\n![a](pic.png)\n\n\
             ![a|wide](pic.png)\n\n![[pic.png|wide|100]]",
            &stub(),
        );
        let e = |ix: usize| {
            let e = first_embed(&m.blocks[ix]);
            assert!(matches!(e.kind, EmbedKind::Image(_)), "{e:?}");
            (e.alt.as_str(), e.width, e.height)
        };
        assert_eq!(e(0), ("a", Some(100.), None));
        assert_eq!(e(1), ("a", Some(200.), Some(100.)));
        assert_eq!(e(2), ("a", None, None));
        // A part that is not a size stays in the alt rather than vanishing.
        assert_eq!(e(3), ("a|wide", None, None));
        // The wikilink spelling goes through the same split.
        assert_eq!(e(4), ("wide", Some(100.), None));
    }

    /// The text of the first paragraph of an embedded note.
    fn embedded_text(embed: &Embed) -> &str {
        match &embed.kind {
            EmbedKind::Note { blocks, .. } => blocks
                .iter()
                .find_map(|b| match b {
                    RBlock::Paragraph(segs) => segs.iter().find_map(|s| match s {
                        Segment::Text(t) => Some(t.text.as_str()),
                        _ => None,
                    }),
                    _ => None,
                })
                .unwrap_or(""),
            other => panic!("not a note: {other:?}"),
        }
    }

    /// Obsidian 1.15.1 draws `![[Note]]`, `![[Note#Heading]]` and
    /// `![[Note#^block]]` as the note wherever they are written, a block
    /// between the words before and the words after: in a heading, a table
    /// cell and a callout's title (where the model keeps it in the text, at
    /// a placeholder), and in a list item's continuation, a quote and a
    /// footnote's definition (where the paragraph is cut around it). A
    /// note that is not there is an embed too, not a link.
    #[test]
    fn a_note_embed_is_the_note_wherever_it_is_written() {
        let m = build(
            "Self.md",
            "## H ![[Other]] tail\n\n| a |\n| --- |\n| c ![[Other#B]] d |\n\n\
             > [!note] T ![[Other#^blk]] tail\n> body\n\n\
             - item\n  ![[Other]]\n- same ![[Nope]] tail\n\n\
             > quote ![[Other#B]] tail\n\nRef[^1]\n\n[^1]: fn ![[Other]] tail\n\n\
             ### ![[Nope]] and **![[Other#B]]**",
            &stub(),
        );
        // In a text: one placeholder, the embed beside it, and no link.
        let in_text = |text: &RichText, shown: &str| -> Embed {
            assert_eq!(text.text, shown);
            assert!(text.links.is_empty(), "{:?}", text.links);
            let [(range, embed)] = text.images.as_slice() else {
                panic!("one embed: {:?}", text.images)
            };
            assert_eq!(&text.text[range.clone()], "\u{fffc}");
            assert!(!embed.is_inline_image());
            embed.clone()
        };
        match &m.blocks[0] {
            RBlock::Heading { text, plain, .. } => {
                let e = in_text(text, "H \u{fffc} tail");
                assert_eq!(e.link, "Other");
                assert_eq!(embedded_text(&e), "first");
                // The outline's name for the heading is its words.
                assert!(!plain.contains('\u{fffc}'), "{plain:?}");
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[1] {
            RBlock::Table { rows, .. } => {
                let e = in_text(&rows[0][0], "c \u{fffc} d");
                assert_eq!(e.link, "Other#B");
                assert_eq!(embedded_text(&e), "second");
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[2] {
            RBlock::Callout { title, .. } => {
                let e = in_text(title, "T \u{fffc} tail");
                assert_eq!(embedded_text(&e), "second");
            }
            other => panic!("{other:?}"),
        }
        // In a paragraph, wherever the paragraph is: text, embed, text.
        let cut = |block: &RBlock| -> (String, Embed, String) {
            let RBlock::Paragraph(segs) = block else {
                panic!("{block:?}")
            };
            let text = |s: Option<&Segment>| match s {
                Some(Segment::Text(t)) => t.text.trim().to_string(),
                None => String::new(),
                other => panic!("{other:?}"),
            };
            let Some(Segment::Embed(embed)) = segs.get(1) else {
                panic!("{segs:?}")
            };
            assert!(segs.len() <= 3, "{segs:?}");
            (text(segs.first()), embed.clone(), text(segs.get(2)))
        };
        match &m.blocks[3] {
            RBlock::List { items, .. } => {
                let (before, e, after) = cut(&items[0].children[0]);
                assert_eq!((before.as_str(), after.as_str()), ("item", ""));
                assert_eq!(embedded_text(&e), "first");
                let (before, e, after) = cut(&items[1].children[0]);
                assert_eq!((before.as_str(), after.as_str()), ("same", "tail"));
                assert_eq!(e.kind, EmbedKind::Missing);
                assert_eq!(e.link, "Nope");
            }
            other => panic!("{other:?}"),
        }
        match &m.blocks[4] {
            RBlock::Quote(children) => {
                let (before, e, after) = cut(&children[0]);
                assert_eq!((before.as_str(), after.as_str()), ("quote", "tail"));
                assert_eq!(embedded_text(&e), "second");
            }
            other => panic!("{other:?}"),
        }
        match m.blocks.last().unwrap() {
            RBlock::Footnotes(notes) => {
                let (before, e, after) = cut(&notes[0].1[0]);
                assert_eq!((before.as_str(), after.as_str()), ("fn", "tail"));
                assert_eq!(embedded_text(&e), "first");
            }
            other => panic!("{other:?}"),
        }
        // A missing note and one inside emphasis, both in one heading.
        match &m.blocks[6] {
            RBlock::Heading { text, .. } => {
                assert_eq!(text.text, "\u{fffc} and \u{fffc}");
                assert_eq!(text.images[0].1.kind, EmbedKind::Missing);
                assert_eq!(embedded_text(&text.images[1].1), "second");
            }
            other => panic!("{other:?}"),
        }
        // Every one of them is in the walk the dumps and the canvas share.
        let mut links = Vec::new();
        each_embed(&m.blocks, &mut |e| links.push(e.link.clone()));
        assert_eq!(
            links,
            [
                "Other",
                "Other#B",
                "Other#^blk",
                "Other",
                "Nope",
                "Other#B",
                "Nope",
                "Other#B",
                "Other"
            ]
        );
    }

    /// A note that embeds itself in its own heading stops where one that
    /// embeds itself in a paragraph stops.
    #[test]
    fn a_note_embedded_in_a_heading_nests_no_deeper_than_any_other() {
        let mut stub = stub();
        stub.files.insert("Head.md", "# top ![[Head]]");
        let m = build("Head.md", "# top ![[Head]]", &stub);
        let mut depth = 0;
        let mut blocks = &m.blocks;
        loop {
            let RBlock::Heading { text, .. } = &blocks[0] else {
                panic!("{:?}", blocks[0])
            };
            match &text.images[0].1.kind {
                EmbedKind::Note { blocks: inner, .. } => {
                    depth += 1;
                    blocks = inner;
                }
                EmbedKind::TooDeep => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(depth, MAX_EMBED_DEPTH - 1);
    }

    /// The style of the run holding `word`, or plain when no run does.
    fn style_at(t: &RichText, word: &str) -> InlineStyle {
        let at = t
            .text
            .find(word)
            .unwrap_or_else(|| panic!("{word:?} not in {:?}", t.text));
        t.runs
            .iter()
            .find(|(r, _)| r.contains(&at))
            .map(|(_, s)| *s)
            .unwrap_or_default()
    }

    fn only(f: fn(&mut InlineStyle)) -> InlineStyle {
        let mut s = InlineStyle::default();
        f(&mut s);
        s
    }

    #[test]
    fn inline_html_tags_become_styles() {
        let m = build(
            "Self.md",
            "a <b>b</b> <strong>s</strong> <i>i</i> <em>e</em> <s>x</s> <del>d</del> \
             <STRIKE>k</STRIKE> <mark>m</mark> <u>u</u> <kbd>K</kbd> <sup>2</sup> <sub>0</sub>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a b s i e x d k m u K 2 0");
        assert_eq!(style_at(t, "a"), InlineStyle::default());
        assert_eq!(style_at(t, "b"), only(|s| s.bold = true));
        assert_eq!(style_at(t, "s"), only(|s| s.bold = true));
        assert_eq!(style_at(t, "i"), only(|s| s.italic = true));
        assert_eq!(style_at(t, "e"), only(|s| s.italic = true));
        assert_eq!(style_at(t, "x"), only(|s| s.strike = true));
        assert_eq!(style_at(t, "d"), only(|s| s.strike = true));
        assert_eq!(style_at(t, "k"), only(|s| s.strike = true));
        assert_eq!(style_at(t, "m"), only(|s| s.highlight = true));
        assert_eq!(style_at(t, "u"), only(|s| s.underline = true));
        assert_eq!(style_at(t, "K"), only(|s| s.kbd = true));
        assert_eq!(style_at(t, "2"), only(|s| s.sup = true));
        assert_eq!(style_at(t, "0"), only(|s| s.sub = true));
        assert!(t.runs.iter().all(|(_, s)| !s.html), "{:?}", t.runs);
        let m = build("Self.md", "a <code>c</code> <big>B</big>", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(
            style_at(t, "c"),
            only(|s| {
                s.code = true;
                s.html_code = true;
            })
        );
        assert_eq!(style_at(t, "B"), only(|s| s.big = true));
    }

    /// What Chromium's own sheet gives the three tags Obsidian's leaves
    /// alone (computed styles of 2026-11-15, both views and both themes):
    /// `<samp>` and `<tt>` are `monospace` at 16 px with no box, `<var>` is
    /// italic; and a style on them still applies over that.
    #[test]
    fn samp_and_tt_are_monospace_and_var_is_italic() {
        let m = build(
            "Self.md",
            "<samp>s</samp> <tt>t</tt> <var>v</var> <SAMP>S</SAMP> \
             <var style=\"font-style: normal\">n</var> <samp><b>b</b></samp>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "s t v S n b");
        assert_eq!(style_at(t, "s"), only(|s| s.mono = true));
        assert_eq!(style_at(t, "t"), only(|s| s.mono = true));
        assert_eq!(style_at(t, "S"), only(|s| s.mono = true));
        assert_eq!(style_at(t, "v"), only(|s| s.italic = true));
        assert_eq!(style_at(t, "n"), InlineStyle::default());
        assert_eq!(
            style_at(t, "b"),
            only(|s| {
                s.mono = true;
                s.bold = true;
            })
        );
        // At the text's own size: no placeholder, and the monospace face.
        assert_eq!(style_at(t, "s").script(), None);
        assert!(style_at(t, "s").monospace());
        assert!(!style_at(t, "v").monospace());
    }

    /// `<kbd>` and an HTML `<code>` are 14 px over the 16 px body and
    /// 13.125 px over 15 px (`--code-size`, probes of 2026-11-15 and
    /// earlier), on the baseline; Markdown's backticks keep their size
    /// here, and a `<kbd>` in a `<sup>` is seven eighths of the raised size.
    #[test]
    fn kbd_and_html_code_are_set_at_the_code_size() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let m = build("Self.md", "<kbd>K</kbd> <code>c</code> `m`", &stub());
        let t = para_text(&m.blocks[0]);
        for word in ["K", "c"] {
            let sc = style_at(t, word).script().unwrap();
            let (size, rise) = sc.at(16.);
            assert!(near(size, 14.) && rise == 0., "{word}: {size} {rise}");
            let (size, _) = sc.at(15.);
            assert!(near(size, 13.125), "{word}: {size}");
        }
        assert!(style_at(t, "m").code);
        assert_eq!(style_at(t, "m").script(), None);
        let raised = only(|s| {
            s.sup = true;
            s.kbd = true;
        })
        .script()
        .unwrap();
        let (size, rise) = raised.at(16.);
        assert!(near(size, 16. * 5. / 6. * 7. / 8.), "{size}");
        assert!(near(rise, 6.333), "{rise}");
    }

    /// Live Preview's widget sits outside `.markdown-rendered`: its
    /// `<code>` is Chromium's 16 px `monospace` with no box, where `<kbd>`
    /// keeps the theme's box and size (probe of 2026-11-15).
    #[test]
    fn live_previews_html_code_is_plain_monospace() {
        let w = html_inline_widget("<code>c</code>").unwrap();
        assert_eq!(w.runs, vec![(0..1, only(|s| s.mono = true))]);
        assert_eq!(w.runs[0].1.script(), None);
        let w = html_inline_widget("<kbd>K</kbd>").unwrap();
        assert_eq!(w.runs, vec![(0..1, only(|s| s.kbd = true))]);
        let w = html_inline_widget("<tt>t</tt>").unwrap();
        assert_eq!(w.runs, vec![(0..1, only(|s| s.mono = true))]);
    }

    /// A `var(--…)` colour is read from the theme when it is drawn, as
    /// Obsidian 1.15.1 computed it (probe of 2026-12-24): the light and the
    /// dark theme answer differently, a snippet's own property is read
    /// with its name's case (`--Mine` is not `--mine`), a fallback is taken
    /// when the property is missing, a missing one with none leaves the
    /// run's colour alone, and a `var()` inside `rgba()` resolves too.
    #[test]
    fn a_var_colour_follows_the_theme() {
        use crate::theme::Theme;
        let m = build(
            "Self.md",
            "<span style=\"color: var(--text-normal)\">a</span> \
             <span style=\"color: var(--nope, #00ff00)\">b</span> \
             <span style=\"color: var(--nope)\">c</span> \
             <span style=\"background-color: var(--Mine)\">d</span> \
             <font color=\"var(--nope, red)\">e</font> \
             <span style=\"color: VAR(--text-normal)\">f</span> \
             <span style=\"color: rgba(var(--my-rgb), 0.5)\">g</span> \
             <span style=\"color: var(--mine)\">h</span>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        let color = |w: &str| style_at(t, w).color.unwrap();
        assert_eq!(color("a"), CssColor::Var("var(--text-normal)"));
        let (dark, light) = (Theme::dark(), Theme::light());
        let hex = |c: gpui::Hsla| {
            let r = gpui::Rgba::from(c);
            let byte = |v: f32| ((v * 255.).round() as u32) & 0xff;
            byte(r.r) << 24 | byte(r.g) << 16 | byte(r.b) << 8 | byte(r.a)
        };
        assert_eq!(
            color("a").resolve(&dark.vars),
            Some(hex(dark.tokens.text_normal))
        );
        assert_eq!(
            color("a").resolve(&light.vars),
            Some(hex(light.tokens.text_normal))
        );
        assert_ne!(
            color("a").resolve(&dark.vars),
            color("a").resolve(&light.vars)
        );
        assert_eq!(
            color("f").resolve(&dark.vars),
            color("a").resolve(&dark.vars)
        );
        assert_eq!(color("b").resolve(&dark.vars), Some(0x00ff00ff));
        assert_eq!(color("c").resolve(&dark.vars), None);
        // `<font color>` is HTML's legacy colour, which reads no `var()`.
        assert_eq!(style_at(t, "e").color, None);
        // A custom property's name keeps its case, as CSS reads it.
        let config = scoria_formats::config::AppearanceConfig::default();
        let themed = Theme::from_sources(
            &config,
            true,
            &["body { --Mine: #123456; --text-normal: #abcdef; --my-rgb: 255, 255, 255 }".into()],
        );
        let bg = style_at(t, "d").background.unwrap();
        assert_eq!(bg.resolve(&themed.vars), Some(0x123456ff));
        assert_eq!(bg.resolve(&dark.vars), None);
        assert_eq!(color("h").resolve(&themed.vars), None);
        assert_eq!(color("g").resolve(&themed.vars), Some(0xffffff80));
        assert_eq!(color("a").resolve(&themed.vars), Some(0xabcdefff));
        // A literal needs no theme.
        assert_eq!(
            CssColor::Rgba(0xff0000ff).resolve(&Default::default()),
            Some(0xff0000ff)
        );
    }

    #[test]
    fn inline_html_nests_drops_wrappers_and_ignores_a_stray_closer() {
        let m = build(
            "Self.md",
            "<u><b>x</b>y</u></b>z<!-- gone --><span class=\"c\">w</span><div>v</div>\
             <font color=\"red\">f</font><center>c</center><small>s</small><p>p</p>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "xyzwvfcsp");
        assert_eq!(
            t.runs,
            vec![
                (
                    0..1,
                    only(|s| {
                        s.underline = true;
                        s.bold = true;
                    })
                ),
                (1..2, only(|s| s.underline = true)),
                // `<font color>` is the colour; `<small>` its size.
                (5..6, only(|s| s.color = Some(CssColor::Rgba(0xff0000ff)))),
                (7..8, only(|s| s.small = true)),
            ]
        );
    }

    /// The five properties of an inline `style` Scoria draws, as Obsidian
    /// 1.15.0 computed them (probe of 2026-11-15): named, hex, `rgb()` and
    /// `hsl()` colours, `background` as well as `background-color`, weight,
    /// slant and line; a `var()` colour is kept for the theme to answer
    /// (`a_var_colour_follows_the_theme`); a size and a `<span>`'s stray
    /// `color` attribute are dropped.
    #[test]
    fn an_inline_style_attribute_colours_and_weights_its_text() {
        let m = build(
            "Self.md",
            "<span style=\"color: red\">a</span> <span style=\"color:#00ff00\">b</span> \
             <span style=\"background-color: yellow\">c</span> <span style=\"font-weight: bold\">d</span> \
             <span style=\"font-style: italic\">e</span> <span style=\"text-decoration: underline\">f</span> \
             <span style=\"text-decoration: line-through\">g</span> <span style=\"color: rgb(0, 0, 255)\">h</span> \
             <span style=\"color: hsl(120, 100%, 25%)\">i</span> <span style=\"color: var(--text-accent)\">j</span> \
             <span style=\"font-size: 20px\">k</span> <b style=\"color: red; font-weight: normal\">l</b> \
             <span style=\"COLOR: RebeccaPurple !important; color: nope\">m</span> <span style=\"background: orange\">n</span> \
             <span color=\"red\">o</span> <u style=\"text-decoration: none\">p</u>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(
            style_at(t, "a"),
            only(|s| s.color = Some(CssColor::Rgba(0xff0000ff)))
        );
        assert_eq!(
            style_at(t, "b"),
            only(|s| s.color = Some(CssColor::Rgba(0x00ff00ff)))
        );
        assert_eq!(
            style_at(t, "c"),
            only(|s| s.background = Some(CssColor::Rgba(0xffff00ff)))
        );
        assert_eq!(style_at(t, "d"), only(|s| s.bold = true));
        assert_eq!(style_at(t, "e"), only(|s| s.italic = true));
        assert_eq!(style_at(t, "f"), only(|s| s.underline = true));
        assert_eq!(style_at(t, "g"), only(|s| s.strike = true));
        assert_eq!(
            style_at(t, "h"),
            only(|s| s.color = Some(CssColor::Rgba(0x0000ffff)))
        );
        assert_eq!(
            style_at(t, "i"),
            only(|s| s.color = Some(CssColor::Rgba(0x008000ff)))
        );
        assert_eq!(
            style_at(t, "j"),
            only(|s| s.color = Some(CssColor::Var("var(--text-accent)")))
        );
        assert_eq!(style_at(t, "k"), InlineStyle::default());
        // The attribute wins over the tag's own weight.
        assert_eq!(
            style_at(t, "l"),
            only(|s| s.color = Some(CssColor::Rgba(0xff0000ff)))
        );
        assert_eq!(
            style_at(t, "m"),
            only(|s| s.color = Some(CssColor::Rgba(0x663399ff)))
        );
        assert_eq!(
            style_at(t, "n"),
            only(|s| s.background = Some(CssColor::Rgba(0xffa500ff)))
        );
        assert_eq!(style_at(t, "o"), InlineStyle::default());
        assert_eq!(style_at(t, "p"), InlineStyle::default());
    }

    /// Chromium's numbers for `font-size: smaller`/`larger` and
    /// `vertical-align: super`/`sub`, which Obsidian 1.15.0 computed over
    /// a 16 px body and a 23.392 px heading (probe of 2026-11-15).
    #[test]
    fn scripts_shrink_and_rise_the_way_chromium_does() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.02;
        let sup = only(|s| s.sup = true).script().unwrap();
        let (size, rise) = sup.at(16.);
        assert!(near(size, 13.333) && near(rise, 6.328), "{size} {rise}");
        let (size, rise) = sup.at(23.392);
        assert!(near(size, 19.493) && near(rise, 8.797), "{size} {rise}");
        let (size, rise) = only(|s| s.sub = true).script().unwrap().at(16.);
        assert!(near(size, 13.333) && near(rise, -4.187), "{size} {rise}");
        let (size, rise) = only(|s| s.small = true).script().unwrap().at(16.);
        assert!(near(size, 13.333) && rise == 0., "{size} {rise}");
        let (size, rise) = only(|s| s.big = true).script().unwrap().at(16.);
        assert!(near(size, 19.2) && rise == 0., "{size} {rise}");
        // A footnote reference is a `<sup>` in Obsidian's reading view.
        assert_eq!(only(|s| s.footnote = true).script(), Some(sup));
        assert_eq!(only(|s| s.bold = true).script(), None);
    }

    fn html_table_of(src: &str) -> (Vec<RichText>, Vec<Vec<RichText>>, HtmlTableExtras) {
        let m = build("Self.md", src, &stub());
        let RBlock::Table {
            header, rows, html, ..
        } = &m.blocks[0]
        else {
            panic!("{:?}", m.blocks[0]);
        };
        (
            header.clone(),
            rows.clone(),
            html.as_deref().cloned().unwrap_or_default(),
        )
    }

    fn place(col: usize, colspan: usize, rowspan: usize) -> CellPlace {
        CellPlace {
            col,
            colspan,
            rowspan,
            align: Alignment::None,
        }
    }

    /// The probe's tables, placed where Obsidian 1.15.0's grid put them
    /// (probe of 2026-11-15): a `colspan`, a `rowspan` pushing the next
    /// row's cells right, `rowspan="0"` and a span past the end stopping at
    /// the last row, and a `colspan` wider than the table stopping at its
    /// last column.
    #[test]
    fn a_raw_tables_spans_place_its_cells_like_a_browser() {
        let (header, rows, x) = html_table_of(
            "<table>\n<caption>The caption</caption>\n<tr><th>A</th><th>B</th><th>C</th></tr>\n\
             <tr><td colspan=\"2\">ab</td><td>c</td></tr>\n\
             <tr><td rowspan=\"2\">d</td><td>e</td><td>f</td></tr>\n\
             <tr><td>g</td><td>h</td></tr>\n</table>\n",
        );
        assert_eq!(header.len(), 3);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 3, 2]);
        assert_eq!(
            x.caption.as_ref().map(|c| c.text.as_str()),
            Some("The caption")
        );
        assert!(!x.caption_bottom);
        assert_eq!(x.columns, 3);
        assert_eq!(
            x.places,
            vec![
                vec![place(0, 1, 1), place(1, 1, 1), place(2, 1, 1)],
                vec![place(0, 2, 1), place(2, 1, 1)],
                vec![place(0, 1, 2), place(1, 1, 1), place(2, 1, 1)],
                vec![place(1, 1, 1), place(2, 1, 1)],
            ]
        );
        let (_, _, x) = html_table_of(
            "<table><tr><td colspan=\"5\">over-wide</td></tr><tr><td>a</td><td>b</td></tr></table>\n",
        );
        assert_eq!(x.columns, 2);
        assert_eq!(x.places[0], vec![place(0, 2, 1)]);
        let (_, _, x) = html_table_of(
            "<table><tr><td rowspan=\"0\">zero</td><td>a</td></tr><tr><td>b</td></tr></table>\n",
        );
        assert_eq!(
            x.places,
            vec![vec![place(0, 1, 2), place(1, 1, 1)], vec![place(1, 1, 1)]]
        );
        let (_, _, x) = html_table_of(
            "<table><tr><td rowspan=\"5\">past</td><td>a</td></tr><tr><td>b</td></tr></table>\n",
        );
        assert_eq!(x.places[0][0], place(0, 1, 2));
        // `colspan="0"` is one column and a header row's span stays in the
        // header, so once resolved this table spans nothing: the plain grid.
        let (header, rows, x) = html_table_of(
            "<table><thead><tr><th rowspan=\"3\">h</th><th>i</th></tr></thead>\
             <tbody><tr><td colspan=\"0\">c0</td><td rowspan=\"2\">x</td></tr></tbody></table>\n",
        );
        assert_eq!((header.len(), rows[0].len()), (2, 2));
        assert!(x.places.is_empty());
    }

    /// A caption alone keeps the plain grid, and `caption-side: bottom`
    /// is read from its `style`; the caption's own tags style it.
    #[test]
    fn a_raw_tables_caption_is_kept_with_its_side() {
        let (_, rows, x) = html_table_of(
            "<table><caption style=\"caption-side: bottom\"><b>bold</b> caption</caption><tr><td>x</td><td>y</td></tr></table>\n",
        );
        assert_eq!(rows.len(), 1);
        assert!(x.places.is_empty());
        assert!(x.caption_bottom);
        let caption = x.caption.unwrap();
        assert_eq!(caption.text, "bold caption");
        assert_eq!(caption.runs, vec![(0..4, only(|s| s.bold = true))]);
        // No caption and no span: a Markdown table's shape, nothing extra.
        let m = build("Self.md", "<table><tr><td>x</td></tr></table>\n", &stub());
        assert!(matches!(&m.blocks[0], RBlock::Table { html: None, .. }));
    }

    #[test]
    fn a_br_is_a_line_break() {
        let m = build("Self.md", "one<br>two<br/>three<br />four<BR>five", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "one\ntwo\nthree\nfour\nfive");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    #[test]
    fn a_raw_anchor_is_an_external_link_kept_as_written() {
        // Obsidian resolves nothing in a raw href, so `Other.md` is not an
        // internal link, and a `javascript:` href is dropped to plain text.
        let m = build(
            "Self.md",
            "see <a href=\"Other.md\">the note</a> and <a href='javascript:alert(1)'>no</a> \
             <a>bare</a>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "see the note and no bare");
        assert_eq!(t.runs, vec![(4..12, only(|s| s.link = true))]);
        assert_eq!(
            t.links,
            vec![(4..12, LinkTarget::External("Other.md".into()))]
        );
    }

    /// A picture nothing is drawn for is a link to its address, but inside
    /// a link the click is that link's alone.
    #[test]
    fn a_missing_picture_in_a_link_opens_the_link_only() {
        let links = |text: &str| {
            para_text(&build("Self.md", text, &stub()).blocks[0])
                .links
                .clone()
        };
        let to = |url: &str| LinkTarget::External(url.into());
        assert_eq!(
            links("see [a ![pic](gone.x) b](mailto:a@e.com)"),
            vec![(4..11, to("mailto:a@e.com"))]
        );
    }

    #[test]
    fn an_unclosed_tag_runs_to_the_end_of_its_paragraph() {
        // The spec's `start <b>bold never closed`: closed at the end of its
        // paragraph, nothing leaking into the next block.
        let m = build(
            "Self.md",
            "start <b>bold never closed\n\n<a href=\"https://e.com\">open link\n\nplain",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "start bold never closed");
        assert_eq!(t.runs, vec![(6..23, only(|s| s.bold = true))]);
        let t = para_text(&m.blocks[1]);
        assert_eq!(
            t.links,
            vec![(0..9, LinkTarget::External("https://e.com".into()))]
        );
        assert!(para_text(&m.blocks[2]).runs.is_empty());
    }

    /// The text of `t`'s muted-source runs, in order.
    fn muted_source(t: &RichText) -> Vec<&str> {
        t.runs
            .iter()
            .filter(|(_, s)| s.html)
            .map(|(r, _)| &t.text[r.clone()])
            .collect()
    }

    /// The sanitizer drops a `<script>` with its content and keeps a real
    /// element it does not unwrap (`<q>` is kept by the browser; the overlay
    /// cannot draw it, so it stays muted source); `<b` with no `>` is text.
    #[test]
    fn inline_html_outside_the_subset_is_sanitized() {
        let m = build("Self.md", "a <script>x</script> b <q>c</q> <b", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a  b <q>c</q> <b");
        assert_eq!(muted_source(t), vec!["<q>", "</q>"]);
        assert!(t.runs.iter().all(|(_, s)| *s == only(|s| s.html = true)));
    }

    /// The reading view of the 2026-11-04 probe, word for word: Obsidian
    /// rendered `<p dir="auto">Unknown foo tag and  end,  after.</p>`.
    #[test]
    fn an_unknown_tag_unwraps_and_a_script_vanishes_as_observed() {
        let m = build(
            "Self.md",
            "Unknown <foo>foo tag</foo> and <script>x</script> end, <!-- a comment --> after.",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "Unknown foo tag and  end,  after.");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    /// `<script>window.__probeScript=1</script>after` renders `after`:
    /// element and script text gone. Whatever Markdown is inside goes too --
    /// no bold, no link, no code -- and so does a `<style>`'s rule.
    #[test]
    fn a_script_or_style_is_dropped_with_everything_inside_it() {
        let m = build(
            "Self.md",
            "a <script>window.__probeScript=1</script>after",
            &stub(),
        );
        assert_eq!(para_text(&m.blocks[0]).text, "a after");

        let m = build(
            "Self.md",
            "a <SCRIPT type=\"x\">**b** [[Other]] [c](https://e.com) `d` <b>e</b></script >f",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a f");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
        assert!(t.links.is_empty(), "{:?}", t.links);

        let m = build(
            "Self.md",
            "a <style>.scoria-probe { color: red }</style>b",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a b");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    /// The unknown elements the captures record unwrapped: `<foo>` (the
    /// 2026-11-04 reading view), `<not an autolink>` (the corpus's
    /// `Probe Inlines`, where it vanished and the text after it stayed) and
    /// `<object>` (2026-10-25: `object body` rendered, the element gone);
    /// the void `<embed>`, `<link>` and `<meta>` leave nothing.
    #[test]
    fn unknown_elements_and_object_unwrap_keeping_their_content() {
        let m = build("Self.md", "x <foo bar=\"1\">y</FOO> z", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x y z");
        assert!(t.runs.is_empty(), "{:?}", t.runs);

        // Never closed: only the tag goes, the paragraph's text stays.
        let m = build("Self.md", "a <not an autolink> b", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a  b");
        assert!(t.runs.is_empty(), "{:?}", t.runs);

        let m = build(
            "Self.md",
            "x <object data=\"pic.png\">object body</object> <embed src=\"pic.png\"> \
             <link rel=\"stylesheet\" href=\"x.css\"> <meta name=\"scoria\" content=\"probe\"> y",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x object body    y");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    /// Drops and unwraps compose with the tags the overlay draws: an
    /// unwrapped element's content keeps the bold around it and inside it,
    /// a script inside a bold takes nothing of the bold's text, and a tag
    /// inside a script is script text.
    #[test]
    fn sanitized_tags_nest_with_drawn_ones() {
        let bold = only(|s| s.bold = true);

        let m = build("Self.md", "x <b>a<script>s</script>b</b> y", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x ab y");
        assert_eq!(t.runs, vec![(2..4, bold)]);

        let m = build(
            "Self.md",
            "x <foo><b>y</b></foo> <b><foo>z</foo></b>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x y z");
        assert_eq!(style_at(t, "y"), bold);
        assert_eq!(style_at(t, "z"), bold);

        let m = build(
            "Self.md",
            "x <script><b>y</b><foo>q</foo></script> z",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x  z");
        assert!(t.runs.is_empty(), "{:?}", t.runs);

        let m = build("Self.md", "x <foo>a<script>s</script>b</foo> c", &stub());
        assert_eq!(para_text(&m.blocks[0]).text, "x ab c");
    }

    /// A script never closed takes the rest of its paragraph and no more,
    /// the way an unclosed `<b>` is closed at the paragraph's end.
    #[test]
    fn an_unclosed_script_ends_with_its_paragraph() {
        let m = build("Self.md", "x <script>never closed\n\nafter", &stub());
        assert_eq!(para_text(&m.blocks[0]).text, "x ");
        let t = para_text(&m.blocks[1]);
        assert_eq!(t.text, "after");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    /// Attributes: an `on*` handler is dropped and its element kept, so
    /// `<span onclick>` is just its text and `<b onclick>` still bold;
    /// `<span class id data-foo title>` keeps attributes that draw nothing;
    /// a `javascript:` href leaves an anchor with nowhere to go, in any
    /// case; an `https:` or `obsidian:` href is kept verbatim.
    #[test]
    fn handlers_and_javascript_urls_are_dropped_and_safe_hrefs_kept() {
        let m = build(
            "Self.md",
            "x <span onclick=\"window.__probe=1\">y</span> \
             <span class=\"c\" id=\"i\" data-foo=\"d\" title=\"t\">s</span> \
             <b onmouseover=\"alert(1)\">z</b>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "x y s z");
        assert_eq!(t.runs, vec![(6..7, only(|s| s.bold = true))]);
        assert!(t.links.is_empty());

        let m = build(
            "Self.md",
            "<a href=\"javascript:window.__probe=1\">j</a> \
             <a href=\" JavaScript:alert(1)\">k</a> \
             <a href=\"https://example.invalid/page\">h</a> \
             <a href=\"obsidian://open?vault=x&file=y\">o</a>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "j k h o");
        assert_eq!(
            t.links,
            vec![
                (
                    4..5,
                    LinkTarget::External("https://example.invalid/page".into())
                ),
                (
                    6..7,
                    LinkTarget::External("obsidian://open?vault=x&file=y".into())
                ),
            ]
        );
        assert_eq!(style_at(t, "j"), InlineStyle::default());
        assert_eq!(style_at(t, "k"), InlineStyle::default());
    }

    /// A real HTML element the sanitizer keeps but the overlay cannot draw
    /// stays muted source, and so does a custom element's hyphenated name,
    /// which no probe has covered.
    #[test]
    fn kept_elements_the_overlay_cannot_draw_stay_muted_source() {
        let m = build(
            "Self.md",
            "a <iframe src=\"x\"></iframe> <input type=\"checkbox\"> <my-el>m</my-el>",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(
            t.text,
            "a <iframe src=\"x\"></iframe> <input type=\"checkbox\"> <my-el>m</my-el>"
        );
        assert_eq!(
            muted_source(t),
            vec![
                "<iframe src=\"x\"></iframe>",
                "<input type=\"checkbox\">",
                "<my-el>",
                "</my-el>"
            ]
        );
    }

    /// A raw container block takes the same sanitizer through the overlay,
    /// a `<` inside its script included.
    #[test]
    fn a_container_block_is_sanitized_too() {
        let m = build(
            "Self.md",
            "<div>a <script>if (a<b) x()</script>b <foo>c</foo></div>\n",
            &stub(),
        );
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a b c");
        assert!(t.runs.is_empty(), "{:?}", t.runs);
    }

    #[test]
    fn html_styles_overlay_markdown_nesting() {
        // The emphasis closes before the bold and the bold after it; each
        // extent is its own, so neither restores over the other.
        let m = build("Self.md", "*a <b>b* c</b> d", &stub());
        let t = para_text(&m.blocks[0]);
        assert_eq!(t.text, "a b c d");
        assert_eq!(style_at(t, "a"), only(|s| s.italic = true));
        assert_eq!(
            style_at(t, "b"),
            only(|s| {
                s.italic = true;
                s.bold = true;
            })
        );
        assert_eq!(style_at(t, "c"), only(|s| s.bold = true));
        assert_eq!(style_at(t, "d"), InlineStyle::default());
    }

    #[test]
    fn callout_without_title_shows_its_type() {
        let m = build("Self.md", "> [!warning]\n> text", &stub());
        match &m.blocks[0] {
            RBlock::Callout { title, fold, .. } => {
                assert_eq!(title.text, "Warning");
                assert_eq!(*fold, None);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn display_math_in_a_paragraph_is_its_own_segment() {
        let opts = BuildOptions::default();
        let m = build_with("A.md", "Inline $x$ then $$y$$ and after.", &stub(), opts);
        let RBlock::Paragraph(segments) = &m.blocks[0] else {
            panic!("{:?}", m.blocks[0])
        };
        // The space on either side of the block is its margin, not text.
        let texts: Vec<_> = segments
            .iter()
            .map(|s| match s {
                Segment::Text(t) => format!("text:{}", t.text),
                Segment::Math(tex) => format!("math:{tex}"),
                Segment::Embed(_) => "embed".to_string(),
            })
            .collect();
        assert_eq!(
            texts,
            vec!["text:Inline x then", "math:y", "text:and after."]
        );
        // Inline math is a styled run holding the TeX, for the view to
        // typeset over a placeholder.
        let Segment::Text(first) = &segments[0] else {
            unreachable!()
        };
        assert_eq!(
            first.runs,
            vec![(
                7..8,
                InlineStyle {
                    math: true,
                    ..InlineStyle::default()
                }
            )]
        );
        // The block form is a block.
        let m = build_with("A.md", "$$\nz\n$$", &stub(), BuildOptions::default());
        assert_eq!(m.blocks[0], RBlock::Math("z".to_string()));
    }

    /// A fence a plugin claims is replaced by the Markdown it returns, built
    /// like an embed's: its task boxes are not the note's to click.
    #[test]
    fn a_claimed_fence_is_the_plugins_markdown() {
        let m = build("A.md", "```chart\r\nsales\r\n```\n", &stub());
        let [RBlock::Processed(blocks)] = m.blocks.as_slice() else {
            panic!("{:?}", m.blocks);
        };
        let [RBlock::List { items, .. }] = blocks.as_slice() else {
            panic!("{blocks:?}");
        };
        assert_eq!(items[0].task, Some(' '));
        assert_eq!(items[0].marker, None);
        let [RBlock::Paragraph(segments)] = items[0].children.as_slice() else {
            panic!("{items:?}");
        };
        let Segment::Text(text) = &segments[0] else {
            panic!("{segments:?}");
        };
        assert_eq!(text.text, "sales in A.md");
        // Another language, or none, is a code block as before.
        let m = build("A.md", "```rust\nfn x() {}\n```", &stub());
        assert!(matches!(m.blocks[0], RBlock::Code { .. }));
    }

    #[test]
    fn a_failed_fence_keeps_its_source_and_the_message() {
        let m = build("A.md", "```chart\nfail\n```", &stub());
        assert_eq!(
            m.blocks,
            [RBlock::ProcessorError {
                source: "fail".to_string(),
                message: "bad chart".to_string(),
            }]
        );
    }

    /// A processor whose Markdown holds its own fence nests only as deep as
    /// embeds do, then the fence is drawn as code.
    #[test]
    fn a_fence_in_a_fence_stops_where_embeds_stop() {
        let m = build("A.md", "```chart\nnest\n```", &stub());
        let mut depth = 0;
        let mut block = &m.blocks[0];
        while let RBlock::Processed(inner) = block {
            depth += 1;
            block = &inner[0];
        }
        assert_eq!(depth, MAX_EMBED_DEPTH - 1);
        assert!(matches!(block, RBlock::Code { .. }), "{block:?}");
    }
}
