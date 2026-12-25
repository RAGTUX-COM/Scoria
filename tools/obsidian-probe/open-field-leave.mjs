// What becomes of text typed into a field and not entered when the field is
// left without a click: Shift+Tab and Tab through the Properties block's
// fields, a change of mode, Save, and the window closing.
//
//   s01  Tab and Shift+Tab from a property's name and value: where the focus
//        goes at each press, and what the note's bytes are after it
//   s02  a value typed and not entered, then each of `markdown:toggle-preview`,
//        `editor:toggle-source` and `editor:save-file`: the focus, the bytes
//   s03  one field typed into and not entered, then the window closed
//        (`c.quit()`); the bytes are read once Obsidian is gone. `CASE` picks
//        the field: value (default), key, cell (a Live Preview table cell),
//        title (the inline title)
//
// `ONLY_STEPS=<regex>`. Phases: fixtures | run
import fs from 'node:fs';
import { probe, sleep } from './probe-lib.mjs';

const NOTE = '---\nstatus: draft\nrating: 3\ntopics:\n  - rock\n  - ash\ndone: true\n---\nBody line.\n\n| A   | B   |\n| --- | --- |\n| 1   | 2   |\n\n- item\n\t- nested\n';
const CASE = process.env.CASE || 'value';
const p = await probe('open-field-leave', { files: { 'Note.md': NOTE, 'Other.md': 'Other.\n' }, config: { 'types.json': { types: { rating: 'number', topics: 'multitext', done: 'checkbox' } }, 'app.json': {} } });
const { c, ev } = p;

const BLOCK = '.workspace-leaf.mod-active .workspace-leaf-content .metadata-container';
const SCOPE = `const blk = Array.from(document.querySelectorAll('${BLOCK}')).find(shown);`;
/** The focused element: what it is, which row it is in, what it holds. */
const where = () => ev(`
  const a = document.activeElement; if (!a) return null;
  const row = a.closest('.metadata-property');
  return { el: a.tagName + '.' + cls(a).slice(0, 70), row: row ? row.getAttribute('data-property-key') : null,
    inBlock: !!a.closest('.metadata-container'), inCm: !!a.closest('.cm-content'), text: String(a.value ?? txt(a)).slice(0, 60), tabindex: a.getAttribute('tabindex') };`);
const brief = (w) => (w ? `${w.el}${w.row ? ` [${w.row}]` : ''}${w.inCm && !w.inBlock ? ' (document)' : ''} "${w.text}"` : null);
const part = (key, sel) => ev(`${SCOPE} const r = blk && blk.querySelector('.metadata-property[data-property-key=${JSON.stringify(key).replace(/"/g, '\\"')}]'); return r && box(r.querySelector('${sel}'));`);
const clickPart = async (key, sel) => { const b = await part(key, sel); if (!b) throw new Error(`no ${sel} of ${key}`); await c.clickAt(b.x + Math.min(b.w - 4, 40), b.y + b.h / 2); await sleep(350); };
const reset = async (mode = 'live') => {
  for (let i = 0; i < 3; i++) { await c.pressKey('Escape'); await sleep(100); }
  await p.open('Other.md', 'live'); await p.reseed('Note.md', NOTE); await sleep(400);
  await p.open('Note.md', mode); await sleep(500);
};
const disk = () => p.read('Note.md');

await p.step('s01', async (o) => {
  o.walks = {};
  for (const [name, key, sel] of [['from status value', 'status', '.metadata-property-value'], ['from rating value', 'rating', '.metadata-property-value'], ['from rating name', 'rating', '.metadata-property-key-input'], ['from status name', 'status', '.metadata-property-key-input'], ['from done name', 'done', '.metadata-property-key-input']]) {
    for (const [dir, mods] of [['shift-tab', { shift: true }], ['tab', {}]]) {
      await reset();
      await clickPart(key, sel);
      const walk = [brief(await where())];
      for (let i = 0; i < 7; i++) { await c.pressKey('Tab', mods); await sleep(200); walk.push(brief(await where())); }
      o.walks[`${name}, ${dir}`] = { walk, bytesSame: disk() === NOTE, bytes: disk() === NOTE ? undefined : disk() };
    }
  }
  // Text typed and then Shift+Tab: is it written?
  await reset();
  await clickPart('status', '.metadata-property-value');
  await c.typeText('X'); await sleep(200);
  await c.pressKey('Tab', { shift: true }); await sleep(2600);
  o.typedThenShiftTab = { focus: brief(await where()), bytes: disk() };
  await reset();
  await clickPart('rating', '.metadata-property-key-input');
  await c.typeText('X'); await sleep(200);
  await c.pressKey('Tab', { shift: true }); await sleep(2600);
  o.nameTypedThenShiftTab = { focus: brief(await where()), bytes: disk() };
});

await p.step('s02', async (o) => {
  for (const id of ['markdown:toggle-preview', 'editor:toggle-source', 'editor:save-file']) {
    await reset();
    await clickPart('status', '.metadata-property-value');
    await c.typeText('X'); await sleep(200);
    const before = brief(await where());
    await ev(`app.commands.executeCommandById(${JSON.stringify(id)}); return true;`);
    await sleep(300);
    const at300 = disk();
    await sleep(2700);
    o[id] = { before, focusAfter: brief(await where()), leaves: await ev(`return leaves();`), bytesAt300ms: at300, bytesAt3s: disk() };
  }
  // The same by the keyboard, which is how a person does it.
  for (const [name, key, mods] of [['Ctrl+E', 'e', { ctrl: true }], ['Ctrl+S', 's', { ctrl: true }]]) {
    await reset();
    await clickPart('status', '.metadata-property-value');
    await c.typeText('X'); await sleep(200);
    await c.pressKey(key, mods); await sleep(3000);
    o[name] = { focusAfter: brief(await where()), leaves: await ev(`return leaves();`), bytes: disk() };
  }
});

await p.step('s03', async (o) => {
  await reset();
  o.case = CASE;
  if (CASE === 'value') { await clickPart('status', '.metadata-property-value'); }
  else if (CASE === 'key') { await clickPart('rating', '.metadata-property-key-input'); }
  else if (CASE === 'title') { const b = await ev(`return box(Array.from(document.querySelectorAll('.workspace-leaf.mod-active .inline-title')).find(shown));`); await c.clickAt(b.x + 30, b.y + b.h / 2); await sleep(300); }
  else if (CASE === 'cell') { const b = await ev(`return box(Array.from(document.querySelectorAll('.workspace-leaf.mod-active .cm-table-widget td')).find(shown));`); await c.clickAt(b.x + 12, b.y + b.h / 2); await sleep(400); }
  await c.typeText('Q'); await sleep(400);
  o.focus = brief(await where());
  o.bytesBeforeQuit = disk();
  o.filesBeforeQuit = Object.keys(p.tree());
  p.save();
  // No `p.end()`: the window goes with the field open.
  try { await c.quit(); o.quit = 'ok'; } catch (e) { o.quit = 'ERR:' + String(e); }
  await sleep(1500);
  o.bytesAfterQuit = disk();
  o.filesAfterQuit = Object.keys(p.tree());
});
if (!process.env.ONLY_STEPS || new RegExp(process.env.ONLY_STEPS).test('s03')) {
  // The window is gone: the results are written by hand.
  const RESULTS = process.env.RESULTS;
  const out = JSON.parse(fs.readFileSync(RESULTS, 'utf8'));
  out.steps[`s03-${CASE}`] = out.steps.s03; delete out.steps.s03;
  out.finishedAt = new Date().toISOString();
  fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1) + '\n');
  process.exit(0);
}
await p.end();
