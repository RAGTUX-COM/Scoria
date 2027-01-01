// Search result counts (Parity gate day 1, D9): what the count control and
// the number beside each file count. The gate run found Obsidian counting
// every highlighted occurrence where Scoria counted matching lines; this
// settles the rest: the per-file number, a name hit, a `path:`/`file:`-only
// match, `tag:`, a negation, OR, Match case, and whether Collapse results
// changes the count.
//
// Fixtures: `Alpha.md` with lines holding a word once, twice and three
// times, a line with `react` and `next` twice each, `PZ12 PZ34` codes, a
// tag used twice, a heading section; `Needle name.md` whose name and text
// both match; `Folder/Path only.md` with no `needle` in it; `Empty.md`;
// `Echo/Echo echo.md`, whose name holds its word twice and its path three
// times; `Overlap.md`, with touching hits (`PZ12PZ34`, `wordword`);
// `Canvas/Needle board.canvas`, one card saying `needle` twice.
//
//   s00  context: version, files
//   s01  one query after another; for each: the count text, every row's
//        title, flair and match rows with their marks, and the result DOM's
//        own fields
//   s02  `needle` with Collapse results on, then off again
//
// ONLY_STEPS=<regex> narrows the run (never the fixtures). Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
if (!['fixtures', 'run'].includes(phase)) { console.error('phase must be fixtures|run'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);

const FILES = {
  'Alpha.md': [
    'One needle here.',
    'Two needle and needle.',
    'Three needle needle needle.',
    'react with next, then react and next again.',
    'Codes PZ12 and PZ34 and PZ56.',
    'Tagged #probe and again #probe.',
    '',
    '## Section needle',
    '',
    'Under the section, needle once more.',
    '',
  ].join('\n'),
  'Needle name.md': 'A needle inside the named note.\n',
  'Folder/Path only.md': 'Nothing to find here.\nSecond line.\n',
  'Empty.md': '',
  // a name and a path with the word twice
  'Echo/Echo echo.md': 'One echo in the text.\n',
  // overlapping and touching hits
  'Overlap.md': 'Codes PZ12PZ34 touch.\nwordword here.\n',
  // a canvas under a matching folder: do its path hits count, as its card lines do not?
  'Canvas/Needle board.canvas': JSON.stringify({ nodes: [{ id: 'c1', type: 'text', text: 'needle and needle', x: 0, y: 0, width: 250, height: 60 }], edges: [] }, null, '\t'),
};

if (phase === 'fixtures') {
  for (const [rel, text] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(vp(rel)), { recursive: true });
    fs.writeFileSync(vp(rel), text);
  }
  process.exit(0);
}

const T0 = Date.now();
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
const out = { startedAt: new Date().toISOString(), steps: {}, order: [] };
all[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
save();

async function step(name, fn, ms = 300000) {
  if (ONLY && !ONLY.test(name)) return null;
  out.order.push(name);
  const t = Date.now();
  let timer;
  const timeout = new Promise((_, rej) => { timer = setTimeout(() => rej(new Error('step timeout')), ms); });
  try { const v = await Promise.race([fn(), timeout]); out.steps[name] = { ok: true, ms: Date.now() - t, ...(v && typeof v === 'object' ? v : { value: v }) }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  finally { clearTimeout(timer); }
  save();
  console.error(`[search-counts] ${name}: ${out.steps[name].ok ? 'ok' : 'FAILED ' + out.steps[name].error.split('\n')[0]}`);
  return out.steps[name];
}

const c = await connect();
const want = VAULT.replace(/\/+$/, '');
const got = (await c.vaultPath()).replace(/\/+$/, '');
if (got !== want) { console.error(`wrong vault: ${got}`); process.exit(3); }

const VIEW = `
  const leaf = app.workspace.getLeavesOfType('search')[0];
  if (leaf && leaf.isDeferred && typeof leaf.loadIfDeferred === 'function') { try { await leaf.loadIfDeferred(); } catch (e) {} }
  const v = leaf && leaf.view; if (!v) throw new Error('no search view');
  const dom = v.dom;`;

// Runs `q` with Match case `caseOn` and Collapse results `collapse`, waits
// until the view is idle, and reads the count, the rows and the result DOM.
const run = (q, caseOn, collapse = false) => c.evaluate(`
  app.workspace.detachLeavesOfType('markdown');
  app.internalPlugins.getPluginById('global-search').instance.openGlobalSearch(${JSON.stringify(q)});
  ${VIEW}
  v.setMatchingCase && v.setMatchingCase(${caseOn ? 'true' : 'false'});
  if (v.matchingCase !== ${caseOn ? 'true' : 'false'}) { v.matchingCase = ${caseOn ? 'true' : 'false'}; }
  v.setCollapseAll && v.setCollapseAll(${collapse ? 'true' : 'false'});
  v.startSearch && v.startSearch();
  for (let i = 0; i < 60; i++) { await new Promise(r => setTimeout(r, 150)); if (!dom.working) break; }
  await new Promise(r => setTimeout(r, 1200));
  const byEl = new Map(); const internals = [];
  dom.resultDomLookup.forEach((d, f) => {
    byEl.set(d.el, f.path);
    let result = null; try { result = JSON.parse(JSON.stringify(d.result)); } catch (e) { result = 'unserialisable'; }
    internals.push({ path: f.path, result });
  });
  const rows = Array.from(v.containerEl.querySelectorAll('.search-result')).map(el => {
    const title = el.querySelector('.search-result-file-title');
    const inner = title && title.querySelector('.tree-item-inner');
    const flair = title && title.querySelector('.tree-item-flair');
    const titleMarks = inner ? Array.from(inner.querySelectorAll('.search-result-file-matched-text')).map(m => m.textContent) : [];
    const matches = Array.from(el.querySelectorAll('.search-result-file-match')).map(m => ({
      text: m.textContent, marks: Array.from(m.querySelectorAll('.search-result-file-matched-text')).map(x => x.textContent) }));
    return { title: inner ? inner.textContent : null, titleMarks, flair: flair ? flair.textContent.trim() : null, path: byEl.get(el) || null, matches };
  });
  const countEl = v.containerEl.querySelector('.search-results-result-count');
  let matchCount = null; try { matchCount = dom.getMatchCount(); } catch (e) { matchCount = 'err ' + e.message; }
  return { query: ${JSON.stringify(q)}, matchingCase: v.matchingCase, collapseAll: dom.collapseAll, count: countEl ? countEl.textContent.trim() : null,
    matchCount, rows, internals };`);

await step('s00-context', async () => c.evaluate(`
  return { version: (window.electron && electron.ipcRenderer.sendSync('version')) || null, 
    files: app.vault.getFiles().map(f => f.path).sort() };`));

const QUERIES = [
  ['needle', false],
  ['Needle', true],
  ['"needle needle"', false],
  ['line:(react next)', false],
  ['react next', false],
  ['react OR next', false],
  ['section:(section needle)', false],
  ['block:(needle)', false],
  ['/PZ\\d\\d/', false],
  ['tag:#probe', false],
  ['#probe', false],
  ['path:folder', false],
  ['path:alpha', false],
  ['file:path', false],
  ['file:needle', false],
  ['file:needle needle', false],
  ['path:folder nothing', false],
  ['path:folder OR needle', false],
  ['-needle', false],
  ['nothing -needle', false],
  ['content:needle', false],
  ['name', false],
  ['task:needle', false],
  ['echo', false],
  ['file:echo', false],
  ['path:echo', false],
  ['path:echo echo', false],
  // overlapping and touching hits: are they counted apart or merged?
  ['needle "needle needle"', false],
  ['needle need', false],
  ['needle OR need', false],
  ['/PZ\\d\\d/ touch', false],
  ['word', false],
  ['wordword word', false],
  ['/(?:word)+/', false],
  // the canvas
  ['path:canvas', false],
  ['path:canvas needle', false],
  ['file:board', false],
];
await step('s01-queries', async () => {
  const r = {};
  for (const [q, cs] of QUERIES) {
    try { r[(cs ? 'case:' : '') + q] = await run(q, cs); } catch (e) { r[(cs ? 'case:' : '') + q] = { error: String(e) }; }
    save();
  }
  return { queries: r };
});

await step('s02-collapsed', async () => ({
  collapsed: await run('needle', false, true),
  expanded: await run('needle', false, false),
}));

c.close();
process.exit(0);
