//! Every ported pattern compiles.
//!
//! A pattern that does not is silently inert at runtime — the engine skips
//! it rather than panicking — so without this test a mistranslated regex
//! would show up only as a language that quietly stops highlighting one
//! kind of token. JavaScript's syntax is close to Rust's but not the same:
//! `/…/i` has to become `(?i)…`, `\/` is not an escape, and a `[` inside a
//! character class has to be escaped.

use scoria_highlight::compiled::compile;
use scoria_highlight::languages::templating::PLACEHOLDERS;
use scoria_highlight::languages::{js_templates, LANGUAGES};

#[test]
fn every_pattern_compiles() {
    let mut bad = Vec::new();
    let mut seen = 0;
    let mut stack: Vec<&'static scoria_highlight::grammar::Grammar> =
        LANGUAGES.iter().map(|(_, _, g)| *g).collect();
    // The markup a templating hook switches to: Latte's is its own, and
    // reached from no language.
    stack.extend(PLACEHOLDERS.iter().map(|t| t.markup));
    // The two grammars the js-templates hook builds, reached from no
    // language either.
    stack.push(&js_templates::FIND_INTERPOLATION);
    stack.push(&js_templates::SPLIT_INTERPOLATION);
    for t in PLACEHOLDERS {
        seen += 1;
        let source = t.pattern.concat();
        if let Err(why) = fancy_regex::Regex::new(&source) {
            bad.push(format!("{} placeholders {source}: {why:?}", t.language));
        }
    }
    let mut done: Vec<usize> = Vec::new();
    while let Some(g) = stack.pop() {
        let key = g as *const _ as usize;
        if done.contains(&key) {
            continue;
        }
        done.push(key);
        let sources: Vec<_> = g.entries().collect();
        for (kind_ix, (kind, patterns)) in compile(g).entries.iter().enumerate() {
            for (ix, pat) in patterns.iter().enumerate() {
                seen += 1;
                if pat.re.is_none() {
                    let source = sources[kind_ix].1[ix].source();
                    let why = fancy_regex::Regex::new(&source).err();
                    bad.push(format!("{kind}[{ix}] {source}: {why:?}"));
                }
                if let Some(inside) = pat.inside {
                    stack.push(inside);
                }
            }
        }
    }
    assert!(seen > 0, "no patterns were reached");
    assert!(
        bad.is_empty(),
        "{} of {seen} patterns did not compile: {bad:#?}",
        bad.len()
    );
}

/// Every name and alias resolves, and nothing is registered twice.
#[test]
fn the_language_table_is_unambiguous() {
    let mut names = Vec::new();
    for (id, aliases, _) in LANGUAGES {
        names.push(*id);
        names.extend(aliases.iter().copied());
    }
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "a name is registered twice");
    for name in names {
        assert!(
            scoria_highlight::languages::grammar(name).is_some(),
            "{name} does not resolve"
        );
        assert_eq!(name, name.to_ascii_lowercase(), "{name} is not lowercase");
    }
    // A name the js-templates hook is keyed on resolves too.
    for name in js_templates::LANGUAGES {
        assert!(
            scoria_highlight::languages::grammar(name).is_some(),
            "the js-templates hook runs for {name}, which does not resolve"
        );
    }
}
