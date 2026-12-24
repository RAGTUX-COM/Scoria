// Editing a Markdown file card in place, for what #48 still lacked after
// canvas-menus-2.mjs, which saw only that *Edit* puts the card in `is-editing`
// with focus in an `iframe.embed-iframe` and that Escape does not end it:
//
//   - what the iframe holds (the editor's mode, the inline title, the
//     properties block, a section card's document);
//   - the ways in: the floating row's Edit, a double click, Enter on the
//     selected card, a double click in Read-only;
//   - typing: the bytes the note takes and when, the `.canvas` left alone,
//     a CRLF note's line endings;
//   - the ways out: Escape, a press on the background, a press on another
//     card, and what is selected after each;
//   - undo: Ctrl+Z in the card's editor, the canvas's history before and
//     after, Ctrl+Z on the canvas once the editor is shut;
//   - a card emptied of its text (a text card left empty is removed);
//   - the same note open in a tab beside the canvas, edited from the card.
//
// Phases: fixtures | run   (node canvas-card-edit.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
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
all.canvasCardEdit = all.canvasCardEdit || {};
const out = all.canvasCardEdit[phase] && only ? all.canvasCardEdit[phase] : { startedAt: new Date().toISOString(), steps: {}, order: [] };
all.canvasCardEdit[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
save();

async function step(name, fn) {
  if (only && !only.includes(name)) return out.steps[name];
  if (!out.order.includes(name)) out.order.push(name);
  const t = Date.now();
  try { const v = await fn(); out.steps[name] = { ok: true, ms: Date.now() - t, ...(v && typeof v === 'object' && !Array.isArray(v) ? v : { value: v }), planAtEnd: bytes('Plan.md') }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  save();
  console.error(`[${name}] ${out.steps[name].ok ? 'ok' : 'FAIL'} ${out.steps[name].ms}ms`);
  return out.steps[name];
}

const vp = (rel) => path.join(VAULT, rel);
const bytes = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch (e) { return e.code === 'ENOENT' ? null : 'ERR:' + e.message; } };

const PLAN = '# Plan\n\nA note for the file card.\n\n## Goals\n\n- one\n- two\n\n## Risks\n\nA paragraph with a block id. ^risk1\n';
const PROPS = '---\nstatus: draft\ntags:\n  - a\n---\n# Props\n\nBody under properties.\n';
const CRLF = '# Crlf\r\n\r\nFirst line.\r\nSecond line.\r\n';
const CANVAS = {
  nodes: [
    { id: 'f1', type: 'file', file: 'Plan.md', x: 0, y: 0, width: 400, height: 400 },
    { id: 'f2', type: 'file', file: 'Props.md', x: 500, y: 0, width: 400, height: 400 },
    { id: 'f3', type: 'file', file: 'Plan.md', subpath: '#Goals', x: 1000, y: 0, width: 400, height: 400 },
    { id: 'f4', type: 'file', file: 'Crlf.md', x: 1500, y: 0, width: 400, height: 400 },
    { id: 'f5', type: 'file', file: 'Empty me.md', x: 2000, y: 0, width: 400, height: 400 },
    { id: 'f6', type: 'file', file: 'Shared.md', x: 2500, y: 0, width: 400, height: 400 },
    { id: 'f7', type: 'file', file: 'Plan.md', subpath: '#^risk1', x: 3000, y: 0, width: 400, height: 400 },
    { id: 'f8', type: 'file', file: 'Plan.md', subpath: '#Risks', x: 3500, y: 0, width: 400, height: 400 },
    { id: 'f9', type: 'file', file: 'Deep.md', subpath: '#Top', x: 4000, y: 0, width: 400, height: 400 },
    { id: 't1', type: 'text', text: 'A text card', x: 0, y: 500, width: 250, height: 120 },
  ],
  edges: [],
};
const FILE = 'Edit.canvas';

if (phase === 'fixtures') {
  await step('fixtures', async () => {
    fs.mkdirSync(vp('.obsidian'), { recursive: true });
    if (!fs.existsSync(vp('.obsidian/app.json'))) fs.writeFileSync(vp('.obsidian/app.json'), '{}');
    fs.writeFileSync(vp(FILE), JSON.stringify(CANVAS, null, '\t'));
    fs.writeFileSync(vp('Plan.md'), PLAN);
    fs.writeFileSync(vp('Props.md'), PROPS);
    fs.writeFileSync(vp('Crlf.md'), CRLF);
    fs.writeFileSync(vp('Empty me.md'), 'gone soon\n');
    fs.writeFileSync(vp('Deep.md'), 'intro\n\n# Top\n\ntop body\n\n## Sub\n\nsub body\n\n# Next\n\nnext body\n');
    fs.writeFileSync(vp('Shared.md'), '# Shared\n\nOpen in a tab too.\n');
    return { vaultFiles: fs.readdirSync(VAULT).sort() };
  });
  process.exit(0);
}

const c = await connect();
const vault = await c.vaultPath();
const norm = (s) => s.replace(/[\\/]+$/, '').toLowerCase();
if (norm(vault) !== norm(VAULT)) { console.error('wrong vault open: ' + vault); c.close(); process.exit(3); }
out.vault = vault;
out.version = await c.evaluate(`return document.title + ' | ' + navigator.userAgent;`);

const ev = (s) => c.evaluate(s);
const C = `const leaf = app.workspace.getLeavesOfType('canvas')[0]; if (!leaf) throw new Error('no canvas leaf'); const v = leaf.view; const cv = v.canvas;`;

const frameNode = async (id, zoom = 0) => {
  await ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); if (!n) throw new Error('no node'); cv.setViewport(n.x + n.width / 2, n.y + n.height / 2, ${zoom}); return true;`);
  await sleep(500);
  return ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); const b = n.nodeEl.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height, cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
};
const selectOnly = async (ids) => {
  await ev(`${C} cv.deselectAll(); for (const id of ${JSON.stringify(ids)}) { const o = cv.nodes.get(id) || cv.edges.get(id); if (o) cv.select(o); } return true;`);
  await sleep(300);
};
const rowButton = async (aria) => {
  const r = await ev(`const b = Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).find(e => e.getAttribute('aria-label') === ${JSON.stringify(aria)});
    if (!b) return null; const x = b.getBoundingClientRect(); return { cx: x.x + x.width / 2, cy: x.y + x.height / 2 };`);
  if (!r) return false;
  await c.clickAt(r.cx, r.cy); await sleep(900);
  return true;
};
/** The card as the canvas and the DOM have it, its iframe's document included. */
const card = (id) => ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); if (!n) return { gone: true };
  const el = n.nodeEl; const f = el.querySelector('iframe');
  const d = f && f.contentDocument; const a = document.activeElement;
  const inner = d ? (() => {
    const q = (s) => d.querySelector(s);
    const src = q('.markdown-source-view'); const cm = q('.cm-content'); const title = q('.inline-title'); const meta = q('.metadata-container');
    const vis = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); const s = d.defaultView.getComputedStyle(e); return { w: Math.round(b.width), h: Math.round(b.height), display: s.display }; };
    const ia = d.activeElement;
    return {
      bodyCls: d.body.className.slice(0, 300),
      sourceCls: src ? src.className : null,
      hasPreview: !!q('.markdown-reading-view') || !!q('.markdown-preview-view'),
      previewVisible: vis(q('.markdown-reading-view')),
      cmText: cm ? cm.innerText.slice(0, 600) : null,
      cmLines: cm ? cm.querySelectorAll('.cm-line').length : null,
      inlineTitle: title ? { text: title.textContent, ...vis(title) } : null,
      metadata: meta ? { ...vis(meta), keys: Array.from(meta.querySelectorAll('.metadata-property')).map(p => p.getAttribute('data-property-key')) } : null,
      viewHeader: vis(q('.view-header')),
      focus: ia ? { tag: ia.nodeName, cls: (ia.className && ia.className.toString() || '').slice(0, 80) } : null,
      outline: Array.from(d.body.children).map(e => e.nodeName + '.' + (e.className && e.className.toString() || '').slice(0, 80)),
    };
  })() : null;
  return { cls: el.className, isEditing: !!n.isEditing, selection: Array.from(cv.selection).map(o => o.id),
    iframe: f ? { cls: f.className, src: f.getAttribute('src'), w: f.getBoundingClientRect().width, h: f.getBoundingClientRect().height } : null,
    focus: a ? { tag: a.nodeName, cls: (a.className && a.className.toString() || '').slice(0, 80), inCard: el.contains(a) } : null,
    embedDisplay: (() => { const e = el.querySelector('.markdown-embed-content'); return e ? getComputedStyle(e).display : null; })(),
    contentCls: (el.querySelector('.canvas-node-content') || {}).className || null,
    inner };`);
/** The editor inside the card's iframe, through its CodeMirror view. */
const editor = (id) => ev(`${C} const n = cv.nodes.get(${JSON.stringify(id)}); const ch = n && n.child;
  const keys = ch ? Object.keys(ch).slice(0, 60) : null;
  const ed = ch && (ch.editor || (ch.editMode && ch.editMode.editor));
  return { childKeys: keys, hasEditor: !!ed, value: ed ? ed.getValue() : null, cursor: ed ? ed.getCursor() : null,
    mode: ch && ch.getMode ? ch.getMode() : (ch && ch.mode) || null, source: ch && ch.editMode ? !!ch.editMode.sourceMode : null,
    file: ch && ch.file ? ch.file.path : null, subpath: ch ? ch.subpath || null : null };`);
const history = () => ev(`${C} const h = cv.history; return h ? { current: h.current, len: h.data ? h.data.length : null } : null;`);
const waitNote = async (rel, before, ms = 8000) => {
  const t = Date.now(); let now = bytes(rel);
  while (now === before && Date.now() - t < ms) { await sleep(100); now = bytes(rel); }
  return { text: now, changed: now !== before, afterMs: Date.now() - t };
};

await step('open', async () => {
  await ev(`const f = app.vault.getAbstractFileByPath(${JSON.stringify(FILE)}); if (!f) throw new Error('no canvas');
    const leaf = app.workspace.getLeaf(false); await leaf.openFile(f); app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`);
  await sleep(1500);
  return { nodes: await ev(`${C} return Array.from(cv.nodes.keys());`), history: await history() };
});

// ---- the floating row's Edit: what the card becomes ---------------------------
await step('edit-button', async () => {
  const canvasBefore = bytes(FILE); const noteBefore = bytes('Plan.md');
  const r = await frameNode('f1');
  await selectOnly(['f1']);
  const resting = await card('f1');
  const pressed = await rowButton('Edit');
  await sleep(800);
  const editing = await card('f1');
  const ed = await editor('f1');
  const hist0 = await history();
  // Type at the caret wherever Edit left it.
  await c.typeText('ZZ', 40);
  const typedAt = Date.now();
  const ed2 = await editor('f1');
  const wrote = await waitNote('Plan.md', noteBefore);
  const hist1 = await history();
  // Ctrl+Z in the editor.
  await c.pressKey('z', { ctrl: true }); await sleep(400);
  const afterUndo = await editor('f1');
  const wrote2 = await waitNote('Plan.md', wrote.text);
  await c.pressKey('Escape'); await sleep(500);
  const afterEscape = await card('f1');
  return { r, resting, pressed, editing, ed, typed: ed2.value, cursorAfter: ed2.cursor, wrote, typedAt, hist0, hist1,
    afterUndo: afterUndo.value, wrote2, afterEscape: { cls: afterEscape.cls, isEditing: afterEscape.isEditing, selection: afterEscape.selection, focus: afterEscape.focus },
    canvasChanged: bytes(FILE) !== canvasBefore };
});

// ---- the ways out --------------------------------------------------------------
await step('leave-background', async () => {
  // Still editing f1 from the step before, if Escape left it so.
  let st = await card('f1');
  if (!st.isEditing) { await selectOnly(['f1']); await rowButton('Edit'); await sleep(600); st = await card('f1'); }
  const noteBefore = bytes('Plan.md');
  await c.typeText('Q', 40);
  const r = await ev(`${C} const b = cv.nodes.get('f1').nodeEl.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height };`);
  // A press on empty background, below the card.
  const at = { x: r.x + r.w / 2, y: r.y + r.h + 60 };
  const under = await ev(`const e = document.elementFromPoint(${at.x}, ${at.y}); return e ? e.nodeName + '.' + e.className : null;`);
  await c.clickAt(at.x, at.y); await sleep(600);
  const after = await card('f1');
  const wrote = await waitNote('Plan.md', noteBefore, 6000);
  const hist = await history();
  // Ctrl+Z on the canvas now: does it take the note's edit back?
  await c.pressKey('z', { ctrl: true }); await sleep(2800);
  const noteAfterCanvasUndo = bytes('Plan.md');
  return { wasEditing: st.isEditing, under, after: { cls: after.cls, isEditing: after.isEditing, selection: after.selection, focus: after.focus, iframe: after.iframe, embedDisplay: after.embedDisplay },
    wrote, hist, canvasUndoChangedNote: noteAfterCanvasUndo !== wrote.text, noteAfterCanvasUndo };
});

await step('leave-other-card', async () => {
  await frameNode('f1', -0.5);
  await selectOnly(['f1']); await rowButton('Edit'); await sleep(600);
  const st = await card('f1');
  const r = await ev(`${C} const b = cv.nodes.get('t1').nodeEl.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + b.height / 2 };`);
  await c.clickAt(r.cx, r.cy); await sleep(600);
  const after = await card('f1');
  return { wasEditing: st.isEditing, after: { cls: after.cls, isEditing: after.isEditing, selection: after.selection, focus: after.focus } };
});

// ---- the other ways in -----------------------------------------------------------
await step('double-click', async () => {
  await ev(`${C} cv.deselectAll(); return true;`);
  const r = await frameNode('f1');
  // On the second paragraph's text, to see where the caret lands.
  const p = await ev(`${C} const el = cv.nodes.get('f1').nodeEl; const p = el.querySelector('.el-p p'); if (!p) return null; const b = p.getBoundingClientRect(); return { x: b.x + 40, y: b.y + b.height / 2, text: p.textContent };`);
  const at = p || { x: r.cx, y: r.cy };
  await c.clickAt(at.x, at.y, { clickCount: 1 }); await sleep(120);
  await c.clickAt(at.x, at.y, { clickCount: 2 }); await sleep(900);
  const st = await card('f1'); const ed = await editor('f1');
  const sel = await ev(`${C} const n = cv.nodes.get('f1'); const f = n.nodeEl.querySelector('iframe'); const d = f && f.contentDocument; if (!d) return null; const s = d.getSelection(); return s ? { text: s.toString(), collapsed: s.isCollapsed } : null;`);
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  const afterDeselect = await card('f1');
  return { p, st: { cls: st.cls, isEditing: st.isEditing, selection: st.selection, focus: st.focus, inner: st.inner && { sourceCls: st.inner.sourceCls, focus: st.inner.focus } }, cursor: ed.cursor, sel,
    afterDeselect: { cls: afterDeselect.cls, isEditing: afterDeselect.isEditing } };
});

await step('enter-key', async () => {
  await frameNode('f1');
  // A real click selects the card and gives the canvas the keyboard.
  const r = await ev(`${C} const b = cv.nodes.get('f1').nodeEl.getBoundingClientRect(); return { cx: b.x + b.width / 2, cy: b.y + 12 };`);
  await c.clickAt(r.cx, r.cy); await sleep(400);
  const before = await card('f1');
  await c.pressKey('Enter'); await sleep(800);
  const st = await card('f1');
  const noteBefore = bytes('Plan.md');
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  return { before: { cls: before.cls, selection: before.selection, focus: before.focus }, st: { cls: st.cls, isEditing: st.isEditing, focus: st.focus }, noteChanged: bytes('Plan.md') !== noteBefore };
});

// ---- properties, a section card, CRLF ---------------------------------------------
await step('properties', async () => {
  await frameNode('f2'); await selectOnly(['f2']);
  const resting = await ev(`${C} const el = cv.nodes.get('f2').nodeEl; const m = el.querySelector('.metadata-container'); const t = el.querySelector('.inline-title');
    return { metadata: m ? { h: m.getBoundingClientRect().height, display: getComputedStyle(m).display } : null, inlineTitle: t ? { text: t.textContent, display: getComputedStyle(t).display, h: t.getBoundingClientRect().height } : null, text: el.innerText.slice(0, 300) };`);
  const pressed = await rowButton('Edit'); await sleep(900);
  const st = await card('f2'); const ed = await editor('f2');
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  return { resting, pressed, inner: st.inner, cls: st.cls, value: ed.value, cursor: ed.cursor, mode: ed.mode, source: ed.source };
});

await step('section-card', async () => {
  const noteBefore = bytes('Plan.md');
  await frameNode('f3'); await selectOnly(['f3']);
  const row = await ev(`return Array.from(document.querySelectorAll('.canvas-menu .clickable-icon')).map(e => e.getAttribute('aria-label'));`);
  const pressed = await rowButton('Edit'); await sleep(900);
  const st = await card('f3'); const ed = await editor('f3');
  await c.typeText('S', 40);
  const ed2 = await editor('f3');
  const wrote = await waitNote('Plan.md', noteBefore);
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  return { row, pressed, cls: st.cls, inner: st.inner, value: ed.value, cursor: ed.cursor, subpath: ed.subpath, typed: ed2.value, wrote };
});

await step('crlf', async () => {
  const noteBefore = bytes('Crlf.md');
  await frameNode('f4'); await selectOnly(['f4']);
  await rowButton('Edit'); await sleep(900);
  const ed = await editor('f4');
  await c.typeText('X', 40);
  const wrote = await waitNote('Crlf.md', noteBefore);
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  return { value: ed.value, cursor: ed.cursor, wrote: { ...wrote, json: JSON.stringify(wrote.text) }, before: JSON.stringify(noteBefore) };
});

// ---- a card emptied ------------------------------------------------------------------
await step('emptied', async () => {
  const canvasBefore = bytes(FILE);
  await frameNode('f5'); await selectOnly(['f5']);
  await rowButton('Edit'); await sleep(900);
  await c.pressKey('a', { ctrl: true }); await sleep(150);
  await c.pressKey('Backspace'); await sleep(300);
  const ed = await editor('f5');
  const wrote = await waitNote('Empty me.md', 'gone soon\n');
  const r = await ev(`${C} const b = cv.nodes.get('f5').nodeEl.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height + 60 };`);
  await c.clickAt(r.x, r.y); await sleep(2800);
  const st = await card('f5');
  return { value: ed.value, wrote: { ...wrote, json: JSON.stringify(wrote.text) }, cardAfter: st.gone ? 'gone' : { cls: st.cls, isEditing: st.isEditing },
    fileExists: fs.existsSync(vp('Empty me.md')), canvasChanged: bytes(FILE) !== canvasBefore };
});

// ---- read-only ---------------------------------------------------------------------
await step('read-only', async () => {
  await ev(`${C} cv.setReadonly(true); return true;`); await sleep(300);
  const r = await frameNode('f1');
  await c.clickAt(r.cx, r.cy, { clickCount: 1 }); await sleep(120);
  await c.clickAt(r.cx, r.cy, { clickCount: 2 }); await sleep(800);
  const st = await card('f1');
  await ev(`${C} cv.setReadonly(false); cv.deselectAll(); return true;`); await sleep(300);
  return { cls: st.cls, isEditing: st.isEditing, selection: st.selection };
});

// ---- the same note open in a tab beside the canvas -------------------------------------
await step('shared-note', async () => {
  await ev(`const f = app.vault.getAbstractFileByPath('Shared.md'); const leaf = app.workspace.getLeaf('split'); await leaf.openFile(f, { state: { mode: 'source' } }); return true;`);
  await sleep(1200);
  const tabValue = () => ev(`const l = app.workspace.getLeavesOfType('markdown').find(l => l.view.file && l.view.file.path === 'Shared.md'); return l ? { value: l.view.editor.getValue(), histDepth: null } : null;`);
  const before = await tabValue();
  // Back to the canvas, and edit the card.
  await ev(`${C} app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`); await sleep(400);
  await frameNode('f6'); await selectOnly(['f6']);
  await rowButton('Edit'); await sleep(900);
  const noteBefore = bytes('Shared.md');
  await c.typeText('K', 40);
  const t0 = Date.now(); let seen = null;
  while (Date.now() - t0 < 5000) { const v = await tabValue(); if (v && v.value !== before.value) { seen = { afterMs: Date.now() - t0, value: v.value, diskAtThatMoment: bytes('Shared.md') !== noteBefore }; break; } await sleep(60); }
  const wrote = await waitNote('Shared.md', noteBefore);
  // Ctrl+Z in the tab's editor: is the card's edit a step of its history?
  await ev(`const l = app.workspace.getLeavesOfType('markdown').find(l => l.view.file && l.view.file.path === 'Shared.md'); app.workspace.setActiveLeaf(l, { focus: true }); l.view.editor.focus(); return true;`);
  await sleep(400);
  await c.pressKey('z', { ctrl: true }); await sleep(500);
  const afterTabUndo = await tabValue();
  const cardNow = await editor('f6');
  await sleep(2600);
  return { before, seen, wrote, afterTabUndo, cardValueAfterTabUndo: cardNow.value, cardStillEditing: (await card('f6')).isEditing, diskAfter: bytes('Shared.md') };
});

// ---- Escape, pressed twice, on a file card and on a text card -------------------------
await step('escape-twice', async () => {
  const run = async (id) => {
    await frameNode(id); await selectOnly([id]); await rowButton('Edit'); await sleep(700);
    const s0 = await card(id);
    await c.pressKey('Escape'); await sleep(400);
    const s1 = await card(id);
    await c.typeText('E', 40); await sleep(300);
    const typedAfterEscape = await editor(id);
    await c.pressKey('Escape'); await sleep(400);
    const s2 = await card(id);
    await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
    const pick = (s) => ({ cls: s.cls, isEditing: s.isEditing, selection: s.selection, focus: s.focus, iframe: !!s.iframe, innerFocus: s.inner && s.inner.focus });
    return { editing: pick(s0), afterOne: pick(s1), typedAfterEscape: typedAfterEscape.value, afterTwo: pick(s2) };
  };
  return { file: await run('f6'), text: await run('t1'), shared: bytes('Shared.md'), canvas: JSON.parse(bytes(FILE)).nodes.find(n => n.id === 't1') };
});

// ---- a block card, a last section, a section with a deeper heading in it -----------------
await step('block-and-sections', async () => {
  const run = async (id) => {
    await frameNode(id); await selectOnly([id]);
    const resting = await ev(`${C} const el = cv.nodes.get(${JSON.stringify(id)}).nodeEl; return el.innerText.slice(0, 200);`);
    const pressed = await rowButton('Edit'); await sleep(900);
    const st = await card(id); const ed = await editor(id);
    const more = await ev(`${C} const ch = cv.nodes.get(${JSON.stringify(id)}).child; return { before: ch.before, after: ch.after, heading: ch.heading, indent: ch.indent, text: ch.text };`);
    await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
    return { resting, pressed, isEditing: st.isEditing, title: st.inner && st.inner.inlineTitle, value: ed.value, cursor: ed.cursor, more };
  };
  return { block: await run('f7'), last: await run('f8'), deep: await run('f9') };
});

// ---- where a double click puts the caret ------------------------------------------------
await step('double-click-caret', async () => {
  await ev(`${C} cv.deselectAll(); return true;`);
  await frameNode('f6');
  const p = await ev(`${C} const el = cv.nodes.get('f6').nodeEl; const p = el.querySelector('.el-p p'); const b = p.getBoundingClientRect(); const cb = el.getBoundingClientRect(); return { x: b.x + 60, y: b.y + b.height / 2, text: p.textContent, relX: b.x + 60 - cb.x, relY: b.y + b.height / 2 - cb.y };`);
  await c.clickAt(p.x, p.y, { clickCount: 1 }); await sleep(120);
  await c.clickAt(p.x, p.y, { clickCount: 2 }); await sleep(900);
  const ed = await editor('f6');
  const at = await ev(`${C} const n = cv.nodes.get('f6'); const f = n.nodeEl.querySelector('iframe'); const ch = n.child; const cm = ch.editMode.editor.cm; const fb = f.getBoundingClientRect();
    const pos = cm.posAtCoords({ x: ${p.x} - fb.x, y: ${p.y} - fb.y }); const line = pos == null ? null : cm.state.doc.lineAt(pos);
    const d = f.contentDocument; const l = d.querySelectorAll('.cm-line'); const rects = Array.from(l).map(e => { const b = e.getBoundingClientRect(); return [Math.round(b.y), Math.round(b.height), e.textContent.slice(0, 20)]; });
    return { pos, line: line && line.number - 1, ch: line && pos - line.from, lineRects: rects, iframeTop: fb.y };`);
  await ev(`${C} cv.deselectAll(); return true;`); await sleep(400);
  return { p, cursor: ed.cursor, value: ed.value, at };
});

// ---- when the note is written on the way out: Escape, and a press on the background ------
await step('leave-timing', async () => {
  const run = async (how) => {
    await frameNode('f6'); await selectOnly(['f6']); await rowButton('Edit'); await sleep(700);
    const before = bytes('Shared.md');
    await c.typeText('T', 40);
    const t0 = Date.now();
    if (how === 'escape') await c.pressKey('Escape');
    else { const r = await ev(`${C} const b = cv.nodes.get('f6').nodeEl.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height + 60 }; `); await c.clickAt(r.x, r.y); }
    const wrote = await waitNote('Shared.md', before, 6000);
    const st = await card('f6');
    const shown = await ev(`${C} const el = cv.nodes.get('f6').nodeEl; return el.innerText.slice(0, 80);`);
    await ev(`${C} cv.deselectAll(); return true;`); await sleep(300);
    return { wroteMsAfterLeaving: Date.now() - t0, wrote, st: { cls: st.cls, isEditing: st.isEditing, selection: st.selection, iframe: !!st.iframe, embedDisplay: st.embedDisplay, focus: st.focus }, shown };
  };
  return { escape: await run('escape'), background: await run('background') };
});

await step('final', async () => ({ canvas: bytes(FILE), plan: bytes('Plan.md'), history: await history() }));

// Read again at the end: a fresh data folder can update itself mid-run, and a
// run that ended on another version is not evidence for the first.
out.versionAtEnd = await c.evaluate(`return document.title + ' | ' + navigator.userAgent;`);
save();
c.close();
process.exit(0);
