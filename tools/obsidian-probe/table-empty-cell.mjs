// Typing into an empty table cell in Live Preview (2026-12-24): the exact
// bytes, for cells written padded, unpadded, with one space, with a wide
// column and with an alignment.
//
//   s01  a real click on the empty cell: the note at once and once saved, the
//        caret's line and column, then `x`, `y`, a space, `z` typed one at a time with the
//        line read after each, then the bytes on disk
//   s02  the same entered with Tab from the cell before
//   s03  everything typed deleted again with Backspace
//   s04  a cell with text, clicked and typed in at its end
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const TABLES = {
  padded: '| A   | B   |\n| --- | --- |\n| 1   |     |\n',
  oneSpace: '| A | B |\n| --- | --- |\n| 1 | |\n',
  unpadded: '|A|B|\n|---|---|\n|1||\n',
  wide: '| A    | Bigger head |\n| ---- | ----------- |\n| 1    |             |\n',
  right: '| A   |   B |\n| --- | --: |\n| 1   |     |\n',
  centre: '| A   |  B  |\n| --- | :-: |\n| 1   |     |\n',
  noOuter: 'A | B\n--- | ---\n1 | \n',
  allEmpty: '|     |     |\n| --- | --- |\n|     |     |\n',
};
const wrap = (t) => `Above.\n\n${t}\nBelow.\n`;
const p = await probe('table-empty-cell', { files: { 'T.md': wrap(TABLES.padded) }, config: { 'app.json': { livePreview: true } } });
const { c, ev } = p;
const seed = async (t) => { await ev(`const l = app.workspace.activeLeaf; await l.setViewState({ type: 'empty', state: {} }); return true;`); p.write('T.md', wrap(t)); await sleep(700); await p.open('T.md'); await ev(`editor().setCursor({ line: 0, ch: 0 }); editor().focus(); return true;`); await sleep(500); };
// The last body row's second cell (or its first) as drawn.
const cell = (col) => ev(`const rows = document.querySelectorAll('.cm-content table.table-editor tr'); const r = rows[rows.length - 1]; return r ? box(r.children[${col}]) : null;`);
const now = () => ev(`const e = editor(); return { caret: e.getCursor(), row: e.getLine(4), text: e.getValue(), focus: focus() };`);
const click = async (col) => { const b = await cell(col); if (!b) throw new Error('no cell'); await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); await sleep(500); };
const type = async (r, keys) => { r.keys = []; for (const k of keys) { if (k.length > 1) await c.pressKey(k); else await c.typeChar(k); await sleep(200); const s = await now(); r.keys.push({ key: k, row: s.row, caret: s.caret }); } };

await p.step('s01', async (o) => {
  for (const [name, t] of Object.entries(TABLES)) {
    await seed(t); const r = o[name] = { before: t };
    await click(1); r.clicked = await now(); await sleep(2300); r.diskAfterClick = p.read('T.md');
    await type(r, ['x', 'y', ' ', 'z']); await sleep(2500); r.disk = p.read('T.md');
    await c.pressKey('ArrowDown'); await sleep(2500); r.diskAfterLeaving = p.read('T.md');
  }
});
await p.step('s02', async (o) => {
  for (const name of ['padded', 'unpadded', 'oneSpace']) {
    await seed(TABLES[name]); const r = o[name] = { before: TABLES[name] };
    await click(0); await c.pressKey('Tab'); await sleep(400); r.tabbed = await now();
    await type(r, ['x', 'y']); await sleep(2500); r.disk = p.read('T.md');
  }
});
await p.step('s03', async (o) => {
  for (const name of ['padded', 'unpadded', 'wide']) {
    await seed(TABLES[name]); const r = o[name] = { before: TABLES[name] };
    await click(1); await type(r, ['x', 'y', 'Backspace', 'Backspace', 'Backspace']); await sleep(2500); r.disk = p.read('T.md');
  }
});
await p.step('s04', async (o) => {
  for (const name of ['padded', 'unpadded', 'wide']) {
    await seed(TABLES[name]); const r = o[name] = { before: TABLES[name] };
    await click(0); await type(r, ['End', '2', '3', '4', '5', '6']); await sleep(2500); r.disk = p.read('T.md');
  }
});
await p.end();
