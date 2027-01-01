// What `link-menu-rows.mjs` left open (2026-12-25): the reading view's Copy
// row, a link in a Live Preview table's cell with its rows clicked, the kinds
// of reference link, and an address in a property and in a base's cell.
//
//   p01  the reading view's Copy on an external, a dangling and a resolved
//        link, with nothing selected and with text selected elsewhere: what
//        reaches the clipboard
//   p02  a table's cell in Live Preview: each link row clicked, Copy with and
//        without a selection, and where the caret and the focus are after
//   p03  reference links (full, collapsed, shortcut, undefined, to a note) in
//        Live Preview and Source mode: the menu, the address opened and
//        copied, and a click and a Ctrl+click
//   p04  an address as a property's value, in Live Preview, the reading view
//        and the File properties pane: which values are links, their markup
//        and computed look, and a click, Ctrl+click, middle click, a click
//        on the flair and beside the link, a right click, and how it is edited
//   p05  the same values in a base's table: markup and look, click,
//        Ctrl+click, double click, right click
//
// Nothing leaves the session: `shell.openExternal` is replaced in the main
// process (OBSIDIAN_ARGS="--inspect=<MAIN_PORT>" and MAIN_PORT) and
// `window.open` in the renderer, and the run refuses to start without both.
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const VALUES = {
  https: 'https://example.invalid/p', http: 'http://example.invalid/', www: 'www.example.invalid', mailto: 'mailto:a@example.invalid',
  mail: 'a@example.invalid', custom: 'foo:bar', js: 'javascript:alert(1)', domain: 'example.invalid', inside: 'see https://example.invalid/in here',
  file: 'file:///tmp/nothing', obs: 'obsidian://open?file=Other', upper: 'HTTPS://example.invalid/UP', space: 'https://example.invalid/a b',
  lead: ' https://example.invalid/lead', wiki: '[[Other]]', md: '[t](https://example.invalid/md)', plain: 'plain words',
  data: 'data:text/plain,hi', vb: 'vbscript:x', tel: 'tel:+123', about: 'about:blank', drive: 'C:\\x.exe', digit: '1foo:bar', at: 'a@b', colon: 'key:value', short: 'a:b', bare: 'http:', mdNote: '[t](Other.md)',
};
const PROPS = '---\n' + Object.entries(VALUES).map(([k, v]) => `${k}: ${JSON.stringify(v)}\n`).join('') + 'list:\n  - https://example.invalid/l1\n  - plain\n  - "[[Other]]"\nnum: 3\n---\nBody.\n';
const READ = 'Words to select here.\n\n[site](https://example.invalid/a)\n\n[[Nowhere]]\n\n[[Other]]\n\n[mail](mailto:a@example.invalid)\n';
const CELL = 'Start.\n\n| a | b |\n| - | - |\n| [c](https://example.invalid/cell) | [[Cell note]] |\n| words | [[Other]] |\n\nEnd.\n';
const REFS = 'Start.\n\n[full][r]\n\n[r][]\n\n[r]\n\n[none][nope]\n\n[note][n]\n\n[mail][m]\n\n[r]: https://example.invalid/reference "T"\n[n]: Other.md\n[m]: mailto:a@example.invalid\n';
const BASE = 'views:\n  - type: table\n    name: Table\n    filters:\n      and:\n        - file.name == "Props"\n    order:\n      - file.name\n' + ['https', 'www', 'js', 'wiki', 'plain', 'mailto', 'md', 'list', 'formula.made', ...Object.keys(VALUES).filter((k) => !['https', 'www', 'js', 'wiki', 'plain', 'mailto', 'md'].includes(k))].map((k) => `      - ${k}\n`).join('') + '    columnSize:\n' + ['file.name', ...Object.keys(VALUES).flatMap((k) => [k, `note.${k}`]), 'list', 'note.list', 'formula.made'].map((k) => `      ${k}: 70\n`).join('') + 'formulas:\n  made: link("https://example.invalid/f", "shown")\n';
const p = await probe('link-places', { files: { 'Props.md': PROPS, 'Read.md': READ, 'Cell.md': CELL, 'Refs.md': REFS, 'T.base': BASE, 'Other.md': 'Other.\n' }, config: { 'app.json': { livePreview: true } } });
const { c, ev } = p;

const MAIN_PORT = process.env.MAIN_PORT;
if (!MAIN_PORT) { console.error('MAIN_PORT is required: no link may open for real'); process.exit(2); }
async function mainEval(body) {
  const ts = await (await fetch(`http://127.0.0.1:${MAIN_PORT}/json`)).json();
  const ws = new WebSocket(ts[0].webSocketDebuggerUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  const v = await new Promise((res, rej) => {
    ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id === 1) { const r = m.result || {}; r.exceptionDetails ? rej(new Error(JSON.stringify(r.exceptionDetails).slice(0, 800))) : res(r.result && r.result.value); } };
    ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: `(async () => { const require = process.mainModule.require.bind(process.mainModule); ${body} })()`, awaitPromise: true, returnByValue: true } }));
    setTimeout(() => rej(new Error('main eval timeout')), 15000);
  });
  ws.close();
  return v;
}
const stub = await mainEval(`const e = require('electron'); global.__shell = []; for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { global.__shell.push({ by: 'main', n, a: a.slice(0, 1) }); return Promise.resolve(''); }; for (const n of ['showMessageBox', 'showMessageBoxSync']) e.dialog[n] = (...a) => { const o = a.find((x) => x && x.message !== undefined) || {}; global.__shell.push({ by: 'main', n, title: o.message, detail: o.detail }); const no = o.cancelId ?? (o.buttons || ['']).length - 1; return n.endsWith('Sync') ? no : Promise.resolve({ response: no, checkboxChecked: false }); }; return e.shell.openExternal.toString().includes('__shell');`);
const here = await ev(`
  const e = window.require('electron'); window.__shell = []; window.__notes = [];
  for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { window.__shell.push({ by: 'renderer', n, a: a.slice(0, 1) }); return Promise.resolve(''); };
  window.open = (...a) => { window.__shell.push({ by: 'window.open', a: a.map(String) }); return null; };
  new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.querySelectorAll) for (const x of [n, ...n.querySelectorAll('.notice')]) if (x.classList.contains('notice')) window.__notes.push(x.textContent); }).observe(document.body, { childList: true, subtree: true });
  return e.shell.openExternal.toString().includes('__shell');`);
if (!stub || !here) { console.error('the opener could not be replaced'); process.exit(4); }
p.out.stubs = { stub, here };

const SENTINEL = '(nothing copied)';
const heard = async () => {
  const r = await ev(`const r = { opened: window.__shell.slice(), clipboard: window.require('electron').clipboard.readText(), notices: window.__notes.slice(), modals: modals(), focus: focus(), leaves: leaves(), caret: caret() }; window.__shell.length = window.__notes.length = 0; window.require('electron').clipboard.writeText(${JSON.stringify(SENTINEL)}); return r;`);
  r.opened.push(...await mainEval(`return global.__shell.splice(0);`));
  return r;
};
const brief = (r) => ({ opened: r.opened.map((x) => x.a ? `${x.by}: ${x.a[0]}` : `${x.by} ${x.n}: ${x.title}`), clipboard: r.clipboard === SENTINEL ? null : r.clipboard, notices: [...new Set(r.notices)], modals: r.modals.map((m) => m.cls), focus: r.focus && `${r.focus.tag}.${r.focus.cls} in ${r.focus.leaf}`, leaves: r.leaves.map((l) => `${l.file}${l.active ? '*' : ''}`), caret: r.caret });
const close = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.menu, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(200); } };
const act = '.workspace-leaf.mod-active';
/** The point of the element `expr` evaluates to: `at` of its width, its middle height. */
const spot = (expr, at = 0.5) => ev(`const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 200)); const r = e.getClientRects()[0] || e.getBoundingClientRect(); return { x: r.x + r.width * ${at}, y: r.y + r.height / 2, w: r.width };`);
/** Click `expr` and say what followed; with `row`, right click and pick that menu row. */
const hit = async (expr, { row, at, ...opts } = {}) => {
  const b = await spot(expr, at); if (!b) return 'no element';
  await heard();
  if (row === undefined) { await c.clickAt(b.x, b.y, opts); await sleep(700); const r = brief(await heard()); await close(); return r; }
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  const menu = await ev(`return menus()[0] || null;`);
  if (row === null) { await close(); return { menu }; }
  const picked = await p.pickMenu(row); await sleep(500);
  const r = { menu: menu && menu.map((m) => m.title || m), picked, ...brief(await heard()) };
  await close();
  return r;
};
const look = (expr) => ev(`const e = ${expr}; if (!e) return null; const s = getComputedStyle(e); return { cls: cls(e), tag: e.tagName, href: e.getAttribute('href') || e.getAttribute('data-href'), text: txt(e), color: s.color, decoration: s.textDecorationLine, cursor: s.cursor, weight: s.fontWeight };`);
const select = (expr) => ev(`const e = ${expr}; const r = document.createRange(); r.selectNodeContents(e); const s = window.getSelection(); s.removeAllRanges(); s.addRange(r); return String(s);`);

await p.step('p01', async (o) => {
  const a = (text) => `Array.from(document.querySelectorAll('${act} .markdown-reading-view a')).find((a) => a.textContent === ${JSON.stringify(text)})`;
  await p.open('Read.md', 'preview'); await sleep(400);
  for (const [name, text] of [['external', 'site'], ['dangling', 'Nowhere'], ['resolved', 'Other'], ['mailto', 'mail']]) {
    o[name] = { look: await look(a(text)), menu: (await hit(a(text), { row: null })).menu };
    await ev(`window.getSelection().removeAllRanges(); return true;`);
    o[name].copy = await hit(a(text), { row: 'Copy' });
    o[name].selected = await select(`document.querySelector('${act} .markdown-reading-view p')`);
    o[name].copyWithSelection = await hit(a(text), { row: 'Copy' });
    o[name].selectionAfter = await ev(`return String(window.getSelection());`);
    await ev(`window.getSelection().removeAllRanges(); return true;`);
  }
  // The same right click on plain words, selected and not: the reading view's own menu, if any.
  o.words = (await hit(`document.querySelector('${act} .markdown-reading-view p')`, { row: null, at: 0.1 })).menu;
  o.wordsSelected = await select(`document.querySelector('${act} .markdown-reading-view p')`);
  o.wordsMenuSelected = (await hit(`document.querySelector('${act} .markdown-reading-view p')`, { row: null, at: 0.1 })).menu;
});

await p.step('p02', async (o) => {
  const cell = (sel) => `document.querySelector('${act} .cm-content table ${sel}')`;
  const fresh = async () => { await p.reseed('Cell.md', CELL); await p.open('Cell.md', 'live'); await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(300); };
  await fresh();
  o.markup = await ev(`const t = document.querySelector('${act} .cm-content table'); return t && t.outerHTML.slice(0, 2500);`);
  const ext = cell('a.external-link, .cm-link'), gone = cell('a.is-unresolved, .is-unresolved'), there = cell('a.internal-link:not(.is-unresolved)');
  o.externalLook = await look(ext); o.goneLook = await look(gone); o.thereLook = await look(there);
  for (const row of ['Open link in default browser', 'Copy', 'Copy URL']) { await fresh(); o[`external ${row}`] = await hit(ext, { row }); o[`external ${row}`].cellAfter = await ev(`const a = document.activeElement; return { tag: a.tagName, cls: cls(a).slice(0, 80), inTable: !!a.closest('table'), text: txt(a).slice(0, 80) };`); }
  await fresh(); o.goneCopy = await hit(gone, { row: 'Copy' });
  await fresh(); o.goneCreate = await hit(gone, { row: 'Create this file' }); o.made = Object.keys(p.tree());
  await ev(`const f = app.vault.getAbstractFileByPath('Cell note.md'); if (f) await app.vault.delete(f, true); return true;`);
  await fresh(); o.thereMenu = (await hit(there, { row: null })).menu;
  await fresh(); o.thereCopy = await hit(there, { row: 'Copy' });
  await fresh(); o.wordsMenu = (await hit(cell('tbody tr:nth-child(2) td'), { row: null, at: 0.2 })).menu;
  // A click and a Ctrl+click on the cell's link.
  await fresh(); o.click = await hit(ext); o.afterClick = await ev(`const a = document.activeElement; return { tag: a.tagName, cls: cls(a).slice(0, 80), inTable: !!a.closest('table'), text: txt(a).slice(0, 80) };`);
  await fresh(); o.ctrlClick = await hit(ext, { mods: { ctrl: true } });
});

await p.step('p03', async (o) => {
  const lines = { full: [2, 2], collapsed: [4, 1], shortcut: [6, 1], undefined: [8, 2], note: [10, 2], mail: [12, 2], definition: [14, 8] };
  for (const mode of ['live', 'source']) for (const [name, [l, ch]] of Object.entries(lines)) {
    const r = o[`${name}-${mode}`] = {};
    const at = async () => { await p.open('Refs.md', mode); await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(250); await ev(`editor().scrollIntoView({ from: { line: ${l}, ch: 0 }, to: { line: ${l}, ch: 0 } }, true); return true;`); await sleep(200); return p.point(l, ch); };
    const menuAt = async (row) => {
      const b = await at(); await heard();
      await c.clickAt(b.x + 2, b.y, { button: 'right' }); await sleep(450);
      const menu = await ev(`return menus()[0] || null;`);
      if (!row) { await close(); return menu; }
      if (!menu || !menu.some((m) => m.title === row)) { await close(); return null; }
      await p.pickMenu(row); await sleep(500); const h = brief(await heard()); await close(); return h;
    };
    r.menu = (await menuAt()) || null;
    if (r.menu) r.menu = r.menu.map((m) => m.title ? m.title + (m.disabled ? ' (disabled)' : '') : m);
    r.open = await menuAt('Open link in default browser'); r.copyUrl = await menuAt('Copy URL'); r.create = await menuAt('Create this file');
    r.madeNow = Object.keys(p.tree()).filter((k) => !['Props.md', 'Read.md', 'Cell.md', 'Refs.md', 'T.base', 'Other.md'].includes(k));
    await ev(`for (const n of ${JSON.stringify(r.madeNow)}) { const f = app.vault.getAbstractFileByPath(n.replace(/\\/$/, '')); if (f) await app.vault.delete(f, true); } return true;`);
    await p.reseed('Refs.md', REFS);
    let b = await at(); await heard(); await c.clickAt(b.x + 2, b.y); await sleep(600); r.click = brief(await heard());
    b = await at(); await heard(); await c.clickAt(b.x + 2, b.y, { mods: { ctrl: true } }); await sleep(600); r.ctrlClick = brief(await heard());
    r.madeByClicks = Object.keys(p.tree()).filter((k) => !['Props.md', 'Read.md', 'Cell.md', 'Refs.md', 'T.base', 'Other.md'].includes(k));
    await ev(`for (const n of ${JSON.stringify(r.madeByClicks)}) { const f = app.vault.getAbstractFileByPath(n.replace(/\\/$/, '')); if (f) await app.vault.delete(f, true); } return true;`);
    await p.reseed('Refs.md', REFS);
  }
});

const propOf = (root, key) => `document.querySelector('${root} .metadata-property[data-property-key="${key}"]')`;
const propsIn = async (o, root, tag) => {
  const inner = (key) => `(${propOf(root, key)} || document).querySelector('.metadata-link-inner')`;
  o[`${tag} values`] = await ev(`return Object.fromEntries(Array.from(document.querySelectorAll('${root} .metadata-property')).map((e) => { const v = e.querySelector('.metadata-property-value'); const l = v.querySelector('.metadata-link-inner'); return [e.getAttribute('data-property-key'), { link: l ? cls(l) + ' -> ' + l.getAttribute('data-href') + ' | ' + txt(l) : null, html: v.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 500) }]; }));`);
  o[`${tag} look`] = { link: await look(inner('https')), wiki: await look(inner('wiki')), plain: await look(`${propOf(root, 'plain')}.querySelector('.metadata-input-longtext, input')`), pill: await look(`${propOf(root, 'list')}.querySelector('.multi-select-pill-content')`),
    flair: await ev(`const f = ${propOf(root, 'https')}.querySelector('.metadata-link-flair'); if (!f) return null; const s = getComputedStyle(f); return { html: f.outerHTML.replace(/<path.*?<\\/path>/g, '').slice(0, 300), label: f.getAttribute('aria-label'), display: s.display, opacity: s.opacity, color: s.color, box: box(f) };`) };
  const hov = await spot(inner('https')); await c.mouseMove(hov.x, hov.y); await sleep(350);
  o[`${tag} look`].hovered = await look(inner('https'));
  o[`${tag} look`].flairHovered = await ev(`const f = ${propOf(root, 'https')}.querySelector('.metadata-link-flair'); if (!f) return null; const s = getComputedStyle(f); return { display: s.display, opacity: s.opacity, color: s.color, box: box(f) };`);
  const state = () => ev(`const a = document.activeElement; const v = (${propOf(root, 'https')} || document.body).querySelector('.metadata-property-value') || document.body; return { active: a.tagName + '.' + cls(a).slice(0, 80), activeText: (a.value ?? txt(a)).slice(0, 80), value: v.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 400) };`);
  const back = async () => { await c.pressKey('Escape'); await sleep(150); await ev(`if (document.activeElement) document.activeElement.blur(); return true;`); await sleep(200); };
  for (const [name, expr, opts] of [['click', inner('https'), {}], ['ctrl click', inner('https'), { mods: { ctrl: true } }], ['middle click', inner('https'), { button: 'middle' }], ['click flair', `${propOf(root, 'https')}.querySelector('.metadata-link-flair')`, {}], ['click beside', `${propOf(root, 'https')}.querySelector('.metadata-property-value')`, { at: 0.9 }], ['double click', inner('https'), { clickCount: 2 }],
    ['click mailto', inner('mailto'), {}], ['click www', inner('www'), {}], ['click js', inner('js'), {}], ['click custom', inner('custom'), {}], ['click wiki', inner('wiki'), {}], ['click pill', `${propOf(root, 'list')}.querySelector('.multi-select-pill-content')`, {}], ['ctrl click pill', `${propOf(root, 'list')}.querySelector('.multi-select-pill-content')`, { mods: { ctrl: true } }]]) {
    o[`${tag} ${name}`] = await hit(expr, opts);
    if (typeof o[`${tag} ${name}`] === 'object') o[`${tag} ${name}`].state = await state();
    await back();
    await ev(`const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); for (const l of ls.slice(1)) l.detach(); const f = app.vault.getAbstractFileByPath('Props.md'); if (!ls[0].view.file || ls[0].view.file.path !== 'Props.md') await ls[0].openFile(f); return true;`); await sleep(300);
  }
  o[`${tag} menu link`] = (await hit(inner('https'), { row: null })).menu; await back();
  o[`${tag} menu beside`] = (await hit(`${propOf(root, 'https')}.querySelector('.metadata-property-value')`, { row: null, at: 0.9 })).menu; await back();
  o[`${tag} menu pill`] = (await hit(`${propOf(root, 'list')}.querySelector('.multi-select-pill-content')`, { row: null })).menu; await back();
  o[`${tag} menu plain`] = (await hit(`${propOf(root, 'plain')}.querySelector('.metadata-property-value')`, { row: null, at: 0.1 })).menu; await back();
  for (const row of (o[`${tag} menu link`] || []).filter((m) => m.title && /link|URL|Copy|Edit|Open/i.test(m.title)).map((m) => m.title)) { o[`${tag} pick ${row}`] = await hit(inner('https'), { row }); o[`${tag} pick ${row}`].state = await state(); await back(); }
};
await p.step('p04', async (o) => {
  await p.open('Props.md', 'live'); await sleep(500);
  await propsIn(o, `${act} .markdown-source-view`, 'live');
  o.bytesAfterLive = p.read('Props.md') === PROPS ? 'unchanged' : p.read('Props.md');
  await p.reseed('Props.md', PROPS);
  await p.open('Props.md', 'preview'); await sleep(500);
  await propsIn(o, `${act} .markdown-reading-view`, 'reading');
  o.bytesAfterReading = p.read('Props.md') === PROPS ? 'unchanged' : p.read('Props.md');
  await p.reseed('Props.md', PROPS);
  await p.open('Props.md', 'live'); await ev(`app.commands.executeCommandById('properties:open-local'); return true;`); await sleep(900);
  await propsIn(o, `.workspace-leaf-content[data-type="file-properties"]`, 'pane');
  o.bytesAfterPane = p.read('Props.md') === PROPS ? 'unchanged' : p.read('Props.md');
  await p.reseed('Props.md', PROPS);
});

await p.step('p05', async (o) => {
  await p.open('Other.md', 'live');
  await ev(`const l = app.workspace.getLeaf(false); await l.openFile(app.vault.getAbstractFileByPath('T.base')); return true;`); await sleep(1800);
  o.headers = await ev(`return Array.from(document.querySelectorAll('${act} .bases-table-header-name')).map(txt);`);
  o.cells = await ev(`const hs = Array.from(document.querySelectorAll('${act} .bases-table-header-name')).map(txt); const row = document.querySelector('${act} .bases-tbody .bases-tr'); return row && Object.fromEntries(Array.from(row.querySelectorAll('.bases-td')).map((e, i) => [hs[i], e.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 500)]));`);
  const td = (name) => `(() => { const hs = Array.from(document.querySelectorAll('${act} .bases-table-header-name')).map(txt); const row = document.querySelector('${act} .bases-tbody .bases-tr'); return row && row.querySelectorAll('.bases-td')[hs.indexOf(${JSON.stringify(name)})]; })()`;
  const link = (name) => `(${td(name)} || document).querySelector('.external-link, a, .internal-link')`;
  o.look = { link: await look(link('https')), wiki: await look(link('wiki')), name: await look(link('file name')), plain: await look(`(${td('plain')} || document.body).firstElementChild`), formula: await look(link('made')) };
  const hov = await spot(link('https')); if (hov) { await c.mouseMove(hov.x, hov.y); await sleep(350); o.look.hovered = await look(link('https')); }
  const state = () => ev(`const a = document.activeElement; const d = ${td('https')}; return { active: a.tagName + '.' + cls(a).slice(0, 80), activeText: (a.value ?? txt(a)).slice(0, 80), cell: d && cls(d) + ' | ' + d.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 300), selected: Array.from(document.querySelectorAll('${act} .bases-td.is-selected, ${act} .bases-td.mod-selected, ${act} .bases-td.is-active')).length };`);
  const back = async () => { await c.pressKey('Escape'); await sleep(150); await c.pressKey('Escape'); await sleep(150);
    await ev(`const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); for (const l of ls.slice(1)) l.detach(); if (!ls[0].view.file || ls[0].view.file.path !== 'T.base') await ls[0].openFile(app.vault.getAbstractFileByPath('T.base')); app.workspace.setActiveLeaf(ls[0], { focus: true }); return true;`); await sleep(700); };
  for (const [name, expr, opts] of [['click', link('https'), {}], ['ctrl click', link('https'), { mods: { ctrl: true } }], ['middle click', link('https'), { button: 'middle' }], ['click beside', td('https'), { at: 0.95 }], ['double click', link('https'), { clickCount: 2 }], ['double click beside', td('https'), { at: 0.95, clickCount: 2 }],
    ['click mailto', link('mailto'), {}], ['click www', link('www'), {}], ['click js', link('js'), {}], ['click wiki', link('wiki'), {}], ['click list', link('list'), {}], ['click formula', link('made'), {}], ['click name', link('file name'), {}]]) {
    o[name] = await hit(expr, opts);
    if (typeof o[name] === 'object') o[name].state = await state();
    await back();
  }
  o['menu link'] = (await hit(link('https'), { row: null })).menu; await back();
  o['menu beside'] = (await hit(td('https'), { row: null, at: 0.95 })).menu; await back();
  o['menu plain'] = (await hit(td('plain'), { row: null, at: 0.5 })).menu; await back();
  o['menu wiki'] = (await hit(link('wiki'), { row: null })).menu; await back();
  for (const row of (o['menu link'] || []).filter((m) => m.title && /link|URL|Copy|Open/i.test(m.title)).map((m) => m.title)) { o[`pick ${row}`] = await hit(link('https'), { row }); await back(); }
  o.bytesAfter = p.read('Props.md') === PROPS ? 'unchanged' : p.read('Props.md');
});
await p.end();
