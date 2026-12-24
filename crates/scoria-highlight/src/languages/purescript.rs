//! PureScript (`purs`).
//!
//! Ported from Prism 1.29.0's `prism-haskell.js` and `prism-purescript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static PURESCRIPT: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(
            &[
                r"(?m)(^|[^-!#$%*+=?\&@|\~.:<>^\\/])(?:--(?:(?=.)[^-!#$%*+=?\&@|\~.:<>^\\/].*|$)|",
                r"\{-[\s\S]*?-\})",
            ],
            LB,
        )],
    ),
    e(
        "char",
        &[pa(
            &[
                r#"'(?:[^\\']|\\(?:[abfnrtv\\"'\&]|\^[A-Z@\[\]^_]|ACK|BEL|BS|CAN|CR|DC1|DC2|DC3|DC4|DEL|DLE|"#,
                r"EM|ENQ|EOT|ESC|ETB|ETX|FF|FS|GS|HT|LF|NAK|NUL|RS|SI|SO|SOH|SP|STX|SUB|SYN|US|VT|\d+|",
                r"o[0-7]+|x[0-9a-fA-F]+))'",
            ],
            0,
            &["string"],
        )],
    ),
    e("string", &[pf(&[r#""(?:[^\\"]|\\(?:\S|\s+\\))*""#], GR)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:ado|case|class|data|derive|do|else|forall|if|in|infixl|infixr|instance|let|module|",
            r"newtype|of|primitive|then|type|where)\b|∀",
        ])],
    ),
    e(
        "import-statement",
        &[pi(
            &[
                r"(?m)(^[\t ]*)import\s+[A-Z][\w']*(?:\.[A-Z][\w']*)*(?:\s+as\s+[A-Z][\w']*(?:\.[A-Z][\w']*)",
                r"*)?(?:\s+hiding\b)?",
            ],
            LB,
            &PURESCRIPT_IMPORT_STATEMENT,
        )],
    ),
    e(
        "builtin",
        &[p(&[
            r"\b(?:absurd|add|ap|append|apply|between|bind|bottom|clamp|compare|comparing|compose|conj|",
            r"const|degree|discard|disj|div|eq|flap|flip|gcd|identity|ifM|join|lcm|liftA1|liftM1|map|max|",
            r"mempty|min|mod|mul|negate|not|notEq|one|otherwise|recip|show|sub|top|unit|unless|unlessM|",
            r"void|when|whenM|zero)\b",
        ])],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\b(?:\d+(?:\.\d+)?(?:e[+-]?\d+)?|0o[0-7]+|0x[0-9a-f]+)\b",
        ])],
    ),
    e(
        "operator",
        &[
            pf(&[r"`(?:[A-Z][\w']*\.)*[_a-z][\w']*`"], GR),
            p(&[
                r"[-!#$%*+=?\&@|\~:<>^\\/][-!#$%*+=?\&@|\~.:<>^\\/]*|\.[-!#$%*+=?\&@|\~.:<>^\\/]+",
            ]),
            p(&[
                r"[\xa2-\xa6\xa8\xa9\xac\xae-\xb1\xb4\xb8\xd7\xf7\x{02c2}-\x{02c5}\x{02d2}-\x{02df}\x{02e5}-",
                r"\x{02eb}\x{02ed}\x{02ef}-\x{02ff}\x{0375}\x{0384}\x{0385}\x{03f6}\x{0482}\x{058d}-\x{058f}",
                r"\x{0606}-\x{0608}\x{060b}\x{060e}\x{060f}\x{06de}\x{06e9}\x{06fd}\x{06fe}\x{07f6}\x{07fe}\x",
                r"{07ff}\x{09f2}\x{09f3}\x{09fa}\x{09fb}\x{0af1}\x{0b70}\x{0bf3}-\x{0bfa}\x{0c7f}\x{0d4f}\x{",
                r"0d79}\x{0e3f}\x{0f01}-\x{0f03}\x{0f13}\x{0f15}-\x{0f17}\x{0f1a}-\x{0f1f}\x{0f34}\x{0f36}\x",
                r"{0f38}\x{0fbe}-\x{0fc5}\x{0fc7}-\x{0fcc}\x{0fce}\x{0fcf}\x{0fd5}-\x{0fd8}\x{109e}\x{109f}\x",
                r"{1390}-\x{1399}\x{166d}\x{17db}\x{1940}\x{19de}-\x{19ff}\x{1b61}-\x{1b6a}\x{1b74}-\x{1b7c}",
                r"\x{1fbd}\x{1fbf}-\x{1fc1}\x{1fcd}-\x{1fcf}\x{1fdd}-\x{1fdf}\x{1fed}-\x{1fef}\x{1ffd}\x{1ff",
                r"e}\x{2044}\x{2052}\x{207a}-\x{207c}\x{208a}-\x{208c}\x{20a0}-\x{20bf}\x{2100}\x{2101}\x{21",
                r"03}-\x{2106}\x{2108}\x{2109}\x{2114}\x{2116}-\x{2118}\x{211e}-\x{2123}\x{2125}\x{2127}\x{2",
                r"129}\x{212e}\x{213a}\x{213b}\x{2140}-\x{2144}\x{214a}-\x{214d}\x{214f}\x{218a}\x{218b}\x{2",
                r"190}-\x{2307}\x{230c}-\x{2328}\x{232b}-\x{2426}\x{2440}-\x{244a}\x{249c}-\x{24e9}\x{2500}-",
                r"\x{2767}\x{2794}-\x{27c4}\x{27c7}-\x{27e5}\x{27f0}-\x{2982}\x{2999}-\x{29d7}\x{29dc}-\x{29",
                r"fb}\x{29fe}-\x{2b73}\x{2b76}-\x{2b95}\x{2b97}-\x{2bff}\x{2ce5}-\x{2cea}\x{2e50}\x{2e51}\x{",
                r"2e80}-\x{2e99}\x{2e9b}-\x{2ef3}\x{2f00}-\x{2fd5}\x{2ff0}-\x{2ffb}\x{3004}\x{3012}\x{3013}\x",
                r"{3020}\x{3036}\x{3037}\x{303e}\x{303f}\x{309b}\x{309c}\x{3190}\x{3191}\x{3196}-\x{319f}\x{",
                r"31c0}-\x{31e3}\x{3200}-\x{321e}\x{322a}-\x{3247}\x{3250}\x{3260}-\x{327f}\x{328a}-\x{32b0}",
                r"\x{32c0}-\x{33ff}\x{4dc0}-\x{4dff}\x{a490}-\x{a4c6}\x{a700}-\x{a716}\x{a720}\x{a721}\x{a78",
                r"9}\x{a78a}\x{a828}-\x{a82b}\x{a836}-\x{a839}\x{aa77}-\x{aa79}\x{ab5b}\x{ab6a}\x{ab6b}\x{fb",
                r"29}\x{fbb2}-\x{fbc1}\x{fdfc}\x{fdfd}\x{fe62}\x{fe64}-\x{fe66}\x{fe69}\x{ff04}\x{ff0b}\x{ff",
                r"1c}-\x{ff1e}\x{ff3e}\x{ff40}\x{ff5c}\x{ff5e}\x{ffe0}-\x{ffe6}\x{ffe8}-\x{ffee}\x{fffc}\x{f",
                r"ffd}]",
            ]),
        ],
    ),
    e(
        "hvariable",
        &[pi(
            &[r"\b(?:[A-Z][\w']*\.)*[_a-z][\w']*"],
            0,
            &PURESCRIPT_HVARIABLE,
        )],
    ),
    e(
        "constant",
        &[pi(
            &[r"\b(?:[A-Z][\w']*\.)*[A-Z][\w']*"],
            0,
            &PURESCRIPT_CONSTANT,
        )],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static PURESCRIPT_IMPORT_STATEMENT: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"\b(?:as|hiding|import)\b"])]),
    e("punctuation", &[p(&[r"\."])]),
]);

pub(super) static PURESCRIPT_HVARIABLE: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static PURESCRIPT_CONSTANT: Grammar = Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);
