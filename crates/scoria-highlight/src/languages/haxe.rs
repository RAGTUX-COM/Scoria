//! Haxe.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-haxe.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static HAXE: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e(
        "string-interpolation",
        &[pi(
            &[r"'(?:[^'\\]|\\[\s\S])*'"],
            GR,
            &HAXE_STRING_INTERPOLATION,
        )],
    ),
    e("string", &[pf(&[r#""(?:[^"\\]|\\[\s\S])*""#], GR)]),
    e(
        "regex",
        &[pi(&[r"~/(?:[^/\\\r\n]|\\.)+/[a-z]*"], GR, &HAXE_REGEX)],
    ),
    e(
        "class-name",
        &[
            pf(
                &[
                    r"(\b(?:abstract|class|enum|extends|implements|interface|new|typedef)\s+)[A-Z_]\w*",
                ],
                LB,
            ),
            p(&[r"\b[A-Z]\w*"]),
        ],
    ),
    e(
        "preprocessor",
        &[pa(&[r"#(?:else|elseif|end|if)\b.*"], 0, &["property"])],
    ),
    e("metadata", &[pa(&[r"@:?[\w.]+"], 0, &["symbol"])]),
    e(
        "reification",
        &[pa(&[r"\$(?:\w+|(?=\{))"], 0, &["important"])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\bthis\b|\b(?:abstract|as|break|case|cast|catch|class|continue|default|do|dynamic|else|",
            r"enum|extends|extern|final|for|from|function|if|implements|import|in|inline|interface|macro|",
            r"new|null|operator|overload|override|package|private|public|return|static|super|switch|",
            r"throw|to|try|typedef|untyped|using|var|while)(?!\.)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "function",
        &[pf(&[r"(?i)\b[a-z_]\w*(?=\s*(?:<[^<>]*>\s*)?\()"], GR)],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"\.{3}|\+\+|--|&&|\|\||->|=>|(?:<<?|>{1,3}|[-+*/%!=\&|^])=?|[?:\~]",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static HAXE_STRING_INTERPOLATION: Grammar = Grammar::new(&[
    e(
        "interpolation",
        &[pi(
            &[r"(^|[^\\])\$(?:\w+|\{[^{}]+\})"],
            LB,
            &HAXE_STRING_INTERPOLATION_INTERPOLATION,
        )],
    ),
    e("string", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static HAXE_STRING_INTERPOLATION_INTERPOLATION: Grammar = Grammar::new(&[
    e(
        "interpolation-punctuation",
        &[pa(&[r"^\$\{?|\}$"], 0, &["punctuation"])],
    ),
    e("expression", &[pi(&[r"[\s\S]+"], 0, &HAXE)]),
]);

pub(super) static HAXE_REGEX: Grammar = Grammar::new(&[
    e("regex-flags", &[p(&[r"\b[a-z]+$"])]),
    e(
        "regex-source",
        &[pa(&[r"^(~/)[\s\S]+(?=/$)"], LB, &["language-regex"])],
    ),
    e("regex-delimiter", &[p(&[r"^~/|/$"])]),
]);
