// "Some HTML in notes", second pass: what <samp>, <tt>, <var>, <kbd> and an
// HTML <code> compute to in the reading view and Live Preview (size, family,
// slant, box), at the body, under a heading and inside a <sup>; and how an
// inline `style` colour that names a custom property resolves: a theme
// variable, a fallback, a missing one, a mixed-case name a snippet declares,
// `<font color="var(…)">`, and the same notes after a light/dark switch.
// Computed styles only; the notes are never edited.
// Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT, RESULTS = process.env.RESULTS;
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
all.htmlSampVar = all.htmlSampVar || {};
const out = { startedAt: new Date().toISOString(), steps: {}, order: [] };
all.htmlSampVar[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
save();
async function step(name, fn) {
  out.order.push(name);
  try {
    const v = await Promise.race([fn(), sleep(30000).then(() => { throw new Error('step timeout'); })]);
    out.steps[name] = { ok: true, ...(v && typeof v === 'object' ? v : { value: v }) };
  } catch (e) { out.steps[name] = { ok: false, error: String(e && e.stack ? e.stack : e) }; }
  save(); return out.steps[name];
}

const NOTE = [
  '# Tags',
  '',
  'Body <samp>samp</samp> <tt>tt</tt> <var>var</var> <kbd>kbd</kbd> <code>code</code> `md` end.',
  '',
  '## Head <samp>hs</samp> <kbd>hk</kbd> <code>hc</code> `hm` end',
  '',
  'Raised x<sup><kbd>sk</kbd></sup> and x<sup><code>sc</code></sup> and <var style="font-style: normal">vn</var> end.',
  '',
  'Vars <span id="v1" style="color: var(--text-accent)">accent</span> <span id="v2" style="color: var(--text-normal)">normal</span> <span id="v3" style="color: var(--nope, #00ff00)">fallback</span> <span id="v4" style="color: var(--nope)">missing</span> <span id="v5" style="color: var(--Mine)">mixed</span> <span id="v6" style="color: var(--mine)">lower</span> <span id="v7" style="background-color: var(--text-highlight-bg)">bg</span> <span id="v8" style="color: rgba(var(--mono-rgb-100), 0.5)">inner</span> <font id="v9" color="var(--nope, red)">font</font> <span id="v10" style="color: VAR(--text-normal)">upper</span> end.',
  '',
].join('\n');

const SNIPPET = 'body { --Mine: #123456; }\n';

if (phase === 'fixtures') {
  fs.mkdirSync(path.join(VAULT, '.obsidian', 'snippets'), { recursive: true });
  fs.writeFileSync(path.join(VAULT, 'Tags.md'), NOTE);
  fs.writeFileSync(path.join(VAULT, '.obsidian', 'snippets', 'mine.css'), SNIPPET);
  fs.writeFileSync(path.join(VAULT, '.obsidian', 'appearance.json'), JSON.stringify({ enabledCssSnippets: ['mine'] }));
  out.wrote = ['Tags.md', '.obsidian/snippets/mine.css', '.obsidian/appearance.json'];
  save();
  process.exit(0);
}

const c = await connect();
out.version = await c.evaluate(`return { title: document.title, ua: navigator.userAgent };`).catch((e) => String(e));

const open = (mode) => c.evaluate(`
  const leaf = app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Tags.md'));
  const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: ${JSON.stringify(mode)} === 'reading' ? 'preview' : 'source', source: false });
  await leaf.setViewState(st);
  app.workspace.setActiveLeaf(leaf, { focus: true });
  if (${JSON.stringify(mode)} !== 'reading') { const ed = leaf.view.editor; ed.focus(); ed.setCursor({ line: 1, ch: 0 }); }
  await new Promise(r => setTimeout(r, 900));
  return leaf.getViewState().state;`);

const theme = (dark) => c.evaluate(`
  app.changeTheme(${dark ? "'obsidian'" : "'moonstone'"});
  await new Promise(r => setTimeout(r, 600));
  return { dark: document.body.classList.contains('theme-dark') };`);

const read = (root) => c.evaluate(`
  const root = ${root};
  const st = (el) => { if (!el) return null; const cs = getComputedStyle(el);
    return { tag: el.tagName, text: el.textContent.slice(0, 30), parent: el.parentElement.tagName, parentSize: getComputedStyle(el.parentElement).fontSize,
      fontSize: cs.fontSize, fontStyle: cs.fontStyle, fontWeight: cs.fontWeight, fontFamily: cs.fontFamily, color: cs.color, background: cs.backgroundColor,
      border: [cs.borderTopWidth, cs.borderTopStyle, cs.borderTopColor].join(' '), padding: cs.padding, radius: cs.borderRadius, verticalAlign: cs.verticalAlign }; };
  const els = Array.from(root.querySelectorAll('samp, tt, var, kbd, code, sup')).map(st);
  const vars = {};
  for (let i = 1; i <= 10; i++) vars['v' + i] = st(root.querySelector('#v' + i));
  const body = getComputedStyle(document.body);
  const probe = {};
  for (const n of ['--text-accent', '--text-normal', '--Mine', '--mine', '--text-highlight-bg', '--mono-rgb-100', '--code-size', '--font-monospace']) probe[n] = body.getPropertyValue(n).trim();
  const para = root.querySelector('p, .cm-line');
  return { els, vars, probe, paraColor: para ? getComputedStyle(para).color : null };`);

const READING = `app.workspace.activeLeaf.view.previewMode.containerEl`;
const SOURCE = `app.workspace.activeLeaf.view.contentEl.querySelector('.cm-content')`;

for (const dark of [true, false]) {
  const tag = dark ? 'dark' : 'light';
  await step(`${tag}-theme`, () => theme(dark));
  await step(`${tag}-reading`, async () => { await open('reading'); await sleep(500); return read(READING); });
  await step(`${tag}-live`, async () => { await open('live'); await sleep(500); return read(SOURCE); });
}
// Back to dark with the note still open in Live Preview: does an open
// widget's var() colour move without a re-render of the note?
await step('switch-back-live', async () => { await theme(true); await sleep(500); return read(SOURCE); });

out.endedAt = new Date().toISOString();
save();
c.close();
process.exit(0);
