//! PeopleCode (`pcode`).
//!
//! Ported from Prism 1.29.0's `prism-peoplecode.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static PEOPLECODE: Grammar = Grammar::new(&[
    e(
        "comment",
        &[p(&[
            r"/\*[\s\S]*?\*/|\bREM[^;]*;|<\*(?:[^<*]|\*(?!>)|<(?!\*)|<\*(?:(?!\*>)[\s\S])*\*>)*\*>|",
            r"/\+[\s\S]*?\+/",
        ])],
    ),
    e(
        "string",
        &[pf(
            &[r#"'(?:''|[^'\r\n])*'(?!')|"(?:""|[^"\r\n])*"(?!")"#],
            GR,
        )],
    ),
    e("variable", &[p(&[r"%\w+"])]),
    e(
        "function-definition",
        &[pa(
            &[r"(?i)((?:^|[^\w-])(?:function|method)\s+)\w+"],
            LB,
            &["function"],
        )],
    ),
    e(
        "class-name",
        &[pi(
            &[
                r"(?i)((?:^|[^-\w])(?:as|catch|class|component|create|extends|global|implements|instance|",
                r"local|of|property|returns)\s+)\w+(?::\w+)*",
            ],
            LB,
            &PEOPLECODE_CLASS_NAME,
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:abstract|alias|as|catch|class|component|constant|create|declare|else|end-(?:class|",
            r"evaluate|for|function|get|if|method|set|try|while)|evaluate|extends|for|function|get|",
            r"global|if|implements|import|instance|library|local|method|null|of|out|peopleCode|private|",
            r"program|property|protected|readonly|ref|repeat|returns?|set|step|then|throw|to|try|until|",
            r"value|when(?:-other)?|while)\b",
        ])],
    ),
    e(
        "operator-keyword",
        &[pa(&[r"(?i)\b(?:and|not|or)\b"], 0, &["operator"])],
    ),
    e("function", &[p(&[r"(?i)[_a-z]\w*(?=\s*\()"])]),
    e("boolean", &[p(&[r"(?i)\b(?:false|true)\b"])]),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?\b"])]),
    e("operator", &[p(&[r"<>|[<>]=?|!=|\*\*|[-+*/|=@]"])]),
    e("punctuation", &[p(&[r"[:.;,()\[\]]"])]),
]);

pub(super) static PEOPLECODE_CLASS_NAME: Grammar = Grammar::new(&[e("punctuation", &[p(&[r":"])])]);
