// What the table menu's first run left open, in Live Preview (2026-12-25).
//
//   l01  a callout's links pressed: a wikilink, an external link, a tag, a
//        footnote reference and an embed, in the callout's body, in its
//        title and in a table inside it, each by a click, a Ctrl+click and a
//        middle click; a click beside the words in each of the three; and
//        the same in a table inside a plain quote
//   l02  a property's field open and typed in, then a click on a link in a
//        table's cell: what opens, the note, the disk, and what undo takes
//   l03  Delete row on the widest row, then a cell opened, a letter typed,
//        and undo by undo; a table padded wider than its cells, a cell
//        clicked and a letter typed
//   l04  a block id on the line under a table: Delete column on its only
//        column, Delete row on a header alone, and the other commands
//   l05  a table indented by one, two and three spaces (and by four, by a
//        tab): what Live Preview draws, and the note after each command
//
// Nothing leaves the session: `shell.openExternal` is replaced in the main
// process (OBSIDIAN_ARGS="--inspect=<MAIN_PORT>" and MAIN_PORT) and
// `window.open` in the renderer, and the run refuses to start without both.
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const CALL = 'Start.\n\n> [!note] Title [[Other]] and [t](https://example.invalid/title) #ttag\n> Body [[Other]] words [e](https://example.invalid/body) #btag note[^1] more\n>\n> ![[Other]]\n\nMiddle.\n\n> [!info] Second\n> | a | b |\n> | --- | --- |\n> | [[Other]] | [x](https://example.invalid/tbl) and words |\n> | #ctag | plain[^1] |\n> | ![[Other]] | words |\n\n[^1]: The footnote.\n\nEnd.\n';
const QUOTE = 'Start.\n\n> Quote [[Other]] words [e](https://example.invalid/quote)\n>\n> | a | b |\n> | --- | --- |\n> | [[Other]] | [x](https://example.invalid/qtbl) and words |\n\nEnd.\n';
const PROP = '---\nkey: value\n---\nStart.\n\n| a | b | c |\n| - | - | - |\n| [c](https://example.invalid/cell) and words | [[Other]] | #tag |\n\nEnd.\n';
const WIDE = 'Start.\n\n| Name | Qty |\n| --- | --- |\n| a very long cell | 1 |\n| b | 2 |\n| c | 3 |\n\nEnd.\n';
const PADDED = 'Start.\n\n| Name             | Qty |\n| ---------------- | --- |\n| b                | 2   |\n| c                | 3   |\n\nEnd.\n';
const ID = 'Start.\n\n| Only |\n| --- |\n| a |\n^tbl\n\nEnd.\n';
const ID2 = 'Start.\n\n| H1 | H2 |\n| --- | --- |\n| a | b |\n^tbl\n\nEnd.\n';
const IDHEAD = 'Start.\n\n| H1 |\n| --- |\n^tbl\n\nEnd.\n';
const indent = (pad) => `Start.\n\n${pad}| Name | Qty |\n${pad}| --- | --- |\n${pad}| pear | 10 |\n${pad}| fig | 2 |\n\nEnd.\n`;
const p = await probe('table-callout-leftovers', { files: { 'Call.md': CALL, 'Quote.md': QUOTE, 'Prop.md': PROP, 'T.md': 'x\n', 'Other.md': 'Other.\n' }, config: { 'app.json': { livePreview: true } } });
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
// What the press did: what was handed to the system, the tabs, the caret, how many callouts are still drawn (one
// whose source is shown is not), the search pane's query, and where the focus is.
const heard = async () => {
  const r = await ev(`const a = document.activeElement; const td = a && a.closest('td, th');
    const s = app.workspace.getLeavesOfType('search')[0];
    const r = { opened: window.__shell.slice(), notices: window.__notes.slice(), modals: modals().map((m) => m.cls), leaves: leaves().map((l) => l.file + ':' + l.mode + (l.active ? '*' : '')), caret: caret(),
      callouts: document.querySelectorAll('${act} .cm-content .cm-callout').length, tables: document.querySelectorAll('${act} .cm-content table').length,
      search: s && s.view && s.view.getQuery ? s.view.getQuery() : null, popovers: document.querySelectorAll('.popover.hover-popover').length,
      focus: a ? a.tagName + '.' + cls(a).slice(0, 50) : null, inCell: td ? txt(td).slice(0, 40) : null };
    window.__shell.length = window.__notes.length = 0; if (s && s.view && s.view.setQuery) s.view.setQuery(''); return r;`);
  r.opened.push(...await mainEval(`return global.__shell.splice(0);`));
  r.opened = r.opened.map((x) => x.a ? `${x.by}: ${x.a[0]}` : `${x.by} ${x.n}: ${x.title}`);
  r.notices = [...new Set(r.notices)];
  return r;
};
const spot = (expr, at = 0.5) => ev(`const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 150)); const r = e.getClientRects()[0] || e.getBoundingClientRect(); return { x: r.x + r.width * ${at}, y: r.y + r.height / 2, w: r.width, right: r.right, left: r.left }; `);
const value = () => ev(`return editor().getValue();`);
// The machine can be slow: the caret is taken out of any cell first, and the editor and the disk are waited for
// until both hold the text.
const fresh = async (file, text, mode = 'live') => {
  await close();
  await ev(`const e = editor(); if (e) { e.setCursor(0, 0); } return true;`); await sleep(300);
  await p.reseed(file, text); await p.open(file, mode);
  for (let i = 0; i < 60; i++) {
    if ((await ev(`const e = editor(); return e ? e.getValue() : null;`)) === text && p.read(file) === text) break;
    if (i % 8 === 7) await p.reseed(file, text);
    await sleep(250);
  }
  await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(600);
};
const table = (sel) => `document.querySelector('${act} .cm-content table ${sel}')`;
const cell = (r, k) => table(r === 0 ? `thead th:nth-child(${k})` : `tbody tr:nth-child(${r}) td:nth-child(${k})`);
const submenu = async (label) => {
  const r = await ev(`const i = Array.from(document.querySelectorAll('.menu')[0]?.querySelectorAll('.menu-item') || []).find((x) => txt(x.querySelector('.menu-item-title') || x) === ${JSON.stringify(label)}); return i && box(i);`);
  if (!r) return null;
  await c.mouseMove(r.x + 6, r.y + r.h / 2); await sleep(120);
  await c.mouseMove(r.x + r.w / 2, r.y + r.h / 2); await sleep(600);
  return ev(`return menus()[1] || null;`);
};
const pick = async (expr, path, at = 0.5) => {
  let b = await spot(expr, at);
  for (let i = 0; i < 20 && !b; i++) { await sleep(250); b = await spot(expr, at); }
  if (!b) return 'no element';
  await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
  for (let i = 0; i < 20 && !(await ev(`return !!document.querySelector('.menu');`)); i++) await sleep(250);
  if (path.length === 2 && !(await submenu(path[0]))) { await close(); return 'no submenu'; }
  const picked = await p.pickMenu(path[path.length - 1]); await sleep(500);
  return picked;
};
const undo = async () => { await ev(`editor().undo(); return true;`); await sleep(250); return value(); };

await p.step('l01', async (o) => {
  const co = (n, sel) => `document.querySelectorAll('${act} .cm-content .cm-callout')[${n}]?.querySelector('${sel}')`;
  const run = async (file, text, name, expr, opts = {}, frac = 0.5, dx = 0) => {
    await fresh(file, text); await sleep(600); await heard();
    const b = await spot(expr, frac); if (!b) { o[name] = 'no element'; return; }
    await c.clickAt(b.x + dx, b.y, opts); await sleep(800);
    const h = await heard();
    o[name] = { ...h, caret: h.caret && `${h.caret.from.line}:${h.caret.from.ch}` + (h.caret.selection ? ' sel ' + h.caret.selection : ''), note: (await ev(`const e = editor(); return e ? e.getValue() : null;`)) === text ? 'unchanged' : 'CHANGED' };
    await close();
  };
  await fresh('Call.md', CALL); await sleep(600);
  o.markup = await ev(`return Array.from(document.querySelectorAll('${act} .cm-content .cm-callout')).map((e) => e.innerHTML.replace(/<svg.*?<\\/svg>/g, '<svg/>').replace(/<div class="markdown-embed-content.*?<\\/span>/g, '(embed)</span>').slice(0, 2600));`);
  const T = {
    'title wikilink': co(0, '.callout-title a.internal-link'), 'title external': co(0, '.callout-title a.external-link'), 'title tag': co(0, '.callout-title a.tag'),
    'body wikilink': co(0, '.callout-content a.internal-link'), 'body external': co(0, '.callout-content a.external-link'), 'body tag': co(0, '.callout-content a.tag'),
    'body footnote': co(0, '.callout-content sup a, .callout-content a.footnote-link, .callout-content .footnote-ref'), 'body embed': co(0, '.callout-content .internal-embed'),
    'table wikilink': co(1, 'table a.internal-link'), 'table external': co(1, 'table a.external-link'), 'table tag': co(1, 'table a.tag'),
    'table footnote': co(1, 'table sup a, table a.footnote-link, table .footnote-ref'), 'table embed': co(1, 'table .internal-embed'),
  };
  for (const [name, expr] of Object.entries(T)) {
    await run('Call.md', CALL, `${name}, click`, expr);
    await run('Call.md', CALL, `${name}, ctrl`, expr, { mods: { ctrl: true } });
    await run('Call.md', CALL, `${name}, middle`, expr, { button: 'middle' });
  }
  await run('Call.md', CALL, 'body external, shift', T['body external'], { mods: { shift: true } });
  await run('Call.md', CALL, 'body external, alt', T['body external'], { mods: { alt: true } });
  await run('Call.md', CALL, 'body external, double', T['body external'], { clickCount: 2 });
  await run('Call.md', CALL, 'body external, right', T['body external'], { button: 'right' });
  o['body external, right menu'] = 'see below';
  await fresh('Call.md', CALL); await sleep(600);
  for (const [name, expr] of [['body external', T['body external']], ['body wikilink', T['body wikilink']], ['body words', co(0, '.callout-content p')], ['table external', T['table external']], ['table cell', co(1, 'table tbody tr:nth-child(3) td:nth-child(2)')], ['title words', co(0, '.callout-title-inner')]]) {
    await fresh('Call.md', CALL); await sleep(500);
    const b = await spot(expr, name.endsWith('words') ? 0.02 : 0.5); if (!b) { o[name + ' menu'] = 'no element'; continue; }
    await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(450);
    o[name + ' menu'] = ((await ev(`return menus()[0] || null;`)) || []).map((x) => x.title || x); o[name + ' menu after'] = (({ callouts, caret }) => ({ callouts, caret: caret && `${caret.from.line}:${caret.from.ch}` }))(await heard()); await close();
  }
  // Beside the words: on the body's plain words, in the title's words, in a table cell's words and its empty space.
  await run('Call.md', CALL, 'beside, body words', co(0, '.callout-content p'), {}, 0.02);
  await run('Call.md', CALL, 'beside, body after the link', T['body wikilink'], {}, 1, 20);
  await run('Call.md', CALL, 'beside, title words', co(0, '.callout-title-inner'), {}, 0.02);
  await run('Call.md', CALL, 'beside, title icon', co(0, '.callout-icon'));
  await run('Call.md', CALL, 'beside, table words', T['table external'], {}, 1, 25);
  await run('Call.md', CALL, 'beside, table plain cell', co(1, 'table tbody tr:nth-child(3) td:nth-child(2)'));
  await run('Call.md', CALL, 'beside, table header', co(1, 'table thead th'));
  // A drag that starts on a link, and a press let go off it.
  for (const [name, dx, dy] of [['drag from body link', 60, 0], ['press on body link, release off', 0, 60]]) {
    await fresh('Call.md', CALL); await sleep(500); await heard();
    const b = await spot(T['body external']); await c.drag(b.x, b.y, b.x + dx, b.y + dy, { steps: 4 }); await sleep(700);
    const h = await heard(); o[name] = { opened: h.opened, leaves: h.leaves, callouts: h.callouts, caret: h.caret && `${h.caret.from.line}:${h.caret.from.ch}` + (h.caret.selection ? ' sel ' + h.caret.selection : '') };
  }
  // The caret inside the callout already (its source shown): what the lines draw.
  await fresh('Call.md', CALL); await ev(`editor().setCursor(3, 3); return true;`); await sleep(400);
  o.sourceShown = (({ callouts, tables }) => ({ callouts, tables }))(await heard());
  // A plain quote, and a table in it.
  await fresh('Quote.md', QUOTE); await sleep(500);
  o.quoteMarkup = await ev(`return { callouts: document.querySelectorAll('${act} .cm-content .cm-callout').length, tables: document.querySelectorAll('${act} .cm-content table').length, lines: Array.from(document.querySelectorAll('${act} .cm-content > .cm-line')).map((e) => cls(e) + ' :: ' + e.innerHTML.replace(/<img[^>]*>/g, '').slice(0, 260)) };`);
  const q = `document.querySelector('${act} .cm-content .cm-line a.internal-link, ${act} .cm-content .cm-line .cm-hmd-internal-link')`;
  await run('Quote.md', QUOTE, 'quote wikilink, click', q);
  await run('Quote.md', QUOTE, 'quote wikilink, ctrl', q, { mods: { ctrl: true } });
  const qe = `document.querySelector('${act} .cm-content .cm-line .cm-link, ${act} .cm-content .cm-line a.external-link')`;
  await run('Quote.md', QUOTE, 'quote external, click', qe);
  await run('Quote.md', QUOTE, 'quote external, ctrl', qe, { mods: { ctrl: true } });
});

await p.step('l02', async (o) => {
  const link = table('a.external-link');
  const field = `document.querySelector('${act} .metadata-property[data-property-key="key"] .metadata-property-value [contenteditable], ${act} .metadata-property[data-property-key="key"] .metadata-property-value input')`;
  const go = async (name, target, opts = {}) => {
    await fresh('Prop.md', PROP); await sleep(500); await heard();
    const f = await spot(field, 0.9); if (!f) { o[name] = 'no field'; return; }
    await c.clickAt(f.x, f.y); await sleep(350); await c.typeText('Z'); await sleep(300);
    const r = o[name] = { typed: await value(), focusBefore: (await heard()).focus };
    const l = await spot(target); await c.clickAt(l.x, l.y, opts); await sleep(900);
    Object.assign(r, await heard()); r.caret = undefined; r.note = await ev(`const f = app.vault.getAbstractFileByPath('Prop.md'); return app.vault.read(f);`);
    await sleep(2600); r.disk = p.read('Prop.md');
    await p.open('Prop.md', 'live'); await sleep(300);
    r.undo1 = await undo(); r.undo2 = await undo();
    await close();
  };
  await go('external link', link);
  await go('wikilink', table('a.internal-link'));
  await go('tag', table('a.tag'));
  await go('beside the words', cell(1, 1), {});
  o.note = 'beside the words: the cell is clicked at its middle, off the link';
});

await p.step('l03', async (o) => {
  const steps = async (name, text, first) => {
    await fresh('T.md', text); const r = o[name] = { before: text };
    await first(r);
    r.caret = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`);
    const b = await spot(cell(1, 1), 0.9); await c.clickAt(b.x, b.y); await sleep(400);
    r.afterClick = await value(); r.caretAfterClick = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`);
    await c.typeText('x'); await sleep(400); r.afterType = await value();
    await c.typeText('y'); await sleep(400); r.afterType2 = await value();
    r.undo = []; for (let i = 0; i < 5; i++) { const v = await undo(); r.undo.push(v === text ? 'the note as it was' : v); if (v === text) break; }
    await close();
  };
  await steps('delete the widest row, then type in another cell', WIDE, async (r) => { r.picked = await pick(cell(1, 1), ['Row', 'Delete row']); r.afterDelete = await value(); });
  // The same, typing in the cell the command left the caret in.
  await fresh('T.md', WIDE); const s = o['delete the widest row, then type where the caret is'] = {};
  s.picked = await pick(cell(1, 1), ['Row', 'Delete row']); s.afterDelete = await value(); s.caret = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`);
  await c.typeText('x'); await sleep(400); s.afterType = await value();
  s.undo = []; for (let i = 0; i < 5; i++) { const v = await undo(); s.undo.push(v === WIDE ? 'the note as it was' : v); if (v === WIDE) break; }
  // Tab and Enter after it.
  for (const key of ['Tab', 'Enter', 'ArrowDown', 'Escape']) {
    await fresh('T.md', WIDE); const k = o[`delete the widest row, then ${key}`] = {};
    await pick(cell(1, 1), ['Row', 'Delete row']); const was = await value();
    await c.pressKey(key); await sleep(400); const v = await value(); k.after = v === was ? 'as Delete row left it' : v;
    await sleep(2600); k.disk = p.read('T.md') === v ? 'the same bytes' : p.read('T.md');
  }
  // The same by the command, the caret put in the cell by a click.
  await fresh('T.md', WIDE); const b = await spot(cell(1, 1), 0.9); await c.clickAt(b.x, b.y); await sleep(350);
  o.clickOnly = (await value()) === WIDE ? 'unchanged' : await value();
  await ev(`return app.commands.executeCommandById('editor:table-row-delete');`); await sleep(400);
  o['by the command'] = await value();
  // Other commands on the result: is the width kept?
  for (const path of [['Row', 'Add row below'], ['Row', 'Delete row'], ['Row', 'Move row down'], ['Column', 'Align center'], ['Sort by column (A to Z)']]) {
    await fresh('T.md', WIDE); await pick(cell(1, 1), ['Row', 'Delete row']); await close();
    o['then ' + path.join(' > ')] = { picked: await pick(cell(1, 1), path), after: await value() };
  }
  await steps('a table padded wider than its cells, a cell clicked and typed in', PADDED, async () => {});
  // Delete column on the widest column's neighbour, Duplicate row, Move row: what a command pads to.
  for (const path of [['Column', 'Delete column'], ['Row', 'Duplicate row'], ['Row', 'Move row down'], ['Row', 'Delete row']]) {
    await fresh('T.md', PADDED); o['padded, ' + path.join(' > ')] = { picked: await pick(cell(1, 2), path), after: await value() };
  }
  // Delete row with the widest cell in another column than the click's, a row of unequal cells, and the last row.
  const TWO = 'Start.\n\n| a | b |\n| --- | --- |\n| x | the widest cell here |\n| long first | y |\n| z | w |\n\nEnd.\n';
  for (const r of [1, 2, 3]) { await fresh('T.md', TWO); o[`two columns, Delete row ${r}`] = { picked: await pick(cell(r, 1), ['Row', 'Delete row']), after: await value(), caret: await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`) }; }
  const ALIGNED = 'Start.\n\n| Name | Qty | Note |\n| :--- | ---: | :---: |\n| a very long cell | 1000000 | centred words |\n| b | 2 | y |\n\nEnd.\n';
  await fresh('T.md', ALIGNED); o['aligned, Delete row'] = { picked: await pick(cell(1, 1), ['Row', 'Delete row']), after: await value() };
  await fresh('T.md', ALIGNED); o['aligned, Delete row 2'] = { picked: await pick(cell(2, 1), ['Row', 'Delete row']), after: await value() };
  const WIDEHEAD = 'Start.\n\n| a very long header | Qty |\n| --- | --- |\n| b | 2 |\n| c | 3 |\n\nEnd.\n';
  await fresh('T.md', WIDEHEAD); o['wide header, Delete row on the header'] = { picked: await pick(cell(0, 1), ['Row', 'Delete row']), after: await value() };
  const CJK = 'Start.\n\n| k | n |\n| --- | --- |\n| 日本語日本語 | 1 |\n| b \\| c | 2 |\n\nEnd.\n';
  await fresh('T.md', CJK); o['wide characters, Delete row'] = { picked: await pick(cell(1, 1), ['Row', 'Delete row']), after: await value() };
  await fresh('T.md', CJK); o['escaped pipe, Delete row 2'] = { picked: await pick(cell(2, 1), ['Row', 'Delete row']), after: await value() };
});

await p.step('l04', async (o) => {
  const run = async (name, text, r, k, path) => {
    await fresh('T.md', text); const e = o[name] = {};
    e.picked = await pick(cell(r, k), path); const v = await value();
    e.after = v === text ? 'unchanged' : v; e.caret = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`);
    e.undone = (await undo()) === text ? 'the note as it was' : await value(); await close();
  };
  await fresh('T.md', ID); await sleep(400);
  o.drawn = await ev(`return { tables: document.querySelectorAll('${act} .cm-content table').length, lines: Array.from(document.querySelectorAll('${act} .cm-content > *')).map((e) => cls(e).slice(0, 60) + ' :: ' + txt(e).slice(0, 60)), blocks: Object.keys((app.metadataCache.getCache('T.md') || {}).blocks || {}) };`);
  await run('one column with an id, Delete column', ID, 1, 1, ['Column', 'Delete column']);
  await run('one column with an id, Delete column on the header', ID, 0, 1, ['Column', 'Delete column']);
  await run('one column with an id, Delete row', ID, 1, 1, ['Row', 'Delete row']);
  await run('one column with an id, Delete row on the header', ID, 0, 1, ['Row', 'Delete row']);
  await run('header alone with an id, Delete row', IDHEAD, 0, 1, ['Row', 'Delete row']);
  await run('header alone with an id, Delete column', IDHEAD, 0, 1, ['Column', 'Delete column']);
  await run('two columns with an id, Delete column', ID2, 1, 1, ['Column', 'Delete column']);
  await run('two columns with an id, Add row below', ID2, 1, 1, ['Row', 'Add row below']);
  await run('two columns with an id, Duplicate row', ID2, 1, 1, ['Row', 'Duplicate row']);
  await run('two columns with an id, sort', ID2, 1, 1, ['Sort by column (A to Z)']);
  // The one column deleted with no id under it, with text right under it, and at the end of the note.
  await run('one column, text under it, Delete column', 'Start.\n\n| Only |\n| --- |\n| a |\nText under.\n\nEnd.\n', 1, 1, ['Column', 'Delete column']);
  await run('one column, the note ends with it, Delete column', 'Start.\n\n| Only |\n| --- |\n| a |', 1, 1, ['Column', 'Delete column']);
  await run('one column, an id after a blank line, Delete column', 'Start.\n\n| Only |\n| --- |\n| a |\n\n^tbl\n\nEnd.\n', 1, 1, ['Column', 'Delete column']);
  await run('one column at the note\'s start, Delete column', '| Only |\n| --- |\n| a |\n^tbl\n\nEnd.\n', 1, 1, ['Column', 'Delete column']);
});

await p.step('l05', async (o) => {
  for (const [label, pad] of [['one space', ' '], ['two spaces', '  '], ['three spaces', '   '], ['four spaces', '    '], ['a tab', '\t']]) {
    const text = indent(pad); const g = o[label] = {};
    await fresh('T.md', text); await sleep(1500);
    g.tables = await ev(`return document.querySelectorAll('${act} .cm-content table').length;`);
    g.lines = await ev(`return Array.from(document.querySelectorAll('${act} .cm-content > *')).map((e) => cls(e).slice(0, 50) + ' :: ' + txt(e).slice(0, 40));`);
    await p.open('T.md', 'preview'); await sleep(900);
    g.readingTables = await ev(`return document.querySelectorAll('${act} .markdown-reading-view table').length;`);
    if (!g.tables) continue;
    for (const path of [['Row', 'Add row below'], ['Row', 'Move row down'], ['Row', 'Delete row'], ['Row', 'Duplicate row'], ['Column', 'Add column to the right'], ['Column', 'Delete column'], ['Column', 'Move column right'], ['Column', 'Align center'], ['Sort by column (A to Z)']]) {
      await fresh('T.md', text);
      const e = g[path.join(' > ')] = { picked: await pick(cell(1, 1), path) }; const v = await value();
      e.after = v === text ? 'unchanged' : v; e.undone = (await undo()) === text ? 'the note as it was' : await value(); await close();
    }
    // A letter typed in a cell.
    await fresh('T.md', text); const b = await spot(cell(1, 1), 0.9); await c.clickAt(b.x, b.y); await sleep(350);
    g.clicked = (await value()) === text ? 'unchanged' : await value();
    await c.typeText('x'); await sleep(400); g.typed = await value();
    await c.pressKey('Tab'); await sleep(300); g.tab = await value();
    await close();
  }
  // Lines indented unevenly, and a table under a list item.
  const UNEVEN = 'Start.\n\n  | Name | Qty |\n | --- | --- |\n   | pear | 10 |\n| fig | 2 |\n\nEnd.\n';
  await fresh('T.md', UNEVEN); o.uneven = { tables: await ev(`return document.querySelectorAll('${act} .cm-content table').length;`) };
  if (o.uneven.tables) { o.uneven.picked = await pick(cell(1, 1), ['Row', 'Add row below']); o.uneven.after = await value(); }
});

await p.step('l06', async (o) => {
  // An indented table is no table to Live Preview: what the table commands say with the caret in its lines.
  const IDS = ['row-before', 'row-after', 'row-up', 'row-down', 'row-copy', 'row-delete', 'col-before', 'col-after', 'col-left', 'col-right', 'col-copy', 'col-delete', 'col-align-left', 'col-align-center', 'col-align-right'].map((x) => 'editor:table-' + x);
  const checks = () => ev(`const v = app.workspace.activeEditor; return Object.fromEntries(${JSON.stringify(IDS)}.map((id) => { const c = app.commands.commands[id]; try { return [id, c.editorCheckCallback ? !!c.editorCheckCallback(true, v.editor, v) : c.checkCallback ? !!c.checkCallback(true) : 'no check']; } catch (e) { return [id, 'threw ' + e]; } }));`);
  for (const [label, pad] of [['none', ''], ['one space', ' '], ['two spaces', '  '], ['three spaces', '   ']]) {
    const text = indent(pad); const g = o[label] = {};
    await fresh('T.md', text); await sleep(1200);
    g.tables = await ev(`return document.querySelectorAll('${act} .cm-content table').length;`);
    await ev(`editor().focus(); editor().setCursor(4, ${pad.length + 3}); return true;`); await sleep(500);
    g.tablesWithTheCaretInside = await ev(`return document.querySelectorAll('${act} .cm-content table').length;`);
    const all = await checks(); g.offered = Object.keys(all).filter((id) => all[id] === true).map((id) => id.replace('editor:table-', ''));
    g.ran = await ev(`return app.commands.executeCommandById('editor:table-row-after');`); await sleep(500);
    const v = await value(); g.after = v === text ? 'unchanged' : v;
    await p.open('T.md', 'preview'); await sleep(900);
    g.readingTables = await ev(`return document.querySelectorAll('${act} .markdown-reading-view table').length;`);
  }
});

await p.step('l07', async (o) => {
  // A footnote's number in a cell: its menu's rows whole, and what Delete footnote and reference writes.
  const FOOT = 'Start.\n\n| a | b |\n| - | - |\n| note[^1] and [^2] | plain |\n\n[^1]: The footnote.\n[^2]: Second.\n\nEnd.\n';
  // The middle of character `n` of the cell's drawn text.
  const glyph = (n) => ev(`const e = ${cell(1, 1)}; const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let t, at = ${n}; while ((t = w.nextNode())) { if (at < t.textContent.length) break; at -= t.textContent.length; } if (!t) return null; const r = document.createRange(); r.setStart(t, at); r.setEnd(t, at + 1); const q = r.getBoundingClientRect(); return { x: q.x + q.width / 2, y: q.y + q.height / 2, text: e.innerText, char: t.textContent[at] };`);
  for (const [name, n] of [['first number', 4], ['second number', 10], ['words', 1]]) {
    await fresh('T.md', FOOT); await sleep(900);
    const g = await glyph(n); const r = o[name] = { glyph: g };
    if (!g) continue;
    await c.clickAt(g.x, g.y, { button: 'right' }); await sleep(600);
    r.menu = await ev(`return menus()[0] || null;`);
    r.caret = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch + (k.selection ? ' sel ' + k.selection : '');`);
    r.focus = await ev(`const a = document.activeElement; return a ? a.tagName + '.' + cls(a).slice(0, 40) : null;`);
    r.picked = await p.pickMenu('Delete footnote and reference'); await sleep(500);
    const v = await value(); r.after = v === FOOT ? 'unchanged' : v;
    r.caretAfter = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch;`);
    await sleep(2600); r.disk = p.read('T.md') === v ? 'the same bytes' : p.read('T.md');
    r.undone = (await undo()) === FOOT ? 'the note as it was' : await value();
    await close();
  }
  // The cell's field open (a click beside the words), then a right click on the reference as the field writes it,
  // and on the field's plain words.
  const inField = (find) => ev(`const a = document.activeElement; if (!a || !a.closest('td, th')) return null; const w = document.createTreeWalker(a, NodeFilter.SHOW_TEXT); let t; while ((t = w.nextNode())) { const i = t.textContent.indexOf(${JSON.stringify(find)}); if (i < 0) continue; const r = document.createRange(); r.setStart(t, i); r.setEnd(t, i + 1); const q = r.getBoundingClientRect(); return { x: q.x + q.width / 2, y: q.y + q.height / 2, html: a.innerHTML.slice(0, 700) }; } return { none: a.innerHTML.slice(0, 700) };`);
  for (const [name, find] of [['open field, the reference', '1'], ['open field, the words', 'ot']]) {
    await fresh('T.md', FOOT); await sleep(900);
    const b = await spot(cell(1, 1), 0.97); await c.clickAt(b.x, b.y); await sleep(500);
    const g = await inField(find); const r = o[name] = { at: g };
    if (!g || g.none) continue;
    await c.clickAt(g.x, g.y, { button: 'right' }); await sleep(600);
    r.menu = ((await ev(`return menus()[0] || null;`)) || []).map((x) => x === '---' ? x : x.title + (x.disabled ? ' (disabled)' : '') + ' [' + x.section + ' ' + x.icon + ']');
    r.caret = await ev(`const k = caret(); return k.from.line + ':' + k.from.ch + (k.selection ? ' sel ' + k.selection : '');`);
    r.picked = await p.pickMenu('Delete footnote and reference'); await sleep(500);
    const v = await value(); r.after = v === FOOT ? 'unchanged' : v;
    r.undone = (await undo()) === FOOT ? 'the note as it was' : await value();
    await close();
  }
  // The same number in a paragraph, for the rows it has there.
  const PARA = 'Start.\n\nWords note[^1] and more.\n\n[^1]: The footnote.\n\nEnd.\n';
  await fresh('T.md', PARA); await sleep(600);
  const b = await spot(`document.querySelector('${act} .cm-content .cm-line sup, ${act} .cm-content .cm-line .cm-footref')`);
  if (b) {
    await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(600);
    o.paragraph = { menu: ((await ev(`return menus()[0] || null;`)) || []).map((x) => x.title || x) };
    o.paragraph.picked = await p.pickMenu('Delete footnote and reference'); await sleep(500);
    const v = await value(); o.paragraph.after = v === PARA ? 'unchanged' : v; await close();
  } else o.paragraph = 'no element';
});

await p.end();
