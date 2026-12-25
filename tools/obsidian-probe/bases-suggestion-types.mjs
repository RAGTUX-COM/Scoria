// A Bases cell of a property `types.json` does not name, whose values in the
// other notes are numbers, dates, checkboxes or a mix: what the cell is (its
// input, the suggestions under it), and what a suggestion taken there, or
// the same text typed, writes into the note (2026-12-25).
//
//   t00    what Obsidian takes each property for (`metadataTypeManager`), the
//          table's cells as drawn, and `types.json` on disk
//   t01-*  per property and row: the cell opened, then one of
//            downEnter   ArrowDown, Enter
//            click       a click on the first suggestion
//            typed       the value typed in full, Enter
//            typedPart   its first character typed, then Enter (the
//                        highlighted suggestion, if one is)
//          with the suggestions before the keys, the note's bytes and
//          `types.json` afterwards
//   t02-*  the same for a property `types.json` names as text (`kind`, in a
//          folder and a base of its own, run on a second launch whose vault
//          had that `types.json`): whether a number, a date or a checkbox
//          another note holds under it is among the suggestions
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const NOTES = {
  'cells/Alpha.md': '---\nnum: 3\nmix: abc\nday: 2026-12-25\nflag: true\nquoted: "3"\nwhen: 2026-12-25T10:30:00\n---\nAlpha body.\n',
  'cells/Bravo.md': '---\nnum: 7\nmix: 3\nday: 2026-01-02\nflag: false\nquoted: "7"\nwhen: 2026-01-02T08:00:00\n---\nBravo body.\n',
  'cells/Charlie.md': '---\nother: x\n---\nCharlie body.\n',
  'cells/Delta.md': 'Delta has no frontmatter.\n',
  'cells/Echo.md': '---\nnum: 30\nmix: true\nday: 2026-03-04\nflag: true\nquoted: plain\nwhen: 2026-03-04T12:00:00\n---\nEcho body.\n',
};
const PROPS = ['num', 'mix', 'day', 'flag', 'quoted', 'when'];
const BASE = 'filters:\n  and:\n    - file.inFolder("cells")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n' + PROPS.map((k) => `      - ${k}\n`).join('') + '    sort:\n      - property: file.name\n        direction: ASC\n';
// `kind` is text by `types.json`; the notes hold a number, a text, a date, a checkbox and a quoted number under it.
const TYPED = {
  'typed/Alpha.md': '---\nkind: 3\n---\nAlpha body.\n',
  'typed/Bravo.md': '---\nkind: abc\n---\nBravo body.\n',
  'typed/Charlie.md': '---\nother: x\n---\nCharlie body.\n',
  'typed/Echo.md': '---\nkind: 2026-12-25\n---\nEcho body.\n',
  'typed/Foxtrot.md': '---\nkind: true\n---\nFoxtrot body.\n',
  'typed/Golf.md': '---\nkind: "5"\n---\nGolf body.\n',
};
const TYPED_BASE = 'filters:\n  and:\n    - file.inFolder("typed")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - kind\n    sort:\n      - property: file.name\n        direction: ASC\n';
const CORE = { 'file-explorer': true, 'command-palette': true, switcher: true, bases: true, properties: true };
const p = await probe('bases-suggestion-types', { files: { ...NOTES, 'Cells.base': BASE, ...TYPED, 'Typed.base': TYPED_BASE }, config: { 'core-plugins.json': CORE, 'types.json': { types: { kind: 'text' } } } });
const { c, ev } = p;
const TABLE = '.workspace-leaf.mod-active';
const FILE = ['cells/Alpha.md', 'cells/Bravo.md', 'cells/Charlie.md', 'cells/Delta.md', 'cells/Echo.md'];
const types = () => p.read('.obsidian/types.json');

const openBase = async () => {
  await c.pressKey('Escape'); await sleep(150); await c.pressKey('Escape'); await sleep(150);
  await ev(`app.workspace.detachLeavesOfType('bases'); return true;`); await sleep(500);
  for (const [n, t] of Object.entries(NOTES)) await p.reseed(n, t);
  await sleep(700);
  await ev(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Cells.base')); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(1500);
};
const td = (row, prop) => ev(`const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r && r.querySelector('.bases-td[data-property="note.${prop}"]'); return e && box(e);`);
const openCell = async (row, prop) => { const b = await td(row, prop); if (!b) throw new Error('no cell'); await c.clickAt(b.x + b.w - 5, b.y + b.h / 2); await sleep(450); };
const cell = (row, prop) => ev(`
  const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r.querySelector('.bases-td[data-property="note.${prop}"]'); const a = document.activeElement;
  return { text: txt(e), focusInCell: e.contains(a), focus: a.tagName + '.' + cls(a).slice(0, 70), inputType: a.tagName === 'INPUT' ? a.type : null, value: a.value ?? txt(a),
    widget: Array.from(e.querySelectorAll('[class*="metadata-input"], input, .multi-select-container, .metadata-link')).map((x) => x.tagName + '.' + cls(x).slice(0, 60) + (x.type ? ':' + x.type : '')),
    suggestions: Array.from(document.querySelectorAll('.suggestion-container .suggestion-item')).map((i) => (i.classList.contains('is-selected') ? '> ' : '') + txt(i)) };`);
const same = (row) => (p.read(FILE[row]) === NOTES[FILE[row]] ? 'unchanged' : p.read(FILE[row]));

await p.step('t00', async (o) => {
  await openBase();
  o.typesJson = types();
  o.taken = await ev(`const m = app.metadataTypeManager; const out = {}; for (const k of ${JSON.stringify(PROPS)}) { const i = m.getPropertyInfo ? m.getPropertyInfo(k) : null; out[k] = { info: i ? { name: i.name, type: i.widget || i.type, occurrences: i.occurrences ?? i.count } : null, assigned: m.getAssignedWidget ? m.getAssignedWidget(k) : undefined, typeInfo: m.getTypeInfo ? (() => { try { const t = m.getTypeInfo(k); return t && { expected: t.expected && t.expected.type, inferred: t.inferred && t.inferred.type }; } catch (e) { return String(e); } })() : undefined }; } return out;`);
  o.cells = {};
  for (let row = 0; row < FILE.length; row++) for (const k of PROPS) o.cells[`${FILE[row]} ${k}`] = await ev(`const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r.querySelector('.bases-td[data-property="note.${k}"]'); return { text: txt(e), widget: Array.from(e.querySelectorAll('[class*="metadata-input"], input, .multi-select-container')).map((x) => x.tagName + '.' + cls(x).slice(0, 60) + (x.type ? ':' + x.type : '')) };`);
});

// [property, row, the value a person would type]
const TARGETS = {
  numEmpty: ['num', 2, '3'], numNoFrontmatter: ['num', 3, '3'], numOverNumber: ['num', 1, '3'],
  mixEmpty: ['mix', 2, '3'], mixOverText: ['mix', 0, '3'], mixOverNumber: ['mix', 1, 'abc'], mixTrue: ['mix', 2, 'true'],
  dayEmpty: ['day', 2, '2026-12-25'], whenEmpty: ['when', 2, '2026-12-25T10:30:00'],
  flagEmpty: ['flag', 2, 'true'],
  quotedEmpty: ['quoted', 2, '3'], quotedOverText: ['quoted', 4, '3'],
};
const WAYS = {
  downEnter: async () => { await c.pressKey('ArrowDown'); await sleep(250); await c.pressKey('Enter'); },
  click: async (o) => { const s = await ev(`const e = document.querySelector('.suggestion-container .suggestion-item'); return e && { ...box(e), text: txt(e) };`); o.clicked = s && s.text; if (s) await c.clickAt(s.x + s.w / 2, s.y + s.h / 2); },
  typed: async (o, value) => { await c.pressKey('a', { ctrl: true }); await sleep(100); await c.typeText(value); await sleep(450); o.afterTyping = true; await c.pressKey('Enter'); },
  typedPart: async (o, value) => { await c.pressKey('a', { ctrl: true }); await sleep(100); await c.typeText(value.slice(0, 1)); await sleep(450); o.afterTyping = true; await c.pressKey('Enter'); },
};
for (const [name, [prop, row, value]] of Object.entries(TARGETS)) for (const [way, act] of Object.entries(WAYS)) await p.step(`t01-${name}-${way}`, async (o) => {
  await openBase(); o.property = prop; o.file = FILE[row]; o.value = value;
  await openCell(row, prop); o.opened = await cell(row, prop);
  const marks = {}; const before = types();
  if (way.startsWith('typed')) {
    await c.pressKey('a', { ctrl: true }); await sleep(100); await c.typeText(way === 'typed' ? value : value.slice(0, 1)); await sleep(450);
    o.typedState = await cell(row, prop); await c.pressKey('Enter');
  } else await act(marks, value);
  Object.assign(o, marks);
  await sleep(500); o.after = await cell(row, prop);
  await sleep(2300); o.note = same(row); o.shown = (await cell(row, prop)).text;
  o.typesJson = types() === before ? 'unchanged' : types();
});
// ----- a property `types.json` names as text ----------------------------------
const TFILE = Object.keys(TYPED);
const openTyped = async () => {
  await c.pressKey('Escape'); await sleep(150); await c.pressKey('Escape'); await sleep(150);
  await ev(`app.workspace.detachLeavesOfType('bases'); return true;`); await sleep(500);
  for (const [n, t] of Object.entries(TYPED)) await p.reseed(n, t);
  await sleep(700);
  await ev(`const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Typed.base')); app.workspace.setActiveLeaf(l, { focus: true }); return true;`); await sleep(1500);
};
const tsame = (row) => (p.read(TFILE[row]) === TYPED[TFILE[row]] ? 'unchanged' : p.read(TFILE[row]));
await p.step('t02-cells', async (o) => {
  await openTyped(); o.typesJson = types(); o.cells = {};
  for (let row = 0; row < TFILE.length; row++) o.cells[TFILE[row]] = await ev(`const r = document.querySelectorAll('${TABLE} .bases-tr')[${row + 1}]; const e = r.querySelector('.bases-td[data-property="note.kind"]'); return { text: txt(e), widget: Array.from(e.querySelectorAll('[class*="metadata-input"], input, .multi-select-container')).map((x) => x.tagName + '.' + cls(x).slice(0, 60) + (x.type ? ':' + x.type : '')) };`);
});
// [row, keys or text typed, then Enter]
const T2 = { emptyOpen: [2, []], emptyDownEnter: [2, ['ArrowDown', 'Enter']], emptyType3: [2, ['3', 'Enter']], emptyTypeTrue: [2, ['t', 'r', 'u', 'e', 'Enter']], emptyType2: [2, ['2', 'Enter']], overNumberOpen: [0, []], overNumberEnter: [0, ['Enter']], overDateOpen: [3, []], overCheckboxOpen: [4, []] };
for (const [name, [row, keys]] of Object.entries(T2)) await p.step(`t02-${name}`, async (o) => {
  await openTyped(); o.file = TFILE[row];
  await openCell(row, 'kind'); o.opened = await cell(row, 'kind'); o.keys = [];
  for (const k of keys) { if (k.length > 1) await c.pressKey(k); else await c.typeChar(k); await sleep(400); o.keys.push({ key: k, ...(await cell(row, 'kind')) }); }
  await sleep(2300); o.note = tsame(row); o.shown = (await cell(row, 'kind')).text; o.typesJson = types();
});
await p.end();
