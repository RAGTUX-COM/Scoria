// Two leftovers of the Interface tab probe (2026-12-12), on the current
// Obsidian. Per step:
//   s01  the graph view's More options -> Copy screenshot: the menu, any
//        submenu or modal it opens, and what reaches the clipboard. The
//        clipboard calls are wrapped first (Electron's `clipboard.writeImage`
//        and `write`, `navigator.clipboard.write`), so what was written is
//        recorded whatever the session's clipboard does: the image's size
//        against the graph's canvas, the view and `devicePixelRatio`, its
//        corner pixels (background), and the PNG itself beside the results
//        (`SHOTS` names the folder; default beside RESULTS)
//   s02  the same in the light theme, for the background
//   s03  Settings -> Interface -> Ribbon menu configuration: the drag
//        handle's markup, tabindex and role; a mouse drag of the third row's
//        handle to above the first (and, if the mouse drag does not move it,
//        an HTML5 drag): the rows during the drag, the rows and the ribbon
//        after, and every file written (workspace.json's left-ribbon)
//   s04  Delete one button, then click it under Other ribbon items: what is
//        written and where the button comes back, on the page and on the ribbon
//   s05  quit; after-restart: the ribbon's order and workspace.json as read
//        at launch
// Settings is opened as the modal in the vault window (`settingsPopoutWindow`
// false in the fixtures' app.json), so the CDP mouse reaches its rows.
//
// Phases: fixtures | run | after-restart.   ONLY_STEPS=s01,s03 re-runs steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const UDD = process.env.USER_DATA_DIR || '';
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const SHOTS = process.env.SHOTS || RESULTS.replace(/\.json$/, '') + '-shots';
const vp = (rel) => path.join(VAULT, rel);

const out = fs.existsSync(RESULTS) && phase !== 'fixtures' ? JSON.parse(fs.readFileSync(RESULTS, 'utf8')) : {};
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1));
const only = (process.env.ONLY_STEPS || '').split(',').filter(Boolean);
const step = async (id, fn) => {
  if (only.length && !only.includes(id)) return;
  try { out[id] = await fn(); } catch (e) { out[id] = { ERR: e.message, stack: e.stack }; }
  save();
  console.error('[graph-screenshot-ribbon-drag] ' + id);
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('.obsidian/app.json'), '{\n  "settingsPopoutWindow": false\n}');
  const names = ['Alpha', 'Beta', 'Gamma', 'Delta', 'Epsilon'];
  names.forEach((n, i) => fs.writeFileSync(vp(n + '.md'), `# ${n}\n\nLinks to [[${names[(i + 1) % names.length]}]] and [[${names[(i + 2) % names.length]}]].\n`));
  out.fixtures = fs.readdirSync(VAULT);
  save();
  process.exit(0);
}

const workspace = () => { try { return fs.readFileSync(vp('.obsidian/workspace.json'), 'utf8'); } catch { return null; } };
const ribbonOf = (text) => { try { return JSON.parse(text)['left-ribbon'] ?? null; } catch { return 'unparsed'; } };
const RIBBON = `return Array.from(document.querySelectorAll('.side-dock-ribbon .side-dock-ribbon-action')).map(a => a.getAttribute('aria-label') + (a.offsetWidth ? '' : ' (hidden)'));`;

const c = await connect();
out[phase + '-version'] = await c.evaluate(`return { app: require('electron').ipcRenderer.sendSync('version'), title: document.title };`).catch((e) => ({ ERR: e.message }));
out[phase + '-vaultPath'] = await c.vaultPath();
save();

if (phase === 'after-restart') {
  await sleep(2500);
  out.restart = {
    ribbon: await c.evaluate(RIBBON),
    leftRibbon: ribbonOf(workspace()),
    title: await c.evaluate(`return document.title;`),
  };
  save();
  c.close();
  process.exit(0);
}

// ---- the graph's Copy screenshot -----------------------------------------
const HOOK = `
  const el = require('electron');
  window.__shots = [];
  const rec = (how, img) => {
    const r = { how, at: Date.now() };
    try {
      if (img && img.getSize) { r.size = img.getSize(); r.png = img.toPNG().toString('base64'); r.empty = img.isEmpty(); }
      else if (img && typeof img === 'object') r.keys = Object.keys(img);
    } catch (e) { r.err = e.message; }
    window.__shots.push(r);
  };
  if (!el.clipboard.__wrapped) {
    const wi = el.clipboard.writeImage.bind(el.clipboard);
    el.clipboard.writeImage = (img, t) => { rec('clipboard.writeImage', img); return wi(img, t); };
    const w = el.clipboard.write.bind(el.clipboard);
    el.clipboard.write = (data, t) => { rec('clipboard.write', data && data.image); window.__shots[window.__shots.length - 1].dataKeys = Object.keys(data || {}); return w(data, t); };
    el.clipboard.__wrapped = true;
  }
  if (navigator.clipboard && !navigator.clipboard.__wrapped) {
    const nw = navigator.clipboard.write.bind(navigator.clipboard);
    navigator.clipboard.write = async (items) => {
      const r = { how: 'navigator.clipboard.write', items: [] };
      for (const it of items) {
        const one = { types: it.types };
        for (const t of it.types) {
          if (t.startsWith('image/')) {
            const b = await it.getType(t);
            const buf = new Uint8Array(await b.arrayBuffer());
            let s = ''; for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
            one.png = btoa(s); one.bytes = buf.length;
          }
        }
        r.items.push(one);
      }
      window.__shots.push(r);
      try { return await nw(items); } catch (e) { r.writeErr = e.message; }
    };
    navigator.clipboard.__wrapped = true;
  }
  return true;`;

const graphFacts = `const leaf = app.workspace.getLeavesOfType('graph')[0]; if (!leaf) return null;
  const v = leaf.view; const ce = v.contentEl || v.containerEl;
  const cv = ce.querySelector('canvas');
  const cs = getComputedStyle(ce);
  const r = v.renderer || v.dataEngine && v.dataEngine.renderer || null;
  return {
    dpr: window.devicePixelRatio,
    content: [ce.clientWidth, ce.clientHeight],
    canvas: cv ? { w: cv.width, h: cv.height, cssW: cv.clientWidth, cssH: cv.clientHeight } : null,
    contentBg: cs.backgroundColor,
    bodyBg: getComputedStyle(document.body).getPropertyValue('--background-primary'),
    graphBg: getComputedStyle(ce).getPropertyValue('--graph-background') || null,
    rendererKeys: r ? Object.keys(r).slice(0, 80) : null,
    scale: r ? r.scale : null,
    textAlpha: r ? r.textAlpha ?? null : null,
    viewProtoKeys: Object.getOwnPropertyNames(Object.getPrototypeOf(v)),
    rendererProtoKeys: r ? Object.getOwnPropertyNames(Object.getPrototypeOf(r)) : null,
  };`;

const pngInfo = (b64, name) => {
  if (!b64) return null;
  const buf = Buffer.from(b64, 'base64');
  fs.mkdirSync(SHOTS, { recursive: true });
  const file = path.join(SHOTS, name);
  fs.writeFileSync(file, buf);
  // IHDR: width, height, bit depth, colour type (6 = RGBA, 2 = RGB).
  return { file, bytes: buf.length, w: buf.readUInt32BE(16), h: buf.readUInt32BE(20), depth: buf[24], colourType: buf[25] };
};

const copyScreenshot = async (tag) => {
  const res = {};
  await c.evaluate(`app.commands.executeCommandById('graph:open'); return true;`);
  await sleep(4000);
  res.hook = await c.evaluate(HOOK);
  res.facts = await c.evaluate(graphFacts);
  const more = `const leaf = app.workspace.getLeavesOfType('graph')[0]; const b = leaf.view.containerEl.querySelector('.view-actions [aria-label="More options"]');`;
  const r = await c.evaluate(`${more} if (!b) return null; const x = b.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
  if (!r) { res.noMore = true; return res; }
  await c.clickAt(r.cx, r.cy);
  await sleep(600);
  res.menu = await c.openMenuItems();
  res.menuHtml = await c.evaluate(`const m = document.querySelector('.menu'); return m ? m.outerHTML.replace(/<svg[^]*?<\\/svg>/g, (s) => '<svg ' + ((s.match(/class="([^"]*)"/) || [])[1] || '') + '/>').slice(0, 6000) : null;`);
  const item = await c.evaluate(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(e => /Copy screenshot/.test(e.textContent)); if (!it) return null; const x = it.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2, cls: it.className, submenu: it.classList.contains('has-submenu') || !!it.querySelector('.menu-item-icon.mod-submenu') };`);
  res.item = item;
  if (!item) return res;
  await c.mouseMove(item.cx, item.cy);
  await sleep(700);
  res.menusOnHover = await c.openMenuItems();
  if (res.menusOnHover.length > 1) {
    // A submenu: record it and take each of its rows in turn.
    res.submenu = res.menusOnHover[res.menusOnHover.length - 1];
    res.picks = [];
    for (const label of res.submenu.filter((l) => l !== '---')) {
      await c.evaluate(`window.__shots = []; return true;`);
      const sub = await c.evaluate(`const ms = document.querySelectorAll('.menu'); const m = ms[ms.length - 1]; const it = Array.from(m.querySelectorAll('.menu-item')).find(e => e.textContent.trim() === ${JSON.stringify(label)}); if (!it) return null; const x = it.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
      if (!sub) { res.picks.push({ label, missing: true }); continue; }
      await c.clickAt(sub.cx, sub.cy);
      await sleep(3000);
      const shots = await c.evaluate(`return window.__shots;`);
      const pick = { label, notices: await c.evaluate(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent);`), modal: await c.evaluate(`const m = document.querySelector('.modal-container'); return m ? m.textContent.slice(0, 500) : null;`) };
      pick.shots = shots.map((s, i) => ({ ...s, png: undefined, items: s.items && s.items.map((it) => ({ ...it, png: undefined, info: pngInfo(it.png, `${tag}-${label.replace(/\W+/g, '_')}-${i}.png`) })), info: pngInfo(s.png, `${tag}-${label.replace(/\W+/g, '_')}-${i}.png`) }));
      res.picks.push(pick);
      await c.pressKey('Escape').catch(() => {});
      await sleep(300);
      // Reopen the menu and the submenu for the next row.
      await c.clickAt(r.cx, r.cy); await sleep(600);
      const again = await c.evaluate(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(e => /Copy screenshot/.test(e.textContent)); if (!it) return null; const x = it.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
      if (again) { await c.mouseMove(again.cx, again.cy); await sleep(700); }
    }
    await c.pressKey('Escape').catch(() => {});
  } else {
    await c.evaluate(`window.__shots = []; return true;`);
    await c.clickAt(item.cx, item.cy);
    await sleep(3000);
    const shots = await c.evaluate(`return window.__shots;`);
    res.notices = await c.evaluate(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent);`);
    res.modal = await c.evaluate(`const m = document.querySelector('.modal-container'); return m ? m.textContent.slice(0, 500) : null;`);
    res.shots = shots.map((s, i) => ({ ...s, png: undefined, items: s.items && s.items.map((it) => ({ ...it, png: undefined, info: pngInfo(it.png, `${tag}-${i}.png`) })), info: pngInfo(s.png, `${tag}-${i}.png`) }));
  }
  res.clipboardNow = await c.evaluate(`const cb = require('electron').clipboard; const img = cb.readImage(); return { formats: cb.availableFormats(), size: img.getSize(), empty: img.isEmpty() };`).catch((e) => ({ ERR: e.message }));
  res.factsAfter = await c.evaluate(graphFacts);
  // The view's own screenshot method, if it has one with that name.
  res.methodSrc = await c.evaluate(`const v = app.workspace.getLeavesOfType('graph')[0].view; const p = Object.getPrototypeOf(v); const n = Object.getOwnPropertyNames(p).filter(k => /shot|copy|image|png|export/i.test(k)); return n.map(k => ({ k, src: String(p[k]).slice(0, 3000) }));`).catch((e) => ({ ERR: e.message }));
  return res;
};

await step('s01', () => copyScreenshot('dark'));
await step('s02', async () => {
  await c.evaluate(`app.changeTheme ? app.changeTheme('moonstone') : app.setTheme('moonstone'); return true;`).catch(() => {});
  await sleep(1200);
  const r = await copyScreenshot('light');
  await c.evaluate(`app.changeTheme ? app.changeTheme('obsidian') : app.setTheme('obsidian'); return true;`).catch(() => {});
  await sleep(800);
  return r;
});

// ---- the ribbon page's drag ----------------------------------------------
const ROOT = `const root = app.setting.activeTab && app.setting.activeTab.containerEl; const d = root ? root.ownerDocument : document;`;
const PAGE = `${ROOT} const page = Array.from(d.querySelectorAll('.setting-page')).find(e => e.getClientRects().length > 0) || null;`;
const ROWS = `${PAGE} if (!page) return null; return Array.from(page.querySelectorAll('.setting-group')).map(g => ({
    heading: ((g.querySelector('.setting-group-heading, .setting-item-heading') || {}).textContent || '').trim(),
    cls: g.className,
    rows: Array.from(g.querySelectorAll('.setting-item')).map(e => ({ name: ((e.querySelector('.setting-item-name') || e).textContent || '').trim(), cls: e.className, style: e.getAttribute('style') })),
  }));`;
const openRibbonPage = async () => {
  await c.evaluate(`app.setting.open(); return true;`);
  await sleep(1200);
  await c.evaluate(`app.setting.openTabById('interface'); return true;`);
  await sleep(900);
  await c.evaluate(`${ROOT} const it = Array.from(root.querySelectorAll('.setting-item')).find(it => /^Ribbon menu configuration$/.test(((it.querySelector('.setting-item-name')||{}).textContent||'').trim())); it.click(); return true;`);
  await sleep(1000);
};
const handleAt = (ix) => c.evaluate(`${PAGE} const hs = page.querySelectorAll('.mod-drag-handle'); const h = hs[${ix}]; if (!h) return null; const r = h.getBoundingClientRect(); const row = h.closest('.setting-item'); const rr = row.getBoundingClientRect(); return { cx: r.x + r.width / 2, cy: r.y + r.height / 2, rowTop: rr.y, rowH: rr.height, name: row.querySelector('.setting-item-name').textContent.trim() };`);

await step('s03', async () => {
  const res = {};
  // A fresh vault's workspace.json is written some seconds after launch.
  await c.evaluate(`app.workspace.requestSaveLayout && app.workspace.requestSaveLayout(); return true;`).catch(() => {});
  await sleep(2500);
  res.leftRibbonBefore = ribbonOf(workspace());
  res.ribbonBefore = await c.evaluate(RIBBON);
  await openRibbonPage();
  res.rowsBefore = await c.evaluate(ROWS);
  res.handle = await c.evaluate(`${PAGE} const h = page.querySelector('.mod-drag-handle'); if (!h) return null; return { outer: h.outerHTML.replace(/<svg[^]*?<\\/svg>/g, (s) => '<svg ' + ((s.match(/class="([^"]*)"/) || [])[1] || '') + '/>'), tabIndex: h.tabIndex, role: h.getAttribute('role'), aria: h.getAttribute('aria-label'), draggableRow: h.closest('.setting-item').getAttribute('draggable'), listeners: (typeof getEventListeners === 'function') ? Object.keys(getEventListeners(h)) : null, cursor: getComputedStyle(h).cursor };`);
  const before = workspace();
  const from = await handleAt(2);
  const to = await handleAt(0);
  res.from = from; res.to = to;
  // Mouse drag in steps, pausing half way to read the page mid-drag.
  const x = from.cx, y1 = from.cy, y2 = to.rowTop + 4;
  await c.mouseMove(x, y1);
  await c.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y: y1, button: 'left', buttons: 1, clickCount: 1 });
  for (let i = 1; i <= 8; i++) { await c.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y: y1 + ((y2 - y1) * i) / 16, button: 'left', buttons: 1 }); await sleep(50); }
  res.midDrag = {
    rows: await c.evaluate(ROWS),
    extra: await c.evaluate(`${PAGE} return { html: page.outerHTML.replace(/<svg[^]*?<\\/svg>/g, (s) => '<svg ' + ((s.match(/class="([^"]*)"/) || [])[1] || '') + '/>').slice(0, 8000), bodyCls: document.body.className, ghosts: Array.from(document.querySelectorAll('body > *')).map(e => e.className).filter(Boolean) };`),
  };
  for (let i = 9; i <= 16; i++) { await c.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y: y1 + ((y2 - y1) * i) / 16, button: 'left', buttons: 1 }); await sleep(50); }
  await c.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y: y2, button: 'left', buttons: 0, clickCount: 1 });
  await sleep(2000);
  res.afterMouse = { rows: await c.evaluate(ROWS), ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()), workspaceChanged: workspace() !== before };
  const moved = JSON.stringify(res.afterMouse.rows) !== JSON.stringify(res.rowsBefore);
  if (!moved) {
    const f2 = await handleAt(2); const t2 = await handleAt(0);
    res.html5 = await c.dragAndDrop(f2.cx, f2.cy, f2.cx, t2.rowTop + 4);
    await sleep(2000);
    res.afterHtml5 = { rows: await c.evaluate(ROWS), ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()), workspaceChanged: workspace() !== before };
  }
  // Downwards too: the first row to below the last.
  const before2 = workspace();
  const a = await handleAt(0);
  const n = await c.evaluate(`${PAGE} return page.querySelectorAll('.mod-drag-handle').length;`);
  const z = await handleAt(n - 1);
  res.down = { from: a, to: z };
  await c.drag(a.cx, a.cy, a.cx, z.rowTop + z.rowH - 3, { steps: 16, pauseMs: 50 });
  await sleep(2000);
  res.afterDown = { rows: await c.evaluate(ROWS), ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()), workspaceChanged: workspace() !== before2 };
  // Keyboard on the handle: focus it and press the arrows and Space.
  res.keys = await c.evaluate(`${PAGE} const h = page.querySelector('.mod-drag-handle'); h.focus(); return d.activeElement === h;`);
  if (res.keys) {
    for (const k of ['ArrowDown', ' ', 'ArrowDown', 'Enter']) await c.pressKey(k === ' ' ? 'Space' : k).catch(() => {});
    await sleep(800);
    res.afterKeys = { rows: await c.evaluate(ROWS), leftRibbon: ribbonOf(workspace()) };
  }
  return res;
});

await step('s04', async () => {
  const res = {};
  await openRibbonPage();
  const before = workspace();
  res.rowsBefore = await c.evaluate(ROWS);
  // Delete the second row.
  res.deleted = await c.evaluate(`${PAGE} const x = page.querySelectorAll('[aria-label="Delete"]')[1]; const row = x.closest('.setting-item'); const name = row.querySelector('.setting-item-name').textContent.trim(); x.click(); return name;`);
  await sleep(1500);
  res.afterDelete = { rows: await c.evaluate(ROWS), ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()), workspaceChanged: workspace() !== before };
  const mid = workspace();
  // Put it back from Other ribbon items with a real click.
  const r = await c.evaluate(`${PAGE} const gs = page.querySelectorAll('.setting-group'); const g = gs[gs.length - 1]; const it = Array.from(g.querySelectorAll('.setting-item')).find(e => e.textContent.trim() === ${JSON.stringify(res.deleted)}); if (!it) return null; const x = it.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
  res.otherRow = r;
  if (r) {
    await c.clickAt(r.cx, r.cy);
    await sleep(1500);
    res.afterRestore = { rows: await c.evaluate(ROWS), ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()), workspaceChanged: workspace() !== mid };
  }
  await c.evaluate(`app.setting.close(); return true;`);
  return res;
});

await step('s05', async () => {
  await sleep(1500);
  const res = { ribbon: await c.evaluate(RIBBON), leftRibbon: ribbonOf(workspace()) };
  out.s05 = res; save();
  await c.quit();
  return res;
});
process.exit(0);
