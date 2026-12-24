//! PureBasic (`pbfasm`).
//!
//! Ported from Prism 1.29.0's `prism-clike.js` and `prism-purebasic.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, Grammar, GR, LB};

pub static PUREBASIC: Grammar = Grammar::new(&[
    e("comment", &[p(&[r";.*"])]),
    e(
        "string",
        &[pf(
            &[r#"(["'])(?:\\(?:\r\n|[\s\S])|(?!\1)[^\\\r\n])*\1"#],
            GR,
        )],
    ),
    e("tag", &[p(&[r"#\w+\$?"])]),
    e(
        "asm",
        &[pai(&[r"(?m)(^[\t ]*)!.*"], LB, &["tag"], &PUREBASIC_ASM)],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:align|and|as|break|calldebugger|case|compilercase|compilerdefault|compilerelse|",
            r"compilerelseif|compilerendif|compilerendselect|compilererror|compilerif|compilerselect|",
            r"continue|data|datasection|debug|debuglevel|declare|declarec|declarecdll|declaredll|",
            r"declaremodule|default|define|dim|disableasm|disabledebugger|disableexplicit|else|elseif|",
            r"enableasm|enabledebugger|enableexplicit|end|enddatasection|enddeclaremodule|endenumeration|",
            r"endif|endimport|endinterface|endmacro|endmodule|endprocedure|endselect|endstructure|",
            r"endstructureunion|endwith|enumeration|extends|fakereturn|for|foreach|forever|global|gosub|",
            r"goto|if|import|importc|includebinary|includefile|includepath|interface|macro|module|",
            r"newlist|newmap|next|not|or|procedure|procedurec|procedurecdll|proceduredll|procedurereturn|",
            r"protected|prototype|prototypec|read|redim|repeat|restore|return|runtime|select|shared|",
            r"static|step|structure|structureunion|swap|threaded|to|until|wend|while|with|xincludefile|",
            r"xor)\b",
        ])],
    ),
    e("function", &[p(&[r"\b\w+(?:\.\w+)?\s*(?=\()"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\$[\da-f]+|\b-?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"(?:@\*?|\?|\*)\w+\$?|-[>-]?|\+\+?|!=?|<<?=?|>>?=?|==?|&&?|\|?\||[\~^%?*/@]",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);

pub(super) static PUREBASIC_ASM: Grammar = Grammar::new(&[
    e("comment", &[p(&[r";.*"])]),
    e(
        "string",
        &[pf(&[r#"(["'`])(?:\\.|(?!\1)[^\\\r\n])*\1"#], GR)],
    ),
    e(
        "label-reference-anonymous",
        &[pa(&[r"(?i)(!\s*j[a-z]+\s+)@[fb]"], LB, &["fasm-label"])],
    ),
    e(
        "label-reference-addressed",
        &[pa(
            &[r"(?i)(!\s*j[a-z]+\s+)[A-Z._?$@][\w.?$@\~#]*"],
            LB,
            &["fasm-label"],
        )],
    ),
    e(
        "keyword",
        &[
            p(&[r"(?i)\b(?:extern|global)\b[^;\r\n]*"]),
            p(&[r"\b(?:CPU|DEFAULT|FLOAT)\b.*"]),
        ],
    ),
    e(
        "function",
        &[pf(&[r"(?im)^([\t ]*!\s*)[\da-z]+(?=\s|$)"], LB)],
    ),
    e(
        "function-inline",
        &[pa(&[r"(?i)(:\s*)[\da-z]+(?=\s)"], LB, &["function"])],
    ),
    e(
        "label",
        &[pa(
            &[r"(?m)^([\t ]*!\s*)[A-Za-z._?$@][\w.?$@\~#]*(?=:)"],
            LB,
            &["fasm-label"],
        )],
    ),
    e(
        "register",
        &[p(&[
            r"(?i)\b(?:st\d|[xyz]mm\d\d?|[cdt]r\d|r\d\d?[bwd]?|[er]?[abcd]x|[abcd][hl]|[er]?(?:bp|di|si|",
            r"sp)|[cdefgs]s|mm\d+)\b",
        ])],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b|-|(?=\$))(?:0[hx](?:[\da-f]*\.)?[\da-f]+(?:p[+-]?\d+)?|\d[\da-f]+[hx]|",
            r"\$\d[\da-f]*|0[oq][0-7]+|[0-7]+[oq]|0[by][01]+|[01]+[by]|0[dt]\d+|(?:\d+(?:\.\d+)?|",
            r"\.\d+)(?:\.?e[+-]?\d+)?[dt]?)\b",
        ])],
    ),
    e("operator", &[p(&[r"[\[\]*+\-/%<>=\&|$!,.:]"])]),
]);
