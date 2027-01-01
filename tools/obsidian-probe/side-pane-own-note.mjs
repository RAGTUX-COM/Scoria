// The sidebar panes that follow a note, kept on a note of their own: Pin and
// Link with tab... on Backlinks, Outgoing links, Outline and File properties
// (2026-12-25). `side-tab-menu.mjs` `t04` and `t07` pinned Backlinks and
// Outline and linked Outline once; this does all four, clicks in a kept pane,
// moves, renames, deletes and closes the note it is kept on, and reads the
// leaves again after a quit.
//
//   p01  Pin on each pane: the leaf's bytes, the title, the file the pane is
//        on after another note is opened, and again after Unpin
//   p02  a row clicked in a pinned Outline, Backlinks and Outgoing links
//        while another note is active: which leaf opens what
//   p03  the note a pinned pane is on renamed, then deleted
//   p04  Link with tab... on each pane, a press on the note's tab: both
//        leaves' bytes, the header's link mark and its colours; the linked
//        tab opening another file while active and while not, another tab
//        opening one, the linked tab closed
//   p05  Unlink tab on the pane's menu, and a click on the header's mark
//   p06  Pin on a linked pane, and on the tab it is linked with
//   p07  two panes linked with one tab; a pane linked with a second tab
//        (it leaves the first link); a pinned pane's File properties edited
//   p08  what a quit writes with one pane pinned, one linked, one both
//   r00  (after-restart) the leaves as reloaded
//
// Phases: fixtures | run | after-restart
import fs from 'node:fs';
import { probe, sleep, LIB } from './probe-lib.mjs';
import { connect } from './cdp.mjs';

const FILES = {
  'Alpha.md': '---\nkey: v\n---\n# Alpha\n\n[[Beta]] and [[Gamma]].\n\n## One\n\ntext\n',
  'Beta.md': '---\nb: 1\n---\n# Beta\n\n[[Alpha]]\n\n## Two\n',
  'Gamma.md': '# Gamma\n\n[[Beta]] [[Alpha#One]]\n\n## Three\n',
  'Delta.md': '# Delta\n\nNothing.\n',
};
const KINDS = ['backlink', 'outgoing-link', 'outline', 'file-properties'];
const DOCKS = `
  const side = (n) => n === 'left' ? app.workspace.leftSplit : app.workspace.rightSplit;
  const header = (type) => document.querySelector('.mod-sidedock .workspace-tab-header[data-type="' + type + '"]');
  const leafOf = (type) => app.workspace.getLeavesOfType(type).find((l) => l.getRoot() !== app.workspace.rootSplit);
  const roots = () => { const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); return ls; };
  const fileOf = (type) => { const l = leafOf(type); return l && l.view.file ? l.view.file.path : null; };
  const find = (n, id) => n.id === id ? n : (n.children || []).map((k) => find(k, id)).find(Boolean);
  const jsonOf = (l) => { const lay = app.workspace.getLayout(); return JSON.stringify(find(lay.main, l.id) || find(lay.left, l.id) || find(lay.right, l.id) || null); };
  const panes = () => Object.fromEntries(${JSON.stringify(KINDS)}.map((t) => { const l = leafOf(t); return [t, l ? { file: fileOf(t), title: l.getDisplayText(), pinned: !!l.pinned, group: l.group || null } : null]; }));
  const rootsNow = () => roots().map((l) => ({ type: l.view.getViewType(), file: l.view.file ? l.view.file.path : null, pinned: !!l.pinned, group: l.group || null, active: l === app.workspace.activeLeaf, title: l.getDisplayText() }));
`;

if (process.argv[2] === 'after-restart') {
  const RESULTS = process.env.RESULTS; const VAULT = process.env.VAULT;
  const out = JSON.parse(fs.readFileSync(RESULTS, 'utf8'));
  const c = await connect();
  const ev = (js) => c.evaluate(LIB + DOCKS + js);
  await sleep(3000);
  const r = out.steps.r00 = {};
  try {
    r.title = await ev(`return document.title;`);
    r.wsAtStart = fs.readFileSync(`${VAULT}/.obsidian/workspace.json`, 'utf8');
    r.panes = await ev(`return panes();`);
    r.roots = await ev(`return rootsNow();`);
    r.leaves = await ev(`return Object.fromEntries(${JSON.stringify(KINDS)}.map((t) => [t, leafOf(t) ? jsonOf(leafOf(t)) : null]));`);
    r.headers = await ev(`return Object.fromEntries(${JSON.stringify(KINDS)}.map((t) => { const h = header(t); return [t, h && { label: h.getAttribute('aria-label'), pinned: !!h.querySelector('.mod-pinned'), linked: !!h.querySelector('.mod-linked') }]; }));`);
    // The restored linked tab opens another file: do the panes still follow?
    await ev(`const l = roots().find((x) => x.group); if (l) await l.openFile(app.vault.getAbstractFileByPath('Delta.md')); return true;`); await sleep(900);
    r.afterLinkedOpensDelta = await ev(`return { panes: panes(), roots: rootsNow() };`);
    r.ok = true;
  } catch (e) { r.ok = false; r.error = String((e && e.stack) || e); }
  out.windowAtEnd = { title: await ev(`return document.title;`) }; out.finishedAt = new Date().toISOString();
  fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1) + '\n');
  c.close(); process.exit(0);
}

const p = await probe('side-pane-own-note', { files: FILES, config: { 'app.json': { livePreview: true, promptDelete: false, alwaysUpdateLinks: true } } });
const { c, ev } = p;
const dv = (js) => ev(DOCKS + js);
const close = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.menu, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(200); } };
/** The fixture notes as written, Alpha in one root tab and active, both docks open, the four panes in the right dock, unpinned and unlinked. */
const reset = async () => {
  await close();
  for (const [rel, text] of Object.entries(FILES)) await p.reseed(rel, text);
  await ev(`for (const f of app.vault.getMarkdownFiles()) if (!${JSON.stringify(Object.keys(FILES))}.includes(f.path)) await app.vault.delete(f); return true;`);
  await p.open('Alpha.md', 'live');
  await dv(`
    app.workspace.leftSplit.expand(); app.workspace.rightSplit.expand();
    for (const l of roots()) { if (l.pinned) l.setPinned(false); if (l.group) l.setGroup(null); }
    const seen = new Set(); const all = []; app.workspace.iterateAllLeaves((l) => { if (l.getRoot() === side('right')) all.push(l); });
    for (const l of all) { const t = l.view.getViewType(); if (seen.has(t)) l.detach(); else { seen.add(t); if (l.pinned) l.setPinned(false); if (l.group) l.setGroup(null); } }
    for (const t of ${JSON.stringify(KINDS)}) if (!seen.has(t)) { const l = app.workspace.getRightLeaf(false); await l.setViewState({ type: t, active: false }); }
    app.workspace.setActiveLeaf(roots()[0], { focus: true });
    return true;`);
  await sleep(800);
};
const show = async (type) => { await dv(`const l = leafOf(${JSON.stringify(type)}); l.parent.selectTab(l); return true;`); await sleep(300); };
const headerBox = (type) => dv(`const h = header(${JSON.stringify(type)}); if (!h) return null; const b = h.getBoundingClientRect(); return b.width ? { x: b.x + b.width / 2, y: b.y + b.height / 2 } : null;`);
const menuOn = async (type) => {
  const b = await headerBox(type); if (!b) return 'no header';
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  return ev(`return menus()[0] || null;`);
};
const titles = (m) => Array.isArray(m) ? m.map((r) => r.title ? `${r.title}${r.disabled ? ' (disabled)' : ''}` : r) : m;
const pick = async (type, row) => { const m = await menuOn(type); const ok = Array.isArray(m) && await p.pickMenu(row); await sleep(700); if (!ok) await close(); return ok; };
const leafJson = (type) => dv(`const l = leafOf(${JSON.stringify(type)}); return l ? jsonOf(l) : null;`);
const rootJson = (i = 0) => dv(`const l = roots()[${i}]; return l ? jsonOf(l) : null;`);
const state = () => dv(`return { panes: panes(), roots: rootsNow(), activeFile: app.workspace.getActiveFile() && app.workspace.getActiveFile().path };`);
const openIn = async (i, file, { active = true } = {}) => { await dv(`const l = roots()[${i}]; await l.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(file)}), { active: ${active} }); ${active ? 'app.workspace.setActiveLeaf(l, { focus: true });' : ''} return true;`); await sleep(800); };
const newTab = async (file) => { await dv(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(file)})); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(800); };
const paneText = (type) => dv(`const l = leafOf(${JSON.stringify(type)}); return l ? txt(l.view.containerEl.querySelector('.view-content') || l.view.containerEl).slice(0, 300) : null;`);
/** Link with tab... on the pane, then a press on the middle of root tab `i`'s content. */
const linkPane = async (type, i = 0) => {
  const ok = await pick(type, 'Link with tab...'); if (!ok) return false;
  const b = await dv(`const e = roots()[${i}].view.containerEl.querySelector('.view-content'); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  await c.mouseMove(b.x - 20, b.y - 20); await sleep(200); await c.mouseMove(b.x, b.y); await sleep(400);
  await c.clickAt(b.x, b.y); await sleep(800);
  return true;
};

await p.step('p01', async (o) => {
  for (const t of KINDS) {
    await reset(); await show(t);
    const r = o[t] = {};
    r.leafBefore = await leafJson(t);
    r.picked = await pick(t, 'Pin');
    r.leaf = await leafJson(t);
    r.header = await dv(`const h = header(${JSON.stringify(t)}); return { label: h.getAttribute('aria-label'), pinned: !!h.querySelector('.mod-pinned'), close: getComputedStyle(h.querySelector('.workspace-tab-header-inner-close-button')).display };`);
    r.textOnAlpha = await paneText(t);
    await openIn(0, 'Beta.md');
    r.afterBeta = (await state()).panes[t]; r.leafAfterBeta = await leafJson(t); r.textAfterBeta = await paneText(t);
    r.menu = titles(await menuOn(t)); await close();
    r.unpin = await pick(t, 'Unpin');
    r.afterUnpin = (await state()).panes[t]; r.leafAfterUnpin = await leafJson(t);
    // Unpinned, it follows the next file opened.
    await openIn(0, 'Gamma.md');
    r.afterGamma = (await state()).panes[t];
  }
});

await p.step('p02', async (o) => {
  // Outline pinned on Alpha, Beta active: the heading "One" clicked.
  await reset(); await show('outline'); await pick('outline', 'Pin'); await openIn(0, 'Beta.md');
  let b = await dv(`const l = leafOf('outline'); const e = Array.from(l.view.containerEl.querySelectorAll('.tree-item-self')).find((x) => txt(x) === 'One'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  o.outlineRow = b; if (b) { await c.clickAt(b.x, b.y); await sleep(900); }
  o.outline = await state(); o.outlineCaret = await ev(`return caret();`);
  // The same with a second root tab holding Alpha, not active.
  await reset(); await show('outline'); await pick('outline', 'Pin'); await newTab('Beta.md');
  b = await dv(`const l = leafOf('outline'); const e = Array.from(l.view.containerEl.querySelectorAll('.tree-item-self')).find((x) => txt(x) === 'One'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  if (b) { await c.clickAt(b.x, b.y); await sleep(900); }
  o.outlineWithAlphaOpen = await state();
  await dv(`for (const l of roots().slice(1)) l.detach(); return true;`); await sleep(300);
  // Backlinks pinned on Alpha, Delta active: a result clicked.
  await reset(); await show('backlink'); await pick('backlink', 'Pin'); await openIn(0, 'Delta.md');
  o.backlinkText = await paneText('backlink');
  b = await dv(`const l = leafOf('backlink'); const e = l.view.containerEl.querySelector('.search-result-file-match') || l.view.containerEl.querySelector('.search-result-file-title'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, what: cls(e) };`);
  o.backlinkRow = b; if (b) { await c.clickAt(b.x, b.y); await sleep(900); }
  o.backlink = await state();
  // Outgoing links pinned on Alpha, Delta active: Gamma's row clicked.
  await reset(); await show('outgoing-link'); await pick('outgoing-link', 'Pin'); await openIn(0, 'Delta.md');
  o.outgoingText = await paneText('outgoing-link');
  b = await dv(`const l = leafOf('outgoing-link'); const e = Array.from(l.view.containerEl.querySelectorAll('.tree-item-self')).find((x) => /Gamma/.test(txt(x))); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  o.outgoingRow = b; if (b) { await c.clickAt(b.x, b.y); await sleep(900); }
  o.outgoing = await state();
});

await p.step('p03', async (o) => {
  for (const t of KINDS) {
    await reset(); await show(t); await pick(t, 'Pin'); await openIn(0, 'Delta.md');
    const r = o[t] = {};
    await ev(`await app.fileManager.renameFile(app.vault.getAbstractFileByPath('Alpha.md'), 'Renamed.md'); return true;`); await sleep(900);
    r.afterRename = (await state()).panes[t]; r.leafAfterRename = await leafJson(t);
    await ev(`await app.vault.delete(app.vault.getAbstractFileByPath('Renamed.md')); return true;`); await sleep(900);
    r.afterDelete = (await state()).panes[t]; r.leafAfterDelete = await leafJson(t); r.textAfterDelete = await paneText(t);
    await openIn(0, 'Beta.md');
    r.afterDeleteThenBeta = (await state()).panes[t];
  }
});

await p.step('p04', async (o) => {
  for (const t of KINDS) {
    await reset(); await show(t);
    const r = o[t] = {};
    r.linked = await linkPane(t, 0);
    r.leaf = await leafJson(t); r.root = await rootJson(0);
    r.marks = await dv(`
      const mark = (h) => { const i = h && h.querySelector('.mod-linked'); if (!i) return null; const s = getComputedStyle(i); const b = i.getBoundingClientRect(); return { label: i.getAttribute('aria-label'), icon: lucide(i), color: s.color, bg: s.backgroundColor, w: b.width, h: b.height, svg: (() => { const g = i.querySelector('svg').getBoundingClientRect(); return g.width; })() }; };
      const sh = header(${JSON.stringify(t)}); const main = document.querySelector('.mod-root .workspace-tab-header.is-active');
      return { side: mark(sh), sideLabel: sh.getAttribute('aria-label'), sideClose: getComputedStyle(sh.querySelector('.workspace-tab-header-inner-close-button')).display, main: mark(main), mainLabel: main.getAttribute('aria-label') };`);
    r.active = await dv(`return app.workspace.activeLeaf.view.getViewType();`);
    r.menu = titles(await menuOn(t)); await close();
    // The linked tab, active, opens Beta.
    await openIn(0, 'Beta.md');
    r.linkedOpensBeta = (await state()).panes[t];
    // A second, unlinked tab opens Delta and is active.
    await newTab('Delta.md');
    r.otherTabOnDelta = (await state()).panes[t];
    // The linked tab opens Gamma while the other tab is active.
    await openIn(0, 'Gamma.md', { active: false });
    const s = await state(); r.linkedOpensGammaInactive = s.panes[t]; r.rootsThen = s.roots;
    // The linked tab closed.
    await dv(`roots()[0].detach(); return true;`); await sleep(900);
    const s2 = await state(); r.linkedTabClosed = s2.panes[t]; r.rootsAfterClose = s2.roots; r.leafAfterClose = await leafJson(t);
    await openIn(0, 'Beta.md');
    r.thenActiveOpensBeta = (await state()).panes[t];
  }
});

await p.step('p05', async (o) => {
  await reset(); await show('outline'); await linkPane('outline', 0); await newTab('Delta.md');
  o.before = await state();
  o.unlink = await pick('outline', 'Unlink tab');
  o.after = await state(); o.leaf = await leafJson('outline'); o.root = await rootJson(0);
  // The mark clicked.
  await reset(); await show('backlink'); await linkPane('backlink', 0); await newTab('Delta.md');
  const b = await dv(`const i = header('backlink').querySelector('.mod-linked'); if (!i) return null; const r = i.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  o.markBox = b;
  if (b) {
    await c.mouseMove(b.x, b.y); await sleep(500);
    o.markHover = await dv(`const i = header('backlink').querySelector('.mod-linked'); const s = getComputedStyle(i); return { icon: lucide(i), color: s.color, bg: s.backgroundColor, highlighted: Array.from(document.querySelectorAll('.workspace-leaf.is-highlighted')).map((l) => (l.querySelector('.workspace-leaf-content') || l).getAttribute('data-type')) };`);
    await c.clickAt(b.x, b.y); await sleep(700);
  }
  o.afterMark = await state(); o.leafAfterMark = await leafJson('backlink');
});

await p.step('p06', async (o) => {
  // Pin on the linked pane.
  await reset(); await show('outline'); await linkPane('outline', 0);
  o.pinPane = await pick('outline', 'Pin');
  o.afterPinPane = await state(); o.leaf = await leafJson('outline'); o.root = await rootJson(0);
  // The pinned linked tab opens Beta (by a link's own open: a pinned tab sends it to a new tab).
  await openIn(0, 'Beta.md');
  o.afterBeta = await state();
  o.unpinPane = await pick('outline', 'Unpin');
  o.afterUnpinPane = await state();
  // Pin on the tab the pane is linked with.
  await reset(); await show('backlink'); await linkPane('backlink', 0);
  await dv(`roots()[0].setPinned(true); return true;`); await sleep(500);
  o.afterPinTab = await state(); o.leafAfterPinTab = await leafJson('backlink');
});

await p.step('p07', async (o) => {
  // Two panes linked with one tab.
  await reset(); await show('outline'); await linkPane('outline', 0); await show('backlink'); await linkPane('backlink', 0);
  o.two = await state();
  // One unlinked: the other and the tab stay linked.
  await pick('outline', 'Unlink tab');
  o.twoThenOneUnlinked = await state();
  // A pane linked with tab 0 cannot start a pick (its row is Unlink tab); unlinked and linked with a second tab.
  await reset(); await newTab('Delta.md'); await show('outline'); await linkPane('outline', 0);
  o.first = await state();
  await pick('outline', 'Unlink tab'); await linkPane('outline', 1);
  o.second = await state();
  // A pane linked with a tab already linked with another tab.
  await reset(); await newTab('Delta.md');
  await dv(`const g = 'aaaabbbbccccdddd'; roots()[0].setGroup(g); roots()[1].setGroup(g); return true;`); await sleep(400);
  await show('outline'); await linkPane('outline', 0);
  o.joined = await state();
  // File properties pinned on Alpha, Beta active: a value typed into the pane.
  await reset(); await show('file-properties'); await pick('file-properties', 'Pin'); await openIn(0, 'Beta.md');
  const b = await dv(`const l = leafOf('file-properties'); const e = l.view.containerEl.querySelector('.metadata-property-value .metadata-input-longtext, .metadata-property-value input'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + r.width - 6, y: r.y + r.height / 2, text: txt(e) || e.value };`);
  o.propField = b;
  if (b) { await c.clickAt(b.x, b.y); await sleep(300); await c.pressKey('End'); await c.typeText('X'); await c.pressKey('Enter'); await sleep(2600); }
  o.alphaOnDisk = p.read('Alpha.md'); o.betaOnDisk = p.read('Beta.md'); o.afterEdit = await state();
});

await p.step('p08', async (o) => {
  await reset(); await newTab('Delta.md');
  // Backlinks pinned on Alpha; Outline linked with tab 0 (Alpha); File properties linked with tab 0 and pinned; Outgoing links left alone.
  await dv(`app.workspace.setActiveLeaf(roots()[0], { focus: true }); return true;`); await sleep(400);
  await show('backlink'); await pick('backlink', 'Pin');
  await show('outline'); await linkPane('outline', 0);
  await show('file-properties'); await linkPane('file-properties', 0);
  // The second tab active on Delta, so the active file is not the kept one.
  await dv(`app.workspace.setActiveLeaf(roots()[1], { focus: true }); return true;`); await sleep(600);
  o.before = await state();
  o.leaves = await dv(`return Object.fromEntries(${JSON.stringify(KINDS)}.map((t) => [t, jsonOf(leafOf(t))]));`);
  await dv(`await app.workspace.saveLayout(); return true;`); await sleep(3500);
  o.ws = fs.readFileSync(p.vp('.obsidian/workspace.json'), 'utf8');
  p.out.windowAtQuit = await ev(`return document.title;`); p.save();
});
if (!process.env.ONLY_STEPS || /p08/.test(process.env.ONLY_STEPS)) { p.out.finishedAt = new Date().toISOString(); p.save(); await c.quit(); process.exit(0); }
await p.end();
