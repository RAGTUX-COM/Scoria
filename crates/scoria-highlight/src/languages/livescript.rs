//! LiveScript.
//!
//! Ported from Prism 1.29.0's `prism-livescript.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static LIVESCRIPT: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?\*/"], LB),
            pf(&[r"(^|[^\\])#.*"], LB),
        ],
    ),
    e(
        "interpolated-string",
        &[pi(
            &[r#"(^|[^"])("""|")(?:\\[\s\S]|(?!\2)[^\\])*\2(?!")"#],
            LB | GR,
            &LIVESCRIPT_INTERPOLATED_STRING,
        )],
    ),
    e(
        "string",
        &[
            pf(&[r"('''|')(?:\\[\s\S]|(?!\1)[^\\])*\1"], GR),
            pf(&[r"<\[[\s\S]*?\]>"], GR),
            p(&[r"\\[^\s,;\])}]+"]),
        ],
    ),
    e(
        "regex",
        &[
            pi(
                &[r"//(?:\[[^\r\n\]]*\]|\\.|(?!//)[^\\\[])+//[gimyu]{0,5}"],
                GR,
                &LIVESCRIPT_REGEX_1,
            ),
            pf(&[r"/(?:\[[^\r\n\]]*\]|\\.|[^/\\\r\n\[])+/[gimyu]{0,5}"], GR),
        ],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?m)(^|(?!-).)\b(?:break|case|catch|class|const|continue|default|do|else|extends|",
                r"fallthrough|finally|for(?: ever)?|function|if|implements|it|let|loop|new|null|otherwise|",
                r"own|return|super|switch|that|then|this|throw|try|unless|until|var|void|when|while|",
                r"yield)(?!-)\b",
            ],
            LB,
        )],
    ),
    e(
        "keyword-operator",
        &[pa(
            &[
                r"(?m)(^|[^-])\b(?:(?:delete|require|typeof)!|(?:and|by|delete|export|from|import(?: all)?|",
                r"in|instanceof|is(?: not|nt)?|not|of|or|til|to|typeof|with|xor)(?!-)\b)",
            ],
            LB,
            &["operator"],
        )],
    ),
    e(
        "boolean",
        &[pf(
            &[r"(?m)(^|[^-])\b(?:false|no|off|on|true|yes)(?!-)\b"],
            LB,
        )],
    ),
    e(
        "argument",
        &[pa(&[r"(?m)(^|(?!\.&\.)[^\&])&(?!&)\d*"], LB, &["variable"])],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b(?:\d+~[\da-z]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[a-z]\w*)?)",
        ])],
    ),
    e("identifier", &[p(&[r"(?i)[a-z_](?:-?[a-z]|[\d_])*"])]),
    e(
        "operator",
        &[
            pf(&[r"( )\.(?= )"], LB),
            p(&[
                r"\.(?:[=\~]|\.\.?)|\.(?:[\&|^]|<<|>>>?)\.|:(?:=|:=?)|&&|\|[|>]|<(?:<<?<?|--?!?|~~?!?|[|",
                r"=?])?|>[>=?]?|-(?:->?|>)?|\+\+?|@@?|%%?|\*\*?|!(?:~?=|--?>|~?~>)?|~(?:~?>|=)?|==?|\^\^?|",
                r"[/?]",
            ]),
        ],
    ),
    e("punctuation", &[p(&[r"[(){}\[\]|.,:;`]"])]),
]);

pub(super) static LIVESCRIPT_INTERPOLATED_STRING: Grammar = Grammar::new(&[
    e(
        "variable",
        &[pf(&[r"(?m)(^|[^\\])#[a-z_](?:-?[a-z]|[\d_])*"], LB)],
    ),
    e(
        "interpolation",
        &[pi(
            &[r"(?m)(^|[^\\])#\{[^}]+\}"],
            LB,
            &LIVESCRIPT_INTERPOLATED_STRING_INTERPOLATION,
        )],
    ),
    e("string", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static LIVESCRIPT_INTERPOLATED_STRING_INTERPOLATION: Grammar = Grammar::with_rest(
    &[e(
        "interpolation-punctuation",
        &[pa(&[r"^#\{|\}$"], 0, &["variable"])],
    )],
    &LIVESCRIPT,
);

pub(super) static LIVESCRIPT_REGEX_1: Grammar =
    Grammar::new(&[e("comment", &[pf(&[r"(^|[^\\])#.*"], LB)])]);
