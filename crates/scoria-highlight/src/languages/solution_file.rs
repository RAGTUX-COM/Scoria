//! Solution file (`sln`).
//!
//! Ported from Prism 1.29.0's `prism-solution-file.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static SOLUTION_FILE: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"#.*"], GR)]),
    e(
        "string",
        &[pi(
            &[r#""[^"\r\n]*"|'[^'\r\n]*'"#],
            GR,
            &SOLUTION_FILE_STRING,
        )],
    ),
    e(
        "object",
        &[pa(
            &[
                r"(?m)^([ \t]*)(?:([A-Z]\w*)\b(?=.*(?:\r\n?|\n)(?:\1[ \t].*(?:\r\n?|\n))*\1End\2(?=[ \t]*$))|",
                r"End[A-Z]\w*(?=[ \t]*$))",
            ],
            LB | GR,
            &["keyword"],
        )],
    ),
    e(
        "property",
        &[pi(
            &[r##"(?m)^([ \t]*)(?!\s)[^\r\n"#=()]*[^\s"#=()](?=\s*=)"##],
            LB,
            &SOLUTION_FILE_PROPERTY,
        )],
    ),
    e(
        "guid",
        &[pai(
            &[r"(?i)\{[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}\}"],
            0,
            &["constant"],
            &SOLUTION_FILE_STRING_GUID,
        )],
    ),
    e("number", &[p(&[r"\b\d+(?:\.\d+)*\b"])]),
    e("boolean", &[p(&[r"\b(?:FALSE|TRUE)\b"])]),
    e("operator", &[p(&[r"="])]),
    e("punctuation", &[p(&[r"[(),]"])]),
]);

pub(super) static SOLUTION_FILE_STRING: Grammar = Grammar::new(&[e(
    "guid",
    &[pai(
        &[r"(?i)\{[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}\}"],
        0,
        &["constant"],
        &SOLUTION_FILE_STRING_GUID,
    )],
)]);

pub(super) static SOLUTION_FILE_STRING_GUID: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"[{}]"])])]);

pub(super) static SOLUTION_FILE_PROPERTY: Grammar = Grammar::new(&[e(
    "guid",
    &[pai(
        &[r"(?i)\{[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}\}"],
        0,
        &["constant"],
        &SOLUTION_FILE_STRING_GUID,
    )],
)]);
