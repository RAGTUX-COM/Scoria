// When `.obsidian/workspace.json` is written while Obsidian runs, and what a
// signal leaves on disk. A poller stats the file every 25 ms through the whole
// run (mtime, inode, size, and a hash of the bytes on each change), and a
// directory watcher lists every name that changes in `.obsidian`. For each
// action — a note opened in a new tab, a tab closed, dragged along the strip
// and clicked, the wheel in Live Preview and in reading view, a click and
// arrow keys in the text, typing, the left sidebar's handle dragged, both
// sidebars collapsed and expanded, pin and unpin, split right, the view
// switched, the left sidebar's tab switched, a heading folded, three and
// eight layout changes in a row, ten idle seconds with a blinking cursor —
// the file is first left quiet for 3 s, then: was it rewritten, how long
// after the action (from the file's own mtime), were the bytes different,
// how many writes followed within 6 s, did the inode change, and which JSON
// paths differ. Last, a note is opened in a new tab, `TYPED-BEFORE-TERM` is
// typed into it with real keys and 500 ms after the last key (inside the
// second the layout's write waits) the main process (the pid listening on the
// CDP port) is sent a signal: does it exit, does the note on disk hold the
// typing, does `workspace.json` name the new tab; `after-restart` reads what
// the relaunch restores. `SIGNAL` picks the signal (default SIGTERM); `ONLY_SIGNAL=1`
// skips the actions and runs the signal step alone, recorded under
// `run-<SIGNAL>`.
// Phases: fixtures | run | after-restart   (node layout-writes.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execSync } from 'node:child_process';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const SIGNAL = process.env.SIGNAL || 'SIGTERM';
const ONLY_SIGNAL = process.env.ONLY_SIGNAL === '1';
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
all.layoutWrites = all.layoutWrites || {};
const out = { startedAt: new Date().toISOString(), signal: SIGNAL, steps: {}, order: [] };
all.layoutWrites[ONLY_SIGNAL ? `${phase}-${SIGNAL}` : phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const vp = (rel) => path.join(VAULT, rel);
const WS = vp('.obsidian/workspace.json');
const TYPED = 'TYPED-BEFORE-TERM';

if (phase === 'fixtures') {
  for (const n of ['Alpha', 'Beta', 'Gamma', 'Delta', 'Term']) fs.writeFileSync(vp(`${n}.md`), `# ${n}\n\nA line of ${n}.\nAnother line of ${n}.\n`);
  let long = '';
  for (let h = 1; h <= 30; h++) {
    long += `## Section ${h}\n\n`;
    for (let l = 1; l <= 12; l++) long += `Section ${h} line ${l}: some words to fill the row so that the note scrolls.\n\n`;
  }
  fs.writeFileSync(vp('Long.md'), long);
  save();
  process.exit(0);
}

const c = await connect();
const ev = (body) => c.evaluate(body);
out.version = await ev(`return document.title;`);
out.vault = await c.vaultPath();
const tabs = () => ev(`const list = []; app.workspace.iterateRootLeaves((l) => { list.push({ type: l.view.getViewType(), file: l.view.file ? l.view.file.path : null, pinned: !!l.pinned, mode: l.view.getMode ? l.view.getMode() : null, active: l === app.workspace.activeLeaf }); }); return list;`);

if (phase === 'after-restart') {
  await sleep(2500);
  out.tabs = await tabs();
  out.termNoteOnDisk = fs.readFileSync(vp('Term.md'), 'utf8');
  out.termNoteHoldsTyping = out.termNoteOnDisk.includes(TYPED);
  out.workspaceMainFilesAtRelaunch = (() => { const acc = []; const walk = (n) => { if (!n) return; if (n.type === 'leaf') acc.push(n.state && n.state.state ? n.state.state.file || null : null); for (const k of n.children || []) walk(k); }; try { walk(JSON.parse(fs.readFileSync(WS, 'utf8')).main); } catch { /* unreadable */ } return acc; })();
  out.restoredTerm = out.tabs.some((t) => t.file === 'Term.md');
  out.versionAtEnd = await ev(`return document.title;`);
  c.close(); save(); process.exit(0);
}

// ---- the watcher -----------------------------------------------------------
const snap = () => {
  try {
    const st = fs.statSync(WS);
    const buf = fs.readFileSync(WS);
    return { mtimeMs: st.mtimeMs, ino: st.ino, size: st.size, sha: crypto.createHash('sha256').update(buf).digest('hex').slice(0, 16), text: buf.toString('utf8') };
  } catch (e) { return { missing: String(e.code || e) }; }
};
const events = [];     // one per change of mtime, inode or size seen by the poller
const dirEvents = [];  // every name the directory watcher reported
let last = snap();
let lastSeen = Date.now();
const missingPolls = []; // polls that could not stat or read the file
const poll = () => {
  let st;
  try { st = fs.statSync(WS); } catch (e) { missingPolls.push({ t: Date.now(), code: String(e.code || e) }); return; }
  if (st.mtimeMs === last.mtimeMs && st.ino === last.ino && st.size === last.size) return;
  const now = snap();
  if (now.missing) { missingPolls.push({ t: Date.now(), code: now.missing }); return; }
  events.push({ seen: Date.now(), mtimeMs: now.mtimeMs, ino: now.ino, size: now.size, sha: now.sha, sameBytes: now.sha === last.sha, inoChanged: now.ino !== last.ino });
  last = now; lastSeen = Date.now();
};
const timer = setInterval(poll, 25);
let dirWatcher = null;
try { dirWatcher = fs.watch(vp('.obsidian'), (type, name) => { dirEvents.push({ t: Date.now(), type, name }); }); } catch (e) { out.dirWatchError = String(e); }

// Quiet means no write for `ms` counted from this call too: a change made just
// before it has its write still to come.
const quiet = async (ms = 3000, max = 30000) => {
  const from = Date.now();
  while (Date.now() < from + max && Date.now() - Math.max(lastSeen, from) < ms) await sleep(50);
  return Date.now() - Math.max(lastSeen, from) >= ms;
};
const diffPaths = (a, b, p = '', acc = []) => {
  if (acc.length >= 16) return acc;
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) diffPaths(a[k], b[k], p ? `${p}.${k}` : k, acc);
  } else if (JSON.stringify(a) !== JSON.stringify(b)) {
    const s = (v) => { const t = JSON.stringify(v); return t === undefined ? 'absent' : t.slice(0, 60); };
    acc.push(`${p}: ${s(a)} -> ${s(b)}`);
  }
  return acc;
};
const parse = (t) => { try { return JSON.parse(t); } catch { return null; } };
/** The files of the main area's leaves in a workspace.json text (not `lastOpenFiles`, which lists closed ones too). */
const mainFiles = (text) => {
  const acc = [];
  const walk = (n) => { if (!n) return; if (n.type === 'leaf') acc.push(n.state && n.state.state ? n.state.state.file || null : null); for (const k of n.children || []) walk(k); };
  walk((parse(text || '') || {}).main);
  return acc;
};

/** One action, measured. `action` may return facts to keep; `times` in them (ms epoch) are the moments of each change. */
async function measure(name, action, { window = 6000 } = {}) {
  out.order.push(name);
  const r = { ok: true };
  try {
    r.quietBefore = await quiet();
    const before = snap();
    const mark = events.length; const dmark = dirEvents.length; const mmark = missingPolls.length;
    const t0 = Date.now();
    r.info = await action();
    const t1 = Date.now();
    await sleep(window);
    const evs = events.slice(mark);
    const after = snap();
    r.actionTookMs = t1 - t0;
    r.written = evs.length > 0;
    // A poll can land between the truncation and the write and see an empty
    // file that still carries the old mtime: then the moment it was seen counts.
    const at = (e) => (e.mtimeMs >= t0 ? e.mtimeMs : e.seen);
    r.delayMs = evs.length ? Math.round(at(evs[0]) - t0) : null;
    r.delayFromActionEndMs = evs.length ? Math.round(at(evs[0]) - t1) : null;
    r.writes = evs.map((e) => ({ atMs: Math.round(at(e) - t0), staleMtime: e.mtimeMs < t0, seenAtMs: e.seen - t0, sameBytes: e.sameBytes, inoChanged: e.inoChanged, size: e.size }));
    r.writeCount = evs.length;
    r.sawEmptyFile = evs.some((e) => e.size === 0);
    r.missingPolls = missingPolls.slice(mmark).map((m) => ({ atMs: m.t - t0, code: m.code }));
    r.bytesChanged = after.sha !== before.sha;
    r.inode = { before: before.ino, after: after.ino };
    r.changedPaths = r.bytesChanged ? diffPaths(parse(before.text), parse(after.text)) : [];
    const names = {};
    for (const d of dirEvents.slice(dmark)) names[`${d.type} ${d.name}`] = (names[`${d.type} ${d.name}`] || 0) + 1;
    r.dirEvents = names;
    if (r.info && r.info.times) {
      r.changesAtMs = r.info.times.map((t) => t - t0);
      const lastChange = r.info.times[r.info.times.length - 1];
      r.writesAfterLastChangeMs = evs.map((e) => Math.round(e.mtimeMs - lastChange));
    }
  } catch (e) { r.ok = false; r.error = String(e); }
  out.steps[name] = r;
  save();
  console.error(`[layout-writes] ${name}: written=${r.written} delay=${r.delayMs} changed=${r.bytesChanged} writes=${r.writeCount}${r.ok ? '' : ' ERROR ' + r.error}`);
  return r;
}

const cmd = (id) => ev(`app.commands.executeCommandById(${JSON.stringify(id)}); return true;`);
const openInNewTab = (rel) => ev(`const f = app.vault.getAbstractFileByPath(${JSON.stringify(rel)}); const l = app.workspace.getLeaf('tab'); await l.openFile(f); app.workspace.setActiveLeaf(l, { focus: true }); return true;`);
const headerRect = (title) => ev(`const h = Array.from(document.querySelectorAll('.mod-root .workspace-tab-header')).find(e => e.getAttribute('aria-label') === ${JSON.stringify(title)});
  if (!h) return null; const r = h.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 };`);
const strip = () => ev(`return Array.from(document.querySelectorAll('.mod-root .workspace-tab-header')).map(e => e.getAttribute('aria-label'));`);
const clickTab = async (title) => { const r = await headerRect(title); if (!r) throw new Error('no tab ' + title); await c.clickAt(r.cx, r.cy); return r; };
const wheel = async (selector, deltaY, times) => {
  const r = await c.rect(selector);
  if (!r) throw new Error('no ' + selector);
  const top = () => ev(`const e = document.querySelector(${JSON.stringify(selector)}); return e ? e.scrollTop : null;`);
  const before = await top();
  for (let i = 0; i < times; i++) { await c.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: Math.round(r.cx), y: Math.round(r.cy), deltaX: 0, deltaY }); await sleep(60); }
  await sleep(200);
  return { scrollTopBefore: before, scrollTopAfter: await top() };
};
const pidOnPort = () => {
  const port = new URL(process.env.CDP_BASE || 'http://127.0.0.1:9222').port;
  const line = execSync('ss -ltnpH', { encoding: 'utf8' }).split('\n').find((l) => new RegExp(`:${port}\\s`).test(l));
  const m = line && line.match(/pid=(\d+)/);
  return m ? Number(m[1]) : null;
};
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };

// The vault's index lags layoutReady: wait for the fixtures.
for (let i = 0; i < 40; i++) { if (await ev(`return !!app.vault.getAbstractFileByPath('Long.md');`)) break; await sleep(250); }
await ev(`await app.workspace.getLeaf(false).openFile(app.vault.getAbstractFileByPath('Alpha.md')); return true;`);
await sleep(1000);
out.tabsAtStart = await tabs();
out.workspaceAtStart = snap();
delete out.workspaceAtStart.text;

if (!ONLY_SIGNAL) {
  await measure('s01-open-note-in-new-tab-ctrl-click', async () => {
    const r = await c.clickElement('.nav-file-title[data-path="Beta.md"]', { mods: { ctrl: true } });
    await sleep(400);
    return { clicked: !!r, tabs: await strip() };
  });
  // More tabs for what follows (not measured; the next step waits for quiet).
  await openInNewTab('Gamma.md'); await sleep(300);
  await openInNewTab('Delta.md'); await sleep(300);
  await openInNewTab('Long.md'); await sleep(300);
  await clickTab('Delta');
  await measure('s02-close-tab-by-its-x', async () => {
    const before = await strip();
    const r = await c.clickElement('.mod-root .workspace-tab-header.is-active .workspace-tab-header-inner-close-button');
    await sleep(300);
    return { clicked: !!r, before, after: await strip() };
  });
  await measure('s03-move-tab-real-drag', async () => {
    const before = await strip();
    const a = await headerRect(before[0]); const z = await headerRect(before[before.length - 1]);
    const d = await c.dragAndDrop(a.cx, a.cy, z.x + z.w * 0.8, z.cy);
    let droppedAt = Date.now();
    await sleep(300);
    let after = await strip(); let how = 'dragAndDrop';
    if (JSON.stringify(after) === JSON.stringify(before)) {
      how = 'mouse drag (dragAndDrop left the order alone)';
      await c.drag(a.cx, a.cy, z.x + z.w * 0.8, z.cy, { steps: 15 });
      droppedAt = Date.now();
      await sleep(300); after = await strip();
    }
    return { times: [droppedAt], how, started: d.started, dragError: d.error || null, before, after, moved: JSON.stringify(after) !== JSON.stringify(before) };
  });
  await measure('s04-switch-tab-by-header-click', async () => {
    const before = (await tabs()).find((t) => t.active);
    await clickTab('Gamma'); await sleep(200);
    return { before: before && before.file, after: ((await tabs()).find((t) => t.active) || {}).file };
  });
  // Long note, Live Preview.
  await clickTab('Long'); await sleep(500);
  out.longMode = await ev(`const v = app.workspace.activeLeaf.view; return { mode: v.getMode(), source: v.getState().source };`);
  await measure('s05a-wheel-in-live-preview', () => wheel('.workspace-leaf.mod-active .cm-scroller', 400, 5));
  await measure('s06a-click-elsewhere-in-text', async () => {
    const cur = () => ev(`return app.workspace.activeEditor.editor.getCursor();`);
    const before = await cur();
    const r = await ev(`const ls = Array.from(document.querySelectorAll('.workspace-leaf.mod-active .cm-content .cm-line')).filter(e => { const b = e.getBoundingClientRect(); return b.top > 250 && b.bottom < window.innerHeight - 80 && e.textContent.length > 20; });
      const b = ls[Math.floor(ls.length / 2)].getBoundingClientRect(); return { x: b.x + 120, y: b.y + b.height / 2 };`);
    await c.clickAt(r.x, r.y); await sleep(200);
    return { before, after: await cur() };
  });
  await measure('s06b-arrow-keys', async () => {
    const cur = () => ev(`return app.workspace.activeEditor.editor.getCursor();`);
    const before = await cur();
    for (let i = 0; i < 4; i++) { await c.pressKey('ArrowDown'); await sleep(40); }
    for (let i = 0; i < 3; i++) { await c.pressKey('ArrowRight'); await sleep(40); }
    return { before, after: await cur() };
  });
  await measure('s07-type-text', async () => {
    const mtime = fs.statSync(vp('Long.md')).mtimeMs;
    await c.typeText('typed words ', 30);
    await sleep(3000);
    return { noteHoldsTyping: fs.readFileSync(vp('Long.md'), 'utf8').includes('typed words '), noteRewritten: fs.statSync(vp('Long.md')).mtimeMs !== mtime };
  }, { window: 4000 });
  // The caret on a heading first, so the fold itself is the only change measured.
  await ev(`const e = app.workspace.activeEditor.editor; const n = e.getCursor().line; let h = n; while (h > 0 && !e.getLine(h).startsWith('## ')) h--; e.setCursor(h, 3); return h;`);
  await sleep(300);
  await measure('s14-fold-heading', async () => {
    const folds = () => ev(`return document.querySelectorAll('.workspace-leaf.mod-active .cm-content .is-collapsed, .workspace-leaf.mod-active .cm-content .cm-foldPlaceholder').length;`);
    const before = await folds();
    await cmd('editor:toggle-fold'); await sleep(300);
    return { foldMarksBefore: before, foldMarksAfter: await folds() };
  });
  await measure('s12a-to-reading-view', async () => { await cmd('markdown:toggle-preview'); await sleep(300); return { mode: await ev(`return app.workspace.activeLeaf.view.getMode();`) }; });
  await measure('s05b-wheel-in-reading-view', () => wheel('.workspace-leaf.mod-active .markdown-preview-view', 400, 5));
  await measure('s12b-back-to-live-preview', async () => { await cmd('markdown:toggle-preview'); await sleep(300); return { mode: await ev(`return app.workspace.activeLeaf.view.getMode();`) }; });
  await measure('s08-resize-left-sidebar-by-handle', async () => {
    const width = () => ev(`const e = document.querySelector('.workspace-split.mod-left-split'); return e ? e.getBoundingClientRect().width : null;`);
    const before = await width();
    const h = await ev(`const hs = Array.from(document.querySelectorAll('.workspace-split.mod-left-split > .workspace-leaf-resize-handle, .mod-left-split .workspace-leaf-resize-handle')).map(e => e.getBoundingClientRect()).filter(b => b.height > 100);
      const b = hs[0]; return b ? { cx: b.x + b.width / 2, cy: b.y + b.height / 2, w: b.width, h: b.height } : null;`);
    if (!h) throw new Error('no left resize handle');
    const pressedAt = Date.now();
    await c.drag(h.cx, h.cy, h.cx + 90, h.cy, { steps: 15 });
    const releasedAt = Date.now();
    await sleep(200);
    return { times: [releasedAt], handle: h, widthBefore: before, widthAfter: await width(), dragMs: releasedAt - pressedAt };
  });
  const sides = () => ev(`return { left: app.workspace.leftSplit.collapsed, right: app.workspace.rightSplit.collapsed };`);
  for (const [name, id] of [['s09a-collapse-left-sidebar', 'app:toggle-left-sidebar'], ['s09b-expand-left-sidebar', 'app:toggle-left-sidebar'],
    ['s09c-toggle-right-sidebar-1', 'app:toggle-right-sidebar'], ['s09d-toggle-right-sidebar-2', 'app:toggle-right-sidebar']]) {
    await measure(name, async () => { const before = await sides(); await cmd(id); await sleep(300); return { collapsedBefore: before, collapsedAfter: await sides() }; });
  }
  const pinned = () => ev(`return !!app.workspace.activeLeaf.pinned;`);
  await measure('s10a-pin-tab', async () => { const b = await pinned(); await cmd('workspace:toggle-pin'); await sleep(200); return { before: b, after: await pinned() }; });
  await measure('s10b-unpin-tab', async () => { const b = await pinned(); await cmd('workspace:toggle-pin'); await sleep(200); return { before: b, after: await pinned() }; });
  const leftTab = () => ev(`const h = document.querySelector('.mod-left-split .workspace-tab-header.is-active'); return h && h.getAttribute('data-type');`);
  await measure('s13a-left-sidebar-tab-to-search', async () => { const b = await leftTab(); const r = await c.clickElement('.mod-left-split .workspace-tab-header[data-type="search"]'); await sleep(300); return { clicked: !!r, before: b, after: await leftTab() }; });
  await measure('s13b-left-sidebar-tab-to-files', async () => { const b = await leftTab(); const r = await c.clickElement('.mod-left-split .workspace-tab-header[data-type="file-explorer"]'); await sleep(300); return { clicked: !!r, before: b, after: await leftTab() }; });
  // The editor has to hold the focus again for the split to be of this tab.
  await ev(`app.workspace.setActiveLeaf(app.workspace.getLeavesOfType('markdown').find(l => l.view.file && l.view.file.path === 'Long.md'), { focus: true }); return true;`);
  await sleep(300);
  await measure('s11-split-right', async () => {
    const n = () => ev(`return document.querySelectorAll('.mod-root .workspace-tabs').length;`);
    const b = await n(); await cmd('workspace:split-vertical'); await sleep(300); return { groupsBefore: b, groupsAfter: await n() };
  });
  // Debounce: changes in a row, each one a pin toggle (a layout change with no other effect).
  const burst = (count, gapMs) => async () => {
    const times = [];
    for (let i = 0; i < count; i++) {
      if (i) await sleep(gapMs - (Date.now() - times[times.length - 1]));
      times.push(Date.now());
      await cmd('workspace:toggle-pin');
    }
    return { times, pinnedAtEnd: await pinned() };
  };
  await measure('s15a-three-changes-300ms-apart', burst(3, 300));
  await measure('s15b-eight-changes-500ms-apart', burst(8, 500));
  await measure('s15c-four-changes-1500ms-apart', burst(4, 1500));
  // Two toggles that cancel out: is a layout that ends as it began written again?
  await measure('s15d-two-changes-100ms-apart-net-nothing', burst(2, 100));
  // Idle with a blinking cursor: a click in the text, quiet, then ten seconds.
  await ev(`app.workspace.activeEditor.editor.focus(); return true;`);
  await sleep(300);
  await measure('s16-idle-10s-with-blinking-cursor', async () => {
    const f = await ev(`const a = document.activeElement; return { activeElement: a ? a.className : null, cursorLayer: !!document.querySelector('.workspace-leaf.mod-active .cm-cursorLayer, .workspace-leaf.mod-active .cm-cursor'), hasFocus: document.hasFocus() };`);
    await sleep(10000);
    return f;
  }, { window: 500 });
}

// ---- the signal ------------------------------------------------------------
out.versionAtEnd = await ev(`return document.title;`);
out.missingPollCount = missingPolls.length;
out.missingPolls = missingPolls.slice(0, 40).map((m) => ({ at: new Date(m.t).toISOString(), code: m.code }));
{
  out.order.push('s17-signal');
  const r = { ok: true, signal: SIGNAL };
  try {
    const pid = pidOnPort();
    r.pid = pid;
    r.pidCmdline = pid ? fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').replace(/\0/g, ' ').trim() : null;
    if (!pid) throw new Error('no pid listening on the CDP port');
    r.quietBefore = await quiet();
    const before = snap();
    const mark = events.length; const dmark = dirEvents.length;
    r.noteBefore = fs.readFileSync(vp('Term.md'), 'utf8');
    r.workspaceNamedTermBefore = mainFiles(before.text).includes('Term.md');
    // The tab, then the typing at once, then the signal 500 ms after the last
    // key: all inside the second the layout's write waits, so at the signal
    // neither the note nor the layout should be on disk yet (both recorded).
    // (Typing first and opening the tab after it proves nothing about the
    // note: leaving the edited tab saved it within 40 ms, before any signal.)
    const openedAt = Date.now();
    await openInNewTab('Term.md');
    r.editorIsTerm = await ev(`const e = app.workspace.activeEditor.editor; e.focus(); e.setCursor(e.lastLine(), e.getLine(e.lastLine()).length); return app.workspace.activeEditor.file.path;`);
    const firstKeyAt = Date.now();
    await c.typeText(TYPED, 5);
    const typedAt = Date.now();
    await sleep(Math.max(0, 500 - (Date.now() - typedAt)));
    r.noteHeldTypingBeforeSignal = fs.readFileSync(vp('Term.md'), 'utf8').includes(TYPED);
    r.workspaceNamedTermBeforeSignal = mainFiles(snap().text).includes('Term.md');
    const sentAt = Date.now();
    process.kill(pid, SIGNAL);
    r.msFromTabOpenToSignal = sentAt - openedAt;
    r.msFromFirstKeyToSignal = sentAt - firstKeyAt;
    r.msFromLastKeyToSignal = sentAt - typedAt;
    const end = Date.now() + 15000;
    while (Date.now() < end && alive(pid)) await sleep(25);
    r.exited = !alive(pid);
    r.msToExit = r.exited ? Date.now() - sentAt : null;
    await sleep(1500);
    const after = snap();
    r.noteAfter = fs.readFileSync(vp('Term.md'), 'utf8');
    r.noteHoldsTyping = r.noteAfter.includes(TYPED);
    r.workspaceNamesTerm = mainFiles(after.text).includes('Term.md');
    r.workspaceMainFiles = mainFiles(after.text);
    r.workspaceBytesChanged = after.sha !== before.sha;
    r.workspaceWrites = events.slice(mark).map((e) => ({ atMsFromSignal: Math.round(e.mtimeMs - sentAt), atMsFromTabOpen: Math.round(e.mtimeMs - openedAt), seenAtMsFromSignal: e.seen - sentAt, sameBytes: e.sameBytes, inoChanged: e.inoChanged, size: e.size }));
    r.noteMtimeMsFromSignal = Math.round(fs.statSync(vp('Term.md')).mtimeMs - sentAt);
    r.inode = { before: before.ino, after: after.ino };
    r.workspaceParses = parse(after.text || '') !== null;
    const names = {};
    for (const d of dirEvents.slice(dmark)) names[`${d.type} ${d.name}`] = (names[`${d.type} ${d.name}`] || 0) + 1;
    r.dirEvents = names;
    r.obsidianDirAfter = fs.readdirSync(vp('.obsidian'));
  } catch (e) { r.ok = false; r.error = String(e); }
  out.steps['s17-signal'] = r;
  console.error(`[layout-writes] s17 ${SIGNAL}: exited=${r.exited} note=${r.noteHoldsTyping} workspace=${r.workspaceNamesTerm}${r.ok ? '' : ' ERROR ' + r.error}`);
}
clearInterval(timer);
if (dirWatcher) dirWatcher.close();
try { c.close(); } catch { /* the socket went with the process */ }
save();
process.exit(0);
