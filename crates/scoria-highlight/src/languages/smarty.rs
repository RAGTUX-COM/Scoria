//! Smarty.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-smarty.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static SMARTY: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"^\{\*[\s\S]*?\*\}"], GR)]),
    e(
        "embedded-php",
        &[pi(&[r"^\{php\}[\s\S]*?\{/php\}"], GR, &SMARTY_EMBEDDED_PHP)],
    ),
    e(
        "string",
        &[
            pi(&[r#""(?:\\.|[^"\\\r\n])*""#], GR, &SMARTY_STRING_1),
            pf(&[r"'(?:\\.|[^'\\\r\n])*'"], GR),
        ],
    ),
    e(
        "keyword",
        &[pf(&[r"(?i)(^\{/?)[a-z_]\w*\b(?!\()"], LB | GR)],
    ),
    e("delimiter", &[pa(&[r"^\{/?|\}$"], GR, &["punctuation"])]),
    e(
        "number",
        &[p(&[
            r"\b0x[\dA-Fa-f]+|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[Ee][-+]?\d+)?",
        ])],
    ),
    e(
        "variable",
        &[
            p(&[r"\$(?!\d)\w+"]),
            p(&[r"#(?!\d)\w+#"]),
            pf(&[r"(\.|->|\w\s*=)(?!\d)\w+\b(?!\()"], LB),
            pf(&[r"(\[)(?!\d)\w+(?=\])"], LB),
        ],
    ),
    e(
        "function",
        &[pf(&[r"(?i)(\|\s*)@?[a-z_]\w*|\b[a-z_]\w*(?=\()"], LB)],
    ),
    e("attr-name", &[p(&[r"(?i)\b[a-z_]\w*(?=\s*=)"])]),
    e("boolean", &[p(&[r"\b(?:false|no|off|on|true|yes)\b"])]),
    e("punctuation", &[p(&[r"[\[\](){}.,:`]|->"])]),
    e(
        "operator",
        &[
            p(&[r"[+\-*/%]|==?=?|[!<>]=?|&&|\|\|?"]),
            p(&[r"\bis\s+(?:not\s+)?(?:div|even|odd)(?:\s+by)?\b"]),
            p(&[r"\b(?:and|eq|gt?e|gt|lt?e|lt|mod|neq?|not|or)\b"]),
        ],
    ),
]);

pub(super) static SMARTY_EMBEDDED_PHP: Grammar = Grammar::new(&[
    e("smarty", &[pi(&[r"^\{php\}|\{/php\}$"], 0, &SMARTY)]),
    e(
        "php",
        &[pai(&[r"[\s\S]+"], 0, &["language-php"], &super::php::PHP)],
    ),
]);

pub(super) static SMARTY_STRING_1: Grammar = Grammar::new(&[
    e(
        "interpolation",
        &[pi(
            &[r"\{[^{}]*\}|`[^`]*`"],
            0,
            &SMARTY_STRING_1_INTERPOLATION,
        )],
    ),
    e("variable", &[p(&[r"\$\w+"])]),
]);

pub(super) static SMARTY_STRING_1_INTERPOLATION: Grammar = Grammar::new(&[
    e(
        "interpolation-punctuation",
        &[pa(&[r"^[{`]|[`}]$"], 0, &["punctuation"])],
    ),
    e("expression", &[pi(&[r"[\s\S]+"], 0, &SMARTY)]),
]);
