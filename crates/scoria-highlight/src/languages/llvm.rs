//! LLVM IR.
//!
//! Ported from Prism 1.29.0's `prism-llvm.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static LLVM: Grammar = Grammar::new(&[
    e("comment", &[p(&[r";.*"])]),
    e("string", &[pf(&[r#""[^"]*""#], GR)]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "variable",
        &[p(&[r"(?i)[%@!#](?:(?!\d)(?:[-$.\w]|\\[a-f\d]{2})+|\d+)"])],
    ),
    e("label", &[p(&[r"(?i)(?!\d)(?:[-$.\w]|\\[a-f\d]{2})+:"])]),
    e(
        "type",
        &[pa(
            &[
                r"\b(?:double|float|fp128|half|i[1-9]\d*|label|metadata|ppc_fp128|token|void|x86_fp80|",
                r"x86_mmx)\b",
            ],
            0,
            &["class-name"],
        )],
    ),
    e("keyword", &[p(&[r"\b[a-z_][a-z_0-9]*\b"])]),
    e(
        "number",
        &[p(&[
            r"[+-]?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\b0x[\dA-Fa-f]+\b|\b0xK[\dA-Fa-f]{20}\b|",
            r"\b0x[ML][\dA-Fa-f]{32}\b|\b0xH[\dA-Fa-f]{4}\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.!*=<>]"])]),
]);
