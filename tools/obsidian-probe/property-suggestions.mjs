// The two suggestion lists of the Properties block: property names on a row's
// key field, and values on a text, list, tags or aliases value field.
//
// Fixtures: a vault whose keys differ in use count, case and type (`types.json`
// types some of them, and names one no note has), a note with sixty keys and a
// key with a hundred and thirty values for the caps, and `Target.md` to edit.
//
//   s00  context: `metadataTypeManager.getAllProperties()` (name, widget, occurrences)
//   s01  "Add property" in Live Preview: the focus and the popup at once and
//        after a wait; its markup, rect against the field, rows, icons, the
//        selected row; the same in Source mode's and the reading view's block
//   s02  queries typed into the new key: the rows and their highlights
//   s03  the keys with the popup open: Down, Up (wrapping), Home, End, PageDown,
//        Escape once and twice, and typing again after Escape
//   s04  choosing: Enter, Tab, a click and a hover; with a row selected and with
//        a name no row has; the row's key, type and widget, the focus, the
//        note's bytes and types.json after each
//   s05  a key of each type chosen (number, date, datetime, checkbox, list, tags, aliases, cssclasses)
//   s06  an existing key's field: clicked, emptied and retyped
//   s07  values: a text property's field clicked, typed into, the keys, a pick
//   s08  values of a list, tags, aliases and cssclasses property
//   s09  values of number, date, datetime and checkbox properties
//   s10  the caps: rows drawn and rows held, with sixty keys and 130 values
//   s11  the reading view: the key and a text value again
//   s12  leftovers: capitals typed into a text value, a key whose type only its values give,
//        a hovered value row, tags against inline tags, Tab on a tag, a link value picked
//
// `ONLY_STEPS=<regex>`. Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const fm = (o) => '---\n' + Object.entries(o).map(([k, v]) => (Array.isArray(v) ? `${k}:\n${v.map((x) => `  - ${x}`).join('\n')}` : `${k}: ${v}`)).join('\n') + '\n---\n';
const TARGET = fm({ status: 'draft', topics: ['rock'], tags: ['geo'], aliases: ['Tgt'], cssclasses: ['wide'], rating: 3, due: '2026-12-25', when: '2026-12-25T10:00:00', done: 'true' }) + 'Target body.\n';
const files = {
  'Target.md': TARGET,
  'Bare.md': 'No frontmatter here.\n',
  'n/A.md': fm({ status: 'draft', author: 'Ada', topics: ['rock', 'ash'], tags: ['geo', 'geo/lava'], aliases: ['First'], rating: 5, Zeta: 'z', stat: 'x' }) + 'A\n',
  'n/B.md': fm({ status: 'done', author: 'Bo', topics: ['ash', 'Basalt'], tags: ['field'], cssclasses: ['wide', 'narrow'], rating: 2, 'last-status': 'y' }) + 'B\n',
  'n/C.md': fm({ status: 'in review', topics: ['ash'], rating: 2, due: '2026-01-02', alpha: 'a', tsatus: 'q', Status2: 'S' }) + 'C\n',
  'n/D.md': fm({ status: 'draft', done: 'false', when: '2026-01-02T03:04:05', 'my status': 'spaced', link: '"[[A]]"', status: 'Draft' }).replace('status: draft\n', '') + 'D\n',
  'n/E.md': fm({ status: 'draft', topics: ['"[[A]]"', 'two words'], author: 'ada' }) + 'E #inline #geo/ash\n',
  'n/Many.md': fm(Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`k${String(i + 1).padStart(2, '0')}`, i]))) + 'Many\n',
  ...Object.fromEntries(Array.from({ length: 130 }, (_, i) => [`v/V${String(i + 1).padStart(3, '0')}.md`, fm({ bulk: `val${String(i + 1).padStart(3, '0')}`, bulklist: [`item${String(i + 1).padStart(3, '0')}`] }) + 'v\n'])),
};
const TYPES = { types: { rating: 'number', due: 'date', when: 'datetime', done: 'checkbox', topics: 'multitext', bulklist: 'multitext', unused: 'number', aliases: 'aliases', cssclasses: 'multitext', tags: 'tags' } };
const p = await probe('property-suggestions', { files, config: { 'types.json': TYPES, 'app.json': {} } });
const { c, ev } = p;

const BLOCK = '.workspace-leaf.mod-active .workspace-leaf-content .metadata-container';
/** The block of the shown mode: the editor's and the reading view's both stay in the DOM. */
const SCOPE = `const blk = Array.from(document.querySelectorAll('${BLOCK}')).find(shown);`;
const pop = () => ev(`
  const a = document.activeElement;
  const cs = Array.from(document.querySelectorAll('.suggestion-container')).filter(shown);
  return {
    focus: a ? a.tagName + '.' + cls(a).slice(0, 80) : null, focusText: a ? String(a.value ?? txt(a)).slice(0, 80) : null,
    focusRow: a && a.closest('.metadata-property') ? a.closest('.metadata-property').getAttribute('data-property-key') : null,
    focusBox: a && box(a),
    popups: cs.map((s) => { const items = Array.from(s.querySelectorAll('.suggestion-item')); return {
      cls: cls(s), box: box(s), n: items.length, selected: items.findIndex((i) => i.classList.contains('is-selected')),
      scroll: { h: s.querySelector('.suggestion') ? s.querySelector('.suggestion').scrollHeight : null, top: s.querySelector('.suggestion') ? s.querySelector('.suggestion').scrollTop : null },
      first: items[0] ? items[0].outerHTML.replace(/<path[^>]*>/g, '').replace(/ (width|height|viewBox|fill|stroke[a-z-]*|xmlns)="[^"]*"/g, '').slice(0, 700) : null,
      rows: items.map((i) => ({ t: txt(i.querySelector('.suggestion-title') || i), icon: lucide(i), aux: txt(i.querySelector('.suggestion-aux')) || undefined, note: txt(i.querySelector('.suggestion-note')) || undefined,
        hl: Array.from(i.querySelectorAll('.suggestion-highlight')).map(txt).join('|') || undefined })),
      empty: txt(s.querySelector('.suggestion-empty')) || undefined,
    }; }),
  };`);
/** A popup reduced to what a table needs. */
const brief = (s) => ({ focus: s.focus, focusRow: s.focusRow, focusText: s.focusText, popups: s.popups.map((q) => ({ cls: q.cls, n: q.n, selected: q.selected, rows: q.rows.map((r) => r.t + (r.icon ? ` <${r.icon}>` : '') + (r.hl ? ` {${r.hl}}` : '')), empty: q.empty })) });
const rows = () => ev(`${SCOPE} return blk ? Array.from(blk.querySelectorAll('.metadata-property')).map((r) => ({ key: r.getAttribute('data-property-key'), keyInput: (r.querySelector('.metadata-property-key-input') || {}).value, type: (r.querySelector('.metadata-property-value') || { getAttribute() {} }).getAttribute('data-property-type'), icon: lucide(r.querySelector('.metadata-property-icon')), value: txt(r.querySelector('.metadata-property-value')).slice(0, 80) })) : null;`);
const types = () => p.read('.obsidian/types.json');
const reset = async (mode = 'live', file = 'Target.md', text = TARGET) => {
  for (let i = 0; i < 3; i++) { await c.pressKey('Escape'); await sleep(120); }
  p.write('.obsidian/types.json', JSON.stringify(TYPES, null, 2));
  await p.reseed(file, text); await sleep(500);
  await p.open(file, mode); await sleep(500);
};
const addRow = async () => {
  const b = await ev(`${SCOPE} return blk && box(blk.querySelector('.metadata-add-button'));`);
  if (!b) throw new Error('no Add property button');
  await c.clickAt(b.x + 30, b.y + b.h / 2);
};
const clickIn = async (key, part, dx = null) => {
  const b = await ev(`${SCOPE} const r = blk && blk.querySelector('.metadata-property[data-property-key=${JSON.stringify(key)}] ${part}'); return r && box(r);`);
  if (!b) throw new Error(`no ${part} of ${key}`);
  await c.clickAt(dx === null ? b.x + b.w - 6 : b.x + dx, b.y + b.h / 2);
};
const KEY = '.metadata-property-key-input';
const VALUE = '.metadata-property-value';
const key = async (k, mods) => { await c.pressKey(k, mods); await sleep(300); };
const after = async (o, name) => { await sleep(300); o[name] = { ...brief(await pop()), rows: await rows() }; await sleep(2300); o[name].note = p.read('Target.md') === TARGET ? 'unchanged' : p.read('Target.md'); o[name].types = types() === JSON.stringify(TYPES, null, 2) ? 'unchanged' : types(); };

await p.step('s00', async () => ({
  all: await ev(`const m = app.metadataTypeManager; const a = m.getAllProperties(); return Object.values(a).map((x) => x.name + ':' + (x.widget || x.type) + ':' + (x.occurrences ?? x.count));`),
  api: await ev(`const m = app.metadataTypeManager; return Object.getOwnPropertyNames(Object.getPrototypeOf(m));`),
}));

await p.step('s01', async (o) => {
  for (const mode of ['live', 'source', 'preview']) {
    await reset(mode); const r = o[mode] = {};
    r.rowsBefore = (await rows() || []).length;
    try { await addRow(); } catch (e) { r.error = String(e); continue; }
    await sleep(60); r.at60ms = brief(await pop());
    await sleep(800); r.at860ms = await pop();
    r.rows = await rows();
    await p.shot(`${process.env.RESULTS.replace(/\.json$/, '')}-${mode}.png`);
  }
  await reset('live', 'Bare.md', files['Bare.md']);
  await ev(`app.commands.executeCommandById('markdown:add-metadata-property'); return true;`); await sleep(800);
  o.bareNote = brief(await pop());
  await reset('live');
});

await p.step('s02', async (o) => {
  await reset('live'); await addRow(); await sleep(500);
  for (const q of ['s', 'st', 'sta', 'ST', 'tus', 'sts', 'stts', 'a', 'my s', 'mystatus', 'status', 'k0', 'k', 'zz', 'unu', 'tag', 'alias', 'css', 'u s']) {
    for (let i = 0; i < 14; i++) await c.pressKey('Backspace');
    await sleep(150); await c.typeText(q); await sleep(450);
    o[q] = brief(await pop());
  }
  for (let i = 0; i < 14; i++) await c.pressKey('Backspace');
  await sleep(450); o.emptiedAgain = brief(await pop());
});

await p.step('s03', async (o) => {
  await reset('live'); await addRow(); await sleep(500);
  const sel = async () => { const s = await pop(); const q = s.popups[0]; return q ? { selected: q.selected, row: q.rows[q.selected] && q.rows[q.selected].t, n: q.n, scrollTop: q.scroll.top, focus: s.focus } : { popup: null, focus: s.focus, focusRow: s.focusRow }; };
  o.start = await sel();
  for (const k of ['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp', 'ArrowUp', 'ArrowDown', 'End', 'Home', 'PageDown', 'PageUp']) { await key(k); (o.moves ||= []).push({ key: k, ...(await sel()) }); }
  await key('Escape'); o.escapeOnce = { ...(await sel()), rows: (await rows()).length };
  await c.typeText('s'); await sleep(450); o.typedAfterEscape = brief(await pop());
  await key('Escape'); await key('Escape'); o.escapeTwice = { ...(await sel()), rows: (await rows()).length };
  await sleep(2300); o.note = p.read('Target.md') === TARGET ? 'unchanged' : p.read('Target.md');
});

await p.step('s04', async (o) => {
  const start = async (typed) => { await reset('live'); await addRow(); await sleep(500); if (typed) { await c.typeText(typed); await sleep(450); } };
  await start(''); await key('Enter'); await after(o, 'enterOnOpening');
  await start(''); await key('Tab'); await after(o, 'tabOnOpening');
  await start('aut'); o.autRows = brief(await pop()); await key('Enter'); await after(o, 'enterTypedPrefix');
  await start('aut'); await key('Tab'); await after(o, 'tabTypedPrefix');
  await start('aut'); await key('ArrowDown'); await key('Enter'); await after(o, 'downEnter');
  await start('brandnew'); o.brandnewRows = brief(await pop()); await key('Enter'); await after(o, 'enterNewName');
  await start('brandnew'); await key('Tab'); await after(o, 'tabNewName');
  await start('status'); o.takenRows = brief(await pop()); await key('Enter'); await after(o, 'enterTakenName');
  await start('AUTHOR'); o.upperRows = brief(await pop()); await key('Enter'); await after(o, 'enterUpperName');
  // The mouse: hover the third row, then click it.
  await start('');
  const b = await ev(`const i = Array.from(document.querySelectorAll('.suggestion-container .suggestion-item'))[2]; return i && { ...box(i), t: txt(i) };`);
  o.clickTarget = b;
  await c.mouseMove(b.x + b.w / 2, b.y + b.h / 2); await sleep(300); o.hovered = (await pop()).popups[0].selected;
  await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); await after(o, 'clicked');
  // What a value typed after a pick writes.
  await start('aut'); await key('Enter'); await sleep(300); await c.typeText('Cy'); await sleep(450); o.valueAfterPick = brief(await pop()); await key('Enter'); await after(o, 'valueTypedAfterPick');
  // A click away with a name typed, and with none.
  await start('aut'); const body = await ev(`return box(document.querySelector('.workspace-leaf.mod-active .cm-content'));`); await c.clickAt(body.x + 200, body.y + body.h - 20); await after(o, 'clickAwayTyped');
});

await p.step('s05', async (o) => {
  for (const name of ['rating', 'due', 'when', 'done', 'topics', 'tags', 'aliases', 'cssclasses', 'unused', 'bulklist', 'link']) {
    const text = fm({ status: 'draft' }) + 'Target body.\n';
    await reset('live', 'Target.md', text); await addRow(); await sleep(500);
    await c.typeText(name); await sleep(450); const before = brief(await pop());
    await key('Enter'); await sleep(400);
    const s = await pop();
    o[name] = { offered: before.popups[0] ? before.popups[0].rows : null, focus: s.focus, focusRow: s.focusRow, popups: brief(s).popups, row: (await rows()).find((r) => r.key === name) };
    await sleep(2300); o[name].note = p.read('Target.md'); o[name].types = types() === JSON.stringify(TYPES, null, 2) ? 'unchanged' : types();
  }
});

await p.step('s06', async (o) => {
  await reset('live'); await clickIn('status', KEY, 20); await sleep(600); o.clicked = brief(await pop());
  await c.typeText('x'); await sleep(450); o.typedX = brief(await pop());
  for (let i = 0; i < 12; i++) await c.pressKey('Backspace'); await sleep(450); o.emptied = brief(await pop());
  await c.typeText('au'); await sleep(450); o.typedAu = brief(await pop());
  await key('Enter'); await after(o, 'enter');
});

await p.step('s07', async (o) => {
  await reset('live'); await clickIn('status', VALUE); await sleep(700); o.opened = await pop();
  await p.shot(`${process.env.RESULTS.replace(/\.json$/, '')}-value.png`);
  for (const q of ['', 'd', 'D', 'raf', 'rv', 'in r', 'zz']) {
    await key('a', { ctrl: true }); await c.pressKey('Backspace'); await sleep(200); if (q) await c.typeText(q); await sleep(450);
    o['q:' + q] = brief(await pop());
  }
  await reset('live'); await clickIn('status', VALUE); await sleep(600);
  for (const k of ['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp', 'ArrowUp']) { await key(k); const s = await pop(); (o.moves ||= []).push({ key: k, selected: s.popups[0] ? s.popups[0].selected : null, text: s.focusText }); }
  await key('Enter'); await after(o, 'arrowsThenEnter');
  await reset('live'); await clickIn('status', VALUE); await sleep(600); await key('Enter'); await after(o, 'enterAtOnce');
  await reset('live'); await clickIn('status', VALUE); await sleep(600); await key('a', { ctrl: true }); await c.typeText('do'); await sleep(450); o.doRows = brief(await pop()); await key('Enter'); await after(o, 'typedDoEnter');
  await reset('live'); await clickIn('status', VALUE); await sleep(600); await key('a', { ctrl: true }); await c.typeText('do'); await sleep(450); await key('Tab'); await after(o, 'typedDoTab');
  await reset('live'); await clickIn('status', VALUE); await sleep(600); await key('a', { ctrl: true }); await c.typeText('do'); await sleep(450); await key('ArrowDown'); await key('Tab'); await after(o, 'typedDoDownTab');
  await reset('live'); await clickIn('status', VALUE); await sleep(600); await key('Escape'); o.escapeOnce = brief(await pop()); await key('Escape'); o.escapeTwice = brief(await pop());
  await reset('live'); await clickIn('status', VALUE); await sleep(600);
  const b = await ev(`const i = Array.from(document.querySelectorAll('.suggestion-container .suggestion-item'))[1]; return i && { ...box(i), t: txt(i) };`);
  o.clickTarget = b; if (b) { await c.clickAt(b.x + b.w / 2, b.y + b.h / 2); await after(o, 'clicked'); }
  // A text key no other note has, and one typed by nothing.
  await reset('live', 'Target.md', fm({ lonely: 'x', author: '', link: '', 'my status': 'q' }) + 'Target body.\n');
  for (const k of ['lonely', 'author', 'link', 'my status']) { await clickIn(k, VALUE); await sleep(600); o['key:' + k] = brief(await pop()); await key('Escape'); await key('Escape'); }
});

await p.step('s08', async (o) => {
  for (const k of ['topics', 'tags', 'aliases', 'cssclasses']) {
    const r = o[k] = {};
    await reset('live'); await clickIn(k, VALUE); await sleep(700); r.clicked = brief(await pop());
    for (const q of ['a', 'A', 'sh', 'g', 'w', 'zz']) { for (let i = 0; i < 4; i++) await c.pressKey('Backspace'); await reset('live'); await clickIn(k, VALUE); await sleep(500); await c.typeText(q); await sleep(450); r['q:' + q] = brief(await pop()); }
    await reset('live'); await clickIn(k, VALUE); await sleep(600); await key('Enter'); await after(r, 'enterAtOnce');
    await reset('live'); await clickIn(k, VALUE); await sleep(600); await key('ArrowDown'); await key('Enter'); await sleep(400); r.afterPickPopup = brief(await pop()); await after(r, 'downEnter');
    await reset('live'); await clickIn(k, VALUE); await sleep(600); await c.typeText('a'); await sleep(450); await key('Enter'); await after(r, 'typedAEnter');
    await reset('live'); await clickIn(k, VALUE); await sleep(600); await c.typeText('a'); await sleep(450); await key('Tab'); await after(r, 'typedATab');
    await reset('live'); await clickIn(k, VALUE); await sleep(600); await key('Escape'); r.escapeOnce = brief(await pop());
  }
});

await p.step('s09', async (o) => {
  for (const k of ['rating', 'due', 'when', 'done']) {
    await reset('live'); await clickIn(k, VALUE, 30); await sleep(700); o[k] = brief(await pop());
    if (k === 'rating') { await c.typeText('2'); await sleep(450); o.ratingTyped = brief(await pop()); }
  }
});

await p.step('s10', async (o) => {
  await reset('live'); await addRow(); await sleep(600);
  let s = await pop(); o.keysAll = { n: s.popups[0].n, box: s.popups[0].box, scroll: s.popups[0].scroll, first3: s.popups[0].rows.slice(0, 3), last3: s.popups[0].rows.slice(-3) };
  await c.typeText('k'); await sleep(500); s = await pop(); o.keysK = { n: s.popups[0].n, box: s.popups[0].box, scroll: s.popups[0].scroll, first3: s.popups[0].rows.slice(0, 3), last3: s.popups[0].rows.slice(-3) };
  o.rowHeight = await ev(`const i = document.querySelector('.suggestion-container .suggestion-item'); return i && box(i);`);
  await reset('live', 'Target.md', fm({ bulk: '', bulklist: ['x'] }) + 'Target body.\n');
  await clickIn('bulk', VALUE); await sleep(700); s = await pop(); o.valuesAll = s.popups[0] ? { n: s.popups[0].n, box: s.popups[0].box, scroll: s.popups[0].scroll, first3: s.popups[0].rows.slice(0, 3), last3: s.popups[0].rows.slice(-3) } : brief(s);
  await c.typeText('val1'); await sleep(500); s = await pop(); o.valuesVal1 = s.popups[0] ? { n: s.popups[0].n, first3: s.popups[0].rows.slice(0, 3), last3: s.popups[0].rows.slice(-3) } : brief(s);
  await key('Escape'); await key('Escape');
  await clickIn('bulklist', VALUE); await sleep(700); s = await pop(); o.listAll = s.popups[0] ? { n: s.popups[0].n, first3: s.popups[0].rows.slice(0, 3), last3: s.popups[0].rows.slice(-3) } : brief(s);
});

await p.step('s11', async (o) => {
  await reset('preview'); await addRow(); await sleep(600); o.key = brief(await pop());
  await c.typeText('aut'); await sleep(450); o.keyTyped = brief(await pop()); await key('Enter'); await after(o, 'keyEnter');
  await reset('preview'); await clickIn('status', VALUE); await sleep(700); o.value = brief(await pop());
  await key('ArrowDown'); await key('Enter'); await after(o, 'valueDownEnter');
  await reset('preview'); await clickIn('topics', VALUE); await sleep(700); o.list = brief(await pop());
  await reset('live');
});

await p.step('s12', async (o) => {
  for (const q of ['D', 'Dr', 'DRAFT', 'dRAFT', 'Do', 'IN']) {
    await reset('live'); await clickIn('status', VALUE); await sleep(600);
    await key('a', { ctrl: true }); await c.pressKey('Backspace'); await sleep(200); await c.typeText(q); await sleep(500);
    o['text:' + q] = brief(await pop());
  }
  await reset('live', 'Target.md', fm({ status: 'draft' }) + 'Target body.\n'); await addRow(); await sleep(500);
  await c.typeText('k07'); await sleep(450); o.k07Offered = brief(await pop()); await key('Enter'); await sleep(500);
  o.k07 = { ...brief(await pop()), row: (await rows()).find((r) => r.key === 'k07') };
  await reset('live'); await clickIn('status', VALUE); await sleep(600);
  await key('a', { ctrl: true }); await c.pressKey('Backspace'); await sleep(500);
  const b = await ev(`const s = document.querySelector('.suggestion-container'); const i = Array.from(document.querySelectorAll('.suggestion-container .suggestion-item'))[2]; return i && { ...box(i), t: txt(i), container: box(s) };`);
  o.hoverTarget = b; o.fieldBox = (await pop()).focusBox;
  if (b) { await c.mouseMove(b.x + b.w / 2, b.y + b.h / 2); await sleep(300); o.hovered = (await pop()).popups[0].selected; }
  for (const q of ['', 'in', 'geo', 'ash', 'a']) {
    await reset('live'); await clickIn('tags', VALUE); await sleep(600); if (q) { await c.typeText(q); await sleep(450); }
    o['tags:' + q] = brief(await pop());
  }
  await reset('live'); await clickIn('tags', VALUE); await sleep(600); await c.typeText('fie'); await sleep(450); await key('Tab'); await after(o, 'tagsTab');
  await key('Enter'); await after(o, 'tagsTabThenEnter');
  await reset('live'); await clickIn('topics', VALUE); await sleep(600); o.topics = brief(await pop());
  await c.typeText('two'); await sleep(450); o.topicsTwo = brief(await pop()); await key('Enter'); await after(o, 'topicsTwoEnter');
  await reset('live', 'Target.md', fm({ link: '', status: 'x' }) + 'Target body.\n');
  await clickIn('link', VALUE); await sleep(600); o.link = await pop(); await key('ArrowDown'); await key('Enter'); await after(o, 'linkPicked');
  await reset('live');
});

await p.end();
