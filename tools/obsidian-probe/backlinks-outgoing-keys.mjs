// The Backlinks and Outgoing links panes' keyboard, driven over CDP with real
// input: what a click on a dock tab, the pane's empty space, a section header
// (Linked mentions, Unlinked mentions, Links), a file row, a match row and an
// outgoing link row does to focus and to the active leaf; then, with the pane
// made active from its dock tab, what Up, Down, Home, End, PageUp, PageDown,
// Left, Right, Enter, Ctrl+Enter, Shift+Enter, Space, Escape and Tab do on each
// kind of row: where the ring (`has-focus`) goes, what folds (`is-collapsed`),
// what opens and where, which leaf is active and where the document's focus
// is. A capture listener on the window records every keydown and, read back
// after the press, whether anything prevented it. Each case starts from a
// fresh pane leaf (detached and reopened by its command) over `Target.md`.
// Phases: fixtures | run   (node backlinks-outgoing-keys.mjs <phase>)
// `ONLY=<regex>` runs a subset of steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
if (!['fixtures', 'run', 'after-restart'].includes(phase)) { console.error('phase must be fixtures|run'); process.exit(2); }

const T0 = Date.now();
function loadResults() { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } }
const all = loadResults();
all.backlinksOutgoingKeys = all.backlinksOutgoingKeys || {};
const out = all.backlinksOutgoingKeys[phase + (process.env.ONLY ? ':' + process.env.ONLY : '')] = { startedAt: new Date().toISOString(), steps: {}, order: [] };
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
save();
const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
async function step(name, fn) {
  if (ONLY && !ONLY.test(name)) return null;
  out.order.push(name);
  const t = Date.now();
  const partial = {};
  try { const v = await fn(partial); out.steps[name] = { ok: true, ms: Date.now() - t, ...(v && typeof v === 'object' ? v : { value: v }) }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e), partial }; }
  save();
  return out.steps[name];
}
const vp = (rel) => path.join(VAULT, rel);

if (phase === 'fixtures') {
  fs.writeFileSync(vp('Target.md'), '# Target\n\nOut to [[Alpha]] and [[Beta#Head]] and [[Missing]].\n\nGamma and Delta are named here without links.\n');
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nFirst link to [[Target]].\n\nSecond link to [[Target]] here.\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n\n## Head\n\nBeta links [[Target]] once.\n');
  fs.writeFileSync(vp('Gamma.md'), '# Gamma\n\nGamma names Target without a link.\n');
  fs.writeFileSync(vp('Delta.md'), '# Delta\n\nTarget again.\n\nAnd target once more.\n');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true, 'global-search': true, backlink: true, 'outgoing-link': true, 'command-palette': true, switcher: true, outline: true, 'tag-pane': true, 'page-preview': true }, null, 2));
  out.files = fs.readdirSync(VAULT);
  save();
  process.exit(0);
}
if (phase === 'after-restart') { save(); process.exit(0); }

const c = await connect();
const titleAndVersion = () => c.evaluate(`return { title: document.title, app: (() => { try { return window.require('electron').ipcRenderer.sendSync('version'); } catch { return null; } })(), apiVersion: (() => { try { return window.require('obsidian').apiVersion; } catch { return null; } })(), platform: process.platform };`);
out.versionAtStart = await titleAndVersion();
out.vaultPath = await c.vaultPath();
save();

// In the page: the pane's rows in order, each with its kind, text, ring and
// fold; the document's focus; the active leaf; the open notes.
const H = `
const leafOf = (t) => app.workspace.getLeavesOfType(t)[0];
const paneOf = (t) => leafOf(t) && leafOf(t).view.containerEl;
const kindOf = (el) => {
  if (el.classList.contains('search-result-file-match')) return 'match';
  if (el.classList.contains('search-result-file-title')) return 'file';
  if (el.classList.contains('outgoing-link-item')) return 'link';
  if (el.classList.contains('tree-item-self')) return 'section';
  return 'other:' + el.className;
};
const visible = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
const rowsOf = (t) => { const p = paneOf(t); if (!p) return []; return Array.from(p.querySelectorAll('.tree-item-self, .search-result-file-match')).filter(visible).map(el => {
  const inner = el.querySelector(':scope > .tree-item-inner');
  const text = ((inner || el).textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 40);
  const item = el.closest('.tree-item');
  return { kind: kindOf(el), text, focus: el.classList.contains('has-focus'), collapsed: el.classList.contains('is-collapsed') || !!(item && item.classList.contains('is-collapsed') && item.firstElementChild === el) };
}); };
const ringOf = (t) => { const p = paneOf(t); if (!p) return []; return Array.from(p.querySelectorAll('.has-focus')).map(el => ({ kind: kindOf(el), text: (((el.querySelector(':scope > .tree-item-inner') || el).textContent) || '').replace(/\\s+/g, ' ').trim().slice(0, 40), cls: el.className })); };
const ae = () => { const a = document.activeElement; if (!a) return null; const leaf = a.closest('.workspace-leaf-content'); return { tag: a.tagName, cls: typeof a.className === 'string' ? a.className.slice(0, 80) : '', leafType: leaf && leaf.getAttribute('data-type'), text: (a.textContent || '').trim().slice(0, 30) }; };
const mdLeaves = () => app.workspace.getLeavesOfType('markdown').map(l => ({ file: l.view.file && l.view.file.path, inRoot: l.getRoot() === app.workspace.rootSplit, active: l === app.workspace.activeLeaf, cursor: l.view.editor ? l.view.editor.getCursor() : null, mode: l.view.getMode && l.view.getMode() }));
const state = (t) => { const l = leafOf(t); return {
  ring: ringOf(t), rows: rowsOf(t).map(r => r.kind + ':' + r.text + (r.collapsed ? ' [c]' : '') + (r.focus ? ' [F]' : '')),
  activeLeaf: app.workspace.activeLeaf && app.workspace.activeLeaf.view.getViewType(),
  activeFile: app.workspace.getActiveFile() && app.workspace.getActiveFile().path,
  activeEl: ae(), md: mdLeaves(), leafState: l ? l.getViewState().state : null,
  files: app.vault.getFiles().map(f => f.path).sort(),
  windows: (() => { try { return window.require('electron').remote ? null : null; } catch { return null; } })(),
  popouts: app.workspace.floatingSplit ? app.workspace.floatingSplit.children.length : null,
  modals: Array.from(document.querySelectorAll('.modal, .menu')).map(m => m.className),
}; };
`;
const snap = (t) => c.evaluate(H + `return state(${JSON.stringify(t)});`);

// The capture listener: every keydown that reached the page, read back after
// the press so `defaultPrevented` is final.
await c.evaluate(`
  window.__keys = [];
  window.addEventListener('keydown', (e) => { window.__keys.push(e); }, true);
  return true;`);
const keysSeen = () => c.evaluate(`const k = window.__keys.map(e => ({ key: e.key, prevented: e.defaultPrevented, target: e.target && e.target.tagName + '.' + (typeof e.target.className === 'string' ? e.target.className.split(' ').slice(0, 2).join('.') : '') })); window.__keys = []; return k;`);

const OPEN = { backlink: 'backlink:open', 'outgoing-link': 'outgoing-links:open' };
const tabSel = (t) => `.mod-right-split .workspace-tab-header[data-type="${t}"]`;
const leafSel = (t) => `.workspace-leaf-content[data-type="${t}"]`;

// A clean start: Target open in one root tab (the others closed), the pane's
// leaf detached and opened again by its command so no row is ringed and the
// folds are the defaults, then the note made active again.
async function reset(t, { expandUnlinked = false } = {}) {
  await c.evaluate(`
    app.workspace.getLeavesOfType('markdown').slice(1).forEach(l => l.detach());
    const l = app.workspace.getLeavesOfType('markdown')[0] || app.workspace.getLeaf(false);
    await l.openFile(app.vault.getAbstractFileByPath('Target.md'), { active: true });
    if (l.view.getMode && l.view.getMode() !== 'source') await l.setViewState({ ...l.getViewState(), state: { ...l.getViewState().state, mode: 'source' } });
    app.workspace.setActiveLeaf(l, { focus: true });
    app.workspace.getLeavesOfType(${JSON.stringify(t)}).forEach(x => x.detach());
    app.workspace.rightSplit.expand();
    await app.commands.executeCommandById(${JSON.stringify(OPEN[t])});
    app.workspace.setActiveLeaf(l, { focus: true });
    return true;`);
  await sleep(1500); // the unlinked mentions are computed after the links
  if (expandUnlinked) {
    await c.evaluate(H + `
      const hdr = Array.from(paneOf(${JSON.stringify(t)}).querySelectorAll('.tree-item-self')).find(e => /Unlinked mentions/.test(e.textContent));
      if (hdr && hdr.classList.contains('is-collapsed')) hdr.click();
      return true;`);
    await sleep(1200);
  }
  await keysSeen();
}

async function activateByTab(t) {
  await c.clickElement(tabSel(t));
  await sleep(400);
}

const press = async (t, key, mods) => {
  await c.pressKey(key, mods); await sleep(450);
  return { key: (mods ? Object.keys(mods).filter(k => mods[k]).join('+') + '+' : '') + key, seen: await keysSeen(), ...(await snap(t)) };
};

// Down until the ring is on a row matching `want` ({kind, text}); returns the
// log of presses or throws.
async function downTo(t, want, max = 16) {
  const log = [];
  for (let i = 0; i < max; i++) {
    const s = await press(t, 'ArrowDown');
    log.push({ key: s.key, ring: s.ring, prevented: s.seen.map(k => k.prevented) });
    const r = s.ring[0];
    if (r && r.kind === want.kind && (!want.text || r.text.startsWith(want.text))) return log;
  }
  throw new Error('never reached ' + JSON.stringify(want) + ': ' + JSON.stringify(log.map(l => l.ring)));
}

const SECTIONS = { backlink: ['Linked mentions', 'Unlinked mentions'], 'outgoing-link': ['Links', 'Unlinked mentions'] };
// One row of each kind to stand on, per pane.
const TARGETS = {
  backlink: [
    { kind: 'section', text: 'Linked mentions' },
    { kind: 'file', text: 'Alpha' },
    { kind: 'match', text: 'First link' },
    { kind: 'section', text: 'Unlinked mentions', expandUnlinked: true },
    { kind: 'file', text: 'Delta', expandUnlinked: true },
    { kind: 'match', text: 'Target again', expandUnlinked: true },
  ],
  'outgoing-link': [
    { kind: 'section', text: 'Links' },
    { kind: 'link', text: 'Alpha' },
    { kind: 'link', text: 'Missing' },
    { kind: 'section', text: 'Unlinked mentions', expandUnlinked: true },
    { kind: 'match', text: 'Gamma and Delta', expandUnlinked: true },
  ],
};

for (const t of ['backlink', 'outgoing-link']) {
  await step(`s01-structure-${t}`, async () => {
    await reset(t);
    const collapsedDefault = await snap(t);
    await reset(t, { expandUnlinked: true });
    const expanded = await snap(t);
    const internals = await c.evaluate(H + `
      const v = leafOf(${JSON.stringify(t)}).view;
      const protoNames = (o) => { const s = new Set(); let p = o && Object.getPrototypeOf(o); while (p && p !== Object.prototype) { Object.getOwnPropertyNames(p).forEach(n => s.add(n)); p = Object.getPrototypeOf(p); } return Array.from(s); };
      const o = { viewKeys: Object.keys(v), viewProto: protoNames(v), scopeKeys: v.scope ? (v.scope.keys || []).map(k => (k.modifiers || '') + '+' + k.key) : null };
      for (const k of Object.keys(v)) { const x = v[k]; if (x && typeof x === 'object' && !(x instanceof HTMLElement) && k !== 'app' && k !== 'leaf') { o['k:' + k] = { keys: Object.keys(x).slice(0, 40), proto: protoNames(x).slice(0, 60) }; } }
      return o;`);
    return { collapsedDefault, expanded, internals };
  });

  await step(`s02-clicks-${t}`, async () => {
    const log = {};
    const one = async (name, clickFn, opts) => {
      await reset(t, opts);
      const before = await snap(t);
      const where = await clickFn();
      await sleep(600);
      const after = await snap(t);
      const down = await press(t, 'ArrowDown');
      const down2 = await press(t, 'ArrowDown');
      log[name] = { where, before: { activeLeaf: before.activeLeaf, activeEl: before.activeEl }, after, down, down2 };
    };
    await one('tab', () => c.clickElement(tabSel(t)));
    await one('emptySpace', async () => {
      const r = await c.rect(leafSel(t) + ' .view-content');
      await c.clickAt(r.cx, r.y + r.h - 12);
      return r;
    });
    for (const [i, s] of SECTIONS[t].entries()) {
      await one('section:' + s, async () => {
        const idx = await c.evaluate(H + `return Array.from(document.querySelectorAll(${JSON.stringify(leafSel(t) + ' .tree-item-self')})).findIndex(e => e.textContent.includes(${JSON.stringify(s)}));`);
        return c.clickElement(leafSel(t) + ' .tree-item-self', { index: idx });
      }, { expandUnlinked: i === 1 });
    }
    if (t === 'backlink') {
      await one('fileRow', () => c.clickElement(leafSel(t) + ' .search-result-file-title'));
      await one('fileCollapseIcon', () => c.clickElement(leafSel(t) + ' .search-result-file-title .collapse-icon'));
      await one('matchRow', () => c.clickElement(leafSel(t) + ' .search-result-file-match'));
    } else {
      await one('linkRow', () => c.clickElement(leafSel(t) + ' .outgoing-link-item'));
      await one('matchRow', () => c.clickElement(leafSel(t) + ' .search-result-file-match'), { expandUnlinked: true });
    }
    return log;
  });

  for (const unlinked of [false, true]) {
    await step(`s03-walk-${t}${unlinked ? '-unlinked-open' : ''}`, async () => {
      await reset(t, { expandUnlinked: unlinked });
      await activateByTab(t);
      const log = [{ key: '(tab clicked)', ...(await snap(t)) }];
      const slim = (s) => ({ key: s.key, prevented: s.seen.map(k => k.prevented), ring: s.ring, activeLeaf: s.activeLeaf, activeFile: s.activeFile });
      for (let i = 0; i < 14; i++) log.push(slim(await press(t, 'ArrowDown')));
      for (let i = 0; i < 3; i++) log.push(slim(await press(t, 'ArrowUp')));
      for (const k of ['Home', 'End', 'PageUp', 'PageDown']) log.push(slim(await press(t, k)));
      // Up with no ring, from a fresh pane.
      await reset(t, { expandUnlinked: unlinked });
      await activateByTab(t);
      log.push({ note: 'fresh pane' });
      log.push(slim(await press(t, 'ArrowUp')));
      log.push(slim(await press(t, 'ArrowUp')));
      return { log };
    });
  }

  await step(`s04-left-right-${t}`, async () => {
    const log = {};
    for (const want of TARGETS[t]) {
      const name = want.kind + ':' + want.text;
      try {
        await reset(t, { expandUnlinked: !!want.expandUnlinked });
        await activateByTab(t);
        const path = await downTo(t, want);
        const seq = [];
        for (const k of ['ArrowLeft', 'ArrowLeft', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowDown']) seq.push(await press(t, k));
        log[name] = { path: path.length, seq };
      } catch (e) { log[name] = { error: String(e) }; }
    }
    return log;
  });

  await step(`s05-activate-${t}`, async () => {
    const log = {};
    for (const want of TARGETS[t]) {
      for (const [key, mods] of [['Enter'], ['Enter', { ctrl: true }], ['Enter', { shift: true }], ['Space']]) {
        const name = want.kind + ':' + want.text + ' / ' + (mods ? Object.keys(mods)[0] + '+' : '') + key;
        try {
          await reset(t, { expandUnlinked: !!want.expandUnlinked });
          await activateByTab(t);
          await downTo(t, want);
          const before = await snap(t);
          const after = await press(t, key, mods);
          await sleep(500);
          const settled = await snap(t);
          const next = await press(t, 'ArrowDown');
          log[name] = { before: { ring: before.ring, rows: before.rows }, after, settled: { activeLeaf: settled.activeLeaf, activeFile: settled.activeFile, md: settled.md, activeEl: settled.activeEl, files: settled.files }, next: { ring: next.ring, prevented: next.seen.map(k => k.prevented), activeLeaf: next.activeLeaf, activeEl: next.activeEl } };
        } catch (e) { log[name] = { error: String(e) }; }
        // An unresolved link's Enter may have created Missing.md: put the vault back.
        await c.evaluate(`const f = app.vault.getAbstractFileByPath('Missing.md'); if (f) { app.workspace.getLeavesOfType('markdown').forEach(l => { if (l.view.file === f) l.detach(); }); await app.vault.delete(f); } return true;`);
      }
    }
    return log;
  });

  await step(`s06-escape-tab-${t}`, async () => {
    const log = {};
    for (const k of ['Escape', 'Tab']) {
      await reset(t);
      await activateByTab(t);
      const down = await press(t, 'ArrowDown');
      const pressed = await press(t, k);
      const after = await press(t, 'ArrowDown');
      log[k] = { down: { ring: down.ring }, pressed, after };
    }
    // A row ringed, then the editor clicked, then the dock tab again: does the ring come back?
    await reset(t);
    await activateByTab(t);
    await press(t, 'ArrowDown'); await press(t, 'ArrowDown');
    const ringed = await snap(t);
    await c.clickElement('.mod-root .workspace-leaf.mod-active .cm-content, .mod-root .cm-content');
    await sleep(400);
    const editor = await snap(t);
    const typed = await press(t, 'ArrowDown');
    await activateByTab(t);
    const back = await snap(t);
    const backDown = await press(t, 'ArrowDown');
    log.leaveAndReturn = { ringed: ringed.ring, editor, typedInEditor: { activeLeaf: typed.activeLeaf, ring: typed.ring, cursor: typed.md }, back: { ring: back.ring, activeLeaf: back.activeLeaf }, backDown: { ring: backDown.ring } };
    return log;
  });

  await step(`s07-ring-style-${t}`, async () => {
    await reset(t);
    await activateByTab(t);
    await downTo(t, t === 'backlink' ? { kind: 'match' } : { kind: 'link' });
    const match = await c.evaluate(H + `
      const p = paneOf(${JSON.stringify(t)}); const el = p.querySelector('.has-focus'); if (!el) return null;
      const s = getComputedStyle(el); const o = {}; for (const k of ['box-shadow', 'outline', 'background-color', 'color', 'border-radius']) o[k] = s.getPropertyValue(k);
      const rules = []; const walk = (list) => { for (const r of Array.from(list)) { if (r.cssRules && !r.selectorText) walk(r.cssRules); else if (r.selectorText && /has-focus/.test(r.selectorText) && /search-result|tree-item|outgoing/.test(r.selectorText)) rules.push({ selector: r.selectorText, decl: r.style.cssText }); } };
      for (const sh of Array.from(document.styleSheets)) { try { walk(sh.cssRules); } catch {} }
      return { cls: el.className, style: o, rules: rules.slice(0, 20) };`);
    return { match };
  });
}

// Second pass (run with ONLY=s08): the first run found the arrows dead in
// both panes with the leaf active. The keyboard's other ways in: the
// `keydown` listeners on the pane and its ancestors (`getEventListeners`),
// the leaf's own scope, and the Backlinks pane's search filter, whose field
// the Search pane's arrows hang off.
for (const t of ['backlink', 'outgoing-link']) {
  await step(`s08-listeners-${t}`, async () => {
    await reset(t, { expandUnlinked: true });
    await activateByTab(t);
    const r = await c.send('Runtime.evaluate', { includeCommandLineAPI: true, returnByValue: true, expression: `(() => {
      const leaf = app.workspace.getLeavesOfType(${JSON.stringify(t)})[0];
      const out = {};
      const pick = (n) => { const ls = getEventListeners(n); const o = {}; for (const k of ['keydown', 'keyup', 'keypress', 'focus', 'focusin', 'click']) if (ls[k]) o[k] = ls[k].length; return o; };
      let n = leaf.view.containerEl.querySelector('.search-result-file-match, .outgoing-link-item, .tree-item-self'); let depth = 0;
      while (n && depth < 30) { const p = pick(n); if (Object.keys(p).length) out[depth + ':' + n.tagName + '.' + (typeof n.className === 'string' ? n.className.split(' ').slice(0, 3).join('.') : '')] = p; n = n.parentElement; depth++; }
      out.window = pick(window); out.document = pick(document);
      const sc = leaf.view.scope; out.viewScope = sc ? (sc.keys || []).map(k => String(k.modifiers) + '+' + k.key) : null;
      out.tabindexed = Array.from(leaf.view.containerEl.querySelectorAll('[tabindex]')).map(e => e.tagName + '.' + e.className.split(' ')[0] + '=' + e.getAttribute('tabindex')).slice(0, 20);
      return out; })()` });
    return { listeners: r.result.value };
  });
}

await step('s08-filter-backlink', async () => {
  const t = 'backlink';
  const log = [];
  await reset(t, { expandUnlinked: true });
  await activateByTab(t);
  await c.clickElement(leafSel(t) + ' .clickable-icon[aria-label="Show search filter"]');
  await sleep(500);
  log.push({ key: '(filter shown)', ...(await snap(t)) });
  for (const k of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Enter']) log.push(await press(t, k));
  await reset(t, { expandUnlinked: true });
  await activateByTab(t);
  // The filter is still shown from above (it is the leaf's state, reset or not): type in it.
  await c.evaluate(H + `const i = paneOf('backlink').querySelector('input[type=search]'); if (i) i.focus(); return !!i;`);
  await c.typeText('link');
  await sleep(800);
  log.push({ key: '(typed link)', ...(await snap(t)) });
  for (const k of ['ArrowDown', 'ArrowDown', 'Enter']) log.push(await press(t, k));
  await c.evaluate(H + `leafOf('backlink').view.backlink.setShowSearch && leafOf('backlink').view.backlink.setShowSearch(false); return true;`);
  return { log };
});

// Third pass (ONLY=s09): from the editor holding the keyboard, what the dock
// tab's click does to it, whether the arrows then still move the caret, and
// where Escape and a second Down go.
for (const t of ['backlink', 'outgoing-link']) {
  await step(`s09-from-editor-${t}`, async () => {
    await reset(t, { expandUnlinked: true });
    await c.clickElement('.mod-root .cm-content');
    await sleep(400);
    const slim = (s) => ({ key: s.key, prevented: s.seen ? s.seen.map(k => k.prevented) : null, activeLeaf: s.activeLeaf, activeEl: s.activeEl, ring: s.ring, cursor: s.md.map(m => m.cursor) });
    const log = [];
    log.push(slim({ key: '(editor clicked)', ...(await snap(t)) }));
    log.push(slim(await press(t, 'ArrowDown')));
    await activateByTab(t);
    log.push(slim({ key: '(tab clicked)', seen: await keysSeen(), ...(await snap(t)) }));
    for (const k of ['ArrowDown', 'ArrowUp', 'End', 'Enter', 'Space']) log.push(slim(await press(t, k)));
    log.push(slim(await press(t, 'Escape')));
    log.push(slim(await press(t, 'ArrowDown')));
    // A section header clicked from the editor: the same?
    await c.clickElement('.mod-root .cm-content');
    await sleep(300);
    await c.clickElement(leafSel(t) + ' .tree-item-self');
    await sleep(400);
    log.push(slim({ key: '(section header clicked)', seen: await keysSeen(), ...(await snap(t)) }));
    log.push(slim(await press(t, 'ArrowDown')));
    log.push(slim(await press(t, 'Escape')));
    return { log };
  });
}

out.versionAtEnd = await titleAndVersion();
out.finishedAt = new Date().toISOString();
save();
c.close();
process.exit(0);
