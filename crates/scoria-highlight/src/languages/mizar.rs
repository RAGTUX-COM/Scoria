//! Mizar.
//!
//! Ported from Prism 1.29.0's `prism-mizar.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, Grammar};

pub static MIZAR: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"::.+"])]),
    e(
        "keyword",
        &[p(&[
            r"@proof\b|\b(?:according|aggregate|all|and|antonym|are|as|associativity|assume|asymmetry|",
            r"attr|be|begin|being|by|canceled|case|cases|clusters?|coherence|commutativity|compatibility|",
            r"connectedness|consider|consistency|constructors|contradiction|correctness|def|deffunc|",
            r"define|definitions?|defpred|do|does|end|environ|equals|ex|exactly|existence|for|from|func|",
            r"given|hence|hereby|holds|idempotence|identity|iff?|implies|involutiveness|irreflexivity|is|",
            r"it|let|means|mode|non|not|notations?|now|of|or|otherwise|over|per|pred|prefix|projectivity|",
            r"proof|provided|qua|reconsider|redefine|reduce|reducibility|reflexivity|registrations?|",
            r"requirements|reserve|sch|schemes?|section|selector|set|sethood|st|struct|such|suppose|",
            r"symmetry|synonym|take|that|the|then|theorems?|thesis|thus|to|transitivity|uniqueness|",
            r"vocabular(?:ies|y)|when|where|with|wrt)\b",
        ])],
    ),
    e("parameter", &[pa(&[r"\$(?:10|\d)"], 0, &["variable"])]),
    e("variable", &[p(&[r"\b\w+(?=:)"])]),
    e("number", &[p(&[r"(?:\b|-)\d+\b"])]),
    e("operator", &[p(&[r"\.\.\.|->|&|\.?="])]),
    e("punctuation", &[p(&[r"\(#|#\)|[,:;\[\](){}]"])]),
]);
