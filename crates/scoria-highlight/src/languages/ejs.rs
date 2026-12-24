//! EJS (`eta`).
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-javascript.js`, `prism-markup.js`,
//! `prism-markup-templating.js`, `prism-ejs.js`, `prism-css.js`,
//! `prism-actionscript.js`, `prism-javadoclike.js`, `prism-jsdoc.js`,
//! `prism-js-extras.js` and `prism-js-templates.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pi, Grammar};

pub static EJS: Grammar = Grammar::new(&[
    e(
        "delimiter",
        &[pa(&[r"^<%[-_=]?|[-_]?%>$"], 0, &["punctuation"])],
    ),
    e("comment", &[p(&[r"^#[\s\S]*"])]),
    e(
        "language-javascript",
        &[pi(&[r"[\s\S]+"], 0, &super::javascript::JAVASCRIPT)],
    ),
]);
