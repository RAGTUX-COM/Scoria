//! Excel Formula (`xls`, `xlsx`).
//!
//! Ported from Prism 1.29.0's `prism-excel-formula.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static EXCEL_FORMULA: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(&[r#"(?i)(\bN\(\s*)"(?:[^"]|"")*"(?=\s*\))"#], LB | GR)],
    ),
    e("string", &[pf(&[r#""(?:[^"]|"")*"(?!")"#], GR)]),
    e(
        "reference",
        &[pai(
            &[r#"(?:'[^']*'|(?:[^\s()\[\]{}<>*?"';,$\&]*\[[^^\s()\[\]{}<>*?"']+\])?\w+)!"#],
            GR,
            &["string"],
            &EXCEL_FORMULA_REFERENCE,
        )],
    ),
    e(
        "function-name",
        &[pa(&[r"(?i)\b[A-Z]\w*(?=\()"], 0, &["builtin"])],
    ),
    e(
        "range",
        &[pai(
            &[r"(?i)\$?\b(?:[A-Z]+\$?\d+:\$?[A-Z]+\$?\d+|[A-Z]+:\$?[A-Z]+|\d+:\$?\d+)\b"],
            0,
            &["selector"],
            &EXCEL_FORMULA_RANGE,
        )],
    ),
    e(
        "cell",
        &[pa(
            &[r"\b[A-Z]+\d+\b|\$[A-Za-z]+\$?\d+\b|\b[A-Za-z]+\$\d+\b"],
            0,
            &["selector"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)(?:\b\d+(?:\.\d+)?|\B\.\d+)(?:e[+-]?\d+)?\b"])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:FALSE|TRUE)\b"])]),
    e("operator", &[p(&[r"[-+*/^%=\&,]|<[=>]?|>=?"])]),
    e("punctuation", &[p(&[r"[\[\]();{}|]"])]),
]);

pub(super) static EXCEL_FORMULA_REFERENCE: Grammar = Grammar::new(&[
    e("operator", &[p(&[r"!$"])]),
    e("punctuation", &[p(&[r"'"])]),
    e("sheet", &[pa(&[r"[^\[\]]+$"], 0, &["function"])]),
    e(
        "file",
        &[pi(&[r"\[[^\[\]]+\]$"], 0, &EXCEL_FORMULA_REFERENCE_FILE)],
    ),
    e("path", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static EXCEL_FORMULA_REFERENCE_FILE: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"[\[\]]"])])]);

pub(super) static EXCEL_FORMULA_RANGE: Grammar = Grammar::new(&[
    e("operator", &[p(&[r":"])]),
    e("cell", &[p(&[r"(?i)\$?[A-Z]+\$?\d+"])]),
    e("column", &[p(&[r"(?i)\$?[A-Z]+"])]),
    e("row", &[p(&[r"\$?\d+"])]),
]);
