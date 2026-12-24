//! What each `markup-templating` hook swaps out, read off Prism 1.29.0's
//! own hooks by `tools/prism-port/port.js`; re-run it rather than editing
//! this file. `crate::hooks` runs them.

use crate::grammar::Grammar;

/// One name's `before-tokenize` hook: the islands `pattern` matches are
/// swapped for placeholders named after `language`, the code is tokenized
/// as `markup`, and each island goes back in as a `language` token holding
/// it tokenized as `grammar`. Keyed on the name a block asks for, as Prism
/// keys the hooks: `jinja2` has one of its own, `hbs` and `eta` none.
pub struct Placeholders {
    pub language: &'static str,
    /// The island token's alias, `language-` and the name.
    pub alias: &'static [&'static str],
    pub pattern: &'static [&'static str],
    pub markup: &'static Grammar,
    pub grammar: &'static Grammar,
}

/// Every name with a `markup-templating` hook, sorted.
pub static PLACEHOLDERS: &[Placeholders] = &[
    Placeholders {
        language: "django",
        alias: &["language-django"],
        pattern: &[r"\{\{[\s\S]*?\}\}|\{%[\s\S]*?%\}|\{#[\s\S]*?#\}"],
        markup: &super::markup::MARKUP,
        grammar: &super::django::DJANGO,
    },
    Placeholders {
        language: "ejs",
        alias: &["language-ejs"],
        pattern: &[r"<%(?!%)[\s\S]+?%>"],
        markup: &super::markup::MARKUP,
        grammar: &super::ejs::EJS,
    },
    Placeholders {
        language: "erb",
        alias: &["language-erb"],
        pattern: &[
            r"<%=?(?:[^\r\n]|[\r\n](?!=begin)|[\r\n]=begin\s(?:[^\r\n]|[\r\n](?!=end))*[\r\n]=end)+?%>",
        ],
        markup: &super::markup::MARKUP,
        grammar: &super::erb::ERB,
    },
    Placeholders {
        language: "etlua",
        alias: &["language-etlua"],
        pattern: &[r"<%[\s\S]+?%>"],
        markup: &super::markup::MARKUP,
        grammar: &super::etlua::ETLUA,
    },
    Placeholders {
        language: "ftl",
        alias: &["language-ftl"],
        pattern: &[
            r#"(?i)<#--[\s\S]*?-->|</?[#@][a-zA-Z](?:[^<()"']|\((?:[^<()"']|\((?:[^<()"']|\((?:[^<()"']|"#,
            r#"\((?:[^\s\S])*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|"#,
            r#"<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|<(?!#--)|"#,
            r#"<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*\)|<(?!#--)|<#--(?:[^-]|"#,
            r#"-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*?>|\$\{(?:[^<()"']|\((?:[^<()"']|"#,
            r#"\((?:[^<()"']|\((?:[^<()"']|\((?:[^\s\S])*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|"#,
            r#"\\.)*"|'(?:[^\\']|\\.)*')*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|"#,
            r#"'(?:[^\\']|\\.)*')*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|"#,
            r#"\\.)*')*\)|<(?!#--)|<#--(?:[^-]|-(?!->))*-->|"(?:[^\\"]|\\.)*"|'(?:[^\\']|\\.)*')*?\}"#,
        ],
        markup: &super::markup::MARKUP,
        grammar: &super::ftl::FTL,
    },
    Placeholders {
        language: "handlebars",
        alias: &["language-handlebars"],
        pattern: &[r"\{\{\{[\s\S]+?\}\}\}|\{\{[\s\S]+?\}\}"],
        markup: &super::markup::MARKUP,
        grammar: &super::handlebars::HANDLEBARS,
    },
    Placeholders {
        language: "jinja2",
        alias: &["language-jinja2"],
        pattern: &[r"\{\{[\s\S]*?\}\}|\{%[\s\S]*?%\}|\{#[\s\S]*?#\}"],
        markup: &super::markup::MARKUP,
        grammar: &super::django::DJANGO,
    },
    Placeholders {
        language: "latte",
        alias: &["language-latte"],
        pattern: &[
            r#"\{\*[\s\S]*?\*\}|\{[^'"\s{}*](?:[^"'/{}]|/(?![*/])|("|')(?:\\[\s\S]|(?!\1)[^\\])*\1|"#,
            r"/\*(?:[^*]|\*(?!/))*\*/)*\}",
        ],
        markup: &super::latte::LATTE_MARKUP,
        grammar: &super::latte::LATTE,
    },
    Placeholders {
        language: "liquid",
        alias: &["language-liquid"],
        pattern: &[
            r"\{%\s*comment\s*%\}[\s\S]*?\{%\s*endcomment\s*%\}|\{(?:%[\s\S]*?%|\{\{[\s\S]*?\}\}|",
            r"\{[\s\S]*?\})\}",
        ],
        markup: &super::markup::MARKUP,
        grammar: &super::liquid::LIQUID,
    },
    Placeholders {
        language: "php",
        alias: &["language-php"],
        pattern: &[
            r#"<\?(?:[^"'/#]|/(?![*/])|("|')(?:\\[\s\S]|(?!\1)[^\\])*\1|(?://|#(?!\[))(?:[^?\n\r]|"#,
            r"\?(?!>))*(?=$|\?>|[\r\n])|#\[|/\*(?:[^*]|\*(?!/))*(?:\*/|$))*?(?:\?>|$)",
        ],
        markup: &super::markup::MARKUP,
        grammar: &super::php::PHP,
    },
    Placeholders {
        language: "smarty",
        alias: &["language-smarty"],
        pattern: &[
            r#"\{\*[\s\S]*?\*\}|\{php\}[\s\S]*?\{/php\}|\{(?:[^{}"']|"(?:\\.|[^"\\\r\n])*"|'(?:\\.|"#,
            r#"[^'\\\r\n])*'|\{(?:[^{}"']|"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'|\{(?:[^{}"']|"#,
            r#""(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*')*\})*\})*\}"#,
        ],
        markup: &super::markup::MARKUP,
        grammar: &super::smarty::SMARTY,
    },
    Placeholders {
        language: "soy",
        alias: &["language-soy"],
        pattern: &[r"\{\{.+?\}\}|\{.+?\}|\s//.*|/\*[\s\S]*?\*/"],
        markup: &super::markup::MARKUP,
        grammar: &super::soy::SOY,
    },
    Placeholders {
        language: "tt2",
        alias: &["language-tt2"],
        pattern: &[r"\[%[\s\S]+?%\]"],
        markup: &super::markup::MARKUP,
        grammar: &super::tt2::TT2,
    },
    Placeholders {
        language: "twig",
        alias: &["language-twig"],
        pattern: &[r"\{(?:#[\s\S]*?#|%[\s\S]*?%|\{[\s\S]*?\})\}"],
        markup: &super::markup::MARKUP,
        grammar: &super::twig::TWIG,
    },
];
