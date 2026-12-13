// Canvas menus, second pass, for what #48 still lacked after canvas-menus.mjs:
// the rows whose effect was never observed. Each one is carried out and its
// written bytes read back from disk:
//
//   - Set background on a group: the suggester's rows, the pick, the bytes,
//     what the group then draws, and the suggester opened a second time;
//   - Swap file... on a Markdown card, on one with a subpath, and on an image
//     card: the suggester, the pick, the bytes;
//   - Narrow to heading... and Narrow to block...: the suggesters' rows, the
//     subpath written, and whether the note itself is written (a block with no
//     id);
//   - Change URL... and Reload page on a URL card;
//   - Edit on a Markdown file card (the floating row's button): what opens;
//   - every Align row on a single group with two cards inside it;
//   - Arrange in a grid over 4, 5, 6, 7 and 9 cards, ragged and uniform.
//
// Selections are made through the canvas API and buttons pressed with real
// clicks; Escape is pressed only to shut a modal, never between a selection
// and its button (Escape clears the canvas selection).
//
// Phases: fixtures | run   (node canvas-menus-2.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const only = process.env.ONLY_STEPS ? process.env.ONLY_STEPS.split(',') : null;
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
if (!['fixtures', 'run'].includes(phase)) { console.error('phase must be fixtures|run'); process.exit(2); }

const T0 = Date.now();
const load = () => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } };
const all = load();
all.canvasMenus2 = all.canvasMenus2 || {};
const out = all.canvasMenus2[phase] && only ? all.canvasMenus2[phase] : { startedAt: new Date().toISOString(), steps: {}, order: [] };
all.canvasMenus2[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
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

// ---- fixtures -------------------------------------------------------------
function png(w, h, rgb) {
  const crc = (buf) => { let c = ~0; for (const b of buf) { c ^= b; for (let i = 0; i < 8; i++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1)); } return (~c) >>> 0; };
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const ck = Buffer.alloc(4); ck.writeUInt32BE(crc(td)); return Buffer.concat([len, td, ck]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, () => rgb).flat())]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const PLAN = '# Plan\n\nA note for the file card.\n\n## Goals\n\n- one\n- two\n\n## Risks\n\nA paragraph with a block id. ^risk1\n\nA paragraph without one.\n';

// Clusters for Arrange in a grid: `r` ragged sizes and places, file order not
// position order; `u` uniform 200x100 cards scattered.
const GRIDS = [4, 5, 6, 7, 9];
const grid = [];
GRIDS.forEach((n, k) => {
  for (const kind of ['r', 'u']) {
    const X = (kind === 'r' ? 0 : 3000), Y = 3000 + k * 2000;
    for (let i = 0; i < n; i++) {
      const j = n - 1 - i; // file order reversed against the scatter
      grid.push({
        id: `${kind}${n}_${i}`, type: 'text', text: `${kind}${n}.${i}`,
        x: X + ((j * 137) % 700), y: Y + ((j * 211) % 900),
        width: kind === 'r' ? 100 + ((i * 37) % 120) : 200,
        height: kind === 'r' ? 60 + ((i * 53) % 100) : 100,
      });
    }
  }
});

const CANVAS = {
  nodes: [
    { id: 'g1', type: 'group', x: 0, y: 1200, width: 520, height: 360, label: 'Bg group' },
    { id: 'g2', type: 'group', x: 800, y: 1200, width: 700, height: 500, label: 'Align group' },
    { id: 'f1', type: 'file', file: 'Plan.md', x: 0, y: 0, width: 360, height: 260 },
    { id: 'f3', type: 'file', file: 'Plan.md', x: 600, y: 0, width: 360, height: 260 },
    { id: 'f4', type: 'file', file: 'Plan.md', x: 1200, y: 0, width: 360, height: 260 },
    { id: 'f5', type: 'file', file: 'Plan.md', x: 1800, y: 0, width: 360, height: 260 },
    { id: 'f6', type: 'file', file: 'Plan.md', subpath: '#Goals', x: 2400, y: 0, width: 360, height: 260 },
    { id: 'f7', type: 'file', file: 'pic.png', x: 3000, y: 0, width: 260, height: 200 },
    { id: 'f8', type: 'file', file: 'Plan.md', x: 3600, y: 0, width: 360, height: 260 },
    { id: 'l1', type: 'link', url: 'https://example.com', x: 0, y: 600, width: 360, height: 260 },
    { id: 'm1', type: 'text', text: 'M1', x: 850, y: 1260, width: 160, height: 80 },
    { id: 'm2', type: 'text', text: 'M2', x: 1100, y: 1420, width: 240, height: 120 },
    // A second group with three ragged members, for Distribute and the rest.
    { id: 'g3', type: 'group', x: 2000, y: 1200, width: 900, height: 700, label: 'Three' },
    { id: 'n1', type: 'text', text: 'N1', x: 2300, y: 1500, width: 160, height: 80 },
    { id: 'n2', type: 'text', text: 'N2', x: 2060, y: 1300, width: 200, height: 140 },
    { id: 'n3', type: 'text', text: 'N3', x: 2600, y: 1700, width: 120, height: 60 },
    // Four cards whose file order, x order, y order and reversed file order
    // all differ, for the order Arrange in a row and a column take.
    { id: 'p1', type: 'text', text: 'P1', x: 6300, y: 3200, width: 140, height: 90 },
    { id: 'p2', type: 'text', text: 'P2', x: 6000, y: 3500, width: 180, height: 70 },
    { id: 'p3', type: 'text', text: 'P3', x: 6600, y: 3000, width: 120, height: 110 },
    { id: 'p4', type: 'text', text: 'P4', x: 6150, y: 3350, width: 160, height: 60 },
    ...grid,
  ],
  edges: [
    { id: 'e1', fromNode: 'f1', fromSide: 'bottom', toNode: 'l1', toSide: 'top', label: 'kept?' },
  ],
};

if (phase === 'fixtures') {
  await step('fixtures', async () => {
    fs.mkdirSync(vp('.obsidian'), { recursive: true });
    if (!fs.existsSync(vp('.obsidian/app.json'))) fs.writeFileSync(vp('.obsidian/app.json'), '{}');
    fs.writeFileSync(vp('Menus2.canvas'), JSON.stringify(CANVAS, null, 2) + '\n');
    fs.writeFileSync(vp('Plan.md'), PLAN);
    fs.writeFileSync(vp('Other.md'), '# Other\n\nThe swap target.\n');
    fs.mkdirSync(vp('img'), { recursive: true });
    fs.writeFileSync(vp('pic.png'), png(64, 48, [255, 136, 0]));
    fs.writeFileSync(vp('img/bg.png'), png(80, 60, [40, 90, 200]));
    fs.writeFileSync(vp('img/second.jpg'), png(8, 8, [0, 200, 0]));
    return { vaultFiles: fs.readdirSync(VAULT).sort() };
  });
  process.exit(0);
}

// ---- run ------------------------------------------------------------------
const c = await connect();
const vault = await c.vaultPath();
const norm = (s) => s.replace(/[\\/]+$/, '').toLowerCase();
if (norm(vault) !== norm(VAULT)) { console.error('wrong vault open: ' + vault); c.close(); process.exit(3); }
out.vault = vault;

const ev = (s) => c.evaluate(s);
const C = `const leaf = app.workspace.getLeavesOfType('canvas')[0]; if (!leaf) throw new Error('no canvas leaf'); const v = leaf.view; const cv = v.canvas;`;
const FILE = 'Menus2.canvas';

const menuTitles = () => ev(`return Array.from(document.querySelectorAll('.menu')).map(m => Array.from(m.querySelectorAll('.menu-item, .menu-separator')).filter(e => e.offsetHeight > 0).map(e => e.classList.contains('menu-separator') ? '---' : ((e.querySelector('.menu-item-title') || e).textContent || '').trim()));`);
const closeMenus = async () => { await ev(`for (const m of document.querySelectorAll('.menu')) m.remove(); return true;`); await sleep(120); };

/** The open modal or suggester: title, fields, buttons, rows, instructions. */
const modal = () => ev(`const m = document.querySelector('.modal-container'); if (!m) return null;
  const a = document.activeElement;
  return { cls: m.className, title: (m.querySelector('.modal-title') || {}).textContent || null,
    promptCls: (m.querySelector('.prompt') || {}).className || null,
    inputs: Array.from(m.querySelectorAll('input, textarea, [contenteditable="true"]')).map(i => ({ tag: i.nodeName, type: i.type || null, cls: i.className, value: i.value !== undefined ? i.value : i.textContent, placeholder: i.placeholder || null, focused: i === a })),
    buttons: Array.from(m.querySelectorAll('button')).map(b => ({ text: b.textContent.trim(), cls: b.className })),
    rows: Array.from(m.querySelectorAll('.suggestion-item')).slice(0, 40).map(s => ({ text: s.textContent.trim(), cls: s.className, html: s.innerHTML.slice(0, 400) })),
    empty: (m.querySelector('.suggestion-empty') || {}).textContent || null,
    instructions: Array.from(m.querySelectorAll('.prompt-instruction')).map(i => i.textContent.trim()),
    html: m.innerHTML.slice(0, 3000) };`);

/** Every node's data, by id. */
const nodeData = (ids) => ev(`${C} const o = {}; for (const id of ${JSON.stringify(ids)}) { const n = cv.nodes.get(id); o[id] = n ? n.getData() : null; } return o;`);
const nodeGeom = (ids) => ev(`${C} const o = {}; for (const id of ${JSON.stringify(ids)}) { const n = cv.nodes.get(id); if (!n) { o[id] = null; continue; } const d = n.getData(); o[id] = { x: d.x, y: d.y, w: d.width, h: d.height }; } return o;`);

/** Poll the canvas file until it differs from `before` (the save is debounced). */
const waitWrite = async (before, ms = 12000) => {
  const end = Date.now() + ms; let now = bytes(FILE);
  while (now === before && Date.now() < end) { await sleep(400); now = bytes(FILE); }
  return now;
};
/** The lines of the canvas file that differ, before and after. */
const lineDiff = (a, b) => {
  const A = (a || '').split('\n'), B = (b || '').split('\n');
  const setA = new Set(A), setB = new Set(B);
  return { removed: A.filter((l) => !setB.has(l)), added: B.filter((l) => !setA.has(l)) };
};

const selectOnly = async (ids) => {
  await ev(`${C} cv.deselectAll(); for (const id of ${JSON.stringify(ids)}) { const o = cv.nodes.get(id) || cv.edges.get(id); if (o) cv.select(o); } return true;`);
  await sleep(400);
};

const frameNode = async (id, zoom = 0) => {
  await ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); if (!n) throw new Error('no node ' + ${JSON.stringify(id)}); cv.setViewport(n.x + n.width / 2, n.y + n.height / 2, ${zoom}); return true;`);
  await sleep(500);
  return ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); const b = n.nodeEl.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
};

/** Right-click a node's middle and pick `row` from its list. */
const contextPick = async (id, row) => {
  await closeMenus();
  const r = await frameNode(id);
  await c.mouseMove(r.cx, r.cy); await sleep(100);
  await c.clickAt(r.cx, r.cy, { button: 'right' }); await sleep(450);
  const list = await menuTitles();
  const at = await ev(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(i => ((i.querySelector('.menu-item-title') || i).textContent || '').trim() === ${JSON.stringify(row)});
    if (!it) return null; const b = it.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
  if (!at) return { list, picked: false };
  await c.clickAt(at.cx, at.cy); await sleep(700);
  return { list, picked: true };
};

/** Press a button of the floating row, the selection made first. */
const rowButton = async (ids, aria) => {
  await closeMenus();
  await selectOnly(ids);
  const r = await ev(`const b = Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).find(e => e.getAttribute('aria-label') === ${JSON.stringify(aria)} || (e.getAttribute('aria-label') || '').startsWith(${JSON.stringify(aria)} + '\\n'));
    if (!b) return null; const x = b.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
  if (!r) return false;
  await c.clickAt(r.cx, r.cy); await sleep(600);
  return true;
};

const typeInto = async (text) => { await c.typeText(text, 40); await sleep(500); };
const selectAllField = async () => { await ev(`const a = document.activeElement; if (a && a.select) a.select(); return true;`); await sleep(100); };
const shutModal = async () => { if (await ev(`return !!document.querySelector('.modal-container');`)) { await c.pressKey('Escape'); await sleep(300); } };

await step('env', () => ev(`return { title: document.title, ua: navigator.userAgent, inner: { w: window.innerWidth, h: window.innerHeight }, dpr: window.devicePixelRatio };`));

await step('open', async () => {
  await ev(`const f = app.vault.getAbstractFileByPath(${JSON.stringify(FILE)}); if (!f) throw new Error('no canvas');
    const leaf = app.workspace.getLeaf(false); await leaf.openFile(f); app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`);
  await sleep(2000);
  return ev(`${C} return { file: v.file && v.file.path, nodes: cv.nodes.size, edges: cv.edges.size };`);
});

// A first save, so every later step's diff is its own: Obsidian rewrites the
// whole file in its own formatting on the first edited save.
await step('normalize', async () => {
  const before = bytes(FILE);
  await ev(`${C} cv.requestSave(); return true;`);
  const after = await waitWrite(before, 6000);
  return { rewritten: after !== before, after };
});

// ---- Set background ------------------------------------------------------
await step('set-background', async () => {
  const before = bytes(FILE);
  const rowAria = () => ev(`return Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).map(e => e.getAttribute('aria-label'));`);
  const rowIcons = () => ev(`return Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).map(e => [e.getAttribute('aria-label'), e.querySelector('svg') ? e.querySelector('svg').getAttribute('class') : null]);`);
  await selectOnly(['g1']);
  const rowBefore = await rowAria();
  const pressed = await rowButton(['g1'], 'Set background');
  const opened = await modal();
  await typeInto('p');
  const typedP = await modal();
  await selectAllField(); await typeInto('bg');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  const stillOpen = await modal();
  const after = await waitWrite(before);
  const data = (await nodeData(['g1'])).g1;
  const drawn = await ev(`${C} const n = cv.nodes.get('g1'); const el = n.nodeEl;
    const withBg = Array.from(el.querySelectorAll('*')).filter(e => { const s = getComputedStyle(e); return (s.backgroundImage && s.backgroundImage !== 'none') || e.nodeName === 'IMG'; })
      .map(e => { const s = getComputedStyle(e); const b = e.getBoundingClientRect(); return { tag: e.nodeName, cls: e.className && e.className.toString(), src: e.src || null, bgImage: s.backgroundImage.slice(0, 200), bgSize: s.backgroundSize, bgRepeat: s.backgroundRepeat, bgPos: s.backgroundPosition, opacity: s.opacity, objectFit: s.objectFit, w: b.width, h: b.height }; });
    const g = el.getBoundingClientRect();
    return { nodeCls: el.className, group: { w: g.width, h: g.height }, withBg, html: el.outerHTML.slice(0, 2500) };`);
  // Opened a second time, with the background set.
  await frameNode('g1', -1);
  await selectOnly(['g1']);
  const rowAfter = await rowAria();
  const iconsAfter = await rowIcons();
  const again = await rowButton(['g1'], 'Set background');
  const second = await modal();
  await shutModal();
  // Whatever button replaced it, pressed.
  let other = null;
  const extra = rowAfter.filter((a) => !rowBefore.includes(a));
  if (extra.length) {
    const before2 = bytes(FILE);
    await rowButton(['g1'], extra[0]);
    const m = await modal(); const menus = await menuTitles();
    await shutModal(); await closeMenus();
    const after2 = await waitWrite(before2, 6000);
    other = { aria: extra[0], modal: m, menus, data: (await nodeData(['g1'])).g1, diff: lineDiff(before2, after2) };
  }
  return { rowBefore, rowAfter, iconsAfter, other, pressed, opened, typedP, typed, stillOpen, data, diff: lineDiff(before, after), after, drawn, again, second };
});

// With a background set the row's last button is *Edit background*, whose
// menu is Replace background, Remove background | Cover, Keep aspect ratio,
// Repeat. Each row, picked, and the bytes it writes.
await step('edit-background', async () => {
  const res = {};
  const pickRow = async (title) => {
    const before = bytes(FILE);
    await frameNode('g1', -1);
    const pressed = await rowButton(['g1'], 'Edit background');
    const menus = await menuTitles();
    const checked = await ev(`return Array.from(document.querySelectorAll('.menu .menu-item')).map(i => ({ title: ((i.querySelector('.menu-item-title') || i).textContent || '').trim(), checked: i.classList.contains('mod-checked') || !!i.querySelector('.mod-checked'), icon: i.querySelector('.menu-item-icon svg') ? i.querySelector('.menu-item-icon svg').getAttribute('class') : null }));`);
    const at = await ev(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(i => ((i.querySelector('.menu-item-title') || i).textContent || '').trim() === ${JSON.stringify(title)});
      if (!it) return null; const b = it.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
    if (!at) { await closeMenus(); return { pressed, menus, checked, missing: title }; }
    await c.clickAt(at.cx, at.cy); await sleep(700);
    const m = await modal();
    let picked = null;
    if (m) { await typeInto('second'); picked = await modal(); await c.pressKey('Enter'); await sleep(800); await shutModal(); }
    const after = await waitWrite(before, 6000);
    const row = await ev(`${C} cv.deselectAll(); for (const id of ['g1']) cv.select(cv.nodes.get(id)); await new Promise(r => setTimeout(r, 400)); return Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).map(e => e.getAttribute('aria-label'));`);
    const drawn = await ev(`${C} const el = cv.nodes.get('g1').nodeEl.querySelector('.canvas-node-content'); if (!el) return null; const s = getComputedStyle(el); return { bgImage: s.backgroundImage.slice(-60), bgSize: s.backgroundSize, bgRepeat: s.backgroundRepeat, bgPos: s.backgroundPosition };`);
    return { pressed, menus, checked, modal: m && { rows: m.rows.map((r) => r.text), empty: m.empty, inputs: m.inputs }, picked: picked && picked.rows.map((r) => r.text), data: (await nodeData(['g1'])).g1, diff: lineDiff(before, after), rowAfter: row, drawn };
  };
  // The first press of Edit background after Set background opened nothing
  // in every run, so a throwaway Cover goes first.
  const rows = ['Cover', 'Keep aspect ratio', 'Repeat', 'Cover', 'Replace background', 'Remove background'];
  for (const [i, title] of rows.entries()) res[`${i} ${title}`] = await pickRow(title);
  return res;
});

// ---- Swap file -----------------------------------------------------------
const swap = async (id, query) => {
  const before = bytes(FILE);
  const pick = await contextPick(id, 'Swap file...');
  const opened = await modal();
  await typeInto(query);
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  const stillOpen = await modal();
  await shutModal();
  const after = await waitWrite(before);
  return { pick, opened, typed, stillOpen, data: (await nodeData([id])), edges: await ev(`${C} return Array.from(cv.edges.values()).map(e => e.getData());`), diff: lineDiff(before, after) };
};
await step('swap-file-md', () => swap('f1', 'Other'));
await step('swap-file-subpath', () => swap('f6', 'Other'));
await step('swap-file-image', () => swap('f7', 'second'));

// ---- Narrow to heading / block -------------------------------------------
await step('narrow-heading', async () => {
  const before = bytes(FILE);
  const pick = await contextPick('f3', 'Narrow to heading...');
  const opened = await modal();
  await typeInto('Goals');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  const stillOpen = await modal();
  await shutModal();
  const after = await waitWrite(before);
  const data = await nodeData(['f3']);
  const drawn = await ev(`${C} const n = cv.nodes.get('f3'); return { text: n.nodeEl.innerText.slice(0, 400) };`);
  // Opened again on the narrowed card: what does it offer now?
  const before2 = bytes(FILE);
  const pick2 = await contextPick('f3', 'Narrow to heading...');
  const second = await modal();
  // The first row, Show entire file, is selected: take it.
  await c.pressKey('Enter'); await sleep(800);
  await shutModal();
  const after2 = await waitWrite(before2);
  const list2 = pick2.list;
  return { pick, opened, typed, stillOpen, data, drawn, diff: lineDiff(before, after), second, list2, entire: { data: await nodeData(['f3']), diff: lineDiff(before2, after2) } };
});

await step('narrow-block-with-id', async () => {
  const before = bytes(FILE); const noteBefore = bytes('Plan.md');
  const pick = await contextPick('f4', 'Narrow to block...');
  const opened = await modal();
  await typeInto('block id');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  const stillOpen = await modal();
  await shutModal();
  const after = await waitWrite(before);
  await sleep(1500);
  const noteAfter = bytes('Plan.md');
  return { pick, opened, typed, stillOpen, data: await nodeData(['f4']), diff: lineDiff(before, after), noteChanged: noteAfter !== noteBefore, noteAfter };
});

await step('narrow-block-without-id', async () => {
  const before = bytes(FILE); const noteBefore = bytes('Plan.md');
  const pick = await contextPick('f5', 'Narrow to block...');
  const opened = await modal();
  await typeInto('without');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  const stillOpen = await modal();
  await shutModal();
  const after = await waitWrite(before);
  await sleep(2500);
  const noteAfter = bytes('Plan.md');
  return { pick, opened, typed, stillOpen, data: await nodeData(['f5']), diff: lineDiff(before, after), noteChanged: noteAfter !== noteBefore, noteBefore, noteAfter };
});

await step('narrow-block-list-item', async () => {
  // A list item as the block: the suggester's rows for a list.
  const before = bytes(FILE); const noteBefore = bytes('Plan.md');
  const pick = await contextPick('f8', 'Narrow to block...');
  const opened = await modal();
  await typeInto('two');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(800);
  await shutModal();
  const after = await waitWrite(before);
  await sleep(2500);
  const noteAfter = bytes('Plan.md');
  return { pick, opened, typed, data: await nodeData(['f8']), diff: lineDiff(before, after), noteChanged: noteAfter !== noteBefore, noteBefore, noteAfter };
});

// ---- URL card -------------------------------------------------------------
await step('change-url', async () => {
  const before = bytes(FILE);
  const pick = await contextPick('l1', 'Change URL...');
  const opened = await modal();
  const focus = await ev(`const a = document.activeElement; return a ? { tag: a.nodeName, cls: a.className && a.className.toString(), value: a.value !== undefined ? a.value : null, selStart: a.selectionStart ?? null, selEnd: a.selectionEnd ?? null } : null;`);
  await selectAllField(); await typeInto(process.env.URL1 || 'https://example.org/page');
  const typed = await modal();
  await c.pressKey('Enter'); await sleep(900);
  const afterEnter = await modal();
  let pressed = null;
  if (afterEnter) {
    pressed = await ev(`const m = document.querySelector('.modal-container'); const b = m && (m.querySelector('button.mod-cta') || m.querySelector('button')); if (!b) return null; const r = b.getBoundingClientRect(); return { text: b.textContent.trim(), cx: r.x + r.width / 2, cy: r.y + r.height / 2 };`);
    if (pressed) { await c.clickAt(pressed.cx, pressed.cy); await sleep(900); }
  }
  const notices = await ev(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent.trim());`);
  await shutModal();
  const after = await waitWrite(before);
  // Then an address with no scheme, saved the same way.
  const before2 = bytes(FILE);
  const pick2 = await contextPick('l1', 'Change URL...');
  const opened2 = await modal();
  await selectAllField(); await typeInto('example.net/x');
  const save = await ev(`const m = document.querySelector('.modal-container'); const b = m && m.querySelector('button.mod-cta'); if (!b) return null; const r = b.getBoundingClientRect(); return { cx: r.x + r.width / 2, cy: r.y + r.height / 2 };`);
  if (save) { await c.clickAt(save.cx, save.cy); await sleep(900); }
  const notices2 = await ev(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent.trim());`);
  const stillOpen2 = await modal();
  await shutModal();
  const after2 = await waitWrite(before2);
  return { pick, opened, focus, typed, afterEnter, pressed, notices, data: await nodeData(['l1']), diff: lineDiff(before, after),
    schemeless: { pick: pick2, opened: opened2, notices: notices2, stillOpen: stillOpen2, data: await nodeData(['l1']), diff: lineDiff(before2, after2) } };
});

await step('reload-page', async () => {
  const before = bytes(FILE);
  const frame = () => ev(`${C} const n = cv.nodes.get('l1'); const f = n.nodeEl.querySelector('iframe, webview'); return f ? { tag: f.nodeName, src: f.getAttribute('src'), cls: f.className } : { none: true, html: n.nodeEl.innerHTML.slice(0, 600) };`);
  const was = await frame();
  const pick = await contextPick('l1', 'Reload page');
  const now = await frame();
  await sleep(2500);
  return { was, pick, now, canvasChanged: bytes(FILE) !== before };
});

// ---- Edit on a Markdown file card ------------------------------------------
await step('edit-note', async () => {
  await frameNode('f3');
  const before = bytes(FILE); const noteBefore = bytes('Plan.md');
  const pressed = await rowButton(['f3'], 'Edit');
  const state = await ev(`${C} const n = cv.nodes.get('f3'); const el = n.nodeEl; const a = document.activeElement;
    return { nodeCls: el.className, isEditing: !!n.isEditing, hasEditor: !!el.querySelector('.cm-editor'), hasSource: !!el.querySelector('.markdown-source-view'), sourceCls: (el.querySelector('.markdown-source-view') || {}).className || null,
      focus: a ? { tag: a.nodeName, cls: a.className && a.className.toString().slice(0, 100), inCard: el.contains(a) } : null, html: el.innerHTML.slice(0, 1500) };`);
  // Escape out, and see that nothing was written.
  await c.pressKey('Escape'); await sleep(400);
  const afterEscape = await ev(`${C} const n = cv.nodes.get('f3'); return { isEditing: !!n.isEditing, nodeCls: n.nodeEl.className, selection: Array.from(cv.selection).map(o => o.id) };`);
  await sleep(2500);
  // The context menu's Edit row, for comparison.
  const pick = await contextPick('f3', 'Edit');
  const viaMenu = await ev(`${C} const n = cv.nodes.get('f3'); return { isEditing: !!n.isEditing, hasEditor: !!n.nodeEl.querySelector('.cm-editor') };`);
  await c.pressKey('Escape'); await sleep(400);
  return { pressed, state, afterEscape, pick, viaMenu, canvasChanged: bytes(FILE) !== before, noteChanged: bytes('Plan.md') !== noteBefore };
});

// ---- Align on a single group ----------------------------------------------
const ALIGN = ['Align left', 'Align center', 'Align right', 'Align top', 'Align middle', 'Align bottom',
  'Arrange in a row', 'Arrange in a column', 'Arrange in a grid',
  'Distribute horizontal spacing', 'Distribute vertical spacing', 'Justify horizontally', 'Justify vertically'];

const applyAlign = async (ids, label, watch) => {
  const geomBefore = await nodeGeom(watch);
  const undoBefore = await ev(`${C} return cv.history ? cv.history.current : null;`).catch(() => null);
  const pressed = await rowButton(ids, 'Align');
  if (!pressed) return { missing: 'Align' };
  const row = await ev(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(i => ((i.querySelector('.menu-item-title') || i).textContent || '').trim() === ${JSON.stringify(label)});
    if (!it) return null; const r = it.getBoundingClientRect(); return { cx: r.x + r.width / 2, cy: r.y + r.height / 2, disabled: it.classList.contains('is-disabled') };`);
  if (!row) { await closeMenus(); return { missing: label }; }
  await c.clickAt(row.cx, row.cy); await sleep(700);
  const geomAfter = await nodeGeom(watch);
  const orderAfter = await ev(`${C} return cv.getData().nodes.map(n => n.id).filter(id => ${JSON.stringify(watch)}.includes(id));`).catch((e) => String(e));
  const changed = watch.filter((id) => JSON.stringify(geomBefore[id]) !== JSON.stringify(geomAfter[id]));
  const undoAfter = await ev(`${C} return cv.history ? cv.history.current : null;`).catch(() => null);
  if (changed.length) { await ev(`${C} cv.undo(); return true;`); await sleep(600); }
  const restored = await nodeGeom(watch);
  const back = watch.every((id) => JSON.stringify(restored[id]) === JSON.stringify(geomBefore[id]));
  const res = { orderAfter, disabled: row.disabled, changed, undoBefore, undoAfter, undoRestored: back, after: {} };
  for (const id of changed) res.after[id] = geomAfter[id];
  res.before = {}; for (const id of watch) res.before[id] = geomBefore[id];
  return res;
};

await step('align-single-group', async () => {
  await frameNode('g2', -1);
  const res = { rowItems: null };
  for (const label of ALIGN) res[label] = await applyAlign(['g2'], label, ['g2', 'm1', 'm2']);
  // And the group with a card beside it, to compare a two-node selection.
  res['group+card Align left'] = await applyAlign(['g2', 'm1'], 'Align left', ['g2', 'm1', 'm2']);
  await frameNode('g3', -1);
  for (const label of ALIGN) res['g3 ' + label] = await applyAlign(['g3'], label, ['g3', 'n1', 'n2', 'n3']);
  await ev(`${C} cv.deselectAll(); return true;`);
  return res;
});

// ---- Arrange in a grid over more cards --------------------------------------
await step('arrange-grid', async () => {
  const res = {};
  for (const n of GRIDS) {
    for (const kind of ['r', 'u']) {
      const ids = Array.from({ length: n }, (_, i) => `${kind}${n}_${i}`);
      await frameNode(ids[0], -2);
      res[`${kind}${n}`] = await applyAlign(ids, 'Arrange in a grid', ids);
      // Row and column on the same cards, so the grid can be told apart.
      if (kind === 'r' && n === 5) {
        res['r5 row'] = await applyAlign(ids, 'Arrange in a row', ids);
        res['r5 column'] = await applyAlign(ids, 'Arrange in a column', ids);
      }
    }
  }
  const ps = ['p1', 'p2', 'p3', 'p4'];
  await frameNode('p1', -1);
  res.orderBefore = await ev(`${C} return cv.getData().nodes.map(n => n.id).filter(id => ${JSON.stringify(ps)}.includes(id));`);
  for (const label of ['Arrange in a row', 'Arrange in a column', 'Arrange in a grid', 'Align left', 'Distribute horizontal spacing'])
    res['p ' + label] = await applyAlign(ps, label, ps);
  return res;
});

// The 2026-10-25 run saw a 20-unit gap in Arrange in a row; every run of
// this script sees 40. Its snap setting had been toggled off and on just
// before; this asks whether the gap follows the zoom or Snap to grid.
await step('arrange-gap', async () => {
  const ps = ['p1', 'p2', 'p3', 'p4'];
  const res = {};
  const snap = () => ev(`return JSON.parse(JSON.stringify(app.internalPlugins.plugins.canvas.instance.options || {}));`);
  const toggleSnap = async () => {
    await closeMenus();
    const r = await ev(`${C} const b = cv.quickSettingsButton; const x = b.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
    await c.clickAt(r.cx, r.cy); await sleep(400);
    const row = await ev(`const it = Array.from(document.querySelectorAll('.menu .menu-item')).find(i => (i.textContent || '').trim().startsWith('Snap to grid')); if (!it) return null; const b = it.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
    if (row) { await c.clickAt(row.cx, row.cy); await sleep(600); }
    await closeMenus();
    return snap();
  };
  const row = async (zoom) => {
    await frameNode('p1', zoom);
    const r = await applyAlign(ps, 'Arrange in a row', ps);
    const x = (id) => (r.after[id] || r.before[id]).x;
    return { zoom, p1: x('p1'), p4: x('p4'), p2: x('p2'), scale: await ev(`${C} return cv.scale;`) };
  };
  res.options = await snap();
  res.snapOn = [await row(0), await row(-1), await row(-2), await row(0.5)];
  // The gap follows the zoom (20 at scale 1, 40 at 0.5 and 0.25): more
  // scales, as log2 zooms, to find the rule.
  res.scales = [];
  for (const z of [1, -0.152, -0.415, -0.737, -0.862, -1.152, -1.737, -2.5, -3.32]) res.scales.push(await row(z));
  // And whether a single group's 20-unit inset follows it too.
  res.groupInset = [];
  for (const z of [0, -1, -2]) {
    await frameNode('g3', z);
    const r = await applyAlign(['g3'], 'Align left', ['g3', 'n1', 'n2', 'n3']);
    res.groupInset.push({ zoom: z, scale: await ev(`${C} return cv.scale;`), n1x: r.after.n1 && r.after.n1.x });
  }
  res.toggled = await toggleSnap();
  res.snapOff = [await row(0), await row(-1)];
  res.restored = await toggleSnap();
  return res;
});

await step('final', async () => {
  await closeMenus(); await shutModal();
  await sleep(2500);
  return { canvas: bytes(FILE), plan: bytes('Plan.md') };
});

c.close();
save();
console.error('[canvas-menus-2] done');
process.exit(0);
