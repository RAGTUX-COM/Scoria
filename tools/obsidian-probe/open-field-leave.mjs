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
//   s04  a field typed into and not entered (a property's value, its name, a
//        table cell), then the tab closed: `workspace:close` and Ctrl+W
//   s05  the same, then another note opened in the tab: `leaf.openFile`, and
//        the quick switcher by the keyboard (Ctrl+O, the name, Enter)
//   s06  the same with a second tab beside it, then the other tab shown:
//        `workspace:next-tab`, Ctrl+Tab, and a click on its header
//   s07  the same in a popout window (`workspace:move-to-new-window`; the
//        field is clicked and typed into over the popout's own page target),
//        then the popout closed: `workspace:close-window`, and `window.close()`
//
// `ONLY_STEPS=<regex>`. Phases: fixtures | run
import fs from 'node:fs';
import { connect, pageTargets } from './cdp.mjs';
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

// ---- s04 to s07: the ways out of a view that are not a quit ----------------
const FIELDS = ['value', 'key', 'cell'];
/** Open `field` of the active note and type `Q` into it, not entered. */
const openField = async (field) => {
  if (field === 'value') await clickPart('status', '.metadata-property-value');
  else if (field === 'key') await clickPart('rating', '.metadata-property-key-input');
  else { const b = await ev(`return box(Array.from(document.querySelectorAll('.workspace-leaf.mod-active .cm-table-widget td')).find(shown));`); await c.clickAt(b.x + 12, b.y + b.h / 2); await sleep(400); }
  await c.typeText('Q'); await sleep(300);
  return brief(await where());
};
/** What the way out left: the bytes soon after and 3 s later, the leaves, the files. */
const after = async (o, before) => {
  await sleep(300); const at300 = disk();
  await sleep(2700);
  Object.assign(o, { before, focusAfter: brief(await where()), leaves: await ev(`return leaves();`), bytesAt300ms: at300, bytesAt3s: disk(), changed: disk() !== NOTE, files: Object.keys(p.tree()) });
};
const cmd = (id) => ev(`app.commands.executeCommandById(${JSON.stringify(id)}); return true;`);

await p.step('s04', async (o) => {
  for (const field of FIELDS) {
    for (const [how, go] of [['workspace:close', () => cmd('workspace:close')], ['Ctrl+W', () => c.pressKey('w', { ctrl: true })]]) {
      await reset();
      const before = await openField(field);
      await go();
      await after(o[`${field}, ${how}`] = {}, before);
    }
  }
});

await p.step('s05', async (o) => {
  for (const field of FIELDS) {
    for (const [how, go] of [
      ['leaf.openFile', () => ev(`await app.workspace.activeLeaf.openFile(app.vault.getAbstractFileByPath('Other.md')); return true;`)],
      ['quick switcher', async () => { await c.pressKey('o', { ctrl: true }); await sleep(500); await c.typeText('Other'); await sleep(400); await c.pressKey('Enter'); }],
    ]) {
      await reset();
      const before = await openField(field);
      await go();
      await after(o[`${field}, ${how}`] = {}, before);
    }
  }
});

await p.step('s06', async (o) => {
  for (const field of FIELDS) {
    for (const [how, go] of [
      ['workspace:next-tab', () => cmd('workspace:next-tab')],
      ['Ctrl+Tab', () => c.pressKey('Tab', { ctrl: true })],
      ['click on the other tab', async () => { const b = await ev(`const h = Array.from(document.querySelectorAll('.workspace-tabs.mod-top .workspace-tab-header')).find((x) => /Other/.test(txt(x)) && shown(x)); return box(h);`); await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); }],
    ]) {
      await reset();
      // A second tab on Other.md, behind; Note.md's stays the active one.
      await ev(`const first = app.workspace.activeLeaf; const l = app.workspace.getLeaf('tab'); await l.openFile(app.vault.getAbstractFileByPath('Other.md'), { active: false }); app.workspace.setActiveLeaf(first, { focus: true }); return true;`);
      await sleep(500);
      const before = await openField(field);
      await go();
      await after(o[`${field}, ${how}`] = {}, before);
    }
  }
});

await p.step('s07', async (o) => {
  // The popout's document has no `app` of its own to read with: plain DOM only.
  const DOM = `const shown = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0; }; const box = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; };`;
  for (const field of FIELDS) {
    for (const how of ['workspace:close-window', 'window.close()']) {
      const r = (o[`${field}, ${how}`] = {});
      await reset();
      const main = new Set(await pageTargets());
      await cmd('workspace:move-to-new-window'); await sleep(2500);
      const url = (await pageTargets()).find((u) => !main.has(u));
      if (!url) { r.error = 'no popout target'; continue; }
      const w = await connect(url);
      const sel = field === 'value' ? `.metadata-property[data-property-key="status"] .metadata-property-value` : field === 'key' ? `.metadata-property[data-property-key="rating"] .metadata-property-key-input` : `.cm-table-widget td`;
      const b = await w.evaluate(`${DOM} return box(Array.from(document.querySelectorAll(${JSON.stringify(sel)})).find(shown));`);
      if (!b) { r.error = 'no field in the popout'; w.close(); continue; }
      await w.clickAt(b.x + Math.min(b.w - 4, field === 'cell' ? 12 : 40), b.y + b.h / 2); await sleep(400);
      await w.typeText('Q'); await sleep(300);
      r.before = await w.evaluate(`const a = document.activeElement; return a ? a.tagName + '.' + String(a.className).slice(0, 60) + ' "' + String(a.value ?? a.textContent).slice(0, 40) + '"' : null;`);
      r.bytesBefore = disk();
      if (how === 'window.close()') { try { await w.evaluate(`setTimeout(() => window.close(), 50); return true;`); } catch (e) { r.closeError = String(e); } }
      else await cmd(how);
      await sleep(300); r.bytesAt300ms = disk();
      await sleep(2700);
      try { w.close(); } catch { /* gone with its window */ }
      Object.assign(r, { windows: (await pageTargets()).length, leaves: await ev(`return leaves();`), bytesAt3s: disk(), changed: disk() !== NOTE, files: Object.keys(p.tree()) });
    }
  }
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
