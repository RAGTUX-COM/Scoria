// Is `AND` an operator in the Search pane (2026-12-24)? The vault has a note
// for every combination of the words `foo`, `bar` and `and`, so the files each
// query finds tell the readings apart: an operator finds the notes with foo
// and bar, a word finds only those that also hold `and`.
//
//   s01  each query typed into the search field with real keys: the files
//        found, the result count's text and the explain panel's text
//   s02  the same with Match case on, for the queries where case could matter
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const FILES = {
  'n1.md': 'foo\n', 'n2.md': 'bar\n', 'n3.md': 'and\n', 'n4.md': 'foo bar\n', 'n5.md': 'foo and\n', 'n6.md': 'bar and\n', 'n7.md': 'foo and bar\n', 'n8.md': 'foo AND bar\n', 'n9.md': 'baz\n', 'n10.md': 'foo baz\n', 'n11.md': 'bar baz\n', 'n12.md': 'nothing of it\n',
  'n13.md': 'foo\n\nbar\n',
};
const QUERIES = [
  'foo', 'bar', 'and', 'AND', 'foo bar', 'foo and bar', 'foo AND bar', 'foo And bar', 'foo "and" bar', 'foo "AND" bar', '"foo AND bar"', 'foo AND', 'AND foo', 'foo AND AND bar',
  'foo OR bar', 'foo AND bar OR baz', 'baz OR foo AND bar', 'foo bar OR baz', '(foo OR baz) AND bar', 'foo AND (bar OR baz)', 'foo (bar OR baz)', '(foo AND bar)', 'foo AND -bar', 'foo -bar', '-(foo AND bar)', '-(foo bar)',
  'line:(foo AND bar)', 'line:(foo bar)', 'content:foo AND content:bar', 'foo OR AND bar', 'foo AND OR bar', 'foo AND "bar"', 'foo AND /ba./', 'foo (', 'fooANDbar', '(foo AND)', 'foo AND )',
];
const p = await probe('search-and', { files: FILES });
const { c, ev } = p;
const FIELD = '.workspace-leaf-content[data-type="search"] .search-input-container input';
const run = async (q) => {
  await c.clickElement(FIELD); await c.pressKey('a', { ctrl: true }); await c.pressKey('Backspace'); await sleep(250);
  await c.typeText(q, 12); await c.pressKey('Enter'); await sleep(900);
  return ev(`
    const v = app.workspace.getLeavesOfType('search')[0].view;
    const files = Array.from(v.dom.resultDomLookup.keys()).map((f) => f.basename).sort((a, b) => +a.slice(1) - +b.slice(1));
    return { typed: document.querySelector(${JSON.stringify(FIELD)}).value, files, count: txt(v.containerEl.querySelector('.search-results-result-count')), info: txt(v.containerEl.querySelector('.search-info-container')), empty: txt(v.containerEl.querySelector('.search-empty-state')) };`);
};
await p.step('s00', async () => {
  await ev(`app.commands.executeCommandById('global-search:open'); return true;`); await sleep(800);
  await ev(`const v = app.workspace.getLeavesOfType('search')[0].view; v.setExplainSearch(true); v.setMatchingCase(false); return true;`);
  return { state: await ev(`return app.workspace.getLeavesOfType('search')[0].getViewState().state;`), files: FILES };
});
await p.step('s01', async (o) => { for (const q of QUERIES) o[q] = await run(q); });
await p.step('s02', async (o) => {
  await ev(`app.workspace.getLeavesOfType('search')[0].view.setMatchingCase(true); return true;`);
  for (const q of ['and', 'AND', 'foo AND bar', 'foo and bar', 'foo "AND" bar']) o[q] = await run(q);
});
await p.end();
