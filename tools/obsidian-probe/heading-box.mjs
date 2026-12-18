// Issue #114, the part under it: a heading line's box in the editor. The bare
// `#` probe (heading-marker.mjs) showed Obsidian's heading line is 49.06 px in
// Live Preview and 33.06 px in Source mode against a 31.07 px line height, and
// the text box tells where the extra goes. For h1 to h6, the caret on the line
// and off it, in both modes: the line's rect, its computed padding, margin and
// line height, and the rect of its text.
//
// Phases: fixtures | run   (node heading-box.mjs <phase>)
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
all.headingBox = all.headingBox || {}; all.headingBox[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const NOTE = 'body above\n\n# One\nbody\n## Two\nbody\n### Three\nbody\n#### Four\nbody\n##### Five\nbody\n###### Six\nbody\n\nbody below\n';

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Box.md'), NOTE);
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
const ev = (b) => c.evaluate(b);
async function open(source) {
  await ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath('Box.md'));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: 'source', source: ${source} });
    await leaf.setViewState(st);
    leaf.view.editor.focus();
    await new Promise(r => setTimeout(r, 700));
    return true;`);
}
const measure = () => ev(`
  const cm = app.workspace.activeLeaf.view.editor.cm;
  return Array.from(cm.contentDOM.querySelectorAll('.cm-line')).map((l) => {
    const b = l.getBoundingClientRect(); const cs = getComputedStyle(l);
    const r = document.createRange(); r.selectNodeContents(l);
    const t = Array.from(r.getClientRects()).filter(x => x.width > 0 && x.height > 0)
      .reduce((a, x) => a ? { top: Math.min(a.top, x.top), bottom: Math.max(a.bottom, x.bottom) } : { top: x.top, bottom: x.bottom }, null);
    return { text: l.textContent, top: b.top, h: b.height,
      pt: cs.paddingTop, pb: cs.paddingBottom, mt: cs.marginTop, mb: cs.marginBottom, lh: cs.lineHeight, fs: cs.fontSize,
      textTop: t ? t.top - b.top : null, textBottom: t ? b.bottom - t.bottom : null, cls: l.className };
  });`);
for (const [mode, source] of [['live', false], ['source', true]]) {
  await open(source);
  for (const [name, line] of [['caret-off', 0], ['caret-on-h1', 2], ['caret-on-h3', 6]]) {
    await ev(`const e = app.workspace.activeLeaf.view.editor; e.setCursor({line:${line},ch:0}); await new Promise(r => setTimeout(r, 400)); return true;`);
    out.steps[`${mode}:${name}`] = { ok: true, lines: await measure() };
    save();
  }
}
save(); process.exit(0);
