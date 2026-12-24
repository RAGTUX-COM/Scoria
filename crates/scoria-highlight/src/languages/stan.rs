//! Stan.
//!
//! Ported from Prism 1.29.0's `prism-stan.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static STAN: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"//.*|/\*[\s\S]*?\*/|#(?!include).*"])]),
    e("string", &[pf(&[r#""[\x20\x21\x23-\x5B\x5D-\x7E]*""#], GR)]),
    e(
        "directive",
        &[pa(&[r"(?m)^([ \t]*)#include\b.*"], LB, &["property"])],
    ),
    e(
        "function-arg",
        &[pa(
            &[
                r"(\b(?:algebra_solver|algebra_solver_newton|integrate_1d|integrate_ode|integrate_ode_bdf|",
                r"integrate_ode_rk45|map_rect|ode_(?:adams|bdf|ckrk|rk45)(?:_tol)?|ode_adjoint_tol_ctl|",
                r"reduce_sum|reduce_sum_static)\b\s*\(\s*)[a-zA-Z]\w*",
            ],
            LB,
            &["function"],
        )],
    ),
    e(
        "constraint",
        &[pi(
            &[r"(\b(?:int|matrix|real|row_vector|vector)\s*)<[^<>]*>"],
            LB,
            &STAN_CONSTRAINT,
        )],
    ),
    e(
        "keyword",
        &[
            pa(
                &[
                    r"\bdata(?=\s*\{)|\b(?:functions|generated|model|parameters|quantities|transformed)\b",
                ],
                0,
                &["program-block"],
            ),
            p(&[
                r"\b(?:array|break|cholesky_factor_corr|cholesky_factor_cov|complex|continue|corr_matrix|",
                r"cov_matrix|data|else|for|if|in|increment_log_prob|int|matrix|ordered|positive_ordered|",
                r"print|real|reject|return|row_vector|simplex|target|unit_vector|vector|void|while)\b",
            ]),
            p(&[
                r"\b(?:algebra_solver|algebra_solver_newton|integrate_1d|integrate_ode|integrate_ode_bdf|",
                r"integrate_ode_rk45|map_rect|ode_(?:adams|bdf|ckrk|rk45)(?:_tol)?|ode_adjoint_tol_ctl|",
                r"reduce_sum|reduce_sum_static)\b",
            ]),
        ],
    ),
    e("function", &[p(&[r"(?i)\b[a-z]\w*(?=\s*\()"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b\d+(?:_\d+)*(?:\.(?:\d+(?:_\d+)*)?)?|",
            r"\B\.\d+(?:_\d+)*)(?:E[+-]?\d+(?:_\d+)*)?i?(?!\w)",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
    e(
        "operator",
        &[p(&[r"<-|\.[*/]=?|\|\|?|&&|[!=<>+\-*/]=?|['^%\~?:]"])],
    ),
    e("punctuation", &[p(&[r"[()\[\]{},;]"])]),
]);

pub(super) static STAN_CONSTRAINT: Grammar = Grammar::new(&[
    e(
        "expression",
        &[pi(
            &[r"(=\s*)\S(?:\S|\s+(?!\s))*?(?=\s*(?:>$|,\s*\w+\s*=))"],
            LB,
            &STAN,
        )],
    ),
    e("property", &[p(&[r"(?i)\b[a-z]\w*(?=\s*=)"])]),
    e("operator", &[p(&[r"="])]),
    e("punctuation", &[p(&[r"^<|>$|,"])]),
]);
