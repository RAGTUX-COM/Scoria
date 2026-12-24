//! Puppet.
//!
//! Ported from Prism 1.29.0's `prism-puppet.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static PUPPET: Grammar = Grammar::new(&[
    e(
        "heredoc",
        &[
            pai(
                &[
                    r#"(@\("([^"\r\n/):]+)"(?:/[nrts$uL]*)?\).*(?:\r?\n|\r))(?:.*(?:\r?\n|\r(?!\n)))*?[ \t]*(?:\|"#,
                    r"[ \t]*)?(?:-[ \t]*)?\2",
                ],
                LB,
                &["string"],
                &PUPPET_HEREDOC_1,
            ),
            pai(
                &[
                    r#"(@\(([^"\r\n/):]+)(?:/[nrts$uL]*)?\).*(?:\r?\n|\r))(?:.*(?:\r?\n|\r(?!\n)))*?[ \t]*(?:\|"#,
                    r"[ \t]*)?(?:-[ \t]*)?\2",
                ],
                LB | GR,
                &["string"],
                &PUPPET_HEREDOC_2,
            ),
            pai(
                &[r#"@\("?(?:[^"\r\n/):]+)"?(?:/[nrts$uL]*)?\)"#],
                0,
                &["string"],
                &PUPPET_HEREDOC_3,
            ),
        ],
    ),
    e(
        "multiline-comment",
        &[pa(&[r"(^|[^\\])/\*[\s\S]*?\*/"], LB | GR, &["comment"])],
    ),
    e(
        "regex",
        &[pi(
            &[
                r"((?:\bnode\s+|[\~=\(\[\{,]\s*|[=+]>\s*|^\s*))/(?:[^/\\]|\\[\s\S])+/(?:[imx]+\b|\B)",
            ],
            LB | GR,
            &PUPPET_REGEX,
        )],
    ),
    e("comment", &[pf(&[r"(^|[^\\])#.*"], LB | GR)]),
    e(
        "string",
        &[pi(
            &[
                r#"(["'])(?:\$\{(?:[^'"}]|(["'])(?:(?!\2)[^\\]|\\[\s\S])*\2)+\}|\$(?!\{)|(?!\1)[^\\$]|"#,
                r"\\[\s\S])*\1",
            ],
            GR,
            &PUPPET_STRING,
        )],
    ),
    e(
        "variable",
        &[pi(&[r"\$(?:::)?\w+(?:::\w+)*"], 0, &PUPPET_VARIABLE)],
    ),
    e("attr-name", &[p(&[r"(?:\b\w+|\*)(?=\s*=>)"])]),
    e(
        "function",
        &[
            pf(&[r"(\.)(?!\d)\w+"], LB),
            p(&[
                r"\b(?:contain|debug|err|fail|include|info|notice|realize|require|tag|warning)\b|",
                r"\b(?!\d)\w+(?=\()",
            ]),
        ],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:0x[a-f\d]+|\d+(?:\.\d+)?(?:e-?\d+)?)\b"])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:application|attr|case|class|consumes|default|define|else|elsif|function|if|import|",
            r"inherits|node|private|produces|type|undef|unless)\b",
        ])],
    ),
    e(
        "datatype",
        &[pa(
            &[
                r"\b(?:Any|Array|Boolean|Callable|Catalogentry|Class|Collection|Data|Default|Enum|Float|Hash|",
                r"Integer|NotUndef|Numeric|Optional|Pattern|Regexp|Resource|Runtime|Scalar|String|Struct|",
                r"Tuple|Type|Undef|Variant)\b",
            ],
            0,
            &["symbol"],
        )],
    ),
    e(
        "operator",
        &[p(&[
            r"=[=\~>]?|![=\~]?|<(?:<\|?|[=\~|-])?|>[>=]?|->?|~>|\|>?>?|[*/%+?]|\b(?:and|in|or)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[\]{}().,;]|:+"])]),
]);

pub(super) static PUPPET_HEREDOC_1: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r"(?=\S).*\S(?= *$)"])]),
    e(
        "interpolation",
        &[
            pi(
                &[r#"(^|[^\\])\$\{(?:[^'"{}]|\{[^}]*\}|(["'])(?:(?!\2)[^\\]|\\[\s\S])*\2)+\}"#],
                LB,
                &PUPPET_HEREDOC_1_INTERPOLATION_1,
            ),
            pai(
                &[r"(^|[^\\])\$(?:::)?\w+(?:::\w+)*"],
                LB,
                &["variable"],
                &PUPPET_HEREDOC_1_INTERPOLATION_2,
            ),
        ],
    ),
]);

pub(super) static PUPPET_HEREDOC_1_INTERPOLATION_1: Grammar = Grammar::with_rest(
    &[
        e(
            "short-variable",
            &[pai(
                &[r"(^\$\{)(?!\w+\()(?:::)?\w+(?:::\w+)*"],
                LB,
                &["variable"],
                &PUPPET_HEREDOC_1_INTERPOLATION_1_SHORT_VARIABLE,
            )],
        ),
        e("delimiter", &[pa(&[r"^\$"], 0, &["variable"])]),
    ],
    &PUPPET,
);

pub(super) static PUPPET_HEREDOC_1_INTERPOLATION_1_SHORT_VARIABLE: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"::"])])]);

pub(super) static PUPPET_HEREDOC_1_INTERPOLATION_2: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"::"])])]);

pub(super) static PUPPET_HEREDOC_2: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"(?=\S).*\S(?= *$)"])])]);

pub(super) static PUPPET_HEREDOC_3: Grammar =
    Grammar::new(&[e("punctuation", &[pf(&[r"(\().+?(?=\))"], LB)])]);

pub(super) static PUPPET_REGEX: Grammar = Grammar::new(&[e(
    "extended-regex",
    &[pi(
        &[r"^/(?:[^/\\]|\\[\s\S])+/[im]*x[im]*$"],
        0,
        &PUPPET_REGEX_EXTENDED_REGEX,
    )],
)]);

pub(super) static PUPPET_REGEX_EXTENDED_REGEX: Grammar =
    Grammar::new(&[e("comment", &[p(&[r"#.*"])])]);

pub(super) static PUPPET_STRING: Grammar = Grammar::new(&[e(
    "double-quoted",
    &[pi(&[r#"^"[\s\S]*"$"#], 0, &PUPPET_STRING_DOUBLE_QUOTED)],
)]);

pub(super) static PUPPET_STRING_DOUBLE_QUOTED: Grammar = Grammar::new(&[e(
    "interpolation",
    &[
        pi(
            &[r#"(^|[^\\])\$\{(?:[^'"{}]|\{[^}]*\}|(["'])(?:(?!\2)[^\\]|\\[\s\S])*\2)+\}"#],
            LB,
            &PUPPET_HEREDOC_1_INTERPOLATION_1,
        ),
        pai(
            &[r"(^|[^\\])\$(?:::)?\w+(?:::\w+)*"],
            LB,
            &["variable"],
            &PUPPET_HEREDOC_1_INTERPOLATION_2,
        ),
    ],
)]);

pub(super) static PUPPET_VARIABLE: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"::"])])]);
