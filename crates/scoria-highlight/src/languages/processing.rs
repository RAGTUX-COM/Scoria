//! Processing.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-processing.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static PROCESSING: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e(
        "class-name",
        &[pi(
            &[r"(\b(?:class|extends|implements|instanceof|interface|new)\s+)[\w.\\]+"],
            LB,
            &PROCESSING_CLASS_NAME,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:break|case|catch|class|continue|default|else|extends|final|for|if|implements|import|",
            r"new|null|private|public|return|static|super|switch|this|try|void|while)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("function", &[p(&[r"\b\w+(?=\s*\()"])]),
    e("constant", &[p(&[r"\b(?!XML\b)[A-Z][A-Z\d_]+\b"])]),
    e(
        "type",
        &[pa(
            &[r"\b(?:boolean|byte|char|color|double|float|int|[A-Z]\w*)\b"],
            0,
            &["class-name"],
        )],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[r"<[<=]?|>[>=]?|&&?|\|\|?|[%?]|[!=+\-*/]=?"])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static PROCESSING_CLASS_NAME: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"[.\\]"])])]);
