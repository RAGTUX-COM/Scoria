//! Keyman.
//!
//! Ported from Prism 1.29.0's `prism-keyman.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static KEYMAN: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"(?i)\bc .*"], GR)]),
    e("string", &[pf(&[r#""[^"\r\n]*"|'[^'\r\n]*'"#], GR)]),
    e(
        "virtual-key",
        &[pa(
            &[
                r"(?i)\[\s*(?:(?:ALT|CAPS|CTRL|LALT|LCTRL|NCAPS|RALT|RCTRL|SHIFT)\s+)*(?:[TKU]_[\w?]+|",
                r#"[A-E]\d\d?|"[^"\r\n]*"|'[^'\r\n]*')\s*\]"#,
            ],
            GR,
            &["function"],
        )],
    ),
    e("header-keyword", &[pa(&[r"&\w+"], 0, &["bold"])]),
    e(
        "header-statement",
        &[pa(
            &[
                r"(?i)\b(?:bitmap|bitmaps|caps always off|caps on only|copyright|hotkey|language|layout|",
                r"message|name|shift frees caps|version)\b",
            ],
            0,
            &["bold"],
        )],
    ),
    e(
        "rule-keyword",
        &[pa(
            &[
                r"(?i)\b(?:any|baselayout|beep|call|context|deadkey|dk|if|index|layer|notany|nul|outs|",
                r"platform|reset|return|save|set|store|use)\b",
            ],
            0,
            &["keyword"],
        )],
    ),
    e(
        "structural-keyword",
        &[pa(
            &[
                r"(?i)\b(?:ansi|begin|group|match|newcontext|nomatch|postkeystroke|readonly|unicode|",
                r"using keys)\b",
            ],
            0,
            &["keyword"],
        )],
    ),
    e(
        "compile-target",
        &[pa(
            &[r"(?i)\$(?:keyman|keymanonly|keymanweb|kmfl|weaver):"],
            0,
            &["property"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:U\+[\dA-F]+|d\d+|x[\da-f]+|\d+)\b"])],
    ),
    e("operator", &[p(&[r"[+>\\$]|\.\."])]),
    e("punctuation", &[p(&[r"[()=,]"])]),
]);
