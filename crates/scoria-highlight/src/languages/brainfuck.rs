//! Brainfuck.
//!
//! Ported from Prism 1.29.0's `prism-brainfuck.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, Grammar};

pub static BRAINFUCK: Grammar = Grammar::new(&[
    e("pointer", &[pa(&[r"<|>"], 0, &["keyword"])]),
    e("increment", &[pa(&[r"\+"], 0, &["inserted"])]),
    e("decrement", &[pa(&[r"-"], 0, &["deleted"])]),
    e("branching", &[pa(&[r"\[|\]"], 0, &["important"])]),
    e("operator", &[p(&[r"[.,]"])]),
    e("comment", &[p(&[r"\S+"])]),
]);
