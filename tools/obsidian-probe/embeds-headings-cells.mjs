// Image embeds inside a heading, a table cell and a callout title, in the
// reading view and in Live Preview: is the picture drawn there (and not its
// link or its source), at what size, where its foot is against the text's
// baseline, and how tall the heading line, the cell and the title grow.
// `![[pic.png]]`, `![[pic.png|100]]`, `![alt](pic.png)` and a remote
// `![](http://…)` served by this process (`HTTP_PORT`), each in each place;
// a paragraph as the control, and a picture shorter than its line (`|20`)
// in a paragraph and a heading, for the alignment; in a cell `![[pic.png\|100]]` (escaped) and
// `![[pic.png|100]]` (not), since a cell is cut at `|`.
// Phases: fixtures | run. `SHOTS` names a folder for screenshots.
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import zlib from 'node:zlib';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT, RESULTS = process.env.RESULTS, SHOTS = process.env.SHOTS;
const PORT = Number(process.env.HTTP_PORT || 8743);
const BASE = `http://127.0.0.1:${PORT}`;
const T0 = Date.now();
const out = { phase, startedAt: new Date().toISOString(), steps: {}, httpLog: [] };
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1)); };
async function step(name, fn) {
  const t = Date.now();
  try { const v = await fn(); out.steps[name] = { ok: true, ms: Date.now() - t, value: v }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  save(); return out.steps[name];
}

function png(w, h, rgb) {
  let raw = Buffer.alloc(0);
  const row = Buffer.alloc(w * 3);
  for (let x = 0; x < w; x++) { row[x * 3] = rgb[0]; row[x * 3 + 1] = rgb[1]; row[x * 3 + 2] = rgb[2]; }
  for (let y = 0; y < h; y++) raw = Buffer.concat([raw, Buffer.from([0]), row]);
  const table = [];
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; table[n] = c >>> 0; }
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    let crc = 0xffffffff;
    for (const b of td) crc = table[(crc ^ b) & 0xff] ^ (crc >>> 8);
    const c = Buffer.alloc(4); c.writeUInt32BE((crc ^ 0xffffffff) >>> 0);
    return Buffer.concat([len, td, c]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const PIC = png(120, 60, [0x30, 0x80, 0xc0]);
const REMOTE = png(120, 60, [0xc0, 0x50, 0x30]);
const R = `${BASE}/remote.png`;

const NOTE = [
  'Para ![[pic.png]] words',
  '',
  'Small ![[pic.png|20]] words',
  '',
  '## Small ![[pic.png|20]] h2',
  '',
  '# H1 ![[pic.png]] words',
  '',
  '## H2 ![[pic.png|100]] sized',
  '',
  '### H3 ![alt](pic.png) markdown',
  '',
  `#### H4 ![](${R}) remote`,
  '',
  '# ![[pic.png]]',
  '',
  '| Col A | Col B |',
  '| --- | --- |',
  '| cell ![[pic.png]] x | esc ![[pic.png\\|100]] y |',
  `| md ![alt](pic.png) z | rem ![](${R}) w |`,
  '| raw ![[pic.png|100]] v | last |',
  '',
  '> [!note] T1 ![[pic.png]] words',
  '> body one',
  '',
  '> [!tip] T2 ![[pic.png|100]] sized',
  '> body two',
  '',
  '> [!info] T3 ![alt](pic.png) markdown',
  '> body three',
  '',
  `> [!warning] T4 ![](${R}) remote`,
  '> body four',
  '',
  'End.',
  '',
].join('\n');

if (phase === 'fixtures') {
  fs.writeFileSync(path.join(VAULT, 'pic.png'), PIC);
  fs.writeFileSync(path.join(VAULT, 'Cells.md'), NOTE);
  console.log('fixtures written');
  process.exit(0);
}

const server = http.createServer((req, res) => {
  out.httpLog.push({ t: Date.now() - T0, url: req.url });
  if (req.url === '/remote.png') { res.writeHead(200, { 'Content-Type': 'image/png' }); res.end(REMOTE); return; }
  res.writeHead(404, { 'Content-Type': 'text/plain' }); res.end('nope');
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));

const c = await connect();
const shot = async (name) => {
  if (!SHOTS) return null;
  fs.mkdirSync(SHOTS, { recursive: true });
  const r = await c.send('Page.captureScreenshot', { format: 'png' });
  const f = path.join(SHOTS, name + '.png');
  fs.writeFileSync(f, Buffer.from(r.data, 'base64'));
  return f;
};

await step('title-start', () => c.evaluate(`return document.title;`));
await step('version', () => c.evaluate(`return { version: require('electron').ipcRenderer.sendSync('version'), apiVersion: (window.apiVersion||null), ua: navigator.userAgent };`));

const OPEN = (mode) => `
  const ls = app.workspace.getLeavesOfType('markdown');
  const leaf = ls.length ? ls[0] : app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Cells.md'));
  app.workspace.setActiveLeaf(leaf, { focus: true });
  await new Promise(r => setTimeout(r, 400));
  const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: ${JSON.stringify(mode)}, source: false });
  await leaf.setViewState(st);
  await new Promise(r => setTimeout(r, 1500));
  return leaf.getViewState().state;`;

// Every <img> (and every missing-image span) under `root`: its box, its
// attributes and wrapper, the place it sits in (heading, cell, callout
// title, paragraph, line), that place's box and text, and the baseline of
// the text beside the picture -- the top of a zero-size inline-block put in
// just after the picture's wrapper, removed again.
const DUMP_FN = `
  const R = (el) => { if (!el) return null; const b = el.getBoundingClientRect(); return { x: Math.round(b.x*100)/100, y: Math.round(b.y*100)/100, w: Math.round(b.width*100)/100, h: Math.round(b.height*100)/100 }; };
  const place = (i) => {
    const sel = ['h1','h2','h3','h4','h5','h6','td','th','.callout-title-inner','.callout-content','p','.cm-line'];
    for (const s of sel) { const e = i.closest(s); if (e) return [s, e]; }
    return [null, null];
  };
  const dump = (root) => Array.from(root.querySelectorAll('img, .internal-embed')).filter(i => i.tagName === 'IMG' || !i.querySelector('img')).map(i => {
    const [kind, el] = place(i);
    const wrap = i.closest('.internal-embed') || i;
    const mark = document.createElement('span');
    mark.style.cssText = 'display:inline-block;width:0;height:0;';
    wrap.after(mark);
    const baseline = Math.round(mark.getBoundingClientRect().y * 100) / 100;
    mark.remove();
    const cs = getComputedStyle(i);
    const ws = getComputedStyle(wrap);
    // The font's own ascent and descent at the place's computed font.
    const ctx = document.createElement('canvas').getContext('2d');
    const pf = el ? getComputedStyle(el) : cs;
    ctx.font = pf.fontWeight + ' ' + pf.fontSize + ' ' + pf.fontFamily;
    const tm = ctx.measureText('Hxg');
    return { tag: i.tagName, cls: i.className, src: i.getAttribute('src'), alt: i.getAttribute('alt'), width: i.getAttribute('width'), height: i.getAttribute('height'),
      rect: R(i), complete: i.complete, naturalWidth: i.naturalWidth, display: cs.display, verticalAlign: cs.verticalAlign, maxWidth: cs.maxWidth,
      wrapper: wrap === i ? null : { cls: wrap.className, tag: wrap.tagName, display: ws.display, verticalAlign: ws.verticalAlign, rect: R(wrap), src: wrap.getAttribute('src'), width: wrap.getAttribute('width') },
      fontAscent: Math.round(tm.fontBoundingBoxAscent * 100) / 100, fontDescent: Math.round(tm.fontBoundingBoxDescent * 100) / 100,
      baseline, place: kind, placeRect: R(el), placeText: el ? el.textContent.slice(0, 120) : null,
      placeFont: el ? getComputedStyle(el).fontSize + '/' + getComputedStyle(el).lineHeight : null,
      placeHtml: el ? (el.outerHTML.length < 1500 ? el.outerHTML : el.outerHTML.slice(0, 1500) + '…') : null };
  });`;

const RV_DUMP = `${DUMP_FN}
  const pv = app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-preview-view');
  const tables = Array.from(pv.querySelectorAll('table')).map(t => ({ rows: Array.from(t.rows).map(r => Array.from(r.cells).map(c => ({ text: c.textContent, rect: R(c), html: c.innerHTML.slice(0, 600) }))) }));
  const headings = Array.from(pv.querySelectorAll('h1,h2,h3,h4,h5,h6')).map(h => ({ tag: h.tagName, text: h.textContent, rect: R(h), html: h.outerHTML.slice(0, 900) }));
  const titles = Array.from(pv.querySelectorAll('.callout-title')).map(h => ({ text: h.textContent, rect: R(h), inner: R(h.querySelector('.callout-title-inner')), html: h.outerHTML.slice(0, 1500) }));
  return { imgs: dump(pv), tables, headings, titles };`;

const LP_DUMP = `${DUMP_FN}
  const view = app.workspace.activeLeaf.view;
  const content = view.containerEl.querySelector('.cm-content');
  const lines = Array.from(content.children).map(el => { const cs = getComputedStyle(el); return { tag: el.tagName, cls: el.className, text: el.textContent.slice(0, 120), rect: R(el), font: cs.fontSize + '/' + cs.lineHeight, padding: cs.paddingTop + ' ' + cs.paddingBottom,
    spans: el.classList.contains('cm-line') ? Array.from(el.children).map(k => ({ tag: k.tagName, cls: k.className, text: k.textContent.slice(0, 40), rect: R(k), font: getComputedStyle(k).fontSize + '/' + getComputedStyle(k).lineHeight, verticalAlign: getComputedStyle(k).verticalAlign })) : null }; });
  const tables = Array.from(content.querySelectorAll('table')).map(t => ({ widget: (t.closest('.cm-embed-block, .cm-table-widget') || {}).className, rows: Array.from(t.rows).map(r => Array.from(r.cells).map(c => ({ text: c.textContent, rect: R(c), html: c.innerHTML.slice(0, 600) }))) }));
  const titles = Array.from(content.querySelectorAll('.callout-title')).map(h => ({ text: h.textContent, rect: R(h), widget: (h.closest('.cm-embed-block, .cm-callout') || {}).className, html: h.outerHTML.slice(0, 1500) }));
  return { contentRect: R(content), lines, imgs: dump(content), tables, titles };`;

const SCROLL_ALL = (sel) => `const s = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(sel)}); for (let y = 0; y < s.scrollHeight + 600; y += 300) { s.scrollTop = y; await new Promise(r => setTimeout(r, 200)); } s.scrollTop = 0; await new Promise(r => setTimeout(r, 1000)); return s.scrollHeight;`;

await step('rv-open', () => c.evaluate(OPEN('preview')));
await step('rv-scroll', () => c.evaluate(SCROLL_ALL('.markdown-preview-view')));
await step('rv-dump', () => c.evaluate(RV_DUMP));
await step('rv-shot-top', () => shot('rv-top'));
await step('rv-scroll-mid', () => c.evaluate(`const s = app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-preview-view'); s.scrollTop = s.scrollHeight / 2 - 300; await new Promise(r => setTimeout(r, 1000)); return s.scrollTop;`));
await step('rv-shot-mid', () => shot('rv-mid'));
await step('rv-scroll-end', () => c.evaluate(`const s = app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-preview-view'); s.scrollTop = s.scrollHeight; await new Promise(r => setTimeout(r, 1000)); return s.scrollTop;`));
await step('rv-shot-end', () => shot('rv-end'));

await step('lp-open', () => c.evaluate(OPEN('source')));
// Park the cursor on the last line so no case shows its source.
await step('lp-cursor-end', () => c.evaluate(`const ed = app.workspace.activeLeaf.view.editor; const n = ed.lineCount(); ed.focus(); ed.setCursor({ line: n - 1, ch: 0 }); await new Promise(r => setTimeout(r, 1500)); return ed.getCursor();`));
await step('lp-scroll', () => c.evaluate(SCROLL_ALL('.cm-scroller')));
await step('lp-dump', () => c.evaluate(LP_DUMP));
await step('lp-shot-top', () => shot('lp-top'));
await step('lp-scroll-mid', () => c.evaluate(`const s = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-scroller'); s.scrollTop = s.scrollHeight / 2 - 300; await new Promise(r => setTimeout(r, 1000)); return s.scrollTop;`));
await step('lp-shot-mid', () => shot('lp-mid'));
await step('lp-scroll-end', () => c.evaluate(`const s = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-scroller'); s.scrollTop = s.scrollHeight; await new Promise(r => setTimeout(r, 1000)); return s.scrollTop;`));
await step('lp-shot-end', () => shot('lp-end'));
// The cursor on the H1 line (line 6): does the heading show its source,
// and the picture with it?
await step('lp-cursor-on-h1', () => c.evaluate(`const ed = app.workspace.activeLeaf.view.editor; const s = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-scroller'); s.scrollTop = 0; ed.setCursor({ line: 6, ch: 2 }); await new Promise(r => setTimeout(r, 1200)); return ed.getLine(6);`));
await step('lp-dump-cursor-h1', () => c.evaluate(`
  const content = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content');
  const R = (el) => { if (!el) return null; const b = el.getBoundingClientRect(); return { x: Math.round(b.x*100)/100, y: Math.round(b.y*100)/100, w: Math.round(b.width*100)/100, h: Math.round(b.height*100)/100 }; };
  return Array.from(content.children).slice(0, 10).map(el => ({ cls: el.className, text: el.textContent.slice(0, 120), rect: R(el), imgs: el.querySelectorAll('img').length, html: el.outerHTML.slice(0, 1500) }));`));
await step('lp-shot-cursor-h1', () => shot('lp-cursor-h1'));
await step('title-end', () => c.evaluate(`return document.title;`));
c.close();
server.close();
save();
console.log('done');
process.exit(0);
