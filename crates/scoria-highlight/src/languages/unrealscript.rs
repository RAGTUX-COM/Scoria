//! UnrealScript (`uc`, `uscript`).
//!
//! Ported from Prism 1.29.0's `prism-unrealscript.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static UNREALSCRIPT: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"//.*|/\*[\s\S]*?\*/"])]),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e(
        "category",
        &[pa(
            &[r"(\b(?:(?:autoexpand|hide|show)categories|var)\s*\()[^()]+(?=\))"],
            LB | GR,
            &["property"],
        )],
    ),
    e(
        "metadata",
        &[pi(
            &[r"(\w\s*)<\s*\w+\s*=[^<>|=\r\n]+(?:\|\s*\w+\s*=[^<>|=\r\n]+)*>"],
            LB | GR,
            &UNREALSCRIPT_METADATA,
        )],
    ),
    e("macro", &[pa(&[r"`\w+"], 0, &["property"])]),
    e(
        "class-name",
        &[pf(
            &[r"(\b(?:class|enum|extends|interface|state(?:\(\))?|struct|within)\s+)\w+"],
            LB,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:abstract|actor|array|auto|autoexpandcategories|bool|break|byte|case|class|classgroup|",
            r"client|coerce|collapsecategories|config|const|continue|default|defaultproperties|delegate|",
            r"dependson|deprecated|do|dontcollapsecategories|editconst|editinlinenew|else|enum|event|",
            r"exec|export|extends|final|float|for|forcescriptorder|foreach|function|goto|guid|",
            r"hidecategories|hidedropdown|if|ignores|implements|inherits|input|int|interface|iterator|",
            r"latent|local|material|name|native|nativereplication|noexport|nontransient|noteditinlinenew|",
            r"notplaceable|operator|optional|out|pawn|perobjectconfig|perobjectlocalized|placeable|",
            r"postoperator|preoperator|private|protected|reliable|replication|return|server|",
            r"showcategories|simulated|singular|state|static|string|struct|structdefault|",
            r"structdefaultproperties|switch|texture|transient|travel|unreliable|until|var|vector|while|",
            r"within)\b",
        ])],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=\s*\()"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e[+-]?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r">>|<<|--|\+\+|\*\*|[-+*/\~!=<>$@]=?|&&?|\|\|?|\^\^?|[?:%]|\b(?:ClockwiseFrom|Cross|Dot)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[()\[\]{};,.]"])]),
]);

pub(super) static UNREALSCRIPT_METADATA: Grammar = Grammar::new(&[
    e("property", &[p(&[r"\b\w+(?=\s*=)"])]),
    e("operator", &[p(&[r"="])]),
    e("punctuation", &[p(&[r"[<>|]"])]),
]);
