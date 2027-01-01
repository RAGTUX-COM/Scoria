//! Django/Jinja2 (`jinja2`).
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-django.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static DJANGO: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"^\{#[\s\S]*?#\}$"])]),
    e("tag", &[pa(&[r"(^\{%[+-]?\s*)\w+"], LB, &["keyword"])]),
    e(
        "delimiter",
        &[pa(&[r"^\{[{%][+-]?|[+-]?[}%]\}$"], 0, &["punctuation"])],
    ),
    e("string", &[pf(&[r#"("|')(?:\\.|(?!\1)[^\\\r\n])*\1"#], GR)]),
    e("filter", &[pa(&[r"(\|)\w+"], LB, &["function"])]),
    e(
        "test",
        &[pa(
            &[r"(\bis\s+(?:not\s+)?)(?!not\b)\w+"],
            LB,
            &["function"],
        )],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w+(?=\s*\()"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:and|as|by|else|for|if|import|in|is|loop|not|or|recursive|with|without)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[r"[-+%=]=?|!=|\*\*?=?|//?=?|<[<=>]?|>[=>]?|[\&|^\~]"])],
    ),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?\b"])]),
    e("boolean", &[p(&[r"[Ff]alse|[Nn]one|[Tt]rue"])]),
    e("variable", &[p(&[r"\b\w+\b"])]),
    e("punctuation", &[p(&[r"[{}\[\](),.:;]"])]),
]);
