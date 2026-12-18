// Issue #120: Scoria read `====` as an empty highlight, where Obsidian keeps
// it as text. What Obsidian 1.15.1's reading view renders for runs of `=`
// (and `~`, the other doubled delimiter) next to real highlights, one note
// per case.
//
// Phases: fixtures | run   (node empty-highlight.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }

export const CASES = [
  'a ==== b', '====', '=====', 'x ====== y', 'a ==b== c', 'a ===b=== c', 'a == == c', '==a==',
  '==a ==== b==', '====a==', '==a====', '====a====', 'a ==== ==b==', '==a== ==== ==b==',
  '==a==== b', 'x ==a=====b== y', '==== ==a==', '==🔴====',
  'a ~~~~ b', '~~~~', 'a ~~b~~ c', '~~a ~~~~ b~~',
  // How the scan meets other inline syntax.
  '==a ==b== c==', '==a==b==', 'a==b==c', '==a `b==` c==', '==a [b==](x) c==', '==**a==**',
  '**==a**==', '==a\\==b==', '==a\nb==', '==a\n\nb==', '==a <span>b==</span> c==', '==[[x==y]]==',
  '`==a==`', '==a $x==y$ b==', '== a==', '==a ==', '==a== ==b==',
  // Two runs that are text alone, on one line.
  'a ==== b and x ====== y', 'a ==== b ====', 'a ==== b ==', 'a == b ====', 'a ===== b =====',
];

if (phase === 'fixtures') {
  fs.mkdirSync(path.join(VAULT, '.obsidian'), { recursive: true });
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
fs.writeFileSync(RESULTS, JSON.stringify({ emptyHighlight: { run: out } }, null, 1));
process.exit(0);
