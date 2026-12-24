// The quick switcher's keys, footer, rows and bookmarks (Parity gate day 1,
// D10-D12): what each Enter with modifiers does on a file row, a create row,
// a not-created-yet row and a bookmark row; a click with modifiers; the
// footer's strings; each kind of row's markup; the empty query's order; the
// empty state.
//
// Fixtures: `Home.md` (the tab every case starts from), `Alpha.md`,
// `Folder/Beta.md`, `Folder/Sub/Gamma.md` (aliases `Gee`, `Gamma alias`),
// `Tech Stack.md` (a heading and a `^055971` block), `Links.md` (links to
// `Missing note`), `Image.png`, `Doc.pdf`, `Board.canvas`, `Table.base`,
// `data.xyz`, and `.obsidian/bookmarks.json` with a file, a titled file, a
// block, a heading, a folder, a search, a URL and a group holding a file.
//
//   s00  context: version, plugins, files, options
//   s01  the empty query on a fresh start: rows, footer, placeholder
//   s02  the empty query after opening Alpha, Folder/Beta, Tech Stack, Board.canvas
//   s02b when a file joins the recent list (opened or left), across two tabs
//   s03  queries: each row's markup (svg bodies dropped), classes, computed type
//   s04  every combination of Ctrl, Alt and Shift with Enter, on a file row,
//        a create row, a not-created-yet row and a bookmark row
//   s05  clicks with modifiers on a file row (and a middle click)
//   s06  the footer while each kind of row is selected
//   s07  Show existing only on: the empty state for a query nothing matches
//   s08  Enter on a folder, a search and a URL bookmark
//   s99  the window title again
//
// Phases: fixtures | run. ONLY_STEPS=<regex> picks steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
// A 1x1 PNG and the smallest PDF that opens.
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==', 'base64');
const PDF = '%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n';
const FILES = {
  'Home.md': 'home\n',
  'Alpha.md': 'alpha\n',
  'Folder/Beta.md': 'beta\n',
  'Folder/Sub/Gamma.md': '---\naliases:\n  - Gee\n  - Gamma alias\n---\ngamma\n',
  'Tech Stack.md': '# Tech Stack\n\n## Databases\n\nWe use Postgres. ^055971\n',
  'Links.md': '[[Missing note]] and [[Alpha]]\n',
  'Board.canvas': '{"nodes":[],"edges":[]}',
  'Table.base': 'views:\n  - type: table\n    name: Table\n',
  'Doc.pdf': PDF,
  'data.xyz': 'xyz\n',
  '.obsidian/bookmarks.json': JSON.stringify({
    items: [
      { type: 'file', ctime: 1, path: 'Alpha.md' },
      { type: 'file', ctime: 2, path: 'Folder/Beta.md', title: 'Beta titled' },
      { type: 'file', ctime: 3, path: 'Tech Stack.md', subpath: '#^055971' },
      { type: 'file', ctime: 4, path: 'Tech Stack.md', subpath: '#Databases' },
      { type: 'folder', ctime: 5, path: 'Folder' },
      { type: 'search', ctime: 6, query: 'postgres' },
      { type: 'url', ctime: 7, url: 'https://example.com/', title: 'Example site' },
      { type: 'group', ctime: 8, title: 'Group one', items: [{ type: 'file', ctime: 9, path: 'Folder/Sub/Gamma.md' }] },
    ],
  }, null, 2),
};
if (phase === 'fixtures') {
  for (const [rel, text] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(vp(rel)), { recursive: true });
    fs.writeFileSync(vp(rel), text);
  }
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Image.png'), PNG);
  process.exit(0);
}

const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
const want = (s) => !ONLY || ONLY.test(s);
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
const out = all[phase] && ONLY ? all[phase] : { startedAt: new Date().toISOString(), steps: {} };
all[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

const c = await connect();
const files = () => c.evaluate(`return app.vault.getFiles().map(f => f.path).sort();`);

// The root split as a tree: groups with their tabs (deferred ones read from
// the view state), the current tab of each, the active leaf.
const LAYOUT = `
  const active = app.workspace.activeLeaf;
  const tabOf = (l) => ({ file: (l.view && l.view.file && l.view.file.path) || (l.getViewState().state || {}).file || null, type: l.getViewState().type, active: l === active });
  const walk = (n) => {
    if (n.type === 'tabs') return { tabs: n.children.map(tabOf), current: n.currentTab };
    if (n.children) return { split: n.direction, children: n.children.map(walk) };
    return tabOf(n);
  };
  const af = app.workspace.getActiveFile();
  return { root: walk(app.workspace.rootSplit), activeFile: af ? af.path : null,
    activeInRoot: active ? active.getRoot() === app.workspace.rootSplit : null,
    activeEphemeral: active ? (active.getEphemeralState ? active.getEphemeralState() : null) : null,
    floating: app.workspace.floatingSplit ? app.workspace.floatingSplit.children.length : 0,
    focusInEditor: !!(document.activeElement && document.activeElement.closest('.cm-editor')) };`;
const layout = () => c.evaluate(LAYOUT);

// Back to one tab holding Home.md, the switcher closed, no popout window.
// Every root and popout leaf is detached (the root then makes an empty one),
// and the count after is returned so a case can check it started clean.
const reset = () => c.evaluate(`
  document.querySelectorAll('.modal-container').forEach(m => m.remove());
  document.querySelectorAll('.notice').forEach(n => n.remove());
  const ws = app.workspace;
  const doomed = [];
  ws.iterateAllLeaves(l => { const r = l.getRoot(); if (r !== ws.leftSplit && r !== ws.rightSplit) doomed.push(l); });
  for (const l of doomed) l.detach();
  await new Promise(r => setTimeout(r, 300));
  const leaf = ws.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Home.md'));
  ws.setActiveLeaf(leaf, { focus: true });
  let n = 0; ws.iterateRootLeaves(() => { n += 1; });
  return { rootLeaves: n, floating: ws.floatingSplit ? ws.floatingSplit.children.length : 0 };`);
// Files a case created go again, so a later query cannot match them.
const removeCreated = (paths) => c.evaluate(`
  for (const p of ${JSON.stringify(paths)}) { const f = app.vault.getAbstractFileByPath(p); if (f) await app.vault.delete(f); }
  return true;`);

// The open prompt: the input, each row's markup with svg bodies dropped, the footer.
const PROMPT = `
  const p = document.querySelector('.modal-container .prompt'); if (!p) return null;
  const strip = (el) => { const k = el.cloneNode(true); k.querySelectorAll('svg').forEach(s => { s.innerHTML = ''; }); return k.outerHTML; };
  const style = (el) => { if (!el) return null; const s = getComputedStyle(el); return { fontSize: s.fontSize, color: s.color, fontWeight: s.fontWeight, display: s.display }; };
  const input = p.querySelector('input.prompt-input');
  return {
    placeholder: input && input.placeholder, value: input && input.value,
    rows: [...p.querySelectorAll('.suggestion-item')].map(e => ({
      cls: e.className, text: e.textContent, selected: e.classList.contains('is-selected'),
      title: (e.querySelector('.suggestion-title') || {}).textContent ?? null,
      note: (e.querySelector('.suggestion-note') || {}).textContent ?? null,
      aux: (e.querySelector('.suggestion-aux') || {}).textContent ?? null,
      icons: [...e.querySelectorAll('svg')].map(s => s.getAttribute('class')),
      html: strip(e),
    })),
    empty: (p.querySelector('.suggestion-empty') || {}).textContent ?? null,
    instructions: [...p.querySelectorAll('.prompt-instructions .prompt-instruction')].map(i => ({
      command: (i.querySelector('.prompt-instruction-command') || {}).textContent ?? null,
      text: [...i.childNodes].filter(n => !(n.classList && n.classList.contains('prompt-instruction-command'))).map(n => n.textContent).join(''),
    })),
    instructionsHtml: (p.querySelector('.prompt-instructions') || {}).outerHTML ?? null,
  };`;
const prompt = () => c.evaluate(PROMPT);
const STYLES = `
  const p = document.querySelector('.modal-container .prompt'); if (!p) return null;
  const st = (el) => { if (!el) return null; const s = getComputedStyle(el); const r = el.getBoundingClientRect(); return { fontSize: s.fontSize, color: s.color, fontWeight: s.fontWeight, display: s.display, flexDirection: s.flexDirection, h: r.height, w: r.width }; };
  const q = (sel) => st(p.querySelector(sel));
  return { prompt: st(p), item: q('.suggestion-item'), content: q('.suggestion-content'), title: q('.suggestion-title'), note: q('.suggestion-note'),
    aux: q('.suggestion-aux'), flair: q('.suggestion-flair'), hotkey: q('.suggestion-hotkey'), instructions: q('.prompt-instructions'),
    instruction: q('.prompt-instruction'), command: q('.prompt-instruction-command') };`;

const openSwitcher = async (query) => {
  await c.evaluate(`app.commands.executeCommandById('switcher:open'); return true;`);
  await sleep(500);
  if (query) { await c.typeText(query); await sleep(500); }
};
const closeSwitcher = async () => {
  if (await c.evaluate(`return !!document.querySelector('.modal-container .prompt');`)) { await c.pressKey('Escape'); await sleep(300); }
};

try {
  if (want('s00')) {
    out.steps.s00 = await c.evaluate(`return {
      title: document.title, ua: navigator.userAgent,
      switcher: app.internalPlugins.plugins.switcher.enabled, bookmarks: app.internalPlugins.plugins.bookmarks.enabled,
      options: app.internalPlugins.plugins.switcher.instance.options,
      focusNewTab: app.vault.getConfig('focusNewTab'), showUnsupportedFiles: app.vault.getConfig('showUnsupportedFiles'),
      files: app.vault.getFiles().map(f => f.path).sort(), lastOpen: app.workspace.getLastOpenFiles() };`);
    save();
    console.error('[switcher-keys] ' + out.steps.s00.title);
  }
  if (want('s01')) {
    await reset(); await sleep(500);
    const lastOpen = await c.evaluate(`return app.workspace.getLastOpenFiles();`);
    await openSwitcher('');
    out.steps.s01 = { lastOpen, prompt: await prompt(), styles: await c.evaluate(STYLES) };
    await closeSwitcher();
    save();
  }
  if (want('s02')) {
    await reset();
    for (const f of ['Alpha.md', 'Folder/Beta.md', 'Tech Stack.md', 'Board.canvas', 'Home.md']) {
      await c.evaluate(`await app.workspace.getLeaf(false).openFile(app.vault.getAbstractFileByPath(${JSON.stringify(f)})); return true;`);
      await sleep(400);
    }
    const lastOpen = await c.evaluate(`return app.workspace.getLastOpenFiles();`);
    await openSwitcher('');
    out.steps.s02 = { opened: ['Alpha.md', 'Folder/Beta.md', 'Tech Stack.md', 'Board.canvas', 'Home.md'], lastOpen, prompt: await prompt() };
    await closeSwitcher();
    save();
  }
  if (want('s02b')) {
    // When a file joins the recent list: on being opened, or on being left.
    // Home, then Alpha, Beta, Tech Stack, back to Alpha in one tab; then
    // Beta in a second tab, and a click back to the first.
    await reset();
    const seq = [];
    const note = async (what) => seq.push({ what, lastOpen: await c.evaluate(`return app.workspace.getLastOpenFiles();`),
      active: await c.evaluate(`const f = app.workspace.getActiveFile(); return f ? f.path : null;`) });
    await note('reset to Home');
    for (const f of ['Alpha.md', 'Folder/Beta.md', 'Tech Stack.md', 'Alpha.md']) {
      await c.evaluate(`await app.workspace.getLeaf(false).openFile(app.vault.getAbstractFileByPath(${JSON.stringify(f)})); return true;`);
      await sleep(400); await note('open ' + f);
    }
    await c.evaluate(`await app.workspace.getLeaf('tab').openFile(app.vault.getAbstractFileByPath('Folder/Sub/Gamma.md')); return true;`);
    await sleep(400); await note('new tab Gamma');
    await c.evaluate(`const ls = []; app.workspace.iterateRootLeaves(l => ls.push(l)); app.workspace.setActiveLeaf(ls[0], { focus: true }); return true;`);
    await sleep(400); await note('back to the first tab');
    await openSwitcher('');
    const p = await prompt();
    await closeSwitcher();
    out.steps.s02b = { seq, rows: p.rows.map(x => x.text) }; save();
  }
  if (want('s03')) {
    const runs = [];
    const QUERIES = ['alp', 'beta', 'gam', 'gee', 'gamma alias', 'missing', 'image', 'doc', 'board', 'table', 'data', 'tech', '055971',
      'databases', 'Tech Stack#', 'Tech Stack#Data', 'Tech Stack#^', '#', '^', 'folder', 'postgres', 'example', 'group', 'titled', 'zzzq', 'Folder/', 'Folder/Sub/New'];
    for (const q of QUERIES) {
      await reset();
      await openSwitcher(q);
      runs.push({ query: q, prompt: await prompt(), styles: q === 'gee' || q === 'tech' || q === 'zzzq' ? await c.evaluate(STYLES) : undefined });
      await closeSwitcher();
      out.steps.s03 = { runs }; save();
    }
  }
  if (want('s04')) {
    const runs = [];
    const COMBOS = [{}, { ctrl: true }, { ctrl: true, alt: true }, { shift: true }, { ctrl: true, shift: true },
      { alt: true }, { alt: true, shift: true }, { ctrl: true, alt: true, shift: true }];
    // Each row kind: the query, and how to pick the row (ArrowDown presses).
    const ROWS = [
      { kind: 'file', query: 'alp', down: 0 },
      { kind: 'create', query: 'Newnote', down: 0, unique: true },
      { kind: 'unresolved', query: 'missing note', down: 0 },
      { kind: 'bookmark-block', query: '055971', down: 0 },
      { kind: 'file-with-match-shift', query: 'Alpha', down: 0 },
    ];
    let n = 0;
    for (const row of ROWS) {
      for (const mods of COMBOS) {
        n += 1;
        const r = { kind: row.kind, mods };
        try {
          r.reset = await reset(); await sleep(300);
          const before = await files();
          const q = row.unique ? `${row.query} K${n}` : row.query;
          r.query = q;
          await openSwitcher(q);
          for (let i = 0; i < row.down; i++) { await c.pressKey('ArrowDown'); await sleep(100); }
          r.rows = (await prompt()).rows.map(x => ({ text: x.text, selected: x.selected, cls: x.cls }));
          await c.pressKey('Enter', mods);
          await sleep(1200);
          r.created = (await files()).filter(f => !before.includes(f));
          r.modalOpen = await c.evaluate(`return !!document.querySelector('.modal-container .prompt');`);
          r.inputValue = await c.evaluate(`const i = document.querySelector('.modal-container .prompt input'); return i ? i.value : null;`);
          r.layout = await layout();
          r.notices = await c.evaluate(`return [...document.querySelectorAll('.notice')].map(n => n.textContent.trim());`);
          r.cursor = await c.evaluate(`const v = app.workspace.activeLeaf && app.workspace.activeLeaf.view; return v && v.editor ? v.editor.getCursor() : null;`);
          await closeSwitcher();
          await reset(); await removeCreated(r.created);
        } catch (e) { r.error = String(e); }
        runs.push(r);
        out.steps.s04 = { runs }; save();
        console.error(`[switcher-keys] s04 ${row.kind} ${JSON.stringify(mods)}: created=${JSON.stringify(r.created)} active=${r.layout && r.layout.activeFile}`);
      }
    }
  }
  if (want('s05')) {
    const runs = [];
    const CLICKS = [{ button: 'left', mods: {} }, { button: 'left', mods: { ctrl: true } }, { button: 'left', mods: { ctrl: true, alt: true } },
      { button: 'left', mods: { shift: true } }, { button: 'left', mods: { alt: true } }, { button: 'left', mods: { ctrl: true, shift: true } },
      { button: 'middle', mods: {} }];
    let n = 0;
    for (const target of ['file', 'create']) {
      for (const cl of CLICKS) {
        n += 1;
        const r = { target, ...cl };
        try {
          r.reset = await reset(); await sleep(300);
          const before = await files();
          await openSwitcher(target === 'file' ? 'alp' : `Clicked C${n}`);
          const rc = await c.rect('.modal-container .prompt .suggestion-item');
          await c.clickAt(rc.cx, rc.cy, { button: cl.button, mods: cl.mods });
          await sleep(1200);
          r.created = (await files()).filter(f => !before.includes(f));
          r.modalOpen = await c.evaluate(`return !!document.querySelector('.modal-container .prompt');`);
          r.layout = await layout();
          await closeSwitcher();
          await reset(); await removeCreated(r.created);
        } catch (e) { r.error = String(e); }
        runs.push(r);
        out.steps.s05 = { runs }; save();
      }
    }
  }
  if (want('s06')) {
    const runs = [];
    for (const q of ['alp', 'gee', 'missing', '055971', 'zzzq', '']) {
      await reset();
      await openSwitcher(q);
      const p = await prompt();
      runs.push({ query: q, selected: (p.rows.find(x => x.selected) || {}).text ?? null, instructions: p.instructions });
      await closeSwitcher();
    }
    out.steps.s06 = { runs }; save();
  }
  if (want('s07')) {
    await reset();
    const was = await c.evaluate(`return JSON.stringify(app.internalPlugins.plugins.switcher.instance.options);`);
    await c.evaluate(`app.internalPlugins.plugins.switcher.instance.options.showExistingOnly = true; return true;`);
    await openSwitcher('zzzq');
    const existingOnly = await prompt();
    await closeSwitcher();
    await c.evaluate(`Object.assign(app.internalPlugins.plugins.switcher.instance.options, JSON.parse(${JSON.stringify(was)})); return true;`);
    out.steps.s07 = { existingOnly }; save();
  }
  if (want('s08')) {
    // Enter on a folder, a search and a URL bookmark row. Opening a URL is
    // caught in the renderer (window.open and shell.openExternal) first.
    await c.evaluate(`window.__opened = []; const o = window.open; window.open = (u, ...r) => { window.__opened.push(['window.open', String(u)]); return null; };
      try { const sh = window.require('electron').shell; sh.openExternal = async (u) => { window.__opened.push(['openExternal', String(u)]); }; } catch {} return true;`);
    const runs = [];
    for (const q of ['folder', 'postgres', 'example']) {
      const r = { query: q };
      await reset();
      await openSwitcher(q);
      r.selected = ((await prompt()).rows.find(x => x.selected) || {}).text ?? null;
      await c.pressKey('Enter');
      await sleep(1200);
      r.modalOpen = await c.evaluate(`return !!document.querySelector('.modal-container .prompt');`);
      r.after = await c.evaluate(`
        const ws = app.workspace; const left = ws.leftSplit; const ltabs = left.children && left.children[0];
        const leftActive = ltabs && ltabs.children ? ltabs.children[ltabs.currentTab] : null;
        const search = ws.getLeavesOfType('search')[0];
        const explorer = ws.getLeavesOfType('file-explorer')[0];
        const af = ws.getActiveFile();
        return { leftCollapsed: left.collapsed, leftActive: leftActive ? leftActive.getViewState().type : null,
          activeLeafType: ws.activeLeaf ? ws.activeLeaf.getViewState().type : null, activeFile: af ? af.path : null,
          searchQuery: search && search.view.getQuery ? search.view.getQuery() : null,
          explorerFocused: explorer ? [...explorer.view.containerEl.querySelectorAll('.is-active, .has-focus')].map(e => e.textContent.trim()).slice(0, 5) : null,
          opened: window.__opened, focus: document.activeElement ? document.activeElement.className : null };`);
      await closeSwitcher();
      runs.push(r);
      out.steps.s08 = { runs }; save();
    }
  }
  out.steps.s99 = await c.evaluate(`return { title: document.title };`);
  save();
  console.error('[switcher-keys] end ' + out.steps.s99.title);
} catch (e) {
  out.error = String(e && e.stack || e); save();
  console.error(e);
}
c.close();
process.exit(0);
