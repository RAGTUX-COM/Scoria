//! J.
//!
//! Ported from Prism 1.29.0's `prism-j.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static J: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"\bNB\..*"], GR)]),
    e("string", &[pf(&[r"'(?:''|[^'\r\n])*'"], GR)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:(?:CR|LF|adverb|conjunction|def|define|dyad|monad|noun|verb)\b|(?:assert|break|case|",
            r"catch[dt]?|continue|do|else|elseif|end|fcase|for|for_\w+|goto_\w+|if|label_\w+|return|",
            r"select|throw|try|while|whilst)\.)",
        ])],
    ),
    e(
        "verb",
        &[pa(
            &[
                r"(?!\^:|;\.|[=!][.:])(?:\{(?:\.|::?)?|p(?:\.\.?|:)|[=!\]]|[<>+*\-%$|,#][.:]?|[?^]\.?|",
                r#"[;\[]:?|[\~}"i][.:]|[ACeEIjLor]\.|(?:[_/\\qsux]|_?\d):)"#,
            ],
            0,
            &["keyword"],
        )],
    ),
    e(
        "number",
        &[p(&[
            r"\b_?(?:(?!\d:)\d+(?:\.\d+)?(?:(?:ad|ar|[ejpx])_?\d+(?:\.\d+)?)*(?:b_?[\da-z]+(?:\.[\da-z]+",
            r")?)?|_\b(?!\.))",
        ])],
    ),
    e(
        "adverb",
        &[pa(&[r"[\~}]|[/\\]\.?|[bfM]\.|t[.:]"], 0, &["builtin"])],
    ),
    e("operator", &[p(&[r"[=a][.:]|_\."])]),
    e(
        "conjunction",
        &[pa(
            &[r#"&(?:\.:?|:)?|[.:@][.:]?|[!D][.:]|[;dHT]\.|`:?|[\^LS]:|""#],
            0,
            &["variable"],
        )],
    ),
    e("punctuation", &[p(&[r"[()]"])]),
]);
