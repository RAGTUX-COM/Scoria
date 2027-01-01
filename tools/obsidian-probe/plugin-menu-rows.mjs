// Where a plugin's menu rows land (2026-12-24). Two throwaway plugins written
// by the fixtures, `probe-aa` and `probe-zz`, each add rows on `file-menu` and
// `editor-menu`: one per known section, one with a section no menu has, one
// with none; the rows' titles name the plugin and the section. `probe-zz` is first in
// `community-plugins.json`, so load order and id order differ.
//
//   s00  context: the plugins loaded, in what order
//   s01  the file menu: a note's and a folder's row in Files, the view header's
//        More options, the tab's
//   s02  the editor menu: plain text, a selection, a link
//   s03  a right click outside a selection, inside it, and with none: what
//        `editor.getSelection()`, `getCursor()` and `listSelections()` say as
//        the event fires, and the same after the menu is up
//   s04  the plugins loaded the other way round: the order again
//   s05  (2026-12-25) an external link's and a dangling link's menu, in the
//        editor and in the reading view
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const SECTIONS = ['open', 'action', 'system', 'danger', 'info', 'view', 'pane', 'clipboard', 'selection', 'selection-link', 'selection.format', 'title', '', 'probe-unknown', null];
const main = (id) => `const { Plugin } = require('obsidian');
module.exports = class extends Plugin {
  onload() {
    const log = window.__probe = window.__probe || { loaded: [], events: [] };
    log.loaded.push('${id}');
    const rows = (menu, kind) => { for (const s of window.__sections || ${JSON.stringify(SECTIONS)}) menu.addItem((i) => { i.setTitle('${id} ' + (s === null ? 'none' : s === '' ? 'empty' : s)).setIcon('star'); if (s !== null) i.setSection(s); }); };
    this.registerEvent(this.app.workspace.on('file-menu', (menu, file, source) => { log.events.push({ id: '${id}', event: 'file-menu', path: file.path, source }); rows(menu); }));
    this.registerEvent(this.app.workspace.on('editor-menu', (menu, editor, info) => { log.events.push({ id: '${id}', event: 'editor-menu', selection: editor.getSelection(), cursor: editor.getCursor(), selections: editor.listSelections(), file: info.file && info.file.path }); rows(menu); }));
  }
};
`;
const manifest = (id) => JSON.stringify({ id, name: id, version: '0.1.0', minAppVersion: '1.0.0', description: 'Menu rows for a probe.', author: 'Scoria probe', isDesktopOnly: false }, null, 2) + '\n';
const NOTE = 'First line with some words.\n\nSecond line with a [[Target]] link.\n\nThird line of plain words.\n';
const files = { 'Note.md': NOTE, 'Target.md': 'target\n', 'Folder/In.md': 'in\n', 'Links.md': 'One [site](https://example.invalid/) link.\n\nOne [[Nowhere]] link.\n\nOne [[Target]] link.\n' };
const config = { 'app.json': { livePreview: true }, 'community-plugins.json': ['probe-zz', 'probe-aa'] };
for (const id of ['probe-aa', 'probe-zz']) { config[`plugins/${id}/main.js`] = main(id); config[`plugins/${id}/manifest.json`] = manifest(id); }

const p = await probe('plugin-menu-rows', { files, config });
const { c, ev } = p;
const EXPLORER = '.workspace-leaf-content[data-type="file-explorer"]';
const closeMenu = async () => { await c.pressKey('Escape'); await sleep(300); };
const events = () => ev(`const e = window.__probe.events; window.__probe.events = []; return e;`);
const menu = async (o) => { o.events = await events(); o.rows = (await ev(`return menus()[0] || null;`)); if (o.rows) o.outline = o.rows.map((r) => r === '---' ? r : `${r.title}${r.title.startsWith('probe-') ? '' : ` [${r.section}]`}`); };
const sections = (s) => ev(`window.__sections = ${JSON.stringify(s)}; return true;`);

await p.step('s00', () => ev(`return { loaded: window.__probe && window.__probe.loaded, enabled: Array.from(app.plugins.enabledPlugins), plugins: Object.keys(app.plugins.plugins) };`));
const fileMenus = async (o) => {
  await p.open('Note.md'); await events();
  const cases = {
    fileRow: () => c.rightClickElement(`${EXPLORER} .nav-file-title[data-path="Note.md"]`),
    folderRow: () => c.rightClickElement(`${EXPLORER} .nav-folder-title[data-path="Folder"]`),
    moreOptions: () => c.clickElement('.workspace-leaf.mod-active .view-action[aria-label="More options"]'),
    tab: () => c.rightClickElement('.mod-root .workspace-tab-header.is-active'),
  };
  for (const [name, fn] of Object.entries(cases)) { o[name] = {}; o[name].target = !!await fn(); await sleep(600); await menu(o[name]); await closeMenu(); }
};
await p.step('s01', fileMenus);
await p.step('s01-one-each', async (o) => { await sections(['action', 'probe-unknown', null]); await fileMenus(o); await sections(SECTIONS); });
const rightClick = async (line, ch) => { const r = await p.point(line, ch); await c.clickAt(r.x, r.y, { button: 'right' }); await sleep(600); };
const select = (a, b) => ev(`editor().setSelection(${JSON.stringify(a)}, ${JSON.stringify(b)}); editor().focus(); return true;`);
const editorCases = async (o) => {
  for (const [name, sel, at] of [['plain', null, [4, 8]], ['selection', [{ line: 0, ch: 0 }, { line: 0, ch: 10 }], [0, 4]], ['link', null, [2, 23]]]) {
    await p.open('Note.md'); await select(...(sel || [{ line: 0, ch: 0 }, { line: 0, ch: 0 }])); await events();
    o[name] = {}; await rightClick(...at); await menu(o[name]); await closeMenu();
  }
};
await p.step('s02', editorCases);
await p.step('s02-one-each', async (o) => { await sections(['clipboard', 'probe-unknown', null]); await editorCases(o); });
await p.step('s03', async (o) => {
  for (const [name, sel, at] of [
    ['outside', [{ line: 0, ch: 0 }, { line: 0, ch: 10 }], [4, 8]], ['outsideSameLine', [{ line: 0, ch: 0 }, { line: 0, ch: 5 }], [0, 18]],
    ['inside', [{ line: 0, ch: 0 }, { line: 0, ch: 10 }], [0, 4]], ['insideBackwards', [{ line: 0, ch: 10 }, { line: 0, ch: 0 }], [0, 4]], ['none', [{ line: 0, ch: 0 }, { line: 0, ch: 0 }], [4, 8]],
  ]) for (const mode of ['live', 'source']) {
    await p.open('Note.md', mode); await select(...sel); await events();
    const r = o[`${name}-${mode}`] = { selected: sel, clickedAt: at }; await rightClick(...at);
    r.events = (await events()).filter((e) => e.id === 'probe-aa');
    // Whether the event comes before the caret has moved is a race: ask it again.
    if (/^outside/.test(name)) { r.again = []; for (let i = 0; i < 6; i++) { await closeMenu(); await select(...sel); await events(); await rightClick(...at); r.again.push((await events()).filter((e) => e.id === 'probe-aa').map((e) => e.selection || 'nothing')[0]); } } r.menuUp = await ev(`return { caret: caret(), copy: (menus()[0] || []).find((x) => x.title === 'Copy'), search: (menus()[0] || []).map((x) => x.title).filter((t) => /^Search for/.test(t || '')) };`);
    await closeMenu(); r.closed = await ev(`return caret();`);
  }
});
await p.step('s04', async (o) => {
  await ev(`await app.plugins.disablePlugin('probe-zz'); await app.plugins.disablePlugin('probe-aa'); window.__probe.loaded = []; await app.plugins.enablePlugin('probe-aa'); await app.plugins.enablePlugin('probe-zz'); return true;`);
  o.loaded = await ev(`return window.__probe.loaded;`); await sections(['action', 'probe-unknown', null]);
  await fileMenus(o);
});
await p.step('s05', async (o) => {
  for (const [name, at] of [['external', [0, 6]], ['dangling', [2, 8]]]) { await p.open('Links.md'); await events(); o[name] = {}; await rightClick(...at); await menu(o[name]); await closeMenu(); }
  await p.open('Links.md', 'preview');
  for (const [name, sel] of [['external', 'a.external-link'], ['dangling', 'a.internal-link.is-unresolved'], ['resolved', 'a.internal-link:not(.is-unresolved)']]) { await events(); const r = o[`${name}Reading`] = {}; await c.rightClickElement(`.workspace-leaf.mod-active .markdown-reading-view ${sel}`); await sleep(600); await menu(r); await closeMenu(); }
});
await p.end();
