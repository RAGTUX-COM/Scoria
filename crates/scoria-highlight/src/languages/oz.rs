//! Oz.
//!
//! Ported from Prism 1.29.0's `prism-oz.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static OZ: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"/\*[\s\S]*?\*/|%.*"], GR)]),
    e("string", &[pf(&[r#""(?:[^"\\]|\\[\s\S])*""#], GR)]),
    e(
        "atom",
        &[pa(&[r"'(?:[^'\\]|\\[\s\S])*'"], GR, &["builtin"])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\$|\[\]|\b(?:_|at|attr|case|catch|choice|class|cond|declare|define|dis|else(?:case|if)?|",
            r"end|export|fail|false|feat|finally|from|fun|functor|if|import|in|local|lock|meth|nil|not|",
            r"of|or|prepare|proc|prop|raise|require|self|skip|then|thread|true|try|unit)\b",
        ])],
    ),
    e(
        "function",
        &[
            p(&[r"\b[a-z][A-Za-z\d]*(?=\()"]),
            pf(&[r"(\{)[A-Z][A-Za-z\d]*\b"], LB),
        ],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b(?:0[bx][\da-f]+|\d+(?:\.\d*)?(?:e~?\d+)?)\b|&(?:[^\\]|\\(?:\d{3}|.))",
        ])],
    ),
    e("variable", &[p(&[r"`(?:[^`\\]|\\.)+`"])]),
    e("attr-name", &[p(&[r"\b\w+(?=[ \t]*:(?![:=]))"])]),
    e(
        "operator",
        &[p(&[
            r":(?:=|::?)|<[-:=]?|=(?:=|<?:?)|>=?:?|\\=:?|!!?|[|#+\-*/,\~^@]|\b(?:andthen|div|mod|",
            r"orelse)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[\](){}.:;?]"])]),
]);
