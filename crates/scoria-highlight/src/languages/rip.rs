//! Rip.
//!
//! Ported from Prism 1.29.0's `prism-rip.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR, LB};

pub static RIP: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"#.*"], GR)]),
    e("char", &[pf(&[r#"\B`[^\s`'",.:;#/\\()<>\[\]{}]\b"#], GR)]),
    e("string", &[pf(&[r#"("|')(?:\\.|(?!\1)[^\\\r\n])*\1"#], GR)]),
    e(
        "regex",
        &[pf(
            &[r"(^|[^/])/(?!/)(?:\[[^\n\r\]]*\]|\\.|[^/\\\r\n\[])+/(?=\s*(?:$|[\r\n,.;})]))"],
            LB | GR,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?:=>|->)|\b(?:case|catch|class|else|exit|finally|if|raise|return|switch|try)\b",
        ])],
    ),
    e("builtin", &[p(&[r"@|\bSystem\b"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("date", &[p(&[r"\b\d{4}-\d{2}-\d{2}\b"])]),
    e("time", &[p(&[r"\b\d{2}:\d{2}:\d{2}\b"])]),
    e(
        "datetime",
        &[p(&[r"\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\b"])],
    ),
    e(
        "symbol",
        &[p(&[
            r#":[^\d\s`'",.:;#/\\()<>\[\]{}][^\s`'",.:;#/\\()<>\[\]{}]*"#,
        ])],
    ),
    e("number", &[p(&[r"[+-]?\b(?:\d+\.\d+|\d+)\b"])]),
    e("punctuation", &[p(&[r"(?:\.{2,3})|[`,.:;=/\\()<>\[\]{}]"])]),
    e(
        "reference",
        &[p(&[
            r#"[^\d\s`'",.:;#/\\()<>\[\]{}][^\s`'",.:;#/\\()<>\[\]{}]*"#,
        ])],
    ),
]);
