// The reading view's selection from the keyboard and Shift+click, and the
// inline title: whether it is a field in reading view, and what a title that
// loses the focus does in every mode. Real clicks and keys over CDP.
//
//  - s1x: Shift+click after a click, a drag, a double and a triple click,
//    before the anchor and after it, with nothing clicked yet, onto a link;
//    Shift with every arrow, Home, End, PageUp, PageDown, and with Ctrl, from
//    a bare click and from a range; what the plain keys do to a range; Ctrl+A
//    and Ctrl+C, and what Ctrl+A leaves where no selection shows. Each row has the selection's text, both ends as (block,
//    offset), the scroll position and whether the keydown was prevented.
//  - s2x: the title in reading view: its markup, a click, a double click,
//    Ctrl+A, and what Enter, Escape, Tab and the arrows do and write.
//  - s3x: a typed title that loses the focus, in reading view, Live Preview
//    and Source mode, by a press on the text, on Files, on another note, by
//    the quick switcher and by a mode switch; with names that cannot be
//    written.
//
// Each title case has a note of its own and a line linking to it in
// `Linker.md`, so a rename and its link rewrite are both visible.
// Phases: fixtures | run. `ONLY=<regex>` runs a subset of steps.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }

const T0 = Date.now();
const loadResults = () => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } };
const all = loadResults();
const out = all[phase] = { startedAt: new Date().toISOString(), steps: {} };
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
async function step(name, fn) {
  if (ONLY && !ONLY.test(name)) return;
  const r = {};
  try { await fn(r); out.steps[name] = { ok: true, ...r }; }
  catch (e) { out.steps[name] = { ok: false, error: String((e && e.stack) || e), ...r }; }
  save();
}
const vp = (rel) => path.join(VAULT, rel);

const filler = Array.from({ length: 40 }, (_, i) => `Filler paragraph ${i + 1} with a few plain words.`).join('\n\n');
const SELECT = `# Heading one

Alpha beta gamma delta epsilon.

Second paragraph with **bold words** and a [[Other|link text]] inside it.

- first item
- second item

| A | B |
| --- | --- |
| one | two |

\`\`\`
code line
\`\`\`

Last words here.

${filler}
`;

if (phase === 'fixtures') {
  fs.writeFileSync(vp('Select.md'), SELECT);
  fs.writeFileSync(vp('Other.md'), 'other text\n');
  fs.writeFileSync(vp('Taken.md'), 'taken\n');
  fs.writeFileSync(vp('Linker.md'), '\n');
  fs.writeFileSync(vp('.obsidian/app.json'), JSON.stringify({ alwaysUpdateLinks: true }));
  save(); process.exit(0);
}
if (phase !== 'run') { save(); process.exit(0); }

const c = await connect();
const title = () => c.evaluate('return document.title;');
out.windowTitleAtStart = await title();
out.vaultPath = await c.vaultPath();

await c.evaluate(`
window.__k = [];
window.addEventListener('keydown', (e) => { if (['Shift', 'Control'].includes(e.key)) return; const row = { prevented: null }; window.__k.push(row); setTimeout(() => { row.prevented = e.defaultPrevented; }, 0); }, true);
window.__p = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  leaf() { return app.workspace.getMostRecentLeaf(app.workspace.rootSplit); },
  async open(file, mode) {
    document.querySelectorAll('.modal-close-button').forEach((b) => b.click());
    const leaf = this.leaf();
    await leaf.openFile(app.vault.getAbstractFileByPath(file));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: mode === 'reading' ? 'preview' : 'source', source: mode === 'source' });
    await leaf.setViewState(st, { focus: true });
    await this.sleep(500);
    if (this.scroller() && mode === 'reading') this.scroller().scrollTop = 0;
    window.getSelection().removeAllRanges();
    await this.sleep(100);
  },
  root() { return this.leaf().view.containerEl; },
  scroller() { return this.root().querySelector('.markdown-preview-view'); },
  end(node, offset) {
    if (!node) return null;
    const el = node.nodeType === 1 ? node : node.parentElement;
    const block = el.closest('.inline-title, h1, p, li, td, th, pre') || el;
    let at = null;
    try { const r = document.createRange(); r.setStart(block, 0); r.setEnd(node, offset); at = r.toString().length; } catch {}
    return { tag: block.tagName, text: block.textContent.slice(0, 32), at };
  },
  sel() {
    const s = window.getSelection();
    const t = s.toString();
    return { type: s.type, text: t.length > 160 ? t.slice(0, 80) + ' … ' + t.slice(-60) : t, length: t.length,
      anchor: this.end(s.anchorNode, s.anchorOffset), focus: this.end(s.focusNode, s.focusOffset),
      scrollTop: this.scroller() ? Math.round(this.scroller().scrollTop) : null };
  },
  point(needle, delta) {
    const w = document.createTreeWalker(this.leaf().view.contentEl, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = w.nextNode())) {
      const i = n.data.indexOf(needle);
      if (i < 0) continue;
      const r = document.createRange(); r.setStart(n, i + delta); r.setEnd(n, i + delta + 1);
      const b = r.getBoundingClientRect();
      if (b.height) return { x: b.left + 1, y: b.top + b.height / 2 };
    }
    return null;
  },
  titleEl() { return Array.from(this.root().querySelectorAll('.inline-title')).find((e) => e.getBoundingClientRect().height > 0); },
  snap() {
    const a = document.activeElement; const el = this.titleEl(); const v = this.leaf().view;
    return { file: v.file && v.file.path, mode: v.getMode && v.getMode(), title: el ? el.textContent : null,
      headerTitle: (this.root().querySelector('.view-header-title') || {}).textContent,
      active: a ? a.tagName + '.' + String(a.className).slice(0, 60) : null, inTitle: !!(el && a === el),
      sel: this.sel(), cursor: v.editor && v.getMode() === 'source' ? v.editor.getCursor() : null,
      notices: Array.from(document.querySelectorAll('.notice')).map((n) => n.textContent),
      tooltips: Array.from(document.querySelectorAll('.tooltip')).map((n) => n.className + ': ' + n.textContent),
      modal: Array.from(document.querySelectorAll('.modal, .prompt')).map((n) => n.textContent.slice(0, 160)) };
  },
};
return true;`);

const open = (f, m = 'reading') => c.evaluate(`await window.__p.open(${JSON.stringify(f)}, ${JSON.stringify(m)}); return true;`);
const sel = () => c.evaluate('return window.__p.sel();');
const snap = () => c.evaluate('return window.__p.snap();');
const point = async (needle, delta) => {
  const p = await c.evaluate(`return window.__p.point(${JSON.stringify(needle)}, ${delta});`);
  if (!p) throw new Error('no text ' + needle);
  return p;
};
let lastClick = 0;
// A click further from the last one than the double-click time.
async function click(needle, delta, opts = {}) {
  const wait = 700 - (Date.now() - lastClick);
  if (wait > 0) await sleep(wait);
  const p = await point(needle, delta);
  for (let n = 1; n <= (opts.count || 1); n++) await c.clickAt(p.x, p.y, { clickCount: n, mods: opts.mods || {} });
  lastClick = Date.now();
  await sleep(150);
}
const shiftClick = (needle, delta) => click(needle, delta, { mods: { shift: true } });
const S = { shift: true }; const CS = { ctrl: true, shift: true };
const name = (k, m = {}) => [...Object.keys(m), k].join('+');
async function press(k, m = {}) {
  await c.evaluate('window.__k = []; return true;');
  await c.pressKey(k, m);
  await sleep(250);
  const s = await sel();
  s.key = name(k, m);
  s.prevented = await c.evaluate('return window.__k.map((k) => k.prevented);');
  return s;
}
const presses = async (list) => { const r = []; for (const [k, m] of list) r.push(await press(k, m)); return r; };

await c.evaluate(`app.workspace.leftSplit.expand(); app.workspace.rightSplit.collapse(); return true;`);

// ---- the selection ----------------------------------------------------------
await step('s10-shift-click', async (r) => {
  await open('Select.md');
  await shiftClick('gamma', 2); r.withNothingClicked = await sel();
  await open('Select.md');
  await click('gamma', 2); r.click = await sel();
  await shiftClick('Last words', 5); r.shiftClickAfter = await sel();
  await shiftClick('delta', 2); r.shiftClickNearer = await sel();
  await shiftClick('Heading one', 3); r.shiftClickBeforeTheAnchor = await sel();
  await click('Last words', 2); r.plainClickClears = await sel();
  await shiftClick('first item', 3); r.shiftClickFromTheNewClick = await sel();
});
await step('s11-shift-click-after-a-drag-a-word-a-line', async (r) => {
  await open('Select.md');
  const a = await point('beta', 0); const b = await point('delta', 0);
  await c.drag(a.x, a.y, b.x, b.y); await sleep(150); r.drag = await sel();
  await shiftClick('paragraph with', 3); r.shiftClickAfterDrag = await sel();
  await shiftClick('Alpha', 2); r.shiftClickBeforeDrag = await sel();
  await click('gamma', 2, { count: 2 }); r.word = await sel();
  await shiftClick('epsilon', 3); r.wordThenShiftClick = await sel();
  await shiftClick('Alpha', 2); r.wordThenShiftClickBefore = await sel();
  await click('gamma', 2, { count: 3 }); r.triple = await sel();
  await shiftClick('paragraph with', 3); r.tripleThenShiftClick = await sel();
  await shiftClick('Heading one', 3); r.tripleThenShiftClickBefore = await sel();
});
await step('s12-shift-click-on-a-link-a-code-block-a-cell-the-title', async (r) => {
  await open('Select.md');
  await click('gamma', 2); await shiftClick('two', 1); r.cell = await sel();
  await shiftClick('code line', 4); r.code = await sel();
  r.titlePoint = await c.evaluate(`const b = window.__p.titleEl().getBoundingClientRect(); return { x: b.left + 20, y: b.top + b.height / 2 };`);
  await sleep(700); await c.clickAt(r.titlePoint.x, r.titlePoint.y, { mods: S }); lastClick = Date.now(); await sleep(200);
  r.title = await snap();
  await open('Select.md');
  await click('gamma', 2); await shiftClick('link text', 3); await sleep(500);
  r.link = await sel(); r.linkSnap = await snap();
  r.leaves = await c.evaluate(`return app.workspace.getLeavesOfType('markdown').length;`);
});
const EXTEND = [['ArrowRight', S], ['ArrowLeft', S], ['ArrowDown', S], ['ArrowUp', S], ['Home', S], ['End', S],
  ['PageDown', S], ['PageUp', S], ['ArrowRight', CS], ['ArrowLeft', CS], ['ArrowDown', CS], ['ArrowUp', CS], ['Home', CS], ['End', CS]];
await step('s13-extend-from-a-bare-click', async (r) => {
  r.keys = [];
  for (const [k, m] of EXTEND) { await open('Select.md'); await click('gamma', 2); r.keys.push(await press(k, m)); }
});
await step('s14-extend-a-range', async (r) => {
  r.keys = [];
  for (const [k, m] of EXTEND) {
    await open('Select.md'); await click('beta', 1); await shiftClick('delta', 2); r.start = await sel();
    r.keys.push(await press(k, m)); r.keys.push({ again: true, ...(await press(k, m)) });
  }
});
await step('s15-extend-a-backward-range', async (r) => {
  r.keys = [];
  for (const [k, m] of EXTEND) {
    await open('Select.md'); await click('delta', 2); await shiftClick('beta', 1); r.start = await sel();
    r.keys.push(await press(k, m));
  }
});
await step('s16-extend-across-blocks', async (r) => {
  const from = async (a, ad, b, bd) => { await open('Select.md'); await click(a, ad); await shiftClick(b, bd); };
  await from('delta', 0, 'epsilon.', 7); r.rightAtBlockEnd = await presses(Array(4).fill(['ArrowRight', S]));
  await from('delta', 0, 'epsilon.', 3); r.wordRight = await presses(Array(4).fill(['ArrowRight', CS]));
  await from('paragraph with', 3, 'Second', 1); r.wordLeft = await presses(Array(4).fill(['ArrowLeft', CS]));
  await from('delta', 0, 'epsilon.', 3); r.down = await presses(Array(12).fill(['ArrowDown', S]));
  await from('delta', 0, 'gamma', 3); r.up = await presses(Array(5).fill(['ArrowUp', S]));
  await from('beta', 0, 'gamma', 0); r.throughTheAnchor = await presses(Array(7).fill(['ArrowLeft', S]));
});
await step('s17-plain-keys-with-a-range', async (r) => {
  r.keys = [];
  for (const k of ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End', 'PageDown', 'Escape']) {
    await open('Select.md'); await click('beta', 1); await shiftClick('delta', 2);
    r.keys.push(await press(k)); await sleep(300); r.keys.push({ later: true, ...(await sel()) });
  }
});
await step('s18-select-all-and-copy', async (r) => {
  await open('Select.md');
  r.selectAllAtOnce = await press('a', { ctrl: true });
  await click('gamma', 2);
  r.selectAll = await press('a', { ctrl: true });
  await press('c', { ctrl: true }); const t = await c.readClipboard();
  r.copied = { length: t.length, head: t.slice(0, 260), tail: t.slice(-60) };
  r.extendAll = await presses([['ArrowLeft', S], ['ArrowUp', S]]);
  await open('Select.md');
  await click('beta', 0); await shiftClick('first item', 5); await press('c', { ctrl: true });
  r.copiedRange = await c.readClipboard();
});

// What Ctrl+A leaves behind: the DOM selection stays as it was, so what does it
// show, what does a copy take, and what ends it?
await step('s19-what-select-all-is', async (r) => {
  await c.evaluate(`await app.vault.create('Marked.md', '---\\nkind: note\\n---\\n# Top\\n\\nSome **bold** text.\\r\\n\\r\\nMore *words* here.\\n'); return true;`);
  const look = () => c.evaluate(`const v = window.__p.leaf().view; const s = window.__p.scroller();
    return { container: v.containerEl.className, content: v.contentEl.className, scroller: s.className, sizer: (s.firstElementChild || {}).className,
      blocks: Array.from(s.querySelectorAll('.el-p, .el-h1')).slice(0, 3).map((e) => ({ cls: e.className, bg: getComputedStyle(e).backgroundColor })), sel: window.__p.sel(), notices: Array.from(document.querySelectorAll('.notice')).map((n) => n.textContent) };`);
  const copy = async () => { await c.evaluate(`document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`); await c.writeClipboard('untouched'); await press('c', { ctrl: true });
    return c.evaluate(`const cb = window.require('electron').clipboard; return { text: cb.readText(), html: cb.readHTML(), formats: cb.availableFormats(), notices: Array.from(document.querySelectorAll('.notice')).map((n) => n.textContent) };`); };
  await open('Marked.md'); r.before = await look();
  r.copyWithNothingSelected = await copy();
  await click('text.', 1); r.copyWithABareClick = await copy();
  await press('a', { ctrl: true }); r.after = await look(); r.copy = await copy(); r.copyAgain = await copy();
  const shot = await c.send('Page.captureScreenshot', { format: 'png' }); if (process.env.SHOTS) fs.writeFileSync(path.join(process.env.SHOTS, 'select-all.png'), Buffer.from(shot.data, 'base64'));
  await press('Escape'); r.copyAfterEscape = await copy();
  await open('Marked.md'); await click('text.', 1); await press('a', { ctrl: true }); await click('words', 2); r.copyAfterAClick = await copy();
  await open('Marked.md'); await click('Some', 1); await shiftClick('words', 2); await press('a', { ctrl: true }); r.rangeThenSelectAll = await look(); r.copyOfThat = await copy();
  await open('Marked.md'); await click('Some', 1); await shiftClick('words', 2); r.copyOfARange = await copy();
});
await step('s1a-words-and-punctuation', async (r) => {
  await c.evaluate(`await app.vault.create('Words.md', "one, two -- three (four) five's a_b 3.14 end\\n\\n" + 'long line of words '.repeat(16) + '\\n\\ntail\\n'); return true;`);
  await open('Words.md'); await click('one,', 0); await shiftClick('one,', 1); r.right = await presses(Array(12).fill(['ArrowRight', CS]));
  await open('Words.md'); await click('end', 2); await shiftClick('end', 1); r.left = await presses(Array(12).fill(['ArrowLeft', CS]));
  await open('Words.md'); await click('two', 0); await shiftClick('three', 3); r.wrapped = await presses([['ArrowDown', S], ['ArrowDown', S], ['ArrowDown', S], ['End', S], ['End', S], ['Home', S], ['Home', S], ['ArrowUp', S], ['ArrowUp', S], ['ArrowDown', S]]);
  await open('Words.md'); await click('tail', 1); await shiftClick('tail', 3); r.lastLineDown = await presses([['ArrowDown', S], ['ArrowDown', S]]);
});
await step('s1b-horizontal-through-lists-cells-and-code', async (r) => {
  const from = async (a, ad, b, bd) => { await open('Select.md'); await click(a, ad); await shiftClick(b, bd); };
  await from('inside it', 0, 'second item', 9); r.right = await presses(Array(22).fill(['ArrowRight', S]));
  await from('Last words', 4, 'Last words', 1); r.left = await presses(Array(24).fill(['ArrowLeft', S]));
});
await step('s1d-right-to-left', async (r) => {
  await c.evaluate(`await app.vault.create('Rtl.md', 'שלום עולם טוב מאוד\\n'); return true;`);
  r.keys = [];
  for (const [k, m] of [['ArrowLeft', S], ['ArrowRight', S], ['ArrowLeft', CS], ['ArrowRight', CS], ['Home', S], ['End', S]]) {
    await open('Rtl.md'); await click('עולם', 1); await shiftClick('טוב', 1); r.start = await sel(); r.keys.push(await press(k, m));
  }
});
await step('s1c-document-ends-from-a-scrolled-place', async (r) => {
  const at = async () => { await open('Select.md'); await c.evaluate(`window.__p.scroller().scrollTop = 500; await window.__p.sleep(300); return true;`); await click('paragraph 20 with', 2); await shiftClick('paragraph 22 with', 2); };
  r.keys = [];
  for (const [k, m] of [['Home', CS], ['End', CS], ['PageUp', S], ['PageDown', S], ['PageUp', CS], ['PageDown', CS]]) { await at(); r.start = await sel(); r.keys.push(await press(k, m), { again: true, ...(await press(k, m)) }); }
  await at(); r.arrowsPastTheEdge = await presses(Array(24).fill(['ArrowDown', S]));
});

// ---- the title in reading view ----------------------------------------------
let n = 0;
async function fresh(mode) {
  const base = `Case ${++n}`;
  await c.evaluate(`
    await app.vault.create(${JSON.stringify(base + '.md')}, 'body words of the note\\n\\nsecond line\\n');
    await app.vault.modify(app.vault.getAbstractFileByPath('Linker.md'), 'to [[${base}]]\\n'); await window.__p.sleep(500); return true;`);
  await open(base + '.md', mode);
  return base;
}
const fixed = ['Select.md', 'Other.md', 'Linker.md', 'Marked.md', 'Words.md', 'Rtl.md'];
const files = async () => ({ files: fs.readdirSync(VAULT).filter((f) => f.endsWith('.md') && !fixed.includes(f)).sort(), linker: fs.readFileSync(vp('Linker.md'), 'utf8') });
// The case's own note, whatever it is called by now, goes when the case ends.
const cleanup = () => c.evaluate(`
  document.querySelectorAll('.notice').forEach((n) => n.remove());
  await window.__p.open('Other.md', 'reading');
  for (const f of app.vault.getFiles()) if (!['Select.md', 'Other.md', 'Linker.md', 'Taken.md', 'Marked.md', 'Words.md', 'Rtl.md'].includes(f.path)) await app.vault.delete(f, true);
  return true;`);
async function clickTitle(count = 1) {
  const wait = 700 - (Date.now() - lastClick); if (wait > 0) await sleep(wait);
  const p = await c.evaluate(`const el = window.__p.titleEl(); const r = document.createRange(); r.selectNodeContents(el); const b = r.getBoundingClientRect(); return { x: b.right + 8, y: b.top + b.height / 2, mid: b.left + b.width / 4 };`);
  for (let i = 1; i <= count; i++) await c.clickAt(count > 1 ? p.mid : p.x, p.y, { clickCount: i });
  lastClick = Date.now(); await sleep(250);
}
await step('s20-title-in-reading-view', async (r) => {
  await fresh('reading');
  r.markup = await c.evaluate(`const el = window.__p.titleEl(); const cs = getComputedStyle(el);
    return { attributes: Object.fromEntries(Array.from(el.attributes).map((a) => [a.name, a.value])), editable: el.isContentEditable, cursor: cs.cursor, userSelect: cs.userSelect, parent: el.parentElement.className };`);
  await clickTitle(); r.click = await snap();
  await c.typeText('X'); r.typed = await snap(); r.whileTyping = await files();
  r.keys = await presses([['Home'], ['End', S], ['ArrowLeft'], ['ArrowRight', CS]]);
  await press('a', { ctrl: true }); r.selectAll = await snap();
  await press('Escape'); await clickTitle(2); r.doubleClick = await snap();
  await press('Escape');
});
await cleanup();
for (const mode of ['reading', 'live']) {
  for (const key of ['Enter', 'Escape', 'Tab', 'ArrowDown', 'ArrowUp']) {
    await step(`s21-${mode}-typed-then-${key}`, async (r) => {
      r.note = await fresh(mode); await clickTitle(); await c.typeText('X');
      await press(key); r.after = await snap(); await sleep(900); r.later = await snap(); Object.assign(r, await files());
      await cleanup();
    });
  }
}

for (const key of ['Tab', 'ArrowDown']) {
  await step(`s22-live-refused-name-then-${key}`, async (r) => {
    r.note = await fresh('live'); await clickTitle(); await c.typeText(':x');
    await press(key); r.after = await snap(); await sleep(900); Object.assign(r, await files());
    await cleanup();
  });
}

// ---- losing the focus -------------------------------------------------------
const LOSE = {
  text: () => click('body words', 6),
  files: async () => { const b = await c.rect('.nav-files-container'); await c.clickAt(b.cx, b.y + b.h - 20); },
  switcher: () => c.pressKey('o', { ctrl: true }),
  modeSwitch: () => c.pressKey('e', { ctrl: true }),
  otherNote: () => c.clickElement('.nav-file-title[data-path="Other.md"]'),
};
for (const mode of ['reading', 'live', 'source']) {
  for (const [how, lose] of Object.entries(LOSE)) {
    await step(`s30-${mode}-blur-by-${how}`, async (r) => {
      r.note = await fresh(mode); await clickTitle(); await c.typeText('X'); r.typed = await snap();
      await lose(); await sleep(150); r.after = await snap(); await sleep(1200); r.later = await snap(); Object.assign(r, await files());
      if (how === 'switcher') { await c.pressKey('Escape'); await sleep(300); r.closed = await snap(); }
      await cleanup();
    });
  }
}
const NAMES = { unchanged: null, empty: '', spaces: '   ', taken: 'Taken', slash: 'a/b', colon: 'a:b', hash: 'a#b', dot: '.hidden', padded: '  Padded name  ', caseOnly: 'CASE' };
for (const mode of ['reading', 'live']) {
  for (const [what, text] of Object.entries(NAMES)) {
    for (const how of ['blur', 'Enter']) {
      await step(`s31-${mode}-${what}-by-${how}`, async (r) => {
        r.note = await fresh(mode); await clickTitle();
        if (text !== null) {
          await press('a', { ctrl: true }); await c.pressKey('Backspace');
          await c.typeText(what === 'caseOnly' ? r.note.toUpperCase() : text);
        }
        r.typed = await snap();
        if (how === 'blur') await click('body words', 6); else await press('Enter');
        r.after = await snap(); await sleep(900); r.later = await snap(); Object.assign(r, await files());
        await cleanup();
      });
    }
  }
}
await step('s32-window-loses-the-focus', async (r) => {
  r.note = await fresh('reading'); await clickTitle(); await c.typeText('X');
  r.hadFocus = await c.evaluate('return document.hasFocus();');
  await c.evaluate(`window.require('electron').remote.getCurrentWindow().blur(); return true;`);
  await sleep(1000); r.hasFocus = await c.evaluate('return document.hasFocus();'); r.after = await snap(); Object.assign(r, await files());
});

out.windowTitleAtEnd = await title();
save();
c.close();
process.exit(0);
