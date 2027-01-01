//! PARI/GP.
//!
//! Ported from Prism 1.29.0's `prism-parigp.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR, LB};

pub static PARIGP: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"/\*[\s\S]*?\*/|\\\\.*"])]),
    e("string", &[pf(&[r#""(?:[^"\\\r\n]|\\.)*""#], GR)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:b *r *e *a *k *p *o *i *n *t|b *r *e *a *k|d *b *g *_ *d *o *w *n|d *b *g *_ *e *r *r|",
            r"d *b *g *_ *u *p|d *b *g *_ *x|f *o *r *c *o *m *p *o *s *i *t *e|f *o *r *d *i *v|",
            r"f *o *r *e *l *l|f *o *r *p *a *r *t|f *o *r *p *r *i *m *e|f *o *r *s *t *e *p|",
            r"f *o *r *s *u *b *g *r *o *u *p|f *o *r *v *e *c|f *o *r|i *f *e *r *r|i *f|l *o *c *a *l|",
            r"m *y|n *e *x *t|r *e *t *u *r *n|u *n *t *i *l|w *h *i *l *e)\b",
        ])],
    ),
    e("function", &[p(&[r"\b\w(?:[\w ]*\w)?(?= *\()"])]),
    e(
        "number",
        &[pf(
            &[
                r"(?i)((?:\. *\. *)?)(?:\b\d(?: *\d)*(?: *(?!\. *\.)\.(?: *\d)*)?|",
                r"\. *\d(?: *\d)*)(?: *e *(?:[+-] *)?\d(?: *\d)*)?",
            ],
            LB,
        )],
    ),
    e(
        "operator",
        &[p(&[
            r"\. *\.|[*/!](?: *=)?|%(?: *=|(?: *#)?(?: *')*)?|\+(?: *[+=])?|-(?: *[-=>])?|<(?: *>|",
            r"(?: *<)?(?: *=)?)?|>(?: *>)?(?: *=)?|=(?: *=){0,2}|\\(?: */)?(?: *=)?|&(?: *&)?|\| *\||",
            r"['#\~^]",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[\]{}().,:;|]"])]),
]);
