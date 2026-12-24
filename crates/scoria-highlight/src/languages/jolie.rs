//! Jolie.
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-jolie.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR, LB};

pub static JOLIE: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e(
        "string",
        &[pf(&[r#"(^|[^\\])"(?:\\[\s\S]|[^"\\])*""#], LB | GR)],
    ),
    e(
        "class-name",
        &[pf(
            &[r"((?:\b(?:as|courier|embed|in|inputPort|outputPort|service)\b|@)[ \t]*)\w+"],
            LB,
        )],
    ),
    e(
        "aggregates",
        &[pi(
            &[r"(\bAggregates\s*:\s*)(?:\w+(?:\s+with\s+\w+)?\s*,\s*)*\w+(?:\s+with\s+\w+)?"],
            LB,
            &JOLIE_AGGREGATES,
        )],
    ),
    e(
        "redirects",
        &[pi(
            &[r"(\bRedirects\s*:\s*)(?:\w+\s*=>\s*\w+\s*,\s*)*(?:\w+\s*=>\s*\w+)"],
            LB,
            &JOLIE_REDIRECTS,
        )],
    ),
    e(
        "property",
        &[p(&[
            r"\b(?:Aggregates|[Ii]nterfaces|Java|Javascript|Jolie|[Ll]ocation|OneWay|[Pp]rotocol|",
            r"Redirects|RequestResponse)\b(?=[ \t]*:)",
        ])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:as|cH|comp|concurrent|constants|courier|cset|csets|default|define|else|embed|embedded|",
            r"execution|exit|extender|for|foreach|forward|from|global|if|import|in|include|init|",
            r"inputPort|install|instanceof|interface|is_defined|linkIn|linkOut|main|new|nullProcess|",
            r"outputPort|over|private|provide|public|scope|sequential|service|single|spawn|synchronized|",
            r"this|throw|throws|type|undef|until|while|with)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=[ \t]*[@(])"])]),
    e(
        "number",
        &[p(&[r"(?i)(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?l?"])],
    ),
    e(
        "operator",
        &[p(&[r"-[-=>]?|\+[+=]?|<[<=]?|[>=*!]=?|&&|\|\||[?/%^@|]"])],
    ),
    e("punctuation", &[p(&[r"[()\[\]{},;.:]"])]),
    e(
        "builtin",
        &[p(&[
            r"\b(?:Byte|any|bool|char|double|enum|float|int|length|long|ranges|regex|string|undefined|",
            r"void)\b",
        ])],
    ),
]);

pub(super) static JOLIE_AGGREGATES: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"\bwith\b"])]),
    e("class-name", &[p(&[r"\w+"])]),
    e("punctuation", &[p(&[r","])]),
]);

pub(super) static JOLIE_REDIRECTS: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r","])]),
    e("class-name", &[p(&[r"\w+"])]),
    e("operator", &[p(&[r"=>"])]),
]);
