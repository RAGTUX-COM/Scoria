//! Embedded Lua templating.
//!
//! Ported from Prism 1.29.0's `prism-lua.js`, `prism-markup.js`, `prism-markup-templating.js`,
//! `prism-etlua.js`, `prism-css.js`, `prism-javascript.js` and
//! `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, pa, pi, Grammar};

pub static ETLUA: Grammar = Grammar::new(&[
    e(
        "delimiter",
        &[pa(&[r"^<%[-=]?|-?%>$"], 0, &["punctuation"])],
    ),
    e("language-lua", &[pi(&[r"[\s\S]+"], 0, &super::lua::LUA)]),
]);
