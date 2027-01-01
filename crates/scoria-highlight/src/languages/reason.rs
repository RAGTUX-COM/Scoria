//! Reason.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-reason.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static REASON: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e(
        "string",
        &[pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^\\\r\n"])*""#], GR)],
    ),
    e(
        "char",
        &[pf(
            &[r"'(?:\\x[\da-f]{2}|\\o[0-3][0-7][0-7]|\\\d{3}|\\.|[^'\\\r\n])'"],
            GR,
        )],
    ),
    e("constructor", &[p(&[r"\b[A-Z]\w*\b(?!\s*\.)"])]),
    e("label", &[pa(&[r"\b[a-z]\w*(?=::)"], 0, &["symbol"])]),
    e("class-name", &[p(&[r"\b[A-Z]\w*"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:and|as|assert|begin|class|constraint|do|done|downto|else|end|exception|external|for|",
            r"fun|function|functor|if|in|include|inherit|initializer|lazy|let|method|module|mutable|new|",
            r"nonrec|object|of|open|or|private|rec|sig|struct|switch|then|to|try|type|val|virtual|when|",
            r"while|with)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"\.{3}|:[:=]|\|>|->|=(?:==?|>)?|<=?|>=?|[|^?'#!\~`]|[+\-*/]\.?|\b(?:asr|land|lor|lsl|lsr|",
            r"lxor|mod)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);
