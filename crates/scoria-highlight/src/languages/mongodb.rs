//! MongoDB.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-javascript.js`, `prism-mongodb.js`,
//! `prism-javadoclike.js`, `prism-jsdoc.js`, `prism-js-extras.js` and
//! `prism-js-templates.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static MONGODB: Grammar = Grammar::new(&[
    e(
        "doc-comment",
        &[pai(
            &[r"(^|[^\\])/\*\*[^/][\s\S]*?(?:\*/|$)"],
            LB,
            &["comment"],
            &MONGODB_DOC_COMMENT,
        )],
    ),
    e(
        "comment",
        &[
            pf(&[r"(^|[^\\])/\*[\s\S]*?(?:\*/|$)"], LB | GR),
            pf(&[r"(^|[^\\:])//.*"], LB | GR),
        ],
    ),
    e("hashbang", &[pa(&[r"^#!.*"], GR, &["comment"])]),
    e(
        "template-string",
        &[
            pi(
                &[
                    r"((?:\b(?:styled(?:\([^)]*\))?(?:\s*\.\s*\w+(?:\([^)]*\))*)*|css(?:\s*\.\s*(?:global|",
                    r"resolve))?|createGlobalStyle|keyframes))\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|",
                    r"\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_1,
            ),
            pi(
                &[
                    r"((?:\bhtml|\.\s*(?:inner|outer)HTML\s*\+?=)\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|",
                    r"\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_2,
            ),
            pi(
                &[
                    r"((?:\bsvg)\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_3,
            ),
            pi(
                &[
                    r"((?:\b(?:markdown|md))\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}|",
                    r"(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_4,
            ),
            pi(
                &[
                    r"((?:\b(?:gql|graphql(?:\s*\.\s*experimental)?))\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|",
                    r"\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_5,
            ),
            pi(
                &[
                    r"((?:\bsql)\s*)`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`",
                ],
                LB | GR,
                &MONGODB_TEMPLATE_STRING_6,
            ),
            pi(
                &[r"`(?:\\[\s\S]|\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}|(?!\$\{)[^\\`])*`"],
                GR,
                &MONGODB_TEMPLATE_STRING_7,
            ),
        ],
    ),
    e(
        "string-property",
        &[pa(
            &[r#"(?m)((?:^|[,{])[ \t]*)(["'])(?:\\(?:\r\n|[\s\S])|(?!\2)[^\\\r\n])*\2(?=\s*:)"#],
            LB | GR,
            &["property"],
        )],
    ),
    e(
        "property",
        &[pi(
            &[
                r#"(?:(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1|"#,
                r"(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*)(?=\s*:)",
            ],
            GR,
            &MONGODB_PROPERTY,
        )],
    ),
    e(
        "string",
        &[pi(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
            &MONGODB_DOC_COMMENT_CLASS_NAME_2_STRING,
        )],
    ),
    e(
        "class-name",
        &[
            pi(
                &[r"(\b(?:class|extends|implements|instanceof|interface|new)\s+)[\w.\\]+"],
                LB,
                &MONGODB_CLASS_NAME_1,
            ),
            pf(
                &[
                    r"(^|[^$\w\xA0-\x{FFFF}])(?!\s)[_$A-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\.(?:cons",
                    r"tructor|prototype))",
                ],
                LB,
            ),
        ],
    ),
    e(
        "regex",
        &[pi(
            &[
                r#"((?:^|[^$\w\xA0-\x{FFFF}."'\])\s]|\b(?:return|yield))\s*)/(?:(?:\[(?:[^\]\\\r\n]|\\.)*\]|"#,
                r"\\.|[^/\\\[\r\n])+/[dgimyus]{0,7}|(?:\[(?:[^\[\]\\\r\n]|\\.|\[(?:[^\[\]\\\r\n]|\\.|",
                r"\[(?:[^\[\]\\\r\n]|\\.)*\])*\])*\]|\\.|[^/\\\[\r\n])+/[dgimyus]{0,7}v[dgimyus]{0,7})(?=(?:",
                r"\s|/\*(?:[^*]|\*(?!/))*\*/)*(?:$|[\r\n,.;:})\]]|//))",
            ],
            LB | GR,
            &MONGODB_REGEX,
        )],
    ),
    e(
        "method-variable",
        &[pai(
            &[
                r"(\.\s*)#?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*[=:]\s*(?:async\s",
                r"*)?(?:\bfunction\b|(?:\((?:[^()]|\([^()]*\))*\)|",
                r"(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*)\s*=>))",
            ],
            LB,
            &["function-variable", "method", "function", "property-access"],
            &MONGODB_METHOD_VARIABLE,
        )],
    ),
    e(
        "function-variable",
        &[pai(
            &[
                r"#?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*[=:]\s*(?:async\s*)?(?:\b",
                r"function\b|(?:\((?:[^()]|\([^()]*\))*\)|(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{",
                r"FFFF}])*)\s*=>))",
            ],
            0,
            &["function"],
            &MONGODB_FUNCTION_VARIABLE,
        )],
    ),
    e(
        "parameter",
        &[
            pi(
                &[
                    r"(function(?:\s+(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*)?\s*\(\s*)(?!\s)",
                    r"(?:[^()\s]|\s+(?![\s)])|\([^()]*\))+(?=\s*\))",
                ],
                LB,
                &MONGODB,
            ),
            pi(
                &[
                    r"(?i)(^|[^$\w\xA0-\x{FFFF}])(?!\s)[_$a-z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*=>",
                    r")",
                ],
                LB,
                &MONGODB,
            ),
            pi(
                &[r"(\(\s*)(?!\s)(?:[^()\s]|\s+(?![\s)])|\([^()]*\))+(?=\s*\)\s*=>)"],
                LB,
                &MONGODB,
            ),
            pi(
                &[
                    r"((?:\b|\s|^)(?!(?:as|async|await|break|case|catch|class|const|continue|debugger|default|",
                    r"delete|do|else|enum|export|extends|finally|for|from|function|get|if|implements|import|in|",
                    r"instanceof|interface|let|new|null|of|package|private|protected|public|return|set|static|",
                    r"super|switch|this|throw|try|typeof|undefined|var|void|while|with|",
                    r"yield)(?![$\w\xA0-\x{FFFF}]))(?:(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*",
                    r"\s*)\(\s*|\]\s*\(\s*)(?!\s)(?:[^()\s]|\s+(?![\s)])|\([^()]*\))+(?=\s*\)\s*\{)",
                ],
                LB,
                &MONGODB,
            ),
        ],
    ),
    e(
        "known-class-name",
        &[
            pa(
                &[
                    r"\b(?:(?:Float(?:32|64)|(?:Int|Uint)(?:8|16|32)|Uint8Clamped)?Array|ArrayBuffer|BigInt|",
                    r"Boolean|DataView|Date|Error|Function|Intl|JSON|(?:Weak)?(?:Map|Set)|Math|Number|Object|",
                    r"Promise|Proxy|Reflect|RegExp|String|Symbol|WebAssembly)\b",
                ],
                0,
                &["class-name"],
            ),
            pa(&[r"\b(?:[A-Z]\w*)Error\b"], 0, &["class-name"]),
        ],
    ),
    e(
        "builtin",
        &[pa(
            &[
                r"\b(?:ObjectId|Code|BinData|DBRef|Timestamp|NumberLong|NumberDecimal|MaxKey|MinKey|RegExp|",
                r"ISODate|UUID)\b",
            ],
            0,
            &["keyword"],
        )],
    ),
    e("constant", &[p(&[r"\b[A-Z](?:[A-Z_]|\dx?)*\b"])]),
    e(
        "imports",
        &[pi(
            &[
                r"(\bimport\b\s*)(?:(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?:\s*,\s*(?:\*",
                r"\s*as\s+(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*|\{[^{}]*\}))?|",
                r"\*\s*as\s+(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*|",
                r"\{[^{}]*\})(?=\s*\bfrom\b)",
            ],
            LB,
            &MONGODB,
        )],
    ),
    e(
        "exports",
        &[pi(
            &[
                r"(\bexport\b\s*)(?:\*(?:\s*as\s+(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*)",
                r"?(?=\s*\bfrom\b)|\{[^{}]*\})",
            ],
            LB,
            &MONGODB,
        )],
    ),
    e(
        "keyword",
        &[
            pa(&[r"\b(?:as|default|export|from|import)\b"], 0, &["module"]),
            pa(
                &[
                    r"\b(?:await|break|catch|continue|do|else|finally|for|if|return|switch|throw|try|while|",
                    r"yield)\b",
                ],
                0,
                &["control-flow"],
            ),
            pa(&[r"\bnull\b"], 0, &["null", "nil"]),
            pa(&[r"\bundefined\b"], 0, &["nil"]),
            pf(&[r"((?:^|\})\s*)catch\b"], LB),
            pf(
                &[
                    r"(^|[^.]|\.\.\.\s*)\b(?:as|assert(?=\s*\{)|async(?=\s*(?:function\b|\(|[$\w\xA0-\x{FFFF}]|",
                    r"$))|await|break|case|class|const|continue|debugger|default|delete|do|else|enum|export|",
                    r#"extends|finally(?=\s*(?:\{|$))|for|from(?=\s*(?:['"]|$))|function|(?:get|"#,
                    r"set)(?=\s*(?:[#\[$\w\xA0-\x{FFFF}]|$))|if|implements|import|in|instanceof|interface|let|",
                    r"new|null|of|package|private|protected|public|return|static|super|switch|this|throw|try|",
                    r"typeof|undefined|var|void|while|with|yield)\b",
                ],
                LB,
            ),
        ],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "method",
        &[pai(
            &[
                r"(\.\s*)#?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*(?:\.\s*(?:apply|",
                r"bind|call)\s*)?\()",
            ],
            LB,
            &["function", "property-access"],
            &MONGODB_METHOD,
        )],
    ),
    e(
        "function",
        &[pi(
            &[
                r"#?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*(?:\.\s*(?:apply|bind|",
                r"call)\s*)?\()",
            ],
            0,
            &MONGODB_FUNCTION,
        )],
    ),
    e(
        "number",
        &[pf(
            &[
                r"(^|[^\w$])(?:NaN|Infinity|0[bB][01]+(?:_[01]+)*n?|0[oO][0-7]+(?:_[0-7]+)*n?|",
                r"0[xX][\dA-Fa-f]+(?:_[\dA-Fa-f]+)*n?|\d+(?:_\d+)*n|(?:\d+(?:_\d+)*(?:\.(?:\d+(?:_\d+)*)?)?|",
                r"\.\d+(?:_\d+)*)(?:[Ee][+-]?\d+(?:_\d+)*)?)(?![\w$])",
            ],
            LB,
        )],
    ),
    e(
        "literal-property",
        &[pa(
            &[
                r"(?m)((?:^|[,{])[ \t]*)(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*(?=\s*:)",
            ],
            LB,
            &["property"],
        )],
    ),
    e("spread", &[pa(&[r"\.{3}"], 0, &["operator"])]),
    e("arrow", &[pa(&[r"=>"], 0, &["operator"])]),
    e(
        "operator",
        &[p(&[
            r"--|\+\+|\*\*=?|=>|&&=?|\|\|=?|[!=]==|<<=?|>>>?=?|[-+*/%\&|^!=<>]=?|\.{3}|\?\?=?|\?\.?|",
            r"[\~:]",
        ])],
    ),
    e(
        "property-access",
        &[pi(
            &[r"(\.\s*)#?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}](?:(?!\s)[$\w\xA0-\x{FFFF}])*"],
            LB,
            &MONGODB_PROPERTY_ACCESS,
        )],
    ),
    e(
        "maybe-class-name",
        &[pf(
            &[r"(^|[^$\w\xA0-\x{FFFF}])[A-Z][$\w\xA0-\x{FFFF}]+"],
            LB,
        )],
    ),
    e(
        "dom",
        &[pa(
            &[r"\b(?:document|(?:local|session)Storage|location|navigator|performance|window)\b"],
            0,
            &["variable"],
        )],
    ),
    e(
        "console",
        &[pa(&[r"\bconsole(?=\s*\.)"], 0, &["class-name"])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static MONGODB_DOC_COMMENT: Grammar = Grammar::new(&[
    e(
        "parameter",
        &[pi(
            &[
                r"(@(?:arg|argument|param|property)\s+(?:\{(?:[^{}]|\{(?:[^{}]|",
                r"\{[^{}]*\})*\})+\}\s+)?)(?:(?!\s)[$\w\xA0-\x{FFFF}.])+(?=\s|$)",
            ],
            LB,
            &MONGODB_DOC_COMMENT_PARAMETER,
        )],
    ),
    e(
        "optional-parameter",
        &[pi(
            &[
                r"(@(?:arg|argument|param|property)\s+(?:\{(?:[^{}]|\{(?:[^{}]|",
                r"\{[^{}]*\})*\})+\}\s+)?)\[(?:(?!\s)[$\w\xA0-\x{FFFF}.])+(?:=[^\[\]]+)?\](?=\s|$)",
            ],
            LB,
            &MONGODB_DOC_COMMENT_OPTIONAL_PARAMETER,
        )],
    ),
    e(
        "class-name",
        &[
            pi(
                &[
                    r"(@(?:augments|class|extends|interface|memberof!?|template|this|typedef)\s+(?:\{(?:[^{}]|",
                    r"\{(?:[^{}]|\{[^{}]*\})*\})+\}\s+)?)[A-Z]\w*(?:\.[A-Z]\w*)*",
                ],
                LB,
                &MONGODB_DOC_COMMENT_CLASS_NAME_1,
            ),
            pi(
                &[r"(@[a-z]+\s+)\{(?:[^{}]|\{(?:[^{}]|\{[^{}]*\})*\})+\}"],
                LB,
                &MONGODB_DOC_COMMENT_CLASS_NAME_2,
            ),
        ],
    ),
    e(
        "example",
        &[pi(
            &[r"(@example\s+(?!\s))(?:[^@\s]|\s+(?!\s))+?(?=\s*(?:\*\s*)?(?:@\w|\*/))"],
            LB,
            &MONGODB_DOC_COMMENT_EXAMPLE,
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[r"(?m)(^[\t ]*(?:/{3}|\*|/\*\*)\s*|\{)@[a-z][a-zA-Z-]+\b"],
            LB,
        )],
    ),
    e("punctuation", &[p(&[r"[{}]"])]),
]);

pub(super) static MONGODB_DOC_COMMENT_PARAMETER: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static MONGODB_DOC_COMMENT_OPTIONAL_PARAMETER: Grammar = Grammar::new(&[
    e(
        "parameter",
        &[pi(
            &[r"(^\[)[$\w\xA0-\x{FFFF}\.]+"],
            LB,
            &MONGODB_DOC_COMMENT_OPTIONAL_PARAMETER_PARAMETER,
        )],
    ),
    e(
        "code",
        &[pai(
            &[r"(=)[\s\S]*(?=\]$)"],
            LB,
            &["language-javascript"],
            &MONGODB,
        )],
    ),
    e("punctuation", &[p(&[r"[=\[\]]"])]),
]);

pub(super) static MONGODB_DOC_COMMENT_OPTIONAL_PARAMETER_PARAMETER: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static MONGODB_DOC_COMMENT_CLASS_NAME_1: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static MONGODB_DOC_COMMENT_CLASS_NAME_2: Grammar = Grammar::new(&[
    e(
        "string",
        &[pi(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
            &MONGODB_DOC_COMMENT_CLASS_NAME_2_STRING,
        )],
    ),
    e(
        "number",
        &[pf(
            &[
                r"(^|[^\w$])(?:NaN|Infinity|0[bB][01]+(?:_[01]+)*n?|0[oO][0-7]+(?:_[0-7]+)*n?|",
                r"0[xX][\dA-Fa-f]+(?:_[\dA-Fa-f]+)*n?|\d+(?:_\d+)*n|(?:\d+(?:_\d+)*(?:\.(?:\d+(?:_\d+)*)?)?|",
                r"\.\d+(?:_\d+)*)(?:[Ee][+-]?\d+(?:_\d+)*)?)(?![\w$])",
            ],
            LB,
        )],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "keyword",
        &[
            pf(&[r"((?:^|\})\s*)catch\b"], LB),
            pf(
                &[
                    r"(^|[^.]|\.\.\.\s*)\b(?:as|assert(?=\s*\{)|async(?=\s*(?:function\b|\(|[$\w\xA0-\x{FFFF}]|",
                    r"$))|await|break|case|class|const|continue|debugger|default|delete|do|else|enum|export|",
                    r#"extends|finally(?=\s*(?:\{|$))|for|from(?=\s*(?:['"]|$))|function|(?:get|"#,
                    r"set)(?=\s*(?:[#\[$\w\xA0-\x{FFFF}]|$))|if|implements|import|in|instanceof|interface|let|",
                    r"new|null|of|package|private|protected|public|return|static|super|switch|this|throw|try|",
                    r"typeof|undefined|var|void|while|with|yield)\b",
                ],
                LB,
            ),
            p(&[r"\b(?:abstract|declare|is|keyof|readonly|require)\b"]),
            p(&[
                r"\b(?:asserts|infer|interface|module|namespace|type)\b(?=\s*(?:[{_$a-zA-Z\xA0-\x{FFFF}]|$))",
            ]),
            p(&[r"\btype\b(?=\s*(?:[\{*]|$))"]),
        ],
    ),
    e("operator", &[p(&[r"=>|\.\.\.|[\&|?:*]"])]),
    e("punctuation", &[p(&[r"[.,;=<>{}()\[\]]"])]),
]);

pub(super) static MONGODB_DOC_COMMENT_CLASS_NAME_2_STRING: Grammar = Grammar::new(&[
    e(
        "url",
        &[pf(
            &[r"(?i)https?://[-\w@:%.+\~#=]{1,256}\.[a-z0-9()]{1,6}\b[-\w()@:%+.\~#?\&/=]*"],
            GR,
        )],
    ),
    e(
        "entity",
        &[pf(
            &[r"\b(?:(?:[01]?\d\d?|2[0-4]\d|25[0-5])\.){3}(?:[01]?\d\d?|2[0-4]\d|25[0-5])\b"],
            GR,
        )],
    ),
]);

pub(super) static MONGODB_DOC_COMMENT_EXAMPLE: Grammar = Grammar::new(&[e(
    "code",
    &[pai(
        &[r"(?m)^([\t ]*(?:\*\s*)?)\S.*$"],
        LB,
        &["language-javascript"],
        &MONGODB,
    )],
)]);

pub(super) static MONGODB_TEMPLATE_STRING_1: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["css"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_2: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["html"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_3: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["svg"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_4: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["markdown"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_5: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["graphql"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_6: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e("embedded-code", &[pa(&[r"[\s\S]+"], 0, &["sql"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_7: Grammar = Grammar::new(&[
    e("template-punctuation", &[pa(&[r"^`|`$"], 0, &["string"])]),
    e(
        "interpolation",
        &[pi(
            &[r"((?:^|[^\\])(?:\\{2})*)\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}"],
            LB,
            &MONGODB_TEMPLATE_STRING_7_INTERPOLATION,
        )],
    ),
    e("string", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static MONGODB_TEMPLATE_STRING_7_INTERPOLATION: Grammar = Grammar::with_rest(
    &[e(
        "interpolation-punctuation",
        &[pa(&[r"^\$\{|\}$"], 0, &["punctuation"])],
    )],
    &MONGODB,
);

pub(super) static MONGODB_PROPERTY: Grammar = Grammar::new(&[e(
    "keyword",
    &[p(&[
        r#"^(['"])?(?:\$eq|\$gt|\$gte|\$in|\$lt|\$lte|\$ne|\$nin|\$and|\$not|\$nor|\$or|\$exists|"#,
        r"\$type|\$expr|\$jsonSchema|\$mod|\$regex|\$text|\$where|\$geoIntersects|\$geoWithin|\$near|",
        r"\$nearSphere|\$all|\$elemMatch|\$size|\$bitsAllClear|\$bitsAllSet|\$bitsAnyClear|",
        r"\$bitsAnySet|\$comment|\$elemMatch|\$meta|\$slice|\$currentDate|\$inc|\$min|\$max|\$mul|",
        r"\$rename|\$set|\$setOnInsert|\$unset|\$addToSet|\$pop|\$pull|\$push|\$pullAll|\$each|",
        r"\$position|\$slice|\$sort|\$bit|\$addFields|\$bucket|\$bucketAuto|\$collStats|\$count|",
        r"\$currentOp|\$facet|\$geoNear|\$graphLookup|\$group|\$indexStats|\$limit|",
        r"\$listLocalSessions|\$listSessions|\$lookup|\$match|\$merge|\$out|\$planCacheStats|",
        r"\$project|\$redact|\$replaceRoot|\$replaceWith|\$sample|\$set|\$skip|\$sort|\$sortByCount|",
        r"\$unionWith|\$unset|\$unwind|\$setWindowFields|\$abs|\$accumulator|\$acos|\$acosh|\$add|",
        r"\$addToSet|\$allElementsTrue|\$and|\$anyElementTrue|\$arrayElemAt|\$arrayToObject|\$asin|",
        r"\$asinh|\$atan|\$atan2|\$atanh|\$avg|\$binarySize|\$bsonSize|\$ceil|\$cmp|\$concat|",
        r"\$concatArrays|\$cond|\$convert|\$cos|\$dateFromParts|\$dateToParts|\$dateFromString|",
        r"\$dateToString|\$dayOfMonth|\$dayOfWeek|\$dayOfYear|\$degreesToRadians|\$divide|\$eq|\$exp|",
        r"\$filter|\$first|\$floor|\$function|\$gt|\$gte|\$hour|\$ifNull|\$in|\$indexOfArray|",
        r"\$indexOfBytes|\$indexOfCP|\$isArray|\$isNumber|\$isoDayOfWeek|\$isoWeek|\$isoWeekYear|",
        r"\$last|\$last|\$let|\$literal|\$ln|\$log|\$log10|\$lt|\$lte|\$ltrim|\$map|\$max|",
        r"\$mergeObjects|\$meta|\$min|\$millisecond|\$minute|\$mod|\$month|\$multiply|\$ne|\$not|",
        r"\$objectToArray|\$or|\$pow|\$push|\$radiansToDegrees|\$range|\$reduce|\$regexFind|",
        r"\$regexFindAll|\$regexMatch|\$replaceOne|\$replaceAll|\$reverseArray|\$round|\$rtrim|",
        r"\$second|\$setDifference|\$setEquals|\$setIntersection|\$setIsSubset|\$setUnion|\$size|",
        r"\$sin|\$slice|\$split|\$sqrt|\$stdDevPop|\$stdDevSamp|\$strcasecmp|\$strLenBytes|",
        r"\$strLenCP|\$substr|\$substrBytes|\$substrCP|\$subtract|\$sum|\$switch|\$tan|\$toBool|",
        r"\$toDate|\$toDecimal|\$toDouble|\$toInt|\$toLong|\$toObjectId|\$toString|\$toLower|",
        r"\$toUpper|\$trim|\$trunc|\$type|\$week|\$year|\$zip|\$count|\$dateAdd|\$dateDiff|",
        r"\$dateSubtract|\$dateTrunc|\$getField|\$rand|\$sampleRate|\$setField|\$unsetField|",
        r"\$comment|\$explain|\$hint|\$max|\$maxTimeMS|\$min|\$orderby|\$query|\$returnKey|",
        r"\$showDiskLoc|\$natural)\b(?:\1)?$",
    ])],
)]);

pub(super) static MONGODB_CLASS_NAME_1: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"[.\\]"])])]);

pub(super) static MONGODB_REGEX: Grammar = Grammar::new(&[
    e(
        "regex-source",
        &[pa(&[r"^(/)[\s\S]+(?=/[a-z]*$)"], LB, &["language-regex"])],
    ),
    e("regex-delimiter", &[p(&[r"^/|/$"])]),
    e("regex-flags", &[p(&[r"^[a-z]+$"])]),
]);

pub(super) static MONGODB_METHOD_VARIABLE: Grammar =
    Grammar::new(&[e("maybe-class-name", &[p(&[r"^[A-Z][\s\S]*"])])]);

pub(super) static MONGODB_FUNCTION_VARIABLE: Grammar =
    Grammar::new(&[e("maybe-class-name", &[p(&[r"^[A-Z][\s\S]*"])])]);

pub(super) static MONGODB_METHOD: Grammar =
    Grammar::new(&[e("maybe-class-name", &[p(&[r"^[A-Z][\s\S]*"])])]);

pub(super) static MONGODB_FUNCTION: Grammar =
    Grammar::new(&[e("maybe-class-name", &[p(&[r"^[A-Z][\s\S]*"])])]);

pub(super) static MONGODB_PROPERTY_ACCESS: Grammar =
    Grammar::new(&[e("maybe-class-name", &[p(&[r"^[A-Z][\s\S]*"])])]);
