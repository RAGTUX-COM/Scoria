//! JSONP.
//!
//! Ported from Prism 1.29.0's `prism-json.js` and `prism-jsonp.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static JSONP: Grammar = Grammar::new(&[
    e(
        "property",
        &[pf(&[r#"(^|[^\\])"(?:\\.|[^\\"\r\n])*"(?=\s*:)"#], LB | GR)],
    ),
    e(
        "string",
        &[pf(&[r#"(^|[^\\])"(?:\\.|[^\\"\r\n])*"(?!\s*:)"#], LB | GR)],
    ),
    e("comment", &[pf(&[r"//.*|/\*[\s\S]*?(?:\*/|$)"], GR)]),
    e("number", &[p(&[r"(?i)-?\b\d+(?:\.\d+)?(?:e[+-]?\d+)?\b"])]),
    e(
        "function",
        &[p(&[
            r"(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*\()",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\]();,.]"])]),
    e("operator", &[p(&[r":"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("null", &[pa(&[r"\bnull\b"], 0, &["keyword"])]),
]);
