// Bases leftovers of 2026-12-24: what a cell holds when it is left with text
// typed, a list cell's keys, a filter row with many pills, the group list's
// Hide all and the Add summary page's menu.
//
//   s01  text, number, list and an empty list cell: `new` (or `7`) typed, then
//        Escape once and twice, Enter, Tab, or a click outside; after each
//        press the focus, the suggestion lists and the note's bytes
//   s02  a list cell: a comma typed, a comma and Enter, Backspace twice, an x clicked
//   s03  a suggestion clicked in a list and in a text cell: is the cell still open?
//   s04  the filter panel over a row of seven values, two of them long: the
//        pills' rects, the row's and the panel's
//   s05  the group panel: Manual picked, one value ticked, then Hide
//        all, Show all and Hide all clicked; the panel's rows, the groups drawn and the
//        `.base` after each
//   s07  the same cells opened from the table's cursor, by Enter and by typing (the 2026-11-01
//        run's case): what is selected, and Escape once, twice, and Enter
//   s06  the Add summary page's header menu (its rows and icons), and each row clicked
//
// Shots go to <results>-shots/. Phases: fixtures | run
import fs from 'node:fs';
import { probe, sleep } from './probe-lib.mjs';

const NOTES = {
  'cells/Alpha.md': '---\nstatus: todo\nprice: 1.5\nitems:\n  - red\n  - green\n---\nAlpha body.\n',
  'cells/Bravo.md': '---\nstatus: doing\nprice: 2\nitems:\n  - blue\n---\nBravo body.\n',
  'cells/Charlie.md': '---\nstatus: done\nprice: 30\nitems: []\n---\nCharlie body.\n',
  'cells/Delta.md': 'Delta has no frontmatter.\n',
};
const HEAD = 'filters:\n  and:\n    - file.inFolder("cells")\n';
const VIEW = 'views:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n      - price\n      - items\n    sort:\n      - property: file.name\n        direction: ASC\n';
const BASES = {
  'Cells.base': HEAD + VIEW,
  'Pills.base': 'filters:\n  and:\n    - items.containsAny("red", "green", "blue", "a rather long value one", "a rather long value two", "ochre", "violet")\n' + VIEW,
  'Grouped.base': HEAD + VIEW.replace('    order:', '    groupBy:\n      property: status\n      direction: ASC\n    order:'),
  'Summary.base': HEAD + VIEW + '    summaries:\n      price: Sum\n',
};
const p = await probe('bases-cell-escape', { files: { ...NOTES, ...BASES }, config: { 'types.json': { types: { status: 'text', price: 'number', items: 'multitext' } } } });
const { c, ev } = p;
const SHOTS = process.env.RESULTS.replace(/\.json$/, '-shots'); fs.mkdirSync(SHOTS, { recursive: true });
const shot = (n) => p.shot(`${SHOTS}/${n}.png`);
const TABLE = '.workspace-leaf.mod-active';
const openBase = async (f) => {
  // The table goes first: a cell still open writes itself as its view closes, over the reseeded note.
  await c.pressKey('Escape'); await sleep(150); await c.pressKey('Escape'); await sleep(150);
  await ev(`app.workspace.detachLeavesOfType('bases'); return true;`); await sleep(500);
  for (const [n, t] of Object.entries(NOTES)) await p.reseed(n, t);
  p.write(f, BASES[f]); await sleep(900);
  await ev(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(f)})); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(1500);
};
const td = (row, prop) => ev(`const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r && r.querySelector('.bases-td[data-property="note.${prop}"]'); return e && box(e);`);
const openCell = async (row, prop) => { const b = await td(row, prop); if (!b) throw new Error('no cell'); await c.clickAt(b.x + b.w - 5, b.y + b.h / 2); await sleep(450); };
const cell = (row, prop) => ev(`
  const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r.querySelector('.bases-td[data-property="note.${prop}"]'); const a = document.activeElement;
  const at = (app.workspace.activeLeaf.view.controller || {}).view; const k = at && at.activeCell;
  return { cursor: k ? [k.row, k.column] : null, text: txt(e), pills: Array.from(e.querySelectorAll('.multi-select-pill')).map(txt), input: Array.from(e.querySelectorAll('input, [contenteditable="true"]')).map((i) => i.value ?? txt(i)), focusInCell: e.contains(a), focus: a.tagName + '.' + cls(a).slice(0, 90), suggestions: Array.from(document.querySelectorAll('.suggestion-container .suggestion-item')).map(txt) };`);
const FILE = ['cells/Alpha.md', 'cells/Bravo.md', 'cells/Charlie.md', 'cells/Delta.md'];
const bytes = (row) => p.read(FILE[row]);
const same = (row) => (bytes(row) === NOTES[FILE[row]] ? 'unchanged' : bytes(row));

const LEAVE = { escape: ['Escape'], escapeTwice: ['Escape', 'Escape'], escapeThrice: ['Escape', 'Escape', 'Escape'], enter: ['Enter'], enterTwice: ['Enter', 'Enter'], tab: ['Tab'], shiftTab: ['Shift+Tab'], clickOutside: ['click'] };
const press = async (k) => {
  if (k === 'click') { const b = await ev(`return box(document.querySelector('${TABLE} .bases-table-container'));`); await c.clickAt(b.x + b.w - 30, b.y + b.h - 30); } else if (k === 'Shift+Tab') await c.pressKey('Tab', { shift: true }); else await c.pressKey(k);
  await sleep(350);
};
const TARGETS = { text: [0, 'status', 'new'], textMatching: [0, 'status', 'do'], number: [0, 'price', '7'], list: [0, 'items', 'new'], listMatching: [0, 'items', 'bl'], listEmpty: [2, 'items', 'new'], textNoFrontmatter: [3, 'status', 'new'] };
for (const [name, [row, prop, typed]] of Object.entries(TARGETS)) await p.step(`s01-${name}`, async (o) => {
  for (const [way, keys] of Object.entries(LEAVE)) {
    if (/Matching|NoFront/.test(name) && !/^(escapeTwice|enter|tab)$/.test(way)) continue;
    await openBase('Cells.base'); const r = o[way] = { typed };
    await openCell(row, prop); r.opened = await cell(row, prop);
    await c.typeText(typed); await sleep(400); r.afterTyping = await cell(row, prop); r.bytesWhileTyping = same(row);
    r.presses = [];
    for (const k of keys) { await press(k); r.presses.push({ key: k, ...(await cell(row, prop)) }); }
    await sleep(2300); r.note = same(row); r.shown = await cell(row, prop);
  }
});
await p.step('s02', async (o) => {
  const cases = { comma: ['x', ','], commaMore: ['x', ',', 'y'], commaEnter: ['x', ',', 'y', 'Enter'], commaSpaceEnter: ['x', ',', ' ', 'y', 'Enter'], commaAlone: [','], commaAloneEnter: [',', 'Enter'], tabEmpty: ['Tab'], backspaceOnce: ['Backspace'], backspaceTwice: ['Backspace', 'Backspace'], twoItems: ['x', 'Enter', 'y', 'Enter'] };
  for (const [name, keys] of Object.entries(cases)) {
    await openBase('Cells.base'); await openCell(0, 'items'); const r = o[name] = { keys: [] };
    for (const k of keys) { if (k.length > 1) await c.pressKey(k); else await c.typeChar(k); await sleep(400); r.keys.push({ key: k, ...(await cell(0, 'items')), note: same(0) }); }
    await sleep(2300); r.note = same(0);
  }
  await openBase('Cells.base'); await openCell(0, 'items'); const r = o.removeButton = {};
  const x = await ev(`const e = document.querySelector('${TABLE} .bases-tr:nth-child(1) .multi-select-pill-remove-button, ${TABLE} .bases-td .multi-select-pill-remove-button'); return e && box(e);`);
  r.button = x; if (x) { await c.clickAt(x.x + x.w / 2, x.y + x.h / 2); await sleep(500); r.after = await cell(0, 'items'); await sleep(2300); r.note = same(0); }
});
await p.step('s03', async (o) => {
  for (const [name, row, prop, typed] of [['list', 0, 'items', ''], ['listTyped', 0, 'items', 'bl'], ['text', 0, 'status', 'do']]) {
    await openBase('Cells.base'); await openCell(row, prop); if (name === 'text') { await c.pressKey('a', { ctrl: true }); await sleep(100); } if (typed) await c.typeText(typed); await sleep(400);
    const r = o[name] = { before: await cell(row, prop) };
    const s = await ev(`const e = document.querySelector('.suggestion-container .suggestion-item'); return e && { ...box(e), text: txt(e) };`); r.clicked = s;
    if (!s) continue;
    await c.clickAt(s.x + s.w / 2, s.y + s.h / 2); await sleep(500); r.after = await cell(row, prop); await sleep(2300); r.note = same(row);
    await c.typeText('q'); await sleep(400); r.typedAfter = await cell(row, prop);
  }
});
await p.step('s07', async (o) => {
  const selection = () => ev(`const a = document.activeElement; return a.selectionStart != null ? [a.selectionStart, a.selectionEnd] : String(getSelection());`);
  const to = async (n) => { await openCell(0, 'status'); for (let i = 0; i < 2; i++) { await c.pressKey('Escape'); await sleep(200); } for (let i = 0; i < n; i++) { await c.pressKey('ArrowRight'); await sleep(120); } };
  for (const [col, prop, typed] of [[0, 'status', 'do'], [1, 'price', '7'], [2, 'items', '7']]) for (const how of ['enter', 'type']) for (const leave of ['Escape', 'Escape Escape', 'Enter']) {
    await openBase('Cells.base'); await to(col); const r = o[`${prop}-${how}-${leave}`] = {};
    if (how === 'enter') { await c.pressKey('Enter'); await sleep(400); r.opened = { ...(await cell(0, prop)), selection: await selection() }; if (prop === 'status') { await c.pressKey('a', { ctrl: true }); await sleep(100); } }
    // The first character as a full key press (code and key code), typeText's events having opened nothing.
    if (how === 'type') { await c.pressKey(typed[0]); await sleep(400); r.afterFirstKey = { ...(await cell(0, prop)), selection: await selection() }; }
    if (how === 'enter' || typed.length > 1) await c.typeText(how === 'enter' ? typed : typed.slice(1)); await sleep(450); r.typed = await cell(0, prop); r.presses = [];
    for (const k of leave.split(' ')) { await press(k); r.presses.push({ key: k, ...(await cell(0, prop)) }); }
    await sleep(2300); r.note = same(0);
  }
});
const base = (f) => p.read(f);
const panel = async (cl) => { await c.clickElement(`${TABLE} .${cl}`); await sleep(900); return ev(`return !!document.querySelector('.menu.bases-toolbar-menu');`); };
const clickText = async (sel, text) => { const b = await ev(`const e = Array.from(document.querySelectorAll(${JSON.stringify(sel)})).filter(shown).find((x) => txt(x) === ${JSON.stringify(text)}); return e && box(e);`); if (!b) return false; await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); await sleep(700); return true; };
await p.step('s04', async (o) => {
  await openBase('Pills.base'); o.opened = await panel('bases-toolbar-filter-menu');
  // The filters of the whole base sit folded under the view's own.
  o.rowsAtOnce = await ev(`return Array.from(document.querySelectorAll('.menu .filter-row')).filter(shown).length;`);
  // The base's own filters ("All views") are a folded section under the view's.
  for (let i = 0; i < 4; i++) { const h = await ev(`const e = document.querySelector('.menu .bases-toolbar-section-header.is-collapsed'); return e && box(e);`); if (!h) break; await c.clickAt(h.x + 12, h.y + h.h / 2); await sleep(500); }
  o.row = await ev(`const r = Array.from(document.querySelectorAll('.menu .filter-row')).find((x) => x.querySelector('.multi-select-pill')); if (!r) return null; const m = r.querySelector('.multi-select-container') || r.querySelector('.filter-rhs-container'); const s = getComputedStyle(m); return { menu: box(document.querySelector('.menu')), row: box(r), container: { cls: cls(m), ...box(m), wrap: s.flexWrap, overflow: s.overflow, maxHeight: s.maxHeight }, pills: Array.from(r.querySelectorAll('.multi-select-pill')).map((x) => ({ text: txt(x), ...box(x) })), input: box(r.querySelector('.multi-select-input')) };`);
  await shot('filter-pills'); o.base = base('Pills.base') === BASES['Pills.base'] ? 'unchanged' : base('Pills.base');
});
const groupList = () => ev(`const s = document.querySelector('.menu .bases-group-list-container'); return { list: s && shown(s) ? { items: Array.from(s.querySelectorAll('.bases-toolbar-menu-item, .suggestion-item')).map((e) => ({ text: txt(e), checked: (e.querySelector('input[type=checkbox]') || {}).checked ?? null, cls: cls(e) })), actions: Array.from(s.querySelectorAll('.bases-toolbar-menu-action, .text-icon-button')).map((e) => ({ text: txt(e), icon: lucide(e), cls: cls(e) })) } : null, menuText: txt(document.querySelector('.menu')), headings: Array.from(document.querySelectorAll('${TABLE} .bases-group-heading')).map(txt), rows: Array.from(document.querySelectorAll('${TABLE} .bases-tbody .bases-tr, ${TABLE} .bases-tr')).length };`);
await p.step('s05', async (o) => {
  await openBase('Grouped.base'); o.opened = await panel('bases-toolbar-group-menu'); o.start = await groupList();
  await c.clickElement('.menu .bases-groupby-container .bases-sort-direction'); await sleep(700);
  o.directions = await ev(`return Array.from(document.querySelectorAll('.suggestion-container .suggestion-item')).map(txt);`);
  o.pickedManual = await clickText('.suggestion-container .suggestion-item', 'Manual'); await sleep(2500);
  o.manual = await groupList(); o.manualBase = base('Grouped.base'); await shot('group-manual');
  o.tick = await ev(`const s = document.querySelector('.menu .bases-group-list-container'); const e = s && s.querySelector('input[type=checkbox]'); return e && box(e);`);
  if (o.tick) { await c.clickAt(o.tick.x + o.tick.w / 2, o.tick.y + o.tick.h / 2); await sleep(2700); o.ticked = await groupList(); o.tickedBase = base('Grouped.base'); }
  o.actions = [];
  for (const label of ['Hide all', 'Show all', 'Hide all']) { const r = { label, clicked: await clickText('.menu .bases-group-list-container .suggestion-item', label) }; await sleep(2700); Object.assign(r, await groupList()); r.base = base('Grouped.base'); o.actions.push(r); await shot(`group-${label.toLowerCase().replace(' ', '-')}-${o.actions.length}`); }
  await c.pressKey('Escape'); await sleep(300); await c.pressKey('Escape'); await sleep(400);
  await ev(`app.workspace.detachLeavesOfType('bases'); await new Promise((r) => setTimeout(r, 500)); const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Grouped.base')); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(1500);
  o.reopened = await groupList(); await panel('bases-toolbar-group-menu'); o.reopenedPanel = await groupList(); await shot('group-reopened');
  // A value ticked again from nothing.
  const t = await ev(`const s = document.querySelector('.menu .bases-group-list-container'); const e = s && s.querySelector('input[type=checkbox]'); return e && box(e);`);
  if (t) { await c.clickAt(t.x + t.w / 2, t.y + t.h / 2); await sleep(2700); o.tickedAgain = { ...(await groupList()), base: base('Grouped.base') }; }
});
await p.step('s06', async (o) => {
  const page = async () => {
    await openBase('Summary.base');
    const f = await ev(`const r = document.querySelector('${TABLE} .bases-table-footer'); const e = r && r.querySelector('.bases-td[data-property="note.price"]') || (r && r.querySelectorAll('.bases-td')[2]); return e && box(e);`);
    if (!f) throw new Error('no footer cell'); await c.clickAt(f.x + f.w / 2, f.y + f.h / 2); await sleep(900);
    if (!await clickText('.menu .suggestion-item', 'Add summary')) throw new Error('no Add summary');
    return ev(`const m = Array.from(document.querySelectorAll('.menu')).pop(); return { text: txt(m), icons: Array.from(m.querySelectorAll('.clickable-icon')).filter(shown).map((e) => ({ icon: lucide(e), aria: e.getAttribute('aria-label'), ...box(e) })) };`);
  };
  const more = async () => { const b = await ev(`const e = Array.from(document.querySelectorAll('.menu .clickable-icon')).filter(shown).find((x) => /more-vertical|ellipsis/.test(lucide(x) || '')); return e && box(e);`); if (!b) return null; await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); await sleep(600); return ev(`return menus().pop();`); };
  o.untouched = { page: await page(), menu: await more() }; await shot('summary-menu');
  // Again once the summary exists: a name and a formula typed.
  const fill = async () => {
    const i = await ev(`const e = Array.from(document.querySelectorAll('.menu input')).filter(shown)[0]; return e && box(e);`); await c.clickAt(i.x + i.w / 2, i.y + i.h / 2); await c.pressKey('a', { ctrl: true }); await c.typeText('Doubled');
    const f = await ev(`const e = Array.from(document.querySelectorAll('.menu .cm-content, .menu [contenteditable="true"]')).filter(shown).pop(); return e && box(e);`); await c.clickAt(f.x + f.w / 2, f.y + f.h / 2); await sleep(200); await c.typeText('values.length'); await sleep(2700);
  };
  await page(); await fill(); o.filled = { base: base('Summary.base'), menu: await more() }; await shot('summary-menu-filled');
  o.rows = {};
  for (const r of (o.filled.menu || []).filter((x) => x.title)) {
    await page(); await fill(); await more(); const e = o.rows[r.title] = { clicked: await p.pickMenu(r.title) }; await sleep(2700);
    e.base = base('Summary.base'); e.ui = await ev(`return { menus: Array.from(document.querySelectorAll('.menu')).map((m) => txt(m).slice(0, 200)), modals: modals(), footer: txt(document.querySelector('${TABLE} .bases-table-footer')) };`);
    for (let i = 0; i < 3; i++) { await c.pressKey('Escape'); await sleep(200); }
  }
});
await p.end();
