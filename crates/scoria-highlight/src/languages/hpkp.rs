//! HTTP Public-Key-Pins.
//!
//! Ported from Prism 1.29.0's `prism-hpkp.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, Grammar};

pub static HPKP: Grammar = Grammar::new(&[
    e(
        "directive",
        &[pa(
            &[
                r"(?i)\b(?:includeSubDomains|max-age|pin-sha256|preload|report-to|report-uri|",
                r"strict)(?=[\s;=]|$)",
            ],
            0,
            &["property"],
        )],
    ),
    e("operator", &[p(&[r"="])]),
    e("punctuation", &[p(&[r";"])]),
]);
