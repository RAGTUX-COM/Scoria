//! LOLCODE.
//!
//! Ported from Prism 1.29.0's `prism-lolcode.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static LOLCODE: Grammar = Grammar::new(&[
    e(
        "comment",
        &[p(&[r"\bOBTW\s[\s\S]*?\sTLDR\b"]), p(&[r"\bBTW.+"])],
    ),
    e(
        "string",
        &[pi(&[r#""(?::.|[^":])*""#], GR, &LOLCODE_STRING)],
    ),
    e("number", &[p(&[r"(?:\B-)?(?:\b\d+(?:\.\d*)?|\B\.\d+)"])]),
    e(
        "symbol",
        &[pi(
            &[r"(^|\s)(?:A )?(?:BUKKIT|NOOB|NUMBAR|NUMBR|TROOF|YARN)(?=\s|,|$)"],
            LB,
            &LOLCODE_SYMBOL,
        )],
    ),
    e(
        "label",
        &[pa(
            &[r"((?:^|\s)(?:IM IN YR|IM OUTTA YR) )[a-zA-Z]\w*"],
            LB,
            &["string"],
        )],
    ),
    e(
        "function",
        &[pf(&[r"((?:^|\s)(?:HOW IZ I|I IZ|IZ) )[a-zA-Z]\w*"], LB)],
    ),
    e(
        "keyword",
        &[
            pf(
                &[
                    r"(^|\s)(?:AN|FOUND YR|GIMMEH|GTFO|HAI|HAS A|HOW IZ I|I HAS A|I IZ|IF U SAY SO|IM IN YR|",
                    r"IM OUTTA YR|IS NOW(?: A)?|ITZ(?: A)?|IZ|KTHX|KTHXBYE|LIEK(?: A)?|MAEK|MEBBE|MKAY|NERFIN|",
                    r"NO WAI|O HAI IM|O RLY\?|OIC|OMG|OMGWTF|R|SMOOSH|SRS|TIL|UPPIN|VISIBLE|WILE|WTF\?|YA RLY|",
                    r"YR)(?=\s|,|$)",
                ],
                LB,
            ),
            p(&[r"'Z(?=\s|,|$)"]),
        ],
    ),
    e("boolean", &[pf(&[r"(^|\s)(?:FAIL|WIN)(?=\s|,|$)"], LB)]),
    e("variable", &[pf(&[r"(^|\s)IT(?=\s|,|$)"], LB)]),
    e(
        "operator",
        &[pf(
            &[
                r"(^|\s)(?:NOT|BOTH SAEM|DIFFRINT|(?:ALL|ANY|BIGGR|BOTH|DIFF|EITHER|MOD|PRODUKT|QUOSHUNT|",
                r"SMALLR|SUM|WON) OF)(?=\s|,|$)",
            ],
            LB,
        )],
    ),
    e("punctuation", &[p(&[r"\.{3}|…|,|!"])]),
]);

pub(super) static LOLCODE_STRING: Grammar = Grammar::new(&[
    e("variable", &[p(&[r":\{[^}]+\}"])]),
    e(
        "symbol",
        &[
            p(&[r"(?i):\([a-f\d]+\)"]),
            p(&[r":\[[^\]]+\]"]),
            p(&[r#":[)>o":]"#]),
        ],
    ),
]);

pub(super) static LOLCODE_SYMBOL: Grammar = Grammar::new(&[e("keyword", &[p(&[r"A(?=\s)"])])]);
