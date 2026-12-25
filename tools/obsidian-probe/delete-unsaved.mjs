// What the trashed copy holds when a file is deleted inside the two seconds
// before its edit is saved: a note typed into with real keys and deleted by
// the command, by the Files row's menu, by the tab's More options menu and
// with the "Delete file" question answered; a folder holding the open note; a
// canvas and a base changed through their views. `trashOption` is `local`, so
// the copy is `.trash/<name>` and can be read. For each case: the file's bytes
// right before the delete (the edit must not be in them yet, or the case
// proves nothing), the trashed copy's bytes, and how long after the last key
// the delete was asked for.
// Phases: fixtures | run   (node delete-unsaved.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
all.deleteUnsaved = all.deleteUnsaved || {};
const out = { startedAt: new Date().toISOString(), steps: {}, order: [] };
all.deleteUnsaved[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const vp = (rel) => path.join(VAULT, rel);
const bytes = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch { return null; } };
const NOTE = 'First line.\n';
const CANVAS = '{\n\t"nodes":[\n\t\t{"id":"a1","type":"text","text":"one","x":0,"y":0,"width":250,"height":60}\n\t],\n\t"edges":[]\n}';
const BASE = 'views:\n  - type: table\n    name: Table\n';

if (phase === 'fixtures') {
  for (const n of ['ByCommand', 'ByRowMenu', 'ByTabMenu', 'ByQuestion', 'Permanent']) fs.writeFileSync(vp(`${n}.md`), NOTE);
  fs.mkdirSync(vp('Folder'), { recursive: true });
  fs.writeFileSync(vp('Folder/Inner.md'), NOTE);
  fs.writeFileSync(vp('Board.canvas'), CANVAS);
  fs.writeFileSync(vp('Table.base'), BASE);
  fs.writeFileSync(vp('.obsidian/app.json'), JSON.stringify({ trashOption: 'local', promptDelete: false }, null, 2));
  save();
  process.exit(0);
}

const c = await connect();
const ev = (body) => c.evaluate(body);
out.version = await ev(`return document.title;`);
const open = async (rel) => {
  await ev(`await app.workspace.getLeaf(false).openFile(app.vault.getAbstractFileByPath(${JSON.stringify(rel)})); return true;`);
  await sleep(600);
};
/** Types ` TYPED` at the end of the open note with real keys. */
const typeInNote = async () => {
  await ev(`const e = app.workspace.activeEditor.editor; e.focus(); e.setCursor(e.lastLine(), e.getLine(e.lastLine()).length); return true;`);
  await sleep(200);
  await c.typeText('TYPED', 20);
  return Date.now();
};
const menuItem = async (label) => {
  const r = await ev(`const i = Array.from(document.querySelectorAll('.menu .menu-item')).find(e => e.querySelector('.menu-item-title') && e.querySelector('.menu-item-title').textContent === ${JSON.stringify(label)});
    if (!i) return null; const r = i.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  if (!r) throw new Error('no menu item ' + label);
  await c.clickAt(r.x, r.y);
};
/** One case: `edit` changes the open file and answers when, `del` deletes `gone`. */
async function step(name, { file, gone = file, trashed = `.trash/${path.basename(file)}`, edit, del, wait = 4000 }) {
  out.order.push(name);
  try {
    await open(file);
    const typedAt = await edit();
    const before = bytes(file);
    const editor = await ev(`const v = app.workspace.getLeaf(false).view; return v.getViewData ? v.getViewData() : null;`);
    const askedAt = Date.now();
    await del();
    const end = Date.now() + wait;
    while (Date.now() < end && fs.existsSync(vp(gone))) await sleep(50);
    await sleep(300);
    out.steps[name] = { ok: true, msFromEditToDelete: askedAt - typedAt, fileBeforeDelete: before, viewBeforeDelete: editor,
      stillThere: fs.existsSync(vp(gone)), trashedCopy: bytes(trashed), trashList: fs.existsSync(vp('.trash')) ? fs.readdirSync(vp('.trash')) : null,
      notices: await ev(`return Array.from(document.querySelectorAll('.notice')).map(n => n.innerText);`),
      modal: await ev(`const m = document.querySelector('.modal-container .modal'); return m && m.innerText.slice(0, 300);`) };
    if (out.steps[name].modal) { await c.pressKey('Escape'); await sleep(300); }
  } catch (e) { out.steps[name] = { ok: false, error: String(e) }; }
  save();
}
const trash = (rel) => () => ev(`app.fileManager.promptForDeletion(app.vault.getAbstractFileByPath(${JSON.stringify(rel)})); return true;`);

await step('s01-note-by-command', { file: 'ByCommand.md', edit: typeInNote,
  del: () => ev(`app.commands.executeCommandById('app:delete-file'); return true;`) });
await step('s02-note-by-files-row-menu', { file: 'ByRowMenu.md', edit: typeInNote, del: async () => {
  await c.rightClickElement('.nav-file-title[data-path="ByRowMenu.md"]'); await sleep(250); await menuItem('Delete'); } });
await step('s03-note-by-tab-more-options', { file: 'ByTabMenu.md', edit: typeInNote, del: async () => {
  await c.clickElement('.workspace-leaf.mod-active .view-actions .view-action[aria-label="More options"]'); await sleep(250); await menuItem('Delete file'); } });
await step('s04-folder-holding-open-note', { file: 'Folder/Inner.md', gone: 'Folder', trashed: '.trash/Folder/Inner.md', edit: typeInNote, del: trash('Folder') });
await step('s05-canvas-card-added', { file: 'Board.canvas', del: trash('Board.canvas'), edit: async () => {
  await ev(`const cv = app.workspace.getLeaf(false).view.canvas; cv.createTextNode({ pos: { x: 0, y: 200 }, size: { width: 250, height: 60 }, text: 'TYPED', save: true, focus: false }); cv.requestSave(); return true;`);
  return Date.now(); } });
await step('s06-base-view-data-changed', { file: 'Table.base', del: trash('Table.base'), edit: async () => {
  await ev(`const v = app.workspace.getLeaf(false).view; v.setViewData(${JSON.stringify(BASE + '  - type: table\n    name: TYPED\n')}, false); v.requestSave(); return true;`);
  return Date.now(); } });
// The question asked and answered at once, by a click on its Delete.
await ev(`app.vault.setConfig('promptDelete', true); return true;`);
await step('s07-note-question-answered', { file: 'ByQuestion.md', edit: typeInNote, del: async () => {
  await ev(`app.commands.executeCommandById('app:delete-file'); return true;`); await sleep(300);
  out.question = await ev(`const m = document.querySelector('.modal-container .modal'); return m && m.innerText;`);
  const r = await ev(`const b = Array.from(document.querySelectorAll('.modal-container .modal button')).find(e => e.textContent === 'Delete');
    if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  if (!r) throw new Error('no Delete button');
  await c.clickAt(r.x, r.y); } });
// Deleted for good: nothing is left to read, so only that it went.
await ev(`app.vault.setConfig('promptDelete', false); app.vault.setConfig('trashOption', 'none'); return true;`);
await step('s08-note-deleted-permanently', { file: 'Permanent.md', edit: typeInNote,
  del: () => ev(`app.commands.executeCommandById('app:delete-file'); return true;`) });
out.versionAtEnd = await ev(`return document.title;`);
c.close();
save();
process.exit(0);
