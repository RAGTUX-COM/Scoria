//! SPARQL (`rq`).
//!
//! Ported from Prism 1.29.0's `prism-turtle.js` and `prism-sparql.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pai, pf, pi, Grammar, GR, LB};

pub static SPARQL: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"#.*"], GR)]),
    e(
        "multiline-string",
        &[pai(
            &[r#""""(?:(?:""?)?(?:[^"\\]|\\.))*"""|'''(?:(?:''?)?(?:[^'\\]|\\.))*'''"#],
            GR,
            &["string"],
            &SPARQL_MULTILINE_STRING,
        )],
    ),
    e(
        "string",
        &[pf(&[r#""(?:[^\\"\r\n]|\\.)*"|'(?:[^\\'\r\n]|\\.)*'"#], GR)],
    ),
    e(
        "url",
        &[pi(
            &[r#"<(?:[^\x00-\x20<>"{}|^`\\]|\\(?:u[\da-fA-F]{4}|U[\da-fA-F]{8}))*>"#],
            GR,
            &SPARQL_URL,
        )],
    ),
    e(
        "function",
        &[pi(
            &[
                r"(?i)(?:(?![-.\d\xB7])[-.\w\xB7\xC0-\x{FFFD}]+)?:(?:(?![-.])(?:[-.:\w\xC0-\x{FFFD}]|",
                r"%[\da-f]{2}|\\.)+)?",
            ],
            0,
            &SPARQL_FUNCTION,
        )],
    ),
    e("number", &[p(&[r"(?i)[+-]?\b\d+(?:\.\d*)?(?:e[+-]?\d+)?"])]),
    e(
        "keyword",
        &[
            p(&[
                r"(?i)\b(?:A|ADD|ALL|AS|ASC|ASK|BNODE|BY|CLEAR|CONSTRUCT|COPY|CREATE|DATA|DEFAULT|DELETE|",
                r"DESC|DESCRIBE|DISTINCT|DROP|EXISTS|FILTER|FROM|GROUP|HAVING|INSERT|INTO|LIMIT|LOAD|MINUS|",
                r"MOVE|NAMED|NOT|NOW|OFFSET|OPTIONAL|ORDER|RAND|REDUCED|SELECT|SEPARATOR|SERVICE|SILENT|",
                r"STRUUID|UNION|USING|UUID|VALUES|WHERE)\b",
            ]),
            p(&[
                r"(?i)\b(?:ABS|AVG|BIND|BOUND|CEIL|COALESCE|CONCAT|CONTAINS|COUNT|DATATYPE|DAY|",
                r"ENCODE_FOR_URI|FLOOR|GROUP_CONCAT|HOURS|IF|IRI|isBLANK|isIRI|isLITERAL|isNUMERIC|isURI|",
                r"LANG|LANGMATCHES|LCASE|MAX|MD5|MIN|MINUTES|MONTH|REGEX|REPLACE|ROUND|sameTerm|SAMPLE|",
                r"SECONDS|SHA1|SHA256|SHA384|SHA512|STR|STRAFTER|STRBEFORE|STRDT|STRENDS|STRLANG|STRLEN|",
                r"STRSTARTS|SUBSTR|SUM|TIMEZONE|TZ|UCASE|URI|YEAR)\b(?=\s*\()",
            ]),
            p(&[r"(?i)\b(?:BASE|GRAPH|PREFIX)\b"]),
        ],
    ),
    e("punctuation", &[p(&[r"[{}.,;()\[\]]|\^\^"])]),
    e("boolean", &[p(&[r"(?i)\b(?:false|true)\b"])]),
    e(
        "tag",
        &[pi(&[r"(?i)@[a-z]+(?:-[a-z\d]+)*"], 0, &SPARQL_TAG)],
    ),
    e("variable", &[pf(&[r"[?$]\w+"], GR)]),
]);

pub(super) static SPARQL_MULTILINE_STRING: Grammar = Grammar::new(&[e("comment", &[p(&[r"#.*"])])]);

pub(super) static SPARQL_URL: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"[<>]"])])]);

pub(super) static SPARQL_FUNCTION: Grammar = Grammar::new(&[
    e("local-name", &[pf(&[r"([^:]*:)[\s\S]+"], LB)]),
    e("prefix", &[pi(&[r"[\s\S]+"], 0, &SPARQL_FUNCTION_PREFIX)]),
]);

pub(super) static SPARQL_FUNCTION_PREFIX: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r":"])])]);

pub(super) static SPARQL_TAG: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"@"])])]);
