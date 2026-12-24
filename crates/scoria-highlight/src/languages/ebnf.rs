//! EBNF.
//!
//! Ported from Prism 1.29.0's `prism-ebnf.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static EBNF: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"\(\*[\s\S]*?\*\)"])]),
    e("string", &[pf(&[r#""[^"\r\n]*"|'[^'\r\n]*'"#], GR)]),
    e("special", &[pa(&[r"\?[^?\r\n]*\?"], GR, &["class-name"])]),
    e(
        "definition",
        &[pa(
            &[r"(?im)^([\t ]*)[a-z]\w*(?:[ \t]+[a-z]\w*)*(?=\s*=)"],
            LB,
            &["rule", "keyword"],
        )],
    ),
    e("rule", &[p(&[r"(?i)\b[a-z]\w*(?:[ \t]+[a-z]\w*)*\b"])]),
    e("punctuation", &[p(&[r"\([:/]|[:/]\)|[.,;()\[\]{}]"])]),
    e("operator", &[p(&[r"[-=|*/!]"])]),
]);
