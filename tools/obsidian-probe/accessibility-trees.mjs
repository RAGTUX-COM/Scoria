// What Obsidian exposes to assistive technology for the things the keyboard
// lands on: its text fields, its trees and its suggestion lists. Read from
// Chromium's own accessibility tree (CDP `Accessibility.getFullAXTree`), as
// `accessibility-ribbon.mjs` read the ribbon. Per step:
//   s00  the version (the title), the viewport, the core plugins
//   s01  the Files tree: its subtree, the DOM of every row (`role`, `aria-*`,
//        `tabindex`, classes), a folder collapsed and expanded again, and
//        where the focus and the `has-focus` mark are after a click on a row
//        and after Down, Down, Right, Left
//   s02  the Bookmarks tree, with a group, a file, a heading and a search
//   s03  the Outline tree, and a heading collapsed
//   s04  the Tags tree, nested, and a tag collapsed
//   s05  the Search pane: its field and its buttons, the result tree after a
//        query, a file's matches collapsed, and the keyboard's row
//   s06  every text field that can be reached without a file dialog: the
//        panes' filters, the search field, the inline title, the palette's,
//        the switcher's, a prompt's (Rename heading is skipped; "Bookmark..."
//        is the modal with labelled fields), each with the AX node (role,
//        name and where the name is from, value, placeholder) and the DOM
//        attributes, and one of them again after typing
//   s07  the command palette: the subtree with the list open, the DOM of the
//        input and of the rows, and what Down changes (the `is-selected`
//        class, `aria-activedescendant`, `aria-selected`, the focus)
//   s08  the quick switcher, the same
//   s09  the editor's suggestion popup after `[[`, the same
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
  console.error('[accessibility-trees] ' + id);
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.mkdirSync(vp('Rocks/Igneous'), { recursive: true });
  fs.mkdirSync(vp('Empty'), { recursive: true });
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nSome text and a [[Beta]] link. #rock/igneous\n\n## First\n\nbasalt here\n\n### Deeper\n\nbasalt again\n\n## Second\n\n#rock/sedimentary #field\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n\nbasalt in beta #field\n');
  fs.writeFileSync(vp('Rocks/Basalt.md'), '# Basalt\n\nA basalt note. #rock/igneous\n');
  fs.writeFileSync(vp('Rocks/Igneous/Scoria.md'), '# Scoria\n\nvesicular basalt\n');
  fs.writeFileSync(vp('.obsidian/bookmarks.json'), JSON.stringify({ items: [
    { type: 'file', ctime: 1, path: 'Alpha.md' },
    { type: 'group', ctime: 2, title: 'Field', items: [
      { type: 'file', ctime: 3, path: 'Beta.md' },
      { type: 'file', ctime: 4, path: 'Alpha.md', subpath: '#First' },
    ] },
    { type: 'search', ctime: 5, query: 'basalt' },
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
  if (n.ignored) { b.ignored = true; return b; }
  const name = val(n.name);
  if (name !== undefined && name !== '') { b.name = name; b.nameFrom = n.name.sources ? n.name.sources.filter((s) => s.value || s.attributeValue).map((s) => s.attribute || s.type) : undefined; }
  const description = val(n.description); if (description) b.description = description;
  const value = val(n.value); if (value !== undefined && value !== '') b.value = value;
  for (const p of n.properties || []) b[p.name] = val(p.value);
  return b;
};
/** A nested outline under `root`, without the nodes Chromium ignores and
 * without the inline text boxes under every static text. */
const outline = (byId, root) => {
  const walk = (n) => {
    if (val(n.role) === 'InlineTextBox') return [];
    const kids = (n.childIds || []).map((id) => byId.get(id)).filter(Boolean).flatMap(walk);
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
    const attrs = {}; for (const a of el.attributes) if (a.name !== 'style') attrs[a.name] = a.value.slice(0, 160);
    return { tag: el.tagName.toLowerCase(), attrs, tabIndex: el.tabIndex, text: el.textContent.slice(0, 80), shown: el.getClientRects().length > 0 };
  });`);
const active = () => ev(`
  const el = document.activeElement; if (!el) return null;
  const attrs = {}; for (const a of el.attributes) if (a.name !== 'style') attrs[a.name] = a.value.slice(0, 160);
  return { tag: el.tagName.toLowerCase(), attrs, text: el.textContent.slice(0, 60) };`);
/** Shows the leaf of a view type, opening one in the right dock if none is. */
const reveal = async (type, side = 'right') => {
  await ev(`
    let leaf = app.workspace.getLeavesOfType(${JSON.stringify(type)})[0];
    if (!leaf) { leaf = ${side === 'left' ? 'app.workspace.getLeftLeaf(false)' : 'app.workspace.getRightLeaf(false)'}; await leaf.setViewState({ type: ${JSON.stringify(type)}, active: true }); }
    app.workspace.revealLeaf(leaf);
    return true;`);
  await sleep(700);
};
const pane = (type) => `.workspace-leaf-content[data-type="${type}"]`;
/** A pane's tree as the tree and as the DOM, with the rows' marks. */
const readPane = async (type, rows = '.tree-item-self') => {
  const ax = await subtree(pane(type));
  return { ax, roles: roles(ax), rows: await dom(`${pane(type)} ${rows}`), containers: await dom(`${pane(type)} .tree-item, ${pane(type)} .tree-item-children`).then((list) => list.slice(0, 12)), focus: await active() };
};

await step('s00-context', async () => {
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`);
  await sleep(800);
  return {
    title: await ev('return document.title;'),
    userAgent: await ev('return navigator.userAgent;'),
    vault: await c.vaultPath(),
    viewport: await ev('return { w: innerWidth, h: innerHeight };'),
    corePlugins: await ev(`return Object.fromEntries(Object.entries(app.internalPlugins.plugins).map(([k, p]) => [k, p.enabled]));`),
  };
});

await step('s01-files', async () => {
  const res = {};
  await reveal('file-explorer', 'left');
  await ev(`const v = app.workspace.getLeavesOfType('file-explorer')[0].view; if (v.tree && v.tree.setCollapseAll) v.tree.setCollapseAll(false); return true;`);
  await sleep(600);
  res.open = await readPane('file-explorer');
  res.header = await subtree(pane('file-explorer') + ' .nav-header');
  // A folder's fold: the row's click.
  await c.clickElement(pane('file-explorer') + ' .nav-folder-title', { index: 2 });
  await sleep(500);
  res.folded = await readPane('file-explorer');
  await c.clickElement(pane('file-explorer') + ' .nav-folder-title', { index: 2 });
  await sleep(500);
  // The keyboard: a click on a file's row, then the arrows.
  await c.clickElement(pane('file-explorer') + ' .nav-file-title', { index: 0 });
  await sleep(500);
  res.afterClick = { focus: await active(), marked: await dom(pane('file-explorer') + ' .has-focus, ' + pane('file-explorer') + ' .is-active') };
  const keys = [];
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowRight', 'ArrowLeft']) {
    await c.pressKey(key); await sleep(250);
    keys.push({ key, focus: await active(), marked: await dom(pane('file-explorer') + ' .has-focus') });
  }
  res.keys = keys;
  res.afterKeys = await subtree(pane('file-explorer') + ' .nav-files-container');
  return res;
});

await step('s02-bookmarks', async () => {
  const res = {};
  await reveal('bookmarks', 'left');
  res.open = await readPane('bookmarks');
  await c.clickElement(pane('bookmarks') + ' .tree-item-self.mod-collapsible', { index: 0 });
  await sleep(500);
  res.folded = await readPane('bookmarks');
  await c.clickElement(pane('bookmarks') + ' .tree-item-self.mod-collapsible', { index: 0 });
  await sleep(400);
  return res;
});

await step('s03-outline', async () => {
  const res = {};
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`);
  await reveal('outline');
  res.open = await readPane('outline');
  await c.clickElement(pane('outline') + ' .tree-item-icon.collapse-icon', { index: 0 });
  await sleep(500);
  res.folded = await readPane('outline');
  await c.clickElement(pane('outline') + ' .tree-item-icon.collapse-icon', { index: 0 });
  await sleep(400);
  return res;
});

await step('s04-tags', async () => {
  const res = {};
  await reveal('tag');
  res.open = await readPane('tag');
  await c.clickElement(pane('tag') + ' .tree-item-icon.collapse-icon', { index: 0 });
  await sleep(500);
  res.folded = await readPane('tag');
  await c.clickElement(pane('tag') + ' .tree-item-icon.collapse-icon', { index: 0 });
  await sleep(400);
  return res;
});

await step('s05-search', async () => {
  const res = {};
  await ev(`await app.commands.executeCommandById('global-search:open'); return true;`);
  await sleep(700);
  res.empty = { ax: await subtree(pane('search')), inputs: await dom(pane('search') + ' input'), focus: await active() };
  await c.typeText('basalt');
  await sleep(1500);
  res.results = await readPane('search', '.tree-item-self, .search-result-file-match');
  res.field = await subtree(pane('search') + ' input');
  await c.clickElement(pane('search') + ' .search-result-file-title', { index: 0 });
  await sleep(500);
  res.folded = await readPane('search', '.tree-item-self, .search-result-file-match');
  await c.clickElement(pane('search') + ' .search-result-file-title', { index: 0 });
  await sleep(400);
  // The keyboard's row: Down from the field.
  await c.clickElement(pane('search') + ' input', { index: 0 });
  const keys = [];
  for (const key of ['ArrowDown', 'ArrowDown']) {
    await c.pressKey(key); await sleep(250);
    keys.push({ key, focus: await active(), marked: await dom(pane('search') + ' .has-focus, ' + pane('search') + ' .is-selected') });
  }
  res.keys = keys;
  return res;
});

/** Every text field on screen: the AX node beside the DOM. */
const fields = async (scope) => {
  const selector = `${scope} input:not([type=checkbox]):not([type=range]):not([type=color]), ${scope} textarea, ${scope} [contenteditable]`;
  const list = await dom(selector);
  const res = [];
  for (let i = 0; i < list.length; i++) {
    if (!list[i].shown) continue;
    const ax = await subtree(selector, i);
    const top = Array.isArray(ax) && ax[0] ? { ...ax[0], children: undefined } : ax;
    res.push({ dom: list[i], ax: top });
  }
  return res;
};

await step('s06-fields', async () => {
  const res = {};
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`);
  await sleep(500);
  res.note = await fields('.workspace-split.mod-root');
  // The panes' filters: Outline and Tags hide theirs behind "Show search filter".
  for (const type of ['outline', 'tag', 'bookmarks']) {
    await reveal(type, type === 'bookmarks' ? 'left' : 'right');
    const labels = (await dom(pane(type) + ' .nav-action-button')).map((b) => b.attrs['aria-label']);
    const ix = labels.findIndex((l) => /search filter/i.test(l || ''));
    if (ix >= 0) { await c.clickElement(pane(type) + ' .nav-action-button', { index: ix }); await sleep(500); }
    res[type] = { buttons: labels, fields: await fields(pane(type)), focus: await active() };
    if (type === 'outline') {
      await c.typeText('Fir'); await sleep(500);
      res.outlineTyped = { fields: await fields(pane(type)), tree: await subtree(pane(type)) };
      for (let i = 0; i < 3; i++) await c.pressKey('Backspace');
    }
    if (ix >= 0) { await c.clickElement(pane(type) + ' .nav-action-button', { index: ix }); await sleep(300); }
  }
  await ev(`await app.commands.executeCommandById('global-search:open'); return true;`);
  await sleep(600);
  res.search = { fields: await fields(pane('search')), focus: await active() };
  // A modal with labelled fields: Bookmark...
  await ev(`await app.workspace.openLinkText('Beta', '', false); return true;`);
  await sleep(400);
  await ev(`app.commands.executeCommandById('bookmarks:bookmark-current-view'); return true;`);
  await sleep(800);
  res.bookmarkModal = { ax: await subtree('.modal-container'), fields: await fields('.modal-container'), labels: await dom('.modal-container .setting-item-name, .modal-container .modal-title, .modal-container button'), focus: await active() };
  await c.pressKey('Escape'); await sleep(400);
  return res;
});

/** A suggestion list: the tree, the input's and the rows' DOM, the focus. */
const readChooser = async (container, input) => {
  const ax = await subtree(container);
  return {
    ax, roles: roles(ax),
    input: input ? await dom(input) : null,
    containers: await dom(`${container}, ${container} .prompt-results, ${container} .suggestion`),
    rows: (await dom(`${container} .suggestion-item`)).slice(0, 8),
    selected: await dom(`${container} .suggestion-item.is-selected`),
    instructions: await dom(`${container} .prompt-instructions, ${container} .prompt-instruction`),
    focus: await active(),
  };
};

await step('s07-palette', async () => {
  const res = {};
  await ev(`app.commands.executeCommandById('command-palette:open'); return true;`);
  await sleep(700);
  res.open = await readChooser('.prompt', '.prompt input');
  await c.pressKey('ArrowDown'); await sleep(300);
  res.down = await readChooser('.prompt', '.prompt input');
  await c.typeText('bold'); await sleep(500);
  res.typed = await readChooser('.prompt', '.prompt input');
  res.field = await fields('.prompt');
  await c.pressKey('Escape'); await sleep(400);
  return res;
});

await step('s08-switcher', async () => {
  const res = {};
  await ev(`app.commands.executeCommandById('switcher:open'); return true;`);
  await sleep(700);
  res.open = await readChooser('.prompt', '.prompt input');
  await c.pressKey('ArrowDown'); await sleep(300);
  res.down = await readChooser('.prompt', '.prompt input');
  await c.typeText('zzz'); await sleep(500);
  res.noMatch = await readChooser('.prompt', '.prompt input');
  res.field = await fields('.prompt');
  await c.pressKey('Escape'); await sleep(400);
  return res;
});

await step('s09-editor-suggest', async () => {
  const res = {};
  await ev(`await app.workspace.openLinkText('Beta', '', false); return true;`);
  await sleep(500);
  await ev(`const v = app.workspace.getMostRecentLeaf().view; if (v.getMode && v.getMode() !== 'source') await app.commands.executeCommandById('markdown:toggle-preview'); v.editor.focus(); v.editor.setCursor(v.editor.lastLine(), 0); return true;`);
  await sleep(300);
  await c.typeText('[['); await sleep(900);
  res.open = await readChooser('.suggestion-container', null);
  res.editor = await active();
  await c.pressKey('ArrowDown'); await sleep(300);
  res.down = await readChooser('.suggestion-container', null);
  await c.pressKey('Escape'); await sleep(300);
  await c.pressKey('Backspace'); await c.pressKey('Backspace'); await c.pressKey('Delete'); await c.pressKey('Delete');
  return res;
});

c.close();
process.exit(0);
