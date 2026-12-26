// How Obsidian puts its files on disk, and what File recovery keeps (2026-12-26).
// Run Obsidian under `strace` (see the README's row: a wrapper named
// `obsidian` early on PATH that execs electron under `strace -f -ttt -y`) so
// every write to the vault is seen as system calls; this script makes the
// writes, stamps each with its moment, and the `summary` phase reads the trace
// back and files each call on a vault path under the step it fell in.
//
//   w01..w07  a config write of each kind (app.json by setConfig, bookmarks.json
//             by addItem, hotkeys.json by setHotkeys + save, types.json by
//             setType), workspace.json after a tab opened, a note saved after
//             real typing, a canvas saved after a card was added: inode before
//             and after, the folder's watch events, and in the trace the open
//             flags, truncation, writes, syncs and renames
//   a01..a04  each of app.json, bookmarks.json, hotkeys.json, types.json
//             rewritten in place by this process (another program) while
//             Obsidian runs, 1.5 s left for it to react, then a change in the
//             app and the file read back: does the outside write survive
//   x01..x02  bookmarks.json and app.json deleted by another program while
//             Obsidian runs: memory, and what the next change writes
//   r01..r12  File recovery: whether a snapshot is taken on every open or by
//             interval, per file or for all, of which text, while typing, on an
//             outside write, of a canvas and a base, across a rename and a
//             delete; Copy's clipboard; and History length: records put into
//             the store 6 and 8 days old, watched through a snapshot, the
//             plugin off and on, and (after-restart) a relaunch
//   r13       a change made inside the interval: when its text reaches the
//             store (polled every 200 ms, SWEEP_WAIT_MS at most, twice)
//   s01       a signal (SIGNAL, default SIGTERM) 0.5 s after typing into a note opened in a new tab: the
//             note and workspace.json on disk, with the trace of both writes
//
// Phases: fixtures | run | after-restart | summary
//   (summary: STRACE_OUT=<trace> node writes-and-recovery.mjs summary, after the run)
import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const vp = (rel) => path.join(VAULT, rel);
const cfg = (name) => vp(`.obsidian/${name}`);
const read = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch (e) { return e.code === 'ENOENT' ? null : 'ERR:' + e.message; } };
const ino = (rel) => { try { return fs.statSync(vp(rel)).ino; } catch { return null; } };
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
const TYPED = 'TYPED-BEFORE-TERM';
const SIGNAL = process.env.SIGNAL || 'SIGTERM';

const CORE = {
  'file-explorer': true, 'global-search': true, switcher: true, backlink: true, canvas: true, 'outgoing-link': true,
  'tag-pane': true, properties: true, 'page-preview': true, 'command-palette': true, 'editor-status': true,
  bookmarks: true, outline: true, 'file-recovery': true, bases: true, workspaces: false, sync: false, publish: false,
};

// ---- summary: the trace read back ------------------------------------------
if (phase === 'summary') {
  const trace = process.env.STRACE_OUT;
  if (!trace) { console.error('STRACE_OUT is required'); process.exit(2); }
  const run = all.run;
  if (!run) { console.error('no run in results'); process.exit(2); }
  const vault = (run.vault || VAULT).replace(/\/+$/, '');
  // Only calls naming a path in the vault (by argument or, through -y, by fd).
  const calls = [];
  const lines = fs.readFileSync(trace, 'utf8').split('\n');
  const pending = new Map(); // pid -> text of an <unfinished ...> call
  for (let line of lines) {
    let m = line.match(/^(\d+)\s+(\d+\.\d+)\s+(.*)$/);
    if (!m) continue;
    const [, pid, ts, rest0] = m;
    let rest = rest0;
    if (/<unfinished \.\.\.>$/.test(rest)) { pending.set(pid, rest.replace(/\s*<unfinished \.\.\.>$/, '')); continue; }
    const res = rest.match(/^<\.\.\. (\w+) resumed>(.*)$/);
    if (res) { rest = (pending.get(pid) || res[1] + '(') + res[2]; pending.delete(pid); }
    if (!rest.includes(vault)) continue;
    const name = (rest.match(/^(\w+)\(/) || [])[1];
    if (!name) continue;
    // Paths in the vault named by the call, relative.
    const paths = Array.from(new Set(Array.from(rest.matchAll(new RegExp(vault.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '/?([^">\\s,]*)', 'g'))).map((x) => x[1] || '.')));
    const ret = (rest.match(/\)\s+=\s+(.*)$/) || [])[1] || null;
    const flags = name === 'openat' ? (rest.match(/, (O_[A-Z_|]+)/) || [])[1] || null : null;
    const size = /^(write|pwrite64)\(/.test(rest) ? Number(ret) : null;
    calls.push({ t: Math.round(Number(ts) * 1000), pid: Number(pid), name, paths, flags, size, ret, text: rest.slice(0, 220) });
  }
  // Leave out reads: an open without a write flag, and the calls that only look.
  const writing = calls.filter((x) => !(x.name === 'openat' && x.flags && !/O_WRONLY|O_RDWR|O_CREAT|O_TRUNC/.test(x.flags)));
  const steps = {};
  const starts = Object.values(run.steps || {}).map((s) => s.t0).filter(Boolean).sort((a, b) => a - b);
  for (const [name, s] of Object.entries(run.steps || {})) {
    if (!s.t0) continue;
    // From the step's start to the next step's start (or the window after its end, if sooner).
    const next = starts.find((t) => t > s.t0) || Infinity;
    const from = s.t0 - 20; const to = Math.min(next, (s.t1 || s.t0) + (s.traceWindowMs || 3000));
    const inStep = writing.filter((x) => x.t >= from && x.t <= to);
    // One line per call, its moment from the step's start.
    steps[name] = inStep.map((x) => `${x.t - s.t0} ms pid ${x.pid} ${x.name} ${x.paths.join(' ')}${x.flags ? ' ' + x.flags : ''}${x.size !== null ? ' ' + x.size + ' B' : ''} = ${x.ret}`);
  }
  const byName = {};
  for (const x of writing) byName[x.name] = (byName[x.name] || 0) + 1;
  const renames = writing.filter((x) => /^rename/.test(x.name)).map((x) => x.text);
  const syncs = writing.filter((x) => /sync/.test(x.name)).map((x) => `${x.name} ${x.paths.join(' ')}`);
  const truncOpens = {};
  for (const x of writing.filter((y) => y.name === 'openat')) { const k = `${x.paths[0]} ${x.flags}`; truncOpens[k] = (truncOpens[k] || 0) + 1; }
  all.summary = { trace: path.basename(trace), vault, callsOnVaultPaths: calls.length, writingCalls: writing.length, byName, renamesInVault: renames, syncsInVault: syncs, opensForWriting: truncOpens, steps };
  save();
  console.error(`[writes-and-recovery] summary: ${calls.length} calls on vault paths, ${renames.length} renames, ${syncs.length} syncs`);
  process.exit(0);
}

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(cfg('app.json'), '{}');
  fs.writeFileSync(cfg('core-plugins.json'), JSON.stringify(CORE, null, 2));
  fs.writeFileSync(cfg('bookmarks.json'), '{\n  "items": []\n}');
  fs.writeFileSync(cfg('hotkeys.json'), '{}');
  fs.writeFileSync(cfg('types.json'), '{\n  "types": {}\n}');
  for (const n of ['Alpha', 'Beta', 'Typed', 'Term', 'R1', 'R2', 'R3', 'R4', 'R5', 'R6', 'R7', 'R8', 'R9', 'Q1']) fs.writeFileSync(vp(`${n}.md`), `# ${n}\n\n${n} v1.\n`);
  fs.writeFileSync(vp('Board.canvas'), JSON.stringify({ nodes: [], edges: [] }));
  fs.writeFileSync(vp('Table.base'), 'views:\n  - type: table\n    name: Table\n');
  all.fixtures = { at: new Date().toISOString() };
  save();
  process.exit(0);
}

const c = await connect();
const ev = (body) => c.evaluate(body);
const out = { startedAt: new Date().toISOString(), version: await ev(`return document.title;`), vault: await c.vaultPath(), steps: {}, order: [] };
if (out.vault.replace(/\/+$/, '') !== VAULT.replace(/\/+$/, '')) { console.error('wrong vault'); process.exit(3); }
// RUN_LABEL keeps a re-run (ONLY_STEPS) beside the full run in one results file.
all[process.env.RUN_LABEL ? `${phase}-${process.env.RUN_LABEL}` : phase] = out;

// The renderer's helpers: the snapshot store read and written directly.
await ev(`
window.__fr = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  db() { return new Promise((ok, no) => { const r = indexedDB.open(app.appId + '-backup'); r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); }); },
  async all() {
    const db = await this.db();
    try {
      return await new Promise((ok, no) => { const t = db.transaction('backups', 'readonly'); const q = t.objectStore('backups').getAll(); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
    } finally { db.close(); }
  },
  async put(rec) {
    const db = await this.db();
    try {
      return await new Promise((ok, no) => { const t = db.transaction('backups', 'readwrite'); const q = t.objectStore('backups').add(rec); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
    } finally { db.close(); }
  },
  async snaps(p) {
    const now = Date.now();
    return (await this.all()).filter((r) => !p || r.path === p).map((r) => ({ path: r.path, agoMs: now - r.ts, data: r.data.length > 60 ? r.data.slice(0, 60) + '…' : r.data }));
  },
  opts() { return JSON.parse(JSON.stringify(app.internalPlugins.getPluginById('file-recovery').instance.options)); },
  async open(p, newTab) {
    const leaf = newTab ? app.workspace.getLeaf('tab') : app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath(p));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    return true;
  },
};
return true;`);
const snaps = (p) => ev(`return await __fr.snaps(${JSON.stringify(p || null)});`);
const count = async (p) => (await snaps(p)).length;
const open = (p, newTab = false) => ev(`return await __fr.open(${JSON.stringify(p)}, ${newTab});`);
const modify = (p, text) => ev(`await app.vault.modify(app.vault.getAbstractFileByPath(${JSON.stringify(p)}), ${JSON.stringify(text)}); return true;`);

/** One step. `fn` returns facts; t0 and t1 bracket it for the trace. */
async function step(name, fn, { traceWindowMs = 3000 } = {}) {
  if (ONLY && !ONLY.test(name)) return;
  out.order.push(name);
  const r = { ok: true, traceWindowMs };
  r.t0 = Date.now();
  try { r.info = await fn(); } catch (e) { r.ok = false; r.error = String(e && e.stack || e); }
  r.t1 = Date.now();
  out.steps[name] = r;
  save();
  console.error(`[writes-and-recovery] ${name}: ${r.ok ? 'ok' : 'FAILED ' + r.error.split('\n')[0]}`);
  return r;
}

// The folder's watch events while a write happens: a temporary name would show here.
const dirEvents = [];
const watchers = [];
for (const d of ['', '.obsidian']) { try { watchers.push(fs.watch(vp(d), (type, name) => dirEvents.push({ t: Date.now(), dir: d || '.', type, name }))); } catch { /* ignore */ } }
const eventsSince = (t) => { const o = {}; for (const e of dirEvents.filter((x) => x.t >= t)) { const k = `${e.type} ${e.dir}/${e.name}`; o[k] = (o[k] || 0) + 1; } return o; };
/** Poll until `rel`'s bytes differ from `prev` (or `ms` pass), then let the write finish. */
const waitChange = async (rel, prev, ms = 4000) => {
  const t = Date.now();
  while (Date.now() - t < ms) { const b = read(rel); if (b !== prev) { await sleep(200); return { changedAfterMs: Date.now() - t - 200, bytes: read(rel) }; } await sleep(20); }
  return { changedAfterMs: null, bytes: read(rel) };
};
/** A write by the app, observed from outside: inode, bytes, the folder's events. */
const observeWrite = async (rel, act, ms = 4000) => {
  const before = { ino: ino(rel), bytes: read(rel) };
  const t = Date.now();
  const how = await act();
  const w = await waitChange(rel, before.bytes, ms);
  await sleep(300);
  return { how, inoBefore: before.ino, inoAfter: ino(rel), sameInode: before.ino === ino(rel), changedAfterMs: w.changedAfterMs, bytesAfter: w.bytes && w.bytes.length > 400 ? w.bytes.slice(0, 400) + '…' : w.bytes, dirEvents: eventsSince(t) };
};

if (phase === 'after-restart') {
  // Pruning at load: the old records put in before the quit, polled for 20 s.
  const at = [];
  for (let i = 0; i < 8; i++) { at.push({ afterLaunchPollMs: i * 2500, old: (await snaps('Old.md')).map((s) => Math.round(s.agoMs / 86400000 * 10) / 10), r1: (await snaps('R1.md')).map((s) => Math.round(s.agoMs / 3600000 * 10) / 10) }); await sleep(2500); }
  out.oldRecordsAfterRelaunch = at;
  out.options = await ev(`return __fr.opts();`);
  out.termNote = read('Term.md');
  out.termHoldsTyping = (out.termNote || '').includes(TYPED);
  out.tabs = await ev(`const l = []; app.workspace.iterateRootLeaves((x) => { l.push(x.view.file ? x.view.file.path : x.view.getViewType()); }); return l;`);
  out.snapshotsOfRestoredTabs = {};
  for (const p of out.tabs.filter((x) => /\.md$/.test(x))) out.snapshotsOfRestoredTabs[p] = (await snaps(p)).map((s) => ({ agoS: Math.round(s.agoMs / 100) / 10, data: s.data }));
  out.versionAtEnd = await ev(`return document.title;`);
  for (const w of watchers) w.close();
  c.close(); save(); process.exit(0);
}

for (let i = 0; i < 40; i++) { if (await ev(`return !!app.vault.getAbstractFileByPath('Table.base');`)) break; await sleep(250); }
await open('Alpha.md');
await sleep(1500);
out.optionsAtStart = await ev(`return __fr.opts();`);
out.snapshotsAtStart = await snaps();

// ---- w: how each kind of file is written -------------------------------------
await step('w01-app-json-setConfig', () => observeWrite('.obsidian/app.json', () => ev(`app.vault.setConfig('readableLineLength', !app.vault.getConfig('readableLineLength')); return 'setConfig readableLineLength';`)));
await step('w02-bookmarks-json-addItem', () => observeWrite('.obsidian/bookmarks.json', () => ev(`app.internalPlugins.plugins.bookmarks.instance.addItem({ type: 'file', ctime: 1798221700149, path: 'Alpha.md' }); return 'addItem Alpha.md';`)));
await step('w03-hotkeys-json-setHotkeys', () => observeWrite('.obsidian/hotkeys.json', () => ev(`app.hotkeyManager.setHotkeys('editor:toggle-italics', [{ modifiers: ['Mod', 'Shift'], key: 'I' }]); app.hotkeyManager.save(); return 'setHotkeys';`)));
await step('w04-types-json-setType', () => observeWrite('.obsidian/types.json', () => ev(`await app.metadataTypeManager.setType('due', 'date'); return 'setType due date';`)));
await step('w05-workspace-json-tab-opened', () => observeWrite('.obsidian/workspace.json', () => open('Beta.md', true), 4000));
await step('w06-note-saved-after-typing', () => observeWrite('Typed.md', async () => {
  await open('Typed.md');
  await ev(`const e = app.workspace.activeEditor.editor; e.focus(); e.setCursor(e.lastLine(), e.getLine(e.lastLine()).length); return true;`);
  await c.typeText(' typed words', 25);
  return 'typed';
}, 5000), { traceWindowMs: 5000 });
await step('w07-canvas-saved-after-card-added', () => observeWrite('Board.canvas', async () => {
  await open('Board.canvas');
  await sleep(800);
  return ev(`const v = app.workspace.activeLeaf.view; v.canvas.createTextNode({ pos: { x: 0, y: 0 }, size: { width: 200, height: 60 }, text: 'probe card' }); v.canvas.requestSave(); return 'createTextNode';`);
}, 5000), { traceWindowMs: 5000 });
await open('Alpha.md');

// ---- a: a config file rewritten from outside, then a change in the app -------
const OUTSIDE = [
  { file: 'app.json', outside: '{\n  "showLineNumber": true,\n  "tabSize": 8,\n  "outsideKey": 1\n}\n',
    mem: `return JSON.stringify([app.vault.getConfig('showLineNumber'), app.vault.getConfig('tabSize')]);`,
    act: `app.vault.setConfig('readableLineLength', !app.vault.getConfig('readableLineLength')); return 'setConfig readableLineLength';`,
    kept: (b) => /"tabSize": 8/.test(b) && /outsideKey/.test(b) && /"showLineNumber": true/.test(b) },
  { file: 'bookmarks.json', outside: '{\n  "items": [\n    {"type": "file", "ctime": 1798221700000, "path": "Beta.md", "outsideField": 1}\n  ]\n}\n',
    mem: `return JSON.stringify(app.internalPlugins.plugins.bookmarks.instance.items.map((i) => i.path));`,
    act: `app.internalPlugins.plugins.bookmarks.instance.addItem({ type: 'file', ctime: 1798221700149, path: 'R9.md' }); return 'addItem R9.md';`,
    kept: (b) => /Beta\.md/.test(b) && /outsideField/.test(b) },
  { file: 'hotkeys.json', outside: '{\n  "editor:toggle-bold": [{"modifiers": ["Mod", "Alt"], "key": "B"}],\n  "outside:command": [{"modifiers": ["Alt"], "key": "Q"}]\n}\n',
    mem: `return JSON.stringify(app.hotkeyManager.customKeys['editor:toggle-bold'] || null);`,
    act: `app.hotkeyManager.setHotkeys('editor:toggle-code', [{ modifiers: ['Mod', 'Shift'], key: 'K' }]); app.hotkeyManager.save(); return 'setHotkeys toggle-code';`,
    kept: (b) => /toggle-bold/.test(b) && /outside:command/.test(b) },
  { file: 'types.json', outside: '{\n  "types": {\n    "prio": "number",\n    "outsideprop": "checkbox"\n  }\n}\n',
    mem: `const m = app.metadataTypeManager; return JSON.stringify([m.getAssignedWidget ? m.getAssignedWidget('prio') : null, m.getAssignedWidget ? m.getAssignedWidget('outsideprop') : null]);`,
    act: `await app.metadataTypeManager.setType('started', 'datetime'); return 'setType started datetime';`,
    kept: (b) => /prio/.test(b) && /outsideprop/.test(b) },
];
let ai = 0;
for (const t of OUTSIDE) {
  ai++;
  await step(`a0${ai}-${t.file.replace('.json', '')}-outside-then-app-change`, async () => {
    await sleep(1500);
    const memBefore = await ev(t.mem);
    const inoBefore = ino(`.obsidian/${t.file}`);
    fs.writeFileSync(cfg(t.file), t.outside); // in place, as most programs write
    const tOutside = Date.now();
    let memFollowedAfterMs = null; let mem = memBefore;
    while (Date.now() - tOutside < 1500) { mem = await ev(t.mem); if (mem !== memBefore && memFollowedAfterMs === null) memFollowedAfterMs = Date.now() - tOutside; await sleep(25); }
    const how = await ev(t.act);
    const w = await waitChange(`.obsidian/${t.file}`, t.outside, 4000);
    await sleep(300);
    const after = read(`.obsidian/${t.file}`);
    return { memBefore, memAfterOutside: mem, memFollowedAfterMs, how, appWroteAfterMs: w.changedAfterMs, fileAfter: after, outsideKept: after ? t.kept(after) : null, inoBefore, inoAfter: ino(`.obsidian/${t.file}`) };
  });
}

// ---- x: a config file deleted by another program -----------------------------
await step('x01-bookmarks-json-deleted-outside', async () => {
  const mem = `return JSON.stringify(app.internalPlugins.plugins.bookmarks.instance.items.map((i) => i.path));`;
  const before = await ev(mem);
  fs.unlinkSync(cfg('bookmarks.json'));
  await sleep(1500);
  const afterDelete = await ev(mem);
  const fileAfterDelete = read('.obsidian/bookmarks.json');
  await ev(`app.internalPlugins.plugins.bookmarks.instance.addItem({ type: 'file', ctime: 1798221700150, path: 'R8.md' }); return true;`);
  const w = await waitChange('.obsidian/bookmarks.json', null, 4000);
  return { memBefore: before, memAfterDelete: afterDelete, fileAfterDelete, nextChangeWroteAfterMs: w.changedAfterMs, fileAfterNextChange: w.bytes };
});
await step('x02-app-json-deleted-outside', async () => {
  const mem = `return JSON.stringify([app.vault.getConfig('showLineNumber'), app.vault.getConfig('tabSize'), app.vault.getConfig('readableLineLength')]);`;
  const before = await ev(mem);
  fs.unlinkSync(cfg('app.json'));
  await sleep(1500);
  const afterDelete = await ev(mem);
  const fileAfterDelete = read('.obsidian/app.json');
  await ev(`app.vault.setConfig('spellcheck', !app.vault.getConfig('spellcheck')); return true;`);
  const w = await waitChange('.obsidian/app.json', null, 4000);
  return { memBefore: before, memAfterDelete: afterDelete, fileAfterDelete, nextChangeWroteAfterMs: w.changedAfterMs, fileAfterNextChange: w.bytes };
});

// ---- r: File recovery ---------------------------------------------------------
const settle = () => sleep(700);
await step('r01-open-twice-within-interval', async () => {
  const opts = await ev(`return __fr.opts();`);
  await open('R1.md'); await settle();
  const afterFirstOpen = await snaps('R1.md');
  await open('Alpha.md'); await settle();
  await open('R1.md'); await settle();
  const afterReopen = await snaps('R1.md');
  await modify('R1.md', '# R1\n\nR1 v2.\n'); await settle();
  const afterModify = await snaps('R1.md');
  return { opts, afterFirstOpen, afterReopen, afterModify };
});
// From here the interval is 3 s (0.05 min), set in memory as the Settings field would.
await ev(`app.internalPlugins.getPluginById('file-recovery').instance.options.intervalMinutes = 0.05; return true;`);
await step('r02-reopen-after-interval-same-text', async () => {
  await open('R2.md'); await settle();
  const first = await snaps('R2.md');
  await open('Alpha.md'); await sleep(3500);
  await open('R2.md'); await settle();
  const afterReopen = await snaps('R2.md');
  await open('Alpha.md'); await sleep(3500);
  await modify('R2.md', '# R2\n\nR2 v1.\n'); await settle(); // the same bytes written again
  const afterSameBytesModify = await snaps('R2.md');
  return { first, afterReopen, afterSameBytesModify };
});
await step('r03-modify-after-interval-which-text', async () => {
  await open('R3.md'); await settle();
  const first = await snaps('R3.md');
  await sleep(3500);
  await modify('R3.md', '# R3\n\nR3 v2.\n'); await settle();
  const afterV2 = await snaps('R3.md');
  await modify('R3.md', '# R3\n\nR3 v3.\n'); await settle();
  const afterV3Soon = await snaps('R3.md');
  await sleep(4000); // nothing done: is there a snapshot by timer?
  const afterIdle = await snaps('R3.md');
  await modify('R3.md', '# R3\n\nR3 v4.\n'); await settle();
  const afterV4 = await snaps('R3.md');
  return { first, afterV2, afterV3Soon, afterIdle, afterV4 };
});
await step('r04-two-files-half-a-second-apart', async () => {
  await open('R5.md'); await sleep(500);
  await open('R6.md'); await settle();
  return { r5: await snaps('R5.md'), r6: await snaps('R6.md') };
});
await step('r05-outside-write-to-a-file-not-open', async () => {
  await open('Alpha.md'); await settle();
  fs.writeFileSync(vp('R4.md'), '# R4\n\nR4 v2 from outside.\n');
  await sleep(1500);
  const afterOutside = await snaps('R4.md');
  await sleep(3500);
  fs.writeFileSync(vp('R4.md'), '# R4\n\nR4 v3 from outside.\n');
  await sleep(1500);
  return { afterOutside, afterSecondOutside: await snaps('R4.md') };
});
await step('r06-typing-for-ten-seconds', async () => {
  await open('R7.md'); await settle();
  const first = await snaps('R7.md');
  await ev(`const e = app.workspace.activeEditor.editor; e.focus(); e.setCursor(e.lastLine(), e.getLine(e.lastLine()).length); return true;`);
  const t = Date.now();
  let i = 0;
  while (Date.now() - t < 10000) { await c.typeText(String(i++ % 10), 0); await sleep(150); }
  await sleep(2500);
  const after = (await ev(`return (await __fr.all()).filter((r) => r.path === 'R7.md').map((r) => ({ ts: r.ts, len: r.data.length, tail: r.data.slice(-12) }));`));
  return { first, typedFromMs: t, typedChars: i, after: after.map((a) => ({ msFromTypingStart: a.ts - t, len: a.len, tail: a.tail })), diskLen: (read('R7.md') || '').length };
}, { traceWindowMs: 13000 });
await step('r07-canvas-and-base', async () => {
  await open('Board.canvas'); await settle();
  const canvasOnOpen = await snaps('Board.canvas');
  await open('Table.base'); await sleep(1200);
  const baseOnOpen = await snaps('Table.base');
  await open('Alpha.md'); await sleep(3500);
  await modify('Table.base', 'views:\n  - type: table\n    name: Table\n    limit: 5\n'); await settle();
  await modify('Board.canvas', JSON.stringify({ nodes: [{ id: 'n1', type: 'text', text: 'x', x: 0, y: 0, width: 100, height: 50 }], edges: [] })); await settle();
  return { canvasOnOpen, baseOnOpen, baseAfterModify: await snaps('Table.base'), canvasAfterModify: await snaps('Board.canvas') };
});
await step('r08-rename-and-delete', async () => {
  const r2Before = await snaps('R2.md');
  await ev(`await app.fileManager.renameFile(app.vault.getAbstractFileByPath('R2.md'), 'R2 renamed.md'); return true;`);
  await settle();
  const r2After = await snaps('R2.md'); const renamedAfter = await snaps('R2 renamed.md');
  const r3Before = await snaps('R3.md');
  await ev(`await app.vault.trash(app.vault.getAbstractFileByPath('R3.md'), false); return true;`);
  await settle();
  return { r2Before: r2Before.length, r2After: r2After.length, renamedAfter, r3Before: r3Before.length, r3AfterDelete: (await snaps('R3.md')).length, r3Exists: read('R3.md') !== null };
});
await step('r09-copy-button-clipboard', async () => {
  await open('R7.md'); await settle();
  await c.writeClipboard('clipboard-before');
  await ev(`document.querySelectorAll('.modal-container').forEach((m) => m.remove()); app.commands.executeCommandById('file-recovery:open'); return true;`);
  await sleep(1200);
  const rows = await ev(`return Array.from(document.querySelectorAll('.modal-container .modal-sidebar-list-item')).map((e) => e.textContent.trim());`);
  const shown = await ev(`const t = document.querySelector('.modal-container textarea.file-recovery-text'); return t ? t.value : null;`);
  const btn = await ev(`const b = Array.from(document.querySelectorAll('.modal-container button')).find((x) => x.textContent.trim() === 'Copy'); if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
  if (btn) await c.clickAt(btn.x, btn.y);
  await sleep(500);
  const clip = await c.readClipboard();
  const notice = await ev(`return Array.from(document.querySelectorAll('.notice')).map((n) => n.textContent);`);
  // Closed by its own button: a modal only taken out of the page keeps its
  // keymap scope, and every later key goes nowhere (the first runs' SIGTERM
  // step typed into nothing so).
  await ev(`const b = document.querySelector('.modal-container .modal-close-button'); if (b) b.click(); return !!b;`);
  await sleep(300);
  return { rows, shownText: shown, clicked: !!btn, clipboard: clip, clipboardEqualsShown: clip === shown, notice };
});
// History length: records put in 6 and 8 days old, keepDays 7.
await step('r10-old-records-put-in', async () => {
  const opts = await ev(`return __fr.opts();`);
  const now = Date.now(); const day = 86400000;
  await ev(`await __fr.put({ path: 'Old.md', ts: ${now - 8 * day}, data: 'eight days' }); await __fr.put({ path: 'Old.md', ts: ${now - 6 * day}, data: 'six days' }); await __fr.put({ path: 'R1.md', ts: ${now - 8 * day}, data: 'R1 eight days' }); await __fr.put({ path: 'Q1.md', ts: ${now - 8 * day}, data: 'Q1 eight days' }); return true;`);
  const at = [];
  for (let i = 0; i < 4; i++) { at.push({ pollMs: i * 2000, old: (await snaps('Old.md')).map((s) => s.data), r1: (await snaps('R1.md')).map((s) => s.data) }); await sleep(2000); }
  return { opts, at };
});
await step('r11-a-new-snapshot-after-old-records', async () => {
  await modify('R5.md', '# R5\n\nR5 v2.\n'); await settle();
  await sleep(1500);
  return { r5: (await snaps('R5.md')).map((s) => s.data), old: (await snaps('Old.md')).map((s) => s.data), r1: (await snaps('R1.md')).map((s) => s.data) };
});
await step('r12-plugin-off-and-on', async () => {
  const p = `app.internalPlugins.getPluginById('file-recovery')`;
  const how = await ev(`const p = ${p}; const r = { disable: typeof p.disable, enable: typeof p.enable }; try { await p.disable(false); r.off = p.enabled; await __fr.sleep(500); await p.enable(false); r.on = p.enabled; } catch (e) { r.error = String(e); } return r;`);
  await sleep(3000);
  const interval = await ev(`return __fr.opts();`);
  // The plugin reloaded its options from file-recovery.json (none: the defaults).
  return { how, optionsAfter: interval, old: (await snaps('Old.md')).map((s) => s.data), r1: (await snaps('R1.md')).map((s) => s.data) };
});

// A change inside the interval is not lost: when is it snapshotted? Q1 is
// opened (a snapshot), changed 300 ms later (inside the 3 s interval), and the
// store polled every 200 ms until that text is in it; then changed again at
// once, and polled again. Q1 also has an 8-day-old record (r10): does a new
// snapshot of the same path prune it?
await step('r13-change-inside-the-interval', async () => {
  await ev(`app.internalPlugins.getPluginById('file-recovery').instance.options.intervalMinutes = 0.05; return true;`);
  const timeOrigin = await ev(`return performance.timeOrigin;`);
  await open('Q1.md'); await settle();
  const first = (await snaps('Q1.md')).map((s) => s.data);
  const landings = [];
  for (const v of ['v2', 'v3']) {
    const text = `# Q1\n\nQ1 ${v}.\n`;
    const changedAt = Date.now();
    await modify('Q1.md', text);
    let landedAt = null;
    while (Date.now() - changedAt < Number(process.env.SWEEP_WAIT_MS || 150000)) {
      const all = await ev(`return (await __fr.all()).filter((r) => r.path === 'Q1.md').map((r) => ({ ts: r.ts, data: r.data }));`);
      const hit = all.find((r) => r.data === text);
      if (hit) { landedAt = hit.ts; break; }
      await sleep(200);
    }
    const others = landedAt ? (await ev(`return (await __fr.all()).filter((r) => Math.abs(r.ts - ${landedAt || 0}) < 50 && r.path !== 'Q1.md').map((r) => r.path);`)) : [];
    landings.push({ version: v, landedMsAfterChange: landedAt ? landedAt - changedAt : null, landedMsAfterWindowStart: landedAt ? Math.round(landedAt - timeOrigin) : null, othersAtTheSameMoment: others });
  }
  return { first, landings, q1: (await snaps('Q1.md')).map((s) => s.data), old: (await snaps('Old.md')).map((s) => s.data), r1: (await snaps('R1.md')).map((s) => s.data) };
}, { traceWindowMs: 1000 });

// ---- s: SIGTERM after typing ----------------------------------------------------
out.versionBeforeSignal = await ev(`return document.title;`);
out.snapshotsBeforeSignal = (await snaps()).map((s) => `${s.path} ${Math.round(s.agoMs / 1000)} s ago: ${JSON.stringify(s.data)}`);
await step('s01-signal-after-typing', async () => {
  const port = new URL(process.env.CDP_BASE || 'http://127.0.0.1:9222').port;
  const line = execSync('ss -ltnpH', { encoding: 'utf8' }).split('\n').find((l) => new RegExp(`:${port}\\s`).test(l));
  const pid = Number(((line || '').match(/pid=(\d+)/) || [])[1]) || null;
  if (!pid) throw new Error('no pid on the CDP port');
  await sleep(2500);
  const wsBefore = read('.obsidian/workspace.json');
  await open('Term.md', true);
  await ev(`const e = app.workspace.activeEditor.editor; e.focus(); e.setCursor(e.lastLine(), e.getLine(e.lastLine()).length); return true;`);
  await c.typeText(TYPED, 5);
  // The renderer may lag the keys (it does under strace): wait until the editor holds them all.
  let editorHeldTypingAfterMs = null;
  const keysSent = Date.now();
  while (Date.now() - keysSent < 5000) { if (await ev(`return app.workspace.activeEditor.editor.getValue().includes(${JSON.stringify(TYPED)});`)) { editorHeldTypingAfterMs = Date.now() - keysSent; break; } await sleep(10); }
  const typedAt = Date.now();
  await sleep(500);
  const noteBeforeSignal = read('Term.md');
  const sentAt = Date.now();
  process.kill(pid, SIGNAL);
  const alive = () => { try { process.kill(pid, 0); return true; } catch { return false; } };
  while (Date.now() - sentAt < 15000 && alive()) await sleep(25);
  const exitedAfterMs = alive() ? null : Date.now() - sentAt;
  await sleep(1000);
  const ws = read('.obsidian/workspace.json');
  return { signal: SIGNAL, pid, editorHeldTypingAfterMs, msFromLastKey: sentAt - typedAt, sentAt, noteHeldTypingBeforeSignal: (noteBeforeSignal || '').includes(TYPED), exitedAfterMs, noteHoldsTyping: (read('Term.md') || '').includes(TYPED), workspaceChanged: ws !== wsBefore, workspaceNamesTerm: (ws || '').includes('Term.md') };
}, { traceWindowMs: 3000 });
for (const w of watchers) w.close();
try { c.close(); } catch { /* gone with the process */ }
save();
process.exit(0);
