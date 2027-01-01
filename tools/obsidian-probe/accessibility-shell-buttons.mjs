// What Obsidian exposes to assistive technology for the shell's remaining
// icon buttons and for its titled modals, read from Chromium's own
// accessibility tree (CDP `Accessibility.getFullAXTree`), as
// `accessibility-ribbon.mjs` read the ribbon. Per step:
//   s00  the version (the title), the viewport
//   s01  the view header of a note: every button and action in it (DOM:
//        tag, `aria-label`, `role`, `tabindex`, `aria-pressed`,
//        `aria-expanded`, `aria-disabled`, classes, rect) beside the
//        header's subtree, while editing, in the reading view, in source
//        mode, after a navigation (so Navigate back has somewhere to go),
//        and on a note that has a bookmark
//   s02  the two sidebar toggles: the same facts and their subtrees with
//        both sidebars open, the tooltip a hover raises, and again with
//        each sidebar collapsed
//   s03  the Files pane's header buttons: as found, after Expand all (the
//        button's other name), after Auto-reveal current file is turned on
//        (what says it is on), and New note, New folder
//   s04  "Clear search": a pane's filter and the Search pane's field with
//        text in them
//   s05  the titled modals, each opened by its command and closed with
//        Escape (the Note composer's confirmation through its picker): the modal's subtree, and the DOM of its container, its
//        title, its close button and its buttons
//
// Phases: fixtures | run.   ONLY_STEPS=s02,s05 re-runs steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);

const out = fs.existsSync(RESULTS) && phase !== 'fixtures' ? JSON.parse(fs.readFileSync(RESULTS, 'utf8')) : {};
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1));
const only = (process.env.ONLY_STEPS || '').split(',').filter(Boolean);
const step = async (id, fn) => {
  if (only.length && !only.some((o) => id.startsWith(o))) return;
  try { out[id] = await fn(); } catch (e) { out[id] = { ERR: e.message, stack: e.stack }; }
  save();
  console.error('[accessibility-shell-buttons] ' + id);
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.mkdirSync(vp('Rocks/Igneous'), { recursive: true });
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nSome text and a [[Beta]] link.\n\n## First\n\nbasalt here\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n\nbasalt in beta\n');
  fs.writeFileSync(vp('Rocks/Basalt.md'), '# Basalt\n');
  fs.writeFileSync(vp('Rocks/Igneous/Scoria.md'), '# Scoria\n');
  fs.writeFileSync(vp('.obsidian/bookmarks.json'), JSON.stringify({ items: [
    { type: 'file', ctime: 1, path: 'Beta.md' },
  ] }, null, 2));
  out.fixtures = fs.readdirSync(VAULT);
  save();
  process.exit(0);
}
if (phase === 'after-restart') process.exit(0);

const c = await connect();
const ev = c.evaluate;
await c.send('Accessibility.enable');
await c.send('DOM.enable');

const val = (v) => (v && Object.prototype.hasOwnProperty.call(v, 'value') ? v.value : undefined);
/** One AX node cut to what a screen reader is told. */
const brief = (n) => {
  const b = { role: val(n.role) };
  const name = val(n.name);
  if (name !== undefined && name !== '') { b.name = name; b.nameFrom = n.name.sources ? n.name.sources.filter((s) => s.value || s.attributeValue).map((s) => s.attribute || s.type) : undefined; }
  const description = val(n.description); if (description) b.description = description;
  // Cut: Debug info's text names the machine.
  const value = val(n.value); if (value !== undefined && value !== '') b.value = typeof value === 'string' ? value.slice(0, 80) : value;
  for (const p of n.properties || []) b[p.name] = val(p.value);
  return b;
};
/** A nested outline under `root`, without the nodes Chromium ignores and
 * without the inline text boxes under every static text. */
const outline = (byId, root) => {
  const walk = (n) => {
    if (val(n.role) === 'InlineTextBox') return [];
    // A text box's own text is its value; its children repeat it line by line.
    const kids = val(n.role) === 'textbox' && !n.ignored ? [] : (n.childIds || []).map((id) => byId.get(id)).filter(Boolean).flatMap(walk);
    if (n.ignored) return kids;
    const b = brief(n);
    if (kids.length) b.children = kids;
    return [b];
  };
  return walk(root);
};
/** The AX subtree of the `index`th element matching `selector`. */
const subtree = async (selector, index = 0) => {
  const { root } = await c.send('DOM.getDocument', { depth: 0 });
  const { nodeIds } = await c.send('DOM.querySelectorAll', { nodeId: root.nodeId, selector });
  const nodeId = nodeIds[index];
  if (!nodeId) return { missing: selector };
  const { node } = await c.send('DOM.describeNode', { nodeId });
  const { nodes } = await c.send('Accessibility.getFullAXTree');
  const byId = new Map(nodes.map((n) => [n.nodeId, n]));
  const ax = nodes.find((n) => n.backendDOMNodeId === node.backendNodeId);
  if (!ax) return { noAxNode: selector };
  return outline(byId, ax);
};
/** The roles under a subtree, counted. */
const roles = (tree) => {
  const count = {};
  const walk = (n) => { count[n.role] = (count[n.role] || 0) + 1; (n.children || []).forEach(walk); };
  (Array.isArray(tree) ? tree : []).forEach(walk);
  return count;
};
/** The DOM facts of every element matching `selector` that bear on the tree. */
const dom = (selector) => ev(`
  return Array.from(document.querySelectorAll(${JSON.stringify(selector)})).map((el) => {
    const r = el.getBoundingClientRect();
    const attrs = {}; for (const a of el.attributes) if (a.name !== 'style') attrs[a.name] = a.value;
    const icon = el.querySelector('svg');
    return { tag: el.tagName.toLowerCase(), attrs, tabIndex: el.tabIndex, disabled: el.disabled === true,
      text: el.textContent.slice(0, 200), icon: icon ? icon.getAttribute('class') : null,
      rect: { x: r.x, y: r.y, w: r.width, h: r.height } };
  });`);
const HEADER = '.workspace-leaf.mod-active .view-header';
const headerRead = async () => ({
  mode: await ev(`const v = app.workspace.getMostRecentLeaf().view; return { mode: v.getMode && v.getMode(), source: v.getState && v.getState().source, file: v.file && v.file.path };`),
  controls: await dom(`${HEADER} button, ${HEADER} .clickable-icon, ${HEADER} .view-action`),
  ax: await subtree(HEADER),
});
const run = (id) => ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`);

await step('s00-context', async () => ({
  title: await ev('return document.title;'),
  userAgent: await ev('return navigator.userAgent;'),
  vault: await c.vaultPath(),
  viewport: await ev('return { w: innerWidth, h: innerHeight };'),
}));

await step('s01-view-header', async () => {
  const res = {};
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`);
  await sleep(800);
  await ev(`const v = app.workspace.getMostRecentLeaf().view; if (v.getMode() !== 'source') await app.commands.executeCommandById('markdown:toggle-preview'); return true;`);
  await sleep(400);
  res.editing = await headerRead();
  await run('markdown:toggle-preview'); await sleep(500);
  res.reading = await headerRead();
  await run('markdown:toggle-preview'); await sleep(500);
  await run('editor:toggle-source'); await sleep(500);
  res.sourceMode = await headerRead();
  await run('editor:toggle-source'); await sleep(500);
  // Somewhere to go back to, and then somewhere to go forward to.
  await ev(`await app.workspace.openLinkText('Rocks/Basalt', '', false); return true;`); await sleep(800);
  res.afterNavigation = await headerRead();
  await run('app:go-back'); await sleep(800);
  res.afterBack = await headerRead();
  // Beta has a bookmark (the fixture's bookmarks.json).
  await ev(`await app.workspace.openLinkText('Beta', '', false); return true;`); await sleep(1000);
  res.bookmarked = await headerRead();
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`); await sleep(800);
  return res;
});

const TOGGLES = '.sidebar-toggle-button';
const togglesRead = async () => ({
  collapsed: await ev(`return { left: app.workspace.leftSplit.collapsed, right: app.workspace.rightSplit.collapsed };`),
  dom: await dom(TOGGLES),
  ax: [await subtree(TOGGLES + '.mod-left'), await subtree(TOGGLES + '.mod-right')],
});
await step('s02-sidebar-toggles', async () => {
  const res = {};
  await ev(`app.workspace.leftSplit.expand(); app.workspace.rightSplit.expand(); return true;`); await sleep(600);
  res.open = await togglesRead();
  res.tooltips = [];
  for (const side of ['.mod-left', '.mod-right']) {
    await c.mouseMove(800, 500); await sleep(300);
    // The first hover of a window raises nothing: twice.
    await c.hover(TOGGLES + side); await sleep(1200);
    await c.mouseMove(800, 500); await sleep(300);
    const at = await c.hover(TOGGLES + side); await sleep(1500);
    res.tooltips.push({ side, at, tooltip: await ev(`return Array.from(document.querySelectorAll('.tooltip')).map((t) => t.textContent);`) });
  }
  await c.mouseMove(800, 500);
  const tip = async (side) => {
    await c.mouseMove(800, 500); await sleep(300);
    await c.hover(TOGGLES + side); await sleep(1500);
    const text = await ev(`return Array.from(document.querySelectorAll('.tooltip')).map((t) => t.textContent);`);
    await c.mouseMove(800, 500); await sleep(300);
    return text;
  };
  await ev(`app.workspace.leftSplit.collapse(); return true;`); await sleep(600);
  res.leftCollapsed = await togglesRead();
  res.leftCollapsed.tooltip = await tip('.mod-left');
  await ev(`app.workspace.leftSplit.expand(); app.workspace.rightSplit.collapse(); return true;`); await sleep(600);
  res.rightCollapsed = await togglesRead();
  res.rightCollapsed.tooltip = await tip('.mod-right');
  await ev(`app.workspace.rightSplit.expand(); return true;`); await sleep(600);
  return res;
});

const FILES = '.workspace-leaf-content[data-type="file-explorer"]';
const NAV = FILES + ' .nav-header .nav-action-button';
const filesRead = async () => ({ buttons: await dom(NAV), ax: await subtree(FILES + ' .nav-header') });
await step('s03-files-header', async () => {
  const res = {};
  await ev(`const l = app.workspace.getLeavesOfType('file-explorer')[0]; if (l) app.workspace.revealLeaf(l); return !!l;`); await sleep(600);
  res.asFound = await filesRead();
  const labels = () => dom(NAV).then((b) => b.map((x) => x.attrs['aria-label']));
  const click = async (label) => {
    const ix = (await labels()).indexOf(label);
    if (ix < 0) return { missing: label };
    const r = await c.clickElement(NAV, { index: ix }); await sleep(600);
    return r;
  };
  res.expandAllClick = await click('Expand all');
  res.afterExpandAll = await filesRead();
  res.collapseAllClick = await click('Collapse all');
  res.afterCollapseAll = (await labels());
  res.autoRevealClick = await click('Auto-reveal current file');
  res.afterAutoReveal = await filesRead();
  res.autoRevealClickAgain = await click('Auto-reveal current file');
  res.sortClick = await click('Change sort order');
  res.sortMenuAx = await subtree('.menu');
  res.sortButtonWhileOpen = (await filesRead()).buttons.find((b) => /sort/i.test(b.attrs['aria-label'] || ''));
  await c.pressKey('Escape'); await sleep(400);
  return res;
});

await step('s04-clear-search', async () => {
  const res = {};
  await ev(`const l = app.workspace.getLeavesOfType('search')[0]; if (l) app.workspace.revealLeaf(l); return !!l;`); await sleep(600);
  const FIELD = '.workspace-leaf-content[data-type="search"] .search-input-container';
  res.empty = { dom: await dom(FIELD + ' > *'), ax: await subtree(FIELD) };
  await c.clickElement(FIELD + ' input'); await sleep(200);
  await c.typeText('basalt'); await sleep(900);
  res.withText = { dom: await dom(FIELD + ' > *'), ax: await subtree(FIELD) };
  res.clearClick = await c.clickElement(FIELD + ' .search-input-clear-button'); await sleep(500);
  res.afterClear = await ev(`const i = document.querySelector(${JSON.stringify(FIELD + ' input')}); return { value: i.value, focused: document.activeElement === i };`);
  await ev(`const l = app.workspace.getLeavesOfType('file-explorer')[0]; if (l) app.workspace.revealLeaf(l); return !!l;`); await sleep(400);
  return res;
});

await step('s05-modals', async () => {
  const res = {};
  res.enabled = await ev(`
    const res = {};
    for (const id of ['workspaces', 'file-recovery', 'note-composer']) {
      const p = app.internalPlugins.plugins[id];
      if (p && !p.enabled) await p.enable(true);
      res[id] = !!(p && p.enabled);
    }
    await new Promise((r) => setTimeout(r, 800));
    return res;`);
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`); await sleep(800);
  const MODAL = '.modal-container';
  // `+Enter`: the command, then Enter on what it opens (the Note composer's
  // picker, whose first row leads to its confirmation).
  for (const key of ['app:show-debug-info', 'workspaces:open-modal', 'file-recovery:open', 'workspace:export-pdf',
    'note-composer:merge-file', 'note-composer:merge-file+Enter', 'app:migrate-frontmatter', 'app:delete-file']) {
    const [id, then] = key.split('+');
    const entry = { known: await ev(`return !!app.commands.commands[${JSON.stringify(id)}];`) };
    await ev(`app.workspace.setActiveLeaf(app.workspace.getMostRecentLeaf(), { focus: true }); return true;`); await sleep(200);
    entry.ran = await run(id).catch((e) => ({ ERR: e.message }));
    await sleep(1200);
    if (then) { await c.pressKey(then); await sleep(1000); }
    entry.containers = await dom(MODAL + ', ' + MODAL + ' > .modal, ' + MODAL + ' > .prompt, ' + MODAL + ' > .modal-bg');
    entry.title = await dom(MODAL + ' .modal-title, ' + MODAL + ' .modal-header');
    entry.close = await dom(MODAL + ' .modal-close-button');
    entry.buttons = await dom(MODAL + ' button');
    entry.checkboxes = await dom(MODAL + ' input[type=checkbox], ' + MODAL + ' .checkbox-container');
    const ax = await subtree(MODAL);
    entry.roles = roles(ax);
    entry.ax = ax;
    entry.focus = await ev(`const el = document.activeElement; return el ? { tag: el.tagName.toLowerCase(), cls: String(el.className).slice(0, 120), text: el.textContent.slice(0, 60) } : null;`);
    for (let i = 0; i < 3; i++) { await c.pressKey('Escape'); await sleep(300); }
    entry.goneAfterEscape = await ev(`return !document.querySelector(${JSON.stringify(MODAL)});`);
    res[key] = entry;
  }
  return res;
});

out.end = { title: await ev('return document.title;') };
save();
c.close();
process.exit(0);
