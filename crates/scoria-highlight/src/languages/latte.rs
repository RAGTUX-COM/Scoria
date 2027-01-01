//! Latte.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-markup.js`, `prism-markup-templating.js`,
//! `prism-php.js`, `prism-latte.js`, `prism-css.js`,
//! `prism-javascript.js`, `prism-actionscript.js`,
//! `prism-javadoclike.js`, `prism-phpdoc.js` and `prism-php-extras.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static LATTE: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"^\{\*[\s\S]*"])]),
    e(
        "latte-tag",
        &[pa(
            &[r"(?i)(^\{(?:/(?=[a-z]))?)(?:[=_]|[a-z]\w*\b(?!\())"],
            LB,
            &["important"],
        )],
    ),
    e("delimiter", &[pa(&[r"^\{/?|\}$"], 0, &["punctuation"])]),
    e(
        "php",
        &[pai(
            &[r"\S(?:[\s\S]*\S)?"],
            0,
            &["language-php"],
            &super::php::PHP,
        )],
    ),
]);

pub(super) static LATTE_MARKUP: Grammar = Grammar::new(&[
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
            &LATTE_MARKUP_DOCTYPE,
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
                r#"</?(?!\d)[^\s>/=$<%]+(?:\s(?:\s*[^\s>/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s'">=]+(?=[\s>]))|"#,
                r"(?=[\s/>])))+)?\s*/?>",
            ],
            GR,
            &LATTE_MARKUP_TAG,
        )],
    ),
    e(
        "entity",
        &[
            pa(&[r"(?i)&[\da-z]{1,8};"], 0, &["named-entity"]),
            p(&[r"(?i)&#x?[\da-f]{1,8};"]),
        ],
    ),
]);

pub(super) static LATTE_MARKUP_DOCTYPE: Grammar = Grammar::new(&[
    e(
        "internal-subset",
        &[pi(&[r"(^[^\[]*\[)[\s\S]+(?=\]>$)"], LB | GR, &LATTE_MARKUP)],
    ),
    e("string", &[pf(&[r#""[^"]*"|'[^']*'"#], GR)]),
    e("punctuation", &[p(&[r"^<!|>$|[\[\]]"])]),
    e("doctype-tag", &[p(&[r"(?i)^DOCTYPE"])]),
    e("name", &[p(&[r#"[^\s<>'"]+"#])]),
]);

pub(super) static LATTE_MARKUP_TAG: Grammar = Grammar::new(&[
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
        "n-attr",
        &[pi(
            &[r#"n:[\w-]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s'">=]+))?"#],
            0,
            &LATTE_MARKUP_TAG_N_ATTR,
        )],
    ),
    e(
        "attr-value",
        &[pi(
            &[r#"=\s*(?:"[^"]*"|'[^']*'|[^\s'">=]+)"#],
            0,
            &super::markup::MARKUP_TAG_ATTR_VALUE,
        )],
    ),
    e("punctuation", &[p(&[r"/?>"])]),
    e(
        "attr-name",
        &[pi(&[r"[^\s>/]+"], 0, &super::markup::MARKUP_TAG_ATTR_NAME)],
    ),
]);

pub(super) static LATTE_MARKUP_TAG_N_ATTR: Grammar = Grammar::new(&[
    e("attr-name", &[pa(&[r"^[^\s=]+"], 0, &["important"])]),
    e(
        "attr-value",
        &[pi(&[r"=[\s\S]+"], 0, &LATTE_MARKUP_TAG_N_ATTR_ATTR_VALUE)],
    ),
]);

pub(super) static LATTE_MARKUP_TAG_N_ATTR_ATTR_VALUE: Grammar = Grammar::new(&[
    e(
        "punctuation",
        &[p(&[r"^="]), pf(&[r#"^(\s*)["']|["']$"#], LB)],
    ),
    e(
        "php",
        &[pi(
            &[r"\S(?:[\s\S]*\S)?"],
            0,
            &LATTE_MARKUP_TAG_N_ATTR_ATTR_VALUE_PHP,
        )],
    ),
]);

pub(super) static LATTE_MARKUP_TAG_N_ATTR_ATTR_VALUE_PHP: Grammar = Grammar::new(&[
    e(
        "delimiter",
        &[pa(&[r"(?i)\?>$|^<\?(?:php(?=\s)|=)?"], 0, &["important"])],
    ),
    e(
        "doc-comment",
        &[pai(
            &[r"(^|[^\\])/\*\*[^/][\s\S]*?(?:\*/|$)"],
            LB,
            &["comment"],
            &super::php::PHP_DOC_COMMENT,
        )],
    ),
    e("comment", &[p(&[r"/\*[\s\S]*?\*/|//.*|#(?!\[).*"])]),
    e(
        "string",
        &[
            pai(
                &[r"<<<'([^']+)'[\r\n](?:.*[\r\n])*?\1;"],
                GR,
                &["nowdoc-string"],
                &super::php::PHP_STRING_1,
            ),
            pai(
                &[
                    r#"(?i)<<<(?:"([^"]+)"[\r\n](?:.*[\r\n])*?\1;|([a-z_]\w*)[\r\n](?:.*[\r\n])*?\2;)"#,
                ],
                GR,
                &["heredoc-string"],
                &super::php::PHP_STRING_2,
            ),
            pa(
                &[r"`(?:\\[\s\S]|[^\\`])*`"],
                GR,
                &["backtick-quoted-string"],
            ),
            pa(&[r"'(?:\\[\s\S]|[^\\'])*'"], GR, &["single-quoted-string"]),
            pai(
                &[r#""(?:\\[\s\S]|[^\\"])*""#],
                GR,
                &["double-quoted-string"],
                &super::php::PHP_STRING_5,
            ),
        ],
    ),
    e(
        "attribute",
        &[pi(
            &[
                r#"(?im)#\[(?:[^"'/#]|/(?![*/])|//.*$|#(?!\[).*$|/\*(?:[^*]|\*(?!/))*\*/|"(?:\\[\s\S]|"#,
                r#"[^\\"])*"|'(?:\\[\s\S]|[^\\'])*')+\](?=\s*[a-z$#])"#,
            ],
            GR,
            &super::php::PHP_ATTRIBUTE,
        )],
    ),
    e("variable", &[p(&[r"\$+(?:\w+\b|(?=\{))"])]),
    e(
        "package",
        &[pi(
            &[r"(?i)(namespace\s+|use\s+(?:function\s+)?)(?:\\?\b[a-z_]\w*)+\b(?!\\)"],
            LB,
            &super::php::PHP_PACKAGE,
        )],
    ),
    e(
        "class-name-definition",
        &[pa(
            &[r"(?i)(\b(?:class|enum|interface|trait)\s+)\b[a-z_]\w*(?!\\)\b"],
            LB,
            &["class-name"],
        )],
    ),
    e(
        "function-definition",
        &[pa(
            &[r"(?i)(\bfunction\s+)[a-z_]\w*(?=\s*\()"],
            LB,
            &["function"],
        )],
    ),
    e(
        "keyword",
        &[
            pa(
                &[
                    r"(?i)(\(\s*)\b(?:array|bool|boolean|float|int|integer|object|string)\b(?=\s*\))",
                ],
                LB | GR,
                &["type-casting"],
            ),
            pa(
                &[
                    r"(?i)([(,?]\s*)\b(?:array(?!\s*\()|bool|callable|(?:false|null)(?=\s*\|)|float|int|iterable|",
                    r"mixed|object|self|static|string)\b(?=\s*\$)",
                ],
                LB | GR,
                &["type-hint"],
            ),
            pa(
                &[
                    r"(?i)(\)\s*:\s*(?:\?\s*)?)\b(?:array(?!\s*\()|bool|callable|(?:false|null)(?=\s*\|)|float|",
                    r"int|iterable|mixed|never|object|self|static|string|void)\b",
                ],
                LB | GR,
                &["return-type"],
            ),
            pa(
                &[r"(?i)\b(?:array(?!\s*\()|bool|float|int|iterable|mixed|object|string|void)\b"],
                GR,
                &["type-declaration"],
            ),
            pa(
                &[r"(?i)(\|\s*)(?:false|null)\b|\b(?:false|null)(?=\s*\|)"],
                LB | GR,
                &["type-declaration"],
            ),
            pa(
                &[r"(?i)\b(?:parent|self|static)(?=\s*::)"],
                GR,
                &["static-context"],
            ),
            pf(&[r"(?i)(\byield\s+)from\b"], LB),
            p(&[r"(?i)\bclass\b"]),
            pf(
                &[
                    r"(?i)((?:^|[^\s>:]|(?:^|[^-])>|(?:^|[^:]):)\s*)\b(?:abstract|and|array|as|break|callable|",
                    r"case|catch|clone|const|continue|declare|default|die|do|echo|else|elseif|empty|enddeclare|",
                    r"endfor|endforeach|endif|endswitch|endwhile|enum|eval|exit|extends|final|finally|fn|for|",
                    r"foreach|function|global|goto|if|implements|include|include_once|instanceof|insteadof|",
                    r"interface|isset|list|match|namespace|never|new|or|parent|print|private|protected|public|",
                    r"readonly|require|require_once|return|self|static|switch|throw|trait|try|unset|use|var|",
                    r"while|xor|yield|__halt_compiler)\b",
                ],
                LB,
            ),
        ],
    ),
    e(
        "argument-name",
        &[pf(&[r"(?i)([(,]\s*)\b[a-z_]\w*(?=\s*:(?!:))"], LB)],
    ),
    e(
        "class-name",
        &[
            pf(
                &[
                    r"(?i)(\b(?:extends|implements|instanceof|new(?!\s+self|\s+static))\s+|",
                    r"\bcatch\s*\()\b[a-z_]\w*(?!\\)\b",
                ],
                LB | GR,
            ),
            pf(&[r"(?i)(\|\s*)\b[a-z_]\w*(?!\\)\b"], LB | GR),
            pf(&[r"(?i)\b[a-z_]\w*(?!\\)\b(?=\s*\|)"], GR),
            pai(
                &[r"(?i)(\|\s*)(?:\\?\b[a-z_]\w*)+\b"],
                LB | GR,
                &["class-name-fully-qualified"],
                &super::php::PHP_CLASS_NAME_4,
            ),
            pai(
                &[r"(?i)(?:\\?\b[a-z_]\w*)+\b(?=\s*\|)"],
                GR,
                &["class-name-fully-qualified"],
                &super::php::PHP_CLASS_NAME_5,
            ),
            pai(
                &[
                    r"(?i)(\b(?:extends|implements|instanceof|new(?!\s+self\b|\s+static\b))\s+|",
                    r"\bcatch\s*\()(?:\\?\b[a-z_]\w*)+\b(?!\\)",
                ],
                LB | GR,
                &["class-name-fully-qualified"],
                &super::php::PHP_CLASS_NAME_6,
            ),
            pa(&[r"(?i)\b[a-z_]\w*(?=\s*\$)"], GR, &["type-declaration"]),
            pai(
                &[r"(?i)(?:\\?\b[a-z_]\w*)+(?=\s*\$)"],
                GR,
                &["class-name-fully-qualified", "type-declaration"],
                &super::php::PHP_CLASS_NAME_8,
            ),
            pa(&[r"(?i)\b[a-z_]\w*(?=\s*::)"], GR, &["static-context"]),
            pai(
                &[r"(?i)(?:\\?\b[a-z_]\w*)+(?=\s*::)"],
                GR,
                &["class-name-fully-qualified", "static-context"],
                &super::php::PHP_CLASS_NAME_10,
            ),
            pa(
                &[r"(?i)([(,?]\s*)[a-z_]\w*(?=\s*\$)"],
                LB | GR,
                &["type-hint"],
            ),
            pai(
                &[r"(?i)([(,?]\s*)(?:\\?\b[a-z_]\w*)+(?=\s*\$)"],
                LB | GR,
                &["class-name-fully-qualified", "type-hint"],
                &super::php::PHP_CLASS_NAME_12,
            ),
            pa(
                &[r"(?i)(\)\s*:\s*(?:\?\s*)?)\b[a-z_]\w*(?!\\)\b"],
                LB | GR,
                &["return-type"],
            ),
            pai(
                &[r"(?i)(\)\s*:\s*(?:\?\s*)?)(?:\\?\b[a-z_]\w*)+\b(?!\\)"],
                LB | GR,
                &["class-name-fully-qualified", "return-type"],
                &super::php::PHP_CLASS_NAME_14,
            ),
        ],
    ),
    e(
        "constant",
        &[
            pa(&[r"(?i)\b(?:false|true)\b"], 0, &["boolean"]),
            pf(&[r"(?i)(::\s*)\b[a-z_]\w*\b(?!\s*\()"], LB | GR),
            pf(
                &[r"(?i)(\b(?:case|const)\s+)\b[a-z_]\w*(?=\s*[;=])"],
                LB | GR,
            ),
            p(&[r"(?i)\b(?:null)\b"]),
            p(&[r"\b[A-Z_][A-Z0-9_]*\b(?!\s*\()"]),
        ],
    ),
    e(
        "function",
        &[pi(
            &[r"(?i)(^|[^\\\w])\\?[a-z_](?:[\w\\]*\w)?(?=\s*\()"],
            LB,
            &super::php::PHP_FUNCTION,
        )],
    ),
    e("property", &[pf(&[r"(->\s*)\w+"], LB)]),
    e(
        "number",
        &[p(&[
            r"(?i)\b0b[01]+(?:_[01]+)*\b|\b0o[0-7]+(?:_[0-7]+)*\b|\b0x[\da-f]+(?:_[\da-f]+)*\b|",
            r"(?:\b\d+(?:_\d+)*\.?(?:\d+(?:_\d+)*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"<?=>|\?\?=?|\.{3}|\??->|[!=]=?=?|::|\*\*=?|--|\+\+|&&|\|\||<<|>>|[?\~]|[/^|%*\&<>.+-]=?",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\](),:;]"])]),
]);
