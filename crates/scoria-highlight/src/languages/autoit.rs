//! AutoIt.
//!
//! Ported from Prism 1.29.0's `prism-autoit.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static AUTOIT: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            p(&[r";.*"]),
            pf(
                &[r"(?m)(^[\t ]*)#(?:comments-start|cs)[\s\S]*?^[ \t]*#(?:ce|comments-end)"],
                LB,
            ),
        ],
    ),
    e(
        "url",
        &[pf(
            &[r#"(?m)(^[\t ]*#include\s+)(?:<[^\r\n>]+>|"[^\r\n"]+")"#],
            LB,
        )],
    ),
    e(
        "string",
        &[pi(
            &[r#"(["'])(?:\1\1|(?!\1)[^\r\n])*\1"#],
            GR,
            &AUTOIT_STRING,
        )],
    ),
    e(
        "directive",
        &[pa(&[r"(?m)(^[\t ]*)#[\w-]+"], LB, &["keyword"])],
    ),
    e("function", &[p(&[r"\b\w+(?=\()"])]),
    e("variable", &[p(&[r"[$@]\w+"])]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:Case|Const|Continue(?:Case|Loop)|Default|Dim|Do|Else(?:If)?|End(?:Func|If|Select|",
            r"Switch|With)|Enum|Exit(?:Loop)?|For|Func|Global|If|In|Local|Next|Null|ReDim|Select|Static|",
            r"Step|Switch|Then|To|Until|Volatile|WEnd|While|With)\b",
        ])],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:0x[\da-f]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:False|True)\b"])]),
    e(
        "operator",
        &[p(&[r"(?i)<[=>]?|[-+*/=\&>]=?|[?^]|\b(?:And|Not|Or)\b"])],
    ),
    e("punctuation", &[p(&[r"[\[\]().,:]"])]),
]);

pub(super) static AUTOIT_STRING: Grammar = Grammar::new(&[e("variable", &[p(&[r"([%$@])\w+\1"])])]);
