// What issue #47 left open (2026-12-18), on the current Obsidian:
//   s01  the More options menu and the tab header's menu on a note in Live
//        Preview, Source mode and Reading view: the two view-mode rows' labels
//        (their Source mode ones were never captured)
//   s02  the ribbon page: what dragging a row's handle writes and does to the
//        ribbon, and where a deleted button comes back to from "Other ribbon
//        items" and what that writes
//   s03  Settings as a modal (`settingsPopoutWindow` false): its box and its
//        close button, at the window's size and at a narrow one, and whether a
//        click on the backdrop closes it
//   s04  the graph's More options "Copy screenshot": what it raises and puts
//        on the clipboard
//
// Phases: fixtures | run.   ONLY_STEPS=s02 re-runs steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const UDD = process.env.USER_DATA_DIR || '';
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = fs.existsSync(RESULTS) && phase !== 'fixtures' ? JSON.parse(fs.readFileSync(RESULTS, 'utf8')) : {};
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1));
const only = (process.env.ONLY_STEPS || '').split(',').filter(Boolean);
const step = async (id, fn) => {
  if (only.length && !only.includes(id)) return;
  try { out[id] = await fn(); } catch (e) { out[id] = { ERR: e.message, stack: e.stack }; }
  save();
  console.error('[view-menu-leftovers] ' + id);
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Alpha.md'), '# Alpha\n\nSome text and a [[Beta]] link.\n');
  fs.writeFileSync(vp('Beta.md'), '# Beta\n');
  save(); process.exit(0);
}
if (phase === 'after-restart') process.exit(0);

const c = await connect();
out.vaultPath = await c.vaultPath();
out.version = await c.evaluate(`return require('electron').ipcRenderer.sendSync('version');`).catch((e) => ({ ERR: e.message }));
save();

const MENU = `return Array.from(document.querySelectorAll('.menu')).map(m => Array.from(m.querySelectorAll('.menu-item, .menu-separator')).map(e => e.classList.contains('menu-separator') ? '---' : {
    title: ((e.querySelector('.menu-item-title') || e).textContent || '').trim(), section: e.dataset.section || null,
    icon: e.querySelector('.menu-item-icon svg') ? e.querySelector('.menu-item-icon svg').getAttribute('class') : null,
    disabled: e.classList.contains('is-disabled'), checked: e.classList.contains('mod-checked') }));`;
const rect = (sel) => `const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height, cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`;
const closeMenus = async () => { await c.pressKey('Escape'); await sleep(300); await c.pressKey('Escape'); await sleep(300); };

await step('s01', async () => {
  const res = {};
  for (const [name, state] of [['live', "{ mode: 'source', source: false }"], ['source', "{ mode: 'source', source: true }"], ['reading', "{ mode: 'preview' }"]]) {
    await c.evaluate(`const f = app.vault.getAbstractFileByPath('Alpha.md'); const leaf = app.workspace.getLeaf('tab'); await leaf.openFile(f, { state: ${state} }); app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`);
    await sleep(1500);
    const more = await c.evaluate(rect('.workspace-leaf.mod-active .view-header .view-action[aria-label="More options"]'));
    let moreMenu = null;
    if (more) { await c.clickAt(more.cx, more.cy); await sleep(600); moreMenu = await c.evaluate(MENU); await closeMenus(); }
    const tab = await c.evaluate(rect('.workspace-tab-header.is-active'));
    let tabMenu = null;
    if (tab) { await c.clickAt(tab.cx, tab.cy, { button: 'right' }); await sleep(600); tabMenu = await c.evaluate(MENU); await closeMenus(); }
    res[name] = { mode: await c.evaluate(`return app.workspace.activeLeaf.getViewState().state;`), moreMenu, tabMenu };
    save();
  }
  return res;
});

const snapDir = (dir) => {
  const res = {};
  let names = []; try { names = fs.readdirSync(dir); } catch { return res; }
  for (const n of names) { const p = path.join(dir, n); try { const st = fs.statSync(p); if (st.isFile() && /\.json$/.test(n) && st.size < 200000) res[n] = fs.readFileSync(p, 'utf8'); } catch {} }
  return res;
};
const snapshot = () => ({ vault: snapDir(vp('.obsidian')), udd: UDD ? snapDir(UDD) : {} });
const diff = (a, b) => {
  const d = {};
  for (const side of ['vault', 'udd']) for (const k of new Set([...Object.keys(a[side]), ...Object.keys(b[side])])) if (a[side][k] !== b[side][k]) d[side + ':' + k] = { before: a[side][k] ?? null, after: b[side][k] ?? null };
  return d;
};
const ROOT = `const root = app.setting.activeTab && app.setting.activeTab.containerEl;`;
const openInterface = async () => {
  await c.evaluate(`app.setting.open(); return true;`); await sleep(1200);
  await c.evaluate(`app.setting.openTabById('interface'); return true;`); await sleep(900);
};
const RIBBON = `return Array.from(document.querySelectorAll('.side-dock-ribbon .side-dock-ribbon-action')).map(a => a.getAttribute('aria-label') + (a.offsetWidth ? '' : ' (hidden)'));`;
const PAGE = `${ROOT} const d = root.ownerDocument; const box = d.querySelector('.vertical-tab-content-container');
  const shown = (e) => d.defaultView.getComputedStyle(e).display !== 'none' && e.getClientRects().length > 0;
  const page = Array.from(box.children).find(e => e !== root && shown(e) && !root.contains(e));`;
const pageRows = `${PAGE} if (!page) return null; return Array.from(page.querySelectorAll('.setting-item, .mobile-option-setting-item')).map(e => ({ cls: e.className, name: ((e.querySelector('.setting-item-name, .mobile-option-setting-item-name') || e).textContent || '').trim(), drag: !!e.querySelector('.mobile-option-setting-drag-icon, [class*=drag]'), icons: Array.from(e.querySelectorAll('[aria-label]')).map(x => x.getAttribute('aria-label')) }));`;

await step('s02', async () => {
  const res = {};
  await openInterface();
  await c.evaluate(`${ROOT} const it = Array.from(root.querySelectorAll('.setting-item')).find(it => /^Ribbon menu configuration$/.test(((it.querySelector('.setting-item-name')||{}).textContent||'').trim())); it.click(); return true;`);
  await sleep(1200);
  res.rows0 = await c.evaluate(pageRows);
  res.ribbon0 = await c.evaluate(RIBBON);
  // Drag the first row's handle down over the third.
  const geo = await c.evaluate(`${PAGE} const rows = Array.from(page.querySelectorAll('.setting-item')).filter(r => r.querySelector('.mod-drag-handle')); const h = (r) => { const e = r.querySelector('.mod-drag-handle'); const b = e.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2, w: b.width, cls: e.className }; }; return rows.map(h);`);
  res.handles = geo;
  const before = snapshot();
  if (geo.length > 3) {
    res.drag = await c.dragAndDrop(geo[0].cx, geo[0].cy, geo[3].cx, geo[3].cy + 6).catch((e) => ({ ERR: e.message }));
    await sleep(1500);
    res.afterDrag = { files: diff(before, snapshot()), rows: await c.evaluate(pageRows), ribbon: await c.evaluate(RIBBON) };
    save();
    // Pointer-driven reorder, in case the rows are not HTML5-draggable.
    const geo2 = await c.evaluate(`${PAGE} const rows = Array.from(page.querySelectorAll('.setting-item')).filter(r => r.querySelector('.mod-drag-handle')); return rows.map(r => { const e = r.querySelector('.mod-drag-handle'); const b = e.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 }; });`);
    const b2 = snapshot();
    await c.drag(geo2[0].cx, geo2[0].cy, geo2[3].cx - 40, geo2[3].cy + 10, { steps: 40, pauseMs: 60 }).catch((e) => { res.dragErr = e.message; });
    await sleep(1500);
    res.afterPointerDrag = { files: diff(b2, snapshot()), rows: await c.evaluate(pageRows), ribbon: await c.evaluate(RIBBON) };
  }
  // Delete one, then put it back.
  const b3 = snapshot();
  res.deleted = await c.evaluate(`${PAGE} const x = page.querySelector('[aria-label="Delete"]'); const row = x.closest('.setting-item, .mobile-option-setting-item'); const name = row.textContent.trim(); x.click(); return name;`);
  await sleep(1200);
  res.afterDelete = { files: diff(b3, snapshot()), rows: await c.evaluate(pageRows), ribbon: await c.evaluate(RIBBON) };
  save();
  res.otherRows = await c.evaluate(`${PAGE} const h = Array.from(page.querySelectorAll('.setting-item-heading, h1,h2,h3,h4')).map(e => e.textContent.trim()); const html = page.outerHTML.replace(/<svg[^]*?<\\/svg>/g, (m) => '<svg ' + ((m.match(/class="([^"]*)"/) || [])[1] || '') + '/>'); return { headings: h, html: html.slice(-5000) };`);
  const b4 = snapshot();
  res.putBack = await c.evaluate(`${PAGE} const others = Array.from(page.querySelectorAll('[aria-label]')).filter(e => !/Delete/.test(e.getAttribute('aria-label'))).map(e => e.getAttribute('aria-label')); const add = page.querySelector('.setting-item.mod-action'); if (add) add.click(); return { others, clicked: add ? add.textContent.trim() : null };`);
  await sleep(1200);
  res.afterPutBack = { files: diff(b4, snapshot()), rows: await c.evaluate(pageRows), ribbon: await c.evaluate(RIBBON) };
  await c.evaluate(`app.setting.close(); return true;`);
  return res;
});

await step('s03', async () => {
  const res = {};
  await c.evaluate(`app.vault.setConfig('settingsPopoutWindow', false); return true;`);
  const box = `const m = document.querySelector('.modal.mod-settings'); const bg = document.querySelector('.modal-bg'); const x = document.querySelector('.modal-close-button, .modal.mod-settings [aria-label="Close"], .modal.mod-settings .clickable-icon[aria-label]');
    const r = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; };
    return { inner: [innerWidth, innerHeight], modal: r(m), bg: r(bg), close: r(x), closeCls: x ? x.className : null, closeIn: x ? (x.closest('.modal.mod-settings') ? 'modal' : 'outside') : null, closeIcon: x && x.querySelector('svg') ? x.querySelector('svg').getAttribute('class') : null,
      cs: m ? { width: getComputedStyle(m).width, height: getComputedStyle(m).height, maxWidth: getComputedStyle(m).maxWidth, maxHeight: getComputedStyle(m).maxHeight } : null };`;
  await c.evaluate(`app.setting.open(); return true;`); await sleep(1500);
  res.default = await c.evaluate(box);
  // Click on the backdrop, outside the modal.
  const m = res.default.modal;
  if (m) {
    await c.clickAt(Math.max(5, m.x / 2), m.y + m.h / 2);
    await sleep(700);
    res.afterBackdropClick = await c.evaluate(`return { open: !!document.querySelector('.modal.mod-settings') };`);
  }
  // Narrow windows, if the window can be resized from here.
  res.resizeApi = await c.evaluate(`let w; try { w = require('@electron/remote').getCurrentWindow(); } catch (e) { try { w = require('electron').remote.getCurrentWindow(); } catch (e2) { return { ERR: e2.message }; } } return { size: w.getSize(), maximized: w.isMaximized() };`).catch((e) => ({ ERR: e.message }));
  if (res.resizeApi && res.resizeApi.size) {
    const W = (fn) => `let w; try { w = require('@electron/remote').getCurrentWindow(); } catch (e) { w = require('electron').remote.getCurrentWindow(); } ${fn}`;
    await c.evaluate(`app.setting.close(); return true;`);
    res.narrow = [];
    const orig = res.resizeApi.size;
    for (const [ww, hh] of [[900, 700], [700, 600], [1500, 1000]]) {
      await c.evaluate(W(`if (w.isMaximized()) w.unmaximize(); w.setSize(${ww}, ${hh}); return true;`));
      await sleep(1000);
      await c.evaluate(`app.setting.open(); return true;`); await sleep(1500);
      res.narrow.push({ asked: [ww, hh], ...(await c.evaluate(box)) });
      await c.evaluate(`app.setting.close(); return true;`); await sleep(500);
      save();
    }
    await c.evaluate(W(`w.setSize(${orig[0]}, ${orig[1]}); return true;`));
  }
  await c.evaluate(`app.setting.close(); app.vault.setConfig('settingsPopoutWindow', true); return true;`);
  return res;
});

await step('s04', async () => {
  const res = {};
  await c.evaluate(`app.commands.executeCommandById('graph:open'); return true;`);
  await sleep(2500);
  const more = await c.evaluate(rect('.workspace-leaf.mod-active .view-header .view-action[aria-label="More options"]'));
  await c.clickAt(more.cx, more.cy); await sleep(600);
  res.menu = await c.evaluate(MENU);
  const row = await c.evaluate(`const e = Array.from(document.querySelectorAll('.menu-item')).find(x => /Copy screenshot/.test(x.textContent)); if (!e) return null; const b = e.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
  if (row) {
    await c.evaluate(`require('electron').clipboard.clear(); return true;`);
    await c.clickAt(row.cx, row.cy);
    await sleep(1500);
    res.notice = await c.evaluate(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent.trim());`);
    res.clipboard = await c.evaluate(`const cb = require('electron').clipboard; const img = cb.readImage(); return { formats: cb.availableFormats(), image: img.isEmpty() ? null : img.getSize(), text: cb.readText().slice(0, 100) };`);
  }
  await closeMenus();
  return res;
});

save();
c.close();
process.exit(0);
