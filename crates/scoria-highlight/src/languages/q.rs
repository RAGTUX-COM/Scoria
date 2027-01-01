//! Q (kdb+ database).
//!
//! Ported from Prism 1.29.0's `prism-q.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static Q: Grammar = Grammar::new(&[
    e("string", &[p(&[r#""(?:\\.|[^"\\\r\n])*""#])]),
    e(
        "comment",
        &[
            pf(&[r"([\t )\]}])/.*"], LB | GR),
            pf(
                &[
                    r"(^|\r?\n|\r)/[\t ]*(?:(?:\r?\n|\r)(?:.*(?:\r?\n|\r(?!\n)))*?(?:\\(?=[\t ]*(?:\r?\n|\r))|$)|",
                    r"\S.*)",
                ],
                LB | GR,
            ),
            pf(&[r"(?m)^\\[\t ]*(?:\r?\n|\r)[\s\S]+"], GR),
            pf(&[r"(?m)^#!.+"], GR),
        ],
    ),
    e("symbol", &[p(&[r"`(?::\S+|[\w.]*)"])]),
    e(
        "datetime",
        &[pa(
            &[
                r"0N[mdzuvt]|0W[dtz]|\d{4}\.\d\d(?:m|\.\d\d(?:T(?:\d\d(?::\d\d(?::\d\d(?:[.:]\d\d\d)?)?)?)?)",
                r"?[dz]?)|\d\d:\d\d(?::\d\d(?:[.:]\d\d\d)?)?[uvt]?",
            ],
            0,
            &["number"],
        )],
    ),
    e(
        "number",
        &[p(&[
            r"\b(?![01]:)(?:0N[hje]?|0W[hj]?|0[wn]|0x[\da-fA-F]+|\d+(?:\.\d*)?(?:e[+-]?\d+)?[hjfeb]?)",
        ])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\\\w+\b|\b(?:abs|acos|aj0?|all|and|any|asc|asin|asof|atan|attr|avgs?|binr?|by|ceiling|cols|",
            r"cor|cos|count|cov|cross|csv|cut|delete|deltas|desc|dev|differ|distinct|div|do|dsave|ej|",
            r"enlist|eval|except|exec|exit|exp|fby|fills|first|fkeys|flip|floor|from|get|getenv|group|",
            r"gtime|hclose|hcount|hdel|hopen|hsym|iasc|identity|idesc|if|ij|in|insert|inter|inv|keys?|",
            r"last|like|list|ljf?|load|log|lower|lsq|ltime|ltrim|mavg|maxs?|mcount|md5|mdev|med|meta|",
            r"mins?|mmax|mmin|mmu|mod|msum|neg|next|not|null|or|over|parse|peach|pj|plist|prds?|prev|",
            r"prior|rand|rank|ratios|raze|read0|read1|reciprocal|reval|reverse|rload|rotate|rsave|rtrim|",
            r"save|scan|scov|sdev|select|set|setenv|show|signum|sin|sqrt|ssr?|string|sublist|sums?|sv|",
            r"svar|system|tables|tan|til|trim|txf|type|uj|ungroup|union|update|upper|upsert|value|var|",
            r"views?|vs|wavg|where|while|within|wj1?|wsum|ww|xasc|xbar|xcols?|xdesc|xexp|xgroup|xkey|",
            r"xlog|xprev|xrank)\b",
        ])],
    ),
    e("adverb", &[pa(&[r"['/\\]:?|\beach\b"], 0, &["function"])]),
    e(
        "verb",
        &[pa(
            &[r"(?:\B\.\B|\b[01]:|<[=>]?|>=?|[:+\-*%,!?\~=|$\&#@^]):?|\b_\b:?"],
            0,
            &["operator"],
        )],
    ),
    e("punctuation", &[p(&[r"[(){}\[\];.]"])]),
]);
