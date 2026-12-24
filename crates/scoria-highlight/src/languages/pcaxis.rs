//! PC-Axis (`px`).
//!
//! Ported from Prism 1.29.0's `prism-pcaxis.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static PCAXIS: Grammar = Grammar::new(&[
    e("string", &[p(&[r#""[^"]*""#])]),
    e(
        "keyword",
        &[pi(
            &[
                r#"((?:^|;)\s*)[-A-Z\d]+(?:\s*\[[-\w]+\])?(?:\s*\("[^"]*"(?:,\s*"[^"]*")*\))?(?=\s*=)"#,
            ],
            LB | GR,
            &PCAXIS_KEYWORD,
        )],
    ),
    e("operator", &[p(&[r"="])]),
    e(
        "tlist",
        &[pi(
            &[r#"TLIST\s*\(\s*\w+(?:(?:\s*,\s*"[^"]*")+|\s*,\s*"[^"]*"-"[^"]*")?\s*\)"#],
            GR,
            &PCAXIS_TLIST,
        )],
    ),
    e("punctuation", &[p(&[r"[;,]"])]),
    e("number", &[pf(&[r"(^|\s)\d+(?:\.\d+)?(?!\S)"], LB)]),
    e("boolean", &[p(&[r"NO|YES"])]),
]);

pub(super) static PCAXIS_KEYWORD: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"^[-A-Z\d]+"])]),
    e(
        "language",
        &[pi(&[r"^(\s*)\[[-\w]+\]"], LB, &PCAXIS_KEYWORD_LANGUAGE)],
    ),
    e(
        "sub-key",
        &[pi(&[r"^(\s*)\S[\s\S]*"], LB, &PCAXIS_KEYWORD_SUB_KEY)],
    ),
]);

pub(super) static PCAXIS_KEYWORD_LANGUAGE: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r"^\[|\]$"])]),
    e("property", &[p(&[r"[-\w]+"])]),
]);

pub(super) static PCAXIS_KEYWORD_SUB_KEY: Grammar = Grammar::new(&[
    e("parameter", &[pa(&[r#""[^"]*""#], 0, &["property"])]),
    e("punctuation", &[p(&[r"^\(|\)$|,"])]),
]);

pub(super) static PCAXIS_TLIST: Grammar = Grammar::new(&[
    e("function", &[p(&[r"^TLIST"])]),
    e("property", &[pf(&[r"^(\s*\(\s*)\w+"], LB)]),
    e("string", &[p(&[r#""[^"]*""#])]),
    e("punctuation", &[p(&[r"[(),]"])]),
    e("operator", &[p(&[r"-"])]),
]);
