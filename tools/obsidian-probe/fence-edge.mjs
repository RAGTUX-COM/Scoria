// Review of Scoria PR #110: where a Down/Up step into a hidden fence line
// lands, as a function of the goal x and the font size. The line above the
// block is a run of narrow `i`s so that one column is only a few pixels and
// the switch from "start of the fence" to "end of it" is found to within one.
//
// Phases: fixtures | run   (node fence-edge.mjs <phase>)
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
all.fenceEdge = all.fenceEdge || {}; all.fenceEdge[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const I = 'i'.repeat(60);

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Edge.md'), `${I}\n\`\`\`js\nlet x = 1;\n\`\`\`\n${I}\n`);
  fs.writeFileSync(vp('Edge Long.md'), `${I}\n\`\`\`javascript-with-a-long-info-string\nlet x = 1;\n\`\`\`\n${I}\n`);
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
const ev = (b) => c.evaluate(b);
async function open(file) {
  return ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(file)}));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: 'source', source: false });
    await leaf.setViewState(st);
    await new Promise(r => setTimeout(r, 800));
    return app.workspace.activeLeaf.view.file.path;`);
}
const cursor = () => ev(`return app.workspace.activeLeaf.view.editor.getCursor();`);
const setCursor = (l, ch) => ev(`const e = app.workspace.activeLeaf.view.editor; e.focus(); e.setCursor({line:${l},ch:${ch}}); await new Promise(r=>setTimeout(r,200)); return true;`);
// The caret's x from the left edge of the line's text, and the widths that
// might matter: the line, the flair, the base font size in effect.
const geometry = (line, ch) => ev(`
  const v = app.workspace.activeLeaf.view; const cm = v.editor.cm;
  const pos = v.editor.posToOffset({line:${line},ch:${ch}});
  const co = cm.coordsAtPos(pos); const l = cm.contentDOM.querySelectorAll('.cm-line')[${line}].getBoundingClientRect();
  return { x: co ? Math.round((co.left - l.left) * 100) / 100 : null };`);
async function step(name, fn) {
  try { out.steps[name] = { ok: true, ...(await fn()) }; }
  catch (e) { out.steps[name] = { ok: false, error: String(e && e.stack || e) }; }
  save();
}

for (const file of ['Edge.md', 'Edge Long.md']) {
  for (const size of (file === 'Edge.md' ? [12, 16, 20, 28] : [16])) {
    await step(`${file}@${size}`, async () => {
      // The setting (`baseFontSize` with `baseFontSizeAction`) did not move the
      // editor in this profile, so the variable it feeds is set directly.
      await ev(`document.body.style.setProperty('--font-text-size', '${size}px'); await new Promise(r => setTimeout(r, 600)); return true;`);
      await open(file);
      await ev(`app.workspace.activeLeaf.view.editor.cm.requestMeasure(); await new Promise(r => setTimeout(r, 400)); return true;`);
      const env = await ev(`
        const cm = app.workspace.activeLeaf.view.editor.cm;
        const cs = getComputedStyle(cm.contentDOM);
        return { fontSize: cs.fontSize, fontFamily: cs.fontFamily, charW: cm.defaultCharacterWidth, lineH: cm.defaultLineHeight,
                 font: getComputedStyle(document.body).getPropertyValue('--font-text-size') };`);
      const down = [], up = [];
      for (let ch = 0; ch <= 40; ch += 1) {
        await setCursor(0, ch);
        const g = await geometry(0, ch);
        await c.pressKey('ArrowDown'); await sleep(150);
        const p = await cursor();
        down.push([ch, g.x, p.line, p.ch]);
      }
      for (let ch = 0; ch <= 40; ch += 1) {
        await setCursor(4, ch);
        const g = await geometry(4, ch);
        await c.pressKey('ArrowUp'); await sleep(150);
        const p = await cursor();
        up.push([ch, g.x, p.line, p.ch]);
      }
      // The switch: the first column whose landing is not the start.
      const sw = (rows) => { const r = rows.find((x) => x[3] > 0); return r ? { firstAtEnd: r[0], x: r[1], lastAtStart: rows[rows.indexOf(r) - 1] } : null; };
      return { env, downSwitch: sw(down), upSwitch: sw(up), down, up };
    });
  }
}
save(); process.exit(0);
