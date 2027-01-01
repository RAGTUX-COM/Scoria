// The flair names and templating highlights the 2026-12-24 highlighter work
// (PR #142 and the hooks after it) left unobserved, on Obsidian 1.15.1.
//
//   flairs     every name and alias `scoria-highlight` resolves, plus the
//              templating languages its hooks add, that the editor's flair
//              table lacks and no earlier flair run tried: one fence per word
//              in Live Preview, the word as Prism spells it and the word
//              UPPERCASED. A name equal to the lowercase word comes back the
//              same for both spellings; a word shown as written comes back in
//              each spelling's own case.
//   highlight  per templating language (and PHP inside HTML), the reading
//              view's `code` element for a block whose sample really holds
//              that language's template syntax: its class, its text and its
//              full `innerHTML`. The samples are `tools/prism-port/samples`'s,
//              so the HTML compares byte for byte with Prism's corpus; the
//              alias words reuse their language's sample.
//   prism      whether `window.Prism` is reachable, and if so which of these
//              names `Prism.languages` holds.
//
// Phases: fixtures | run   (node fence-names.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { connect, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..', '..');
const readJson = (rel) => JSON.parse(fs.readFileSync(path.join(here, rel), 'utf8'));

// The templating languages and their aliases: a hook is keyed on the name a
// fence writes, so an alias may highlight differently from its language.
const TEMPLATING = {
  django: 'django', jinja2: 'django', ejs: 'ejs', eta: 'ejs', erb: 'erb', etlua: 'etlua',
  ftl: 'ftl', handlebars: 'handlebars', hbs: 'handlebars', mustache: 'handlebars',
  latte: 'latte', liquid: 'liquid', smarty: 'smarty', soy: 'soy', tt2: 'tt2', twig: 'twig',
  xquery: 'xquery', php: 'php',
};

function words() {
  const mod = fs.readFileSync(path.join(repo, 'crates/scoria-highlight/src/languages/mod.rs'), 'utf8')
    .replace(/\s+/g, ' ');
  const names = new Set();
  for (const m of mod.matchAll(/\( ?"([^"]+)", &\[([^\]]*)\], &/g)) {
    names.add(m[1]);
    for (const a of m[2].matchAll(/"([^"]+)"/g)) names.add(a[1]);
  }
  for (const w of Object.keys(TEMPLATING)) names.add(w);
  const editor = fs.readFileSync(path.join(repo, 'crates/scoria/src/editor.rs'), 'utf8');
  const table = new Set([...editor.matchAll(/^\s*\("([^"]+)", "[^"]*"\),$/gm)].map((m) => m[1]));
  const earlier = new Set([
    ...Object.keys(readJson('results/2026-12-15-code-flair-names.json').flairs),
    ...Object.keys(readJson('results/2026-12-18-flair-words.json').flairWords.run.steps.flairs.flairs),
    ...Object.keys(readJson('results/2026-12-18-cm5-words.json').cm5Words.run.steps.flairs.flairs),
  ].map((w) => w.toLowerCase()));
  return [...names].filter((w) => !table.has(w) && !earlier.has(w)).sort();
}

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.fenceNames = all.fenceNames || {}; all.fenceNames[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  const WORDS = words();
  const fences = WORDS.flatMap((w) => [w, w.toUpperCase()]);
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.mkdirSync(vp('Each'), { recursive: true });
  fs.writeFileSync(vp('Words.md'), 'Top.\n\n' + fences.map((w) => '```' + w + '\nbody\n```\n').join('\n'));
  const samples = {};
  for (const [word, lang] of Object.entries(TEMPLATING)) {
    const file = path.join(repo, 'tools/prism-port/samples', lang + '.txt');
    if (!fs.existsSync(file)) { samples[word] = { from: lang + '.txt', missing: true }; continue; }
    const source = fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
    samples[word] = { from: lang + '.txt', source };
    // Four backticks, so a sample may hold three; the body ends at the
    // fence, and its last newline is the one before it.
    fs.writeFileSync(vp('Each/' + word + '.md'), '````' + word + '\n' + source.replace(/\n$/, '') + '\n````\n');
  }
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  out.steps.fixtures = { words: WORDS, fences: fences.length, samples };
  save(); process.exit(0);
}

const c = await connect();
out.steps.version = await c.evaluate(`
  let app_ = null; try { app_ = require('electron').ipcRenderer.sendSync('version'); } catch {}
  return { app: app_, ua: navigator.userAgent };`);
save();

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
const expected = (all.fenceNames.fixtures && all.fenceNames.fixtures.steps.fixtures.fences) || null;
out.steps.flairs = { ok: true, flairs: Object.fromEntries(flairs), count: flairs.length, expected };
save();

out.steps.prism = await c.evaluate(`
  const P = window.Prism;
  if (!P) return { global: false };
  const names = ${JSON.stringify(Object.keys(TEMPLATING))};
  return { global: true, version: P.version || null,
    languages: Object.fromEntries(names.map((n) => [n, !!P.languages[n]])),
    markupTemplating: !!P.languages['markup-templating'],
    hooks: Object.fromEntries(Object.entries(P.hooks.all || {}).map(([k, v]) => [k, v.length])) };`);
save();

const highlight = {};
for (const word of Object.keys(TEMPLATING)) {
  if (!fs.existsSync(vp('Each/' + word + '.md'))) continue;
  await c.evaluate(`
    const f = app.vault.getAbstractFileByPath(${JSON.stringify('Each/' + word + '.md')});
    const leaves = app.workspace.getLeavesOfType('markdown');
    for (const extra of leaves.slice(1)) extra.detach();
    const leaf = leaves[0] || app.workspace.getLeaf(true);
    await leaf.openFile(f, { state: { mode: 'preview' } });
    app.workspace.setActiveLeaf(leaf, { focus: true });
    return true;`);
  await sleep(1200);
  highlight[word] = await c.evaluate(`
    const codes = [...document.querySelectorAll('.markdown-reading-view pre > code')];
    return codes.map((code) => ({
      codeClass: code.className,
      text: code.textContent,
      tokenCount: code.querySelectorAll('span.token').length,
      tokenTypes: [...new Set([...code.querySelectorAll('span.token')].map((s) => s.className))].sort(),
      html: code.innerHTML,
    }));`);
  save();
}
out.steps.highlight = highlight;
save(); c.close(); process.exit(0);
