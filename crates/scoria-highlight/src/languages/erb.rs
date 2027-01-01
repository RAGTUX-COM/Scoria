//! ERB.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-ruby.js`, `prism-markup.js`,
//! `prism-markup-templating.js`, `prism-erb.js`, `prism-css.js`,
//! `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, pa, pai, Grammar, LB};

pub static ERB: Grammar = Grammar::new(&[
    e(
        "delimiter",
        &[pa(&[r"^(\s*)<%=?|%>(?=\s*$)"], LB, &["punctuation"])],
    ),
    e(
        "ruby",
        &[pai(
            &[r"\s*\S[\s\S]*"],
            0,
            &["language-ruby"],
            &super::ruby::RUBY,
        )],
    ),
]);
