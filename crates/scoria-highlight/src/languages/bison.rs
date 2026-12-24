//! Bison.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-c.js`, `prism-bison.js` and
//! `prism-opencl.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static BISON: Grammar = Grammar::new(&[
    e(
        "bison",
        &[pi(&[r"^(?:[^%]|%(?!%))*%%[\s\S]*?%%"], 0, &BISON_BISON)],
    ),
    e(
        "comment",
        &[pf(
            &[r"//(?:[^\r\n\\]|\\(?:\r\n?|\n|(?![\r\n])))*|/\*[\s\S]*?(?:\*/|$)"],
            GR,
        )],
    ),
    e(
        "char",
        &[pf(&[r"'(?:\\(?:\r\n|[\s\S])|[^'\\\r\n]){0,32}'"], GR)],
    ),
    e(
        "macro",
        &[pai(
            &[
                r"(?im)(^[\t ]*)#\s*[a-z](?:[^\r\n\\/]|/(?!\*)|/\*(?:[^*]|\*(?!/))*\*/|\\(?:\r\n|[\s\S]))*",
            ],
            LB | GR,
            &["property"],
            &BISON_MACRO,
        )],
    ),
    e(
        "string",
        &[pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^"\\\r\n])*""#], GR)],
    ),
    e(
        "class-name",
        &[pf(
            &[r"(\b(?:enum|struct)\s+(?:__attribute__\s*\(\([\s\S]*?\)\)\s*)?)\w+|\b[a-z]\w*_t\b"],
            LB,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:_Alignas|_Alignof|_Atomic|_Bool|_Complex|_Generic|_Imaginary|_Noreturn|_Static_assert|",
            r"_Thread_local|__attribute__|asm|auto|break|case|char|const|continue|default|do|double|else|",
            r"enum|extern|float|for|goto|if|inline|int|long|register|return|short|signed|sizeof|static|",
            r"struct|switch|typedef|typeof|union|unsigned|void|volatile|while)\b",
        ])],
    ),
    e(
        "constant",
        &[p(&[
            r"\b(?:EOF|NULL|SEEK_CUR|SEEK_END|SEEK_SET|__DATE__|__FILE__|__LINE__|__TIMESTAMP__|__TIME__|",
            r"__func__|stderr|stdin|stdout)\b",
        ])],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=\s*\()"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b0x(?:[\da-f]+(?:\.[\da-f]*)?|\.[\da-f]+)(?:p[+-]?\d+)?|(?:\b\d+(?:\.\d*)?|",
            r"\B\.\d+)(?:e[+-]?\d+)?)[ful]{0,4}",
        ])],
    ),
    e(
        "operator",
        &[p(&[r">>=?|<<=?|->|([-+\&|:])\1|[?:\~]|[-+*/%\&|^!=<>]=?"])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static BISON_BISON: Grammar = Grammar::new(&[
    e(
        "c",
        &[pi(
            &[r"%\{[\s\S]*?%\}|\{(?:\{[^}]*\}|[^{}])*\}"],
            0,
            &BISON_BISON_C,
        )],
    ),
    e(
        "comment",
        &[pf(
            &[r"//(?:[^\r\n\\]|\\(?:\r\n?|\n|(?![\r\n])))*|/\*[\s\S]*?(?:\*/|$)"],
            GR,
        )],
    ),
    e(
        "string",
        &[pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^"\\\r\n])*""#], GR)],
    ),
    e("property", &[p(&[r"\S+(?=:)"])]),
    e("keyword", &[p(&[r"%\w+"])]),
    e("number", &[pf(&[r"(?i)(^|[^@])\b(?:0x[\da-f]+|\d+)"], LB)]),
    e("punctuation", &[p(&[r"%[%?]|[|:;\[\]<>]"])]),
]);

pub(super) static BISON_BISON_C: Grammar = Grammar::with_rest(
    &[
        e("delimiter", &[pa(&[r"^%?\{|%?\}$"], 0, &["punctuation"])]),
        e(
            "bison-variable",
            &[pai(
                &[r"[$@](?:<[^\s>]+>)?[\w$]+"],
                0,
                &["variable"],
                &BISON_BISON_C_BISON_VARIABLE,
            )],
        ),
    ],
    &super::c::C,
);

pub(super) static BISON_BISON_C_BISON_VARIABLE: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"<|>"])])]);

pub(super) static BISON_MACRO: Grammar = Grammar::new(&[
    e(
        "string",
        &[
            pf(&[r"^(#\s*include\s*)<[^>]+>"], LB),
            pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^"\\\r\n])*""#], GR),
        ],
    ),
    e(
        "char",
        &[pf(&[r"'(?:\\(?:\r\n|[\s\S])|[^'\\\r\n]){0,32}'"], GR)],
    ),
    e(
        "comment",
        &[pf(
            &[r"//(?:[^\r\n\\]|\\(?:\r\n?|\n|(?![\r\n])))*|/\*[\s\S]*?(?:\*/|$)"],
            GR,
        )],
    ),
    e(
        "macro-name",
        &[
            pf(&[r"(?i)(^#\s*define\s+)\w+\b(?!\()"], LB),
            pa(&[r"(?i)(^#\s*define\s+)\w+\b(?=\()"], LB, &["function"]),
        ],
    ),
    e("directive", &[pa(&[r"^(#\s*)[a-z]+"], LB, &["keyword"])]),
    e("directive-hash", &[p(&[r"^#"])]),
    e("punctuation", &[p(&[r"##|\\(?=[\r\n])"])]),
    e("expression", &[pi(&[r"\S[\s\S]*"], 0, &BISON)]),
]);
