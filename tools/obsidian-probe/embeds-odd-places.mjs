// Note embeds (and, as controls, an image and a remote image) in the places
// an embed is not a paragraph of its own: a heading, a table cell, a callout
// title, a list item's continuation, a blockquote and a footnote definition.
// `![[Target]]`, `![[Target#Sec]]`, `![[Target#^blk]]`, `![[Nope]]` (no such
// note), `![[pic.png]]` and `![](http://…)` in each, in the reading view and
// in Live Preview: what is drawn (the embed, a link, the source), its markup
// and box, the place's box, and what a click on it does.
//
//   s01  reading view: every embed element with its place
//   s02  Live Preview, the cursor parked at the end: the same
//   s03  Live Preview: the cursor put on each place's line
//   s04  reading view: a click on the note embed of each place
//   s05  Live Preview: a click on the note embed of each place
//
// Phases: fixtures | run. `SHOTS` names a folder for screenshots;
// `HTTP_PORT` the port the remote image is served on.
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import zlib from 'node:zlib';
import { probe, sleep } from './probe-lib.mjs';

const PORT = Number(process.env.HTTP_PORT || 8744);
const R = `http://127.0.0.1:${PORT}/remote.png`;
const SHOTS = process.env.SHOTS;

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

const KINDS = [
  ['note', '![[Target]]'],
  ['heading', '![[Target#Sec]]'],
  ['block', '![[Target#^blk]]'],
  ['missing', '![[Nope]]'],
  ['image', '![[pic.png]]'],
  ['remote', `![](${R})`],
];
// One note per place, so a place's embeds are found by the note open.
const NOTES = {
  heading: KINDS.map(([k, e]) => `## H ${k} ${e} tail\n`).join('\n') + '\n# ' + KINDS[0][1] + '\n\nEnd.\n',
  cell: ['| A | B |', '| --- | --- |', ...KINDS.map(([k, e]) => `| ${k} | c ${e} d |`), '', 'End.', ''].join('\n'),
  title: KINDS.map(([k, e]) => `> [!note] T ${k} ${e} tail\n> body ${k}\n`).join('\n') + '\nEnd.\n',
  list: KINDS.map(([k, e]) => `- item ${k}\n  ${e}\n- same ${k} ${e} tail\n`).join('') + '\nEnd.\n',
  quote: KINDS.map(([k, e]) => `> quote ${k} ${e} tail\n\n> ${e}\n`).join('\n') + '\nEnd.\n',
  footnote: 'Refs' + KINDS.map(([k], i) => ` ${k}[^${i + 1}]`).join('') + ' alone[^9].\n\n' + KINDS.map(([k, e], i) => `[^${i + 1}]: fn ${k} ${e} tail`).join('\n') + `\n[^9]: ${KINDS[0][1]}\n\nEnd.\n`,
  para: KINDS.map(([k, e]) => `para ${k} ${e} tail\n`).join('\n') + '\nEnd.\n',
};
const files = {
  'Target.md': '# Target\n\nIntro line of target.\n\n## Sec\n\nSection body.\n\nBlock para. ^blk\n\n## Other\n\nOther body.\n',
};
for (const [place, text] of Object.entries(NOTES)) files[`P-${place}.md`] = text;

if (process.argv[2] === 'fixtures') fs.writeFileSync(path.join(process.env.VAULT, 'pic.png'), png(120, 60, [0x30, 0x80, 0xc0]));
const p = await probe('embeds-odd-places', { files, config: { 'app.json': { livePreview: true } } });
const { ev, c } = p;

const httpLog = [];
const server = http.createServer((req, res) => {
  httpLog.push(req.url);
  if (req.url === '/remote.png') { res.writeHead(200, { 'Content-Type': 'image/png' }); res.end(png(120, 60, [0xc0, 0x50, 0x30])); return; }
  res.writeHead(404); res.end('nope');
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));

const shot = async (name) => { if (!SHOTS) return; fs.mkdirSync(SHOTS, { recursive: true }); await p.shot(path.join(SHOTS, name + '.png')); };

// Every embed element under the root (the outermost of nested ones) and
// every bare `<img>`, with the place it is in. An embed's source shown as
// text leaves no element: `sources` lists the places whose text holds `![`.
const DUMP = (rootSel) => `
  const root = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(rootSel)});
  const sel = ['h1','h2','h3','h4','td','th','.callout-title-inner','.callout-content','li','blockquote','.footnotes','.cm-line','p'];
  const place = (i) => { for (const s of sel) { const e = i.closest(s); if (e) return [s, e]; } return [null, null]; };
  const els = Array.from(root.querySelectorAll('.internal-embed, img:not(.cm-widgetBuffer)')).filter((i) => !(i.parentElement.closest('.internal-embed')));
  const embeds = els.map((i) => {
    const [kind, el] = place(i); const cs = getComputedStyle(i);
    return { tag: i.tagName, cls: cls(i), src: i.getAttribute('src'), alt: i.getAttribute('alt'), box: box(i), display: cs.display, verticalAlign: cs.verticalAlign,
      text: txt(i).slice(0, 160), place: kind, placeBox: box(el), placeText: el ? txt(el).slice(0, 160) : null, parent: i.parentElement.tagName + '.' + cls(i.parentElement),
      prev: i.previousSibling ? (i.previousSibling.nodeType === 3 ? JSON.stringify(i.previousSibling.textContent.slice(-20)) : i.previousSibling.tagName + '.' + cls(i.previousSibling)) : null,
      html: i.outerHTML.length < 1400 ? i.outerHTML : i.outerHTML.slice(0, 1400) + '…' };
  });
  const sources = Array.from(root.querySelectorAll('h1,h2,h3,h4,td,th,.callout-title-inner,li,blockquote p,.footnotes li,.cm-line,p')).filter((e) => /!\\[/.test(e.textContent)).map((e) => ({ tag: e.tagName, cls: cls(e), text: txt(e).slice(0, 160), box: box(e) }));
  const links = Array.from(root.querySelectorAll('a.internal-link, .cm-hmd-internal-link, .cm-link')).map((a) => ({ tag: a.tagName, cls: cls(a), text: txt(a), href: a.getAttribute('data-href') }));
  return { embeds, sources, links, scrollHeight: root.scrollHeight };`;
const scrollAll = (sel) => ev(`const s = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(sel)}); for (let y = 0; y < s.scrollHeight + 600; y += 300) { s.scrollTop = y; await new Promise(r => setTimeout(r, 150)); } s.scrollTop = 0; await new Promise(r => setTimeout(r, 800)); return true;`);

await p.step('s01', async (o) => {
  for (const place of Object.keys(NOTES)) {
    await p.open(`P-${place}.md`, 'preview'); await sleep(1500);
    await scrollAll('.markdown-reading-view > .markdown-preview-view');
    o[place] = await ev(DUMP('.markdown-reading-view > .markdown-preview-view'));
    o[place].sectionHtml = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-reading-view .markdown-preview-sizer'); return Array.from(v.children).slice(2, 6).map((e) => e.outerHTML.slice(0, 2500));`);
    await shot(`rv-${place}`);
  }
});

await p.step('s02', async (o) => {
  for (const place of Object.keys(NOTES)) {
    await p.open(`P-${place}.md`, 'live'); await sleep(800);
    await ev(`const e = editor(); e.focus(); e.setCursor({ line: e.lineCount() - 1, ch: 0 }); return true;`);
    await sleep(1500);
    await scrollAll('.cm-scroller');
    o[place] = await ev(DUMP('.cm-content'));
    o[place].children = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content'); return Array.from(v.children).map((e) => ({ cls: cls(e), text: txt(e).slice(0, 100), box: box(e) }));`);
    o[place].firstHtml = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content'); return Array.from(v.children).slice(0, 3).map((e) => e.outerHTML.slice(0, 2500));`);
    await shot(`lp-${place}`);
  }
});

// Where the note embed (`![[Target]]`) is written in each place's note.
const NOTE_LINE = { heading: 0, list: 1, quote: 0, footnote: 2, para: 0 };
await p.step('s03', async (o) => {
  for (const [place, line] of Object.entries(NOTE_LINE)) {
    await p.open(`P-${place}.md`, 'live'); await sleep(800);
    await ev(`const e = editor(); e.focus(); e.setCursor({ line: ${line}, ch: 3 }); return true;`);
    await sleep(1200);
    o[place] = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content'); return Array.from(v.children).slice(0, 5).map((e) => ({ cls: cls(e), text: txt(e).slice(0, 120), box: box(e), embeds: e.querySelectorAll('.internal-embed').length, isEmbed: e.classList.contains('internal-embed') }));`);
    await shot(`lp-cursor-${place}`);
  }
});

const clickFirst = async (o, place, mode, rootSel) => {
  await p.open(`P-${place}.md`, mode); await sleep(1500);
  if (mode === 'live') { await ev(`const e = editor(); e.focus(); e.setCursor({ line: e.lineCount() - 1, ch: 0 }); return true;`); await sleep(1200); }
  const r = await ev(`const root = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(rootSel)}); const e = Array.from(root.querySelectorAll('.internal-embed')).find((x) => x.getAttribute('src') === 'Target'); if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise(r => setTimeout(r, 500)); const t = e.querySelector('.markdown-embed-content p, .markdown-embed-content') || e; return { embed: box(e), target: box(t), cls: cls(e) };`);
  if (!r) { o[place] = { found: false }; return; }
  const before = await ev(`return { leaves: leaves(), caret: caret() };`);
  await c.clickAt(r.target.x + Math.min(20, r.target.w / 2), r.target.y + r.target.h / 2);
  await sleep(1200);
  const after = await ev(`return { leaves: leaves(), caret: caret(), focus: focus(), embedsLeft: app.workspace.activeLeaf.view.containerEl.querySelectorAll('.internal-embed').length };`);
  await shot(`${mode}-click-${place}`);
  // The link icon at the embed's corner, where there is one.
  await p.open(`P-${place}.md`, mode); await sleep(1500);
  if (mode === 'live') { await ev(`const e = editor(); e.focus(); e.setCursor({ line: e.lineCount() - 1, ch: 0 }); return true;`); await sleep(1200); }
  const l = await ev(`const root = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(rootSel)}); const e = Array.from(root.querySelectorAll('.internal-embed')).find((x) => x.getAttribute('src') === 'Target'); if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise(r => setTimeout(r, 500)); const k = e.querySelector('.markdown-embed-link'); return k ? { box: box(k), label: k.getAttribute('aria-label'), display: getComputedStyle(k).display } : null;`);
  let afterLink = null;
  if (l && l.box.w > 0) { await c.mouseMove(l.box.x + l.box.w / 2, l.box.y + l.box.h / 2); await sleep(300); await c.clickAt(l.box.x + l.box.w / 2, l.box.y + l.box.h / 2); await sleep(1200); afterLink = await ev(`return { leaves: leaves() };`); }
  o[place] = { found: true, at: r, before, after, link: l, afterLink };
};
await p.step('s04', async (o) => { for (const place of Object.keys(NOTES)) await clickFirst(o, place, 'preview', '.markdown-reading-view > .markdown-preview-view'); });
await p.step('s05', async (o) => { for (const place of Object.keys(NOTES)) await clickFirst(o, place, 'live', '.cm-content'); });

p.out.httpLog = httpLog;
server.close();
await p.end();
