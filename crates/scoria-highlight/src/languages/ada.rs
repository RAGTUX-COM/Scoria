//! Ada.
//!
//! Ported from Prism 1.29.0's `prism-ada.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, Grammar};

pub static ADA: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"--.*"])]),
    e("string", &[p(&[r#""(?:""|[^"\r\f\n])*""#])]),
    e(
        "number",
        &[
            p(&[
                r"(?i)\b\d(?:_?\d)*#[\dA-F](?:_?[\dA-F])*(?:\.[\dA-F](?:_?[\dA-F])*)?#(?:E[+-]?\d(?:_?\d)*)?",
            ]),
            p(&[r"(?i)\b\d(?:_?\d)*(?:\.\d(?:_?\d)*)?(?:E[+-]?\d(?:_?\d)*)?\b"]),
        ],
    ),
    e("attribute", &[pa(&[r"\b'\w+"], 0, &["attr-name"])]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:abort|abs|abstract|accept|access|aliased|all|and|array|at|begin|body|case|",
            r"constant|declare|delay|delta|digits|do|else|elsif|end|entry|exception|exit|for|function|",
            r"generic|goto|if|in|interface|is|limited|loop|mod|new|not|null|of|or|others|out|overriding|",
            r"package|pragma|private|procedure|protected|raise|range|record|rem|renames|requeue|return|",
            r"reverse|select|separate|some|subtype|synchronized|tagged|task|terminate|then|type|until|",
            r"use|when|while|with|xor)\b",
        ])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:false|true)\b"])]),
    e("operator", &[p(&[r"<[=>]?|>=?|=>?|:=|/=?|\*\*?|[\&+-]"])]),
    e("punctuation", &[p(&[r"\.\.?|[,;():]"])]),
    e("char", &[p(&[r"'.'"])]),
    e("variable", &[p(&[r"(?i)\b[a-z](?:\w)*\b"])]),
]);
