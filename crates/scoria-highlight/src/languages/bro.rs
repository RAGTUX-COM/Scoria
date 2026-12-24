//! Bro.
//!
//! Ported from Prism 1.29.0's `prism-bro.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR, LB};

pub static BRO: Grammar = Grammar::new(&[
    e("comment", &[pi(&[r"(^|[^\\$])#.*"], LB, &BRO_COMMENT)]),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e("boolean", &[p(&[r"\b[TF]\b"])]),
    e(
        "function",
        &[pf(&[r"(\b(?:event|function|hook)[ \t]+)\w+(?:::\w+)?"], LB)],
    ),
    e(
        "builtin",
        &[p(&[
            r"(?:@(?:load(?:-(?:plugin|sigs))?|unload|prefixes|ifn?def|else|(?:end)?if|DIR|FILENAME))|",
            r"(?:&?(?:add_func|create_expire|default|delete_func|encrypt|error_handler|expire_func|group|",
            r"log|mergeable|optional|persistent|priority|raw_output|read_expire|redef|rotate_interval|",
            r"rotate_size|synchronized|type_column|write_expire))",
        ])],
    ),
    e("constant", &[pf(&[r"(?i)(\bconst[ \t]+)\w+"], LB)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:add|addr|alarm|any|bool|break|const|continue|count|delete|double|else|enum|event|",
            r"export|file|for|function|global|hook|if|in|int|interval|local|module|next|of|opaque|",
            r"pattern|port|print|record|return|schedule|set|string|subnet|table|time|timeout|using|",
            r"vector|when)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"--?|\+\+?|!=?=?|<=?|>=?|==?=?|&&|\|\|?|\?|\*|/|~|\^|%",
        ])],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static BRO_COMMENT: Grammar =
    Grammar::new(&[e("italic", &[p(&[r"\b(?:FIXME|TODO|XXX)\b"])])]);
