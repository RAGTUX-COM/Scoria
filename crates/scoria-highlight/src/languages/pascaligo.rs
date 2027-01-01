//! Pascaligo.
//!
//! Ported from Prism 1.29.0's `prism-pascaligo.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR, LB};

pub static PASCALIGO: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"\(\*[\s\S]+?\*\)|//.*"])]),
    e(
        "string",
        &[pf(
            &[r#"(?i)(["'`])(?:\\[\s\S]|(?!\1)[^\\])*\1|\^[a-z]"#],
            GR,
        )],
    ),
    e(
        "class-name",
        &[
            pi(
                &[
                    r"(?i)(\btype\s+\w+\s+is\s+)(?:\b\w+(?:\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))?|\((?:[^()]|",
                    r"\((?:[^()]|\([^()]*\))*\))*\))",
                ],
                LB,
                &PASCALIGO_CLASS_NAME_1,
            ),
            pi(
                &[
                    r"(?i)(?:\b\w+(?:\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))?|\((?:[^()]|\((?:[^()]|",
                    r"\([^()]*\))*\))*\))(?=\s+is\b)",
                ],
                0,
                &PASCALIGO_CLASS_NAME_1,
            ),
            pi(
                &[
                    r"(:\s*)(?:\b\w+(?:\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))?|\((?:[^()]|\((?:[^()]|",
                    r"\([^()]*\))*\))*\))",
                ],
                LB,
                &PASCALIGO_CLASS_NAME_1,
            ),
        ],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)(^|[^\&])\b(?:begin|block|case|const|else|end|fail|for|from|function|if|is|nil|of|",
                r"remove|return|skip|then|type|var|while|with)\b",
            ],
            LB,
        )],
    ),
    e("boolean", &[pf(&[r"(?i)(^|[^\&])\b(?:False|True)\b"], LB)]),
    e(
        "builtin",
        &[pf(
            &[r"(?i)(^|[^\&])\b(?:bool|int|list|map|nat|record|string|unit)\b"],
            LB,
        )],
    ),
    e("function", &[p(&[r"\b\w+(?=\s*\()"])]),
    e(
        "number",
        &[
            p(&[r"(?i)%[01]+|&[0-7]+|\$[a-f\d]+"]),
            p(&[r"(?i)\b\d+(?:\.\d+)?(?:e[+-]?\d+)?(?:mtz|n)?"]),
        ],
    ),
    e(
        "operator",
        &[p(&[
            r"->|=/=|\.\.|\*\*|:=|<[<=>]?|>[>=]?|[+\-*/]=?|[@^=|]|\b(?:and|mod|or)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"\(\.|\.\)|[()\[\]:;,.{}]"])]),
]);

pub(super) static PASCALIGO_CLASS_NAME_1: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"\(\*[\s\S]+?\*\)|//.*"])]),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)(^|[^\&])\b(?:begin|block|case|const|else|end|fail|for|from|function|if|is|nil|of|",
                r"remove|return|skip|then|type|var|while|with)\b",
            ],
            LB,
        )],
    ),
    e(
        "builtin",
        &[pf(
            &[r"(?i)(^|[^\&])\b(?:bool|int|list|map|nat|record|string|unit)\b"],
            LB,
        )],
    ),
    e(
        "operator",
        &[p(&[
            r"->|=/=|\.\.|\*\*|:=|<[<=>]?|>[>=]?|[+\-*/]=?|[@^=|]|\b(?:and|mod|or)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"\(\.|\.\)|[()\[\]:;,.{}]"])]),
]);
