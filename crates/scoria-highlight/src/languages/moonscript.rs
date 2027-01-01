//! MoonScript (`moon`).
//!
//! Ported from Prism 1.29.0's `prism-moonscript.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static MOONSCRIPT: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"--.*"])]),
    e(
        "string",
        &[
            pf(&[r"'[^']*'|\[(=*)\[[\s\S]*?\]\1\]"], GR),
            pi(&[r#""[^"]*""#], GR, &MOONSCRIPT_STRING_2),
        ],
    ),
    e(
        "class-name",
        &[
            pf(&[r"(\b(?:class|extends)[ \t]+)\w+"], LB),
            p(&[r"\b[A-Z]\w*"]),
        ],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:class|continue|do|else|elseif|export|extends|for|from|if|import|in|local|nil|return|",
            r"self|super|switch|then|unless|using|when|while|with)\b",
        ])],
    ),
    e("variable", &[p(&[r"@@?\w*"])]),
    e("property", &[pf(&[r"\b(?!\d)\w+(?=:)|(:)(?!\d)\w+"], LB)]),
    e(
        "function",
        &[pi(
            &[
                r"\b(?:_G|_VERSION|assert|collectgarbage|coroutine\.(?:create|resume|running|status|wrap|",
                r"yield)|debug\.(?:debug|getfenv|gethook|getinfo|getlocal|getmetatable|getregistry|",
                r"getupvalue|setfenv|sethook|setlocal|setmetatable|setupvalue|traceback)|dofile|error|",
                r"getfenv|getmetatable|io\.(?:close|flush|input|lines|open|output|popen|read|stderr|stdin|",
                r"stdout|tmpfile|type|write)|ipairs|load|loadfile|loadstring|math\.(?:abs|acos|asin|atan|",
                r"atan2|ceil|cos|cosh|deg|exp|floor|fmod|frexp|ldexp|log|log10|max|min|modf|pi|pow|rad|",
                r"random|randomseed|sin|sinh|sqrt|tan|tanh)|module|next|os\.(?:clock|date|difftime|execute|",
                r"exit|getenv|remove|rename|setlocale|time|tmpname)|package\.(?:cpath|loaded|loadlib|path|",
                r"preload|seeall)|pairs|pcall|print|rawequal|rawget|rawset|require|select|setfenv|",
                r"setmetatable|string\.(?:byte|char|dump|find|format|gmatch|gsub|len|lower|match|rep|reverse|",
                r"sub|upper)|table\.(?:concat|insert|maxn|remove|sort)|tonumber|tostring|type|unpack|",
                r"xpcall)\b",
            ],
            0,
            &MOONSCRIPT_FUNCTION,
        )],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?:\B\.\d+|\b\d+\.\d+|\b\d+(?=[eE]))(?:[eE][-+]?\d+)?\b|\b(?:0x[a-fA-F\d]+|\d+)(?:U?LL)?\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"\.{3}|[-=]>|~=|(?:[-+*/%<>!=]|\.\.)=?|[:#^]|\b(?:and|or)\b=?|\b(?:not)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[.,()\[\]{}\\]"])]),
]);

pub(super) static MOONSCRIPT_STRING_2: Grammar = Grammar::new(&[e(
    "interpolation",
    &[pi(&[r"#\{[^{}]*\}"], 0, &MOONSCRIPT_STRING_2_INTERPOLATION)],
)]);

pub(super) static MOONSCRIPT_STRING_2_INTERPOLATION: Grammar = Grammar::new(&[
    e(
        "moonscript",
        &[pi(&[r"(^#\{)[\s\S]+(?=\})"], LB, &MOONSCRIPT)],
    ),
    e(
        "interpolation-punctuation",
        &[pa(&[r"#\{|\}"], 0, &["punctuation"])],
    ),
]);

pub(super) static MOONSCRIPT_FUNCTION: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);
