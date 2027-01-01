//! Twig.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-twig.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, LB};

pub static TWIG: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"^\{#[\s\S]*?#\}$"])]),
    e("tag-name", &[pa(&[r"(^\{%-?\s*)\w+"], LB, &["keyword"])]),
    e(
        "delimiter",
        &[pa(&[r"^\{[{%]-?|-?[%}]\}$"], 0, &["punctuation"])],
    ),
    e(
        "string",
        &[pi(&[r#"("|')(?:\\.|(?!\1)[^\\\r\n])*\1"#], 0, &TWIG_STRING)],
    ),
    e("keyword", &[p(&[r"\b(?:even|if|odd)\b"])]),
    e("boolean", &[p(&[r"\b(?:false|null|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"\b0x[\dA-Fa-f]+|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[Ee][-+]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[
            pf(
                &[
                    r"(\s)(?:and|b-and|b-or|b-xor|ends with|in|is|matches|not|or|same as|starts with)(?=\s)",
                ],
                LB,
            ),
            p(&[r"[=<>]=?|!=|\*\*?|//?|\?:?|[-+\~%|]"]),
        ],
    ),
    e("punctuation", &[p(&[r"[()\[\]{}:.,]"])]),
]);

pub(super) static TWIG_STRING: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r#"^['"]|['"]$"#])])]);
