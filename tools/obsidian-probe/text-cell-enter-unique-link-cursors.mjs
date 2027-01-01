// Two leftovers of 2026-12-25:
//
//   a01  a Bases text cell with its suggestion list up: which row is
//        highlighted (`is-selected`) as the cell opens and after typing, and
//        what Enter, Tab, Shift+Tab, a click outside, Escape then Enter and
//        an arrow then Enter write; a cell with nothing typed (a value that
//        other values begin with, an empty cell); a text nothing matches;
//        capitals
//   b01  Unique note creator's "Add unique internal link" with several
//        cursors and selections: the text, every selection, the files of the
//        vault and the active file after the command, and after each undo
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const NOTES = {
  'cells/Alpha.md': '---\nstatus: todo\nstage: al\n---\nAlpha body.\n',
  'cells/Bravo.md': '---\nstatus: doing\nstage: alpha\n---\nBravo body.\n',
  'cells/Charlie.md': '---\nstatus: done\nstage: alps\n---\nCharlie body.\n',
  'cells/Delta.md': 'Delta has no frontmatter.\n',
};
const BASE = 'filters:\n  and:\n    - file.inFolder("cells")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n      - stage\n    sort:\n      - property: file.name\n        direction: ASC\n';
const LINK = 'one\ntwo\nthree\nfour words here\n';
const CORE = { 'file-explorer': true, 'command-palette': true, switcher: true, bases: true, properties: true, 'zk-prefixer': true };
const p = await probe('text-cell-enter-unique-link-cursors', { files: { ...NOTES, 'Cells.base': BASE, 'Link.md': LINK }, config: { 'types.json': { types: { status: 'text', stage: 'text' } }, 'core-plugins.json': CORE } });
const { c, ev } = p;
const TABLE = '.workspace-leaf.mod-active';
const FILE = ['cells/Alpha.md', 'cells/Bravo.md', 'cells/Charlie.md', 'cells/Delta.md'];

const openBase = async () => {
  await c.pressKey('Escape'); await sleep(150); await c.pressKey('Escape'); await sleep(150);
  await ev(`app.workspace.detachLeavesOfType('bases'); return true;`); await sleep(500);
  for (const [n, t] of Object.entries(NOTES)) await p.reseed(n, t);
  await sleep(600);
  await ev(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Cells.base')); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(1500);
};
const td = (row, prop) => ev(`const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r && r.querySelector('.bases-td[data-property="note.${prop}"]'); return e && box(e);`);
const openCell = async (row, prop) => { const b = await td(row, prop); if (!b) throw new Error('no cell'); await c.clickAt(b.x + b.w - 5, b.y + b.h / 2); await sleep(450); };
const cell = (row, prop) => ev(`
  const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r.querySelector('.bases-td[data-property="note.${prop}"]'); const a = document.activeElement;
  const at = (app.workspace.activeLeaf.view.controller || {}).view; const k = at && at.activeCell;
  return { cursor: k ? [k.row, k.column] : null, text: txt(e), focusInCell: e.contains(a), focus: a.tagName + '.' + cls(a).slice(0, 60),
    suggestions: Array.from(document.querySelectorAll('.suggestion-container .suggestion-item')).map((i) => ({ text: txt(i), selected: i.classList.contains('is-selected') })) };`);
const same = (row) => (p.read(FILE[row]) === NOTES[FILE[row]] ? 'unchanged' : p.read(FILE[row]));
const press = async (k) => {
  if (k === 'click') { const b = await ev(`return box(document.querySelector('${TABLE} .bases-table-container'));`); await c.clickAt(b.x + b.w - 30, b.y + b.h - 30); } else if (k === 'Shift+Tab') await c.pressKey('Tab', { shift: true }); else await c.pressKey(k);
  await sleep(350);
};
// [row, property, select all first, typed, keys]
const CASES = {
  doEnter: [0, 'status', true, 'do', ['Enter']],
  doTab: [0, 'status', true, 'do', ['Tab']],
  doShiftTab: [0, 'status', true, 'do', ['Shift+Tab']],
  doClick: [0, 'status', true, 'do', ['click']],
  doEscapeEnter: [0, 'status', true, 'do', ['Escape', 'Enter']],
  doDownEnter: [0, 'status', true, 'do', ['ArrowDown', 'Enter']],
  doDownTab: [0, 'status', true, 'do', ['ArrowDown', 'Tab']],
  doUpEnter: [0, 'status', true, 'do', ['ArrowUp', 'Enter']],
  capitalsEnter: [0, 'status', true, 'DO', ['Enter']],
  fullEnter: [0, 'status', true, 'doing', ['Enter']],
  noMatchEnter: [0, 'status', true, 'zz', ['Enter']],
  untouchedEnter: [0, 'status', false, '', ['Enter']],
  untouchedPrefixEnter: [0, 'stage', false, '', ['Enter']],
  untouchedPrefixTab: [0, 'stage', false, '', ['Tab']],
  prefixTypedEnter: [1, 'stage', true, 'al', ['Enter']],
  emptyEnter: [3, 'status', false, '', ['Enter']],
  emptyTab: [3, 'status', false, '', ['Tab']],
  emptyDownEnter: [3, 'status', false, '', ['ArrowDown', 'Enter']],
  clearedEnter: [0, 'status', true, 'Backspace', ['Enter']],
};
for (const [name, [row, prop, all, typed, keys]] of Object.entries(CASES)) await p.step(`a01-${name}`, async (o) => {
  await openBase(); await openCell(row, prop); o.opened = await cell(row, prop);
  if (all) { await c.pressKey('a', { ctrl: true }); await sleep(100); }
  if (typed === 'Backspace') await c.pressKey('Backspace'); else if (typed) await c.typeText(typed);
  await sleep(450); o.typed = await cell(row, prop); o.presses = [];
  for (const k of keys) { await press(k); o.presses.push({ key: k, ...(await cell(row, prop)), note: same(row) }); }
  await sleep(2300); o.note = same(row); o.shown = await cell(row, prop);
});

// ----- Add unique internal link over several cursors ------------------------
const at = (line, ch) => ({ line, ch });
const sel = (a, h) => ({ anchor: a, head: h });
// [selections, the main one]
const LINKS = {
  oneCaret: [[sel(at(0, 3), at(0, 3))], 0],
  threeCarets: [[sel(at(0, 3), at(0, 3)), sel(at(1, 3), at(1, 3)), sel(at(2, 5), at(2, 5))], 0],
  threeCaretsMainLast: [[sel(at(0, 3), at(0, 3)), sel(at(1, 3), at(1, 3)), sel(at(2, 5), at(2, 5))], 2],
  twoSelections: [[sel(at(0, 0), at(0, 3)), sel(at(2, 0), at(2, 5))], 0],
  twoSelectionsMainLast: [[sel(at(0, 0), at(0, 3)), sel(at(2, 0), at(2, 5))], 1],
  backwardSelections: [[sel(at(0, 3), at(0, 0)), sel(at(2, 5), at(2, 0))], 0],
  caretAndSelection: [[sel(at(0, 3), at(0, 3)), sel(at(3, 5), at(3, 10))], 0],
  selectionAndCaret: [[sel(at(3, 5), at(3, 10)), sel(at(0, 3), at(0, 3))], 0],
  twoCaretsOneLine: [[sel(at(3, 4), at(3, 4)), sel(at(3, 10), at(3, 10))], 0],
  sameTextTwice: [[sel(at(0, 0), at(0, 1)), sel(at(3, 1), at(3, 2))], 0],
};
const state = () => ev(`const e = editor(); return e ? { value: e.getValue(), selections: e.listSelections(), main: e.getCursor('anchor'), mainHead: e.getCursor('head'), ranges: e.cm.state.selection.ranges.map((r) => [r.anchor, r.head]), mainIndex: e.cm.state.selection.mainIndex, file: app.workspace.getActiveFile() && app.workspace.getActiveFile().path, notices: notices() } : null;`);
for (const [name, [sels, main]] of Object.entries(LINKS)) await p.step(`b01-${name}`, async (o) => {
  await p.reseed('Link.md', LINK); await p.open('Link.md', 'source'); await sleep(300);
  const files = () => Object.keys(p.tree()).sort();
  const before = files();
  await ev(`const e = editor(); e.focus(); e.setSelections(${JSON.stringify(sels)}, ${main}); return true;`); await sleep(200);
  o.before = await state(); o.at = new Date().toString();
  o.ran = await ev(`return app.commands.executeCommandById('insert-unique-link');`); await sleep(1500);
  o.after = await state(); o.filesAdded = files().filter((f) => !before.includes(f)); o.disk = p.read('Link.md');
  o.undo = [];
  for (let i = 0; i < 3; i++) { await ev(`editor().focus(); return true;`); await c.pressKey('z', { ctrl: true }); await sleep(400); const s = await state(); o.undo.push({ value: s.value, ranges: s.ranges }); if (s.value === LINK) break; }
  o.redo = []; await c.pressKey('z', { ctrl: true, shift: true }); await sleep(400); { const s = await state(); o.redo.push({ value: s.value, ranges: s.ranges }); }
});
// A second run in the same minute over three carets: do the names repeat?
await p.step('b02-twice', async (o) => {
  await p.reseed('Link.md', LINK); await p.open('Link.md', 'source'); await sleep(300);
  await ev(`const e = editor(); e.focus(); e.setSelections(${JSON.stringify(LINKS.threeCarets[0])}, 0); return true;`); await sleep(200);
  o.at = new Date().toString();
  await ev(`return app.commands.executeCommandById('insert-unique-link');`); await sleep(900); o.first = await state();
  await ev(`return app.commands.executeCommandById('insert-unique-link');`); await sleep(900); o.second = await state();
  o.files = Object.keys(p.tree()).sort();
});
// With notes already taking the names of this minute and the next.
await p.step('b03-taken', async (o) => {
  const stamp = await ev(`return window.moment().format('YYYYMMDDHHmm');`); const next = await ev(`return window.moment().add(1, 'minute').format('YYYYMMDDHHmm');`);
  await p.reseed(`${stamp}.md`, 'taken\n'); await p.reseed(`${next}.md`, 'taken\n'); await p.reseed(`${stamp} one.md`, 'taken\n'); await sleep(600);
  o.taken = [stamp, next, `${stamp} one`];
  for (const name of ['threeCarets', 'twoSelections']) {
    await p.reseed('Link.md', LINK); await p.open('Link.md', 'source'); await sleep(300);
    await ev(`const e = editor(); e.focus(); e.setSelections(${JSON.stringify(LINKS[name][0])}, 0); return true;`); await sleep(200);
    await ev(`return app.commands.executeCommandById('insert-unique-link');`); await sleep(900); o[name] = { at: new Date().toString(), ...(await state()) };
  }
  o.files = Object.keys(p.tree()).sort();
});
await p.end();
