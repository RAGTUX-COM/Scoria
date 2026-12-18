// Issue #114: in Live Preview, typing a single `#` at the start of an empty
// line grows that line to heading size at once, before any space, and pushes
// the line below down. What does Obsidian do with the same keys?
//
// One note per case, seeded through the vault. The caret goes to the start of
// line 0 and the keys are typed for real (Input.dispatchKeyEvent). After each
// key: line 0's classes, height and computed font size, and the top of line 1
// (the "Reference line below"). Then the caret moves to the end of line 1, and
// the same is read again with line 0 no longer active. Source mode is the
// control.
//
// Phases: fixtures | run   (node heading-shift.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.headingShift = all.headingShift || {};
const out = { startedAt: new Date().toISOString(), steps: {} };
all.headingShift[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

// [name, keys typed at the start of the empty line 0]
const CASES = [
  ['hash', ['#']],
  ['hash-space-text', ['#', ' ', 'H']],
  ['hash-hash', ['#', '#']],
  ['hash-hash-space', ['#', '#', ' ']],
  ['hash-letter', ['#', 'a']],
  ['plain', ['a']],
];
const SEED = '\nReference line below\n';

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  for (const mode of ['live', 'source']) for (const [name] of CASES) fs.writeFileSync(vp(`${mode}-${name}.md`), SEED);
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
out.userAgent = await c.evaluate('return navigator.userAgent');

await c.evaluate(`
window.__h = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  async open(file, mode) {
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath(file));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: 'source', source: mode === 'source' });
    await leaf.setViewState(st);
    await this.sleep(600);
    this.leaf = leaf;
    const e = leaf.view.editor; e.focus(); e.setCursor({ line: 0, ch: 0 });
    await this.sleep(300);
    return { mode: leaf.view.getMode(), source: !!leaf.view.getState().source };
  },
  read() {
    const cm = this.leaf.view.editor.cm;
    const doc = cm.state.doc;
    const lineEl = (n) => { const d = cm.domAtPos(doc.line(n + 1).from).node; return (d.nodeType === 1 ? d : d.parentElement).closest('.cm-line'); };
    const l0 = lineEl(0), l1 = lineEl(1);
    const r0 = l0.getBoundingClientRect(), r1 = l1.getBoundingClientRect();
    const cs = getComputedStyle(l0);
    return {
      text0: doc.line(1).text,
      cursor: this.leaf.view.editor.getCursor(),
      class0: l0.className,
      height0: Math.round(r0.height * 100) / 100,
      fontSize0: cs.fontSize,
      lineHeight0: cs.lineHeight,
      html0: l0.innerHTML.slice(0, 300),
      top1: Math.round((r1.top - r0.top) * 100) / 100,
    };
  },
};`);

for (const mode of ['live', 'source']) {
  for (const [name, keys] of CASES) {
    const file = `${mode}-${name}.md`;
    const r = { file, keys, after: [] };
    try {
      r.opened = await c.evaluate(`return __h.open(${JSON.stringify(file)}, ${JSON.stringify(mode)})`);
      r.before = await c.evaluate('return __h.read()');
      for (const k of keys) {
        await c.typeChar(k);
        await sleep(350);
        r.after.push({ key: k, ...(await c.evaluate('return __h.read()')) });
      }
      // Caret away from line 0: to the end of line 1.
      await c.evaluate(`const e = __h.leaf.view.editor; e.setCursor({ line: 1, ch: e.getLine(1).length });`);
      await sleep(400);
      r.caretAway = await c.evaluate('return __h.read()');
      r.ok = true;
    } catch (e) { r.ok = false; r.error = String(e && e.stack ? e.stack : e); }
    out.steps[file] = r;
    save();
  }
}
out.finishedAt = new Date().toISOString();
save();
process.exit(0);
