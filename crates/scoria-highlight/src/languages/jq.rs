//! JQ.
//!
//! Ported from Prism 1.29.0's `prism-jq.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static JQ: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"#.*"])]),
    e(
        "property",
        &[pi(
            &[r#"(^|[^\\])"(?:[^"\r\n\\]|\\[^\r\n(]|\\\((?:[^()]|\([^()]*\))*\))*"(?=\s*:(?!:))"#],
            LB | GR,
            &JQ_PROPERTY,
        )],
    ),
    e(
        "string",
        &[pi(
            &[r#"(^|[^\\])"(?:[^"\r\n\\]|\\[^\r\n(]|\\\((?:[^()]|\([^()]*\))*\))*""#],
            LB | GR,
            &JQ_PROPERTY,
        )],
    ),
    e("function", &[pf(&[r"(?i)(\bdef\s+)[a-z_]\w+"], LB)]),
    e("variable", &[p(&[r"\B\$\w+"])]),
    e(
        "property-literal",
        &[pa(&[r"(?i)\b[a-z_]\w*(?=\s*:(?!:))"], 0, &["property"])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:as|break|catch|def|elif|else|end|foreach|if|import|include|label|module|modulemeta|",
            r"null|reduce|then|try|while)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[p(&[r"(?:\b\d+\.|\B\.)?\b\d+(?:[eE][+-]?\d+)?\b"])],
    ),
    e(
        "operator",
        &[
            pa(&[r"\|=?"], 0, &["pipe"]),
            p(&[r"\.\.|[!=<>]?=|\?//|//=?|[-+*/%]=?|[<>?]|\b(?:and|not|or)\b"]),
        ],
    ),
    e(
        "c-style-function",
        &[pa(&[r"(?i)\b[a-z_]\w*(?=\s*\()"], 0, &["function"])],
    ),
    e("punctuation", &[p(&[r"::|[()\[\]{},:;]|\.(?=\s*[\[\w$])"])]),
    e("dot", &[pa(&[r"\."], 0, &["important"])]),
]);

pub(super) static JQ_PROPERTY: Grammar = Grammar::new(&[e(
    "interpolation",
    &[pi(
        &[r"((?:^|[^\\])(?:\\{2})*)\\\((?:[^()]|\([^()]*\))*\)"],
        LB,
        &JQ_PROPERTY_INTERPOLATION,
    )],
)]);

pub(super) static JQ_PROPERTY_INTERPOLATION: Grammar = Grammar::new(&[
    e("content", &[pi(&[r"^(\\\()[\s\S]+(?=\)$)"], LB, &JQ)]),
    e("punctuation", &[p(&[r"^\\\(|\)$"])]),
]);
