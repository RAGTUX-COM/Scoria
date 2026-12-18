// Issue #114: typing a single `#` on an empty line. Does Obsidian's Live
// Preview size the line as a heading before a space follows, and does the
// line below move? Measured with a real key press (CDP Input) on a note whose
// second line is a reference, in Live Preview and in Source mode as the control.
//
// Phases: fixtures | run   (node heading-marker.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.headingMarker = all.headingMarker || {}; all.headingMarker[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Marker.md'), '\nReference line below\n\nthird\n');
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
const ev = (b) => c.evaluate(b);
async function open(mode) {
  await ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath('Marker.md'));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: 'source', source: ${mode === 'source'} });
    await leaf.setViewState(st);
    const e = leaf.view.editor; e.setValue('\\nReference line below\\n\\nthird\\n'); e.focus(); e.setCursor({line:0,ch:0});
    await new Promise(r => setTimeout(r, 700));
    return true;`);
}
const lines = () => ev(`
  const cm = app.workspace.activeLeaf.view.editor.cm;
  return Array.from(cm.contentDOM.querySelectorAll('.cm-line')).map((l) => {
    const b = l.getBoundingClientRect(); const cs = getComputedStyle(l);
    return { text: l.textContent, top: Math.round(b.top * 100) / 100, h: Math.round(b.height * 100) / 100, cls: l.className, fs: cs.fontSize };
  });`);
async function typeAndMeasure(mode, keys) {
  await open(mode);
  const trace = [{ typed: '', lines: await lines() }];
  let typed = '';
  for (const k of keys) {
    await c.typeChar(k); typed += k; await sleep(350);
    trace.push({ typed, lines: await lines() });
  }
  return trace;
}
for (const mode of ['live', 'source']) {
  for (const keys of [['#'], ['#', ' '], ['#', '#'], ['#', ' ', 'a']]) {
    const name = `${mode}:${keys.join('')}`;
    try { out.steps[name] = { ok: true, trace: await typeAndMeasure(mode, keys) }; }
    catch (e) { out.steps[name] = { ok: false, error: String(e) }; }
    save();
  }
}
save(); process.exit(0);
