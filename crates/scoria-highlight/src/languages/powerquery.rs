//! PowerQuery (`mscript`, `pq`).
//!
//! Ported from Prism 1.29.0's `prism-powerquery.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static POWERQUERY: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|//.*)"], LB | GR)],
    ),
    e(
        "quoted-identifier",
        &[pf(&[r#"#"(?:[^"\r\n]|"")*"(?!")"#], GR)],
    ),
    e("string", &[pf(&[r#"(?:#!)?"(?:[^"\r\n]|"")*"(?!")"#], GR)]),
    e(
        "constant",
        &[
            p(&[r"\bDay\.(?:Friday|Monday|Saturday|Sunday|Thursday|Tuesday|Wednesday)\b"]),
            p(&[r"\bTraceLevel\.(?:Critical|Error|Information|Verbose|Warning)\b"]),
            p(&[r"\bOccurrence\.(?:All|First|Last)\b"]),
            p(&[r"\bOrder\.(?:Ascending|Descending)\b"]),
            p(&[r"\bRoundingMode\.(?:AwayFromZero|Down|ToEven|TowardZero|Up)\b"]),
            p(&[r"\bMissingField\.(?:Error|Ignore|UseNull)\b"]),
            p(&[r"\bQuoteStyle\.(?:Csv|None)\b"]),
            p(&[r"\bJoinKind\.(?:FullOuter|Inner|LeftAnti|LeftOuter|RightAnti|RightOuter)\b"]),
            p(&[r"\bGroupKind\.(?:Global|Local)\b"]),
            p(&[r"\bExtraValues\.(?:Error|Ignore|List)\b"]),
            p(&[
                r"\bJoinAlgorithm\.(?:Dynamic|LeftHash|LeftIndex|PairwiseHash|RightHash|RightIndex|",
                r"SortMerge)\b",
            ]),
            p(&[r"\bJoinSide\.(?:Left|Right)\b"]),
            p(&[r"\bPrecision\.(?:Decimal|Double)\b"]),
            p(&[r"\bRelativePosition\.From(?:End|Start)\b"]),
            p(&[r"\bTextEncoding\.(?:Ascii|BigEndianUnicode|Unicode|Utf16|Utf8|Windows)\b"]),
            p(&[
                r"\b(?:Any|Binary|Date|DateTime|DateTimeZone|Duration|Function|Int16|Int32|Int64|Int8|List|",
                r"Logical|None|Number|Record|Table|Text|Time)\.Type\b",
            ]),
            p(&[r"\bnull\b"]),
        ],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:and|as|each|else|error|if|in|is|let|meta|not|nullable|optional|or|otherwise|section|",
            r"shared|then|try|type)\b|#(?:binary|date|datetime|datetimezone|duration|infinity|nan|",
            r"sections|shared|table|time)\b",
        ])],
    ),
    e(
        "function",
        &[pf(&[r"(?i)(^|[^#\w.])[a-z_][\w.]*(?=\s*\()"], LB)],
    ),
    e(
        "data-type",
        &[pa(
            &[
                r"\b(?:any|anynonnull|binary|date|datetime|datetimezone|duration|function|list|logical|none|",
                r"number|record|table|text|time)\b",
            ],
            0,
            &["class-name"],
        )],
    ),
    e(
        "number",
        &[pf(
            &[
                r"(?i)\b0x[\da-f]+\b|(?:[+-]?(?:\b\d+\.)?\b\d+|[+-]\.\d+|(^|[^.])\B\.\d+)(?:e[+-]?\d+)?\b",
            ],
            LB,
        )],
    ),
    e(
        "operator",
        &[p(&[r"[-+*/\&?@^]|<(?:=>?|>)?|>=?|=>?|\.\.\.?"])],
    ),
    e("punctuation", &[p(&[r"[,;\[\](){}]"])]),
]);
