// What Obsidian does when a file changes on disk while its view holds an edit
// that is not saved yet: a note in Live Preview and in Source mode, a canvas
// and a base. Every trial has a file of its own. The edit is made with real
// input (keys in the note, a card dragged, a column dragged wider); then this
// process, which is not Obsidian, writes, deletes or recreates the file at a
// chosen time after the last input. Until a trial ends the disk is read every
// 4 ms here and the view, the notices and the vault's events every 10 ms in
// the renderer, both on the machine's one clock, so each trial says itself
// whether the edit was still unsaved when the outside write landed
// (`unsavedAtOutside`) and what came after, in ms from the last input.
//
// Phases: fixtures | run | after-restart. `REPEATS` (default 3) repeats each
// case, three times as often about the autosave; `ONLY_STEPS=<regex>` picks cases by `kind/case` and keeps the other
// cases' results. The last trial of each phase quits Obsidian with the edit
// unsaved: `QUITS` lists them, `kind:case` for `run` and for `after-restart`
// (default `live:none,live:different`); their results add up over runs.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const { VAULT, RESULTS } = process.env;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const REPEATS = Number(process.env.REPEATS || 3);
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
const QUITS = (process.env.QUITS || 'live:none,live:different').split(',');
const vp = (rel) => path.join(VAULT, rel);
const read = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch { return null; } };

if (phase === 'fixtures') {
  fs.mkdirSync(vp('Rows'), { recursive: true });
  fs.writeFileSync(vp('Rows/One.md'), '---\nstatus: open\n---\nOne.\n');
  fs.writeFileSync(vp('Rows/Two.md'), '---\nstatus: done\n---\nTwo.\n');
  process.exit(0);
}

// ---- the files -------------------------------------------------------------
const note = (first, middle, last) => `# Title\n\n${first}\n\n${middle}\n\n${last}\n`;
const [F, M, L] = ['First line alpha.', 'Middle line bravo.', 'Last line charlie.'];
const card = (id, text, x, y) => `\t\t{"id":"${id}","type":"text","text":"${text}","x":${x},"y":${y},"width":250,"height":80}`;
const canvas = (...cards) => `{\n\t"nodes":[\n${cards.join(',\n')}\n\t],\n\t"edges":[]\n}`;
const [A, B] = [card('a', 'Card A', 0, 0), card('b', 'Card B', 0, 300)];
const base = (size, extra = '') =>
  `filters:\n  and:\n    - file.folder == "Rows"\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - status\n${size ? `    columnSize:\n      file.name: ${size}\n` : ''}${extra}`;

// `prior` is the seed; `outside` what the other program writes, by case.
const NOTE = {
  ext: 'md', prior: note(F, M, L),
  outside: {
    different: note(F, M, 'Last line charlie, OUTSIDE.'),          // a later line
    'different-above': note('First line, OUTSIDE, alpha.', M, L),  // an earlier line: the caret must move
    'same-spot': note(F, M + ' OUTSIDE', L),                       // an insertion where the edit was typed
    'same-rewritten': note(F, 'Wholly other words OUTSIDE.', L),   // the line the edit is in, rewritten
    'same-removed': `# Title\n\n${F}\n\n${L}\n`,                   // the line the edit is in, gone
    unrelated: 'OUTSIDE wrote something with nothing in common.\n',
    emptied: '',
  },
};
const KINDS = {
  live: { ...NOTE, mode: 'live' },
  source: { ...NOTE, mode: 'source' },
  canvas: {
    ext: 'canvas', prior: canvas(A, B),
    outside: {
      different: canvas(A, card('b', 'Card B OUTSIDE', 0, 300)),
      'same-spot': canvas(card('a', 'Card A', -200, -120), B),
      'same-removed': canvas(B),
      unrelated: canvas(card('z', 'OUTSIDE', 0, 0)),
      emptied: '', broken: '{"nodes":[ OUTSIDE',
    },
  },
  base: {
    ext: 'base', prior: base(0),
    outside: {
      different: base(0, '  - type: table\n    name: OUTSIDE\n'),
      'same-spot': base(333),
      'same-removed': 'views:\n  - type: table\n    name: OUTSIDE\n',
      unrelated: 'views:\n  - type: cards\n    name: OUTSIDE\n',
      emptied: '', broken: 'views: [ OUTSIDE\n  - : {',
    },
  },
};

// ---- the session -----------------------------------------------------------
let out = {};
try { out = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { /* a first run */ }
out.probe = 'outside-change-unsaved';
out.sessions = out.sessions || [];
out.trials = out.trials || [];
// One trial a line: the file is long and is read by eye and by grep.
const lines = (a) => a.map((x) => JSON.stringify(x)).join(',\n');
const save = () => fs.writeFileSync(RESULTS, `{\n"probe": ${JSON.stringify(out.probe)},\n"sessions": [\n${lines(out.sessions)}\n],\n"trials": [\n${lines(out.trials)}\n]\n}\n`);

const c = await connect();
if ((await c.vaultPath()).replace(/\/+$/, '') !== VAULT.replace(/\/+$/, '')) { console.error('wrong vault'); process.exit(3); }
const inWindow = () => c.evaluate(`return { version: (document.title.match(/Obsidian [\\d.]+/) || [document.title])[0], installer: (navigator.userAgent.match(/obsidian\\/[\\d.]+/i) || [null])[0], focused: document.hasFocus() };`);
// The updater's switch, from the data folder of the run, which is therefore required.
const updateDisabled = () => { try { return JSON.parse(fs.readFileSync(path.join(process.env.USER_DATA_DIR, 'obsidian.json'), 'utf8')).updateDisabled === true; } catch { return false; } };
const context = async () => ({ ...await inWindow(), updateDisabled: updateDisabled() });
await c.send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 950, deviceScaleFactor: 1, mobile: false });
await c.send('Emulation.setFocusEmulationEnabled', { enabled: true });
await sleep(1000);
const session = { phase, startedAt: new Date().toISOString(), atStart: await context() };
if (!session.atStart.updateDisabled) { console.error('USER_DATA_DIR/obsidian.json does not say updateDisabled'); process.exit(4); }
out.sessions.push(session); save();

/** Log every distinct state of the file's views, every notice and every vault event of the file. */
const recorder = (file) => c.evaluate(`
  if (window.__rec) window.__rec.stop();
  const file = ${JSON.stringify(file)}; const views = [], notices = [], events = [];
  const state = () => { const o = []; app.workspace.iterateRootLeaves((l) => { const v = l.view;
    const has = !!v.file && v.file.path === file;
    const e = has && v.editor;
    let text = null; if (has) { try { text = e ? e.getValue() : v.getViewData(); } catch (x) { text = 'threw: ' + x.message; } }
    o.push({ type: v.getViewType(), file: v.file ? (has ? 'the file' : v.file.path) : null, text, caret: e ? e.posToOffset(e.getCursor()) : undefined }); }); return o; };
  let last = null;
  const tick = () => { const s = state(); const k = JSON.stringify(s); if (k !== last) { last = k; views.push([Date.now(), s]); } };
  const seen = new Set(document.querySelectorAll('.notice'));
  const mo = new MutationObserver(() => { for (const n of document.querySelectorAll('.notice')) if (!seen.has(n)) { seen.add(n); notices.push([Date.now(), n.textContent, Array.from(n.querySelectorAll('button, a')).map((b) => b.textContent)]); } });
  mo.observe(document.body, { childList: true, subtree: true });
  const refs = ['modify', 'delete', 'create', 'rename'].map((n) => app.vault.on(n, (f) => { if (f.path === file) events.push([Date.now(), n]); }));
  const timer = setInterval(tick, 10); tick();
  window.__rec = { views, notices, events, stop: () => { clearInterval(timer); mo.disconnect(); refs.forEach((r) => app.vault.offref(r)); } };
  return true;`);
const recorded = () => c.evaluate(`const r = window.__rec; return { views: r.views, notices: r.notices, events: r.events, modal: Array.from(document.querySelectorAll('.modal')).map((m) => m.textContent.slice(0, 300)) };`);

/** Every distinct content the file has on disk, with the time it was first read. */
function watchDisk(file) {
  const seen = [[Date.now(), read(file)]];
  const timer = setInterval(() => { const t = read(file); if (t !== seen[seen.length - 1][1]) seen.push([Date.now(), t]); }, 4);
  return { seen, stop: () => clearInterval(timer) };
}

let n = 0;
const runId = Date.now().toString(36);
async function openFresh(kind, panes) {
  const k = KINDS[kind];
  const file = `T-${runId}-${++n}.${k.ext}`;
  fs.writeFileSync(vp(file), k.prior);
  await c.evaluate(`
    const end = Date.now() + 8000; let f;
    while (!(f = app.vault.getAbstractFileByPath(${JSON.stringify(file)})) && Date.now() < end) await new Promise((r) => setTimeout(r, 30));
    if (!f) throw new Error('not indexed');
    document.querySelectorAll('.notice').forEach((x) => x.click());
    const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); });
    for (const l of ls.slice(1)) l.detach();
    const show = async (leaf) => { if (${JSON.stringify(k.mode || '')}) await leaf.setViewState({ type: 'markdown', active: true, state: { file: f.path, mode: 'source', source: ${k.mode === 'source'} } }); else await leaf.openFile(f, { active: true }); };
    await show(ls[0]);
    if (${panes} === 2) await show(app.workspace.createLeafBySplit(ls[0], 'vertical'));
    app.workspace.setActiveLeaf(ls[0], { focus: true });
    return true;`);
  await sleep(700);
  return file;
}
/** Make the one edit with real input. Returns the time the last event was in. */
async function edit(kind, text = ' LOCAL') {
  if (KINDS[kind].mode) {
    await c.evaluate(`const e = app.workspace.activeLeaf.view.editor; const i = e.getValue().split('\\n').findIndex((l) => l.startsWith('Middle')); e.setCursor({ line: i, ch: e.getLine(i).length }); e.focus(); return true;`);
    await c.typeText(text, 8);
  } else if (kind === 'canvas') {
    const r = await c.evaluate(`const r = app.workspace.activeLeaf.view.canvas.nodes.get('a').nodeEl.getBoundingClientRect(); return { x: r.x + r.width / 4, y: r.y + r.height / 2 };`);
    await c.drag(r.x, r.y, r.x + 90, r.y + 50, { steps: 6, pauseMs: 20 });
  } else {
    const r = await c.evaluate(`const e = document.querySelector('.workspace-leaf.mod-active .bases-table-header-resizer'); if (!e) throw new Error('no resizer'); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`);
    await c.drag(r.x, r.y, r.x + 90, r.y, { steps: 5, pauseMs: 10 });
  }
  return Date.now();
}
const until = async (t) => { const d = t - Date.now(); if (d > 0) await sleep(d); };
/** The active view's text now, null when it does not show the file. */
const viewText = (file) => c.evaluate(`const v = app.workspace.activeLeaf && app.workspace.activeLeaf.view; return v && v.file && v.file.path === ${JSON.stringify(file)} ? (v.editor ? v.editor.getValue() : v.getViewData()) : null;`);

const act = (file, op) => {
  if (op.do === 'delete') fs.unlinkSync(vp(file));
  else if (op.do === 'rename-over') { const tmp = `${VAULT}-outside.tmp`; fs.writeFileSync(tmp, op.text); fs.renameSync(tmp, vp(file)); }
  else fs.writeFileSync(vp(file), op.text);
};

/**
 * One trial. `ops` run at `at` ms after the last input of the edit; `twice`
 * saves a first edit and makes a second; `close` closes the tab at that time;
 * `quit` closes the window at that time; `typing` goes on typing over the ops;
 * `undo` 'once' is one undo and one redo, true all of them and back, false none.
 */
async function trial(kind, name, { ops = [], panes = 1, twice = false, close = null, quit = null, typing = null, settle = 4500, undo = true }) {
  const t = { kind, case: name };
  const file = await openFresh(kind, panes);
  if (twice) { await edit(kind); await sleep(3500); t.savedFirst = read(file); }
  const prior = read(file);
  await recorder(file);
  const disk = watchDisk(file);
  const tFirst = Date.now();
  const t0 = await edit(kind, twice ? ' SECOND' : ' LOCAL');
  t.editTook = t0 - tFirst;
  t.ops = [];
  const typed = typing ? c.typeText(typing, 40) : null;
  for (const op of ops) {
    await until(t0 + op.at);
    const o = { do: op.do || 'write', text: op.text };
    const before = read(file);
    act(file, op);
    o.at = Date.now() - t0;
    if (!t.ops.length) t.unsavedAtOutside = before === prior;
    t.ops.push(o);
  }
  if (typed) await typed;
  if (quit !== null) {
    await until(t0 + quit);
    const r = await recorded();
    t.quitAt = Date.now() - t0;
    t.notices = r.notices.map(([at, ...x]) => [at - t0, ...x]);
    t.viewAtQuit = r.views[r.views.length - 1][1];
    t.diskAtQuit = read(file);
    await c.quit();
    t.goneAt = Date.now() - t0;
    await sleep(500);
    disk.stop();
    t.disk = disk.seen.map(([at, x]) => [at - t0, x]);
    t.diskEnd = read(file);
    return t;
  }
  if (close !== null) {
    await until(t0 + close);
    await c.evaluate(`app.commands.executeCommandById('workspace:close'); return true;`);
    t.closedAt = Date.now() - t0;
  }
  await until(t0 + (ops.length ? ops[ops.length - 1].at : 0) + settle);
  const r = await recorded();
  t.notices = r.notices.map(([at, ...x]) => [at - t0, ...x]);
  t.events = r.events.map(([at, x]) => [at - t0, x]);
  if (r.modal.length) t.modal = r.modal;
  // From the last state before the first op on; the typing itself is not kept.
  const vs = r.views.map(([at, s]) => [at - t0, s]);
  const cut = Math.max(0, vs.findLastIndex(([at]) => at <= (t.ops.length ? t.ops[0].at : 0)));
  t.views = typing ? [vs[cut], vs[vs.length - 1]] : vs.slice(cut);
  t.disk = disk.seen.map(([at, x]) => [at - t0, x]);
  t.diskEnd = read(file);
  let last = await viewText(file);
  if (undo === 'once') {
    await c.pressKey('z', { ctrl: true }); await sleep(250); t.undo = [await viewText(file)];
    await c.pressKey('y', { ctrl: true }); await sleep(250); t.redo = [await viewText(file)];
    await sleep(3000); t.diskAfterRedo = read(file);
  } else if (undo && close === null && last !== null) {
    t.undo = []; t.redo = [];
    for (let i = 0; i < 6; i++) {
      await c.pressKey('z', { ctrl: true }); await sleep(250);
      const now = await viewText(file);
      if (now === last) break;
      t.undo.push(now); last = now;
    }
    for (let i = 0; i < t.undo.length; i++) { await c.pressKey('y', { ctrl: true }); await sleep(250); t.redo.push(await viewText(file)); }
    // Everything undone once more, and what is saved then.
    for (let i = 0; i < t.undo.length; i++) { await c.pressKey('z', { ctrl: true }); await sleep(120); }
    await sleep(3000);
    t.diskAfterUndo = read(file);
  }
  disk.stop();
  await c.evaluate(`window.__rec.stop(); return true;`);
  return t;
}

async function record(kind, name, opts, repeats = REPEATS) {
  const id = `${kind}/${name}`;
  if (/@(18|19|20)/.test(name)) repeats *= 3; // the race with the autosave
  const isQuit = opts.quit !== undefined;
  if (ONLY && !isQuit && !ONLY.test(id)) return;
  // A case run again replaces its trials; the quits, one a launch, add up.
  if (!isQuit) out.trials = out.trials.filter((t) => !(t.kind === kind && t.case === name));
  for (let i = 0; i < repeats; i++) {
    let t;
    try { t = await trial(kind, name, opts.vary ? opts.vary(i) : opts); } catch (e) { t = { kind, case: name, error: String((e && e.message) || e) }; }
    out.trials.push(t); save();
    console.error(`${id} #${i + 1}: ${t.error || JSON.stringify({ unsaved: t.unsavedAtOutside, notices: t.notices && t.notices.map((x) => x[1]), disk: t.diskEnd })}`);
  }
}

/** The phase's last trial: the window is asked to close 300 ms after the edit, or after the outside write. */
const finish = async (which) => {
  session.atEnd = await context(); session.finishedAt = new Date().toISOString(); save();
  const [kind, name] = which.split(':');
  const ops = name === 'none' ? [] : name === 'deleted' ? [{ at: 300, do: 'delete' }] : [{ at: 300, text: KINDS[kind].outside[name] }];
  await record(kind, `quit-${name}`, { ops, quit: ops.length ? 600 : 300 }, 1);
  process.exit(0);
};

if (phase === 'after-restart') await finish(QUITS[1] || QUITS[0]);

for (const [kind, k] of Object.entries(KINDS)) {
  const { different } = k.outside;
  const del = (at) => ({ at, do: 'delete' });
  // The control: nobody else writes. When does the edit reach the disk?
  await record(kind, 'none', {});
  for (const [name, text] of Object.entries(k.outside)) await record(kind, `${name}@500`, { ops: [{ at: 500, text }] });
  await record(kind, 'different@50', { ops: [{ at: 50, text: different }] });
  await record(kind, 'different@1500', { ops: [{ at: 1500, text: different }] });
  // About the moment the autosave fires.
  for (const at of [1850, 1900, 1950, 1980, 2010]) await record(kind, `different@${at}`, { ops: [{ at, text: different }], undo: false });
  // The same more finely, 24 times: the save is due 2 s after the edit's first input.
  await record(kind, 'different-as-autosave-fires', { vary: (i) => ({ ops: [{ at: (k.mode ? 1925 : 1990) + (i % 8) * 4, text: different }], undo: false }) }, 24);
  // The edit saved a while before, for comparison: nothing is unsaved.
  await record(kind, 'different@2600', { ops: [{ at: 2600, text: different }] });
  // One undo and one redo (Ctrl+Y) of what the outside write did to the view.
  await record(kind, 'undo-redo-once', { ops: [{ at: 500, text: different }], undo: 'once' });
  // The write most programs make: a new file renamed over the old one.
  await record(kind, 'different-renamed-over@500', { ops: [{ at: 500, do: 'rename-over', text: different }] });
  // The bytes the view was opened with, written again.
  await record(kind, 'same-bytes@500', { ops: [{ at: 500, text: k.prior }] });
  // A first edit saved, a second not, and the file put back to what it was before the first.
  await record(kind, 'put-back@500', { twice: true, ops: [{ at: 500, text: k.prior }] });
  await record(kind, 'two-outside-writes', { ops: [{ at: 300, text: different }, { at: 900, text: k.outside['same-spot'] }] });
  await record(kind, 'deleted@500', { ops: [del(500)] });
  await record(kind, 'deleted-recreated-same-at-once', { ops: [del(500), { at: 520, text: k.prior }] });
  await record(kind, 'deleted-recreated-other-at-once', { ops: [del(500), { at: 520, text: different }] });
  await record(kind, 'deleted-recreated-same-in-delay', { ops: [del(300), { at: 1300, text: k.prior }] });
  await record(kind, 'deleted-recreated-other-in-delay', { ops: [del(300), { at: 1300, text: different }] });
  await record(kind, 'deleted-recreated-same-late', { ops: [del(500), { at: 4500, text: k.prior }] });
  await record(kind, 'deleted-recreated-other-late', { ops: [del(500), { at: 4500, text: different }] });
  await record(kind, 'two-panes-none', { panes: 2 });
  await record(kind, 'two-panes-different@500', { panes: 2, ops: [{ at: 500, text: different }] });
  await record(kind, 'two-panes-same-spot@500', { panes: 2, ops: [{ at: 500, text: k.outside['same-spot'] }] });
  await record(kind, 'two-panes-deleted@500', { panes: 2, ops: [del(500)] });
  await record(kind, 'tab-closed-none', { close: 400 });
  await record(kind, 'tab-closed-after-different', { ops: [{ at: 300, text: different }], close: 700 });
  await record(kind, 'tab-closed-at-once-after-different', { ops: [{ at: 300, text: different }], close: 300 });
  if (k.mode) await record(kind, 'typing-on', { ops: [{ at: 150, text: different }], typing: ' and more words typed' });
}
await finish(QUITS[0]);
