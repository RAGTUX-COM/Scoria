//! Stylus.
//!
//! Ported from Prism 1.29.0's `prism-stylus.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static STYLUS: Grammar = Grammar::new(&[
    e(
        "atrule-declaration",
        &[pi(&[r"(?m)(^[ \t]*)@.+"], LB, &STYLUS_ATRULE_DECLARATION)],
    ),
    e(
        "variable-declaration",
        &[pi(
            &[r"(?m)(^[ \t]*)[\w$-]+\s*.?=[ \t]*(?:\{[^{}]*\}|\S.*|$)"],
            LB,
            &STYLUS_VARIABLE_DECLARATION,
        )],
    ),
    e(
        "statement",
        &[pi(
            &[r"(?m)(^[ \t]*)(?:else|for|if|return|unless)[ \t].+"],
            LB,
            &STYLUS_STATEMENT,
        )],
    ),
    e(
        "property-declaration",
        &[pi(
            &[
                r"(?m)((?:^|\{)([ \t]*))(?:[\w-]|\{[^}\r\n]+\})+(?:\s*:\s*|[ \t]+)(?!\s)[^{\r\n]*(?:;|",
                r"[^{\r\n,]$(?!(?:\r?\n|\r)(?:\{|\2[ \t])))",
            ],
            LB,
            &STYLUS_PROPERTY_DECLARATION,
        )],
    ),
    e(
        "selector",
        &[pi(
            &[
                r"(?m)(^[ \t]*)(?:(?=\S)(?:[^{}\r\n:()]|::?[\w-]+(?:\([^)\r\n]*\)|(?![\w-]))|",
                r"\{[^}\r\n]+\})+)(?:(?:\r?\n|\r)(?:\1(?:(?=\S)(?:[^{}\r\n:()]|::?[\w-]+(?:\([^)\r\n]*\)|",
                r"(?![\w-]))|\{[^}\r\n]+\})+)))*(?:,$|\{|(?=(?:\r?\n|\r)(?:\{|\1[ \t])))",
            ],
            LB,
            &STYLUS_SELECTOR,
        )],
    ),
    e(
        "func",
        &[pi(
            &[r"[\w-]+\([^)]*\).*"],
            0,
            &STYLUS_ATRULE_DECLARATION_REST_FUNC,
        )],
    ),
    e(
        "string",
        &[pf(
            &[r#"("|')(?:(?!\1)[^\\\r\n]|\\(?:\r\n|[\s\S]))*\1"#],
            GR,
        )],
    ),
    e(
        "comment",
        &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|//.*)"], LB | GR)],
    ),
    e(
        "interpolation",
        &[pai(
            &[r"\{[^\r\n}:]+\}"],
            0,
            &["variable"],
            &STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION,
        )],
    ),
    e("punctuation", &[p(&[r"[{}()\[\];:.]"])]),
]);

pub(super) static STYLUS_ATRULE_DECLARATION: Grammar = Grammar::with_rest(
    &[e("atrule", &[p(&[r"^@[\w-]+"])])],
    &STYLUS_ATRULE_DECLARATION_REST,
);

pub(super) static STYLUS_ATRULE_DECLARATION_REST: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|//.*)"], LB)]),
    e("url", &[pf(&[r#"(?i)\burl\((["']?).*?\1\)"#], GR)]),
    e(
        "string",
        &[pf(
            &[r#"("|')(?:(?!\1)[^\\\r\n]|\\(?:\r\n|[\s\S]))*\1"#],
            GR,
        )],
    ),
    e(
        "interpolation",
        &[pai(
            &[r"\{[^\r\n}:]+\}"],
            0,
            &["variable"],
            &STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION,
        )],
    ),
    e(
        "func",
        &[pi(
            &[r"[\w-]+\([^)]*\).*"],
            0,
            &STYLUS_ATRULE_DECLARATION_REST_FUNC,
        )],
    ),
    e("important", &[p(&[r"(?i)\B!(?:important|optional)\b"])]),
    e(
        "keyword",
        &[pf(
            &[r"(^|\s+)(?:(?:else|for|if|return|unless)(?=\s|$)|@[\w-]+)"],
            LB,
        )],
    ),
    e("hexcode", &[p(&[r"(?i)#[\da-f]{3,6}"])]),
    e(
        "color",
        &[
            p(&[
                r"(?i)\b(?:AliceBlue|AntiqueWhite|Aqua|Aquamarine|Azure|Beige|Bisque|Black|BlanchedAlmond|",
                r"Blue|BlueViolet|Brown|BurlyWood|CadetBlue|Chartreuse|Chocolate|Coral|CornflowerBlue|",
                r"Cornsilk|Crimson|Cyan|DarkBlue|DarkCyan|DarkGoldenRod|DarkGr[ae]y|DarkGreen|DarkKhaki|",
                r"DarkMagenta|DarkOliveGreen|DarkOrange|DarkOrchid|DarkRed|DarkSalmon|DarkSeaGreen|",
                r"DarkSlateBlue|DarkSlateGr[ae]y|DarkTurquoise|DarkViolet|DeepPink|DeepSkyBlue|DimGr[ae]y|",
                r"DodgerBlue|FireBrick|FloralWhite|ForestGreen|Fuchsia|Gainsboro|GhostWhite|Gold|GoldenRod|",
                r"Gr[ae]y|Green|GreenYellow|HoneyDew|HotPink|IndianRed|Indigo|Ivory|Khaki|Lavender|",
                r"LavenderBlush|LawnGreen|LemonChiffon|LightBlue|LightCoral|LightCyan|LightGoldenRodYellow|",
                r"LightGr[ae]y|LightGreen|LightPink|LightSalmon|LightSeaGreen|LightSkyBlue|LightSlateGr[ae]y|",
                r"LightSteelBlue|LightYellow|Lime|LimeGreen|Linen|Magenta|Maroon|MediumAquaMarine|MediumBlue|",
                r"MediumOrchid|MediumPurple|MediumSeaGreen|MediumSlateBlue|MediumSpringGreen|MediumTurquoise|",
                r"MediumVioletRed|MidnightBlue|MintCream|MistyRose|Moccasin|NavajoWhite|Navy|OldLace|Olive|",
                r"OliveDrab|Orange|OrangeRed|Orchid|PaleGoldenRod|PaleGreen|PaleTurquoise|PaleVioletRed|",
                r"PapayaWhip|PeachPuff|Peru|Pink|Plum|PowderBlue|Purple|Red|RosyBrown|RoyalBlue|SaddleBrown|",
                r"Salmon|SandyBrown|SeaGreen|SeaShell|Sienna|Silver|SkyBlue|SlateBlue|SlateGr[ae]y|Snow|",
                r"SpringGreen|SteelBlue|Tan|Teal|Thistle|Tomato|Transparent|Turquoise|Violet|Wheat|White|",
                r"WhiteSmoke|Yellow|YellowGreen)\b",
            ]),
            pi(
                &[
                    r"(?i)\b(?:hsl|rgb)\(\s*\d{1,3}\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*\)\B|\b(?:hsl|",
                    r"rgb)a\(\s*\d{1,3}\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*(?:0|0?\.\d+|1)\s*\)\B",
                ],
                0,
                &STYLUS_ATRULE_DECLARATION_REST_COLOR_2,
            ),
        ],
    ),
    e("entity", &[p(&[r"(?i)\\[\da-f]{1,8}"])]),
    e("unit", &[pf(&[r"(\b\d+)(?:%|[a-z]+)"], LB)]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "operator",
        &[p(&[
            r"~|[+!/%<>?=]=?|[-:]=|\*[*=]?|\.{2,3}|&&|\|\||\B-\B|\b(?:and|in|is(?: a| defined| not|nt)?|",
            r"not|or)\b",
        ])],
    ),
    e(
        "number",
        &[pf(&[r"(^|[^\w.-])-?(?:\d+(?:\.\d+)?|\.\d+)"], LB)],
    ),
    e("punctuation", &[p(&[r"[{}()\[\];:,]"])]),
]);

pub(super) static STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION: Grammar = Grammar::with_rest(
    &[e("delimiter", &[pa(&[r"^\{|\}$"], 0, &["punctuation"])])],
    &STYLUS_ATRULE_DECLARATION_REST,
);

pub(super) static STYLUS_ATRULE_DECLARATION_REST_FUNC: Grammar = Grammar::with_rest(
    &[e("function", &[p(&[r"^[^(]+"])])],
    &STYLUS_ATRULE_DECLARATION_REST,
);

pub(super) static STYLUS_ATRULE_DECLARATION_REST_COLOR_2: Grammar = Grammar::new(&[
    e("unit", &[pf(&[r"(\b\d+)(?:%|[a-z]+)"], LB)]),
    e(
        "number",
        &[pf(&[r"(^|[^\w.-])-?(?:\d+(?:\.\d+)?|\.\d+)"], LB)],
    ),
    e("function", &[p(&[r"[\w-]+(?=\()"])]),
    e("punctuation", &[p(&[r"[(),]"])]),
]);

pub(super) static STYLUS_VARIABLE_DECLARATION: Grammar = Grammar::with_rest(
    &[e("variable", &[p(&[r"^\S+"])])],
    &STYLUS_ATRULE_DECLARATION_REST,
);

pub(super) static STYLUS_STATEMENT: Grammar = Grammar::new(&[
    e(
        "keyword",
        &[pf(
            &[r"(^|\s+)(?:(?:else|for|if|return|unless)(?=\s|$)|@[\w-]+)"],
            LB,
        )],
    ),
    e("comment", &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|//.*)"], LB)]),
    e("url", &[pf(&[r#"(?i)\burl\((["']?).*?\1\)"#], GR)]),
    e(
        "string",
        &[pf(
            &[r#"("|')(?:(?!\1)[^\\\r\n]|\\(?:\r\n|[\s\S]))*\1"#],
            GR,
        )],
    ),
    e(
        "interpolation",
        &[pai(
            &[r"\{[^\r\n}:]+\}"],
            0,
            &["variable"],
            &STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION,
        )],
    ),
    e(
        "func",
        &[pi(
            &[r"[\w-]+\([^)]*\).*"],
            0,
            &STYLUS_ATRULE_DECLARATION_REST_FUNC,
        )],
    ),
    e("important", &[p(&[r"(?i)\B!(?:important|optional)\b"])]),
    e("hexcode", &[p(&[r"(?i)#[\da-f]{3,6}"])]),
    e(
        "color",
        &[
            p(&[
                r"(?i)\b(?:AliceBlue|AntiqueWhite|Aqua|Aquamarine|Azure|Beige|Bisque|Black|BlanchedAlmond|",
                r"Blue|BlueViolet|Brown|BurlyWood|CadetBlue|Chartreuse|Chocolate|Coral|CornflowerBlue|",
                r"Cornsilk|Crimson|Cyan|DarkBlue|DarkCyan|DarkGoldenRod|DarkGr[ae]y|DarkGreen|DarkKhaki|",
                r"DarkMagenta|DarkOliveGreen|DarkOrange|DarkOrchid|DarkRed|DarkSalmon|DarkSeaGreen|",
                r"DarkSlateBlue|DarkSlateGr[ae]y|DarkTurquoise|DarkViolet|DeepPink|DeepSkyBlue|DimGr[ae]y|",
                r"DodgerBlue|FireBrick|FloralWhite|ForestGreen|Fuchsia|Gainsboro|GhostWhite|Gold|GoldenRod|",
                r"Gr[ae]y|Green|GreenYellow|HoneyDew|HotPink|IndianRed|Indigo|Ivory|Khaki|Lavender|",
                r"LavenderBlush|LawnGreen|LemonChiffon|LightBlue|LightCoral|LightCyan|LightGoldenRodYellow|",
                r"LightGr[ae]y|LightGreen|LightPink|LightSalmon|LightSeaGreen|LightSkyBlue|LightSlateGr[ae]y|",
                r"LightSteelBlue|LightYellow|Lime|LimeGreen|Linen|Magenta|Maroon|MediumAquaMarine|MediumBlue|",
                r"MediumOrchid|MediumPurple|MediumSeaGreen|MediumSlateBlue|MediumSpringGreen|MediumTurquoise|",
                r"MediumVioletRed|MidnightBlue|MintCream|MistyRose|Moccasin|NavajoWhite|Navy|OldLace|Olive|",
                r"OliveDrab|Orange|OrangeRed|Orchid|PaleGoldenRod|PaleGreen|PaleTurquoise|PaleVioletRed|",
                r"PapayaWhip|PeachPuff|Peru|Pink|Plum|PowderBlue|Purple|Red|RosyBrown|RoyalBlue|SaddleBrown|",
                r"Salmon|SandyBrown|SeaGreen|SeaShell|Sienna|Silver|SkyBlue|SlateBlue|SlateGr[ae]y|Snow|",
                r"SpringGreen|SteelBlue|Tan|Teal|Thistle|Tomato|Transparent|Turquoise|Violet|Wheat|White|",
                r"WhiteSmoke|Yellow|YellowGreen)\b",
            ]),
            pi(
                &[
                    r"(?i)\b(?:hsl|rgb)\(\s*\d{1,3}\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*\)\B|\b(?:hsl|",
                    r"rgb)a\(\s*\d{1,3}\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*(?:0|0?\.\d+|1)\s*\)\B",
                ],
                0,
                &STYLUS_ATRULE_DECLARATION_REST_COLOR_2,
            ),
        ],
    ),
    e("entity", &[p(&[r"(?i)\\[\da-f]{1,8}"])]),
    e("unit", &[pf(&[r"(\b\d+)(?:%|[a-z]+)"], LB)]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "operator",
        &[p(&[
            r"~|[+!/%<>?=]=?|[-:]=|\*[*=]?|\.{2,3}|&&|\|\||\B-\B|\b(?:and|in|is(?: a| defined| not|nt)?|",
            r"not|or)\b",
        ])],
    ),
    e(
        "number",
        &[pf(&[r"(^|[^\w.-])-?(?:\d+(?:\.\d+)?|\.\d+)"], LB)],
    ),
    e("punctuation", &[p(&[r"[{}()\[\];:,]"])]),
]);

pub(super) static STYLUS_PROPERTY_DECLARATION: Grammar = Grammar::with_rest(
    &[e(
        "property",
        &[pi(&[r"^[^\s:]+"], 0, &STYLUS_PROPERTY_DECLARATION_PROPERTY)],
    )],
    &STYLUS_ATRULE_DECLARATION_REST,
);

pub(super) static STYLUS_PROPERTY_DECLARATION_PROPERTY: Grammar = Grammar::new(&[e(
    "interpolation",
    &[pai(
        &[r"\{[^\r\n}:]+\}"],
        0,
        &["variable"],
        &STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION,
    )],
)]);

pub(super) static STYLUS_SELECTOR: Grammar = Grammar::new(&[
    e(
        "interpolation",
        &[pai(
            &[r"\{[^\r\n}:]+\}"],
            0,
            &["variable"],
            &STYLUS_ATRULE_DECLARATION_REST_INTERPOLATION,
        )],
    ),
    e("comment", &[pf(&[r"(^|[^\\])(?:/\*[\s\S]*?\*/|//.*)"], LB)]),
    e("punctuation", &[p(&[r"[{},]"])]),
]);
