// The characters flair-tokens.mjs did not try, so the first-token rule has an
// observation for every one. After `js`: each printable ASCII character not
// yet tried, then a spread of non-ASCII ones (accented and other-script
// letters, a digit and a letter of other scripts, the no-break and the
// ideographic space, a zero-width space, an emoji, a combining mark). Then each
// of them before `js`, to see which can start a token. A backtick cannot be in
// a backtick fence's info string, so that one goes in a tilde fence.
//
// Phases: fixtures | run   (node flair-chars.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const tried = new Set('js{1},:=()[]-_/;+#@!"\\.'.split('').concat([' ', '\t']));
const ascii = [];
for (let code = 0x21; code <= 0x7e; code++) {
  const ch = String.fromCharCode(code);
  if (!/[A-Za-z0-9]/.test(ch) && !tried.has(ch)) ascii.push(ch);
}
const other = ['\u00e9', '\u00df', '\u0153', '\u03b1', '\u0436', '\u05d0', '\u0627', '\u4e2d', '\u3042', '\ud55c',
  '\u0663', '\uff11', '\u00b2', '\u00a0', '\u2003', '\u3000', '\u200b', '\ufeff', '\u{1f600}', '\u0301'];
const WORDS = [];
// The backtick goes last: a tilde fence with a backtick in its info string
// swallowed the rest of the note in the 2026-12-18 run, so nothing follows it.
const safe = [...ascii.filter((ch) => ch !== '`'), ...other];
for (const ch of safe) WORDS.push(`js${ch}x`);
for (const ch of safe) WORDS.push(`${ch}js`);
WORDS.push('js', 'JS', 'js`x', '`js');

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.flairChars = all.flairChars || {}; all.flairChars[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Words.md'), 'Top.\n\n' + WORDS.map((w) => (w.includes('`') ? '~~~' + w + '\nbody\n~~~\n' : '```' + w + '\nbody\n```\n')).join('\n'));
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
// A fence is four lines of the note (```word, body, ```, blank) from line 2 on, so
// a flair is matched to its word by its line, not by the text it sits in.
await c.evaluate(`
  const leaf = app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Words.md'));
  app.workspace.setActiveLeaf(leaf, { focus: true });
  const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: 'source', source: false });
  await leaf.setViewState(st);
  const e = leaf.view.editor; e.focus(); e.setCursor({ line: 0, ch: 0 });
  await new Promise(r => setTimeout(r, 900));
  return true;`);
// One scroll step per call: a single long evaluate times out.
const seen = new Map();
for (let y = 0, max = 1; y <= max; y += 80) {
  const step = await c.evaluate(`
    const leaf = app.workspace.activeLeaf;
    const sc = leaf.view.containerEl.querySelector('.cm-scroller');
    sc.scrollTop = ${y}; await new Promise(r => setTimeout(r, 140));
    const found = [];
    for (const f of sc.querySelectorAll('.code-block-flair')) {
      const pos = leaf.view.editor.cm.posAtDOM(f.closest('.cm-line'));
      found.push([leaf.view.editor.offsetToPos(pos).line, f.textContent]);
    }
    return { max: sc.scrollHeight, found };`);
  max = step.max;
  for (const [line, t] of step.found) seen.set(line, t);
}
const rows = [...seen.entries()];
// A flair off the grid belongs to a fence that is not one of ours: the tilde
// fence with a backtick in its info string is no fence to Obsidian, and the
// `~~~` that was to close it opens one of its own.
const onGrid = ([line]) => (line - 2) % 4 === 0 && WORDS[(line - 2) / 4] !== undefined;
const flairs = rows.filter(onGrid).map(([line, t]) => [WORDS[(line - 2) / 4], t]);
const offGrid = rows.filter((r) => !onGrid(r));
out.steps.flairs = { ok: true, rows, offGrid, flairs: Object.fromEntries(flairs), count: flairs.length, expected: WORDS.length };
save(); process.exit(0);
