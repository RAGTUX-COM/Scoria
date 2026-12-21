// Issue #122: once Obsidian opens a `==` highlight, it closes at the first
// valid `==` in the raw text, inside a code span, link text, a wikilink,
// math or after a backslash. These are the edges that decide how: what is
// cut, what comes first, and what is left of a construct the closer cut.
// One note per case, the reading view's paragraph HTML read back.
//
// Phases: fixtures | run   (node highlight-precedence.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }

const CASES = [
  // The issue's rows.
  '==a `b==` c==', '==a [b==](x) c==', '==[[x==y]]==', '==a $x==y$ b==', '==a\\==b==',
  // Constructs that close before the closer are kept.
  '==a `b` c==', '==a [b](x) c==', '==a [[x]] c==', '==a $x$ c==', '==a \\* c==',
  // What is left after the closer cut a construct.
  '==a `b==` c `d`', '==a `b==` c` d`', '==a [b==](x) [c](y)', '==a $b==$ c$ d$',
  // Opened before the highlight: the construct wins.
  '`a ==b` c==', '[a ==b](x) c==', '[[a ==b]] c==', '$a ==b$ c==', '[a ==b](x==) c',
  // Emphasis.
  '**==a** `b==`', '==a **b== c**', '*==a* b==', '==a *b== c*',
  // Other inline syntax across the closer.
  '==a <http://x.y/b==c> d==', '==a http://x.y/b==c d==', '==a https://x.y/b== c',
  '==a <span>b==</span> c', '==a %%b==%% c', '==a ^[b==] c', '==a #ta==g c', '==a #tag== c',
  '==a &amp;b==', '==a &#61;= b', '==a ![[x==y.png]] c', '==a ![b==](x.png) c',
  // A second highlight after the first.
  '==a `b==` ==c==', '==a `b==` c== d==',
];

if (phase === 'fixtures') {
  fs.mkdirSync(path.join(VAULT, '.obsidian'), { recursive: true });
  fs.writeFileSync(path.join(VAULT, '.obsidian/app.json'), '{}');
  CASES.forEach((t, i) => fs.writeFileSync(path.join(VAULT, `c${i}.md`), t + '\n'));
  process.exit(0);
}
const c = await connect();
const out = { startedAt: new Date().toISOString(), userAgent: await c.evaluate('return navigator.userAgent'), cases: {} };
for (const [i, t] of CASES.entries()) {
  out.cases[t] = await c.evaluate(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath('c${i}.md'));
    const st = leaf.getViewState(); st.state = Object.assign({}, st.state, { mode: 'preview' });
    await leaf.setViewState(st); await new Promise(r => setTimeout(r, 500));
    const ps = [...leaf.view.containerEl.querySelectorAll('.markdown-preview-sizer .el-p p')];
    return ps.length ? ps.map(p => p.innerHTML).join('</p><p>') : null;`);
}
fs.writeFileSync(RESULTS, JSON.stringify({ highlightPrecedence: { run: out } }, null, 1));
process.exit(0);
