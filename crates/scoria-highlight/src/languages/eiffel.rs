//! Eiffel.
//!
//! Ported from Prism 1.29.0's `prism-eiffel.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR};

pub static EIFFEL: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"--.*"])]),
    e(
        "string",
        &[
            pf(&[r#""([^\[]*)\[[\s\S]*?\]\1""#], GR),
            pf(&[r#""([^{]*)\{[\s\S]*?\}\1""#], GR),
            pf(&[r#""(?:%(?:(?!\n)\s)*\n\s*%|%\S|[^%"\r\n])*""#], GR),
        ],
    ),
    e("char", &[p(&[r"'(?:%.|[^%'\r\n])+'"])]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:across|agent|alias|all|and|as|assign|attached|attribute|check|class|convert|",
            r"create|Current|debug|deferred|detachable|do|else|elseif|end|ensure|expanded|export|",
            r"external|feature|from|frozen|if|implies|inherit|inspect|invariant|like|local|loop|not|note|",
            r"obsolete|old|once|or|Precursor|redefine|rename|require|rescue|Result|retry|select|separate|",
            r"some|then|undefine|until|variant|Void|when|xor)\b",
        ])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:False|True)\b"])]),
    e("class-name", &[p(&[r"\b[A-Z][\dA-Z_]*\b"])]),
    e(
        "number",
        &[
            p(&[r"(?i)\b0[xcb][\da-f](?:_*[\da-f])*\b"]),
            p(&[
                r"(?i)(?:\b\d(?:_*\d)*)?\.(?:(?:\d(?:_*\d)*)?e[+-]?)?\d(?:_*\d)*\b|\b\d(?:_*\d)*\b\.?",
            ]),
        ],
    ),
    e(
        "punctuation",
        &[p(&[r":=|<<|>>|\(\||\|\)|->|\.(?=\w)|[{}\[\];(),:?]"])],
    ),
    e(
        "operator",
        &[p(&[r"\\\\|\|\.\.\||\.\.|/[\~/=]?|[><]=?|[-+*^=\~]"])],
    ),
]);
