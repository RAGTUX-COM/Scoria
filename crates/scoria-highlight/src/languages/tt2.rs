//! Template Toolkit 2.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-markup.js`, `prism-markup-templating.js`,
//! `prism-tt2.js`, `prism-css.js`, `prism-javascript.js` and
//! `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pi, Grammar, GR, LB};

pub static TT2: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"#.*|\[%#[\s\S]*?%\]"])]),
    e(
        "single-quoted-string",
        &[pa(&[r"'[^\\']*(?:\\[\s\S][^\\']*)*'"], GR, &["string"])],
    ),
    e(
        "double-quoted-string",
        &[pai(
            &[r#""[^\\"]*(?:\\[\s\S][^\\"]*)*""#],
            GR,
            &["string"],
            &TT2_DOUBLE_QUOTED_STRING,
        )],
    ),
    e(
        "class-name",
        &[pi(
            &[r"(\b(?:class|extends|implements|instanceof|interface|new)\s+)[\w.\\]+"],
            LB,
            &super::javascript::JAVASCRIPT_CLASS_NAME_1,
        )],
    ),
    e(
        "delimiter",
        &[pa(&[r"^(?:\[%|%%)-?|-?%\]$"], 0, &["punctuation"])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:BLOCK|CALL|CASE|CATCH|CLEAR|DEBUG|DEFAULT|ELSE|ELSIF|END|FILTER|FINAL|FOREACH|GET|IF|",
            r"IN|INCLUDE|INSERT|LAST|MACRO|META|NEXT|PERL|PROCESS|RAWPERL|RETURN|SET|STOP|SWITCH|TAGS|",
            r"THROW|TRY|UNLESS|USE|WHILE|WRAPPER)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("function", &[p(&[r"\b\w+(?=\()"])]),
    e(
        "operator",
        &[p(&[r"=[>=]?|!=?|<=?|>=?|&&|\|\|?|\b(?:and|not|or)\b"])],
    ),
    e(
        "variable",
        &[p(&[r"(?i)\b[a-z]\w*(?:\s*\.\s*(?:\d+|\$?[a-z]\w*))*\b"])],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[\]{},()]"])]),
]);

pub(super) static TT2_DOUBLE_QUOTED_STRING: Grammar = Grammar::new(&[e(
    "variable",
    &[p(&[r"(?i)\$(?:[a-z]\w*(?:\.(?:\d+|\$?[a-z]\w*))*)"])],
)]);
