//! Nand To Tetris HDL.
//!
//! Ported from Prism 1.29.0's `prism-nand2tetris-hdl.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, Grammar};

pub static NAND2TETRIS_HDL: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"//.*|/\*[\s\S]*?(?:\*/|$)"])]),
    e(
        "keyword",
        &[p(&[r"\b(?:BUILTIN|CHIP|CLOCKED|IN|OUT|PARTS)\b"])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e("function", &[p(&[r"\b[A-Za-z][A-Za-z0-9]*(?=\()"])]),
    e("number", &[p(&[r"\b\d+\b"])]),
    e("operator", &[p(&[r"=|\.\."])]),
    e("punctuation", &[p(&[r"[{}\[\];(),:]"])]),
]);
