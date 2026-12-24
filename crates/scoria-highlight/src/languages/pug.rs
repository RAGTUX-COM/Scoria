//! Pug.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-clike.js`, `prism-javascript.js`,
//! `prism-pug.js`, `prism-css.js`, `prism-actionscript.js`,
//! `prism-javadoclike.js`, `prism-jsdoc.js`, `prism-js-extras.js` and
//! `prism-js-templates.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, LB};

pub static PUG: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(&[r"(?m)(^([\t ]*))//.*(?:(?:\r?\n|\r)\2[\t ].+)*"], LB)],
    ),
    e(
        "multiline-script",
        &[pi(
            &[
                r"(?m)(^([\t ]*)script\b.*\.[\t ]*)(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+",
            ],
            LB,
            &super::javascript::JAVASCRIPT,
        )],
    ),
    e(
        "filter-atpl",
        &[pi(
            &[r"(?m)(^([\t ]*)):atpl(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_ATPL,
        )],
    ),
    e(
        "filter-coffee",
        &[pi(
            &[r"(?m)(^([\t ]*)):coffee(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_COFFEE,
        )],
    ),
    e(
        "filter-ejs",
        &[pi(
            &[r"(?m)(^([\t ]*)):ejs(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_EJS,
        )],
    ),
    e(
        "filter-handlebars",
        &[pi(
            &[r"(?m)(^([\t ]*)):handlebars(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_HANDLEBARS,
        )],
    ),
    e(
        "filter-less",
        &[pi(
            &[r"(?m)(^([\t ]*)):less(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_LESS,
        )],
    ),
    e(
        "filter-livescript",
        &[pi(
            &[r"(?m)(^([\t ]*)):livescript(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_LIVESCRIPT,
        )],
    ),
    e(
        "filter-markdown",
        &[pi(
            &[r"(?m)(^([\t ]*)):markdown(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_MARKDOWN,
        )],
    ),
    e(
        "filter-sass",
        &[pi(
            &[r"(?m)(^([\t ]*)):sass(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_SASS,
        )],
    ),
    e(
        "filter-stylus",
        &[pi(
            &[r"(?m)(^([\t ]*)):stylus(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER_STYLUS,
        )],
    ),
    e(
        "filter",
        &[pi(
            &[r"(?m)(^([\t ]*)):.+(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+"],
            LB,
            &PUG_FILTER,
        )],
    ),
    e(
        "multiline-plain-text",
        &[pf(
            &[
                r"(?m)(^([\t ]*)[\w\-#.]+\.[\t ]*)(?:(?:\r?\n|\r(?!\n))(?:\2[\t ].+|\s*?(?=\r?\n|\r)))+",
            ],
            LB,
        )],
    ),
    e(
        "markup",
        &[pi(&[r"(?m)(^[\t ]*)<.+"], LB, &super::markup::MARKUP)],
    ),
    e("doctype", &[pf(&[r"((?:^|\n)[\t ]*)doctype(?: .+)?"], LB)]),
    e(
        "flow-control",
        &[pi(
            &[r"(?m)(^[\t ]*)(?:case|default|each|else|if|unless|when|while)\b(?: .+)?"],
            LB,
            &PUG_FLOW_CONTROL,
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[r"(?m)(^[\t ]*)(?:append|block|extends|include|prepend)\b.+"],
            LB,
        )],
    ),
    e(
        "mixin",
        &[
            pi(&[r"(?m)(^[\t ]*)mixin .+"], LB, &PUG_MIXIN_1),
            pi(&[r"(?m)(^[\t ]*)\+.+"], LB, &PUG_MIXIN_2),
        ],
    ),
    e(
        "script",
        &[pi(
            &[r"(?m)(^[\t ]*script(?:(?:&[^(]+)?\([^)]+\))*[\t ]).+"],
            LB,
            &super::javascript::JAVASCRIPT,
        )],
    ),
    e(
        "plain-text",
        &[pf(
            &[r"(?m)(^[\t ]*(?!-)[\w\-#.]*[\w\-](?:(?:&[^(]+)?\([^)]+\))*/?[\t ]).+"],
            LB,
        )],
    ),
    e(
        "tag",
        &[pi(
            &[r"(?m)(^[\t ]*)(?!-)[\w\-#.]*[\w\-](?:(?:&[^(]+)?\([^)]+\))*/?:?"],
            LB,
            &PUG_TAG,
        )],
    ),
    e(
        "code",
        &[pi(
            &[r"(?m)(^[\t ]*(?:-|!?=)).+"],
            LB,
            &super::javascript::JAVASCRIPT,
        )],
    ),
    e("punctuation", &[p(&[r"[.\-!=|]+"])]),
]);

pub(super) static PUG_FILTER_ATPL: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["twig", "language-twig"],
            &PUG_FILTER_ATPL_TEXT,
        )],
    ),
]);

pub(super) static PUG_FILTER_ATPL_TEXT: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"^\{#[\s\S]*?#\}$"])]),
    e("tag-name", &[pa(&[r"(^\{%-?\s*)\w+"], LB, &["keyword"])]),
    e(
        "delimiter",
        &[pa(&[r"^\{[{%]-?|-?[%}]\}$"], 0, &["punctuation"])],
    ),
    e(
        "string",
        &[pi(
            &[r#"("|')(?:\\.|(?!\1)[^\\\r\n])*\1"#],
            0,
            &PUG_FILTER_ATPL_TEXT_STRING,
        )],
    ),
    e("keyword", &[p(&[r"\b(?:even|if|odd)\b"])]),
    e("boolean", &[p(&[r"\b(?:false|null|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"\b0x[\dA-Fa-f]+|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[Ee][-+]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[
            pf(
                &[
                    r"(\s)(?:and|b-and|b-or|b-xor|ends with|in|is|matches|not|or|same as|starts with)(?=\s)",
                ],
                LB,
            ),
            p(&[r"[=<>]=?|!=|\*\*?|//?|\?:?|[-+\~%|]"]),
        ],
    ),
    e("punctuation", &[p(&[r"[()\[\]{}:.,]"])]),
]);

pub(super) static PUG_FILTER_ATPL_TEXT_STRING: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r#"^['"]|['"]$"#])])]);

pub(super) static PUG_FILTER_COFFEE: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["coffeescript", "language-coffeescript"],
            &super::coffeescript::COFFEESCRIPT,
        )],
    ),
]);

pub(super) static PUG_FILTER_EJS: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["ejs", "language-ejs"],
            &PUG_FILTER_EJS_TEXT,
        )],
    ),
]);

pub(super) static PUG_FILTER_EJS_TEXT: Grammar = Grammar::new(&[
    e(
        "delimiter",
        &[pa(&[r"^<%[-_=]?|[-_]?%>$"], 0, &["punctuation"])],
    ),
    e("comment", &[p(&[r"^#[\s\S]*"])]),
    e(
        "language-javascript",
        &[pi(&[r"[\s\S]+"], 0, &super::javascript::JAVASCRIPT)],
    ),
]);

pub(super) static PUG_FILTER_HANDLEBARS: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["handlebars", "language-handlebars"],
            &PUG_FILTER_HANDLEBARS_TEXT,
        )],
    ),
]);

pub(super) static PUG_FILTER_HANDLEBARS_TEXT: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"\{\{![\s\S]*?\}\}"])]),
    e(
        "delimiter",
        &[pa(&[r"^\{\{\{?|\}\}\}?$"], 0, &["punctuation"])],
    ),
    e("string", &[p(&[r#"(["'])(?:\\.|(?!\1)[^\\\r\n])*\1"#])]),
    e(
        "number",
        &[p(&[
            r"\b0x[\dA-Fa-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[Ee][+-]?\d+)?",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "block",
        &[pa(
            &[r"^(\s*(?:~\s*)?)[#/]\S+?(?=\s*(?:~\s*)?$|\s)"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "brackets",
        &[pi(
            &[r"\[[^\]]+\]"],
            0,
            &PUG_FILTER_HANDLEBARS_TEXT_BRACKETS,
        )],
    ),
    e(
        "punctuation",
        &[p(&[r##"[!"#%\&':()*+,./;<=>@\[\\\]^`{|}\~]"##])],
    ),
    e(
        "variable",
        &[p(&[r##"[^!"#%\&'()*+,/;<=>@\[\\\]^`{|}\~\s]+"##])],
    ),
]);

pub(super) static PUG_FILTER_HANDLEBARS_TEXT_BRACKETS: Grammar = Grammar::new(&[
    e("punctuation", &[p(&[r"\[|\]"])]),
    e("variable", &[p(&[r"[\s\S]+"])]),
]);

pub(super) static PUG_FILTER_LESS: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["less", "language-less"],
            &super::less::LESS,
        )],
    ),
]);

pub(super) static PUG_FILTER_LIVESCRIPT: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["livescript", "language-livescript"],
            &super::livescript::LIVESCRIPT,
        )],
    ),
]);

pub(super) static PUG_FILTER_MARKDOWN: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["markdown", "language-markdown"],
            &super::markdown::MARKDOWN,
        )],
    ),
]);

pub(super) static PUG_FILTER_SASS: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["scss", "language-scss"],
            &super::scss::SCSS,
        )],
    ),
]);

pub(super) static PUG_FILTER_STYLUS: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e(
        "text",
        &[pai(
            &[r"\S[\s\S]*"],
            0,
            &["stylus", "language-stylus"],
            &super::stylus::STYLUS,
        )],
    ),
]);

pub(super) static PUG_FILTER: Grammar = Grammar::new(&[
    e("filter-name", &[pa(&[r"^:[\w-]+"], 0, &["variable"])]),
    e("text", &[p(&[r"\S[\s\S]*"])]),
]);

pub(super) static PUG_FLOW_CONTROL: Grammar = Grammar::with_rest(
    &[
        e(
            "each",
            &[pi(&[r"^each .+? in\b"], 0, &PUG_FLOW_CONTROL_EACH)],
        ),
        e(
            "branch",
            &[pa(
                &[r"^(?:case|default|else|if|unless|when|while)\b"],
                0,
                &["keyword"],
            )],
        ),
    ],
    &super::javascript::JAVASCRIPT,
);

pub(super) static PUG_FLOW_CONTROL_EACH: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"\b(?:each|in)\b"])]),
    e("punctuation", &[p(&[r","])]),
]);

pub(super) static PUG_MIXIN_1: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"^mixin"])]),
    e("function", &[p(&[r"\w+(?=\s*\(|\s*$)"])]),
    e("punctuation", &[p(&[r"[(),.]"])]),
]);

pub(super) static PUG_MIXIN_2: Grammar = Grammar::with_rest(
    &[e("name", &[pa(&[r"^\+\w+"], 0, &["function"])])],
    &super::javascript::JAVASCRIPT,
);

pub(super) static PUG_TAG: Grammar = Grammar::new(&[
    e(
        "attributes",
        &[
            pi(&[r"&[^(]+\([^)]+\)"], 0, &super::javascript::JAVASCRIPT),
            pi(&[r"\([^)]+\)"], 0, &PUG_TAG_ATTRIBUTES_2),
        ],
    ),
    e("punctuation", &[p(&[r":"])]),
    e("attr-id", &[p(&[r"#[\w\-]+"])]),
    e("attr-class", &[p(&[r"\.[\w\-]+"])]),
]);

pub(super) static PUG_TAG_ATTRIBUTES_2: Grammar = Grammar::new(&[
    e(
        "attr-value",
        &[pi(
            &[r"(=\s*(?!\s))(?:\{[^}]*\}|[^,)\r\n]+)"],
            LB,
            &super::javascript::JAVASCRIPT,
        )],
    ),
    e("attr-name", &[p(&[r"[\w-]+(?=\s*!?=|\s*[,)])"])]),
    e("punctuation", &[p(&[r"[!=(),]+"])]),
]);
