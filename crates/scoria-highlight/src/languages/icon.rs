//! Icon.
//!
//! Ported from Prism 1.29.0's `prism-icon.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static ICON: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"#.*"])]),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:(?!\1)[^\\\r\n_]|\\.|_(?!\1)(?:\r\n|[\s\S]))*\1"#],
            GR,
        )],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b(?:\d+r[a-z\d]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b|\.\d+\b",
        ])],
    ),
    e(
        "builtin-keyword",
        &[pa(
            &[
                r"&(?:allocated|ascii|clock|collections|cset|current|date|dateline|digits|dump|e|",
                r"error(?:number|text|value)?|errout|fail|features|file|host|input|lcase|letters|level|line|",
                r"main|null|output|phi|pi|pos|progname|random|regions|source|storage|subject|time|trace|",
                r"ucase|version)\b",
            ],
            0,
            &["variable"],
        )],
    ),
    e("directive", &[pa(&[r"\$\w+"], 0, &["builtin"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:break|by|case|create|default|do|else|end|every|fail|global|if|initial|invocable|link|",
            r"local|next|not|of|procedure|record|repeat|return|static|suspend|then|to|until|while)\b",
        ])],
    ),
    e("function", &[p(&[r"\b(?!\d)\w+(?=\s*[({]|\s*!\s*\[)"])]),
    e(
        "operator",
        &[p(&[
            r"[+-]:(?!=)|(?:[/?@^%\&]|\+\+?|--?|==?=?|~==?=?|\*\*?|\|\|\|?|<(?:->?|<?=?)|>>?=?)(?::=)?|",
            r":(?:=:?)?|[!.\\|\~]",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[\](){},;]"])]),
]);
