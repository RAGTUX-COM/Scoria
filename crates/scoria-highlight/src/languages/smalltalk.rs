//! Smalltalk.
//!
//! Ported from Prism 1.29.0's `prism-smalltalk.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR, LB};

pub static SMALLTALK: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r#""(?:""|[^"])*""#], GR)]),
    e("char", &[pf(&[r"\$."], GR)]),
    e("string", &[pf(&[r"'(?:''|[^'])*'"], GR)]),
    e(
        "symbol",
        &[p(&[
            r"(?i)#[\da-z]+|#(?:-|([+/\\*\~<>=@%|\&?!])\1?)|#(?=\()",
        ])],
    ),
    e(
        "block-arguments",
        &[pi(&[r"(\[\s*):[^\[|]*\|"], LB, &SMALLTALK_BLOCK_ARGUMENTS)],
    ),
    e(
        "temporary-variables",
        &[pi(&[r"\|[^|]+\|"], 0, &SMALLTALK_TEMPORARY_VARIABLES)],
    ),
    e("keyword", &[p(&[r"\b(?:new|nil|self|super)\b"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[
            p(&[r"\d+r-?[\dA-Z]+(?:\.[\dA-Z]+)?(?:e-?\d+)?"]),
            p(&[r"\b\d+(?:\.\d+)?(?:e-?\d+)?"]),
        ],
    ),
    e(
        "operator",
        &[p(&[r"[<=]=?|:=|~[\~=]|//?|\\\\|>[>=]?|[!^+\-*\&|,@]"])],
    ),
    e("punctuation", &[p(&[r"[.;:?\[\](){}]"])]),
]);

pub(super) static SMALLTALK_BLOCK_ARGUMENTS: Grammar = Grammar::new(&[
    e("variable", &[p(&[r"(?i):[\da-z]+"])]),
    e("punctuation", &[p(&[r"\|"])]),
]);

pub(super) static SMALLTALK_TEMPORARY_VARIABLES: Grammar = Grammar::new(&[
    e("variable", &[p(&[r"(?i)[\da-z]+"])]),
    e("punctuation", &[p(&[r"\|"])]),
]);
