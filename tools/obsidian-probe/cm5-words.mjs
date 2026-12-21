// The probe PR #111's review asked for: every name and alias of CodeMirror 5's
// `mode/meta.js` (cm5-mode-names.json) that the earlier runs did not cover,
// one ```word fence each, and the Live Preview flair text read in document
// order. The 2026-12-15 run's 206 results all fit "the word lowercased,
// against a mode's name or alias" (findModeByName); this checks it on the
// words nobody had tried, including the names that hold spaces.
//
// Phases: fixtures | run   (node cm5-words.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { connect } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const readJson = (rel) => JSON.parse(fs.readFileSync(path.join(here, rel), 'utf8'));
const earlier = new Set([
  ...Object.keys(readJson('results/2026-12-15-code-flair-names.json').flairs),
  ...Object.keys(readJson('results/2026-12-18-flair-words.json').flairWords.run.steps.flairs.flairs).map((w) => w.toLowerCase()),
]);
const WORDS = [];
for (const e of readJson('cm5-mode-names.json').entries) {
  for (const w of [e.name.toLowerCase(), ...e.alias]) if (!earlier.has(w) && !WORDS.includes(w)) WORDS.push(w);
}

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.cm5Words = all.cm5Words || {}; all.cm5Words[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Words.md'), 'Top.\n\n' + WORDS.map((w) => '```' + w + '\nbody\n```\n').join('\n'));
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
const flairs = await c.evaluate(`
  const leaf = app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Words.md'));
  app.workspace.setActiveLeaf(leaf, { focus: true });
  const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: 'source', source: false });
  await leaf.setViewState(st);
  const e = leaf.view.editor; e.focus(); e.setCursor({ line: 0, ch: 0 });
  await new Promise(r => setTimeout(r, 900));
  const seen = new Map();
  const sc = leaf.view.containerEl.querySelector('.cm-scroller');
  for (let y = 0; y <= sc.scrollHeight; y += 150) {
    sc.scrollTop = y; await new Promise(r => setTimeout(r, 120));
    for (const f of sc.querySelectorAll('.code-block-flair')) {
      const pos = leaf.view.editor.cm.posAtDOM(f.closest('.cm-line'));
      seen.set(pos, f.textContent);
    }
  }
  const text = e.getValue();
  return [...seen.entries()].sort((a, b) => a[0] - b[0]).map(([pos, t]) => {
    const l = text.slice(pos, text.indexOf('\\n', pos)); return [l.replace(/^\`\`\`/, ''), t];
  });`);
out.steps.flairs = { ok: true, flairs: Object.fromEntries(flairs), count: flairs.length, expected: WORDS.length };
save(); process.exit(0);
