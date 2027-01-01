//! Qore.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-qore.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR, LB};

pub static QORE: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|(?://|#).*)"], LB)],
    ),
    e(
        "string",
        &[pf(&[r#"("|')(?:\\[\s\S]|(?!\1)[^\\])*\1"#], GR)],
    ),
    e(
        "class-name",
        &[pi(
            &[r"(\b(?:class|extends|implements|instanceof|interface|new)\s+)[\w.\\]+"],
            LB,
            &QORE_CLASS_NAME,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:abstract|any|assert|binary|bool|boolean|break|byte|case|catch|char|class|code|const|",
            r"continue|data|default|do|double|else|enum|extends|final|finally|float|for|goto|hash|if|",
            r"implements|import|inherits|instanceof|int|interface|long|my|native|new|nothing|null|object|",
            r"our|own|private|reference|rethrow|return|short|soft(?:bool|date|float|int|list|number|",
            r"string)|static|strictfp|string|sub|super|switch|synchronized|this|throw|throws|transient|",
            r"try|void|volatile|while)\b",
        ])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:false|true)\b"])]),
    e("function", &[p(&[r"\$?\b(?!\d)\w+(?=\()"])]),
    e(
        "number",
        &[p(&[
            r"(?i)\b(?:0b[01]+|0x(?:[\da-f]*\.)?[\da-fp\-]+|(?:\d+(?:\.\d+)?|\.\d+)(?:e\d+)?[df]|",
            r"(?:\d+(?:\.\d+)?|\.\d+))\b",
        ])],
    ),
    e(
        "operator",
        &[pf(
            &[
                r"(^|[^.])(?:\+[+=]?|-[-=]?|[!=](?:==?|~)?|>>?=?|<(?:=>?|<=?)?|&[\&=]?|\|[|=]?|[*/%^]=?|",
                r"[\~?])",
            ],
            LB,
        )],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
    e("variable", &[p(&[r"\$(?!\d)\w+\b"])]),
]);

pub(super) static QORE_CLASS_NAME: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"[.\\]"])])]);
