//! Soy (Closure Template).
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-soy.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static SOY: Grammar = Grammar::new(&[
    e(
        "comment",
        &[p(&[r"/\*[\s\S]*?\*/"]), pf(&[r"(\s)//.*"], LB | GR)],
    ),
    e(
        "command-arg",
        &[pai(
            &[
                r"(\{+/?\s*(?:alias|call|delcall|delpackage|deltemplate|namespace|template)\s+)\.?[\w.]+",
            ],
            LB,
            &["string"],
            &SOY_COMMAND_ARG,
        )],
    ),
    e(
        "parameter",
        &[pa(
            &[r"(\{+/?\s*@?param\??\s+)\.?[\w.]+"],
            LB,
            &["variable"],
        )],
    ),
    e(
        "keyword",
        &[
            pf(
                &[
                    r"(\{+/?[^\S\r\n]*)(?:\\[nrt]|alias|call|case|css|default|delcall|delpackage|deltemplate|",
                    r"else(?:if)?|fallbackmsg|for(?:each)?|if(?:empty)?|lb|let|literal|msg|namespace|nil|",
                    r"@?param\??|rb|sp|switch|template|xid)",
                ],
                LB,
            ),
            p(&[
                r"\b(?:any|as|attributes|bool|css|float|html|in|int|js|list|map|null|number|string|uri)\b",
            ]),
        ],
    ),
    e("delimiter", &[pa(&[r"^\{+/?|/?\}+$"], 0, &["punctuation"])]),
    e("property", &[p(&[r"\w+(?==)"])]),
    e(
        "variable",
        &[pi(
            &[r"\$[^\W\d]\w*(?:\??(?:\.\w+|\[[^\]]+\]))*"],
            0,
            &SOY_VARIABLE,
        )],
    ),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e(
        "function",
        &[p(&[r"\w+(?=\()"]), pf(&[r"(\|[^\S\r\n]*)\w+"], LB)],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[p(&[r"\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\b0x[\dA-F]+\b"])],
    ),
    e(
        "operator",
        &[p(&[r"\?:?|<=?|>=?|==?|!=|[+*/%-]|\b(?:and|not|or)\b"])],
    ),
    e("punctuation", &[p(&[r"[{}()\[\]|.,:]"])]),
]);

pub(super) static SOY_COMMAND_ARG: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static SOY_VARIABLE: Grammar = Grammar::new(&[
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e(
        "number",
        &[p(&[r"\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\b0x[\dA-F]+\b"])],
    ),
    e("punctuation", &[p(&[r"[\[\].?]"])]),
]);
