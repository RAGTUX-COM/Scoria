//! TAP.
//!
//! Ported from Prism 1.29.0's `prism-yaml.js` and `prism-tap.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pai, pf, Grammar, GR, LB};

pub static TAP: Grammar = Grammar::new(&[
    e("fail", &[p(&[r"not ok[^#{\n\r]*"])]),
    e("pass", &[p(&[r"ok[^#{\n\r]*"])]),
    e("pragma", &[p(&[r"pragma [+-][a-z]+"])]),
    e("bailout", &[p(&[r"(?i)bail out!.*"])]),
    e("version", &[p(&[r"(?i)TAP version \d+"])]),
    e("plan", &[p(&[r"\b\d+\.\.\d+(?: +#.*)?"])]),
    e("subtest", &[pf(&[r"# Subtest(?:: .*)?"], GR)]),
    e("punctuation", &[p(&[r"[{}]"])]),
    e("directive", &[p(&[r"#.*"])]),
    e(
        "yamlish",
        &[pai(
            &[r"(?m)(^[ \t]*)---[\s\S]*?[\r\n][ \t]*\.\.\.$"],
            LB,
            &["language-yaml"],
            &super::data::YAML,
        )],
    ),
]);
