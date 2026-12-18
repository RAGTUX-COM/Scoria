// Follow-up to PR #111: the flair of the fence words the 2026-12-15 run left
// out. `sh-session` and `shellsession` are aliases of `shell-session` in
// scoria-highlight and were not in it; and every word of that run was
// lowercase, so the case of a word was never observed. One fence per word,
// the flair text read in document order in Live Preview.
//
// Phases: fixtures | run   (node flair-words.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const WORDS = [
  'sh-session', 'shellsession', 'shell-session',
  'YAML', 'Yaml', 'JS', 'Js', 'JavaScript', 'Python', 'PYTHON', 'JSON',
  'dockerFile', 'DOCKERFILE', 'Bash', 'BASH', 'Kt', 'KT', 'C++', 'CPP', 'Cpp', 'C#', 'CSharp',
];

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.flairWords = all.flairWords || {}; all.flairWords[phase] = out;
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
  for (let y = 0; y <= sc.scrollHeight; y += 200) {
    sc.scrollTop = y; await new Promise(r => setTimeout(r, 120));
    for (const f of sc.querySelectorAll('.code-block-flair')) {
      const line = f.closest('.cm-line');
      const pos = leaf.view.editor.cm.posAtDOM(line);
      seen.set(pos, f.textContent);
    }
  }
  const text = e.getValue();
  const rows = [...seen.entries()].sort((a, b) => a[0] - b[0]).map(([pos, t]) => {
    const l = text.slice(pos, text.indexOf('\\n', pos)); return [l.replace(/^\`\`\`/, ''), t];
  });
  return rows;`);
out.steps.flairs = { ok: true, flairs: Object.fromEntries(flairs), count: flairs.length, expected: WORDS.length };
save(); process.exit(0);
