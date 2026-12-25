// What a link's inside may not hold, and what the commands that build a link
// from text a person gave do about it (2026-12-25):
//
//   u01-*  Unique note creator's "Add unique internal link" over a selection
//          holding `]]`, `[[`, `|`, `#`, `^`, a newline, several lines, spaces
//          at its ends, the characters a file name may not hold, a whole
//          wikilink: the note's text and selection afterwards, the notices,
//          and that no file is made
//   c01-*  Note composer's "Extract current selection..." with such a name
//          typed into its prompt, and "Extract this heading..." under a
//          heading that holds them: the files made, their bytes and the link
//          left behind
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const CORE = { 'file-explorer': true, 'command-palette': true, switcher: true, 'note-composer': true, 'zk-prefixer': true };
const p = await probe('unique-link-selection', { files: { 'Home.md': 'Home.\n', 'Link.md': 'x\n' }, config: { 'core-plugins.json': CORE } });
const { c, ev } = p;

// [the note's text, the selection as [line, ch, line, ch]]
const UNIQUE = {
  plain: ['a plain b\n', [0, 2, 0, 7]],
  closing: ['a x]]y b\n', [0, 2, 0, 6]],
  opening: ['a x[[y b\n', [0, 2, 0, 6]],
  pipe: ['a x|y b\n', [0, 2, 0, 5]],
  hash: ['a x#y b\n', [0, 2, 0, 5]],
  caret: ['a x^y b\n', [0, 2, 0, 5]],
  hashCaret: ['a x#^y b\n', [0, 2, 0, 6]],
  every: ['a x|y#z]]w^v b\n', [0, 2, 0, 13]],
  wikilink: ['a [[Target]] b\n', [0, 2, 0, 12]],
  wikilinkAlias: ['a [[Target|shown]] b\n', [0, 2, 0, 18]],
  square: ['a [x] b\n', [0, 2, 0, 5]],
  twoLines: ['one\ntwo\nthree\n', [0, 0, 1, 3]],
  threeLines: ['one\ntwo\nthree\n', [0, 1, 2, 2]],
  lineAndBreak: ['one\ntwo\nthree\n', [0, 0, 1, 0]],
  blankLineBetween: ['one\n\ntwo\n', [0, 0, 2, 3]],
  leadingSpace: ['a  pad b\n', [0, 1, 0, 6]],
  trailingSpace: ['a pad  b\n', [0, 2, 0, 7]],
  bothSpaces: ['a   pad   b\n', [0, 1, 0, 10]],
  onlySpaces: ['a    b\n', [0, 1, 0, 5]],
  tab: ['a x\ty b\n', [0, 2, 0, 5]],
  slash: ['a x/y b\n', [0, 2, 0, 5]],
  backslash: ['a x\\y b\n', [0, 2, 0, 5]],
  colon: ['a x:y b\n', [0, 2, 0, 5]],
  starQuestion: ['a x*y?z b\n', [0, 2, 0, 7]],
  quoteAngles: ['a x"y<z>w b\n', [0, 2, 0, 9]],
  dotFirst: ['a .x b\n', [0, 2, 0, 4]],
  backward: ['a x|y b\n', [0, 5, 0, 2]],
};
const state = () => ev(`const e = editor(); return { text: e.getValue(), selections: e.listSelections(), selected: e.getSelection(), notices: notices(), active: app.workspace.getActiveFile() && app.workspace.getActiveFile().path };`);
for (const [name, [text, [al, ac, hl, hc]]] of Object.entries(UNIQUE)) await p.step(`u01-${name}`, async (o) => {
  await p.reseed('Link.md', text); await p.open('Link.md', 'source'); await sleep(300);
  await ev(`document.querySelectorAll('.notice').forEach((n) => n.remove()); editor().setSelection({ line: ${al}, ch: ${ac} }, { line: ${hl}, ch: ${hc} }); return true;`);
  o.before = text; o.selection = await ev(`return editor().getSelection();`);
  o.ran = await ev(`return app.commands.executeCommandById('insert-unique-link');`); await sleep(900);
  Object.assign(o, await state());
  // The name is the minute's: the same text with it written as <name>.
  o.shape = o.text.replace(/\d{12}/g, '<name>');
  o.selectedShape = o.selected.replace(/\d{12}/g, '<name>');
  await sleep(1500); o.disk = p.read('Link.md').replace(/\d{12}/g, '<name>'); o.files = Object.keys(p.tree());
});

// ----- the Note composer -----------------------------------------------------
const SOURCE = 'before\nTAKEN TEXT\nafter\n';
const NAMES = { plain: 'Plain name', closing: 'cx]]y', opening: 'cx[[y', pipe: 'cx|y', hash: 'cx#y', caret: 'cx^y', every: 'cx|y#z]]w^v', spaces: '  padded  ', star: 'cx*y', question: 'cx?y', quote: 'cx"y', dot: '.hidden' };
const prompt = () => ev(`const m = Array.from(document.querySelectorAll('.prompt')).filter(shown)[0]; if (!m) return null; return { value: m.querySelector('input').value, rows: Array.from(m.querySelectorAll('.suggestion-item')).map(txt) };`);
const settle = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.prompt, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(250); } };
const clean = async () => {
  await settle();
  await ev(`for (const f of app.vault.getFiles()) if (!['Home.md', 'Link.md'].includes(f.path)) await app.vault.delete(f); document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`); await sleep(400);
};
for (const [name, typed] of Object.entries(NAMES)) await p.step(`c01-split-${name}`, async (o) => {
  await clean(); await p.reseed('Link.md', SOURCE); await p.open('Link.md', 'source'); await sleep(300);
  await ev(`editor().setSelection({ line: 1, ch: 0 }, { line: 1, ch: 10 }); return true;`);
  o.ran = await ev(`return app.commands.executeCommandById('note-composer:split-file');`); await sleep(700);
  o.typed = typed; await c.typeText(typed, 15); await sleep(600); o.prompt = await prompt();
  await c.pressKey('Enter'); await sleep(1800);
  o.promptAfter = await prompt(); o.notices = await ev(`return notices();`);
  await settle(); await sleep(1200);
  o.tree = p.tree(); o.source = p.read('Link.md');
});
const HEADINGS = { plain: 'Plain head', closing: 'hx]]y', opening: 'hx[[y', pipe: 'hx|y', hash: 'hx#y', caret: 'hx^y', every: 'hx|y#z]]w^v', star: 'hx*y', question: 'hx?y', link: 'hx [[Home]] y', alias: 'hx [[Home|shown]] y' };
for (const [name, head] of Object.entries(HEADINGS)) await p.step(`c01-heading-${name}`, async (o) => {
  await clean(); const text = `intro\n## ${head}\nsection body\n## Next\nafter\n`;
  await p.reseed('Link.md', text); await p.open('Link.md', 'source'); await sleep(300);
  await ev(`editor().setCursor({ line: 1, ch: 3 }); return true;`);
  o.heading = head; o.ran = await ev(`return app.commands.executeCommandById('note-composer:extract-heading');`); await sleep(900);
  o.prompt = await prompt();
  await c.pressKey('Enter'); await sleep(1800);
  o.promptAfter = await prompt(); o.notices = await ev(`return notices();`);
  await settle(); await sleep(1200);
  o.tree = p.tree(); o.source = p.read('Link.md');
});
await clean();
await p.end();
