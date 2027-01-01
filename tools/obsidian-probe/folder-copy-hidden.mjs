// A folder's "Make a copy" (2026-12-25) over what `folder-copy-links.mjs` left
// out: folders whose names start with a dot, symbolic links, and a copy that
// fails half way.
//
//   s01  `Box`: dot folders (one in a plain folder, one inside a dot folder),
//        a link to a file and to a folder inside the vault, the same outside
//        it, an executable file
//   s02  `Cyc`: a link to the folder itself and one to its parent
//   s03  `Half`: a file nobody may read, between two that can be read
//   s04  `Gone`: a link that points at nothing, between two files
//
// Each step records what `lstat` says of every new entry (its kind, a link's
// target, the mode, the text), the notices, the modals and the console.
// The folder outside the vault is made beside it: `$VAULT-outside`.
//
// Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { probe, sleep } from './probe-lib.mjs';

const V = process.env.VAULT || '';
const OUT = `${V}-outside`;
if (process.argv[2] === 'fixtures') {
  const w = (abs, text) => { fs.mkdirSync(path.dirname(abs), { recursive: true }); fs.writeFileSync(abs, text); };
  w(`${OUT}/secret.md`, 'outside the vault\n');
  w(`${OUT}/dir/deep.md`, 'outside, in a folder\n');
  fs.mkdirSync(`${V}/Box`, { recursive: true });
  fs.mkdirSync(`${V}/Cyc/Inner`, { recursive: true });
  const link = (target, rel) => fs.symlinkSync(target, `${V}/${rel}`);
  link('A.md', 'Box/link-near.md');
  link('../Other.md', 'Box/link-up.md');
  link(`${OUT}/secret.md`, 'Box/link-outside.md');
  link('../Elsewhere', 'Box/dir-inside');
  link(`${OUT}/dir`, 'Box/dir-outside');
  fs.mkdirSync(`${V}/Gone`, { recursive: true });
  link('nowhere.md', 'Gone/m.md');
  link('.', 'Cyc/Inner/self');
  link('..', 'Cyc/Inner/up');
}
const FILES = {
  'Other.md': 'Other.\n',
  'Elsewhere/E.md': 'Elsewhere.\n',
  'Box/A.md': 'A.\n',
  'Box/run.sh': '#!/bin/sh\n',
  'Box/.hidden/in.md': 'In a dot folder.\n',
  'Box/.hidden/.deeper/x.md': 'In a dot folder in a dot folder.\n',
  'Box/Plain/.git/config': 'g\n',
  'Box/.dotfile': 'd\n',
  'Cyc/C.md': 'C.\n',
  'Cyc/Inner/I.md': 'I.\n',
  'Gone/a.md': 'a\n',
  'Gone/z.md': 'z\n',
  'Half/a.md': 'a\n',
  'Half/m.md': 'm, not to be read\n',
  'Half/z.md': 'z\n',
};
const p = await probe('folder-copy-hidden', { files: FILES });
const { c, ev } = p;
fs.chmodSync(p.vp('Box/run.sh'), 0o755);
fs.chmodSync(p.vp('Half/m.md'), 0o000);

/** Every entry under `rel` by lstat; links are named, never entered. */
const list = (rel, out = {}) => {
  let names; try { names = fs.readdirSync(p.vp(rel)); } catch (e) { return { ...out, [rel]: String(e.code) }; }
  for (const n of names.sort()) {
    const r = rel ? `${rel}/${n}` : n; if (r === '.obsidian') continue;
    if (Object.keys(out).length > 400) { out['...'] = 'cut at 400'; return out; }
    const s = fs.lstatSync(p.vp(r));
    if (s.isSymbolicLink()) out[r] = { link: fs.readlinkSync(p.vp(r)).replace(V, '$VAULT') };
    else if (s.isDirectory()) { out[r] = 'folder'; list(r, out); }
    else { let text = null; try { text = fs.readFileSync(p.vp(r), 'utf8'); } catch (e) { text = e.code; } out[r] = { mode: (s.mode & 0o777).toString(8), text }; }
  }
  return out;
};
const EXPLORER = '.workspace-leaf-content[data-type="file-explorer"]';
await ev(`window.__errs = []; const e0 = console.error; console.error = (...a) => { window.__errs.push(a.map(String).join(' ').slice(0, 300)); e0(...a); }; window.addEventListener('unhandledrejection', (e) => window.__errs.push('rejection ' + String(e.reason).slice(0, 300))); window.__notes = []; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.querySelectorAll) for (const x of [n, ...n.querySelectorAll('.notice')]) if (x.classList.contains('notice')) window.__notes.push(x.textContent); }).observe(document.body, { childList: true, subtree: true }); return true;`);
const copy = async (folder, o) => {
  const before = list('');
  await ev(`window.__errs.length = 0; window.__notes.length = 0; const v = app.workspace.getLeavesOfType('file-explorer')[0].view; app.workspace.revealLeaf(v.leaf); return true;`); await sleep(500);
  await c.rightClickElement(`${EXPLORER} .nav-folder-title[data-path="${folder}"]`); await sleep(500);
  o.clicked = await p.pickMenu('Make a copy');
  await sleep(4000);
  o.now = await ev(`return { modals: modals(), notices: window.__notes, errors: window.__errs, renaming: Array.from(document.querySelectorAll('.is-being-renamed')).map((e) => e.getAttribute('data-path')) };`);
  const after = list('');
  o.created = Object.fromEntries(Object.entries(after).filter(([k]) => !(k in before)));
  o.originalChanged = Object.keys(before).filter((k) => JSON.stringify(after[k]) !== JSON.stringify(before[k]));
  o.indexed = await ev(`return app.vault.getAllLoadedFiles().map((f) => f.path).filter((x) => x.startsWith(${JSON.stringify(folder)}));`);
  await c.pressKey('Escape'); await sleep(300);
};
await p.step('s01', async (o) => { o.source = list('Box'); await copy('Box', o); });
await p.step('s02', async (o) => { await copy('Cyc', o); });
await p.step('s03', async (o) => { await copy('Half', o); });
await p.step('s04', async (o) => { await copy('Gone', o); });
await p.end();
