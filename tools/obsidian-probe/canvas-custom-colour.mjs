// The canvas's custom colour, the eighth swatch of *Set color*, and what an
// image card's Swap file... does to its size, for the last gaps of #48:
//
//   - the swatch: its markup, its computed paint at rest and once a custom
//     colour is set, and what a press on it opens;
//   - the control driven with a real pointer (XTEST's, since the
//     popup is a window of its own that CDP does not reach): which events it
//     raises, when the card, the file and the history take the colour, live
//     or on close, and what Escape does;
//   - the bytes: where `color` goes in the node, its form, what an edge, a
//     group and a mixed selection take, and what else in the file changes;
//   - Swap file... over images of several shapes, over a note, and the
//     history's depth after each.
//
// Phases: fixtures | run   (node canvas-custom-colour.mjs <phase>)
// Run with OBSIDIAN_ARGS=--ozone-platform=x11 and DISPLAY on a private
// headless sway's Xwayland, `xdotool` and `grim` on PATH (the pointer and
// keys, the pictures); SHOTS names the folder the pictures go to.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { execFileSync } from 'node:child_process';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const only = process.env.ONLY_STEPS ? process.env.ONLY_STEPS.split(',') : null;
const { VAULT, RESULTS, SHOTS } = process.env;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
if (!['fixtures', 'run'].includes(phase)) { console.error('phase must be fixtures|run'); process.exit(2); }

const T0 = Date.now();
const load = () => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } };
const all = load();
all.canvasCustomColour = all.canvasCustomColour || {};
const out = all.canvasCustomColour[phase] && only ? all.canvasCustomColour[phase] : { startedAt: new Date().toISOString(), steps: {}, order: [] };
all.canvasCustomColour[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1) + '\n'); };
save();

async function step(name, fn) {
  if (only && !only.includes(name)) return out.steps[name];
  if (!out.order.includes(name)) out.order.push(name);
  const t = Date.now();
  try { const v = await fn(); out.steps[name] = { ok: true, ms: Date.now() - t, ...(v && typeof v === 'object' && !Array.isArray(v) ? v : { value: v }) }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  save();
  console.error(`[${name}] ${out.steps[name].ok ? 'ok' : 'FAIL'} ${out.steps[name].ms}ms`);
  return out.steps[name];
}

const vp = (rel) => path.join(VAULT, rel);
const bytes = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch (e) { return e.code === 'ENOENT' ? null : 'ERR:' + e.message; } };

function png(w, h, rgb) {
  const crc = (buf) => { let c = ~0; for (const b of buf) { c ^= b; for (let i = 0; i < 8; i++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1)); } return (~c) >>> 0; };
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const ck = Buffer.alloc(4); ck.writeUInt32BE(crc(td)); return Buffer.concat([len, td, ck]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, () => rgb).flat())]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

// In Obsidian's own formatting, one object a line, so a save's diff is the
// edit's. `kept` is a key Obsidian does not know.
const lines = (a) => a.map((o) => '\t\t' + JSON.stringify(o)).join(',\n');
const NODES = [
  { id: 'g1', type: 'group', x: -40, y: 560, width: 520, height: 260, label: 'Group' },
  { id: 't1', type: 'text', text: 'plain', x: 0, y: 0, width: 250, height: 120, kept: { a: 1 } },
  { id: 't2', type: 'text', text: 'red', x: 400, y: 0, width: 250, height: 120, color: '1' },
  { id: 't3', type: 'text', text: 'hex', x: 800, y: 0, width: 250, height: 120, color: '#AbC123' },
  { id: 't4', type: 'text', text: 'short', x: 1200, y: 0, width: 250, height: 120, color: '#0f0' },
  ...['wide', 'tall', 'square', 'small', 'big', 'note', 'near'].map((n, i) => ({ id: 'i' + n, type: 'file', file: 'pic.png', x: i * 400, y: 1000, width: 260, height: 195 })),
  { id: 'n2i', type: 'file', file: 'Other.md', x: 3000, y: 1000, width: 300, height: 260 },
  // Not at its image's proportions, by hand.
  { id: 'hand', type: 'file', file: 'pic.png', x: 3400, y: 1000, width: 300, height: 320 },
];
const EDGES = [{ id: 'e1', fromNode: 't1', fromSide: 'right', toNode: 't2', toSide: 'left', label: 'kept' }];
const FILE = 'Colour.canvas';
const TEXT = `{\n\t"nodes":[\n${lines(NODES)}\n\t],\n\t"edges":[\n${lines(EDGES)}\n\t]\n}`;

if (phase === 'fixtures') {
  await step('fixtures', async () => {
    fs.mkdirSync(vp('.obsidian'), { recursive: true });
    fs.writeFileSync(vp(FILE), TEXT);
    fs.writeFileSync(vp('Other.md'), '# Other\n\nA note.\n');
    fs.writeFileSync(vp('pic.png'), png(64, 48, [255, 136, 0]));
    fs.writeFileSync(vp('wide.png'), png(400, 100, [40, 90, 200]));
    fs.writeFileSync(vp('tall.png'), png(100, 400, [0, 200, 0]));
    fs.writeFileSync(vp('square.png'), png(80, 80, [200, 0, 0]));
    fs.writeFileSync(vp('small.png'), png(7, 3, [200, 0, 200]));
    fs.writeFileSync(vp('big.png'), png(1900, 700, [0, 200, 200]));
    fs.writeFileSync(vp('near.png'), png(65, 48, [90, 90, 90]));
    return { file: TEXT };
  });
  process.exit(0);
}

const c = await connect();
const vault = await c.vaultPath();
const norm = (s) => s.replace(/[\\/]+$/, '').toLowerCase();
if (norm(vault) !== norm(VAULT)) { console.error('wrong vault open: ' + vault); c.close(); process.exit(3); }
const ev = (s) => c.evaluate(s);
const version = () => ev(`return document.title + ' | ' + navigator.userAgent.replace(/^.*?(obsidian)/, '$1');`);
out.versionAtStart = await version();

const C = `const leaf = app.workspace.getLeavesOfType('canvas')[0]; if (!leaf) throw new Error('no canvas leaf'); const cv = leaf.view.canvas; const at = (id) => cv.nodes.get(id) || cv.edges.get(id);`;
const waitWrite = async (before, ms = 6000) => {
  const t = Date.now(); let now = bytes(FILE);
  while (now === before && Date.now() - t < ms) { await sleep(50); now = bytes(FILE); }
  return { text: now, changed: now !== before, afterMs: Date.now() - t };
};
const lineDiff = (a, b) => {
  const A = (a || '').split('\n'), B = (b || '').split('\n');
  return { removed: A.filter((l) => !B.includes(l)), added: B.filter((l) => !A.includes(l)) };
};
const history = () => ev(`${C} const h = cv.history; return { current: h.current, len: h.data.length };`);
const data = (id) => ev(`${C} return at(${JSON.stringify(id)}).getData();`);
const select = async (ids) => { await ev(`${C} cv.deselectAll(); for (const id of ${JSON.stringify(ids)}) cv.select(at(id)); return true;`); await sleep(400); };
const look = async (x, y, z = 0) => { await ev(`${C} cv.setViewport(${x}, ${y}, ${z}); return true;`); await sleep(500); };
const press = async (sel) => { const r = await c.rect(sel); if (!r) return null; await c.clickAt(r.cx, r.cy); await sleep(500); return r; };
const setColour = async (ids) => {
  await select(ids);
  const r = await ev(`const b = Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).find(e => e.getAttribute('aria-label') === 'Set color'); if (!b) return null; const x = b.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
  if (!r) throw new Error('no Set color');
  await c.clickAt(r.cx, r.cy); await sleep(500);
};
const swatches = () => ev(`const p = document.querySelector('.canvas-color-picker-custom'); const row = p && p.parentElement; if (!row) return null;
  return { rowCls: row.className, items: Array.from(row.children).map(e => { const s = getComputedStyle(e); const b = e.getBoundingClientRect(); const i = e.querySelector('input') || (e.nodeName === 'INPUT' ? e : null);
    return { tag: e.nodeName, cls: e.className, style: e.getAttribute('style'), label: e.getAttribute('aria-label'), w: b.width, h: b.height, bg: s.backgroundColor, bgImage: s.backgroundImage.slice(0, 400), border: s.border, shadow: s.boxShadow, radius: s.borderRadius,
      input: i ? { type: i.type, value: i.value, cls: i.className, opacity: getComputedStyle(i).opacity, w: i.getBoundingClientRect().width, h: i.getBoundingClientRect().height } : null }; }) };`);
const state = () => ev(`return { menu: !!document.querySelector('.canvas-menu'), row: !!document.querySelector('.canvas-color-picker-custom'), input: (document.querySelector('.canvas-color-picker-custom input, input.canvas-color-picker-custom') || {}).value || null, colorInputs: document.querySelectorAll('input[type=color]').length, focus: document.activeElement && (document.activeElement.nodeName + '.' + document.activeElement.className) };`);
// A log of what the input raises, and of every change of the card's colour.
const watch = (id) => ev(`${C} window.__log = []; const t0 = performance.now(); const L = (what, x) => window.__log.push({ t: Math.round(performance.now() - t0), what, ...x });
  if (window.__off) window.__off();
  const h = (e) => { if (e.target && e.target.type === 'color') L(e.type, { value: e.target.value, trusted: e.isTrusted }); };
  for (const n of ['input', 'change', 'click', 'blur']) document.addEventListener(n, h, true);
  let last = at(${JSON.stringify(id)}).getData().color, hl = cv.history.current;
  const iv = setInterval(() => { const o = at(${JSON.stringify(id)}); if (!o) return; const k = o.getData().color; if (k !== last) { last = k; L('card', { color: k }); } if (cv.history.current !== hl) { hl = cv.history.current; L('history', { current: hl }); } }, 10);
  window.__off = () => { clearInterval(iv); for (const n of ['input', 'change', 'click', 'blur']) document.removeEventListener(n, h, true); };
  return true;`);
const log = () => ev(`return window.__log;`);
// The popup is Chromium's own window: the X server's pointer and keys reach
// it (XTEST under the headless sway's Xwayland), CDP's do not.
const x11 = (...a) => { try { return execFileSync('xdotool', a.map(String), { encoding: 'utf8' }).trim(); } catch (e) { return 'ERR ' + e.message; } };
const moveTo = async (p) => { x11('mousemove', Math.round(p[0]), Math.round(p[1])); await sleep(60); };
const down = () => x11('mousedown', 1);
const up = () => x11('mouseup', 1);
const wclick = async (p) => { await moveTo(p); await sleep(80); down(); await sleep(60); up(); await sleep(200); };
const key = (k) => x11('key', k);
const shot = (name) => { if (!SHOTS) return null; fs.mkdirSync(SHOTS, { recursive: true }); try { execFileSync('grim', [path.join(SHOTS, name + '.png')]); return name; } catch (e) { return String(e.message); } };

await step('open', async () => {
  await ev(`const f = app.vault.getAbstractFileByPath(${JSON.stringify(FILE)}); const leaf = app.workspace.getLeaf(false); await leaf.openFile(f); app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`);
  await sleep(2500);
  return { changedByOpening: lineDiff(TEXT, bytes(FILE)), history: await history(), win: await ev(`return { w: innerWidth, h: innerHeight, sx: screenX, sy: screenY, dpr: devicePixelRatio };`) };
});

// ---- the swatches, by the colour the card has --------------------------------
await step('swatches', async () => {
  const res = {};
  await look(600, 200, -0.5);
  for (const id of ['t1', 't2', 't3', 't4', 'e1', 'g1']) { await setColour([id]); res[id] = await swatches(); }
  await setColour(['t1']); shot('swatches-plain');
  await setColour(['t3']); shot('swatches-hex');
  await setColour(['t1', 't3']); res.mixed = await swatches();
  return res;
});

// ---- which swatch a mixed selection marks, and the floating rows' icons -------
await step('mixed-and-icons', async () => {
  const res = { active: {}, icons: {} };
  await look(600, 400, -0.8);
  for (const ids of [['t1', 't2'], ['t2', 't1'], ['t2', 't3'], ['t3', 't2'], ['t1', 't3'], ['t3', 't1']]) {
    await setColour(ids);
    res.active[ids.join('+')] = await ev(`return Array.from(document.querySelectorAll('.canvas-color-picker-item.is-active')).map(e => e.className);`);
  }
  const icons = () => ev(`return Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).map(e => [e.getAttribute('aria-label'), (e.querySelector('svg') || { getAttribute() { return null; } }).getAttribute('class')]);`);
  for (const [name, ids] of Object.entries({ text: ['t1'], group: ['g1'], edge: ['e1'], several: ['t1', 't2'] })) { await select(ids); res.icons[name] = await icons(); }
  await look(3150, 1100, -0.5); await select(['n2i']); res.icons.note = await icons();
  await select(['hand']); res.icons.image = await icons();
  return res;
});

// ---- the control -------------------------------------------------------------
// Chromium's own popup, a window of its own whose corner is the swatch's
// bottom left. The offsets are from the swatch, read off the picture.
const open = async (ids, watched) => {
  await setColour(ids); await watch(watched || ids[0]);
  const r = await press('.canvas-color-picker-custom'); await sleep(700);
  if (!r) throw new Error('no custom swatch');
  // The popup hears a press only once the pointer has been seen over it.
  for (const d of [40, 60, 80, 100]) await moveTo([r.x + d, r.y + 60 + d / 4]);
  await sleep(300);
  return { square: (s, v) => [r.x + 2 + s * 231, r.y + 19 + (1 - v) * 137], hue: (k) => [r.x + 90 + k * 128, r.y + 179], out: [r.x - 60, r.y + 300] };
};

// The first popup of a session hears no pointer under Xwayland; later ones do.
await step('warm-up', async () => {
  await look(600, 200, -0.5); const before = bytes(FILE);
  await open(['t1']); key('Escape'); await sleep(500);
  const res = { log: await log(), state: await state(), diff: lineDiff(before, bytes(FILE)) };
  await ev(`${C} cv.deselectAll(); return true;`);
  return res;
});

await step('drag', async () => {
  await look(600, 200, -0.5);
  const before = bytes(FILE); const h0 = await history();
  const p = await open(['t1']); shot('picker-open');
  const opened = { state: await state(), log: await log(), data: await data('t1') };
  // Pressed and moved, then held still with the button down.
  await moveTo(p.square(0.2, 0.9)); down(); await sleep(100);
  for (let i = 0; i <= 10; i++) await moveTo(p.square(0.2 + i * 0.05, 0.9 - i * 0.02));
  await sleep(200);
  const midDrag = { data: await data('t1'), history: await history(), swatches: (await swatches()).items.at(-1), log: await log() };
  const heldWrite = await waitWrite(before, 4000);
  up(); await sleep(300); shot('picker-dragged');
  const released = { data: await data('t1'), history: await history(), state: await state() };
  const releasedWrite = await waitWrite(heldWrite.text, 4000);
  // A second pick with the popup still open.
  await wclick(p.hue(0.5)); await sleep(300);
  const second = { data: await data('t1'), history: await history() };
  const secondWrite = await waitWrite(releasedWrite.text, 4000);
  // Shut by a press on the background.
  const n = (await log()).length;
  await wclick(p.out); await sleep(500);
  const closed = { data: await data('t1'), history: await history(), state: await state(), selection: await ev(`${C} return Array.from(cv.selection).map(o => o.id);`) };
  const closedWrite = await waitWrite(secondWrite.text, 4000);
  return { h0, opened, midDrag, inputs: (await log()).filter((e) => e.what === 'input').length, held: { changed: heldWrite.changed, afterMs: heldWrite.afterMs, diff: lineDiff(before, heldWrite.text) }, released,
    releasedWrite: { changed: releasedWrite.changed, diff: lineDiff(heldWrite.text, releasedWrite.text) }, second,
    secondWrite: { changed: secondWrite.changed, afterMs: secondWrite.afterMs, diff: lineDiff(releasedWrite.text, secondWrite.text) }, closed,
    closedWrite: { changed: closedWrite.changed, diff: lineDiff(secondWrite.text, closedWrite.text) }, log: await log(), logAtClose: n, wholeDiff: lineDiff(before, closedWrite.text) };
});

await step('undo', async () => {
  const before = bytes(FILE); const res = [];
  for (let i = 0; i < 6; i++) {
    await ev(`${C} cv.undo(); return true;`); await sleep(200);
    res.push({ color: (await data('t1')).color ?? null, history: await history() });
  }
  const w = await waitWrite(before);
  return { res, equalsStart: w.text === TEXT, diffFromStart: lineDiff(TEXT, w.text) };
});

// ---- the ways out ---------------------------------------------------------------
const tryOut = async (id, act) => {
  await look(600, 200, -0.5);
  const before = bytes(FILE); const h0 = await history(); const start = (await data(id)).color ?? null;
  const p = await open([id]);
  await act(p); await sleep(500);
  const w = await waitWrite(before, 4000);
  const res = { start, h0, h1: await history(), color: (await data(id)).color ?? null, state: await state(), selection: await ev(`${C} return Array.from(cv.selection).map(o => o.id);`), log: await log(), diff: lineDiff(before, w.text), afterMs: w.afterMs };
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(300);
  return res;
};
await step('escape-after-pick', () => tryOut('t2', async (p) => { await wclick(p.square(0.6, 0.6)); await sleep(200); key('Escape'); }));
await step('enter-after-pick', () => tryOut('t2', async (p) => { await wclick(p.square(0.3, 0.8)); await sleep(200); key('Return'); }));
await step('escape-untouched', () => tryOut('t1', async () => { key('Escape'); }));
await step('outside-untouched', () => tryOut('t1', async (p) => { await wclick(p.out); }));
await step('hex-card', () => tryOut('t3', async (p) => { await wclick(p.square(0.97, 0.97)); await sleep(200); key('Escape'); }));

// ---- an edge, a group, several objects --------------------------------------------
await step('others', async () => {
  const res = {};
  for (const ids of [['e1'], ['g1'], ['t1', 't4', 'e1']]) {
    await look(600, 400, -0.8);
    const before = bytes(FILE); const h0 = await history();
    const p = await open(ids);
    await wclick(p.square(0.8, 0.5)); await sleep(200); key('Escape'); await sleep(400);
    const w = await waitWrite(before);
    res[ids.join('+')] = { h0, h1: await history(), diff: lineDiff(before, w.text), log: await log() };
    await ev(`${C} cv.deselectAll(); return true;`);
  }
  return res;
});
// A preset over a custom colour, and whether the row of swatches stays open.
await step('preset-over-custom', async () => {
  await look(600, 200, -0.5);
  const before = bytes(FILE); await setColour(['t3']); await press('.canvas-color-picker-item.mod-canvas-color-4');
  const st = await state(); const w = await waitWrite(before);
  return { state: st, diff: lineDiff(before, w.text) };
});

// ---- Swap file... and the image's proportions ----------------------------------------
const swap = async (id, query) => {
  const n = await data(id); await look(n.x + n.width / 2, n.y + n.height / 2, 0);
  const before = bytes(FILE); const h0 = await history(); const was = await data(id);
  await select([id]);
  if (await ev(`return !!document.querySelector('.modal-container');`)) { await c.pressKey('Escape'); await sleep(300); }
  const r = await ev(`${C} const b = at(${JSON.stringify(id)}).nodeEl.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
  await c.clickAt(r.cx, r.cy, { button: 'right' }); await sleep(450);
  const row = await ev(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(i => i.textContent.trim() === 'Swap file...'); if (!it) return null; const b = it.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
  if (!row) throw new Error('no Swap file...');
  await c.clickAt(row.cx, row.cy); await sleep(600);
  const listed = async () => ev(`return Array.from(document.querySelectorAll('.suggestion-item')).map(e => e.textContent.trim());`);
  await c.typeText('e', 40); await sleep(500); const typedE = await listed();
  await c.pressKey('Backspace'); await c.typeText(query, 40); await sleep(500);
  const picked = await ev(`return Array.from(document.querySelectorAll('.suggestion-item')).slice(0, 3).map(e => e.textContent.trim());`);
  if (!picked.length) { await c.pressKey('Escape'); await sleep(400); return { typedE, picked }; }
  const t = Date.now(); await c.pressKey('Enter');
  const seen = []; let last = JSON.stringify(was) + JSON.stringify(h0);
  while (Date.now() - t < 2500) { const d = await data(id); const h = await history(); const k = JSON.stringify(d) + JSON.stringify(h); if (k !== last) { last = k; seen.push({ t: Date.now() - t, d, h }); } await sleep(15); }
  const w = await waitWrite(before);
  const now = await data(id); const h1 = await history();
  await ev(`${C} cv.undo(); return true;`); await sleep(300);
  const undone = await data(id);
  await ev(`${C} cv.redo(); return true;`); await sleep(2500);
  return { typedE, picked, was, seen, now, h0, h1, undoneByOne: JSON.stringify(undone) === JSON.stringify(was), undone, diff: lineDiff(before, w.text) };
};
for (const n of ['wide', 'tall', 'square', 'small', 'big', 'near']) await step('swap-' + n, () => swap('i' + n, n + '.png'));
await step('swap-image-to-note', () => swap('inote', 'Other'));
await step('swap-note-to-image', () => swap('n2i', 'wide.png'));
await step('swap-back-to-note', () => swap('n2i', 'Other'));
await step('swap-hand', () => swap('hand', 'square.png'));

out.versionAtEnd = await version(); save();
c.close();
