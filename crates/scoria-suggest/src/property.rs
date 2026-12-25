//! What the Properties block suggests: property names under a row's name
//! field, and the vault's values under a text, list or tags value field.
//!
//! Observed on Obsidian 1.15.1 (`tools/obsidian-probe/property-suggestions.mjs`,
//! [[Specification#Observed property suggestions, Obsidian 1.15.1]]):
//!
//! - A name field lists every property the vault knows, in the order they
//!   became known (`scoria_cache::known_properties`), without the ones the
//!   note already has -- but with the row's own name, when a row is being
//!   renamed. The list is not capped.
//! - A value field lists the property's values across the vault, sorted
//!   without regard to case; a list or tags field leaves out the items the
//!   note already has, a text field keeps its own value. At most
//!   [`VALUE_LIMIT`] rows, counted after the query has filtered them.
//! - What is typed filters both the same way: every word of it must be in
//!   the row, any case, and every place a word is found is lit. Characters
//!   scattered through the row do not match (`sts` finds no `status`).
//! - A text value's field is the exception to "any case": a capital in what
//!   is typed finds nothing there, not even the value written with it
//!   ([`text_value_rows`]).
//! - The rows that match are ordered by how the match sits: fewer lit runs
//!   first, then a shorter stretch from the first run to the last, then a
//!   match nearer the start, then a shorter row. Rows that tie keep the
//!   order they were listed in.

use scoria_formats::properties::PropertyType;
use std::ops::Range;

/// Rows a value list shows at most: a key with 130 values listed 100, and
/// `val1` typed listed the 31 that hold it, the hundredth and later among
/// them (`s10`). The name list has no cap (76 rows listed).
pub const VALUE_LIMIT: usize = 100;

/// One row of either list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyRow {
    /// What the row reads: a property's name, or a value as the block shows
    /// it (a wikilink without its brackets).
    pub label: String,
    /// What picking the row puts in the field: the name, or the value as
    /// the note stores it.
    pub value: String,
    /// The icon's type for a name row: the property's type as the vault
    /// knows it, `None` for one whose values are mappings.
    pub ty: Option<PropertyType>,
    /// A value that is a wikilink, drawn with a link icon.
    pub link: bool,
    /// Byte ranges of `label` the query matched.
    pub ranges: Vec<Range<usize>>,
}

/// Every place a word of `query` is found in `text`, any case, merged where
/// they touch; `None` unless every word is found. An empty query matches
/// with nothing lit.
pub fn word_matches(query: &str, text: &str) -> Option<Vec<Range<usize>>> {
    // Lowercasing can change a character's width, so every byte of the
    // lowered copy remembers the character it came from.
    let mut lower = String::with_capacity(text.len());
    let mut source: Vec<Range<usize>> = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        lower.extend(c.to_lowercase());
        source.resize(lower.len(), at..at + c.len_utf8());
    }
    let mut found: Vec<Range<usize>> = Vec::new();
    for word in query.split_whitespace() {
        let word = word.to_lowercase();
        let mut from = 0;
        let mut any = false;
        while let Some(at) = lower[from..].find(&word).map(|i| i + from) {
            any = true;
            let end = at + word.len();
            let start = source[at].start;
            let stop = source[at..end].iter().map(|r| r.end).max().unwrap_or(start);
            found.push(start..stop);
            from = end;
        }
        if !any {
            return None;
        }
    }
    found.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in found {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    Some(merged)
}

/// How a match sits in its row, smaller first: the lit runs, the stretch
/// they span, where the first starts, and the row's length.
fn rank(ranges: &[Range<usize>], label: &str) -> (usize, usize, usize, usize) {
    let first = ranges.first().map_or(0, |r| r.start);
    let last = ranges.last().map_or(0, |r| r.end);
    (ranges.len(), last - first, first, label.chars().count())
}

/// Keeps the rows `query` matches, lights them and puts the best first.
fn filter(rows: Vec<PropertyRow>, query: &str) -> Vec<PropertyRow> {
    if query.trim().is_empty() {
        return rows;
    }
    let mut kept: Vec<PropertyRow> = rows
        .into_iter()
        .filter_map(|mut row| {
            row.ranges = word_matches(query, &row.label)?;
            Some(row)
        })
        .collect();
    // Stable: ties stay in the order they were listed.
    kept.sort_by_key(|row| rank(&row.ranges, &row.label));
    kept
}

/// The rows under a property's name field holding `query`.
///
/// `known` is the vault's properties in the order to list them, `on_note`
/// the names the note's block already has, and `own` the name of the row
/// being renamed (`None` for a row being added): the note's other names are
/// left out, any case of them, and the row's own stays.
pub fn key_rows(
    known: &[(String, Option<PropertyType>)],
    on_note: &[String],
    own: Option<&str>,
    query: &str,
) -> Vec<PropertyRow> {
    let own = own.map(str::to_lowercase);
    let taken: Vec<String> = on_note.iter().map(|k| k.to_lowercase()).collect();
    let rows = known
        .iter()
        .filter(|(name, _)| {
            let lower = name.to_lowercase();
            own.as_deref() == Some(lower.as_str()) || !taken.contains(&lower)
        })
        .map(|(name, ty)| PropertyRow {
            label: name.clone(),
            value: name.clone(),
            ty: *ty,
            link: false,
            ranges: Vec::new(),
        })
        .collect();
    filter(rows, query)
}

/// Whether a value field of this type suggests at all: text, list and tags
/// do; aliases, number, date, date and time and checkbox open no list
/// (`s08`, `s09`).
pub fn suggests_values(ty: PropertyType) -> bool {
    matches!(
        ty,
        PropertyType::Text | PropertyType::MultiText | PropertyType::Tags
    )
}

/// The body of a value that is one wikilink, alias and subpath kept.
fn wikilink(value: &str) -> Option<&str> {
    let body = value.strip_prefix("[[")?.strip_suffix("]]")?;
    (!body.is_empty() && !body.contains("[[") && !body.contains("]]")).then_some(body)
}

/// The rows under a value field holding `query`: `values` (already sorted)
/// without the items in `taken`, any case of them, filtered and capped.
pub fn value_rows(values: &[String], taken: &[String], query: &str) -> Vec<PropertyRow> {
    let taken: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    let rows = values
        .iter()
        .filter(|v| !taken.contains(&v.to_lowercase()))
        .map(|v| {
            let link = wikilink(v);
            let label = match link {
                // The alias is what a link shows, else its target.
                Some(body) => body.rsplit('|').next().unwrap_or(body).to_string(),
                None => v.clone(),
            };
            PropertyRow {
                label,
                value: v.clone(),
                ty: None,
                link: link.is_some(),
                ranges: Vec::new(),
            }
        })
        .collect();
    let mut rows = filter(rows, query);
    rows.truncate(VALUE_LIMIT);
    rows
}

/// The rows under a text property's value field holding `query`: the
/// property's values, the note's own among them.
///
/// A query with a capital in it lists nothing. Obsidian 1.15.1 was seen to
/// do so for `D`, `Dr`, `DRAFT`, `dRAFT`, `Do` and `IN` over the values
/// `done`, `draft`, `Draft` and `in review`, where `d` listed three of them
/// (`s07`, `s12`): the text field looks what was typed up as typed in the
/// values lowered. A list's or a tag's input lowers both (`A` listed `ash`
/// and `Basalt`), and so does a name's.
pub fn text_value_rows(values: &[String], query: &str) -> Vec<PropertyRow> {
    if query.chars().any(char::is_uppercase) {
        return Vec::new();
    }
    value_rows(values, &[], query)
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    /// The probe's vault, in the order its popup listed the names with
    /// nothing typed (`s01`, the note with no properties).
    fn known() -> Vec<(String, Option<PropertyType>)> {
        use PropertyType::*;
        [
            ("rating", Number),
            ("due", Date),
            ("when", DateTime),
            ("done", Checkbox),
            ("topics", MultiText),
            ("bulklist", MultiText),
            ("unused", Number),
            ("aliases", Aliases),
            ("cssclasses", MultiText),
            ("tags", Tags),
            ("status", Text),
            ("author", Text),
            ("Zeta", Text),
            ("stat", Text),
            ("last-status", Text),
            ("alpha", Text),
            ("tsatus", Text),
            ("Status2", Text),
            ("my status", Text),
            ("link", Text),
            ("bulk", Text),
        ]
        .into_iter()
        .map(|(k, t)| (k.to_string(), Some(t)))
        .collect()
    }

    /// `Target.md`'s own keys.
    fn on_note() -> Vec<String> {
        [
            "status",
            "topics",
            "tags",
            "aliases",
            "cssclasses",
            "rating",
            "due",
            "when",
            "done",
        ]
        .map(String::from)
        .to_vec()
    }

    fn labels(rows: &[PropertyRow]) -> Vec<&str> {
        rows.iter().map(|r| r.label.as_str()).collect()
    }

    fn lit(row: &PropertyRow) -> Vec<&str> {
        row.ranges.iter().map(|r| &row.label[r.clone()]).collect()
    }

    fn keys(query: &str) -> Vec<PropertyRow> {
        key_rows(&known(), &on_note(), None, query)
    }

    #[test]
    fn an_empty_name_lists_what_the_note_lacks_in_the_order_known() {
        assert_eq!(
            labels(&keys("")),
            [
                "bulklist",
                "unused",
                "author",
                "Zeta",
                "stat",
                "last-status",
                "alpha",
                "tsatus",
                "Status2",
                "my status",
                "link",
                "bulk"
            ]
        );
        // A note with no properties is offered every name, the built-in
        // ones where `types.json` has them.
        let all = key_rows(&known(), &[], None, "");
        assert_eq!(all.len(), known().len());
        assert_eq!(all[7].label, "aliases");
        assert_eq!(all[7].ty, Some(PropertyType::Aliases));
    }

    #[test]
    fn the_notes_names_are_left_out_in_any_case() {
        let rows = key_rows(&known(), &["STATUS".into(), "zeta".into()], None, "");
        assert!(!labels(&rows).contains(&"status"));
        assert!(!labels(&rows).contains(&"Zeta"));
        assert!(labels(&rows).contains(&"Status2"));
    }

    /// `s02`: every typed query and the rows it left, in order.
    #[test]
    fn typed_names_match_as_the_probe_listed_them() {
        let cases: &[(&str, &[&str])] = &[
            (
                "s",
                &[
                    "stat",
                    "unused",
                    "bulklist",
                    "tsatus",
                    "Status2",
                    "my status",
                    "last-status",
                ],
            ),
            (
                "st",
                &["stat", "Status2", "my status", "bulklist", "last-status"],
            ),
            ("sta", &["stat", "Status2", "my status", "last-status"]),
            (
                "ST",
                &["stat", "Status2", "my status", "bulklist", "last-status"],
            ),
            ("tus", &["tsatus", "Status2", "my status", "last-status"]),
            ("sts", &[]),
            ("stts", &[]),
            (
                "a",
                &[
                    "author",
                    "stat",
                    "tsatus",
                    "Status2",
                    "Zeta",
                    "my status",
                    "alpha",
                    "last-status",
                ],
            ),
            ("my s", &["my status"]),
            ("mystatus", &[]),
            ("status", &["Status2", "my status", "last-status"]),
            ("zz", &[]),
            ("unu", &["unused"]),
            // The note has them already.
            ("tag", &[]),
            ("alias", &[]),
            ("css", &[]),
            (
                "u s",
                &[
                    "unused",
                    "tsatus",
                    "Status2",
                    "bulklist",
                    "my status",
                    "last-status",
                ],
            ),
        ];
        for (query, want) in cases {
            assert_eq!(labels(&keys(query)), *want, "query {query:?}");
        }
    }

    #[test]
    fn every_place_a_word_is_found_is_lit() {
        let rows = keys("s");
        let by = |label: &str| lit(rows.iter().find(|r| r.label == label).unwrap());
        assert_eq!(by("stat"), ["s"]);
        assert_eq!(by("Status2"), ["S", "s"]);
        assert_eq!(by("last-status"), ["s", "s", "s"]);
        // Two words: runs that touch are one.
        let rows = keys("u s");
        let by = |label: &str| lit(rows.iter().find(|r| r.label == label).unwrap());
        assert_eq!(by("unused"), ["u", "us"]);
        assert_eq!(by("tsatus"), ["s", "us"]);
        assert_eq!(by("bulklist"), ["u", "s"]);
        assert_eq!(lit(&keys("my s")[0]), ["my", "s", "s"]);
    }

    /// `s06`: an existing row's name field lists its own name too.
    #[test]
    fn a_row_being_renamed_keeps_its_own_name() {
        let rows = key_rows(&known(), &on_note(), Some("status"), "status");
        assert_eq!(
            labels(&rows),
            ["status", "Status2", "my status", "last-status"]
        );
        let rows = key_rows(&known(), &on_note(), Some("status"), "atus");
        assert_eq!(
            labels(&rows),
            ["status", "tsatus", "Status2", "my status", "last-status"]
        );
    }

    fn values(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// `s07`: a text field's rows for what is typed.
    #[test]
    fn a_text_value_lists_the_vaults_values_its_own_among_them() {
        let status = values(&["done", "draft", "Draft", "in review"]);
        assert_eq!(labels(&text_value_rows(&status, "")), status);
        assert_eq!(
            labels(&text_value_rows(&status, "d")),
            ["done", "draft", "Draft"]
        );
        // The field opens holding its value, which is the query.
        assert_eq!(
            labels(&text_value_rows(&status, "draft")),
            ["draft", "Draft"]
        );
        assert_eq!(labels(&text_value_rows(&status, "raf")), ["draft", "Draft"]);
        assert!(text_value_rows(&status, "rv").is_empty());
        let rows = text_value_rows(&status, "in r");
        assert_eq!(labels(&rows), ["in review"]);
        assert_eq!(lit(&rows[0]), ["in", "r"]);
    }

    /// `s07` and `s12`: a capital typed into a text value finds nothing.
    #[test]
    fn a_capital_typed_into_a_text_value_lists_nothing() {
        let status = values(&["done", "draft", "Draft", "in review"]);
        for query in ["D", "Dr", "DRAFT", "dRAFT", "Do", "IN"] {
            assert!(text_value_rows(&status, query).is_empty(), "{query}");
        }
        // A list's input does not mind.
        assert_eq!(labels(&value_rows(&status, &[], "DR")), ["draft", "Draft"]);
    }

    /// `s08`: a list leaves out what the note has.
    #[test]
    fn a_list_value_leaves_out_the_items_the_note_has() {
        let topics = values(&["ash", "Basalt", "rock"]);
        let taken = values(&["rock"]);
        assert_eq!(labels(&value_rows(&topics, &taken, "")), ["ash", "Basalt"]);
        let rows = value_rows(&topics, &taken, "A");
        assert_eq!(labels(&rows), ["ash", "Basalt"]);
        assert_eq!(lit(&rows[1]), ["a", "a"]);
        assert_eq!(labels(&value_rows(&topics, &taken, "sh")), ["ash"]);
        assert!(value_rows(&topics, &values(&["ROCK", "ash", "basalt"]), "").is_empty());
    }

    /// `s10`: 130 values list 100, and a query is applied before the cap.
    #[test]
    fn the_value_list_is_capped_after_the_query() {
        let bulk: Vec<String> = (1..=130).map(|i| format!("val{i:03}")).collect();
        let rows = value_rows(&bulk, &[], "");
        assert_eq!(rows.len(), VALUE_LIMIT);
        assert_eq!(rows[99].label, "val100");
        let rows = value_rows(&bulk, &[], "val1");
        assert_eq!(rows.len(), 31);
        assert_eq!(rows[0].label, "val100");
        assert_eq!(rows[30].label, "val130");
        // Names are not capped.
        let many: Vec<(String, Option<PropertyType>)> =
            (0..150).map(|i| (format!("k{i}"), None)).collect();
        assert_eq!(key_rows(&many, &[], None, "").len(), 150);
    }

    /// `s05` and `s07`, the `link` key: a wikilink is listed by what it
    /// shows, and picked whole.
    #[test]
    fn a_wikilink_value_reads_as_its_link() {
        let rows = value_rows(&values(&["[[A]]", "[[B|Bee]]", "plain [[x]]"]), &[], "");
        assert_eq!(labels(&rows), ["A", "Bee", "plain [[x]]"]);
        assert_eq!(rows[0].value, "[[A]]");
        assert!(rows[0].link && rows[1].link && !rows[2].link);
    }

    #[test]
    fn only_text_list_and_tags_suggest_values() {
        use PropertyType::*;
        for ty in [Text, MultiText, Tags] {
            assert!(suggests_values(ty));
        }
        for ty in [Aliases, Number, Date, DateTime, Checkbox] {
            assert!(!suggests_values(ty));
        }
    }

    #[test]
    fn a_match_keeps_whole_characters_where_lowercasing_changes_width() {
        let m = word_matches("i", "\u{130}x").unwrap();
        assert_eq!(m, [0..2]);
        assert!(word_matches("", "anything").unwrap().is_empty());
    }
}
