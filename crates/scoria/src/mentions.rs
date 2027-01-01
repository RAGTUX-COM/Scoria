//! Unlinked mentions: plain-text occurrences of note names and aliases that
//! are not already inside a wikilink, as the Backlinks and Outgoing links
//! panes list them.

use std::collections::HashMap;
use std::ops::Range;

/// A name to look for and what it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name<'a> {
    pub text: &'a str,
    /// Vault path of the note the name belongs to.
    pub path: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The note the mentioned name belongs to.
    pub path: String,
    /// Byte offset of the line the mention is on.
    pub line_offset: usize,
    /// The mention inside the text.
    pub range: Range<usize>,
}

/// A matcher for a set of names, built once and run over many texts.
///
/// It finds what the regex
/// `(?i)(?:^|[^\p{L}\p{N}_])(name|name|...)(?:[^\p{L}\p{N}_]|$)`, names
/// longest first, found line by line, which is what it was until the
/// vault-wide one took 2 s for one note on a 20k-note vault: with tens of
/// thousands of names the regex engine leaves its DFA and steps each byte
/// through all of them. Here the names are a trie walked from each place a
/// name may start. The two parts of the regex that are easy to get wrong by
/// hand, Unicode case folding and the word class, come from `regex-syntax`,
/// the parser the regex was built with. The tests keep the regex and check
/// that the two agree.
pub struct Finder {
    trie: Trie,
    /// Every non-ASCII character a name's characters fold with, mapped to
    /// the key of its fold class. ASCII folds without it.
    fold: HashMap<char, char>,
    /// `(?i)[^\p{L}\p{N}_]` as sorted ranges: what may stand either side of
    /// a name.
    boundary: Vec<(char, char)>,
    /// The same for ASCII, as a table.
    ascii_boundary: [bool; 128],
    by_lower: HashMap<String, String>,
}

/// The names, folded, as a trie: each node's children sorted by key, and
/// the rank of the best name that ends there (`u32::MAX` for none).
struct Trie {
    nodes: Vec<Node>,
}

struct Node {
    children: Vec<(char, u32)>,
    end: u32,
}

impl Trie {
    fn child(&self, node: u32, key: char) -> Option<u32> {
        let children = &self.nodes[node as usize].children;
        children
            .binary_search_by_key(&key, |(k, _)| *k)
            .ok()
            .map(|i| children[i].1)
    }
}

impl Finder {
    /// Names shorter than two characters are ignored; later duplicates of a
    /// name (case-insensitively) are dropped.
    pub fn new(names: &[Name<'_>]) -> Option<Finder> {
        let mut by_lower: HashMap<String, String> = HashMap::new();
        let mut parts: Vec<&str> = Vec::new();
        for n in names {
            let text = n.text.trim();
            if text.chars().count() < 2 {
                continue;
            }
            let lower = text.to_lowercase();
            if by_lower.contains_key(&lower) {
                continue;
            }
            by_lower.insert(lower, n.path.to_string());
            parts.push(text);
        }
        if parts.is_empty() {
            return None;
        }
        // Longest first so "Plan B" wins over "Plan" at the same position.
        // The order is the regex's: by the length of each name escaped, and
        // the first alternative that matched won. A name's rank is its
        // place in it.
        parts.sort_by_key(|p| std::cmp::Reverse(regex::escape(p).len()));
        let mut fold: HashMap<char, char> = HashMap::new();
        let mut nodes = vec![Node {
            children: Vec::new(),
            end: u32::MAX,
        }];
        let mut edges: HashMap<(u32, char), u32> = HashMap::new();
        for (rank, part) in parts.iter().enumerate() {
            let mut node = 0u32;
            for c in part.chars() {
                let key = fold_key(c, &mut fold);
                node = *edges.entry((node, key)).or_insert_with(|| {
                    let next = nodes.len() as u32;
                    nodes.push(Node {
                        children: Vec::new(),
                        end: u32::MAX,
                    });
                    nodes[node as usize].children.push((key, next));
                    next
                });
            }
            let end = &mut nodes[node as usize].end;
            *end = (*end).min(rank as u32);
        }
        for node in &mut nodes {
            node.children.sort_unstable_by_key(|(k, _)| *k);
        }
        static BOUNDARY: std::sync::OnceLock<Vec<(char, char)>> = std::sync::OnceLock::new();
        let boundary = BOUNDARY.get_or_init(boundary_class).clone();
        let ascii_boundary = std::array::from_fn(|b| {
            let c = char::from(b as u8);
            boundary.iter().any(|&(lo, hi)| lo <= c && c <= hi)
        });
        Some(Finder {
            trie: Trie { nodes },
            fold,
            boundary,
            ascii_boundary,
            by_lower,
        })
    }

    /// Every mention in `text` outside `[[...]]` and outside code fences.
    pub fn find(&self, text: &str) -> Vec<Mention> {
        let mut out = Vec::new();
        let mut line_start = 0;
        let mut in_fence = false;
        for line in text.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            if body.trim_start().starts_with("```") || body.trim_start().starts_with("~~~") {
                in_fence = !in_fence;
            } else if !in_fence {
                let mut at = 0;
                while let Some(m) = self.next_match(body, at) {
                    let found = &body[m.clone()];
                    // The search goes on inside the match, not after it: a
                    // name that starts within a longer one is a mention too.
                    let first = found.chars().next().map_or(1, char::len_utf8);
                    at = (m.start + first).max(at + 1);
                    if inside_link(body, m.start) {
                        continue;
                    }
                    // The longest name at a position is found. Each shorter
                    // name that is a whole-word prefix of it is a mention of
                    // its own, listed first, as Obsidian lists `Tech` before
                    // `Tech Stack` for the one "Tech Stack".
                    let ends = found
                        .char_indices()
                        .skip(1)
                        .filter(|(i, c)| !is_word(*c) || !found[..*i].ends_with(is_word))
                        .map(|(i, _)| i)
                        .chain([found.len()]);
                    for end in ends {
                        let lower = found[..end].to_lowercase();
                        if let Some(path) = self.by_lower.get(&lower) {
                            out.push(Mention {
                                path: path.clone(),
                                line_offset: line_start,
                                range: line_start + m.start..line_start + m.start + end,
                            });
                        }
                    }
                }
            }
            line_start += line.len();
        }
        out
    }

    /// The name the regex's `captures_at(body, at)` captured: at the first
    /// place a name may start (the line's start, which `^` matches only when
    /// the search begins there, then just after each boundary character at
    /// or after `at`) where one does, with a boundary or the line's end
    /// after it, the best-ranked one.
    fn next_match(&self, body: &str, at: usize) -> Option<Range<usize>> {
        if at == 0 {
            if let Some(end) = self.name_at(body, 0) {
                return Some(0..end);
            }
        }
        for (i, c) in body[at..].char_indices() {
            if self.is_boundary(c) {
                let start = at + i + c.len_utf8();
                if let Some(end) = self.name_at(body, start) {
                    return Some(start..end);
                }
            }
        }
        None
    }

    /// Where the best-ranked name that starts at `start` and is followed by
    /// a boundary or the line's end ends.
    fn name_at(&self, body: &str, start: usize) -> Option<usize> {
        let rest = &body[start..];
        let mut node = 0u32;
        let mut best: Option<(u32, usize)> = None;
        let mut chars = rest.char_indices().peekable();
        while let Some((_, c)) = chars.next() {
            let Some(next) = self.trie.child(node, self.key(c)) else {
                break;
            };
            node = next;
            let rank = self.trie.nodes[node as usize].end;
            if rank != u32::MAX && best.is_none_or(|(r, _)| rank < r) {
                let after = chars.peek().copied();
                if after.is_none_or(|(_, c)| self.is_boundary(c)) {
                    best = Some((rank, start + after.map_or(rest.len(), |(i, _)| i)));
                }
            }
        }
        best.map(|(_, end)| end)
    }

    /// The trie key of a character of the text.
    fn key(&self, c: char) -> char {
        if c.is_ascii() {
            c.to_ascii_uppercase()
        } else {
            // A character that folds with no name's characters keys as
            // itself, which is no node's key.
            self.fold.get(&c).copied().unwrap_or(c)
        }
    }

    fn is_boundary(&self, c: char) -> bool {
        if c.is_ascii() {
            return self.ascii_boundary[c as usize];
        }
        self.boundary
            .binary_search_by(|&(lo, hi)| {
                if hi < c {
                    std::cmp::Ordering::Less
                } else if lo > c {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }
}

/// What `(?i)c` matches: `c` and its simple case folds, as `regex-syntax`
/// gives them.
fn fold_set(c: char) -> Vec<char> {
    use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
    let mut class = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
    class.case_fold_simple();
    class.iter().flat_map(|r| r.start()..=r.end()).collect()
}

/// The key a name's character is stored under: the least character of its
/// fold class, which for ASCII is the upper case. The class's non-ASCII
/// members are recorded in `fold`, so the text's characters key by lookup.
fn fold_key(c: char, fold: &mut HashMap<char, char>) -> char {
    if !c.is_ascii() {
        if let Some(&key) = fold.get(&c) {
            return key;
        }
    }
    let set = fold_set(c);
    let key = set.iter().copied().min().unwrap_or(c);
    for member in set {
        if !member.is_ascii() {
            fold.insert(member, key);
        }
    }
    key
}

/// `[^\p{L}\p{N}_]` under the case-insensitive flag, as the regex read it.
fn boundary_class() -> Vec<(char, char)> {
    use regex_syntax::hir::{Class, HirKind};
    let hir = regex_syntax::ParserBuilder::new()
        .case_insensitive(true)
        .build()
        .parse(r"[^\p{L}\p{N}_]")
        .expect("the boundary class parses");
    match hir.kind() {
        HirKind::Class(Class::Unicode(class)) => {
            class.iter().map(|r| (r.start(), r.end())).collect()
        }
        other => unreachable!("the boundary is a class, not {other:?}"),
    }
}

/// A character a name cannot end against: the regex's own word class.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether byte `at` of `line` sits inside `[[...]]`, `[...](...)` text or
/// an inline code span.
fn inside_link(line: &str, at: usize) -> bool {
    let before = &line[..at];
    let after = &line[at..];
    if let Some(open) = before.rfind("[[") {
        if !before[open..].contains("]]") && after.contains("]]") {
            return true;
        }
    }
    if before.matches('`').count() % 2 == 1 && after.contains('`') {
        return true;
    }
    if let Some(open) = before.rfind('[') {
        if !before[open..].contains(']') && after.contains("](") {
            return true;
        }
    }
    // The destination part of `[text](dest)`.
    if let Some(open) = before.rfind("](") {
        if !before[open..].contains(')') && after.contains(')') {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whole_word_names_outside_links_and_code() {
        let names = [
            Name {
                text: "Plan",
                path: "Projects/Plan.md",
            },
            Name {
                text: "Plan B",
                path: "Plan B.md",
            },
            Name {
                text: "Home",
                path: "Home.md",
            },
            Name {
                text: "x",
                path: "x.md",
            },
        ];
        let f = Finder::new(&names).unwrap();
        let text = "The plan is [[Plan]] and [Plan](Plan.md) and `Plan` and plan b.\nPlanning home\n```\nPlan\n```\nHOME.";
        let found = f.find(text);
        let shown: Vec<(&str, &str)> = found
            .iter()
            .map(|m| (m.path.as_str(), &text[m.range.clone()]))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("Projects/Plan.md", "plan"),
                ("Projects/Plan.md", "plan"),
                ("Plan B.md", "plan b"),
                ("Home.md", "home"),
                ("Home.md", "HOME"),
            ]
        );
        assert_eq!(found[3].line_offset, text.find("Planning").unwrap());
    }

    /// Obsidian's Outgoing links pane read 22 unlinked mentions where the
    /// longest name alone gave 19: for "Tech. Tech Stack" its rows were
    /// `Tech`, `Tech`, `Tech Stack` (Parity gate day 3,
    /// `tools/obsidian-probe/outgoing-rows.mjs`).
    #[test]
    fn a_name_inside_a_longer_name_is_a_mention_of_its_own() {
        let names = [
            Name {
                text: "Tech",
                path: "Tech.md",
            },
            Name {
                text: "Tech Stack",
                path: "Tech Stack.md",
            },
            Name {
                text: "Stack",
                path: "Stack.md",
            },
        ];
        let f = Finder::new(&names).unwrap();
        let text = "Type Tech. Tech Stack is the top match, not Techno Stacks.";
        let shown: Vec<(String, &str)> = f
            .find(text)
            .into_iter()
            .map(|m| (m.path, &text[m.range]))
            .collect();
        let shown: Vec<(&str, &str)> = shown.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        assert_eq!(
            shown,
            vec![
                ("Tech.md", "Tech"),
                ("Tech.md", "Tech"),
                ("Tech Stack.md", "Tech Stack"),
                ("Stack.md", "Stack"),
            ]
        );
    }

    /// The matcher as it was until 2026-12-24, a regex, kept as the
    /// reference the trie is checked against.
    mod reference {
        use super::super::{inside_link, is_word, Mention, Name};
        use regex::RegexBuilder;
        use std::collections::HashMap;

        pub struct Finder {
            regex: regex::Regex,
            by_lower: HashMap<String, String>,
        }

        impl Finder {
            pub fn new(names: &[Name<'_>]) -> Option<Finder> {
                let mut by_lower: HashMap<String, String> = HashMap::new();
                let mut parts: Vec<String> = Vec::new();
                for n in names {
                    let text = n.text.trim();
                    if text.chars().count() < 2 {
                        continue;
                    }
                    let lower = text.to_lowercase();
                    if by_lower.contains_key(&lower) {
                        continue;
                    }
                    by_lower.insert(lower, n.path.to_string());
                    parts.push(regex::escape(text));
                }
                if parts.is_empty() {
                    return None;
                }
                parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
                let pattern = format!(
                    r"(?:^|[^\p{{L}}\p{{N}}_])({})(?:[^\p{{L}}\p{{N}}_]|$)",
                    parts.join("|")
                );
                let regex = RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .size_limit(64 << 20)
                    .build()
                    .ok()?;
                Some(Finder { regex, by_lower })
            }

            pub fn find(&self, text: &str) -> Vec<Mention> {
                let mut out = Vec::new();
                let mut line_start = 0;
                let mut in_fence = false;
                for line in text.split_inclusive('\n') {
                    let body = line.trim_end_matches(['\n', '\r']);
                    if body.trim_start().starts_with("```") || body.trim_start().starts_with("~~~")
                    {
                        in_fence = !in_fence;
                    } else if !in_fence {
                        let mut at = 0;
                        while let Some(caps) = self.regex.captures_at(body, at) {
                            let m = caps.get(1).unwrap();
                            let first = m.as_str().chars().next().map_or(1, char::len_utf8);
                            at = (m.start() + first).max(at + 1);
                            if inside_link(body, m.start()) {
                                continue;
                            }
                            let ends = m
                                .as_str()
                                .char_indices()
                                .skip(1)
                                .filter(|(i, c)| {
                                    !is_word(*c) || !m.as_str()[..*i].ends_with(is_word)
                                })
                                .map(|(i, _)| i)
                                .chain([m.as_str().len()]);
                            for end in ends {
                                let lower = m.as_str()[..end].to_lowercase();
                                if let Some(path) = self.by_lower.get(&lower) {
                                    out.push(Mention {
                                        path: path.clone(),
                                        line_offset: line_start,
                                        range: line_start + m.start()..line_start + m.start() + end,
                                    });
                                }
                            }
                        }
                    }
                    line_start += line.len();
                }
                out
            }
        }
    }

    /// Both matchers over `texts` for `names`, which must find the same.
    fn agree(names: &[Name<'_>], texts: &[(String, String)]) -> usize {
        use rayon::prelude::*;
        let new = Finder::new(names);
        let old = reference::Finder::new(names);
        assert_eq!(new.is_some(), old.is_some(), "{names:?}");
        let (Some(new), Some(old)) = (new, old) else {
            return 0;
        };
        texts
            .par_iter()
            .map(|(path, text)| {
                let found = new.find(text);
                assert_eq!(found, old.find(text), "{path} for {names:?}");
                found.len()
            })
            .sum()
    }

    /// The notes of a vault on disk, with their names and aliases.
    fn vault(root: &std::path::Path) -> Vec<(String, String, Vec<String>)> {
        let mut out = Vec::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if path.is_dir() {
                    if !name.starts_with('.') {
                        dirs.push(path);
                    }
                } else if let Some(base) = name.strip_suffix(".md") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let mut names = vec![base.to_string()];
                    names.extend(scoria_cache::frontmatter_aliases(
                        &scoria_cache::index_markdown(&text),
                    ));
                    let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                    out.push((rel.replace('\\', "/"), text, names));
                }
            }
        }
        out.sort();
        out
    }

    /// The trie and the regex on two real vaults: every note's names and
    /// aliases at once over every note (the Outgoing links pane's search),
    /// and each of a spread of notes' own names over every note (the
    /// Backlinks pane's).
    #[test]
    fn the_trie_finds_what_the_regex_found_on_the_corpus_and_demo_vaults() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for (root, stride) in [
            (here.join("../scoria-markdown/tests/corpus/vault"), 20),
            (here.join("../../docs/scoria-demo"), 1),
        ] {
            let notes = vault(&root);
            assert!(notes.len() > 20, "{} has its notes", root.display());
            let texts: Vec<(String, String)> = notes
                .iter()
                .map(|(p, t, _)| (p.clone(), t.clone()))
                .collect();
            let all: Vec<Name<'_>> = notes
                .iter()
                .flat_map(|(p, _, names)| names.iter().map(move |n| Name { text: n, path: p }))
                .collect();
            let mut found = agree(&all, &texts);
            assert!(found > 100, "{}: {found} mentions", root.display());
            for (path, _, names) in notes.iter().step_by(stride) {
                let own: Vec<Name<'_>> = names.iter().map(|n| Name { text: n, path }).collect();
                found += agree(&own, &texts);
            }
            println!("{}: {found} mentions agree", root.display());
        }
    }

    /// Text and names drawn at random from characters where the two could
    /// part: case folds that cross ASCII (the Kelvin sign, the long s), a
    /// fold that changes length (`ẞ`), a mark that is a word character only
    /// case-insensitively (U+0345, which folds with `ι`), digits, `_`,
    /// punctuation names may hold, link and code syntax, fences, CRLF.
    #[test]
    fn the_trie_finds_what_the_regex_found_on_random_text() {
        let alphabet: Vec<char> = "abkKsSß ẞſKΙιͅ_1٣.-#()[]|`\n\r ~/éÉ".chars().collect();
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let words = [
            "ab", "kS", "[[", "]]", "](", ")", "```", "\n", "ak", "sß", "Ka b",
        ];
        let mut found = 0;
        for case in 0..3000 {
            let piece = |len: usize, next: &mut dyn FnMut(usize) -> usize| {
                (0..len)
                    .map(|_| {
                        if next(3) == 0 {
                            words[next(words.len())].to_string()
                        } else {
                            alphabet[next(alphabet.len())].to_string()
                        }
                    })
                    .collect::<String>()
            };
            let names: Vec<String> = (0..1 + next(5))
                .map(|_| {
                    let len = 1 + next(4);
                    piece(len, &mut next).replace(['\n', '\r'], "")
                })
                .collect();
            let refs: Vec<Name<'_>> = names
                .iter()
                .enumerate()
                .map(|(i, n)| Name {
                    text: n,
                    path: ["A.md", "B.md", "C.md", "D.md", "E.md"][i],
                })
                .collect();
            let texts: Vec<(String, String)> = (0..4)
                .map(|i| {
                    let len = next(60);
                    (format!("case {case} text {i}"), piece(len, &mut next))
                })
                .collect();
            found += agree(&refs, &texts);
        }
        assert!(found > 500, "the cases find something: {found}");
    }

    /// The text side keys ASCII without the table: that must be the least
    /// character of its fold class, as the names side computes it.
    #[test]
    fn ascii_keys_are_the_least_of_their_fold_class() {
        for c in (0u8..128).map(char::from) {
            assert_eq!(
                fold_set(c).into_iter().min(),
                Some(c.to_ascii_uppercase()),
                "{c:?}"
            );
        }
    }

    /// Keying by the least member is only right if `(?i)c` matches the same
    /// set from every member of the set: the fold classes partition.
    #[test]
    fn fold_classes_partition_the_characters() {
        for c in (0..=0x10ffffu32).filter_map(char::from_u32) {
            let set = fold_set(c);
            if set.len() > 1 {
                for &member in &set {
                    assert_eq!(fold_set(member), set, "{c:?} and {member:?}");
                }
            }
        }
    }

    #[test]
    fn empty_name_sets_build_nothing() {
        assert!(Finder::new(&[]).is_none());
        assert!(Finder::new(&[Name {
            text: "a",
            path: "a.md"
        }])
        .is_none());
    }
}
