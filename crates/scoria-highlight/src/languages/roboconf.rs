//! Roboconf.
//!
//! Ported from Prism 1.29.0's `prism-roboconf.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, LB};

pub static ROBOCONF: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"#.*"])]),
    e(
        "keyword",
        &[pf(
            &[r"(^|\s)(?:(?:external|import)\b|(?:facet|instance of)(?=[ \t]+[\w-]+[ \t]*\{))"],
            LB,
        )],
    ),
    e(
        "component",
        &[pa(&[r"[\w-]+(?=[ \t]*\{)"], 0, &["variable"])],
    ),
    e("property", &[p(&[r"[\w.-]+(?=[ \t]*:)"])]),
    e(
        "value",
        &[pa(&[r"(=[ \t]*(?![ \t]))[^,;]+"], LB, &["attr-value"])],
    ),
    e("optional", &[pa(&[r"\(optional\)"], 0, &["builtin"])]),
    e("wildcard", &[pa(&[r"(\.)\*"], LB, &["operator"])]),
    e("punctuation", &[p(&[r"[{},.;:=]"])]),
]);
