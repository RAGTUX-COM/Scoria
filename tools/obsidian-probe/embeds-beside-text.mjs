// Embeds written among words in a paragraph, the cases the 2026-12-24 and
// 2026-12-25 passes left: a PDF, a base, an audio file, a video and a canvas
// beside text (`Look ![[doc.pdf]] here`), and a picture in a paragraph long
// enough to wrap, where the question is which of the line's rows grow to the
// picture's height in Live Preview. Each wrapped row is found from the
// client rects of the line's characters, one rect per character.
//
//   s01  reading view: every embed with its place, and each paragraph's rows
//   s02  Live Preview, the cursor parked at the end: the same per line
//   s03  Live Preview: the cursor put on each line
//
// Phases: fixtures | run. `SHOTS` names a folder for screenshots;
// `MEDIA_DIR` holds `doc.pdf`, `a.wav` and `v.mp4` (copied in when given).
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { probe, sleep } from './probe-lib.mjs';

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

const LONG = 'Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.';
const KINDS = [
  ['pdf', '![[doc.pdf]]'],
  ['base', '![[b.base]]'],
  ['audio', '![[a.wav]]'],
  ['video', '![[v.mp4]]'],
  ['canvas', '![[c.canvas]]'],
  ['pdfpage', '![[doc.pdf#page=1]]'],
];
const files = {
  ...Object.fromEntries(KINDS.map(([k, e]) => [`K-${k}.md`, `${k} Look ${e} here\n\nEnd.\n`])),
  'Wrap.md': [
    `start ![[pic.png]] ${LONG}`,
    '',
    `${LONG} ![[pic.png]] ${LONG}`,
    '',
    `${LONG} ![[pic.png]]`,
    '',
    `${LONG} ![[pic.png|20]] ${LONG}`,
    '',
    `two ![[pic.png]] ${LONG} ![[pic.png|100]] ${LONG}`,
    '',
    '- item',
    '  ![[pic.png]]',
    '',
    '- item two ![[pic.png]] tail',
    '',
    'End.',
    '',
  ].join('\n'),
  'b.base': 'views:\n  - type: table\n    name: Table\n',
  'c.canvas': '{"nodes":[{"id":"a","type":"text","text":"card","x":0,"y":0,"width":200,"height":80}],"edges":[]}',
};

if (process.argv[2] === 'fixtures') {
  fs.writeFileSync(path.join(process.env.VAULT, 'pic.png'), png(120, 60, [0x30, 0x80, 0xc0]));
  const media = process.env.MEDIA_DIR;
  if (media) for (const f of ['doc.pdf', 'a.wav', 'v.mp4']) if (fs.existsSync(path.join(media, f))) fs.copyFileSync(path.join(media, f), path.join(process.env.VAULT, f));
}
const p = await probe('embeds-beside-text', { files, config: { 'app.json': { livePreview: true } } });
const { ev } = p;

const shot = async (name) => { if (!SHOTS) return; fs.mkdirSync(SHOTS, { recursive: true }); await p.shot(path.join(SHOTS, name + '.png')); };

// Every embed (outermost) with its box and place, and for each block the
// rows its characters fall in: [top, bottom, first chars] per distinct
// row, from one client rect per character.
const DUMP = (rootSel, blockSel) => `
  const root = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(rootSel)});
  const els = Array.from(root.querySelectorAll('.internal-embed, img:not(.cm-widgetBuffer), audio, video')).filter((i) => !(i.parentElement.closest('.internal-embed')));
  const embeds = els.map((i) => {
    const cs = getComputedStyle(i); const pl = i.closest(${JSON.stringify(blockSel)});
    return { tag: i.tagName, cls: cls(i), src: i.getAttribute('src'), box: box(i), display: cs.display, verticalAlign: cs.verticalAlign,
      text: txt(i).slice(0, 120), placeCls: pl ? cls(pl) : null, placeBox: box(pl), placeText: pl ? txt(pl).slice(0, 60) : null,
      parent: i.parentElement.tagName + '.' + cls(i.parentElement),
      prev: i.previousSibling ? (i.previousSibling.nodeType === 3 ? JSON.stringify(i.previousSibling.textContent.slice(-20)) : i.previousSibling.tagName + '.' + cls(i.previousSibling)) : null,
      html: i.outerHTML.slice(0, 900) };
  });
  const rowsOf = (el) => {
    const rows = [];
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, { acceptNode: (n) => n.parentElement.closest('.internal-embed') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT });
    let n;
    while ((n = walker.nextNode())) {
      for (let k = 0; k < n.textContent.length; k++) {
        const r = document.createRange(); r.setStart(n, k); r.setEnd(n, k + 1);
        const rect = Array.from(r.getClientRects()).find((q) => q.width > 0);
        if (!rect) continue;
        const top = +rect.top.toFixed(1), bottom = +rect.bottom.toFixed(1);
        let row = rows.find((x) => Math.abs(x.bottom - bottom) < 2);
        if (!row) { row = { top, bottom, chars: '' }; rows.push(row); }
        if (row.chars.length < 24) row.chars += n.textContent[k];
      }
    }
    return rows;
  };
  const blocks = Array.from(root.querySelectorAll(${JSON.stringify(blockSel)})).map((b) => ({ cls: cls(b), box: box(b), text: txt(b).slice(0, 50), rows: rowsOf(b),
    embeds: Array.from(b.querySelectorAll('.internal-embed, img')).filter((i) => !(i.parentElement.closest('.internal-embed'))).map((i) => box(i)) }));
  return { embeds, blocks };`;
const scrollAll = (sel) => ev(`const s = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(sel)}); for (let y = 0; y < s.scrollHeight + 600; y += 300) { s.scrollTop = y; await new Promise(r => setTimeout(r, 150)); } s.scrollTop = 0; await new Promise(r => setTimeout(r, 800)); return true;`);

const NOTES = [...KINDS.map(([k]) => `K-${k}`), 'Wrap'];
await p.step('s01', async (o) => {
  for (const n of NOTES) {
    await p.open(`${n}.md`, 'preview'); await sleep(2000);
    await scrollAll('.markdown-reading-view > .markdown-preview-view');
    o[n] = await ev(DUMP('.markdown-reading-view > .markdown-preview-view', '.markdown-preview-sizer > div > p, .markdown-preview-sizer li'));
    o[n].html = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-reading-view .markdown-preview-sizer'); return Array.from(v.children).slice(1, 9).map((e) => e.outerHTML.slice(0, 1500));`);
    o[n].width = await ev(`return box(app.workspace.activeLeaf.view.containerEl.querySelector('.markdown-reading-view .markdown-preview-sizer'));`);
    await shot(`rv-${n}`);
  }
});

await p.step('s02', async (o) => {
  for (const n of NOTES) {
    await p.open(`${n}.md`, 'live'); await sleep(800);
    await ev(`const e = editor(); e.focus(); e.setCursor({ line: e.lineCount() - 1, ch: 0 }); return true;`);
    await sleep(2000);
    await scrollAll('.cm-scroller');
    o[n] = await ev(DUMP('.cm-content', '.cm-content > *'));
    o[n].html = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content'); return Array.from(v.children).slice(0, 8).map((e) => e.outerHTML.slice(0, 1500));`);
    await shot(`lp-${n}`);
  }
});

await p.step('s03', async (o) => {
  for (const n of NOTES) {
    await p.open(`${n}.md`, 'live'); await sleep(800);
    o[n] = [];
    const count = await ev(`return editor().lineCount();`);
    for (let line = 0; line < count - 1; line += 2) {
      await ev(`const e = editor(); e.focus(); e.setCursor({ line: ${line}, ch: Math.min(2, e.getLine(${line}).length) }); return true;`);
      await sleep(900);
      const r = await ev(`const v = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content'); const l = v.querySelector('.cm-active') || null; return { line: ${line}, active: l ? { cls: cls(l), text: txt(l).slice(0, 80), box: box(l), embeds: Array.from(l.querySelectorAll('.internal-embed, img')).map((i) => ({ cls: cls(i), box: box(i) })) } : null };`);
      o[n].push(r);
      if (line === 2 || line === 0) await shot(`lp-cursor-${n}-${line}`);
    }
  }
});

await p.end();
