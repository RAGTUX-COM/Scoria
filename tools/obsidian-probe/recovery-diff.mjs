// File recovery's Show changes (Parity gate day 3, D37): how the diff folds
// the lines that did not change. The snapshot interval is 0
// (`file-recovery.json`), so every open and every change takes a snapshot.
// For each case a note is opened (its snapshot of `a`), rewritten through
// `app.vault.modify` (a snapshot of `b`), and then `file-recovery:open` is run
// on it, the newest snapshot picked, Show changes switched on with a real
// click, and `div.file-recovery-diff` read: every child's classes and text,
// and its outerHTML. Then every fold row is clicked, one after another, and
// the diff read again. The first run (interval 5) found that Show changes
// compares a snapshot with the one before it, not with the file now.
//
// Cases, `a` the snapshot and `b` the file afterwards, lines `L1`..`Ln`:
//   mid      30 lines, line 15 changed
//   first    30 lines, line 1 changed
//   last     30 lines, line 30 changed
//   gap-K    30 lines, lines 8 and 8+K changed (K = 2..10), and 40 lines
//            for K = 11..18: when two changes share their context
//   at-K     12 lines, line K changed (K = 2..8): the smallest run folded,
//            for the singular
//   add      20 lines, a line put in after line 10
//   del      20 lines, line 10 taken out
//   same     20 lines, nothing changed
//   blank    20 lines with blank ones, a blank line taken out
//   short    3 lines, the middle one changed
//
//   s00  context: version
//   s01  every case: the diff, then each fold row clicked
//   s02  `mid` again: what the modal compares (the snapshot against the
//        file now, or against the snapshot before it) once the file has a
//        second snapshot
//
// ONLY_STEPS=<regex> narrows the run (never the fixtures), CASES=<regex>
// the cases of s01. Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
const ONLY_CASES = process.env.CASES ? new RegExp(process.env.CASES) : null;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
if (!['fixtures', 'run'].includes(phase)) { console.error('phase must be fixtures|run'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);

const lines = (n) => Array.from({ length: n }, (_, i) => `L${i + 1}`);
const change = (n, at) => lines(n).map((l, i) => (at.includes(i + 1) ? `${l} changed` : l));
const text = (ls) => ls.join('\n') + '\n';
const CASES = {};
CASES.mid = [lines(30), change(30, [15])];
CASES.first = [lines(30), change(30, [1])];
CASES.last = [lines(30), change(30, [30])];
for (let k = 2; k <= 10; k++) CASES[`gap-${k}`] = [lines(30), change(30, [8, 8 + k])];
for (let k = 11; k <= 18; k++) CASES[`gap-${k}`] = [lines(40), change(40, [8, 8 + k])];
for (let k = 2; k <= 8; k++) CASES[`at-${k}`] = [lines(12), change(12, [k])];
CASES.add = [lines(20), [...lines(10), 'Inserted', ...lines(20).slice(10)]];
CASES.del = [lines(20), lines(20).filter((l) => l !== 'L10')];
CASES.same = [lines(20), lines(20)];
const blanky = ['# Title', '', 'Para one.', '', 'Para two.', '', '', 'Para three.', ...lines(12)];
CASES.blank = [blanky, blanky.filter((_, i) => i !== 6)];
CASES.short = [lines(3), change(3, [2])];

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({
    'file-explorer': true, 'global-search': true, switcher: true, 'command-palette': true, 'file-recovery': true,
  }, null, 2));
  fs.writeFileSync(vp('.obsidian/file-recovery.json'), JSON.stringify({ intervalMinutes: 0, keepDays: 7 }, null, 2));
  for (const [name, [a]] of Object.entries(CASES)) fs.writeFileSync(vp(`${name}.md`), text(a));
  fs.writeFileSync(vp('Other.md'), 'Other.\n');
  process.exit(0);
}

const T0 = Date.now();
const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
const out = { startedAt: new Date().toISOString(), steps: {}, order: [] };
all[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
save();

async function step(name, fn, ms = 600000) {
  if (ONLY && !ONLY.test(name)) return null;
  out.order.push(name);
  const t = Date.now();
  let timer;
  const timeout = new Promise((_, rej) => { timer = setTimeout(() => rej(new Error('step timeout')), ms); });
  try { const v = await Promise.race([fn(), timeout]); out.steps[name] = { ok: true, ms: Date.now() - t, ...(v && typeof v === 'object' ? v : { value: v }) }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  finally { clearTimeout(timer); }
  save();
  console.error(`[recovery-diff] ${name}: ${out.steps[name].ok ? 'ok' : 'FAILED ' + out.steps[name].error.split('\n')[0]}`);
  return out.steps[name];
}

const c = await connect();
const want = VAULT.replace(/\/+$/, '');
const got = (await c.vaultPath()).replace(/\/+$/, '');
if (got !== want) { console.error(`wrong vault: ${got}`); process.exit(3); }
const ev = (s) => c.evaluate(s);

const OPEN = (p) => `
  const ls = []; app.workspace.iterateRootLeaves((l) => ls.push(l));
  for (const l of ls.slice(1)) l.detach();
  const leaf = ls[0] || app.workspace.getLeaf(false);
  let f = null; for (let i = 0; i < 40 && !f; i++) { f = app.vault.getAbstractFileByPath(${JSON.stringify(p)}); if (!f) await new Promise(r => setTimeout(r, 150)); }
  await leaf.openFile(f);
  app.workspace.setActiveLeaf(leaf, { focus: true });
  await new Promise(r => setTimeout(r, 700));`;

// The diff as drawn: each child of `.file-recovery-diff` with its classes,
// text and what it holds.
const READ = `
  const d = document.querySelector('.modal-container .file-recovery-diff');
  if (!d) return null;
  const cs = getComputedStyle(d);
  const kids = Array.from(d.children).map((e, i) => ({ i, tag: e.tagName.toLowerCase(), cls: e.getAttribute('class'), text: e.textContent,
    kids: Array.from(e.children).map(k => ({ tag: k.tagName.toLowerCase(), cls: k.getAttribute('class'), text: k.textContent })).slice(0, 6),
    clickable: getComputedStyle(e).cursor, aria: e.getAttribute('aria-label') }));
  const st = (sel) => { const e = d.querySelector(sel); if (!e) return null; const c = getComputedStyle(e); const r = e.getBoundingClientRect();
    return { color: c.color, background: c.backgroundColor, cursor: c.cursor, fontSize: c.fontSize, fontFamily: c.fontFamily, textAlign: c.textAlign, padding: c.padding,
      border: c.borderTop + ' / ' + c.borderBottom, height: Math.round(r.height), whiteSpace: c.whiteSpace }; };
  const styles = { view: st('.diff-view'), collapsed: st('.diff-collapsed'), same: st('.diff-line:not(.mod-left):not(.mod-right)'), left: st('.diff-line.mod-left'), right: st('.diff-line.mod-right') };
  return { display: cs.display, html: d.outerHTML.slice(0, 20000), kids, styles };`;

async function openModal(p) {
  await ev(`${OPEN(p)} return true;`);
  await ev(`document.querySelectorAll('.modal-container').forEach(m => m.remove()); app.commands.executeCommandById('file-recovery:open'); return true;`);
  await sleep(1000);
  const rows = await ev(`return Array.from(document.querySelectorAll('.modal-container .modal-sidebar-list-item')).map(e => { const r = e.getBoundingClientRect(); return { text: e.textContent.trim(), active: e.classList.contains('is-active'), cx: r.x + r.width / 2, cy: r.y + r.height / 2 }; });`);
  if (rows.length) { await c.clickAt(rows[0].cx, rows[0].cy); await sleep(600); }
  const box = await ev(`const b = document.querySelector('.modal-container .modal-setting-titlebar-toggle .checkbox-container'); if (!b) return null; const r = b.getBoundingClientRect(); return { cx: r.x + r.width / 2, cy: r.y + r.height / 2, on: b.classList.contains('is-enabled') };`);
  if (box && !box.on) { await c.clickAt(box.cx, box.cy); await sleep(800); }
  return { rows, toggle: box, toggleAfter: await ev(`const b = document.querySelector('.modal-container .modal-setting-titlebar-toggle .checkbox-container'); return b ? b.className : null;`) };
}

// Every child that looks like a fold row (its text says "folded", or it is
// neither a removed nor an added nor a plain line), clicked in turn.
async function unfoldAll() {
  const steps = [];
  for (let n = 0; n < 12; n++) {
    const fold = await ev(`
      const d = document.querySelector('.modal-container .file-recovery-diff'); if (!d) return null;
      const e = Array.from(d.querySelectorAll('*')).find(x => /folded/i.test(x.textContent) && !Array.from(x.children).some(k => /folded/i.test(k.textContent)));
      if (!e) return null; e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect();
      return { text: e.textContent, cls: e.getAttribute('class'), cx: r.x + r.width / 2, cy: r.y + r.height / 2 };`);
    if (!fold) break;
    await c.clickAt(fold.cx, fold.cy); await sleep(500);
    const after = await ev(READ);
    steps.push({ clicked: fold, after });
    if (after && after.kids.some(k => k.text === fold.text) && steps.length > 1 && steps[steps.length - 2].clicked.text === fold.text) break;
  }
  return steps;
}

await step('s00-context', async () => ev(`return { version: (window.electron && electron.ipcRenderer.sendSync('version')) || null };`));

await step('s01-cases', async () => {
  const res = {};
  for (const [name, [, b]] of Object.entries(CASES)) {
    if (ONLY_CASES && !ONLY_CASES.test(name)) continue;
    const p = `${name}.md`;
    try {
      // Opening takes the snapshot of `a`; then the file becomes `b`.
      await ev(`${OPEN(p)} return true;`);
      await sleep(1200);
      await ev(`await app.vault.modify(app.vault.getAbstractFileByPath(${JSON.stringify(p)}), ${JSON.stringify(text(b))}); return true;`);
      await sleep(1500);
      await ev(`${OPEN('Other.md')} return true;`);
      await sleep(300);
      const modal = await openModal(p);
      const diff = await ev(READ);
      const unfolded = await unfoldAll();
      res[name] = { modal, diff, unfolded };
    } catch (e) { res[name] = { error: String(e) }; }
    await ev(`document.querySelectorAll('.modal-container').forEach(m => m.remove()); return true;`);
    save();
  }
  return { cases: res };
});

await step('s02-second-snapshot', async () => {
  // A second snapshot of `mid` needs the interval to have passed: set it to
  // 0 and open the file again, then change it once more.
  const p = 'mid.md';
  await ev(`const i = app.internalPlugins.getPluginById('file-recovery').instance; i.options.intervalMinutes = 0; return true;`);
  await ev(`${OPEN('first.md')} return true;`);
  await ev(`${OPEN(p)} return true;`);
  await sleep(500);
  const third = change(30, [15, 25]);
  await ev(`await app.vault.modify(app.vault.getAbstractFileByPath(${JSON.stringify(p)}), ${JSON.stringify(text(third))}); return true;`);
  await sleep(600);
  const res = { modal: await openModal(p) };
  res.newest = await ev(READ);
  const rows = res.modal.rows;
  if (rows.length > 1) { await c.clickAt(rows[rows.length - 1].cx, rows[rows.length - 1].cy); await sleep(700); res.oldest = await ev(READ); }
  await ev(`document.querySelectorAll('.modal-container').forEach(m => m.remove()); return true;`);
  return res;
});

c.close();
process.exit(0);
