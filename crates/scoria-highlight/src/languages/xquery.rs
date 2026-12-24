//! XQuery.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-xquery.js`, `prism-css.js`,
//! `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static XQUERY: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"<!--(?:(?!<!--)[\s\S])*?-->"], GR)]),
    e("prolog", &[pf(&[r"<\?[\s\S]+?\?>"], GR)]),
    e(
        "doctype",
        &[pi(
            &[
                r#"(?i)<!DOCTYPE(?:[^>"'\[\]]|"[^"]*"|'[^']*')+(?:\[(?:[^<"'\]]|"[^"]*"|'[^']*'|<(?!!--)|"#,
                r"<!--(?:[^-]|-(?!->))*-->)*\]\s*)?>",
            ],
            GR,
            &XQUERY_DOCTYPE,
        )],
    ),
    e(
        "script",
        &[pi(
            &[
                r"(?i)(<script[^>]*>)(?:<!\[CDATA\[(?:[^\]]|\](?!\]>))*\]\]>|",
                r"(?!<!\[CDATA\[)[\s\S])*?(?=</script>)",
            ],
            LB | GR,
            &super::markup::MARKUP_SCRIPT,
        )],
    ),
    e(
        "style",
        &[pi(
            &[
                r"(?i)(<style[^>]*>)(?:<!\[CDATA\[(?:[^\]]|\](?!\]>))*\]\]>|",
                r"(?!<!\[CDATA\[)[\s\S])*?(?=</style>)",
            ],
            LB | GR,
            &super::markup::MARKUP_STYLE,
        )],
    ),
    e("cdata", &[pf(&[r"(?i)<!\[CDATA\[[\s\S]*?\]\]>"], GR)]),
    e(
        "tag",
        &[pi(
            &[
                r#"</?(?!\d)[^\s>/=$<%]+(?:\s+[^\s>/=]+(?:=(?:("|')(?:\\[\s\S]|\{(?!\{)(?:\{(?:\{[^{}]*\}|"#,
                r#"[^{}])*\}|[^{}])+\}|(?!\1)[^\\])*\1|[^\s'">=]+))?)*\s*/?>"#,
            ],
            GR,
            &XQUERY_TAG,
        )],
    ),
    e(
        "entity",
        &[
            pa(&[r"(?i)&[\da-z]{1,8};"], 0, &["named-entity"]),
            p(&[r"(?i)&#x?[\da-f]{1,8};"]),
        ],
    ),
    e(
        "xquery-comment",
        &[pa(&[r"\(:[\s\S]*?:\)"], GR, &["comment"])],
    ),
    e("string", &[pf(&[r#"(["'])(?:\1\1|(?!\1)[\s\S])*\1"#], GR)]),
    e("extension", &[pa(&[r"\(#.+?#\)"], 0, &["symbol"])]),
    e("variable", &[p(&[r"\$[-\w:]+"])]),
    e(
        "axis",
        &[pa(
            &[
                r"(^|[^-])(?:ancestor(?:-or-self)?|attribute|child|descendant(?:-or-self)?|",
                r"following(?:-sibling)?|parent|preceding(?:-sibling)?|self)(?=::)",
            ],
            LB,
            &["operator"],
        )],
    ),
    e(
        "keyword-operator",
        &[pa(
            &[
                r"(^|[^:-])\b(?:and|castable as|div|eq|except|ge|gt|idiv|instance of|intersect|is|le|lt|mod|",
                r"ne|or|union)\b(?=$|[^:-])",
            ],
            LB,
            &["operator"],
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(^|[^:-])\b(?:as|ascending|at|base-uri|boundary-space|case|cast as|collation|construction|",
                r"copy-namespaces|declare|default|descending|else|empty (?:greatest|least)|encoding|every|",
                r"external|for|function|if|import|in|inherit|lax|let|map|module|namespace|no-inherit|",
                r"no-preserve|option|order(?: by|ed|ing)?|preserve|return|satisfies|schema|some|stable|",
                r"strict|strip|then|to|treat as|typeswitch|unordered|validate|variable|version|where|",
                r"xquery)\b(?=$|[^:-])",
            ],
            LB,
        )],
    ),
    e("function", &[p(&[r"[\w-]+(?::[\w-]+)*(?=\s*\()"])]),
    e(
        "xquery-element",
        &[pa(&[r"(element\s+)[\w-]+(?::[\w-]+)*"], LB, &["tag"])],
    ),
    e(
        "xquery-attribute",
        &[pa(
            &[r"(attribute\s+)[\w-]+(?::[\w-]+)*"],
            LB,
            &["attr-name"],
        )],
    ),
    e(
        "builtin",
        &[pf(
            &[
                r"(^|[^:-])\b(?:attribute|comment|document|element|processing-instruction|text|",
                r"xs:(?:ENTITIES|ENTITY|ID|IDREFS?|NCName|NMTOKENS?|NOTATION|Name|QName|anyAtomicType|",
                r"anyType|anyURI|base64Binary|boolean|byte|date|dateTime|dayTimeDuration|decimal|double|",
                r"duration|float|gDay|gMonth|gMonthDay|gYear|gYearMonth|hexBinary|int|integer|language|long|",
                r"negativeInteger|nonNegativeInteger|nonPositiveInteger|normalizedString|positiveInteger|",
                r"short|string|time|token|unsigned(?:Byte|Int|Long|Short)|untyped(?:Atomic)?|",
                r"yearMonthDuration))\b(?=$|[^:-])",
            ],
            LB,
        )],
    ),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?(?:E[+-]?\d+)?"])]),
    e(
        "operator",
        &[
            p(&[r"[+*=?|@]|\.\.?|:=|!=|<[=<]?|>[=>]?"]),
            pf(&[r"(\s)-(?=\s)"], LB),
        ],
    ),
    e("punctuation", &[p(&[r"[\[\](){},;:/]"])]),
]);

pub(super) static XQUERY_DOCTYPE: Grammar = Grammar::new(&[
    e(
        "internal-subset",
        &[pi(&[r"(^[^\[]*\[)[\s\S]+(?=\]>$)"], LB | GR, &XQUERY)],
    ),
    e("string", &[pf(&[r#""[^"]*"|'[^']*'"#], GR)]),
    e("punctuation", &[p(&[r"^<!|>$|[\[\]]"])]),
    e("doctype-tag", &[p(&[r"(?i)^DOCTYPE"])]),
    e("name", &[p(&[r#"[^\s<>'"]+"#])]),
]);

pub(super) static XQUERY_TAG: Grammar = Grammar::new(&[
    e(
        "tag",
        &[pi(&[r"^</?[^\s>/]+"], 0, &super::markup::MARKUP_TAG_TAG)],
    ),
    e(
        "special-attr",
        &[
            pi(
                &[
                    r#"(?i)(^|["'\s])(?:on(?:abort|blur|change|click|composition(?:end|start|update)|dblclick|"#,
                    r"error|focus(?:in|out)?|key(?:down|up)|load|mouse(?:down|enter|leave|move|out|over|up)|",
                    r#"reset|resize|scroll|select|slotchange|submit|unload|wheel))\s*=\s*(?:"[^"]*"|'[^']*'|"#,
                    r#"[^\s'">=]+(?=[\s>]))"#,
                ],
                LB,
                &super::markup::MARKUP_TAG_SPECIAL_ATTR_1,
            ),
            pi(
                &[r#"(?i)(^|["'\s])(?:style)\s*=\s*(?:"[^"]*"|'[^']*'|[^\s'">=]+(?=[\s>]))"#],
                LB,
                &super::markup::MARKUP_TAG_SPECIAL_ATTR_2,
            ),
        ],
    ),
    e(
        "attr-value",
        &[pi(
            &[
                r#"=(?:("|')(?:\\[\s\S]|\{(?!\{)(?:\{(?:\{[^{}]*\}|[^{}])*\}|[^{}])+\}|(?!\1)[^\\])*\1|"#,
                r#"[^\s'">=]+)"#,
            ],
            0,
            &XQUERY_TAG_ATTR_VALUE,
        )],
    ),
    e("punctuation", &[p(&[r"/?>"])]),
    e(
        "attr-name",
        &[pi(&[r"[^\s>/]+"], 0, &super::markup::MARKUP_TAG_ATTR_NAME)],
    ),
]);

pub(super) static XQUERY_TAG_ATTR_VALUE: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r#"^="|"$"#])]),
    e(
        "entity",
        &[
            pa(&[r"(?i)&[\da-z]{1,8};"], 0, &["named-entity"]),
            p(&[r"(?i)&#x?[\da-f]{1,8};"]),
        ],
    ),
    e(
        "expression",
        &[pai(
            &[r"\{(?!\{)(?:\{(?:\{[^{}]*\}|[^{}])*\}|[^{}])+\}"],
            0,
            &["language-xquery"],
            &XQUERY,
        )],
    ),
]);
