//! Monkey.
//!
//! Ported from Prism 1.29.0's `prism-monkey.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static MONKEY: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"(?im)^#Rem\s[\s\S]*?^#End|'.+"], GR)]),
    e("string", &[pf(&[r#""[^"\r\n]*""#], GR)]),
    e(
        "preprocessor",
        &[pa(&[r"(?m)(^[ \t]*)#.+"], LB | GR, &["property"])],
    ),
    e("function", &[p(&[r"\b\w+(?=\()"])]),
    e("type-char", &[pa(&[r"\b[?%#$]"], 0, &["class-name"])]),
    e(
        "number",
        &[pf(
            &[r"(?i)((?:\.\.)?)(?:(?:\b|\B-\.?|\B\.)\d+(?:(?!\.\.)\.\d*)?|\$[\da-f]+)"],
            LB,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:Abstract|Array|Bool|Case|Catch|Class|Const|Continue|Default|Eachin|Else|ElseIf|",
            r"End|EndIf|Exit|Extends|Extern|False|Field|Final|Float|For|Forever|Function|Global|If|",
            r"Implements|Import|Inline|Int|Interface|Local|Method|Module|New|Next|Null|Object|Private|",
            r"Property|Public|Repeat|Return|Select|Self|Step|Strict|String|Super|Then|Throw|To|True|Try|",
            r"Until|Void|Wend|While)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"(?i)\.\.|<[=>]?|>=?|:?=|(?:[+\-*/\&\~|]|\b(?:Mod|Shl|Shr)\b)=?|\b(?:And|Not|Or)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[.,:;()\[\]]"])]),
]);
