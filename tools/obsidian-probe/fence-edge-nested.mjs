// Review of Scoria PR #110, second question: fence-edge.mjs measured the goal x
// of a Down/Up step into a hidden fence only at top level. For a fence in a
// quote or a list item, is the ~16 px switch counted from the line's left
// edge (the `.cm-line` box, padding included), from the content edge the
// caret line shares, or from the fence's column? The caret line is a run of
// narrow `i`s at top level, so goal x is absolute from the content's left,
// and the target line's own box and padding are recorded beside it.
//
// Phases: fixtures | run   (node fence-edge-nested.mjs <phase>)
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
all.fenceEdgeNested = all.fenceEdgeNested || {}; all.fenceEdgeNested[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const I = 'i'.repeat(60);

// file, text, down: [caret line, fence line], up: [caret line, fence line]
const CASES = {
  'Plain.md': { text: `${I}\n\`\`\`js\nlet x = 1;\n\`\`\`\n${I}\n`, down: [0, 1], up: [4, 3] },
  'Quote.md': { text: `${I}\n> \`\`\`js\n> let x = 1;\n> \`\`\`\n${I}\n`, down: [0, 1], up: [4, 3] },
  'Quote2.md': { text: `${I}\n> > \`\`\`js\n> > let x = 1;\n> > \`\`\`\n${I}\n`, down: [0, 1], up: [4, 3] },
  // A blank line before the quote, to rule out the fixture: the box is what matters.
  'QuoteBlank.md': { text: `${I}\n\n> \`\`\`js\n> let x = 1;\n> \`\`\`\n\n${I}\n`, down: [0, 2], up: null },
  'List.md': { text: `${I}\n- \`\`\`js\n  let x = 1;\n  \`\`\`\n${I}\n`, down: [0, 1], up: [4, 3] },
  'List2.md': { text: `${I}\n- a\n  - \`\`\`js\n    let x = 1;\n    \`\`\`\n${I}\n`, down: null, up: [5, 4] },
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  for (const [f, c] of Object.entries(CASES)) fs.writeFileSync(vp(f), c.text);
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
// Caret x from the content's left edge (absolute: the same origin for every file).
const caretX = (line, ch) => ev(`
  const v = app.workspace.activeLeaf.view; const cm = v.editor.cm;
  const co = cm.coordsAtPos(v.editor.posToOffset({line:${line},ch:${ch}}));
  return co ? Math.round((co.left - cm.contentDOM.getBoundingClientRect().left) * 100) / 100 : null;`);
// The target line's box: left edge from the content, padding and indent, and
// the left of its first text node (what is drawn at the line's start).
const box = (line) => ev(`
  const cm = app.workspace.activeLeaf.view.editor.cm;
  const el = cm.contentDOM.querySelectorAll('.cm-line')[${line}];
  const r = el.getBoundingClientRect(); const cs = getComputedStyle(el);
  return { left: Math.round((r.left - cm.contentDOM.getBoundingClientRect().left) * 100) / 100,
    paddingLeft: cs.paddingLeft, textIndent: cs.textIndent, marginLeft: cs.marginLeft,
    cls: el.className, text: el.textContent };`);
async function step(name, fn) {
  try { out.steps[name] = { ok: true, ...(await fn()) }; }
  catch (e) { out.steps[name] = { ok: false, error: String(e && e.stack || e) }; }
  save();
}

for (const [file, cs] of Object.entries(CASES)) {
  await step(file, async () => {
    await ev(`document.body.style.setProperty('--font-text-size', '16px'); await new Promise(r => setTimeout(r, 600)); return true;`);
    await open(file);
    await ev(`app.workspace.activeLeaf.view.editor.cm.requestMeasure(); await new Promise(r => setTimeout(r, 400)); return true;`);
    const lines = cs.text.split('\n');
    const res = { boxes: {} };
    for (const dir of ['down', 'up']) {
      if (!cs[dir]) continue;
      const [from, to] = cs[dir];
      // Park the caret away so the fence line is hidden, then read its box.
      await setCursor(from, 0);
      res.boxes[`${dir}:${to}`] = await box(to);
      const rows = [];
      for (let ch = 0; ch <= 40; ch += 1) {
        await setCursor(from, ch);
        const x = await caretX(from, ch);
        await c.pressKey(dir === 'down' ? 'ArrowDown' : 'ArrowUp'); await sleep(150);
        const p = await cursor();
        rows.push([ch, x, p.line, p.ch]);
      }
      const len = lines[to].length;
      const first = rows.find((r) => r[3] >= len);
      res[dir] = { fenceLine: lines[to], lineLen: len, fenceStartCh: lines[to].indexOf('`'),
        firstAtEnd: first ? { ch: first[0], x: first[1] } : null,
        lastAtStart: first ? rows[rows.indexOf(first) - 1] : null, rows };
    }
    return res;
  });
}
save(); process.exit(0);
