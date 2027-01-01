//! FreeMarker Template Language.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-ftl.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static FTL: Grammar = Grammar::new(&[
    e("ftl-comment", &[pa(&[r"^<#--[\s\S]*"], 0, &["comment"])]),
    e(
        "ftl-directive",
        &[pi(&[r"^<[\s\S]+>$"], 0, &FTL_FTL_DIRECTIVE)],
    ),
    e(
        "ftl-interpolation",
        &[pi(&[r"^\$\{[\s\S]*\}$"], 0, &FTL_FTL_INTERPOLATION)],
    ),
]);

pub(super) static FTL_FTL_DIRECTIVE: Grammar = Grammar::new(&[
    e(
        "directive",
        &[pa(&[r"(?i)(^</?)[#@][a-z]\w*"], LB, &["keyword"])],
    ),
    e("punctuation", &[p(&[r"^</?|/?>$"])]),
    e(
        "content",
        &[pai(
            &[r"\s*\S[\s\S]*"],
            0,
            &["ftl"],
            &FTL_FTL_DIRECTIVE_CONTENT,
        )],
    ),
]);

pub(super) static FTL_FTL_DIRECTIVE_CONTENT: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"<#--[\s\S]*?-->"])]),
    e(
        "string",
        &[
            pf(&[r#"\br("|')(?:(?!\1)[^\\]|\\.)*\1"#], GR),
            pi(
                &[
                    r#"("|')(?:(?!\1|\$\{)[^\\]|\\.|\$\{(?:(?!\})(?:[^<()"']|\((?:[^<()"']|\((?:[^<()"']|"#,
                    r#"\((?:[^<()"']|\((?:[^\s\S])*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|"#,
                    r#"'(?:[^\\']|\\.)*')*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|"#,
                    r#"\\.)*')*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|"#,
                    r#"<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*'))*\})*\1"#,
                ],
                GR,
                &FTL_FTL_DIRECTIVE_CONTENT_STRING_2,
            ),
        ],
    ),
    e("keyword", &[p(&[r"\b(?:as)\b"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "builtin-function",
        &[pa(&[r"((?:^|[^?])\?\s*)\w+"], LB, &["function"])],
    ),
    e("function", &[p(&[r"\b\w+(?=\s*\()"])]),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?\b"])]),
    e(
        "operator",
        &[p(&[
            r"\.\.[<*!]?|->|--|\+\+|&&|\|\||\?{1,2}|[-+*/%!=<>]=?|\b(?:gt|gte|lt|lte)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[,;.:()\[\]{}]"])]),
]);

pub(super) static FTL_FTL_DIRECTIVE_CONTENT_STRING_2: Grammar = Grammar::new(&[e(
    "interpolation",
    &[pi(
        &[
            r#"((?:^|[^\\])(?:\\\\)*)\$\{(?:(?!\})(?:[^<()"']|\((?:[^<()"']|\((?:[^<()"']|\((?:[^<()"']|"#,
            r#"\((?:[^\s\S])*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|"#,
            r#"<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|<(?!#--)|"#,
            r#"<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|<(?!#--)|<#--(?:[^-]|"#,
            r#"-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*'))*\}"#,
        ],
        LB,
        &FTL_FTL_DIRECTIVE_CONTENT_STRING_2_INTERPOLATION,
    )],
)]);

pub(super) static FTL_FTL_DIRECTIVE_CONTENT_STRING_2_INTERPOLATION: Grammar = Grammar::with_rest(
    &[e(
        "interpolation-punctuation",
        &[pa(&[r"^\$\{|\}$"], 0, &["punctuation"])],
    )],
    &FTL_FTL_DIRECTIVE_CONTENT,
);

pub(super) static FTL_FTL_INTERPOLATION: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r"^\$\{|\}$"])]),
    e(
        "content",
        &[pai(
            &[r"\s*\S[\s\S]*"],
            0,
            &["ftl"],
            &FTL_FTL_DIRECTIVE_CONTENT,
        )],
    ),
]);
