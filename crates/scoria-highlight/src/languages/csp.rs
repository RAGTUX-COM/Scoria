//! Content-Security-Policy.
//!
//! Ported from Prism 1.29.0's `prism-csp.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, Grammar, LB};

pub static CSP: Grammar = Grammar::new(&[
    e(
        "directive",
        &[pa(
            &[
                r"(?i)(^|[\s;])(?:base-uri|block-all-mixed-content|(?:child|connect|default|font|frame|img|",
                r"manifest|media|object|prefetch|script|style|worker)-src|disown-opener|form-action|",
                r"frame-(?:ancestors|options)|input-protection(?:-(?:clip|selectors))?|navigate-to|",
                r"plugin-types|policy-uri|referrer|reflected-xss|report-(?:to|uri)|require-sri-for|sandbox|",
                r"(?:script|style)-src-(?:attr|elem)|upgrade-insecure-requests)(?=[\s;]|$)",
            ],
            LB,
            &["property"],
        )],
    ),
    e(
        "scheme",
        &[pf(&[r"(?i)([ \t])(?:[a-z][a-z0-9.+-]*:)(?=[\s;]|$)"], LB)],
    ),
    e(
        "none",
        &[pa(&[r"(?i)([ \t])(?:'none')(?=[\s;]|$)"], LB, &["keyword"])],
    ),
    e(
        "nonce",
        &[pa(
            &[r"(?i)([ \t])(?:'nonce-[-+/\w=]+')(?=[\s;]|$)"],
            LB,
            &["number"],
        )],
    ),
    e(
        "hash",
        &[pa(
            &[r"(?i)([ \t])(?:'sha(?:256|384|512)-[-+/\w=]+')(?=[\s;]|$)"],
            LB,
            &["number"],
        )],
    ),
    e(
        "host",
        &[pai(
            &[
                r"(?i)([ \t])(?:[a-z][a-z0-9.+-]*://[^\s;,']*|\*[^\s;,']*|",
                r"[a-z0-9-]+(?:\.[a-z0-9-]+)+(?::[\d*]+)?(?:/[^\s;,']*)?)(?=[\s;]|$)",
            ],
            LB,
            &["url"],
            &CSP_HOST,
        )],
    ),
    e(
        "keyword",
        &[
            pa(
                &[r"(?i)([ \t])(?:'unsafe-[a-z-]+')(?=[\s;]|$)"],
                LB,
                &["unsafe"],
            ),
            pa(&[r"(?i)([ \t])(?:'[a-z-]+')(?=[\s;]|$)"], LB, &["safe"]),
        ],
    ),
    e("punctuation", &[p(&[r";"])]),
]);

pub(super) static CSP_HOST: Grammar = Grammar::new(&[e("important", &[p(&[r"\*"])])]);
