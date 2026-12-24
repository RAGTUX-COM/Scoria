//! YANG.
//!
//! Ported from Prism 1.29.0's `prism-yang.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR, LB};

pub static YANG: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"/\*[\s\S]*?\*/|//.*"])]),
    e("string", &[pf(&[r#""(?:[^\\"]|\\.)*"|'[^']*'"#], GR)]),
    e(
        "keyword",
        &[pf(&[r"(?i)(^|[{};\r\n][ \t]*)[a-z_][\w.-]*"], LB)],
    ),
    e("namespace", &[pf(&[r"(?i)(\s)[a-z_][\w.-]*(?=:)"], LB)]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("operator", &[p(&[r"\+"])]),
    e("punctuation", &[p(&[r"[{};:]"])]),
]);
