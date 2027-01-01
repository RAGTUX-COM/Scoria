//! Handlebars (`hbs`, `mustache`).
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`,
//! `prism-handlebars.js`, `prism-css.js`, `prism-javascript.js` and
//! `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pi, Grammar, LB};

pub static HANDLEBARS: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"\{\{![\s\S]*?\}\}"])]),
    e(
        "delimiter",
        &[pa(&[r"^\{\{\{?|\}\}\}?$"], 0, &["punctuation"])],
    ),
    e("string", &[p(&[r#"(["'])(?:\\.|(?!\1)[^\\\r\n])*\1"#])]),
    e(
        "number",
        &[p(&[
            r"\b0x[\dA-Fa-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[Ee][+-]?\d+)?",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "block",
        &[pa(
            &[r"^(\s*(?:~\s*)?)[#/]\S+?(?=\s*(?:~\s*)?$|\s)"],
            LB,
            &["keyword"],
        )],
    ),
    e("brackets", &[pi(&[r"\[[^\]]+\]"], 0, &HANDLEBARS_BRACKETS)]),
    e(
        "punctuation",
        &[p(&[r##"[!"#%\&':()*+,./;<=>@\[\\\]^`{|}\~]"##])],
    ),
    e(
        "variable",
        &[p(&[r##"[^!"#%\&'()*+,/;<=>@\[\\\]^`{|}\~\s]+"##])],
    ),
]);

pub(super) static HANDLEBARS_BRACKETS: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r"\[|\]"])]),
    e("variable", &[p(&[r"[\s\S]+"])]),
]);
