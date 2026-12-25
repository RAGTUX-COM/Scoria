// The right-click menu of a Live Preview table's cell, what its rows write,
// and what a press on the things a cell can hold does (2026-12-25).
//
//   t01  the menu in a body cell, the header, the first and last body row,
//        the first and last column, a one-column table and a table with a
//        header alone: every row with its icon, section and disabled flag,
//        and the Row and Column submenus opened by a real pointer move
//   t02  the same right click in the reading view, in Source mode, and in a
//        cell whose field is open (with and without a selection)
//   t03  every row of the two submenus clicked on a fresh copy: the note
//        after, the caret, and the note after one undo
//   t04  the two sort rows over a list of tables: numbers, case, empty
//        cells, equal keys, accents, digits in words, markup, a ragged
//        table, the header cell; the note after and after one undo
//   t05  a cell's contents pressed: a link (click, Ctrl+click, middle click,
//        double click, a click beside the words, a drag that starts on it,
//        a click while another cell's field is open), a link to a note, a
//        tag, a footnote reference and an embed, each with its right click
//
// Nothing leaves the session: `shell.openExternal` is replaced in the main
// process (OBSIDIAN_ARGS="--inspect=<MAIN_PORT>" and MAIN_PORT) and
// `window.open` in the renderer, and the run refuses to start without both.
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const MENU = 'Start.\n\n| Name | Qty | Note |\n| :--- | ---: | :---: |\n| pear | 10 | x |\n| Apple | 9 | y |\n| fig | 2 | z |\n\nEnd.\n';
const ONE = 'Start.\n\n| Only |\n| --- |\n| a |\n| b |\n\nEnd.\n';
const HEAD = 'Start.\n\n| H1 | H2 |\n| --- | --- |\n\nEnd.\n';
const CELLS = 'Start.\n\n| a | b | c |\n| - | - | - |\n| [c](https://example.invalid/cell) and words | [[Other]] | #tag |\n| note[^1] | ![[Other]] | plain |\n| [[Nowhere]] | https://example.invalid/bare | **bold** |\n\n[^1]: The footnote.\n\nEnd.\n';
const col = (head, cells, other) => `| ${head} | n |\n| --- | --- |\n` + cells.map((v, i) => `| ${v} | ${other ? other[i] : i + 1} |\n`).join('');
// Each: [the table, the column of the cell that is right clicked (1-based), its body row].
const SORTS = {
  numbers: [col('k', ['10', '9', '2', '1', '100']), 1, 1],
  case: [col('k', ['b', 'A', 'a', 'B', 'C', 'c']), 1, 1],
  empty: [col('k', ['b', '', 'a', '', 'c']), 1, 1],
  equal: [col('k', ['x', 'y', 'x', 'y', 'x']), 1, 1],
  accents: [col('k', ['ä', 'z', 'a', 'é', 'Z', 'ö', 'e', 'o']), 1, 1],
  natural: [col('k', ['item10', 'item2', 'Item1', 'item1', 'item 3']), 1, 1],
  markup: [col('k', ['**b**', '[[c]]', '`a`', '[d](x)', '*e*', '~~f~~', '==g==']), 1, 1],
  mixed: [col('k', ['2', 'apple', '10', 'Banana', '-1', '1.5', '03', '1e3', '2 kg']), 1, 1],
  dates: [col('k', ['2024-01-10', '2023-12-01', '2024-1-9', '10/02/2024']), 1, 1],
  escaped: [col('k', ['b \\| z', 'a \\| y', 'c']), 1, 1],
  second: ['| Name | Qty | Note |\n| :--- | ---: | :---: |\n| pear | 10 | x |\n| Apple | 9 | y |\n| fig | 2 | z |\n', 2, 2],
  ragged: ['h1|h2\n-|-\nb|1\nlonger a|2\nc\n', 1, 1],
  sorted: ['| k | n |\n|---|---|\n| a | 1 |\n| b | 2 |\n', 1, 1],
  header: [col('k', ['b', 'c', 'a']), 1, 0],
  one: [col('k', ['only']), 1, 1],
  spaces: [col('k', [' b', 'a ', '  c', 'B']), 1, 1],
};
const p = await probe('table-menu', { files: { 'Cmd1.md': MENU, 'Cmd2.md': MENU, 'Cmd3.md': ONE, 'Cmd4.md': HEAD, 'Menu.md': MENU, 'One.md': ONE, 'Head.md': HEAD, 'Cells.md': CELLS, 'Sort.md': 'x\n', 'Other.md': 'Other.\n' }, config: { 'app.json': { livePreview: true } } });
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

const act = '.workspace-leaf.mod-active';
const close = async () => { for (let i = 0; i < 4 && await ev(`return !!document.querySelector('.menu, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(200); } };
const heard = async () => {
  const r = await ev(`const r = { opened: window.__shell.slice(), notices: window.__notes.slice(), modals: modals().map((m) => m.cls), leaves: leaves().map((l) => l.file + ':' + l.mode + (l.active ? '*' : '')), caret: caret(), field: field() }; window.__shell.length = window.__notes.length = 0; return r;`.replace('const r =', `const field = ${FIELD}; const r =`));
  r.opened.push(...await mainEval(`return global.__shell.splice(0);`));
  r.opened = r.opened.map((x) => x.a ? `${x.by}: ${x.a[0]}` : `${x.by} ${x.n}: ${x.title}`);
  r.notices = [...new Set(r.notices)];
  return r;
};
// Which cell has its field open (the one CodeMirror is focused in), and what the window has selected.
const FIELD = `() => { const a = document.activeElement; const td = a && a.closest('td, th'); const any = document.querySelector('${act} .cm-content table .cm-content, ${act} .cm-content table .is-focused, ${act} .cm-content table [contenteditable=\"true\"]'); return { active: a ? a.tagName + '.' + cls(a).slice(0, 60) : null, inCell: td ? txt(td).slice(0, 40) : null, open: any ? txt(any.closest('td, th') || any).slice(0, 40) : null, selected: String(window.getSelection()).slice(0, 60) }; }`;
/** A point of the element `expr` gives: `at` of its width, its middle height. */
const spot = (expr, at = 0.5) => ev(`const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 150)); const r = e.getClientRects()[0] || e.getBoundingClientRect(); return { x: r.x + r.width * ${at}, y: r.y + r.height / 2, w: r.width, right: r.right, left: r.left }; `);
const table = (sel) => `document.querySelector('${act} .cm-content table ${sel}')`;
/** The cell of body row `r` (0 the header) and column `k`, both from 1. */
const cell = (r, k) => table(r === 0 ? `thead th:nth-child(${k})` : `tbody tr:nth-child(${r}) td:nth-child(${k})`);
const value = () => ev(`return editor().getValue();`);
const fresh = async (file, text, mode = 'live') => { await close(); await p.reseed(file, text); await p.open(file, mode); await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(300); };
/** Right click `expr` and read the menu; with `under`, hover each named row and read the submenu it opens. */
const menuAt = async (expr, { at = 0.5, under = [] } = {}) => {
  const b = await spot(expr, at); if (!b) return 'no element';
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  const o = { menu: await ev(`return menus()[0] || null;`) };
  for (const label of under) o[label] = await submenu(label);
  return o;
};
const submenu = async (label) => {
  const r = await ev(`const i = Array.from(document.querySelectorAll('.menu')[0]?.querySelectorAll('.menu-item') || []).find((x) => txt(x.querySelector('.menu-item-title') || x) === ${JSON.stringify(label)}); return i && box(i);`);
  if (!r) return null;
  await c.mouseMove(r.x + 6, r.y + r.h / 2); await sleep(120);
  await c.mouseMove(r.x + r.w / 2, r.y + r.h / 2); await sleep(600);
  return ev(`return menus()[1] || null;`);
};
/** Right click `expr`, then pick `path`: a row, or a submenu's name and its row. */
const pick = async (expr, path, at = 0.5) => {
  const b = await spot(expr, at); if (!b) return 'no element';
  await heard();
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  if (path.length === 2 && !(await submenu(path[0]))) { await close(); return 'no submenu'; }
  const picked = await p.pickMenu(path[path.length - 1]); await sleep(500);
  return picked;
};

await p.step('t01', async (o) => {
  const both = { under: ['Row', 'Column'] };
  await fresh('Menu.md', MENU); o.body = await menuAt(cell(2, 2), both);
  await fresh('Menu.md', MENU); o.header = await menuAt(cell(0, 2), both);
  await fresh('Menu.md', MENU); o.firstRow = await menuAt(cell(1, 2), both);
  await fresh('Menu.md', MENU); o.lastRow = await menuAt(cell(3, 2), both);
  await fresh('Menu.md', MENU); o.firstCol = await menuAt(cell(2, 1), both);
  await fresh('Menu.md', MENU); o.lastCol = await menuAt(cell(2, 3), both);
  await fresh('One.md', ONE); o.oneColumn = await menuAt(cell(1, 1), both);
  await fresh('One.md', ONE); o.oneColumnHeader = await menuAt(cell(0, 1), both);
  await fresh('Head.md', HEAD); o.headerOnly = await menuAt(cell(0, 1), both);
  await close();
});

await p.step('t02', async (o) => {
  await fresh('Menu.md', MENU, 'preview');
  const b = await spot(`document.querySelector('${act} .markdown-reading-view table tbody tr:nth-child(2) td:nth-child(2)')`);
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450); o.reading = await ev(`return menus()[0] || null;`);
  await fresh('Menu.md', MENU, 'source');
  const s = await p.point(5, 9); await c.clickAt(s.x, s.y, { button: 'right' }); await sleep(450); o.source = await ev(`return menus()[0] || null;`);
  // The cell's field open: a click, then a right click on the same cell.
  await fresh('Menu.md', MENU);
  const b2 = await spot(cell(2, 1)); await c.clickAt(b2.x, b2.y); await sleep(400);
  o.openField = (await heard()).field;
  o.inField = await menuAt(cell(2, 1), { under: ['Row', 'Column'] });
  // With the cell's word selected (a double click), then the right click on it.
  await fresh('Menu.md', MENU);
  await c.clickAt(b2.x, b2.y); await sleep(300); await c.clickAt(b2.x, b2.y, { clickCount: 2 }); await sleep(400);
  o.selectedField = (await heard()).field; o.selectedCaret = await ev(`return caret();`);
  o.inFieldSelected = await menuAt(cell(2, 1));
  // A right click on another cell while this one's field is open.
  await fresh('Menu.md', MENU);
  await c.clickAt(b2.x, b2.y); await sleep(400);
  o.otherCell = await menuAt(cell(3, 3)); o.otherCellField = (await heard()).field;
  await close();
});

await p.step('t03', async (o) => {
  const first = await (async () => { await fresh('Menu.md', MENU); const m = await menuAt(cell(2, 2), { under: ['Row', 'Column'] }); await close(); return m; })();
  const titles = (m) => (m || []).filter((x) => x !== '---').map((x) => x.title);
  for (const under of ['Row', 'Column']) for (const row of titles(first[under])) {
    await fresh('Menu.md', MENU);
    const r = o[`${under} > ${row}`] = {};
    r.picked = await pick(cell(2, 2), [under, row]);
    r.after = await value(); r.heard = await heard();
    await ev(`editor().undo(); return true;`); await sleep(250);
    r.undone = (await value()) === MENU ? 'the note as it was' : await value();
    await close();
  }
});

await p.step('t04', async (o) => {
  for (const [name, [text, k, r]] of Object.entries(SORTS)) for (const row of ['Sort by column (A to Z)', 'Sort by column (Z to A)']) {
    const note = `Start.\n\n${text}\nEnd.\n`;
    await fresh('Sort.md', note);
    const out = o[`${name} ${row.includes('A to Z') ? 'az' : 'za'}`] = { before: text };
    out.picked = await pick(cell(r, k), [row], 0.9);
    const after = await value();
    out.after = after === note ? 'unchanged' : after.slice('Start.\n\n'.length, after.length - '\nEnd.\n'.length);
    out.caret = await ev(`return caret();`); out.field = (await heard()).field;
    await ev(`editor().undo(); return true;`); await sleep(250);
    const undone = await value();
    out.undone = undone === note ? 'the note as it was' : undone;
    await close();
  }
  // Twice running, and the disk two and a half seconds after.
  const note = `Start.\n\n${SORTS.case[0]}\nEnd.\n`;
  await fresh('Sort.md', note);
  await pick(cell(1, 1), ['Sort by column (A to Z)'], 0.9); const once = await value();
  await pick(cell(1, 1), ['Sort by column (A to Z)'], 0.9); const twice = await value();
  await sleep(2600);
  o.twice = { once, same: once === twice, twice: once === twice ? undefined : twice, disk: p.read('Sort.md') === twice ? 'the same bytes' : p.read('Sort.md') };
});

await p.step('t05', async (o) => {
  const link = table('a.external-link');
  const run = async (name, fn) => { await fresh('Cells.md', CELLS); await heard(); try { await fn(); } catch (e) { o[name] = { error: String(e) }; return; } await sleep(700); o[name] = { ...(o[name] || {}), ...(await heard()), note: (await ev(`const e = editor(); return e ? e.getValue() : null;`)) === CELLS ? 'unchanged' : 'CHANGED' }; await close(); };
  const at = async (expr, opts = {}, frac = 0.5) => { const b = await spot(expr, frac); if (!b) throw new Error('no element: ' + expr); await c.clickAt(b.x, b.y, opts); };
  o.markup = await (async () => { await fresh('Cells.md', CELLS); return ev(`return Array.from(document.querySelectorAll('${act} .cm-content table tbody td .table-cell-wrapper')).map((e) => e.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').slice(0, 400));`); })();
  await run('click', () => at(link));
  await run('ctrlClick', () => at(link, { mods: { ctrl: true } }));
  await run('middleClick', () => at(link, { button: 'middle' }));
  await run('doubleClick', async () => { const b = await spot(link); await c.clickAt(b.x, b.y); await sleep(80); await c.clickAt(b.x, b.y, { clickCount: 2 }); });
  await run('shiftClick', () => at(link, { mods: { shift: true } }));
  await run('altClick', () => at(link, { mods: { alt: true } }));
  // Beside the link: on the cell's plain words, and in the cell's empty space.
  await run('besideWords', async () => { const b = await spot(link); await c.clickAt(b.right + 30, b.y); });
  await run('besideEmpty', () => at(cell(1, 1), {}, 0.97));
  // A drag that starts on the link and ends on the words after it.
  await run('dragFromLink', async () => { const b = await spot(link); await c.drag(b.x, b.y, b.right + 60, b.y); });
  // A press held on the link and let go off it, with no move in between worth a drag.
  await run('pressOnReleaseOff', async () => { const b = await spot(link); await c.drag(b.x, b.y, b.x, b.y + 60, { steps: 3 }); });
  // Another cell's field open, some text typed in it, then the click on the link.
  await run('clickWhileOtherOpen', async () => { await at(cell(2, 3)); await sleep(300); await c.typeText('Z'); await sleep(200); o.clickWhileOtherOpen = { fieldBefore: (await heard()).field, typed: await value() }; await at(link); });
  if (o.clickWhileOtherOpen) o.clickWhileOtherOpen.noteAfter = 'see note';
  await run('wikilink', () => at(table('a.internal-link:not(.is-unresolved)')));
  await run('wikilinkCtrl', () => at(table('a.internal-link:not(.is-unresolved)'), { mods: { ctrl: true } }));
  await run('wikilinkMiddle', () => at(table('a.internal-link:not(.is-unresolved)'), { button: 'middle' }));
  await run('dangling', () => at(table('a.is-unresolved'))); o.made = Object.keys(p.tree());
  await ev(`const f = app.vault.getAbstractFileByPath('Nowhere.md'); if (f) await app.vault.delete(f, true); return true;`);
  await run('bareUrl', () => at(table('tbody tr:nth-child(3) td:nth-child(2) a')));
  await run('tag', () => at(table('a.tag')));
  await run('tagCtrl', () => at(table('a.tag'), { mods: { ctrl: true } }));
  await run('footnote', () => at(table('sup a, a.footnote-link, .footnote-ref')));
  await run('embed', () => at(table('.internal-embed')));
  await run('embedCtrl', () => at(table('.internal-embed'), { mods: { ctrl: true } }));
  await run('bold', () => at(table('strong')));
  await run('plain', () => at(cell(2, 3)));
  // The right click on each.
  for (const [name, expr] of [['tag', table('a.tag')], ['footnote', table('sup a, a.footnote-link, .footnote-ref')], ['embed', table('.internal-embed')], ['bareUrl', table('tbody tr:nth-child(3) td:nth-child(2) a')], ['bold', table('strong')]]) {
    await fresh('Cells.md', CELLS); const m = await menuAt(expr); o[`${name} menu`] = m.menu ? m.menu.map((x) => x.title || x) : m; o[`${name} menu field`] = (await heard()).field; await close();
  }
});

await p.step('t06', async (o) => {
  // The rows at the table's edges, clicked.
  const edge = async (name, file, text, r, k, path) => {
    await fresh(file, text); const e = o[name] = {};
    e.picked = await pick(cell(r, k), path); const v = await value();
    e.after = v === text ? 'unchanged' : v; e.caret = await ev(`return caret();`);
    await ev(`editor().undo(); return true;`); await sleep(250); e.undone = (await value()) === text ? 'the note as it was' : await value(); await close();
  };
  await edge('first body row, Move row up', 'Menu.md', MENU, 1, 2, ['Row', 'Move row up']);
  await edge('header, Move row down', 'Menu.md', MENU, 0, 2, ['Row', 'Move row down']);
  await edge('header, Delete row', 'Menu.md', MENU, 0, 2, ['Row', 'Delete row']);
  await edge('header, Duplicate row', 'Menu.md', MENU, 0, 2, ['Row', 'Duplicate row']);
  await edge('header, Add row above', 'Menu.md', MENU, 0, 2, ['Row', 'Add row above']);
  await edge('one column, Delete column', 'One.md', ONE, 1, 1, ['Column', 'Delete column']);
  await edge('header alone, Delete row', 'Head.md', HEAD, 0, 1, ['Row', 'Delete row']);
  await edge('header alone, sort', 'Head.md', HEAD, 0, 1, ['Sort by column (A to Z)']);
  // The commands of the same names, by id, with the caret in the same cell.
  o.commands = await ev(`return Object.keys(app.commands.commands).filter((k) => /table/.test(k));`);
  for (const id of ['editor:table-col-before', 'editor:table-col-after', 'editor:table-row-up']) {
    await fresh('Menu.md', MENU); const b = await spot(cell(id.includes('row') ? 1 : 2, 2)); await c.clickAt(b.x, b.y); await sleep(350);
    const ran = await ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`); await sleep(350);
    o[id] = { ran, after: await value() }; await close();
  }
});

await p.step('t07', async (o) => {
  // What the sort reads: the cell as written or as drawn.
  const KEYS = ['[[z1|c]]', 'b', '[a2](zzz)', '<b>e</b>', '$g$', '#h', '![[Other]]', 'i[^1]', '%%x%%j', '\\*k', '&amp;l', '[[m#n]]', '`o`', '<br>p', '**[[zq|d]]**', '_f_', '***r***', '[s][ref]', '![t](u.png)', 'https://example.invalid/v'];
  const text = col('k', KEYS); const note = `Start.\n\n${text}\n[ref]: https://example.invalid/r\n[^1]: Foot.\n\nEnd.\n`;
  for (const row of ['Sort by column (A to Z)', 'Sort by column (Z to A)']) {
    await fresh('Sort.md', note);
    o[row + ' drawn'] = await ev(`return Array.from(document.querySelectorAll('${act} .cm-content table tbody tr td:first-child .table-cell-wrapper')).map((e) => e.innerText);`);
    o[row + ' picked'] = await pick(cell(2, 1), [row], 0.95);
    const after = await value();
    o[row] = after.split('\n').filter((l) => l.startsWith('|')).slice(2).map((l) => l.replace(/\\\|/g, '\u0001').split('|')[1].trim().replace(/\u0001/g, '\\|'));
    await close();
  }
  // A click into a cell, and nothing else: is the note rewritten?
  await fresh('Cells.md', CELLS); const b = await spot(cell(3, 3), 0.9); await c.clickAt(b.x, b.y); await sleep(500);
  o.clickOnly = { field: (await heard()).field, note: (await value()) === CELLS ? 'unchanged' : await value() };
  await sleep(2600); o.clickOnly.disk = p.read('Cells.md') === CELLS ? 'unchanged' : 'rewritten';
});

await p.step('t08', async (o) => {
  const link = table('a.external-link');
  // The embed's own height moves the rows once it has loaded: wait for it.
  const ready = async () => { await fresh('Cells.md', CELLS); await sleep(900); await heard(); };
  const glyph = () => ev(`const e = ${cell(2, 1)}; const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let n, last; while ((n = w.nextNode())) if (n.textContent.trim()) last = n; const r = document.createRange(); r.setStart(last, last.textContent.length - 1); r.setEnd(last, last.textContent.length); const q = r.getBoundingClientRect(); return { x: q.x + q.width / 2, y: q.y + q.height / 2, text: last.textContent, parent: last.parentElement.outerHTML.slice(0, 300) };`);
  await ready();
  o.footnoteCell = await ev(`const e = ${cell(2, 1)}; return e && e.outerHTML.slice(0, 900);`);
  // A field open in the header's last cell, a letter typed, then the click on another cell's link.
  const b = await spot(cell(0, 3), 0.9); await c.clickAt(b.x, b.y); await sleep(350); await c.typeText('Z'); await sleep(300);
  o.before = { field: (await heard()).field, note: await value() };
  const l = await spot(link); await c.clickAt(l.x, l.y); await sleep(700);
  o.after = { ...(await heard()), note: await value() };
  // The same with a link to a note: the typed letter and the tab.
  await ready();
  const b2 = await spot(cell(0, 3), 0.9); await c.clickAt(b2.x, b2.y); await sleep(350); await c.typeText('Z'); await sleep(300);
  const w = await spot(table('a.internal-link:not(.is-unresolved)')); await c.clickAt(w.x, w.y); await sleep(900);
  o.wikilinkAfter = { ...(await heard()), disk: p.read('Cells.md') };
  // The footnote's number in a cell: a click and a right click on its last glyph.
  await ready(); const num = o.footnoteGlyph = await glyph();
  await c.clickAt(num.x, num.y); await sleep(600); o.footnoteClick = await heard();
  await ready(); const num2 = await glyph();
  await c.clickAt(num2.x, num2.y, { button: 'right' }); await sleep(450); o.footnoteMenu = (await ev(`return menus()[0] || null;`) || []).map((x) => x.title || x); await close();
  // A plain click and a Ctrl+click on the embed, the rows settled.
  await ready(); const e1 = await spot(table('.internal-embed')); await c.clickAt(e1.x, e1.y); await sleep(700); o.embedClick = await heard();
  await ready(); const e2 = await spot(table('.internal-embed')); await c.clickAt(e2.x, e2.y, { mods: { ctrl: true } }); await sleep(700); o.embedCtrlClick = await heard();
});

await p.step('t09', async (o) => {
  // The fifteen commands' own checks, the caret put in the cell by a click: what the palette lists.
  const IDS = ['row-before', 'row-after', 'row-up', 'row-down', 'row-copy', 'row-delete', 'col-before', 'col-after', 'col-left', 'col-right', 'col-copy', 'col-delete', 'col-align-left', 'col-align-center', 'col-align-right'].map((x) => 'editor:table-' + x);
  const checks = () => ev(`const v = app.workspace.activeEditor; return Object.fromEntries(${JSON.stringify(IDS)}.map((id) => { const c = app.commands.commands[id]; try { return [id, c.editorCheckCallback ? !!c.editorCheckCallback(true, v.editor, v) : c.checkCallback ? !!c.checkCallback(true) : 'no check']; } catch (e) { return [id, 'threw ' + e]; } }));`);
  const at = async (name, file, r, k) => { await p.open(file, 'live'); await sleep(300); const b = await spot(cell(r, k)); await c.clickAt(b.x, b.y); await sleep(400); const all = await checks(); o[name] = { caret: (await ev(`return caret();`)).from, hidden: Object.keys(all).filter((id) => all[id] !== true).map((id) => id.replace('editor:table-', '') + (all[id] === false ? '' : ' ' + all[id])) }; };
  await at('header', 'Menu.md', 0, 2); await at('first body row', 'Menu.md', 1, 2); await at('middle', 'Menu.md', 2, 2); await at('last row', 'Menu.md', 3, 2);
  await at('first column', 'Menu.md', 2, 1); await at('last column', 'Menu.md', 2, 3); await at('one column', 'One.md', 1, 1); await at('header alone', 'Head.md', 0, 1);
  await p.open('Menu.md', 'live'); await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(300); o.outside = (await checks());
  // Four of them run, each on a note of its own that nothing has touched.
  const run = async (name, file, r, k, id) => { await p.open(file, 'live'); await sleep(300); const b = await spot(cell(r, k)); await c.clickAt(b.x, b.y); await sleep(400); const ran = await ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`); await sleep(400); o[name] = { ran, after: await value(), caret: (await ev(`return caret();`)).from }; };
  await run('row-up in the first body row', 'Cmd1.md', 1, 2, 'editor:table-row-up');
  await run('col-before in a right-aligned column', 'Cmd2.md', 2, 2, 'editor:table-col-before');
  await run('col-delete in a one-column table', 'Cmd3.md', 1, 1, 'editor:table-col-delete');
  await run('row-delete in a table of a header alone', 'Cmd4.md', 0, 1, 'editor:table-row-delete');
});

await p.end();
