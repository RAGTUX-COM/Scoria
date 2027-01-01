//! NEON.
//!
//! Ported from Prism 1.29.0's `prism-neon.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static NEON: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"#.*"], GR)]),
    e(
        "datetime",
        &[pa(
            &[
                r"(^|[\[{(=:,\s])\d\d\d\d-\d\d?-\d\d?(?:(?:[Tt]| +)\d\d?:\d\d:\d\d(?:\.\d*)? *(?:Z|",
                r"[-+]\d\d?(?::?\d\d)?)?)?(?=$|[\]}),\s])",
            ],
            LB,
            &["number"],
        )],
    ),
    e(
        "key",
        &[pa(
            &[r#"(^|[\[{(,\s])[^,:=\[\]{}()'"\s]+(?=\s*:(?:$|[\]}),\s])|\s*=)"#],
            LB,
            &["property"],
        )],
    ),
    e(
        "number",
        &[pf(
            &[
                r"(^|[\[{(=:,\s])[+-]?(?:0x[\da-fA-F]+|0o[0-7]+|0b[01]+|(?:\d+(?:\.\d*)?|",
                r"\.?\d+)(?:[eE][+-]?\d+)?)(?=$|[\]}),:=\s])",
            ],
            LB,
        )],
    ),
    e(
        "boolean",
        &[pf(
            &[r"(?i)(^|[\[{(=:,\s])(?:false|no|true|yes)(?=$|[\]}),:=\s])"],
            LB,
        )],
    ),
    e(
        "null",
        &[pa(
            &[r"(?i)(^|[\[{(=:,\s])(?:null)(?=$|[\]}),:=\s])"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "string",
        &[pf(
            &[
                r#"(^|[\[{(=:,\s])(?:('''|""")\r?\n(?:(?:[^\r\n]|\r?\n(?![\t ]*\2))*\r?\n)?[\t ]*\2|"#,
                r#"'[^'\r\n]*'|"(?:\\.|[^\\"\r\n])*")"#,
            ],
            LB | GR,
        )],
    ),
    e(
        "literal",
        &[pa(
            &[
                r#"(^|[\[{(=:,\s])(?:[^#"',:=\[\]{}()\s`-]|[:-][^"',=\[\]{}()\s])(?:[^,:=\]})(\s]|"#,
                r":(?![\s,\]})]|$)|[ \t]+[^#,:=\]})(\s])*",
            ],
            LB,
            &["string"],
        )],
    ),
    e("punctuation", &[p(&[r"[,:=\[\]{}()-]"])]),
]);
