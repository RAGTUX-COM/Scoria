//! AppleScript.
//!
//! Ported from Prism 1.29.0's `prism-applescript.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, Grammar};

pub static APPLESCRIPT: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            p(&[r"\(\*(?:\(\*(?:[^*]|\*(?!\)))*\*\)|(?!\(\*)[\s\S])*?\*\)"]),
            p(&[r"--.+"]),
            p(&[r"#.+"]),
        ],
    ),
    e("string", &[p(&[r#""(?:\\.|[^"\\\r\n])*""#])]),
    e(
        "number",
        &[p(&[r"(?i)(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e-?\d+)?\b"])],
    ),
    e(
        "operator",
        &[
            p(&[r"[\&=≠≤≥*+\-/÷^]|[<>]=?"]),
            p(&[
                r"\b(?:(?:begin|end|start)s? with|(?:contains?|(?:does not|doesn't) contain)|(?:is|isn't|",
                r"is not) (?:contained by|in)|(?:(?:is|isn't|is not) )?(?:greater|",
                r"less) than(?: or equal)?(?: to)?|(?:comes|(?:does not|doesn't) come) (?:after|before)|",
                r"(?:is|isn't|is not) equal(?: to)?|(?:(?:does not|doesn't) equal|equal to|equals|is not|",
                r"isn't)|(?:a )?(?:ref(?: to)?|reference to)|(?:and|as|div|mod|not|or))\b",
            ]),
        ],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:about|above|after|against|apart from|around|aside from|at|back|before|beginning|",
            r"behind|below|beneath|beside|between|but|by|considering|continue|copy|does|eighth|else|end|",
            r"equal|error|every|exit|false|fifth|first|for|fourth|from|front|get|given|global|if|",
            r"ignoring|in|instead of|into|is|it|its|last|local|me|middle|my|ninth|of|on|onto|out of|over|",
            r"prop|property|put|repeat|return|returning|second|set|seventh|since|sixth|some|tell|tenth|",
            r"that|the|then|third|through|thru|timeout|times|to|transaction|true|try|until|where|while|",
            r"whose|with|without)\b",
        ])],
    ),
    e(
        "class-name",
        &[p(&[
            r"\b(?:POSIX file|RGB color|alias|application|boolean|centimeters|centimetres|class|constant|",
            r"cubic centimeters|cubic centimetres|cubic feet|cubic inches|cubic meters|cubic metres|",
            r"cubic yards|date|degrees Celsius|degrees Fahrenheit|degrees Kelvin|feet|file|gallons|grams|",
            r"inches|integer|kilograms|kilometers|kilometres|list|liters|litres|meters|metres|miles|",
            r"number|ounces|pounds|quarts|real|record|reference|script|square feet|square kilometers|",
            r"square kilometres|square meters|square metres|square miles|square yards|text|yards)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}():,¬«»《》]"])]),
]);
