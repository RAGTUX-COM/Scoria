//! Vala.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-vala.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static VALA: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e("raw-string", &[pa(&[r#""""[\s\S]*?""""#], GR, &["string"])]),
    e(
        "template-string",
        &[pi(&[r#"@"[\s\S]*?""#], GR, &VALA_TEMPLATE_STRING)],
    ),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e(
        "class-name",
        &[
            pi(
                &[r"\b[A-Z]\w*(?:\.\w+)*\b(?=(?:\?\s+|\*?\s+\*?)\w)"],
                0,
                &VALA_CLASS_NAME_1,
            ),
            pi(&[r"(\[)[A-Z]\w*(?:\.\w+)*\b"], LB, &VALA_CLASS_NAME_2),
            pi(
                &[r"(\b(?:class|interface)\s+[A-Z]\w*(?:\.\w+)*\s*:\s*)[A-Z]\w*(?:\.\w+)*\b"],
                LB,
                &VALA_CLASS_NAME_3,
            ),
            pi(
                &[
                    r"((?:\b(?:class|enum|interface|new|struct)\s+)|(?:catch\s+\())[A-Z]\w*(?:\.\w+)*\b",
                ],
                LB,
                &VALA_CLASS_NAME_4,
            ),
        ],
    ),
    e(
        "regex",
        &[pi(
            &[
                r"/(?:\[(?:[^\]\\\r\n]|\\.)*\]|\\.|[^/\\\[\r\n])+/[imsx]{0,4}(?=\s*(?:$|[\r\n,.;})\]]))",
            ],
            GR,
            &VALA_REGEX,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:abstract|as|assert|async|base|bool|break|case|catch|char|class|const|construct|",
            r"continue|default|delegate|delete|do|double|dynamic|else|ensures|enum|errordomain|extern|",
            r"finally|float|for|foreach|get|if|in|inline|int|int16|int32|int64|int8|interface|internal|",
            r"is|lock|long|namespace|new|null|out|override|owned|params|private|protected|public|ref|",
            r"requires|return|set|short|signal|sizeof|size_t|ssize_t|static|string|struct|switch|this|",
            r"throw|throws|try|typeof|uchar|uint|uint16|uint32|uint64|uint8|ulong|unichar|unowned|ushort|",
            r"using|value|var|virtual|void|volatile|weak|while|yield)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("function", &[p(&[r"\b\w+(?=\s*\()"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?)(?:f|u?l?)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"\+\+|--|&&|\|\||<<=?|>>=?|=>|->|~|[+\-*/%\&^|=!<>]=?|\?\??|\.\.\.",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
    e("constant", &[p(&[r"\b[A-Z0-9_]+\b"])]),
]);

pub(super) static VALA_TEMPLATE_STRING: Grammar = Grammar::new(&[
    e(
        "interpolation",
        &[pi(
            &[r"\$(?:\([^)]*\)|[a-zA-Z]\w*)"],
            0,
            &VALA_TEMPLATE_STRING_INTERPOLATION,
        )],
    ),
    e("string", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static VALA_TEMPLATE_STRING_INTERPOLATION: Grammar = Grammar::with_rest(
    &[e("delimiter", &[pa(&[r"^\$\(?|\)$"], 0, &["punctuation"])])],
    &VALA,
);

pub(super) static VALA_CLASS_NAME_1: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static VALA_CLASS_NAME_2: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static VALA_CLASS_NAME_3: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static VALA_CLASS_NAME_4: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static VALA_REGEX: Grammar = Grammar::new(&[
    e(
        "regex-source",
        &[pa(&[r"^(/)[\s\S]+(?=/[a-z]*$)"], LB, &["language-regex"])],
    ),
    e("regex-delimiter", &[p(&[r"^/"])]),
    e("regex-flags", &[p(&[r"^[a-z]+$"])]),
]);
