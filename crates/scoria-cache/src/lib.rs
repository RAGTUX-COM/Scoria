//! Metadata cache.
//!
//! `index_markdown` turns one note into a `CachedMetadata` record that mirrors
//! Obsidian's public `CachedMetadata` shape, built from the `scoria-markdown`
//! tree so that the cache, the editor and the reading view agree on every
//! edge case. `LinkResolver` holds the vault-wide indexes needed to turn link
//! text into a file path with Obsidian's rules.

pub mod canvas;
pub mod footnotes;
pub mod links;
pub mod properties;
pub mod resolver;
pub mod vault;

pub use canvas::{index_canvas, CanvasCard, CanvasLinks};
pub use footnotes::{footnote_rows, FootnoteRow};
pub use links::{
    apply_edits, atx_heading_at, basename, link_path, rewrite_note, AtxHeading, HeadingRename,
    LinkFormat, MovePlan, Rewrite, SectionMove,
};
pub use properties::note_properties;
pub use resolver::LinkResolver;
pub use scoria_markdown::{LineIndex, Loc, Pos, Span};
pub use vault::{
    all_properties, all_tags, frontmatter_aliases, frontmatter_tags, known_properties,
    property_values, Backlink, CanvasBacklink, MetadataCache, PropertyEntry, TagEntry,
};

use scoria_markdown::{
    parse, walk_inlines, Block, BlockKind, Document, Inline, InlineKind, ListItem,
};
use std::collections::{BTreeMap, BTreeSet};

/// Obsidian's `SectionCache.type` vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    Paragraph,
    Heading,
    List,
    Code,
    Blockquote,
    Table,
    ThematicBreak,
    Yaml,
    Html,
    FootnoteDefinition,
    Callout,
    Math,
    Comment,
}

impl SectionKind {
    /// The string Obsidian stores in `SectionCache.type`.
    pub fn as_str(self) -> &'static str {
        match self {
            SectionKind::Paragraph => "paragraph",
            SectionKind::Heading => "heading",
            SectionKind::List => "list",
            SectionKind::Code => "code",
            SectionKind::Blockquote => "blockquote",
            SectionKind::Table => "table",
            SectionKind::ThematicBreak => "thematicBreak",
            SectionKind::Yaml => "yaml",
            SectionKind::Html => "html",
            SectionKind::FootnoteDefinition => "footnoteDefinition",
            SectionKind::Callout => "callout",
            SectionKind::Math => "math",
            SectionKind::Comment => "comment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCache {
    /// Parsed target (`Note#Heading`), without the alias; percent-decoded for markdown links.
    pub link: String,
    /// The full original text including brackets.
    pub original: String,
    pub display_text: Option<String>,
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagCache {
    /// Includes the leading `#`.
    pub tag: String,
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingCache {
    /// The heading text as written, with inline markup left in place.
    pub heading: String,
    pub level: u8,
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionCache {
    pub kind: SectionKind,
    /// `^id` attached to the section.
    pub id: Option<String>,
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItemCache {
    /// Start line of the parent item, or for a root item the negative of the
    /// start line of the list's first item (Obsidian's encoding).
    pub parent: i64,
    /// The character inside `[ ]` for task items.
    pub task: Option<char>,
    pub id: Option<String>,
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockCache {
    pub id: String,
    /// Covers the whole block the id belongs to.
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterLinkCache {
    /// Property path such as `related` or `aliases.1`.
    pub key: String,
    pub link: String,
    pub original: String,
    pub display_text: Option<String>,
    /// Obsidian's own `FrontmatterLinkCache` has no position, but the
    /// backlinks pane has to show a property link beside its line like any
    /// other occurrence, so the indexer finds the written text again in the
    /// raw YAML.
    pub position: Loc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteCache {
    pub id: String,
    pub position: Loc,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CachedMetadata {
    pub links: Vec<LinkCache>,
    pub embeds: Vec<LinkCache>,
    pub tags: Vec<TagCache>,
    pub headings: Vec<HeadingCache>,
    pub sections: Vec<SectionCache>,
    pub list_items: Vec<ListItemCache>,
    pub blocks: BTreeMap<String, BlockCache>,
    pub frontmatter: Option<serde_yaml::Value>,
    pub frontmatter_position: Option<Loc>,
    pub frontmatter_links: Vec<FrontmatterLinkCache>,
    /// Footnote definitions.
    pub footnotes: Vec<FootnoteCache>,
    pub footnote_refs: Vec<FootnoteCache>,
}

/// Builds the metadata record for one markdown file.
pub fn index_markdown(src: &str) -> CachedMetadata {
    let doc = parse(src);
    index_document(&doc)
}

/// Builds the metadata record from an already parsed note.
pub fn index_document(doc: &Document<'_>) -> CachedMetadata {
    let mut ix = Indexer {
        src: doc.source,
        lines: LineIndex::new(doc.source),
        meta: CachedMetadata::default(),
    };
    for block in &doc.blocks {
        ix.meta.sections.push(SectionCache {
            kind: section_kind(block),
            id: block.id.map(|i| i.id.to_string()),
            position: ix.lines.loc(block.span),
        });
    }
    ix.blocks(&doc.blocks);
    ix.meta
}

fn section_kind(block: &Block<'_>) -> SectionKind {
    match &block.kind {
        BlockKind::Yaml { .. } => SectionKind::Yaml,
        BlockKind::Paragraph { .. } => SectionKind::Paragraph,
        BlockKind::Heading { .. } => SectionKind::Heading,
        BlockKind::ThematicBreak => SectionKind::ThematicBreak,
        BlockKind::CodeBlock { .. } => SectionKind::Code,
        BlockKind::HtmlBlock { .. } => SectionKind::Html,
        BlockKind::BlockQuote { .. } => SectionKind::Blockquote,
        BlockKind::Callout { .. } => SectionKind::Callout,
        BlockKind::List { .. } => SectionKind::List,
        BlockKind::Table { .. } => SectionKind::Table,
        BlockKind::Math { .. } => SectionKind::Math,
        BlockKind::Comment { .. } => SectionKind::Comment,
        BlockKind::FootnoteDefinition { .. } => SectionKind::FootnoteDefinition,
    }
}

struct Indexer<'a> {
    src: &'a str,
    lines: LineIndex,
    meta: CachedMetadata,
}

/// Whether a markdown link destination points into the vault rather than at a URL.
fn is_vault_destination(dest: &str) -> bool {
    let b = dest.as_bytes();
    if b.first().is_some_and(|c| c.is_ascii_alphabetic()) {
        let scheme_len = b
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
            .count();
        if scheme_len >= 2 && b.get(scheme_len) == Some(&b':') {
            return false;
        }
    }
    true
}

pub(crate) fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn hex(c: Option<&u8>) -> Option<u8> {
    (*c? as char).to_digit(16).map(|d| d as u8)
}

/// The link a property's string value is, as `frontmatterLinks` lists it
/// (the 2026-12-24 probes): the value, start to end, is one wikilink that is
/// not an embed, or one inline Markdown link into the vault. Returns the
/// link's target as the cache holds it and its display text: a wikilink's
/// alias, a Markdown link's text as written (`**b** c`, not `b c`). Text
/// around the link, padding inside the quotes, two links, an embed, an image,
/// an empty destination (`()`, where `(<>)` is the link `""`) and a URL make
/// the value no link.
pub(crate) fn value_link(s: &str) -> Option<(String, Option<String>)> {
    let doc = scoria_markdown::parse(s);
    let [block] = doc.blocks.as_slice() else {
        return None;
    };
    let BlockKind::Paragraph { content } = &block.kind else {
        return None;
    };
    let [inline] = content.as_slice() else {
        return None;
    };
    if inline.span.start != 0 || inline.span.end != s.len() {
        return None;
    }
    match &inline.kind {
        InlineKind::Wikilink { body, embed: false } => Some((
            scoria_markdown::link_target(body).to_string(),
            scoria_markdown::parse_linktext(body)
                .alias
                .map(str::to_string),
        )),
        InlineKind::Link {
            destination,
            kind: scoria_markdown::LinkKind::Inline,
            children,
            ..
        } if is_vault_destination(destination) => {
            // The text runs from the `[` to the `](` after its last inline.
            let from = children.last().map_or(1, |c| c.span.end);
            let end = s.get(from..)?.find("](")? + from;
            // An empty destination is a link only written `<>`: 1.15.1 lists
            // `[x](<>)` with the link `""`, the note itself, and `[x]()` not.
            if destination.is_empty() && !s[end + 2..].trim_start().starts_with("<>") {
                return None;
            }
            Some((percent_decode(destination), Some(s[1..end].to_string())))
        }
        _ => None,
    }
}

/// Where `original`, a property's whole string value, is written in `yaml`:
/// each offset at which it stands as a whole scalar, between two of the same
/// quote or alone on its line (a block scalar's), and not inside longer text.
pub(crate) fn scalar_matches<'y>(
    yaml: &'y str,
    original: &'y str,
) -> impl Iterator<Item = usize> + 'y {
    yaml.match_indices(original).filter_map(move |(at, _)| {
        let before = yaml[..at].chars().next_back();
        let after = yaml[at + original.len()..].chars().next();
        let quoted = matches!(before, Some('"' | '\'')) && before == after;
        let line_start = yaml[..at].rfind('\n').map_or(0, |i| i + 1);
        let alone = yaml[line_start..at].chars().all(|c| c == ' ' || c == '\t')
            && matches!(after, None | Some('\n' | '\r'));
        (quoted || alone).then_some(at)
    })
}

impl<'a> Indexer<'a> {
    fn blocks(&mut self, blocks: &[Block<'a>]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block<'a>) {
        if let Some(id) = block.id {
            self.meta.blocks.insert(
                id.id.to_string(),
                BlockCache {
                    id: id.id.to_string(),
                    position: self.lines.loc(block.span),
                },
            );
        }
        match &block.kind {
            BlockKind::Yaml { yaml } => {
                self.meta.frontmatter = serde_yaml::from_str::<serde_yaml::Value>(yaml)
                    .ok()
                    .filter(|v| v.is_mapping());
                self.meta.frontmatter_position = Some(self.lines.loc(block.span));
                if let Some(fm) = self.meta.frontmatter.clone() {
                    let first = self.meta.frontmatter_links.len();
                    self.frontmatter_links("", &fm);
                    self.locate_frontmatter_links(first, block.span);
                }
            }
            BlockKind::Paragraph { content } => self.inlines(content),
            BlockKind::Heading { level, content, .. } => {
                let text = match (content.first(), content.last()) {
                    (Some(f), Some(l)) => self.src[f.span.start..l.span.end].trim().to_string(),
                    _ => String::new(),
                };
                self.meta.headings.push(HeadingCache {
                    heading: text,
                    level: *level,
                    position: self.lines.loc(block.span),
                });
                self.inlines(content);
            }
            BlockKind::BlockQuote { children } | BlockKind::FootnoteDefinition { children, .. } => {
                if let BlockKind::FootnoteDefinition { label, .. } = &block.kind {
                    self.meta.footnotes.push(FootnoteCache {
                        id: label.to_string(),
                        position: self.lines.loc(block.span),
                    });
                }
                self.blocks(children);
            }
            BlockKind::Callout {
                title, children, ..
            } => {
                // The title is a block tree; its inlines still carry the links
                // and tags a title can hold.
                for run in scoria_markdown::inline_runs(title) {
                    self.inlines(run);
                }
                self.blocks(children);
            }
            BlockKind::List { items, .. } => self.list(items, None),
            BlockKind::Table { header, rows, .. } => {
                for cell in header.iter().chain(rows.iter().flatten()) {
                    self.inlines(&cell.content);
                }
            }
            BlockKind::ThematicBreak
            | BlockKind::CodeBlock { .. }
            | BlockKind::HtmlBlock { .. }
            | BlockKind::Math { .. }
            | BlockKind::Comment { .. } => {}
        }
    }

    fn list(&mut self, items: &[ListItem<'a>], parent_line: Option<u32>) {
        let first_line = items
            .first()
            .map(|i| self.lines.pos(i.span.start).line)
            .unwrap_or(0);
        for item in items {
            let position = self.lines.loc(item.span);
            let parent = match parent_line {
                Some(l) => l as i64,
                None => -(first_line as i64),
            };
            let id = item.children.first().and_then(|b| match &b.kind {
                BlockKind::Paragraph { .. } => b.id.map(|i| i.id.to_string()),
                _ => None,
            });
            if let Some(id) = &id {
                self.meta.blocks.insert(
                    id.clone(),
                    BlockCache {
                        id: id.clone(),
                        position,
                    },
                );
            }
            self.meta.list_items.push(ListItemCache {
                parent,
                task: item.task,
                id,
                position,
            });
            for child in &item.children {
                match &child.kind {
                    BlockKind::List { items, .. } => {
                        self.list(items, Some(position.start.line));
                    }
                    _ => self.block(child),
                }
            }
        }
    }

    fn inlines(&mut self, inlines: &[Inline<'a>]) {
        let src = self.src;
        let lines = &self.lines;
        let meta = &mut self.meta;
        walk_inlines(inlines, &mut |inline| match &inline.kind {
            InlineKind::Wikilink { body, embed } => {
                let parsed = scoria_markdown::parse_linktext(body);
                let link = scoria_markdown::link_target(body).to_string();
                let entry = LinkCache {
                    link,
                    original: inline.span.of(src).to_string(),
                    display_text: parsed.alias.map(str::to_string),
                    position: lines.loc(inline.span),
                };
                if *embed {
                    meta.embeds.push(entry);
                } else {
                    meta.links.push(entry);
                }
            }
            InlineKind::Link {
                destination,
                kind: scoria_markdown::LinkKind::Inline | scoria_markdown::LinkKind::Reference,
                children,
                ..
            } if is_vault_destination(destination) => {
                meta.links.push(LinkCache {
                    link: percent_decode(destination),
                    original: inline.span.of(src).to_string(),
                    display_text: Some(scoria_markdown::plain_text(children)),
                    position: lines.loc(inline.span),
                });
            }
            InlineKind::Image {
                destination,
                children,
                ..
            } if is_vault_destination(destination) => {
                meta.embeds.push(LinkCache {
                    link: percent_decode(destination),
                    original: inline.span.of(src).to_string(),
                    display_text: Some(scoria_markdown::plain_text(children)),
                    position: lines.loc(inline.span),
                });
            }
            InlineKind::Tag(name) => meta.tags.push(TagCache {
                tag: format!("#{name}"),
                position: lines.loc(inline.span),
            }),
            InlineKind::FootnoteReference(label) => meta.footnote_refs.push(FootnoteCache {
                id: label.to_string(),
                position: lines.loc(inline.span),
            }),
            _ => {}
        });
    }

    fn frontmatter_links(&mut self, key: &str, value: &serde_yaml::Value) {
        match value {
            serde_yaml::Value::String(s) => {
                if let Some((link, display_text)) = value_link(s) {
                    self.meta.frontmatter_links.push(FrontmatterLinkCache {
                        key: key.to_string(),
                        link,
                        original: s.clone(),
                        display_text,
                        position: Loc::default(),
                    });
                }
            }
            serde_yaml::Value::Sequence(items) => {
                for (i, item) in items.iter().enumerate() {
                    let k = if key.is_empty() {
                        i.to_string()
                    } else {
                        format!("{key}.{i}")
                    };
                    self.frontmatter_links(&k, item);
                }
            }
            serde_yaml::Value::Mapping(map) => {
                for (k, v) in map {
                    let name = match k {
                        serde_yaml::Value::String(s) => s.clone(),
                        other => serde_yaml::to_string(other)
                            .unwrap_or_default()
                            .trim()
                            .to_string(),
                    };
                    let k = if key.is_empty() {
                        name
                    } else {
                        format!("{key}.{name}")
                    };
                    self.frontmatter_links(&k, v);
                }
            }
            _ => {}
        }
    }

    /// Gives the links collected from the parsed properties their place in
    /// the file: `serde_yaml` hands back scalars without a source span, so
    /// the only way back is to find the written text again in the YAML, the
    /// search the link rewriter also makes. A value the YAML parser unescaped
    /// is not found again and keeps the frontmatter block's own position.
    fn locate_frontmatter_links(&mut self, first: usize, span: Span) {
        let yaml = span.of(self.src);
        let lines = &self.lines;
        let block = lines.loc(span);
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        for link in self.meta.frontmatter_links.iter_mut().skip(first) {
            let found = scalar_matches(yaml, &link.original).find(|at| seen.insert(*at));
            link.position = match found {
                Some(at) => lines.loc(Span::new(
                    span.start + at,
                    span.start + at + link.original.len(),
                )),
                None => block,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntags: [x]\naliases:\n  - Alt\nrelated: \"[[Other|shown]]\"\n---\n# Title\n\nSee [[Other#Part|there]] and ![[pic.png]] #tag ^blk1\n\n```\n[[not indexed]] #no\n```\n\n## Second\n\n- [ ] task [[In List]]\n  - nested\n- plain ^item\n\n[md](Some%20Note.md) and [ext](https://x.y) ![img](a.png)\n\nNote[^1].\n\n[^1]: Def\n";

    #[test]
    fn indexes_everything_outside_code() {
        let m = index_markdown(NOTE);
        assert_eq!(m.headings.len(), 2);
        assert_eq!(m.headings[0].heading, "Title");
        assert_eq!(m.headings[1].level, 2);
        let links: Vec<&str> = m.links.iter().map(|l| l.link.as_str()).collect();
        assert_eq!(links, vec!["Other#Part", "In List", "Some Note.md"]);
        assert_eq!(m.links[0].display_text.as_deref(), Some("there"));
        assert_eq!(m.links[0].original, "[[Other#Part|there]]");
        let embeds: Vec<&str> = m.embeds.iter().map(|l| l.link.as_str()).collect();
        assert_eq!(embeds, vec!["pic.png", "a.png"]);
        assert_eq!(m.tags.len(), 1);
        assert_eq!(m.tags[0].tag, "#tag");
        assert!(m.blocks.contains_key("blk1"));
        assert!(m.blocks.contains_key("item"));
        let fm = m.frontmatter.as_ref().unwrap();
        assert_eq!(fm["aliases"][0], "Alt");
        assert_eq!(m.frontmatter_links.len(), 1);
        assert_eq!(m.frontmatter_links[0].key, "related");
        assert_eq!(m.frontmatter_links[0].link, "Other");
        assert_eq!(
            m.frontmatter_links[0].display_text.as_deref(),
            Some("shown")
        );
        let at = m.frontmatter_links[0].position;
        assert_eq!(at.start.line, 4);
        assert_eq!(&NOTE[at.start.offset..at.end.offset], "[[Other|shown]]");
        assert_eq!(m.footnotes.len(), 1);
        assert_eq!(m.footnote_refs.len(), 1);
    }

    #[test]
    fn repeated_property_links_get_one_position_each() {
        let src = "---\nfirst: \"[[X]]\"\nsecond: \"[[X]]\"\n---\n";
        let m = index_markdown(src);
        let lines: Vec<u32> = m
            .frontmatter_links
            .iter()
            .map(|l| l.position.start.line)
            .collect();
        assert_eq!(lines, vec![1, 2]);
    }

    #[test]
    fn sections_and_list_items() {
        let m = index_markdown(NOTE);
        let kinds: Vec<&str> = m.sections.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec![
                "yaml",
                "heading",
                "paragraph",
                "code",
                "heading",
                "list",
                "paragraph",
                "paragraph",
                "footnoteDefinition"
            ]
        );
        assert_eq!(m.sections[2].id.as_deref(), Some("blk1"));
        assert_eq!(m.frontmatter_position.unwrap().end.line, 5);
        let items: Vec<(i64, Option<char>, Option<&str>)> = m
            .list_items
            .iter()
            .map(|i| (i.parent, i.task, i.id.as_deref()))
            .collect();
        // The list starts on line 16; the nested item's parent is line 16.
        assert_eq!(
            items,
            vec![
                (-16, Some(' '), None),
                (16, None, None),
                (-16, None, Some("item"))
            ]
        );
        assert_eq!(m.blocks["item"].position.start.line, 18);
    }

    #[test]
    fn positions_are_line_and_column_accurate() {
        let m = index_markdown("a\nbb [[c]]\n");
        let p = m.links[0].position;
        assert_eq!((p.start.line, p.start.col), (1, 3));
        assert_eq!((p.end.line, p.end.col), (1, 8));
    }

    /// A note that starts with a byte order mark indexes its first heading
    /// (and its frontmatter, when the block comes first). Positions are
    /// offsets into the file's text, the mark's three bytes included, so an
    /// edit planned from them lands on the bytes they name; Obsidian counts
    /// from after the mark (see Specification, "Byte order mark").
    #[test]
    fn a_bom_note_indexes_its_first_line() {
        let m = index_markdown("\u{feff}# Heading\n\nBody #tag\n");
        assert_eq!(m.headings.len(), 1, "{:?}", m.sections);
        assert_eq!(m.headings[0].heading, "Heading");
        let p = m.headings[0].position;
        assert_eq!((p.start.line, p.start.col, p.start.offset), (0, 3, 3));
        assert_eq!(m.sections[0].kind, SectionKind::Heading);
        assert_eq!(m.sections[0].position.start.offset, 3);

        let m = index_markdown("\u{feff}[[Link]] first\n");
        assert_eq!(m.sections[0].position.start.offset, 3);
        assert_eq!(m.links[0].position.start.offset, 3);

        let m = index_markdown("\u{feff}---\r\ntitle: Hi\r\n---\r\n# After\r\n");
        assert_eq!(m.frontmatter_position.unwrap().start.offset, 3);
        assert_eq!(m.headings[0].heading, "After");
    }

    // The 2026-12-24 probe (`tools/obsidian-probe/frontmatter-markdown-links.mjs`).
    const PROBE: &str = r#"---
# a comment
md: "[x](Target.md)"
mdHead: "[x](Target.md#H)"
mdAngle: "[x](<Target with space.md>)"
mdPct: "[x](Target%20with%20space.md)"
mdUrl: "[x](https://example.com)"
mdMissing: "[x](Missing.md)"
mdNoExt: "[x](Other)"
mdFolder: "[x](Sub/Deep.md)"
mdEmpty: "[](Other.md)"
mdTitle: '[x](Other.md "a title")'
mdFormatted: "[**b** c](Other.md)"
mdSelf: "[x](#Local)"
mdAround: "see [x](Other.md) here"
mdTwo: "[a](Other.md) [b](Sub/Deep.md)"
mdWithWiki: "[[Other]] [x](Other.md)"
mdEmbed: "![x](Other.md)"
mdPadded: "  [x](Other.md)  "
mdBareSpace: "[x](Target with space.md)"
mdSingle: '[s](Target.md#H)' # trailing
mdList:
  - "[x](Target.md)"
  - "[y](Other.md#H)"
  - plain
mdFlow: ["[x](Target.md)", "[y](Missing2.md)"]
mdNest:
  deeper: "[x](Target.md#H)"
aliases:
  - "[x](Target.md)"
tags:
  - "[x](Target.md)"
cssclasses:
  - "[x](Target.md)"
wl: "[[Other]]"
wlAround: "see [[Other]] here"
wlEmbed: "![[Other]]"
---
# Probe

## Local

No body links.
"#;

    #[test]
    fn property_links_are_obsidians_frontmatter_links() {
        let m = index_markdown(PROBE);
        let got: Vec<(&str, &str, &str, Option<&str>)> = m
            .frontmatter_links
            .iter()
            .map(|l| {
                (
                    l.key.as_str(),
                    l.link.as_str(),
                    l.original.as_str(),
                    l.display_text.as_deref(),
                )
            })
            .collect();
        // Obsidian's list, less `mdTwo` and `mdWithWiki` (see the shapes
        // below), and `wl`'s display text: the cache keeps a wikilink's alias
        // only, where Obsidian's says `Other`.
        let x = Some("x");
        assert_eq!(
            got,
            vec![
                ("md", "Target.md", "[x](Target.md)", x),
                ("mdHead", "Target.md#H", "[x](Target.md#H)", x),
                (
                    "mdAngle",
                    "Target with space.md",
                    "[x](<Target with space.md>)",
                    x
                ),
                (
                    "mdPct",
                    "Target with space.md",
                    "[x](Target%20with%20space.md)",
                    x
                ),
                ("mdMissing", "Missing.md", "[x](Missing.md)", x),
                ("mdNoExt", "Other", "[x](Other)", x),
                ("mdFolder", "Sub/Deep.md", "[x](Sub/Deep.md)", x),
                ("mdEmpty", "Other.md", "[](Other.md)", Some("")),
                ("mdTitle", "Other.md", "[x](Other.md \"a title\")", x),
                (
                    "mdFormatted",
                    "Other.md",
                    "[**b** c](Other.md)",
                    Some("**b** c")
                ),
                ("mdSelf", "#Local", "[x](#Local)", x),
                ("mdSingle", "Target.md#H", "[s](Target.md#H)", Some("s")),
                ("mdList.0", "Target.md", "[x](Target.md)", x),
                ("mdList.1", "Other.md#H", "[y](Other.md#H)", Some("y")),
                ("mdFlow.0", "Target.md", "[x](Target.md)", x),
                ("mdFlow.1", "Missing2.md", "[y](Missing2.md)", Some("y")),
                ("mdNest.deeper", "Target.md#H", "[x](Target.md#H)", x),
                ("aliases.0", "Target.md", "[x](Target.md)", x),
                ("tags.0", "Target.md", "[x](Target.md)", x),
                ("cssclasses.0", "Target.md", "[x](Target.md)", x),
                ("wl", "Other", "[[Other]]", None),
            ]
        );
        // Each is placed on its own line; `mdAround`'s text is passed over.
        let lines: Vec<u32> = m
            .frontmatter_links
            .iter()
            .map(|l| l.position.start.line)
            .collect();
        assert_eq!(
            lines,
            vec![2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 20, 22, 23, 25, 25, 27, 29, 31, 33, 34]
        );
    }

    #[test]
    fn unquoted_and_block_scalar_values() {
        // `up: [x](Target.md)` and its list form are no YAML; a value with
        // text before or around the link is no link; a folded block scalar
        // holding only the link is one.
        for src in [
            "---\nup: [x](Target.md)\n---\n",
            "---\nup:\n  - [x](Target.md)\n---\n",
            "---\nup: see [x](Target.md) here\n---\n",
            "---\nup: x [x](Target.md)\n---\n",
        ] {
            assert!(index_markdown(src).frontmatter_links.is_empty(), "{src}");
        }
        let m = index_markdown("---\nup: >-\n  [x](Target.md)\n---\n");
        assert_eq!(m.frontmatter_links[0].link, "Target.md");
        assert_eq!(m.frontmatter_links[0].position.start.line, 2);
    }

    /// Obsidian 1.15.1's `frontmatterLinks` entry (link, display text) for
    /// each value, each in a note of its own (the probe's `s11-shapes-each`:
    /// together in one note, `[x]()` leaves that note with no cache), and
    /// Scoria's where it differs. Obsidian takes the value apart
    /// with a looser pattern than an inline link, where Scoria asks the one
    /// parser: a destination with an unquoted second word, an unbalanced `)`,
    /// a text with a stray `]`, a line break inside and `<A>b` are no link
    /// here, and `\)` is unescaped, as the body's link is in both.
    #[test]
    fn markdown_link_shapes_against_obsidian() {
        const SAME: Option<(&str, &str)> = Some(("=", "="));
        type Row<'a> = (
            &'a str,
            Option<(&'a str, &'a str)>,
            Option<(&'a str, &'a str)>,
        );
        let rows: &[Row<'_>] = &[
            ("[x](A B)", Some(("A", "x")), None),
            ("[x](A \"t\")", Some(("A", "x")), SAME),
            ("[x](A 't')", Some(("A", "x")), SAME),
            ("[x](A (t))", Some(("A", "x")), SAME),
            ("[x](A t)", Some(("A", "x")), None),
            ("[x](A) t)", Some(("A)", "x")), None),
            ("[x](A)b)", Some(("A)b", "x")), None),
            ("[x](A)(B)", Some(("A)(B", "x")), None),
            ("[x](<A B> \"t\")", Some(("A B", "x")), SAME),
            ("[x](A  \"t\")", Some(("A", "x")), SAME),
            ("[x]( A)", Some(("A", "x")), SAME),
            ("[x](A )", Some(("A", "x")), SAME),
            // 1.15.1 keeps no cache at all for a note with this value (1.16.2
            // lists no link and indexes the rest): Scoria does what 1.16.2 does.
            ("[x]()", None, SAME),
            ("[x](<>)", Some(("", "x")), SAME),
            ("[x](A(b).md)", Some(("A(b).md", "x")), SAME),
            ("[x](A\\)b)", Some(("A\\)b", "x")), Some(("A)b", "x"))),
            ("[a]b](A)", Some(("A", "a]b")), None),
            ("[a\\]b](A)", Some(("A", "a\\]b")), SAME),
            ("[x] (A)", None, SAME),
            ("[[x]](A)", Some(("A", "[x]")), None),
            ("[x](A#h|y)", Some(("A#h|y", "x")), SAME),
            ("[x](A.md#^blk)", Some(("A.md#^blk", "x")), SAME),
            ("[x](./A.md)", Some(("./A.md", "x")), SAME),
            ("[x](../A.md)", Some(("../A.md", "x")), SAME),
            ("[x](/A.md)", Some(("/A.md", "x")), SAME),
            ("[x](file:///A)", None, SAME),
            ("[x](obsidian://open?file=A)", None, SAME),
            ("[x](mailto:a@b.c)", None, SAME),
            ("[x](www.x.com)", Some(("www.x.com", "x")), SAME),
            ("[x](A.png)", Some(("A.png", "x")), SAME),
            ("[x](A.MD)", Some(("A.MD", "x")), SAME),
            ("[x](A%zz)", Some(("A%zz", "x")), SAME),
            ("[x](<A>)", Some(("A", "x")), SAME),
            ("[x](<A>b)", Some(("<A>b", "x")), None),
            ("[x](A>)", Some(("A>", "x")), SAME),
            ("[x](A]b)", Some(("A]b", "x")), SAME),
            ("[`c`](A)", Some(("A", "`c`")), SAME),
            ("[x](A#H#I)", Some(("A#H#I", "x")), SAME),
            ("[x](A \"t\" )", Some(("A", "x")), SAME),
            ("[x](A\t\"t\")", Some(("A", "x")), SAME),
            ("[x]\n(A)", None, SAME),
            ("[x](A\nB)", Some(("A", "x")), None),
            ("[x](A) ", None, SAME),
            (" [x](A)", None, SAME),
            ("[x](A%20B \"t\")", Some(("A B", "x")), SAME),
            // From the one-note-each step: an empty text, and `<>` with a title.
            ("[]()", None, SAME),
            ("[x](<> \"t\")", Some(("", "x")), SAME),
        ];
        for (value, obsidian, scoria) in rows {
            let want = if *scoria == SAME { *obsidian } else { *scoria };
            let got = value_link(value);
            let got = got
                .as_ref()
                .map(|(l, d)| (l.as_str(), d.as_deref().unwrap_or("")));
            assert_eq!(got, want, "{value:?}");
        }
    }
}
