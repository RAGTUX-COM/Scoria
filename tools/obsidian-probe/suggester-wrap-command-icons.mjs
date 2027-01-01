// Two things the pinned-commands work of 2026-12-25 left open:
//
//   s01  whether every suggester wraps, caps its list and stays open on an
//        Enter with nothing matching, as the "Add a command..." prompt does:
//        the template picker (105 templates), the quick switcher, "Change
//        theme...", the command palette and the "Add a command..." prompt
//        itself. For each: the rows listed with an empty query, the selected
//        row after Up from the first, after Down from there, after Down from
//        the last, and whether the prompt is still up after a query nothing
//        matches and Enter
//   s02  every registered command's own `icon`, and what the Command palette
//        tab draws for it: all of them pinned through `command-palette.json`
//        before the launch, each row's name and the class of its icon's svg
//
// Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { probe, sleep } from './probe-lib.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
// Every id Scoria knows by name: a pin Obsidian does not register has no row.
const IDS = fs.readFileSync(path.join(HERE, '../../crates/scoria-commands/data/names.txt'), 'utf8').split('\n').filter((l) => l && !l.startsWith('#')).map((l) => l.split('\t')[0]);
const TEMPLATES = {};
for (let i = 1; i <= 105; i++) TEMPLATES[`Templates/T${String(i).padStart(3, '0')}.md`] = `template ${i}\n`;
const CORE = { 'file-explorer': true, 'global-search': true, switcher: true, graph: true, backlink: true, canvas: true, 'outgoing-link': true, 'tag-pane': true, properties: true, 'page-preview': true, 'daily-notes': true, templates: true, 'note-composer': true, 'command-palette': true, 'slash-command': true, 'editor-status': true, bookmarks: true, 'markdown-importer': true, 'zk-prefixer': true, 'random-note': true, outline: true, 'word-count': true, slides: true, 'audio-recorder': true, workspaces: true, 'file-recovery': true, publish: true, sync: true, bases: true, webviewer: true, footnotes: true };
const p = await probe('suggester-wrap-command-icons', {
  files: { 'Home.md': 'Home.\n', 'Alpha.md': 'Alpha.\n', 'Beta.md': 'Beta.\n', ...TEMPLATES },
  config: { 'templates.json': { folder: 'Templates' }, 'core-plugins.json': CORE, 'command-palette.json': { pinned: IDS } },
});
const { c, ev } = p;

const prompt = () => ev(`
  const m = Array.from(document.querySelectorAll('.prompt')).filter(shown)[0]; if (!m) return null;
  const its = Array.from(m.querySelectorAll('.suggestion-item')); const i = m.querySelector('input');
  const name = (x) => txt(x.querySelector('.suggestion-title') || x);
  const s = its.findIndex((x) => x.classList.contains('is-selected'));
  return { placeholder: i && i.getAttribute('placeholder'), value: i && i.value, count: its.length, selected: s, selectedText: s < 0 ? null : name(its[s]), first: its[0] ? name(its[0]) : null, last: its.length ? name(its[its.length - 1]) : null, empty: txt(m.querySelector('.suggestion-empty')) };`);
const key = async (k) => { await c.pressKey(k); await sleep(250); return prompt(); };
const shut = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.prompt, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(250); } };

/** One suggester through the same keys. `open` raises it; `nothing` is a query no row matches. */
const walk = async (o, open, nothing = 'zzzqqqxxx') => {
  await open(); await sleep(700);
  o.opened = await prompt();
  if (!o.opened) return;
  o.up = await key('ArrowUp');
  o.downFromThere = await key('ArrowDown');
  o.upAgain = await key('ArrowUp');
  o.upTwice = await key('ArrowUp');
  await shut(); await open(); await sleep(700);
  await c.typeText(nothing); await sleep(500);
  o.nothing = await prompt();
  await c.pressKey('Enter'); await sleep(600);
  o.afterEnter = await prompt();
  o.stillOpen = !!o.afterEnter;
  await shut();
};
const run = (id) => () => ev(`return app.commands.executeCommandById(${JSON.stringify(id)});`);

await p.step('s01-template', async (o) => { await p.open('Home.md'); await walk(o, run('insert-template')); o.note = p.read('Home.md'); });
await p.step('s01-switcher', async (o) => {
  // Two files left behind, so the empty query has rows.
  await p.open('Alpha.md'); await p.open('Beta.md'); await p.open('Home.md');
  await walk(o, run('switcher:open'));
  o.files = Object.keys(p.tree()).filter((f) => !f.startsWith('Templates/'));
  await ev(`const f = app.vault.getAbstractFileByPath('zzzqqqxxx.md'); if (f) await app.vault.delete(f); return true;`);
});
await p.step('s01-theme', async (o) => { await p.open('Home.md'); await walk(o, run('theme:switch')); o.appearance = p.read('.obsidian/appearance.json'); });
await p.step('s01-palette', async (o) => { await p.open('Home.md'); await walk(o, run('command-palette:open')); });

// ----- Settings → Command palette, read through `app.setting` ----------------
const TAB = `const tab = app.setting.activeTab.containerEl; const d = tab.ownerDocument;`;
await p.step('s01-pins', async (o) => {
  p.write('.obsidian/command-palette.json', JSON.stringify({ pinned: [] }, null, 2)); await sleep(3000);
  await ev(`app.setting.open(); app.setting.openTabById('command-palette'); return true;`); await sleep(1500);
  // The prompt rises in the window `activeWindow` names, so it is read there.
  const sp = () => ev(`${TAB} const w = [document, d]; let m = null; for (const x of w) { m = m || Array.from(x.querySelectorAll('.prompt')).filter(shown)[0]; } if (!m) return null;
    const its = Array.from(m.querySelectorAll('.suggestion-item')); const s = its.findIndex((x) => x.classList.contains('is-selected'));
    return { inSettingsWindow: m.ownerDocument === d && d !== document, count: its.length, selected: s, selectedText: s < 0 ? null : txt(its[s]), first: txt(its[0]), last: txt(its[its.length - 1]), empty: txt(m.querySelector('.suggestion-empty')) };`);
  const plus = () => ev(`${TAB} tab.querySelector('.setting-item-heading .clickable-icon, .clickable-icon').click(); return true;`);
  await plus(); await sleep(800); o.opened = await sp();
  // Keys go to the window that holds the prompt, through its own input.
  const send = (k) => ev(`${TAB} const m = [document, d].map((x) => Array.from(x.querySelectorAll('.prompt')).filter(shown)[0]).find(Boolean); const i = m.querySelector('input');
    i.dispatchEvent(new (i.ownerDocument.defaultView.KeyboardEvent)('keydown', { key: ${JSON.stringify(k)}, code: ${JSON.stringify(k)}, bubbles: true, cancelable: true })); return true;`);
  await send('ArrowUp'); await sleep(250); o.up = await sp();
  await send('ArrowDown'); await sleep(250); o.downFromThere = await sp();
  o.note = 'keys here are dispatched events on the field, not CDP input: the 2026-12-25 pins probe drove the same prompt with real keys';
  await ev(`${TAB} for (const x of [document, d]) { const m = Array.from(x.querySelectorAll('.prompt')).filter(shown)[0]; if (m) m.querySelector('input').dispatchEvent(new (x.defaultView.KeyboardEvent)('keydown', { key: 'Escape', bubbles: true })); } return true;`); await sleep(400);
  await ev(`app.setting.close(); return true;`); await sleep(500);
});

await p.step('s02', async (o) => {
  o.registered = await ev(`return Object.values(app.commands.commands).map((k) => ({ id: k.id, name: k.name, icon: k.icon || null }));`);
  p.write('.obsidian/command-palette.json', JSON.stringify({ pinned: o.registered.map((k) => k.id) }, null, 2)); await sleep(3500);
  await ev(`app.setting.open(); app.setting.openTabById('command-palette'); return true;`); await sleep(2500);
  o.rows = await ev(`${TAB} return Array.from(tab.querySelectorAll('.setting-items > .setting-item, .setting-item')).filter((r) => !r.classList.contains('setting-item-heading')).map((r) => { const i = r.querySelector('.setting-item-icon'); const s = i && i.querySelector('svg');
    return { name: txt(r.querySelector('.setting-item-name')), hasIconBox: !!i, svg: s ? cls(s) : null, iconBox: i ? box(i) : null }; });`);
  o.groupCls = await ev(`${TAB} const g = tab.querySelector('.setting-group'); return g && cls(g);`);
  // The row's name is the palette name, which names the command.
  const byName = new Map(o.registered.map((k) => [k.name, k]));
  o.table = o.rows.map((r) => ({ id: (byName.get(r.name) || {}).id || null, name: r.name, icon: (byName.get(r.name) || {}).icon || null, drawn: r.svg }));
  // The glyphs that are not Lucide's by class: is the drawing a bundled Lucide
  // icon's all the same? Only the answer is kept, not the drawing.
  const ICONS = path.join(HERE, '../../crates/scoria/assets/icons');
  const shapes = (svg) => Array.from(svg.matchAll(/<(path|circle|rect|line|polyline|polygon|ellipse)\b([^>]*)>/g)).map((m) => m[1] + ' ' + Array.from(m[2].matchAll(/([\w-]+)="([^"]*)"/g)).filter((a) => !/^(class|stroke|fill|style)/.test(a[1])).map((a) => a[1] + '=' + a[2].replace(/\s+/g, ' ').trim()).sort().join(' ')).sort().join('|');
  o.glyphs = {};
  for (const [glyph, candidates] of Object.entries({ 'question-mark-glyph': ['circle-help'], vault: ['vault'], 'heading-glyph': ['heading'], 'dice-glyph': ['dice'], 'box-glyph': ['sheets-in-box'], 'bracket-glyph': [] })) {
    const drawn = await ev(`${TAB} const s = tab.querySelector('svg.' + ${JSON.stringify(glyph)}); return s ? { viewBox: s.getAttribute('viewBox'), html: s.outerHTML } : null;`);
    if (!drawn) { o.glyphs[glyph] = null; continue; }
    const mine = shapes(drawn.html);
    o.glyphs[glyph] = { viewBox: drawn.viewBox, shapes: mine.split('|').map((x) => x.split(' ')[0]), sameAs: candidates.filter((n) => shapes(fs.readFileSync(path.join(ICONS, n + '.svg'), 'utf8')) === mine) };
  }
  await ev(`app.setting.close(); return true;`); await sleep(400);
});
await p.end();
