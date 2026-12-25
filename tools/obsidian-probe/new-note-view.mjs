// A new note's focus and view (2026-12-24), beside new-note-tab.mjs, which read
// the tab: with `showInlineTitle` on and off, and under `defaultViewMode`
// source and preview.
//
//   s01  every way to make a note, under each pair of settings: the mode the
//        note opens in, the focus (element, and the Files row in rename if
//        any), then `Named` typed and Enter: the files, the focus, the text
//   s02  `file-explorer:new-file-in-new-pane`: the split tree before and after
//   s03  the control for s01: an existing note opened in a new tab (from its Files
//        row's menu) under each view mode, to show that the setting took
//
// The settings are set with `app.vault.setConfig`, which is what their rows
// call. Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const p = await probe('new-note-view', { files: { 'Plan.md': 'plan\n', 'Sub/Inner.md': 'inner\n' } });
const { c, ev } = p;
const EXPLORER = '.workspace-leaf-content[data-type="file-explorer"]';
const command = (id) => ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`);
const WAYS = {
  headerButton: async () => { if (!await c.clickElement(`${EXPLORER} .nav-action-button[aria-label="New note"]`)) throw new Error('no button'); },
  folderMenu: async () => { await c.rightClickElement(`${EXPLORER} .nav-folder-title[data-path="Sub"]`); await sleep(500); if (!await p.pickMenu('New note')) throw new Error('no row'); },
  'file-explorer:new-file': () => command('file-explorer:new-file'),
  'file-explorer:new-file-in-current-tab': () => command('file-explorer:new-file-in-current-tab'),
  'file-explorer:new-file-in-new-pane': () => command('file-explorer:new-file-in-new-pane'),
};
const read = () => ev(`return { leaves: leaves(), focus: focus(), caret: caret(), renaming: Array.from(document.querySelectorAll('.is-being-renamed')).map((e) => ({ cls: cls(e), path: e.getAttribute('data-path'), selection: String(getSelection()) })), inlineTitle: Array.from(document.querySelectorAll('.workspace-leaf.mod-active .inline-title')).map((e) => ({ text: txt(e), shown: shown(e) })), headerTitleEditable: Array.from(document.querySelectorAll('.workspace-leaf.mod-active .view-header-title')).map((e) => e.getAttribute('contenteditable')), modals: modals() };`);
const split = () => ev(`const w = (n) => n.children ? { split: n.direction || n.type, children: n.children.map(w) } : { leaf: n.view.getViewType(), file: n.view.file ? n.view.file.path : null, active: n === app.workspace.activeLeaf }; return w(app.workspace.rootSplit);`);
const clean = async () => {
  await ev(`for (const f of app.vault.getMarkdownFiles()) if (!['Plan.md', 'Sub/Inner.md'].includes(f.path)) await app.vault.delete(f); return true;`);
  await p.open('Plan.md');
};
for (const inline of [true, false]) for (const view of ['source', 'preview']) {
  await p.step(`s01-inline-${inline ? 'on' : 'off'}-${view}`, async (o) => {
    await ev(`app.vault.setConfig('showInlineTitle', ${inline}); app.vault.setConfig('defaultViewMode', ${JSON.stringify(view)}); return true;`);
    await sleep(600);
    for (const [name, way] of Object.entries(WAYS)) {
      await clean();
      const r = o[name] = {};
      try {
        await way(); await sleep(1300);
        r.made = await read();
        await c.typeText('Named'); await sleep(300); r.typed = await read();
        await c.pressKey('Enter'); await sleep(2500);
        r.entered = await read(); r.files = p.tree();
      } catch (e) { r.error = String(e); }
      await c.pressKey('Escape'); await sleep(200);
    }
    o.appJson = p.read('.obsidian/app.json');
  });
}
await p.step('s02', async (o) => {
  await ev(`app.vault.setConfig('showInlineTitle', true); app.vault.setConfig('defaultViewMode', 'source'); return true;`);
  await clean(); o.before = await split();
  await command('file-explorer:new-file-in-new-pane'); await sleep(1300);
  o.after = await split(); o.rects = await ev(`return Array.from(document.querySelectorAll('.mod-root .workspace-tabs')).map((e) => ({ ...box(e), title: txt(e.querySelector('.workspace-tab-header.is-active .workspace-tab-header-inner-title')) }));`);
  o.name = await ev(`return app.commands.commands['file-explorer:new-file-in-new-pane'].name;`);
});
await p.step('s03', async (o) => {
  for (const view of ['source', 'preview']) {
    await ev(`app.vault.setConfig('showInlineTitle', true); app.vault.setConfig('defaultViewMode', ${JSON.stringify(view)}); return true;`); await sleep(600);
    await clean();
    await c.rightClickElement(`${EXPLORER} .nav-file-title[data-path="Plan.md"]`); await sleep(500);
    if (!await p.pickMenu('Open in new tab')) throw new Error('no row');
    await sleep(1300); const existing = await read();
    await command('file-explorer:new-file'); await sleep(1300);
    o[view] = { existing: existing.leaves, thenNew: (await read()).leaves };
  }
});
await p.end();
