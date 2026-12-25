// `workspace.on('file-open')` and `workspace.on('active-leaf-change')`
// (2026-12-25): which fires, with what, and in what order. A throwaway plugin
// written by the fixtures records both, with `layout-change`, the vault's
// `rename` and `delete` and `onLayoutReady`, each with what
// `workspace.getActiveFile()` and `workspace.activeLeaf` say as it fires.
//
//   s00  context: the plugin loaded, the leaves
//   s01  a file opened in the active tab (a real click on its Files row), the
//        open file clicked again, a link followed in the same tab, a canvas
//   s02  a file opened in a new tab; the two tabs clicked in turn; two tabs on
//        the same file clicked in turn
//   s03  views without a file: the graph (in the note's tab and in one of its
//        own) and an empty tab opened, left for a
//        note's tab and come back to
//   s04  closing: the active tab of two, an inactive one, the last one
//   s05  the open file renamed, another file renamed, the open file deleted
//        (alone, and with a second tab)
//   s06  the same file in a split, and the two panes clicked in turn
//   s07  a sidebar pane made active and the note clicked again; a click in the
//        note that is already active; reading view toggled; a new note
//   s08  start-up (`app:reload` with the plugin on): one note, two tabs, an
//        empty tab, the graph active, a sidebar pane active
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const MAIN = `const { Plugin } = require('obsidian');
module.exports = class extends Plugin {
  onload() {
    const log = window.__ws = window.__ws || { events: [], n: 0, loaded: 0 };
    log.loaded++;
    const ws = this.app.workspace;
    const leaf = (l) => l ? { id: l.id, type: l.view && l.view.getViewType(), file: l.view && l.view.file ? l.view.file.path : null, root: l.getRoot() === ws.rootSplit } : null;
    const push = (e) => { e.n = ++log.n; const f = ws.getActiveFile(); e.activeFile = f ? f.path : null; e.activeLeaf = leaf(ws.activeLeaf); if (!ws.layoutReady) e.beforeLayoutReady = true; log.events.push(e); };
    this.registerEvent(ws.on('file-open', (file) => push({ event: 'file-open', file: file ? file.path : null })));
    this.registerEvent(ws.on('active-leaf-change', (l) => push({ event: 'active-leaf-change', leaf: leaf(l) })));
    this.registerEvent(ws.on('layout-change', () => push({ event: 'layout-change' })));
    this.registerEvent(this.app.vault.on('rename', (f, old) => push({ event: 'rename', file: f.path, old })));
    this.registerEvent(this.app.vault.on('delete', (f) => push({ event: 'delete', file: f.path })));
    ws.onLayoutReady(() => push({ event: '(layout-ready)' }));
  }
};
`;
const ID = 'probe-ws';
const manifest = JSON.stringify({ id: ID, name: ID, version: '0.1.0', minAppVersion: '1.0.0', description: 'Workspace events for a probe.', author: 'Scoria probe', isDesktopOnly: false }, null, 2) + '\n';
const files = { 'A.md': 'A links to [[B]].\n', 'B.md': 'B\n', 'C.md': 'C\n', 'D.md': 'D\n', 'Board.canvas': '{"nodes":[],"edges":[]}\n' };
const config = { 'app.json': { livePreview: true, promptDelete: false }, 'community-plugins.json': [ID], [`plugins/${ID}/main.js`]: MAIN, [`plugins/${ID}/manifest.json`]: manifest };

const p = await probe('workspace-events', { files, config });
const { c, ev } = p;
const EXPLORER = '.workspace-leaf-content[data-type="file-explorer"]';
const row = (path) => `${EXPLORER} .nav-file-title[data-path="${path}"]`;
const TAB = '.mod-root .workspace-tab-header';
/** One line an event: what the tables in the specification are written from. */
const line = (e) => e.event === 'file-open' ? `file-open(${e.file})`
  : e.event === 'active-leaf-change' ? `active-leaf-change(${e.leaf ? `${e.leaf.type}${e.leaf.file ? ' ' + e.leaf.file : ''}${e.leaf.root ? '' : ' [sidebar]'}` : null})`
  : e.event === 'rename' ? `rename(${e.old} -> ${e.file})` : e.event === 'delete' ? `delete(${e.file})` : e.event;
const taken = () => ev(`const e = window.__ws.events; window.__ws.events = []; return e;`);
const state = () => ev(`const f = app.workspace.getActiveFile(); return { leaves: leaves(), activeFile: f ? f.path : null, activeLeaf: app.workspace.activeLeaf ? app.workspace.activeLeaf.view.getViewType() : null };`);
/** Runs `fn` from a settled workspace and keeps the events it caused. */
const act = async (o, name, fn) => {
  await sleep(500); await taken();
  const r = o[name] = { before: await state() };
  r.did = await fn();
  await sleep(900);
  r.events = await taken(); r.order = r.events.map(line); r.after = await state();
};
const run = (js) => ev(`${js}; return true;`);
const cmd = (id) => run(`app.commands.executeCommandById(${JSON.stringify(id)})`);
const openTab = (path) => run(`await app.workspace.getLeaf('tab').openFile(app.vault.getAbstractFileByPath(${JSON.stringify(path)}))`);
const clickTab = async (index) => !!await c.clickElement(TAB, { index });
const clickNote = async (index = 0) => !!await c.clickElement('.mod-root .workspace-leaf .cm-content', { index });

await p.step('s00', async () => { await p.open('A.md'); return ev(`return { loaded: window.__ws && window.__ws.loaded, enabled: Array.from(app.plugins.enabledPlugins), leaves: leaves() };`); });

await p.step('s01', async (o) => {
  await p.open('A.md');
  await act(o, 'otherFileSameTab', async () => !!await c.clickElement(row('B.md')));
  await act(o, 'sameFileAgain', async () => !!await c.clickElement(row('B.md')));
  await p.open('A.md');
  await act(o, 'linkSameTab', () => run(`await app.workspace.openLinkText('B', 'A.md')`));
  await act(o, 'canvasSameTab', async () => !!await c.clickElement(row('Board.canvas')));
  await act(o, 'noteAfterCanvas', async () => !!await c.clickElement(row('A.md')));
});

await p.step('s02', async (o) => {
  await p.open('A.md');
  await act(o, 'newTab', () => openTab('B.md'));
  await act(o, 'clickFirstTab', () => clickTab(0));
  await act(o, 'clickSecondTab', () => clickTab(1));
  await p.open('A.md');
  await act(o, 'newTabByCtrlClick', async () => !!await c.clickElement(row('C.md'), { mods: { ctrl: true } }));
  await p.open('A.md');
  await act(o, 'sameFileNewTab', () => openTab('A.md'));
  await act(o, 'sameFileClickFirstTab', () => clickTab(0));
  await act(o, 'sameFileClickSecondTab', () => clickTab(1));
});

await p.step('s03', async (o) => {
  await p.open('A.md');
  // `graph:open` takes the note's own tab; a tab of its own is asked of the workspace.
  await act(o, 'graphSameTab', () => cmd('graph:open'));
  await p.open('A.md');
  await act(o, 'graphNewTab', () => run(`const l = app.workspace.getLeaf('tab'); await l.setViewState({ type: 'graph', active: true }); app.workspace.setActiveLeaf(l, { focus: true })`));
  await act(o, 'noteTabFromGraph', () => clickTab(0));
  await act(o, 'graphTabFromNote', () => clickTab(1));
  await p.open('A.md');
  await act(o, 'emptyTabOpened', () => cmd('workspace:new-tab'));
  await act(o, 'noteTabFromEmpty', () => clickTab(0));
  await act(o, 'emptyTabFromNote', () => clickTab(1));
  await act(o, 'fileIntoEmptyTab', async () => !!await c.clickElement(row('C.md')));
});

await p.step('s04', async (o) => {
  await p.open('A.md'); await openTab('B.md');
  await act(o, 'closeActiveOfTwo', () => cmd('workspace:close'));
  await p.open('A.md'); await openTab('B.md');
  await act(o, 'closeInactiveOfTwo', () => run(`let first; app.workspace.iterateRootLeaves((l) => { first = first || l; }); first.detach()`));
  await p.open('A.md'); await openTab('A.md');
  await act(o, 'closeActiveOfTwoSameFile', () => cmd('workspace:close'));
  await p.open('A.md');
  await act(o, 'closeLast', () => cmd('workspace:close'));
  await act(o, 'closeEmptyLast', () => cmd('workspace:close'));
  await act(o, 'fileAfterLastClosed', async () => !!await c.clickElement(row('A.md')));
});

await p.step('s05', async (o) => {
  const rename = (from, to) => run(`await app.fileManager.renameFile(app.vault.getAbstractFileByPath(${JSON.stringify(from)}), ${JSON.stringify(to)})`);
  await p.open('A.md');
  await act(o, 'renameOpen', () => rename('A.md', 'A2.md'));
  await act(o, 'renameOpenBack', () => rename('A2.md', 'A.md'));
  await act(o, 'renameOther', () => rename('D.md', 'D2.md'));
  await rename('D2.md', 'D.md');
  await p.open('D.md');
  await act(o, 'deleteOpenAlone', () => run(`await app.vault.delete(app.vault.getAbstractFileByPath('D.md'))`));
  await p.reseed('D.md', 'D\n');
  await p.open('A.md'); await openTab('D.md');
  await act(o, 'deleteOpenWithOtherTab', () => run(`await app.vault.delete(app.vault.getAbstractFileByPath('D.md'))`));
  await p.reseed('D.md', 'D\n');
  await p.open('A.md'); await openTab('D.md'); await clickTab(0);
  await act(o, 'deleteOpenInInactiveTab', () => run(`await app.vault.delete(app.vault.getAbstractFileByPath('D.md'))`));
  await p.reseed('D.md', 'D\n');
});

await p.step('s06', async (o) => {
  await p.open('A.md');
  await act(o, 'splitSameFile', () => cmd('workspace:split-vertical'));
  await act(o, 'clickFirstPane', () => clickNote(0));
  await act(o, 'clickSecondPane', () => clickNote(1));
  await act(o, 'otherFileInSecondPane', async () => !!await c.clickElement(row('B.md')));
  await act(o, 'clickFirstPaneOtherFile', () => clickNote(0));
});

await p.step('s07', async (o) => {
  await p.open('A.md');
  await act(o, 'explorerMadeActive', () => run(`app.workspace.setActiveLeaf(app.workspace.getLeavesOfType('file-explorer')[0], { focus: true })`));
  await act(o, 'noteClickedAfterSidebar', () => clickNote(0));
  await act(o, 'explorerClicked', async () => { const r = await c.rect(`${EXPLORER} .nav-files-container`); if (!r) return false; await c.clickAt(r.x + r.w / 2, r.y + r.h - 12); return true; });
  await act(o, 'noteClickedAfterExplorerClick', () => clickNote(0));
  await act(o, 'activeNoteClicked', () => clickNote(0));
  await act(o, 'readingView', () => cmd('markdown:toggle-preview'));
  await act(o, 'editingView', () => cmd('markdown:toggle-preview'));
  await act(o, 'newNote', () => cmd('file-explorer:new-file'));
  await run(`const f = app.workspace.getActiveFile(); if (f && /^Untitled/.test(f.path)) await app.vault.delete(f)`);
});

// Start-up: the workspace is saved, the app reloaded with the plugin on, and
// what the new page's plugin recorded is read once the layout is ready.
const reload = async (o, name, arrange) => {
  await arrange();
  await run(`await app.workspace.saveLayout()`); await sleep(800);
  const r = o[name] = { before: await state() };
  await c.evaluate(`setTimeout(() => app.commands.executeCommandById('app:reload'), 50); return true;`).catch(() => null);
  await sleep(2500);
  for (let i = 0; i < 80; i++) {
    const ready = await c.evaluate(`return typeof app !== 'undefined' && !!app.workspace && app.workspace.layoutReady === true && !!window.__ws;`).catch(() => false);
    if (ready) break; await sleep(250);
  }
  await sleep(2500);
  r.events = await taken(); r.order = r.events.map((e) => (e.beforeLayoutReady ? '' : '+ ') + line(e)); r.after = await state();
};
await p.step('s08', async (o) => {
  await reload(o, 'oneNote', () => p.open('A.md'));
  await reload(o, 'twoTabsSecondActive', async () => { await p.open('A.md'); await openTab('B.md'); });
  await reload(o, 'twoTabsFirstActive', async () => { await p.open('A.md'); await openTab('B.md'); await clickTab(0); });
  await reload(o, 'emptyTab', async () => { await p.open('A.md'); await cmd('workspace:close'); });
  await reload(o, 'graphActive', async () => { await p.open('A.md'); await cmd('graph:open'); });
  await reload(o, 'sidebarActive', async () => { await p.open('A.md'); await run(`app.workspace.setActiveLeaf(app.workspace.getLeavesOfType('file-explorer')[0], { focus: true })`); });
  await p.open('A.md');
});
await p.end();
