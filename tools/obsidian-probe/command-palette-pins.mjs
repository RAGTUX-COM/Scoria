// Settings → Command palette: adding, removing and reordering pinned commands
// (2026-12-25), and what each leaves in `.obsidian/command-palette.json`.
//
//   s01  the tab with nothing pinned: its markup, and that the file is absent
//   s02  the heading's "+": its tooltip, what a real click opens and in which
//        window (the field, its placeholder, the rows against the registry's
//        order and against the palette's own), Escape, and the file
//   s03  a query typed and Enter: when the file is written and its bytes, the
//        tab's row with its controls, and the focus
//   s04  "+" again: whether a pinned command is still listed; more pinned, one
//        by a click on its row
//   s05  a row's parts: classes, aria labels, icons, tabindex, the tooltips a
//        hover raises, the cursor, and the group's search field
//   s06  reordering: a real mouse drag of the handle down and up, a drag of
//        the row by its name, a drop outside the list, and the keyboard on a
//        focused row, handle and × (arrows alone and with Alt, Ctrl, Shift),
//        and what Tab reaches
//   s07  the open palette with pins: an empty query and three queries
//   s08  a pinned id whose command is gone (the Graph view core plugin switched
//        off, then on again): the tab, the file and the palette, and a pin
//        added meanwhile
//   s09  the × on a row, on each row down to none: the bytes after each
//   s10  a file with unknown keys, written outside the app while it runs, then
//        a pin added from the tab and both pins removed: what is kept
//
// In 1.15 Settings is a window of its own (a page target titled "Settings -
// ..."), so the tab is read and clicked through that target, while the "+"
// opens its prompt in the vault window, which is read and typed into there.
//
// Phases: fixtures | run
import { connect } from './cdp.mjs';
import { probe, sleep, LIB } from './probe-lib.mjs';

const p = await probe('command-palette-pins', { files: { 'Note.md': 'Text.\n' }, config: { 'app.json': {} } });
const { c, ev } = p;
const FILE = '.obsidian/command-palette.json';
const TAB = `
  const tab = () => document.querySelector('.vertical-tab-content');
  const html = (e) => e ? e.outerHTML.replace(/<svg[^>]*class="([^"]*)"[^>]*>.*?<\\/svg>/gs, '<svg $1/>') : null;
  const items = () => Array.from(tab().querySelectorAll('.setting-items > .setting-item'));
  const rows = () => items().map((r) => ({
    cls: cls(r), name: txt(r.querySelector('.setting-item-name')), desc: txt(r.querySelector('.setting-item-description')), tabindex: r.getAttribute('tabindex'), box: box(r),
    parts: Array.from(r.querySelectorAll('.clickable-icon, button, input, .setting-item-icon')).map((b) => ({ cls: cls(b), aria: b.getAttribute('aria-label'), icon: lucide(b), tabindex: b.getAttribute('tabindex'), draggable: b.getAttribute('draggable'), box: box(b) })) }));
  const chooser = () => { const m = Array.from(document.querySelectorAll('.prompt')).filter(shown)[0]; if (!m) return null;
    const i = m.querySelector('input'); const its = Array.from(m.querySelectorAll('.suggestion-item'));
    const name = (x) => txt(x.querySelector('.suggestion-title') || x);
    return { cls: cls(m), placeholder: i && i.getAttribute('placeholder'), value: i && i.value, focusInField: document.activeElement === i, count: its.length,
      rows: its.slice(0, 12).map((x) => (x.classList.contains('is-selected') ? '> ' : '') + (x.querySelector('.suggestion-prefix') ? '(' + txt(x.querySelector('.suggestion-prefix')) + ') ' + txt(x.querySelector('.suggestion-title > span:last-child')) : name(x)) + (x.querySelector('.suggestion-flair') ? ' [' + Array.from(x.querySelectorAll('.suggestion-flair')).map((f) => f.getAttribute('aria-label') || lucide(f)).join(',') + ']' : '') + (x.querySelector('.suggestion-hotkey') ? ' {' + Array.from(x.querySelectorAll('.suggestion-hotkey')).map(txt).join(' ') + '}' : '')),
      all: its.map(name), firstRowHtml: its[0] ? html(its[0]) : null,
      footer: Array.from(m.querySelectorAll('.prompt-instruction')).map(txt), empty: txt(m.querySelector('.suggestion-empty')) }; };
`;
/** The Settings window's own client, found by its title; null while Settings is shut. */
let sw = null;
const S = async () => {
  const ts = await (await fetch(`${process.env.CDP_BASE || 'http://127.0.0.1:9222'}/json`)).json();
  const t = ts.find((x) => x.type === 'page' && /^Settings/.test(x.title));
  if (!t) { sw = null; return null; }
  if (!sw || sw.url !== t.webSocketDebuggerUrl) sw = { url: t.webSocketDebuggerUrl, c: await connect(t.webSocketDebuggerUrl) };
  return sw.c;
};
const sv = async (js) => (await S()).evaluate(LIB + TAB + js);
/** The window holding the open prompt: Obsidian raises it in whichever window was last active. */
const K = async () => { for (const k of [await S(), c]) if (k && await k.evaluate(LIB + TAB + `return !!chooser();`)) return k; return c; };
const mv = async (js) => (await K()).evaluate(LIB + TAB + js);
const pinned = () => ev(`const o = app.internalPlugins.getPluginById('command-palette').instance.options; return o && o.pinned === undefined ? '(no key)' : o.pinned;`);
const state = async () => ({ file: p.read(FILE), pinned: await pinned(), rows: (await S()) ? (await sv(`return rows();`)).map((r) => r.name) : '(Settings shut)' });
const openTab = async () => { if (!(await S())) { await ev(`app.setting.open(); return true;`); await sleep(1500); } await ev(`app.setting.openTabById('command-palette'); return true;`); await sleep(700); };
const shut = async () => { await ev(`app.setting.close(); return true;`); await sleep(700); };
/** A real click in the Settings window on the element `js` names there. */
const clickPart = async (js) => {
  const b = await sv(`const e = ${js}; if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 150)); const k = box(e); const at = document.elementFromPoint(k.x + k.w / 2, k.y + k.h / 2); return { ...k, hit: at === e || e.contains(at) };`);
  if (!b) return null;
  await (await S()).clickAt(b.x + b.w / 2, b.y + b.h / 2); await sleep(600);
  return b;
};
const hover = async (js) => {
  const b = await sv(`const e = ${js}; return e && box(e);`); if (!b) return null;
  const s = await S(); await s.mouseMove(b.x + b.w / 2 - 2, b.y + b.h / 2); await sleep(150); await s.mouseMove(b.x + b.w / 2, b.y + b.h / 2); await sleep(1300);
  return sv(`const e = ${js}; return { tooltip: Array.from(document.querySelectorAll('.tooltip')).map(txt), cursor: getComputedStyle(e).cursor };`);
};
const PLUS = `tab().querySelector('.setting-item-heading .clickable-icon')`;
const plus = async () => { const b = await clickPart(PLUS); return { hit: b && b.hit, opened: await mv(`return !!chooser();`) }; };
const pick = async (query, key = 'Enter') => { const by = await plus(); await (await K()).typeText(query); await sleep(400); const ch = await mv(`return chooser();`); await (await K()).pressKey(key); await sleep(600); return { by, query, rows: ch && ch.rows.slice(0, 4), count: ch && ch.count }; };
const palette = async (query) => {
  await ev(`app.commands.executeCommandById('command-palette:open'); return true;`); await sleep(500);
  if (query) { await (await K()).typeText(query); await sleep(400); }
  const r = await mv(`const k = chooser(); return k && { count: k.count, rows: k.rows, firstRowHtml: k.firstRowHtml, placeholder: k.placeholder, footer: k.footer };`);
  await (await K()).pressKey('Escape'); await sleep(300);
  return r;
};

await p.step('s01', async (o) => {
  o.file = p.read(FILE);
  await openTab();
  o.window = await sv(`return { title: document.title.replace(/ - .* - /, ' - <vault> - '), body: cls(document.body), size: [innerWidth, innerHeight] };`);
  Object.assign(o, await sv(`return { html: html(tab()), rows: rows(), plus: (() => { const e = ${PLUS}; return { aria: e.getAttribute('aria-label'), icon: lucide(e), box: box(e), tabindex: e.getAttribute('tabindex') }; })(), search: (() => { const e = tab().querySelector('.setting-group-search'); return { shown: shown(e), html: html(e) }; })() };`));
  o.pinned = await pinned();
  o.registered = await ev(`return Object.keys(app.commands.commands).length;`);
});
await p.step('s02', async (o) => {
  await openTab();
  o.tooltip = await hover(PLUS);
  o.opened = await plus();
  const where = async () => ({ settingsWindow: await sv(`return Array.from(document.querySelectorAll('.prompt')).map((m) => cls(m.parentElement) + ' > ' + cls(m));`), vaultWindow: await ev(`return Array.from(document.querySelectorAll('.prompt')).map((m) => cls(m.parentElement) + ' > ' + cls(m));`), active: await ev(`return activeWindow === window ? 'vault window' : activeDocument.title.replace(/ - .*/, '') + ' window';`) });
  o.where = await where();
  o.chooser = await mv(`const k = chooser(); return k && { ...k, all: undefined };`);
  o.html = await mv(`const m = Array.from(document.querySelectorAll('.prompt')).filter(shown)[0]; return m && cls(m.parentElement) + ' > ' + html(m).slice(0, 900);`);
  // The rows against the registry in its own order, each named as the palette names it.
  { const k = await mv(`return chooser().all;`); const reg = await ev(`return Object.values(app.commands.commands).map((x) => ({ id: x.id, name: x.name, icon: x.icon || null, has: Object.keys(x).filter((y) => /allback$/.test(y)) }));`);
    o.order = { shown: k.length, registered: reg.length, isRegistryPrefix: JSON.stringify(k) === JSON.stringify(reg.slice(0, k.length).map((x) => x.name)), first: k.slice(0, 6), registryFirst: reg.slice(0, 6), sample: reg.filter((x) => /^(editor:save-file|graph:open|switcher:open|editor:toggle-bold)$/.test(x.id)) }; }
  // Scrolled to the end: does the list grow past its first hundred?
  o.scrolled = await mv(`const m = document.querySelector('.prompt .prompt-results'); m.scrollTop = m.scrollHeight; await new Promise((r) => setTimeout(r, 400)); m.scrollTop = m.scrollHeight; await new Promise((r) => setTimeout(r, 400)); const n = chooser().count; m.scrollTop = 0; return n;`);
  o.focus = { vaultWindow: await ev(`return { hasFocus: document.hasFocus(), active: cls(document.activeElement).slice(0, 40) };`), settingsWindow: await sv(`return { hasFocus: document.hasFocus(), active: cls(document.activeElement) };`) };
  // The keys: Down, Up, End of list by Up from the first.
  await (await K()).pressKey('ArrowDown'); await sleep(150); o.down = await mv(`return chooser().rows.find((x) => x.startsWith('> '));`);
  await (await K()).pressKey('ArrowUp'); await (await K()).pressKey('ArrowUp'); await sleep(200); o.upFromFirst = await mv(`const k = chooser(); const its = Array.from(document.querySelectorAll('.prompt .suggestion-item')); return { selectedIndex: its.findIndex((x) => x.classList.contains('is-selected')), of: its.length };`);
  await (await K()).pressKey('Escape'); await sleep(500);
  o.afterEscape = { chooser: await mv(`return !!chooser();`), settingsStillOpen: !!(await S()), ...await state() };
  // The same click after the vault window was the one last brought forward.
  await c.send('Page.bringToFront'); await sleep(500);
  await plus(); o.whereAfterVaultInFront = await where(); await (await K()).pressKey('Escape'); await sleep(400);
  await (await S()).send('Page.bringToFront'); await sleep(500);
  await plus(); o.whereAfterSettingsInFront = await where(); await (await K()).pressKey('Escape'); await sleep(400);
  await shut();
  o.palette = await palette('');
  o.paletteCount = o.palette && o.palette.count;
});
await p.step('s03', async (o) => {
  await openTab();
  o.opened = await plus();
  await (await K()).typeText('bold'); await sleep(400);
  o.typed = await mv(`const k = chooser(); return { count: k.count, rows: k.rows, firstRowHtml: k.firstRowHtml };`);
  const t = Date.now(); await (await K()).pressKey('Enter');
  o.writes = []; let last;
  for (let i = 0; i < 40; i++) { const f = p.read(FILE); if (f !== last) { o.writes.push({ ms: Date.now() - t, file: f }); last = f; } await sleep(100); }
  Object.assign(o, await state());
  o.after = { chooser: await mv(`return !!chooser();`), settings: await sv(`return { hasFocus: document.hasFocus(), active: cls(document.activeElement), rows: rows(), html: html(tab()) };`) };
});
await p.step('s04', async (o) => {
  await openTab();
  o.opened = await plus();
  o.stillListed = await mv(`const k = chooser(); return { count: k.count, hasBold: k.all.filter((x) => /bold/i.test(x)), first: k.rows.slice(0, 3) };`);
  await (await K()).typeText('toggle bold'); await sleep(400);
  o.boldAgain = await mv(`const k = chooser(); return { count: k.count, rows: k.rows, empty: k.empty };`);
  await (await K()).pressKey('Escape'); await sleep(400);
  o.nothing = await (async () => { await plus(); await (await K()).typeText('zzqqxx'); await sleep(400); const k = await mv(`const k = chooser(); return { count: k.count, empty: k.empty };`); await (await K()).pressKey('Enter'); await sleep(400); const still = await mv(`return !!chooser();`); await (await K()).pressKey('Escape'); await sleep(300); return { ...k, enterKeptItOpen: still }; })();
  o.afterNothing = await state();
  o.bookmark = await pick('bookmark block'); o.afterBookmark = await state();
  o.italic = await pick('toggle italic'); o.afterItalic = await state();
  // by a click on the row
  await plus(); await (await K()).typeText('open graph view'); await sleep(400);
  const r = await mv(`const x = document.querySelector('.prompt .suggestion-item'); return { ...box(x), text: txt(x) };`);
  await (await K()).clickAt(r.x + r.w / 2, r.y + r.h / 2); await sleep(600);
  o.clicked = { row: r.text, ...await state() };
  o.switcher = await pick('quick switcher'); o.afterSwitcher = await state();
});
await p.step('s05', async (o) => {
  await openTab();
  Object.assign(o, await sv(`return { html: html(tab()), rows: rows(), search: (() => { const e = tab().querySelector('.setting-group-search'); return { shown: shown(e), html: html(e) }; })() };`));
  o.hover = {
    delete: await hover(`items()[0].querySelector('[aria-label="Delete"]')`), handle: await hover(`items()[0].querySelector('.mod-drag-handle')`),
    name: await hover(`items()[0].querySelector('.setting-item-name')`), icon: await hover(`items()[0].querySelector('.setting-item-icon')`),
  };
  o.rowStyles = await sv(`const r = items()[0]; const s = getComputedStyle(r); return { cursor: s.cursor, padding: s.padding, height: box(r).h, hoverBackground: s.backgroundColor };`);
});
await p.step('s06', async (o) => {
  await openTab();
  o.before = await state();
  const geo = () => sv(`return items().map((r) => ({ row: box(r), h: box(r.querySelector('.mod-drag-handle')), n: box(r.querySelector('.setting-item-name')) }));`);
  const drag = async (x1, y1, x2, y2) => { const s = await S(); await s.drag(x1, y1, x2, y2, { steps: 16, pauseMs: 60 }); await sleep(900); return state(); };
  let g = await geo();
  // while the button is down: what the tab looks like half way
  { const s = await S(); const a = g[0].h, b = g[2].row;
    await s.mouseMove(a.x + 12, a.y + 12); await s.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: a.x + 12, y: a.y + 12, button: 'left', buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 10; i++) { await s.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: a.x + 12, y: a.y + 12 + (b.y + b.h / 2 - a.y - 12) * i / 10, button: 'left', buttons: 1 }); await sleep(60); }
    o.midDrag = await sv(`return { rows: items().map((r) => ({ name: txt(r.querySelector('.setting-item-name')), cls: cls(r), y: box(r).y, transform: r.style.transform || null })), extra: Array.from(document.querySelectorAll('.drag-ghost, .drag-reorder-ghost, [class*="ghost"], [class*="placeholder"], [class*="drop"]')).map((e) => cls(e)).slice(0, 8), bodyCls: cls(document.body).split(' ').filter((x) => /drag/.test(x)), cursor: getComputedStyle(document.elementFromPoint(${a.x + 12}, ${b.y + b.h / 2})).cursor };`);
    await s.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: a.x + 12, y: b.y + b.h / 2, button: 'left', buttons: 0, clickCount: 1 }); await sleep(900);
    o.handleToThirdRowMiddle = await state(); }
  g = await geo(); o.handleDownPastTwo = await drag(g[0].h.x + 12, g[0].h.y + 12, g[0].h.x + 12, g[2].row.y + g[2].row.h - 3);
  g = await geo(); o.handleLastToTop = await drag(g[4].h.x + 12, g[4].h.y + 12, g[4].h.x + 12, g[0].row.y + 3);
  g = await geo(); o.byName = await drag(g[0].n.x + 20, g[0].n.y + 8, g[0].n.x + 20, g[2].row.y + g[2].row.h - 3);
  g = await geo(); o.droppedBelowList = await drag(g[1].h.x + 12, g[1].h.y + 12, g[1].h.x + 12, g[4].row.y + g[4].row.h + 200);
  g = await geo(); o.droppedAboveList = await drag(g[3].h.x + 12, g[3].h.y + 12, g[3].h.x + 12, 5);
  g = await geo(); o.tinyMove = await drag(g[1].h.x + 12, g[1].h.y + 12, g[1].h.x + 12, g[1].h.y + 16);
  // Escape while dragging
  { const s = await S(); g = await geo(); const a = g[0].h, b = g[3].row;
    await s.mouseMove(a.x + 12, a.y + 12); await s.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: a.x + 12, y: a.y + 12, button: 'left', buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 10; i++) { await s.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: a.x + 12, y: a.y + 12 + (b.y + b.h / 2 - a.y - 12) * i / 10, button: 'left', buttons: 1 }); await sleep(60); }
    try { await s.pressKey('Escape'); } catch { /* the window went with the key, and the answer with it */ } await sleep(600);
    const open = !!(await S());
    if (open) { await s.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: a.x + 12, y: b.y + b.h / 2, button: 'left', buttons: 0, clickCount: 1 }); await sleep(900); }
    o.escapeWhileDragging = { settingsStillOpen: open, pinned: await pinned(), file: p.read(FILE) };
    if (!open) await openTab(); }
  // the keyboard
  o.keys = {};
  const KEYS = [['ArrowDown', 'ArrowDown', {}], ['ArrowUp', 'ArrowUp', {}], ['Alt+ArrowDown', 'ArrowDown', { alt: true }], ['Alt+ArrowUp', 'ArrowUp', { alt: true }], ['Ctrl+ArrowDown', 'ArrowDown', { ctrl: true }], ['Shift+ArrowDown', 'ArrowDown', { shift: true }], ['Ctrl+Shift+ArrowDown', 'ArrowDown', { ctrl: true, shift: true }], ['Space', ' ', {}], ['Enter', 'Enter', {}]];
  for (const [target, sel] of [['row', 'items()[1]'], ['handle', `items()[1].querySelector('.mod-drag-handle')`]]) {
    for (const [name, key, mods] of KEYS) {
      if (!(await S())) await openTab();
      const before = JSON.stringify(await pinned());
      const f = await sv(`const e = ${sel}; e.focus(); return { focused: document.activeElement === e, tabindex: e.getAttribute('tabindex') };`);
      const s = await S();
      if (key === ' ') await s.typeChar(' '); else await s.pressKey(key, mods);
      await sleep(350);
      const now = await pinned();
      o.keys[`${target} ${name}`] = { ...f, changed: JSON.stringify(now) !== before, ...(JSON.stringify(now) !== before ? { pinned: now } : {}), settingsStillOpen: !!(await S()),
        focusAfter: (await S()) ? await sv(`const a = document.activeElement; const r = a.closest('.setting-item'); return (a.getAttribute('aria-label') || cls(a).slice(0, 50)) + ' @ ' + txt(r && r.querySelector('.setting-item-name'));`) : null, prompt: await mv(`return !!chooser();`) };
      if (await mv(`return !!chooser();`)) { await (await K()).pressKey('Escape'); await sleep(300); }
    }
  }
  // Enter and Space on the row's × are left to s09; here, what Tab reaches from the "+"
  if (!(await S())) await openTab();
  await sv(`(${PLUS}).focus(); return true;`);
  o.tabOrder = [];
  for (let i = 0; i < 9; i++) { await (await S()).pressKey('Tab'); await sleep(120); o.tabOrder.push(await sv(`const a = document.activeElement; const r = a.closest('.setting-item'); return (a.getAttribute('aria-label') || a.tagName + '.' + cls(a).slice(0, 50)) + ' @ ' + txt(r && r.querySelector('.setting-item-name'));`)); }
  // Enter and Space on a focused "+"
  for (const [name, key] of [['Enter', 'Enter'], ['Space', ' ']]) {
    await sv(`(${PLUS}).focus(); return true;`); const s = await S();
    if (key === ' ') await s.typeChar(' '); else await s.pressKey(key); await sleep(500);
    o[`plus ${name}`] = await mv(`return !!chooser();`);
    if (o[`plus ${name}`]) { await (await K()).pressKey('Escape'); await sleep(300); }
  }
  o.after = await state();
});
await p.step('s07', async (o) => {
  await shut();
  o.file = p.read(FILE);
  o.empty = await palette('');
  o.toggle = await palette('toggle');
  o.open = await palette('open');
  o.o = await palette('o');
});
await p.step('s08', async (o) => {
  await openTab();
  o.before = await state();
  await ev(`await app.internalPlugins.getPluginById('graph').disable(true); return true;`); await sleep(1500);
  o.graphGone = await ev(`return { command: !!app.commands.commands['graph:open'], enabled: app.internalPlugins.getPluginById('graph').enabled };`);
  o.sameTab = await state();
  await shut(); await openTab();
  o.reopened = { ...await state(), rows: await sv(`return rows().map((r) => ({ name: r.name, desc: r.desc, cls: r.cls, parts: r.parts.map((x) => x.aria || x.icon) }));`), html: await sv(`return html(tab());`) };
  await shut();
  o.palette = await palette('');
  // a pin added, and the rows dragged, while the id is unknown: is the unknown one kept?
  await openTab();
  o.added = await pick('toggle code'); o.afterAdd = await state();
  { const g = await sv(`return items().map((r) => ({ row: box(r), h: box(r.querySelector('.mod-drag-handle')) }));`); const s = await S();
    await s.drag(g[0].h.x + 12, g[0].h.y + 12, g[0].h.x + 12, g[1].row.y + g[1].row.h - 3, { steps: 16, pauseMs: 60 }); await sleep(900); o.afterDrag = await state(); }
  { const x = await clickPart(`items()[0].querySelector('[aria-label="Delete"]')`); o.afterRemovingFirstShown = { hit: x && x.hit, ...await state() }; }
  await ev(`await app.internalPlugins.getPluginById('graph').enable(true); return true;`); await sleep(1500);
  await shut(); await openTab();
  o.backOn = await state();
});
await p.step('s09', async (o) => {
  await openTab();
  o.before = await state();
  const X = (i) => `items()[${i}].querySelector('[aria-label="Delete"]')`;
  o.x = await sv(`const e = ${X(1)}; return { cls: cls(e), aria: e.getAttribute('aria-label'), icon: lucide(e), tabindex: e.getAttribute('tabindex') };`);
  const t = Date.now(); const hit = await clickPart(X(1));
  o.removes = [{ how: 'click on the second row', hit: hit && hit.hit, ms: Date.now() - t, ...await state(), settingsFocus: await sv(`const a = document.activeElement; return a.getAttribute('aria-label') || a.tagName + '.' + cls(a).slice(0, 40);`), prompt: await mv(`return !!chooser();`), modal: await sv(`return document.querySelectorAll('.modal-container .modal:not(.mod-settings)').length;`) }];
  // by the keyboard: the × focused, Enter; then Space
  for (const [name, key] of [['Enter', 'Enter'], ['Space', ' ']]) {
    if (!(await sv(`return items().filter((r) => !r.classList.contains('mod-empty-state')).length;`))) break;
    await sv(`(${X(0)}).focus(); return true;`); const s = await S();
    if (key === ' ') await s.typeChar(' '); else await s.pressKey(key); await sleep(500);
    o.removes.push({ how: `${name} on the first row's ×`, ...await state() });
  }
  for (let i = 0; i < 8; i++) {
    if (!(await sv(`return items().filter((r) => !r.classList.contains('mod-empty-state')).length;`))) break;
    await clickPart(X(0)); await sleep(300);
    o.removes.push({ how: 'click on the first row', ...await state() });
  }
  await sleep(2500);
  o.end = { ...await state(), html: await sv(`return html(tab());`) };
  await shut();
  o.palette = await palette('');
});
await p.step('s10', async (o) => {
  await shut();
  p.write(FILE, '{"zzz":1,"pinned":["editor:toggle-bold"],"aaa":{"b":2}}');
  await sleep(2500);
  await openTab();
  o.afterOutsideWrite = await state();
  o.options = await ev(`return JSON.stringify(app.internalPlugins.getPluginById('command-palette').instance.options);`);
  o.added = await pick('toggle italic'); await sleep(800);
  o.afterAdd = await state();
  // both pins removed again: what is left of a file with other keys
  o.removes = [];
  for (let i = 0; i < 2; i++) { await clickPart(`items()[0].querySelector('[aria-label="Delete"]')`); await sleep(300); o.removes.push(await state()); }
  await shut();
});
await p.end();
