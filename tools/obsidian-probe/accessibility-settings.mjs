// What Obsidian exposes to assistive technology inside Settings, read from
// Chromium's own accessibility tree (CDP `Accessibility.getFullAXTree`) beside
// the DOM facts that bear on it, as `accessibility-shell-buttons.mjs` read the
// shell's buttons and the titled modals. Per step:
//   s00  the version (the title), `updateDisabled`, the viewport, and the
//        trust question a vault with a plugins folder opens on
//   s01  Settings opened by its command: the modal's containers, its close
//        button, the section list on the left (every `.vertical-tab-header`
//        group and `.vertical-tab-nav-item`: role, `aria-*`, `tabindex`,
//        classes) and the list's subtree; what marks the selected section
//   s02  every section in turn (`app.setting.openTabById`): each
//        `.setting-item`'s name and description and, for every control in
//        it (toggle, dropdown, slider, text, number and colour input, text
//        area, button, clickable icon, search field), the DOM facts and the
//        node Chromium makes of it: role, name and where the name is from,
//        description, value, checked, expanded, disabled, the slider's
//        numbers; the roles of the whole section counted
//   s03  the Hotkeys section: the search field, the filter, a command's row
//        with and without a hotkey, the row's icons and their labels, and
//        the row while it waits for a key
//   s04  Core plugins and Community plugins (restricted mode on; then turned
//        off with one plugin of the fixture installed and enabled): the
//        rows, their toggles and icons, and the plugin's own settings tab
//   s05  the Command palette section's pinned commands: the rows' drag
//        handle and Delete, and the "+" that adds one
//   s06  a dropdown opened and a toggle clicked and tabbed to: what changes
//        in the tree, where Tab goes from the section list
//   s07  the setting-row controls of the titled modals the last probe left:
//        Export to PDF's rows and File recovery's
//   s08  the pages a navigable row opens (CSS snippets, a font's, Excluded
//        files, Ribbon menu configuration): the row itself, the page's back
//        button and title, and the controls on the page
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
  console.error('[accessibility-settings] ' + id);
};

// A plugin with a settings tab of every control kind, so "a plugin-provided
// settings tab" is read from Obsidian too.
const PLUGIN_MAIN = `
const { Plugin, PluginSettingTab, Setting } = require('obsidian');
class Tab extends PluginSettingTab {
  display() {
    const el = this.containerEl; el.empty();
    new Setting(el).setName('Probe toggle').setDesc('A toggle of the probe plugin.').addToggle((t) => t.setValue(true));
    new Setting(el).setName('Probe text').setDesc('A text field.').addText((t) => t.setPlaceholder('Type here').setValue('abc'));
    new Setting(el).setName('Probe area').setDesc('A text area.').addTextArea((t) => t.setValue('two\\nlines'));
    new Setting(el).setName('Probe dropdown').setDesc('A dropdown.').addDropdown((d) => d.addOption('a', 'First').addOption('b', 'Second').setValue('b'));
    new Setting(el).setName('Probe slider').setDesc('A slider.').addSlider((s) => s.setLimits(0, 10, 1).setValue(4).setDynamicTooltip());
    new Setting(el).setName('Probe button').setDesc('Two buttons.').addButton((b) => b.setButtonText('Run').setCta()).addExtraButton((b) => b.setIcon('reset').setTooltip('Restore default'));
  }
}
module.exports = class extends Plugin { onload() { this.addSettingTab(new Tab(this.app, this)); } };
`;

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian/plugins/a11y-probe'), { recursive: true });
  fs.mkdirSync(vp('Templates'), { recursive: true });
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nSome text and a [[Beta]] link.\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n');
  fs.writeFileSync(vp('Templates/Daily.md'), 'daily\n');
  fs.writeFileSync(vp('.obsidian/plugins/a11y-probe/manifest.json'), JSON.stringify({
    id: 'a11y-probe', name: 'A11y probe', version: '0.0.1', minAppVersion: '1.0.0', description: 'Rows of every kind.', author: 'probe',
  }));
  fs.writeFileSync(vp('.obsidian/plugins/a11y-probe/main.js'), PLUGIN_MAIN);
  // 1.15.1 opens Settings in a window of its own unless this is off; as the
  // vault window's modal it is in the page this probe reads.
  fs.writeFileSync(vp('.obsidian/app.json'), JSON.stringify({ settingsPopoutWindow: false }, null, 2));
  fs.writeFileSync(vp('.obsidian/command-palette.json'), JSON.stringify({ pinned: ['editor:toggle-bold', 'app:go-back'] }, null, 2));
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
  const value = val(n.value); if (value !== undefined && value !== '') b.value = typeof value === 'string' ? value.slice(0, 80) : value;
  for (const p of n.properties || []) b[p.name] = val(p.value);
  return b;
};
const axIndex = async () => {
  const { nodes } = await c.send('Accessibility.getFullAXTree');
  return { nodes, byId: new Map(nodes.map((n) => [n.nodeId, n])), byDom: new Map(nodes.filter((n) => n.backendDOMNodeId).map((n) => [n.backendDOMNodeId, n])) };
};
const outline = (byId, root) => {
  const walk = (n) => {
    if (val(n.role) === 'InlineTextBox') return [];
    const kids = val(n.role) === 'textbox' && !n.ignored ? [] : (n.childIds || []).map((id) => byId.get(id)).filter(Boolean).flatMap(walk);
    if (n.ignored) return kids;
    const b = brief(n);
    if (kids.length) b.children = kids;
    return [b];
  };
  return walk(root);
};
const backendIds = async (selector) => {
  const { root } = await c.send('DOM.getDocument', { depth: 0 });
  const { nodeIds } = await c.send('DOM.querySelectorAll', { nodeId: root.nodeId, selector });
  const ids = [];
  for (const nodeId of nodeIds) ids.push((await c.send('DOM.describeNode', { nodeId })).node.backendNodeId);
  return ids;
};
/** The AX subtree of the `index`th element matching `selector`. */
const subtree = async (selector, index = 0) => {
  const ids = await backendIds(selector);
  if (ids[index] === undefined) return { missing: selector };
  const { byId, byDom } = await axIndex();
  const ax = byDom.get(ids[index]);
  if (!ax) return { noAxNode: selector };
  return outline(byId, ax);
};
const roles = (tree) => {
  const count = {};
  const walk = (n) => { count[n.role] = (count[n.role] || 0) + 1; (n.children || []).forEach(walk); };
  (Array.isArray(tree) ? tree : []).forEach(walk);
  return count;
};
/** The DOM facts of every element matching `selector` that bear on the tree,
 * each with the node Chromium makes of it (`ax`; `ignored` when it makes none). */
const dom = async (selector) => {
  const facts = await ev(`
  return Array.from(document.querySelectorAll(${JSON.stringify(selector)})).map((el) => {
    const r = el.getBoundingClientRect();
    const attrs = {}; for (const a of el.attributes) if (a.name !== 'style') attrs[a.name] = a.value.slice(0, 160);
    const icon = el.querySelector('svg');
    const item = el.closest('.setting-item');
    return { tag: el.tagName.toLowerCase(), attrs, tabIndex: el.tabIndex, disabled: el.disabled === true,
      type: el.type || undefined, value: typeof el.value === 'string' ? el.value.slice(0, 80) : undefined,
      checked: typeof el.checked === 'boolean' ? el.checked : undefined,
      min: el.min || undefined, max: el.max || undefined, step: el.step || undefined,
      options: el.tagName === 'SELECT' ? Array.from(el.options).map((o) => o.textContent) : undefined,
      labels: el.labels ? el.labels.length : undefined,
      row: item ? (item.querySelector('.setting-item-name') || {}).textContent : undefined,
      text: el.textContent.slice(0, 120), icon: icon ? icon.getAttribute('class') : null,
      rect: { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) } };
  });`);
  const ids = await backendIds(selector);
  const { byDom } = await axIndex();
  facts.forEach((f, ix) => {
    const ax = byDom.get(ids[ix]);
    f.ax = !ax ? null : ax.ignored ? { ignored: true } : brief(ax);
  });
  return facts;
};
const run = (id) => ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`);
const SETTINGS = '.modal.mod-settings';
const CONTENT = SETTINGS + ' .vertical-tab-content';
const CONTROLS = ['.checkbox-container', 'input', 'select', 'textarea', 'button', '.clickable-icon', '.extra-setting-button', '[aria-label]', '[role]', '[tabindex]']
  .map((s) => `${CONTENT} ${s}`).join(', ');
/** The rows of the section showing: name, description, and whether it is a heading. */
const rows = () => ev(`
  return Array.from(document.querySelectorAll(${JSON.stringify(CONTENT + ' .setting-item')})).map((el) => ({
    cls: el.className, name: (el.querySelector('.setting-item-name') || {}).textContent,
    desc: ((el.querySelector('.setting-item-description') || {}).textContent || '').slice(0, 200),
    controls: Array.from(el.querySelectorAll('.setting-item-control > *')).map((k) => k.tagName.toLowerCase() + '.' + String(k.className).split(' ').join('.')),
  }));`);
const openSettings = async () => {
  await ev(`app.setting.open(); return true;`); await sleep(1200);
};
const section = async (id) => {
  await ev(`app.setting.openTabById(${JSON.stringify(id)}); return true;`); await sleep(700);
  const ax = await subtree(CONTENT);
  const all = await rows();
  const controls = await dom(CONTROLS);
  // Hotkeys has a row per command, each like the next: the roles are counted
  // over all of them and the first rows kept.
  const CUT = 40;
  if (all.length <= CUT) return { rows: all, controls, roles: roles(ax), ax };
  const kept = new Set(all.slice(0, CUT).map((r) => r.name));
  return { rowCount: all.length, cutTo: CUT, rows: all.slice(0, CUT), controls: controls.filter((x) => !x.row || kept.has(x.row)), roles: roles(ax) };
};

await step('s00-context', async () => ({
  title: await ev('return document.title;'),
  userAgent: await ev('return navigator.userAgent;'),
  updateDisabled: (() => { try { return JSON.parse(fs.readFileSync(path.join(process.env.USER_DATA_DIR || '', 'obsidian.json'), 'utf8')).updateDisabled === true; } catch { return null; } })(),
  vault: await c.vaultPath(),
  viewport: await ev('return { w: innerWidth, h: innerHeight };'),
  // A vault with a plugins folder opens on "Do you trust the author of this
  // vault?": answered with restricted mode, which s04 reads and then lifts.
  trust: await ev(`const m = document.querySelector('.modal.mod-trust-folder'); if (!m) return null;
    const b = Array.from(m.querySelectorAll('button')); const pick = b.find((x) => /Restricted/i.test(x.textContent));
    const r = { buttons: b.map((x) => x.textContent.trim()), clicked: pick ? pick.textContent.trim() : null }; if (pick) pick.click(); return r;`),
}));
await sleep(800);

await step('s01-settings-shell', async () => {
  const res = {};
  res.ran = await run('app:open-settings'); await sleep(1500);
  res.inThisWindow = await ev(`return !!document.querySelector(${JSON.stringify(SETTINGS)});`);
  if (!res.inThisWindow) await openSettings();
  res.containers = await dom(`.modal-container, ${SETTINGS}, ${SETTINGS} > *, ${SETTINGS} .vertical-tab-header, ${SETTINGS} .vertical-tab-header-group, ${SETTINGS} .vertical-tab-header-group-title, ${SETTINGS} .vertical-tab-header-group-items, ${CONTENT}`);
  res.close = await dom(`${SETTINGS} .modal-close-button, .modal-container .modal-close-button`);
  res.title = await dom(`${SETTINGS} .modal-title, ${SETTINGS} .modal-header`);
  res.nav = await dom(`${SETTINGS} .vertical-tab-nav-item`);
  res.navAx = await subtree(`${SETTINGS} .vertical-tab-header`);
  res.focus = await ev(`const el = document.activeElement; return el ? { tag: el.tagName.toLowerCase(), cls: String(el.className).slice(0, 120) } : null;`);
  res.tabs = await ev(`return { setting: app.setting.settingTabs.map((t) => ({ id: t.id, name: t.name })), plugin: app.setting.pluginTabs.map((t) => ({ id: t.id, name: t.name })), active: app.setting.activeTab && app.setting.activeTab.id };`);
  // Select another section: what moves.
  await ev(`app.setting.openTabById('appearance'); return true;`); await sleep(500);
  res.navAfterAppearance = (await dom(`${SETTINGS} .vertical-tab-nav-item`)).filter((n) => /is-active/.test(n.attrs.class));
  return res;
});

await step('s02-sections', async () => {
  const res = {};
  // Every core plugin that has a tab on, so each tab is there to read.
  res.enabled = await ev(`
    const on = {};
    for (const [id, p] of Object.entries(app.internalPlugins.plugins)) {
      if (['sync', 'publish'].includes(id)) continue;
      if (!p.enabled) { try { await p.enable(true); } catch (e) { on[id] = 'ERR ' + e.message; continue; } }
      on[id] = p.enabled;
    }
    await new Promise((r) => setTimeout(r, 1500));
    return on;`);
  await ev(`app.setting.close(); return true;`); await sleep(500);
  await openSettings();
  const tabs = await ev(`return app.setting.settingTabs.map((t) => t.id).concat(app.setting.pluginTabs.map((t) => t.id));`);
  res.tabs = tabs;
  for (const id of tabs) res[id] = await section(id);
  return res;
});

await step('s03-hotkeys', async () => {
  const res = {};
  await ev(`app.setting.openTabById('hotkeys'); return true;`); await sleep(900);
  res.header = (await dom(`${CONTENT} .hotkey-search-container *, ${CONTENT} .hotkey-filter-container *, ${CONTENT} .search-input-container *`)).filter((x) => !['path', 'rect', 'circle', 'line'].includes(x.tag));
  await c.clickElement(`${CONTENT} input[type=search]`); await sleep(200);
  await c.typeText('Toggle bold'); await sleep(900);
  res.rows = await rows();
  const ROW = `${CONTENT} .setting-item`;
  const drawn = (list) => list.filter((x) => !['path', 'rect', 'circle', 'line'].includes(x.tag));
  res.rowDom = drawn(await dom(`${ROW}, ${ROW} *`));
  res.rowAx = await subtree(ROW);
  // The "+": the row then waits for a key.
  res.addClick = await c.clickElement(`${ROW} .setting-add-hotkey-button`); await sleep(500);
  res.capturing = drawn(await dom(`${ROW} *`));
  res.capturingAx = await subtree(ROW);
  // A key: the row is then a customized one, with its "Restore default".
  await c.pressKey('j', { ctrl: true, alt: true }); await sleep(700);
  res.customized = drawn(await dom(`${ROW} *`));
  res.customizedAx = await subtree(ROW);
  res.restoreClick = await c.clickElement(`${ROW} .setting-restore-hotkey-button`).catch((e) => ({ ERR: e.message })); await sleep(500);
  res.afterRestore = (await dom(`${ROW} *`)).map((x) => x.attrs['aria-label']).filter(Boolean);
  await c.pressKey('Escape'); await sleep(400);
  res.stillOpen = await ev(`return !!document.querySelector(${JSON.stringify(SETTINGS)});`);
  if (!res.stillOpen) await openSettings();
  return res;
});

await step('s04-plugins', async () => {
  const res = {};
  res.core = await section('plugins');
  res.communityRestricted = await section('community-plugins');
  res.turnedOn = await ev(`
    await app.plugins.setEnable(true);
    await app.plugins.loadManifests();
    await app.plugins.enablePluginAndSave('a11y-probe');
    await new Promise((r) => setTimeout(r, 1200));
    return { enabled: app.plugins.isEnabled(), plugins: Object.keys(app.plugins.plugins) };`);
  await ev(`app.setting.close(); return true;`); await sleep(500);
  await openSettings();
  res.community = await section('community-plugins');
  res.navAx = await subtree(`${SETTINGS} .vertical-tab-header`);
  res.pluginTab = await section('a11y-probe');
  return res;
});

await step('s05-pinned-commands', async () => {
  const res = await section('command-palette');
  res.all = (await dom(`${CONTENT} *`)).filter((x) => !['path', 'rect', 'circle', 'line'].includes(x.tag));
  return res;
});

await step('s06-operate', async () => {
  const res = {};
  await ev(`app.setting.openTabById('editor'); return true;`); await sleep(700);
  const toggles = await dom(`${CONTENT} .checkbox-container`);
  res.toggleBefore = toggles[0];
  res.toggleClick = await c.clickElement(`${CONTENT} .checkbox-container`); await sleep(500);
  res.toggleAfter = (await dom(`${CONTENT} .checkbox-container`))[0];
  res.toggleInputAfter = (await dom(`${CONTENT} .checkbox-container input`))[0];
  await c.clickElement(`${CONTENT} .checkbox-container`); await sleep(400);
  // Tab from the modal as opened: where the focus goes, eight stops.
  await ev(`app.setting.close(); return true;`); await sleep(400);
  await openSettings();
  await ev(`app.setting.openTabById('editor'); return true;`); await sleep(600);
  res.tabStops = [];
  for (let i = 0; i < 8; i++) {
    await c.pressKey('Tab'); await sleep(250);
    res.tabStops.push(await ev(`const el = document.activeElement; const item = el && el.closest('.setting-item'); return el ? { tag: el.tagName.toLowerCase(), type: el.type, cls: String(el.className).slice(0, 80), label: el.getAttribute('aria-label'), row: item ? (item.querySelector('.setting-item-name') || {}).textContent : null, text: el.textContent.slice(0, 40) } : null;`));
  }
  // Space on a focused toggle, if Tab reached one.
  const { byId, nodes } = await axIndex();
  const focused = nodes.find((n) => (n.properties || []).some((p) => p.name === 'focused' && val(p.value)) && !n.ignored && val(n.role) !== 'RootWebArea');
  res.focusedAx = focused ? brief(focused) : null;
  void byId;
  // A dropdown: a native <select>; what the tree says of it closed.
  res.select = (await dom(`${CONTENT} select`))[0];
  res.selectAx = await subtree(`${CONTENT} select`);
  return res;
});

await step('s07-modal-rows', async () => {
  const res = {};
  await ev(`app.setting.close(); return true;`); await sleep(500);
  await ev(`await app.workspace.openLinkText('Alpha', '', false); return true;`); await sleep(800);
  const MODAL = '.modal-container';
  for (const id of ['workspace:export-pdf', 'file-recovery:open']) {
    await ev(`app.workspace.setActiveLeaf(app.workspace.getMostRecentLeaf(), { focus: true }); return true;`); await sleep(200);
    const entry = { ran: await run(id).catch((e) => ({ ERR: e.message })) };
    await sleep(1200);
    entry.rows = await ev(`
      return Array.from(document.querySelectorAll('.modal-container .setting-item')).map((el) => ({
        name: (el.querySelector('.setting-item-name') || {}).textContent,
        desc: ((el.querySelector('.setting-item-description') || {}).textContent || '').slice(0, 200) }));`);
    entry.controls = await dom(`${MODAL} .checkbox-container, ${MODAL} input, ${MODAL} select, ${MODAL} button, ${MODAL} .clickable-icon`);
    for (let i = 0; i < 3; i++) { await c.pressKey('Escape'); await sleep(300); }
    res[id] = entry;
  }
  return res;
});

await step('s08-pages', async () => {
  const res = {};
  await openSettings();
  const NAVIGABLE = `${CONTENT} .setting-item.mod-navigable`;
  const PAGE = `${SETTINGS} .setting-page-back-button, ${SETTINGS} .setting-page-title, ${SETTINGS} .setting-page-titlebar, ${SETTINGS} .modal-header, ${SETTINGS} .modal-header *`;
  for (const [tab, row] of [['appearance', 'CSS snippets'], ['appearance', 'Interface font'], ['file', 'Excluded files'], ['interface', 'Ribbon menu configuration']]) {
    await ev(`app.setting.openTabById(${JSON.stringify(tab)}); return true;`); await sleep(600);
    const entry = { navigable: (await dom(NAVIGABLE)).filter((x) => x.row === row) };
    const ix = await ev(`return Array.from(document.querySelectorAll(${JSON.stringify(NAVIGABLE)})).findIndex((el) => (el.querySelector('.setting-item-name') || {}).textContent === ${JSON.stringify(row)});`);
    if (ix < 0) { entry.missing = true; res[row] = entry; continue; }
    entry.click = await c.clickElement(NAVIGABLE, { index: ix }); await sleep(800);
    entry.header = await dom(PAGE);
    entry.rows = await rows();
    entry.controls = (await dom(`${SETTINGS} .vertical-tab-content-container .checkbox-container, ${SETTINGS} .vertical-tab-content-container input, ${SETTINGS} .vertical-tab-content-container button, ${SETTINGS} .vertical-tab-content-container [aria-label]`));
    entry.back = await ev(`const b = document.querySelector('.setting-page-back-button'); if (!b) return null; b.click(); return true;`); await sleep(500);
    res[row] = entry;
  }
  await ev(`app.setting.close(); return true;`); await sleep(400);
  return res;
});

out.end = { title: await ev('return document.title;') };
save();
c.close();
process.exit(0);
