//! JS stack trace.
//!
//! Ported from Prism 1.29.0's `prism-jsstacktrace.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pi, Grammar, LB};

pub static JSSTACKTRACE: Grammar = Grammar::new(&[
    e("error-message", &[pa(&[r"(?m)^\S.*"], 0, &["string"])]),
    e(
        "stack-frame",
        &[pi(
            &[r"(?m)(^[ \t]+)at[ \t].*"],
            LB,
            &JSSTACKTRACE_STACK_FRAME,
        )],
    ),
]);

pub(super) static JSSTACKTRACE_STACK_FRAME: Grammar = Grammar::new(&[
    e(
        "not-my-code",
        &[pa(
            &[
                r"(?m)^at[ \t]+(?!\s)(?:node\.js|<unknown>|.*(?:node_modules|\(<anonymous>\)|\(<unknown>|",
                r"<anonymous>$|\(internal/|\(node\.js)).*",
            ],
            0,
            &["comment"],
        )],
    ),
    e(
        "filename",
        &[pa(
            &[r"(\bat\s+(?!\s)|\()(?:[a-zA-Z]:)?[^():]+(?=:)"],
            LB,
            &["url"],
        )],
    ),
    e(
        "function",
        &[pi(
            &[r"(\bat\s+(?:new\s+)?)(?!\s)[_$a-zA-Z\xA0-\x{FFFF}<][.$\w\xA0-\x{FFFF}<>]*"],
            LB,
            &JSSTACKTRACE_STACK_FRAME_FUNCTION,
        )],
    ),
    e("punctuation", &[p(&[r"[()]"])]),
    e("keyword", &[p(&[r"\b(?:at|new)\b"])]),
    e(
        "alias",
        &[pa(
            &[r"\[(?:as\s+)?(?!\s)[_$a-zA-Z\xA0-\x{FFFF}][$\w\xA0-\x{FFFF}]*\]"],
            0,
            &["variable"],
        )],
    ),
    e(
        "line-number",
        &[pai(
            &[r":\d+(?::\d+)?\b"],
            0,
            &["number"],
            &JSSTACKTRACE_STACK_FRAME_LINE_NUMBER,
        )],
    ),
]);

pub(super) static JSSTACKTRACE_STACK_FRAME_FUNCTION: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r"\."])])]);

pub(super) static JSSTACKTRACE_STACK_FRAME_LINE_NUMBER: Grammar =
    Grammar::new(&[e("punctuation", &[p(&[r":"])])]);
