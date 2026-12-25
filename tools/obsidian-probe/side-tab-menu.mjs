// The right-click menu of a sidebar tab's header, for every pane type, and
// what each of its rows does (2026-12-25). `tab-header-menu.mjs` `s09` read
// the rows on Backlinks, Outline and Files once each; this reads them on every
// pane, in each state a side tab can be in, and clicks them.
//
//   t00  the docks: which leaves, in which order, and each header's markup
//   t01  every pane's menu in three states: not the tab its group shows, the
//        tab shown, and the active leaf (its header clicked first)
//   t02  Close on each pane: the dock's leaves and `currentTab` after, the
//        header shown, the focus; then the pane's own command: where the
//        leaf comes back and whether the dock opens
//   t03  Close on every tab of a dock, one by one: what an emptied dock is
//   t04  Pin on a side tab: the leaf's bytes, the header, the menu after, the
//        pane still following the active note, Mod+W in it, Unpin
//   t05  Split down on a side tab, then Close on the new one; Split right
//        clicked though disabled
//   t06  Move to new window on a side tab: the windows, the layout, and the
//        window closed again
//   t07  Link with tab... picked on a side tab, then a press on a main tab
//   t08  what a quit writes: `workspace.json` with a pane closed and one pinned
//
// Phases: fixtures | run
import fs from 'node:fs';
import { probe, sleep } from './probe-lib.mjs';
import { pageTargets } from './cdp.mjs';

const p = await probe('side-tab-menu', { files: { 'Alpha.md': '---\nkey: v\n---\n# Alpha\n\n[[Beta]] and a note[^1].\n\n## One\n\n#tag\n\n[^1]: A footnote.\n', 'Beta.md': '# Beta\n\n[[Alpha]]\n' }, config: { 'app.json': { livePreview: true } } });
const { c, ev } = p;

const DOCKS = `
  const side = (n) => n === 'left' ? app.workspace.leftSplit : app.workspace.rightSplit;
  const dockOf = (n) => { const groups = []; const walk = (x) => { if (x.children && x.children.length && x.children[0].view) groups.push({ current: x.currentTab, leaves: x.children.map((l) => l.view.getViewType() + (l.pinned ? ' (pinned)' : '') + (l.group ? ' (group)' : '')) }); else for (const k of x.children || []) walk(k); }; walk(side(n)); return { collapsed: side(n).collapsed, groups }; };
  const docks = () => ({ left: dockOf('left'), right: dockOf('right') });
  const header = (type) => document.querySelector('.mod-sidedock .workspace-tab-header[data-type="' + type + '"]');
  const leafOf = (type) => app.workspace.getLeavesOfType(type).find((l) => l.getRoot() !== app.workspace.rootSplit);
`;
const dv = (js) => ev(DOCKS + js);
const TYPES = { left: ['file-explorer', 'search', 'bookmarks'], right: ['backlink', 'outgoing-link', 'tag', 'all-properties', 'outline', 'file-properties', 'footnotes'] };
const COMMANDS = { 'file-explorer': 'file-explorer:open', search: 'global-search:open', bookmarks: 'bookmarks:open', backlink: 'backlink:open', 'outgoing-link': 'outgoing-links:open', tag: 'tag-pane:open', 'all-properties': 'properties:open', outline: 'outline:open', 'file-properties': 'properties:open-local', footnotes: 'footnotes:open' };
const close = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.menu, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(200); } };
/** Both docks open with every pane a leaf, the note Alpha in one root tab, the note the active leaf. */
const reset = async () => {
  await close();
  await p.open('Alpha.md', 'live');
  await dv(`
    app.workspace.leftSplit.expand(); app.workspace.rightSplit.expand();
    for (const l of app.workspace.floatingSplit.children.flatMap((w) => { const o = []; app.workspace.iterateAllLeaves((x) => { if (x.getRoot() === w) o.push(x); }); return o; })) l.detach();
    const want = ${JSON.stringify(TYPES)};
    for (const n of ['left', 'right']) {
      const seen = new Set();
      const all = []; app.workspace.iterateAllLeaves((l) => { if (l.getRoot() === side(n)) all.push(l); });
      for (const l of all) { const t = l.view.getViewType(); if (seen.has(t) || !want[n].includes(t)) l.detach(); else { seen.add(t); if (l.pinned) l.setPinned(false); if (l.group) l.setGroup(null); } }
      for (const t of want[n]) if (!seen.has(t)) { const l = n === 'left' ? app.workspace.getLeftLeaf(false) : app.workspace.getRightLeaf(false); await l.setViewState({ type: t, active: false }); }
    }
    const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); app.workspace.setActiveLeaf(ls[0], { focus: true });
    return true;`);
  await sleep(700);
};
const headerBox = (type) => dv(`const h = header(${JSON.stringify(type)}); if (!h) return null; const b = h.getBoundingClientRect(); return b.width ? { x: b.x + b.width / 2, y: b.y + b.height / 2 } : null;`);
const menuOn = async (type) => {
  const b = await headerBox(type); if (!b) return 'no header';
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  return ev(`return menus()[0] || null;`);
};
const rows = (m) => Array.isArray(m) ? m.map((r) => r.title ? `${r.title}${r.disabled ? ' (disabled)' : ''} [${r.section} ${r.icon}]` : r) : m;
const pick = async (type, row) => { const m = await menuOn(type); const ok = Array.isArray(m) && await p.pickMenu(row); await sleep(700); if (!ok) await close(); return ok; };
const where = () => dv(`const a = app.workspace.activeLeaf; return { docks: docks(), active: a && a.view.getViewType(), focus: focus(), shown: Array.from(document.querySelectorAll('.mod-sidedock .workspace-tab-header.is-active')).map((h) => h.getAttribute('data-type')) };`);
const leafJson = (type) => dv(`const l = leafOf(${JSON.stringify(type)}); if (!l) return null; const find = (n) => n.id === l.id ? n : (n.children || []).map(find).find(Boolean); const lay = app.workspace.getLayout(); return JSON.stringify(find(lay.left) || find(lay.right) || (lay.floating && find(lay.floating)) || null);`);
const headerOf = (type) => dv(`const h = header(${JSON.stringify(type)}); return h && { cls: cls(h), label: h.getAttribute('aria-label'), html: h.outerHTML.replace(/<path[^>]*><\\/path>|<circle[^>]*><\\/circle>|<line[^>]*><\\/line>|<rect[^>]*><\\/rect>|<polyline[^>]*><\\/polyline>/g, '').slice(0, 1400) };`);

await p.step('t00', async (o) => {
  o.commands = await ev(`return Object.fromEntries(${JSON.stringify(Object.values(COMMANDS))}.map((id) => [id, app.commands.commands[id] ? app.commands.commands[id].name : null]));`);
  o.atStart = await where();
  await reset();
  o.afterReset = await where();
  o.headers = {}; for (const t of [...TYPES.left, ...TYPES.right]) o.headers[t] = await headerOf(t);
  o.layoutRight = await dv(`return JSON.stringify(app.workspace.getLayout().right);`);
  o.layoutLeft = await dv(`return JSON.stringify(app.workspace.getLayout().left);`);
});

await p.step('t01', async (o) => {
  await reset();
  for (const [dock, types] of Object.entries(TYPES)) for (const t of types) {
    const r = o[t] = {};
    const other = types.find((x) => x !== t);
    // Not the tab its group shows.
    await dv(`const l = leafOf(${JSON.stringify(other)}); l.parent.selectTab(l); const ls = []; app.workspace.iterateRootLeaves((x) => { ls.push(x); }); app.workspace.setActiveLeaf(ls[0], { focus: true }); return true;`); await sleep(300);
    r.hidden = rows(await menuOn(t)); r.hiddenThen = (await where()).shown; await close();
    // The tab shown, the note still the active leaf.
    await dv(`const l = leafOf(${JSON.stringify(t)}); l.parent.selectTab(l); const ls = []; app.workspace.iterateRootLeaves((x) => { ls.push(x); }); app.workspace.setActiveLeaf(ls[0], { focus: true }); return true;`); await sleep(300);
    r.shown = rows(await menuOn(t)); r.shownActive = (await where()).active; await close();
    // The active leaf: its header clicked.
    const b = await headerBox(t); await c.clickAt(b.x, b.y); await sleep(400);
    r.activeLeaf = (await where()).active;
    r.active = rows(await menuOn(t)); await close();
    void dock;
  }
});

await p.step('t02', async (o) => {
  for (const [dock, types] of Object.entries(TYPES)) for (const t of types) {
    await reset();
    const r = o[t] = {};
    await dv(`const l = leafOf(${JSON.stringify(t)}); l.parent.selectTab(l); return true;`); await sleep(300);
    r.before = (await where()).docks[dock];
    r.closed = await pick(t, 'Close');
    const w = await where(); r.after = w.docks[dock]; r.shown = w.shown; r.active = w.active; r.focus = w.focus && `${w.focus.tag}.${w.focus.cls} in ${w.focus.leaf}`;
    // The dock collapsed, then the pane's command.
    await dv(`side(${JSON.stringify(dock)}).collapse(); return true;`); await sleep(300);
    r.command = COMMANDS[t]; await ev(`app.commands.executeCommandById(${JSON.stringify(COMMANDS[t])}); return true;`); await sleep(900);
    const w2 = await where(); r.afterCommand = w2.docks[dock]; r.otherDock = w2.docks[dock === 'left' ? 'right' : 'left'].groups.map((g) => g.leaves.length); r.shownAfter = w2.shown; r.activeAfter = w2.active; r.root = w2.focus && w2.focus.leaf;
    r.rootLeaves = await ev(`return leaves().map((l) => l.type);`);
  }
  // The command with the leaf there but not shown, and with it shown.
  await reset();
  await dv(`const l = leafOf('backlink'); l.parent.selectTab(l); side('right').collapse(); return true;`); await sleep(300);
  await ev(`app.commands.executeCommandById('outline:open'); return true;`); await sleep(700);
  o.commandOnExisting = await where();
  await ev(`app.commands.executeCommandById('outline:open'); return true;`); await sleep(700);
  o.commandAgain = await where();
});

await p.step('t03', async (o) => {
  for (const [dock, types] of Object.entries(TYPES)) {
    await reset();
    const log = o[dock] = [];
    for (const t of types) {
      const ok = await pick(t, 'Close');
      const w = await where();
      log.push({ closed: t, ok, dock: w.docks[dock], shown: w.shown, active: w.active });
    }
    o[`${dock} emptied`] = await dv(`const s = side(${JSON.stringify(dock)}); const el = s.containerEl; const b = el.getBoundingClientRect(); return { collapsed: s.collapsed, width: b.width, html: el.outerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 1500), layout: JSON.stringify(app.workspace.getLayout()[${JSON.stringify(dock)}]) };`);
    await dv(`side(${JSON.stringify(dock)}).expand(); return true;`); await sleep(500);
    o[`${dock} emptied expanded`] = await dv(`const s = side(${JSON.stringify(dock)}); const el = s.containerEl; const b = el.getBoundingClientRect(); return { collapsed: s.collapsed, width: b.width, text: txt(el).slice(0, 200), html: el.outerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 1500) };`);
    await ev(`app.commands.executeCommandById(${JSON.stringify(COMMANDS[types[1]])}); return true;`); await sleep(900);
    o[`${dock} after a command`] = (await where()).docks[dock];
    o[`${dock} layout after a command`] = await dv(`return JSON.stringify(app.workspace.getLayout()[${JSON.stringify(dock)}]);`);
  }
});

await p.step('t04', async (o) => {
  for (const t of ['backlink', 'outline', 'bookmarks', 'file-explorer']) {
    await reset();
    const r = o[t] = {};
    await dv(`const l = leafOf(${JSON.stringify(t)}); l.parent.selectTab(l); return true;`); await sleep(300);
    r.leafBefore = await leafJson(t);
    r.picked = await pick(t, 'Pin');
    if (!r.picked) continue;
    r.leaf = await leafJson(t); r.header = await headerOf(t);
    r.viewHeader = await dv(`const l = leafOf(${JSON.stringify(t)}); const h = l.view.containerEl.querySelector('.view-header'); return h && { display: getComputedStyle(h).display, html: h.outerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 600) };`);
    r.menu = rows(await menuOn(t)); await close();
    // Does the pane still follow the note? Beta opened in the root tab.
    r.fileBefore = await dv(`const l = leafOf(${JSON.stringify(t)}); return l.view.file ? l.view.file.path : null;`);
    await ev(`const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); await ls[0].openFile(app.vault.getAbstractFileByPath('Beta.md')); return true;`); await sleep(700);
    r.fileAfter = await dv(`const l = leafOf(${JSON.stringify(t)}); return l.view.file ? l.view.file.path : null;`);
    r.rootAfter = await ev(`return leaves();`);
    // The pin icon clicked?
    r.pinIcon = await dv(`const i = header(${JSON.stringify(t)}).querySelector('.mod-pinned'); if (!i) return null; const b = i.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2, w: b.width, label: i.getAttribute('aria-label') };`);
    // Mod+W with the pane the active leaf.
    const b = await headerBox(t); await c.clickAt(b.x, b.y); await sleep(300);
    r.activeBeforeW = (await where()).active;
    await ev(`app.commands.executeCommandById('workspace:close'); return true;`); await sleep(600);
    r.afterModW = { leaf: await leafJson(t), docks: (await where()).docks };
    if (await dv(`return !!leafOf(${JSON.stringify(t)}) && leafOf(${JSON.stringify(t)}).pinned;`)) { r.close = await pick(t, 'Close'); r.afterClose = (await where()).docks; }
    else { r.repin = await pick(t, 'Pin'); r.closePinned = await pick(t, 'Close'); r.afterClosePinned = (await where()).docks; }
    await reset();
    await pick(t, 'Pin'); r.unpin = await pick(t, 'Unpin'); r.leafUnpinned = await leafJson(t);
    await reset();
    await pick(t, 'Pin'); await sleep(200);
    const pin = await dv(`const i = header(${JSON.stringify(t)}).querySelector('.mod-pinned'); if (!i) return null; const b = i.getBoundingClientRect(); return b.width ? { x: b.x + b.width / 2, y: b.y + b.height / 2 } : null;`);
    if (pin) { await c.clickAt(pin.x, pin.y); await sleep(400); r.afterIconClick = await leafJson(t); }
  }
  // Mod+W in an unpinned side pane.
  await reset();
  const b = await headerBox('outline'); await c.clickAt(b.x, b.y); await sleep(300);
  await ev(`app.commands.executeCommandById('workspace:close'); return true;`); await sleep(600);
  o.modWUnpinned = await where();
});

await p.step('t05', async (o) => {
  await reset();
  await dv(`const l = leafOf('backlink'); l.parent.selectTab(l); return true;`); await sleep(300);
  o.before = (await where()).docks.right;
  o.splitRight = await pick('backlink', 'Split right'); o.afterSplitRight = (await where()).docks.right;
  await close();
  o.splitDown = await pick('backlink', 'Split down');
  const w = await where(); o.after = w.docks.right; o.active = w.active;
  o.layout = await dv(`return JSON.stringify(app.workspace.getLayout().right);`);
  o.boxes = await dv(`return Array.from(document.querySelectorAll('.mod-right-split .workspace-tabs')).map((t) => ({ box: box(t), cls: cls(t), headers: Array.from(t.querySelectorAll('.workspace-tab-header')).map((h) => h.getAttribute('data-type')) }));`);
  o.menuOfNew = await dv(`const hs = Array.from(document.querySelectorAll('.mod-right-split .workspace-tabs')).pop().querySelector('.workspace-tab-header'); const b = hs.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 };`);
  await c.clickAt(o.menuOfNew.x, o.menuOfNew.y, { button: 'right' }); await sleep(450);
  o.menuOfNew = rows(await ev(`return menus()[0] || null;`));
  o.closedNew = await p.pickMenu('Close'); await sleep(600);
  o.afterClose = (await where()).docks.right;
  o.layoutAfterClose = await dv(`return JSON.stringify(app.workspace.getLayout().right);`);
  // In the left dock too.
  await reset();
  await dv(`const l = leafOf('search'); l.parent.selectTab(l); return true;`); await sleep(300);
  o.leftSplitDown = await pick('search', 'Split down'); o.leftAfter = (await where()).docks.left;
});

await p.step('t06', async (o) => {
  await reset();
  await dv(`const l = leafOf('outline'); l.parent.selectTab(l); return true;`); await sleep(300);
  const before = await pageTargets();
  o.picked = await pick('outline', 'Move to new window'); await sleep(2500);
  const after = await pageTargets();
  o.newWindows = after.length - before.length;
  const w = await where(); o.docks = w.docks; o.active = w.active;
  o.floating = await dv(`return JSON.stringify(app.workspace.getLayout().floating || null);`);
  o.popout = await dv(`const w = app.workspace.floatingSplit.children[0]; if (!w) return null; const d = w.win.document; return { title: d.title, headers: Array.from(d.querySelectorAll('.workspace-tab-header')).map((h) => h.getAttribute('data-type')), text: (d.querySelector('.workspace-leaf-content') || d.body).textContent.replace(/\\s+/g, ' ').slice(0, 200), viewHeader: !!d.querySelector('.view-header') && getComputedStyle(d.querySelector('.view-header')).display };`);
  // The command with the pane in a window of its own.
  await ev(`app.commands.executeCommandById('outline:open'); return true;`); await sleep(900);
  o.afterCommand = (await where()).docks.right;
  await dv(`for (const w of app.workspace.floatingSplit.children.slice()) w.win.close(); return true;`); await sleep(1500);
  o.afterWindowClosed = (await where()).docks;
});

await p.step('t07', async (o) => {
  await reset();
  await dv(`const l = leafOf('outline'); l.parent.selectTab(l); return true;`); await sleep(300);
  o.picked = await pick('outline', 'Link with tab...');
  const b = await ev(`const e = document.querySelector('.mod-root .workspace-leaf.mod-active .view-content'); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  await c.mouseMove(b.x - 20, b.y - 20); await sleep(200); await c.mouseMove(b.x, b.y); await sleep(400);
  o.overlay = await ev(`const e = document.querySelector('.workspace-drop-overlay'); return e && box(e);`);
  await c.clickAt(b.x, b.y); await sleep(700);
  o.leaf = await leafJson('outline'); o.header = await headerOf('outline');
  o.menu = rows(await menuOn('outline')); await close();
  o.rootGroup = await ev(`const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l.group || null); }); return ls;`);
  // The linked pane no longer follows the active note: a second root tab on Beta.
  await ev(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Beta.md')); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(800);
  o.follows = await dv(`return { outline: leafOf('outline').view.file ? leafOf('outline').view.file.path : null, backlink: leafOf('backlink').view.file ? leafOf('backlink').view.file.path : null, active: app.workspace.getActiveFile().path };`);
  o.unlinked = await pick('outline', 'Unlink tab'); o.leafAfter = await leafJson('outline');
});

await p.step('t08', async (o) => {
  await reset();
  await pick('tag', 'Close'); await pick('outline', 'Pin'); await pick('search', 'Close');
  await dv(`await app.workspace.saveLayout ? app.workspace.saveLayout() : app.workspace.requestSaveLayout(); return true;`); await sleep(3500);
  const j = JSON.parse(fs.readFileSync(p.vp('.obsidian/workspace.json'), 'utf8'));
  o.left = JSON.stringify(j.left); o.right = JSON.stringify(j.right); o.keys = Object.keys(j);
});
await p.end();
