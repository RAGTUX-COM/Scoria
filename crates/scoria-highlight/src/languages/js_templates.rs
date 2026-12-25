//! What the `js-templates` hook works with, read off Prism 1.29.0's
//! `prism-js-templates.js` by `tools/prism-port/port.js`; re-run it rather
//! than editing this file. `crate::hooks` runs the hook.

use crate::grammar::{e, pa, pf, Grammar, LB};

/// The names a block may ask for that run the hook, sorted. Keyed on the
/// name, as Prism keys it.
pub static LANGUAGES: &[&str] = &["javascript", "js", "jsx", "ts", "tsx", "typescript"];

/// The alias of the `interpolation` token the hook puts back.
pub static INTERPOLATION_ALIAS: &[&str] = &[];

/// What finds the `${…}`s in a tagged template's body: JavaScript's
/// interpolation pattern, with its lookbehind and nothing inside.
pub static FIND_INTERPOLATION: Grammar = Grammar::new(&[e(
    "interpolation",
    &[pf(
        &[r"((?:^|[^\\])(?:\\{2})*)\$\{(?:[^{}]|\{(?:[^{}]|\{[^}]*\})*\})+\}"],
        LB,
    )],
)]);

/// What splits one `${…}` into its punctuation and the expression
/// between, which is JavaScript.
pub static SPLIT_INTERPOLATION: Grammar = Grammar::new(&[e(
    "interpolation-punctuation",
    &[pa(&[r"^\$\{|\}$"], 0, &["punctuation"])],
)]);
