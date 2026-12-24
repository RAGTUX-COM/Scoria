//! APL.
//!
//! Ported from Prism 1.29.0's `prism-apl.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static APL: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"(?m)(?:⍝|#[! ]).*$"])]),
    e("string", &[pf(&[r"'(?:[^'\r\n]|'')*'"], GR)]),
    e(
        "number",
        &[p(&[
            r"(?i)¯?(?:\d*\.?\b\d+(?:e[+¯]?\d+)?|¯|∞)(?:j¯?(?:(?:\d+(?:\.\d+)?|\.\d+)(?:e[+¯]?\d+)?|¯|",
            r"∞))?",
        ])],
    ),
    e("statement", &[p(&[r":[A-Z][a-z][A-Za-z]*\b"])]),
    e(
        "system-function",
        &[pa(&[r"(?i)⎕[A-Z]+"], 0, &["function"])],
    ),
    e("constant", &[p(&[r"[⍬⌾#⎕⍞]"])]),
    e(
        "function",
        &[p(&[
            r"[-+×÷⌈⌊∣|⍳⍸?*⍟○!⌹<≤=>≥≠≡≢∊⍷∪∩\~∨∧⍱⍲⍴,⍪⌽⊖⍉↑↓⊂⊃⊆⊇⌷⍋⍒⊤⊥⍕⍎⊣⊢⍁⍂≈⍯↗¤→]",
        ])],
    ),
    e(
        "monadic-operator",
        &[pa(&[r"[\\/⌿⍀¨⍨⌶\&∥]"], 0, &["operator"])],
    ),
    e(
        "dyadic-operator",
        &[pa(&[r"[.⍣⍠⍤∘⌸@⌺⍥]"], 0, &["operator"])],
    ),
    e("assignment", &[pa(&[r"←"], 0, &["keyword"])]),
    e("punctuation", &[p(&[r"[\[;\]()◇⋄]"])]),
    e("dfn", &[pa(&[r"[{}⍺⍵⍶⍹∇⍫:]"], 0, &["builtin"])]),
]);
