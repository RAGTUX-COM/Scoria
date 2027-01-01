// What Obsidian exposes to assistive technology for the ribbon, read from
// Chromium's own accessibility tree (CDP `Accessibility.getFullAXTree`), the
// tree a screen reader is served. Per step:
//   s01  the window's tree in outline: every node Chromium does not ignore,
//        with its role, name and properties, so later surfaces can be read
//        off the same run
//   s02  the ribbon's subtree, ignored nodes included, beside the DOM each
//        node comes from: tag, classes, `aria-label`, `role`, `tabindex`,
//        `data-tooltip-position`; the same for the sidebar toggles and the
//        vault profile's buttons
//   s03  the four ribbon buttons a fresh vault leaves off (Unique note
//        creator, Random note, Audio recorder, Workspaces), turned on, and
//        the subtree again
//   s04  the tooltip a hovered button raises: its text, markup and whether
//        the accessibility tree carries it
//   s05  keyboard reachability: `tabIndex` and what `focus()` does to
//        `document.activeElement` on each button, and where thirty presses
//        of Tab and of Shift+Tab from the editor take the focus
//   s06  a click on a button: the tree before and after (the command
//        palette's dialog), and the button's own node, for a state change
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
  if (only.length && !only.includes(id)) return;
  try { out[id] = await fn(); } catch (e) { out[id] = { ERR: e.message, stack: e.stack }; }
  save();
  console.error('[accessibility-ribbon] ' + id);
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nSome text and a [[Beta]] link.\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n');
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
  if (n.ignored) { b.ignored = true; b.ignoredReasons = (n.ignoredReasons || []).map((r) => r.name); }
  const name = val(n.name);
  if (name !== undefined && name !== '') { b.name = name; b.nameFrom = n.name.sources ? n.name.sources.filter((s) => s.value || s.attributeValue).map((s) => s.attribute || s.type) : undefined; }
  const description = val(n.description); if (description) b.description = description;
  const value = val(n.value); if (value !== undefined && value !== '') b.value = value;
  for (const p of n.properties || []) b[p.name] = val(p.value);
  return b;
};
/** The whole tree, by node id, with the DOM node each AX node stands for. */
const fullTree = async () => {
  const { nodes } = await c.send('Accessibility.getFullAXTree');
  const byId = new Map(nodes.map((n) => [n.nodeId, n]));
  return { nodes, byId };
};
/** A nested outline under `root`; `all` keeps the nodes Chromium ignores. */
const outline = (byId, root, all) => {
  const walk = (n) => {
    const kids = (n.childIds || []).map((id) => byId.get(id)).filter(Boolean).flatMap(walk);
    if (n.ignored && !all) return kids;
    const b = brief(n);
    if (kids.length) b.children = kids;
    return [b];
  };
  return walk(root);
};
/** The AX subtree of the first element matching `selector`. */
const subtree = async (selector, all = true) => {
  const { root } = await c.send('DOM.getDocument', { depth: 0 });
  const { nodeId } = await c.send('DOM.querySelector', { nodeId: root.nodeId, selector });
  if (!nodeId) return { missing: selector };
  const { node } = await c.send('DOM.describeNode', { nodeId });
  const { byId, nodes } = await fullTree();
  const ax = nodes.find((n) => n.backendDOMNodeId === node.backendNodeId);
  if (!ax) return { noAxNode: selector };
  return outline(byId, ax, all);
};
/** The DOM facts of every element matching `selector`. */
const dom = (selector) => ev(`
  return Array.from(document.querySelectorAll(${JSON.stringify(selector)})).map((el) => {
    const r = el.getBoundingClientRect();
    const attrs = {}; for (const a of el.attributes) attrs[a.name] = a.value;
    const icon = el.querySelector('svg');
    return { tag: el.tagName.toLowerCase(), attrs, tabIndex: el.tabIndex, text: el.textContent,
      icon: icon ? icon.getAttribute('class') : null,
      iconAttrs: icon ? Object.fromEntries(Array.from(icon.attributes).filter((a) => /^(aria-|role|focusable|tabindex)/.test(a.name)).map((a) => [a.name, a.value])) : null,
      rect: { x: r.x, y: r.y, w: r.width, h: r.height },
      cursor: getComputedStyle(el).cursor, display: getComputedStyle(el).display };
  });`);
// `mod-left` until 1.14; 1.15.1 calls the left ribbon `mod-primary`.
const RIBBON = '.workspace-ribbon.side-dock-ribbon';
const BUTTONS = RIBBON + ' .side-dock-ribbon-action';
const active = () => ev(`
  const el = document.activeElement; if (!el) return null;
  return { tag: el.tagName.toLowerCase(), cls: el.className && String(el.className).slice(0, 120), label: el.getAttribute('aria-label'), role: el.getAttribute('role'), tabindex: el.getAttribute('tabindex') };`);

await step('s00-context', async () => ({
  title: await ev('return document.title;'),
  userAgent: await ev('return navigator.userAgent;'),
  vault: await c.vaultPath(),
  viewport: await ev('return { w: innerWidth, h: innerHeight };'),
  ribbonPath: await ev(`const b = document.querySelector('.side-dock-ribbon-action'); const res = []; for (let el = b; el && el !== document.documentElement; el = el.parentElement) res.push(el.tagName.toLowerCase() + '.' + String(el.className).split(/\\s+/).join('.')); return res;`),
  corePlugins: await ev(`return Object.fromEntries(Object.entries(app.internalPlugins.plugins).map(([k, p]) => [k, p.enabled]));`),
}));

await step('s01-window-outline', async () => {
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`);
  await sleep(800);
  const { nodes, byId } = await fullTree();
  const root = nodes.find((n) => !n.parentId) || nodes[0];
  const roles = {};
  for (const n of nodes) if (!n.ignored) roles[val(n.role)] = (roles[val(n.role)] || 0) + 1;
  return { count: nodes.length, notIgnored: nodes.filter((n) => !n.ignored).length, roles, tree: outline(byId, root, false) };
});

const ribbonRead = async () => ({
  ribbon: await dom(RIBBON),
  containers: await dom(RIBBON + ' > *'),
  buttons: await dom(BUTTONS),
  ax: await subtree(RIBBON, true),
  axNotIgnored: await subtree(RIBBON, false),
});

await step('s02-ribbon', async () => ({
  ...(await ribbonRead()),
  toggles: await dom('.sidebar-toggle-button'),
  togglesAx: [await subtree('.sidebar-toggle-button.mod-left', true), await subtree('.sidebar-toggle-button.mod-right', true)],
  vaultProfile: await dom('.workspace-sidedock-vault-profile, .workspace-sidedock-vault-profile .clickable-icon, .workspace-drawer-vault-switcher'),
  vaultProfileAx: await subtree('.workspace-sidedock-vault-profile', false),
}));

await step('s03-all-buttons', async () => {
  const enabled = await ev(`
    const res = {};
    for (const id of ['zk-prefixer', 'random-note', 'audio-recorder', 'workspaces']) {
      const p = app.internalPlugins.plugins[id];
      if (p && !p.enabled) await p.enable(true);
      res[id] = !!(p && p.enabled);
    }
    await new Promise((r) => setTimeout(r, 800));
    return res;`);
  return { enabled, ...(await ribbonRead()) };
});

await step('s04-tooltip', async () => {
  const res = [];
  const n = (await dom(BUTTONS)).length;
  // The first hover of a session raised nothing: warm it up on the last button.
  await c.hover(BUTTONS, n - 1); await sleep(1200);
  for (let i = 0; i < n; i++) {
    await c.mouseMove(800, 500); await sleep(300);
    const r = await c.hover(BUTTONS, i);
    await sleep(1200);
    const tip = await ev(`
      return Array.from(document.querySelectorAll('.tooltip')).map((t) => {
        const attrs = {}; for (const a of t.attributes) attrs[a.name] = a.value;
        const r = t.getBoundingClientRect();
        return { text: t.textContent, attrs, html: t.outerHTML.slice(0, 400), rect: { x: r.x, y: r.y, w: r.width, h: r.height } };
      });`);
    const entry = { button: i, at: r, tooltip: tip };
    // A fresh window's first hover of button 0 raised none; read the second's.
    if (i === 1) entry.tooltipAx = await subtree('.tooltip', true);
    res.push(entry);
  }
  await c.mouseMove(800, 500);
  return res;
});

await step('s05-keyboard', async () => {
  const res = {};
  res.focusCall = await ev(`
    return Array.from(document.querySelectorAll(${JSON.stringify(BUTTONS)})).map((el) => {
      el.focus();
      return { label: el.getAttribute('aria-label'), tabIndex: el.tabIndex, focused: document.activeElement === el };
    });`);
  const walk = async (mods) => {
    await ev(`app.workspace.activeLeaf && app.workspace.setActiveLeaf(app.workspace.getMostRecentLeaf(), { focus: true }); return true;`);
    await sleep(300);
    const seen = [await active()];
    for (let i = 0; i < 30; i++) { await c.pressKey('Tab', mods); await sleep(60); seen.push(await active()); }
    return seen;
  };
  // Reading view, so Tab is not the editor's indent.
  await ev(`const v = app.workspace.getMostRecentLeaf().view; if (v.getMode && v.getMode() !== 'preview') await app.commands.executeCommandById('markdown:toggle-preview'); return true;`);
  await sleep(500);
  res.tab = await walk({});
  res.shiftTab = await walk({ shift: true });
  res.tabbable = await ev(`
    return Array.from(document.querySelectorAll('*')).filter((el) => el.tabIndex >= 0 && el.getClientRects().length).map((el) => ({
      tag: el.tagName.toLowerCase(), cls: String(el.className).slice(0, 80), label: el.getAttribute('aria-label'), tabindex: el.getAttribute('tabindex') }));`);
  await ev(`await app.commands.executeCommandById('markdown:toggle-preview'); return true;`);
  return res;
});

await step('s06-click', async () => {
  const labels = (await dom(BUTTONS)).map((b) => b.attrs['aria-label']);
  const ix = labels.indexOf('Open command palette');
  const before = (await subtree(RIBBON, false));
  const r = await c.clickElement(BUTTONS, { index: ix });
  await sleep(600);
  const dialog = await subtree('.modal-container, .prompt', false);
  const during = (await subtree(RIBBON, false));
  const focus = await active();
  await c.pressKey('Escape'); await sleep(400);
  return { index: ix, at: r, focusWhileOpen: focus, ribbonUnchanged: JSON.stringify(before) === JSON.stringify(during), dialog, focusAfterEscape: await active() };
});

c.close();
process.exit(0);
