// The editor menu's "Edit link" and "Edit tag" rows (2026-12-24): what a real
// click on each does to the menu, the caret, the selection, the focus and the
// note, in Live Preview and Source mode, and what typing straight after it
// writes.
//
//   s01  every link and tag shape right-clicked: does the menu have the row?
//   s02  the row clicked: the caret and selection before and after, the focus,
//        any modal or suggestion list, the bytes on disk
//   s03  the row clicked, then `Zed` typed, then Escape: the text, the bytes,
//        and every other note (a tag or a target renamed elsewhere?)
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const NOTE = 'Intro line.\n\nSee [[Target]] here.\n\nAlias [[Target|shown text]] here.\n\nHead [[Target#Part]] here.\n\nDangling [[Nowhere]] here.\n\nMarkdown [label](Target.md) here.\n\nExternal [site](https://example.com/) here.\n\nBare https://example.com/ here.\n\nTag #probe here.\n\nNested #area/sub here.\n\nEmbed ![[Target]] here.\n\nLast line.\n';
const FILES = { 'Note.md': NOTE, 'Target.md': '# Target\n\n## Part\n\nText #probe.\n', 'Other.md': 'Other [[Target]] and #probe and #area/sub.\n' };
// The line, and a column inside the thing clicked.
const CASES = {
  wikilink: [2, 8], alias: [4, 20], heading: [6, 12], dangling: [8, 14], markdown: [10, 12], external: [12, 12], bare: [14, 12], tag: [16, 7], nestedTag: [18, 11], embed: [20, 11],
};
const p = await probe('edit-link-tag', { files: FILES, config: { 'app.json': { livePreview: true } } });
const { c, ev } = p;
const reset = async (mode) => { for (const [f, t] of Object.entries(FILES)) await p.reseed(f, t); await p.open('Note.md', mode); await ev(`editor().setCursor({ line: 0, ch: 0 }); editor().focus(); return true;`); await sleep(300); };
const state = () => ev(`return { caret: caret(), focus: focus(), menus: menus().length, modals: modals(), notices: notices(), leaves: leaves(), line: editor().getLine(editor().getCursor().line) };`);
const rightClick = async (at) => { const r = await p.point(...at); if (!r) throw new Error('no point'); await c.clickAt(r.x, r.y, { button: 'right' }); await sleep(500); };

for (const mode of ['live', 'source']) {
  await p.step(`s01-${mode}`, async (o) => {
    for (const [name, at] of Object.entries(CASES)) {
      await reset(mode); await rightClick(at);
      o[name] = await ev(`return { caret: caret(), menu: menus()[0] || null };`);
    }
  });
  await p.step(`s02-${mode}`, async (o) => {
    for (const [name, at] of Object.entries(CASES)) {
      await reset(mode); await rightClick(at);
      const label = await ev(`const m = menus()[0] || []; const r = m.find((x) => /^Edit (link|tag)$/.test(x.title)); return r ? r.title : null;`);
      const r = o[name] = { row: label, withMenu: await ev(`return caret();`) };
      if (!label) continue;
      await p.pickMenu(label);
      r.after = await state();
      await sleep(2300);
      r.noteChanged = p.read('Note.md') !== NOTE;
    }
  });
  await p.step(`s03-${mode}`, async (o) => {
    for (const [name, at] of Object.entries(CASES)) {
      await reset(mode); await rightClick(at);
      const label = await ev(`const m = menus()[0] || []; const r = m.find((x) => /^Edit (link|tag)$/.test(x.title)); return r ? r.title : null;`);
      if (!label) continue;
      await p.pickMenu(label);
      await c.typeText('Zed'); await sleep(500);
      const r = o[name] = { row: label, typed: await state() };
      await c.pressKey('Escape'); await sleep(2500);
      r.escaped = await state();
      r.line = p.read('Note.md').split('\n')[at[0]];
      r.others = Object.fromEntries(Object.keys(FILES).filter((f) => f !== 'Note.md').map((f) => [f, p.read(f) === FILES[f] ? 'unchanged' : p.read(f)]));
      r.files = Object.keys(p.tree());
    }
  });
}
await p.end();
