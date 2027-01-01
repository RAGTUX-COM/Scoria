//! MEL.
//!
//! Ported from Prism 1.29.0's `prism-mel.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static MEL: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"//.*|/\*[\s\S]*?\*/"], GR)]),
    e(
        "code",
        &[pai(&[r"`(?:\\.|[^\\`])*`"], GR, &["italic"], &MEL_CODE)],
    ),
    e("string", &[pf(&[r#""(?:\\.|[^\\"\r\n])*""#], GR)]),
    e("variable", &[p(&[r"\$\w+"])]),
    e(
        "number",
        &[p(&[r"\b0x[\da-fA-F]+\b|\b\d+(?:\.\d*)?|\B\.\d+"])],
    ),
    e("flag", &[pa(&[r"-[^\d\W]\w*"], 0, &["operator"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:break|case|continue|default|do|else|float|for|global|if|in|int|matrix|proc|return|",
            r"string|switch|vector|while)\b",
        ])],
    ),
    e(
        "function",
        &[pf(
            &[
                r"(?im)((?:^|[{;])[ \t]*)[a-z_]\w*\b(?!\s*(?:\.(?!\.)|[\[{=]))|\b[a-z_]\w*(?=[ \t]*\()",
            ],
            LB | GR,
        )],
    ),
    e(
        "tensor-punctuation",
        &[pa(&[r"<<|>>"], 0, &["punctuation"])],
    ),
    e(
        "operator",
        &[p(&[r"\+[+=]?|-[-=]?|&&|\|\||[<>]=?|[*/!=]=?|[%^]"])],
    ),
    e("punctuation", &[p(&[r"[.,:;?\[\](){}]"])]),
]);

pub(super) static MEL_CODE: Grammar = Grammar::new(&[
    e("delimiter", &[pa(&[r"^`|`$"], 0, &["punctuation"])]),
    e("statement", &[pi(&[r"[\s\S]+"], 0, &MEL)]),
]);
