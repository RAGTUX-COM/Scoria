// When Obsidian asks again for a remote image that failed to load, and what a
// failed one shows in Live Preview beside the reading view. The image is
// served by this process (`HTTP_PORT`, 127.0.0.1 only): `/flaky.png` answers
// 404 until the script flips it to a 200, `/good.png` is always a 200, and
// every request is logged, so each step records how many requests it caused.
// No request goes to any other host.
// Phases: fixtures | run. `SHOTS` names a folder for screenshots.
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import zlib from 'node:zlib';
import { connect, sleep, waitForObsidian } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT, RESULTS = process.env.RESULTS, SHOTS = process.env.SHOTS;
const PORT = Number(process.env.HTTP_PORT || 8761);
const BASE = `http://127.0.0.1:${PORT}`;
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
const T0 = Date.now();
const out = { phase, startedAt: new Date().toISOString(), steps: {}, httpLog: [] };
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1)); };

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
const GOOD = png(120, 60, [0x30, 0x80, 0xc0]);
const FLAKY = png(120, 60, [0xc0, 0x50, 0x30]);

// Line 2 is the failing image, line 4 the control; 400 filler lines put the
// end of the note far outside CodeMirror's rendered viewport.
const filler = Array.from({ length: 400 }, (_, i) => `Filler line ${i + 1}.`);
const FAILING = ['# Failing', '', `![flaky alt](${BASE}/flaky.png)`, '', `![good alt](${BASE}/good.png)`, '', ...filler, '', 'End.', ''].join('\n');
const OTHER = ['# Other', '', 'No images here.', ''].join('\n');
const SAME = ['# Same', '', `![same url](${BASE}/flaky.png)`, ''].join('\n');

if (phase === 'fixtures') {
  fs.writeFileSync(path.join(VAULT, 'Failing.md'), FAILING);
  fs.writeFileSync(path.join(VAULT, 'Other.md'), OTHER);
  fs.writeFileSync(path.join(VAULT, 'Same.md'), SAME);
  console.log('fixtures written');
  process.exit(0);
}
if (phase !== 'run') process.exit(0);

let flakyOk = false;
const server = http.createServer((req, res) => {
  const ok = req.url === '/good.png' || (req.url === '/flaky.png' && flakyOk);
  out.httpLog.push({ t: Date.now() - T0, url: req.url, status: ok ? 200 : 404, headers: req.headers });
  if (ok) { res.writeHead(200, { 'Content-Type': 'image/png' }); res.end(req.url === '/good.png' ? GOOD : FLAKY); return; }
  res.writeHead(404, { 'Content-Type': 'text/plain' }); res.end('nope');
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));

let c = await connect();
const counts = () => {
  const n = { flaky: 0, good: 0, other: 0 };
  for (const e of out.httpLog) { if (e.url === '/flaky.png') n.flaky++; else if (e.url === '/good.png') n.good++; else n.other++; }
  return n;
};
const shot = async (name) => {
  if (!SHOTS) return null;
  fs.mkdirSync(SHOTS, { recursive: true });
  const r = await c.send('Page.captureScreenshot', { format: 'png' });
  const f = path.join(SHOTS, name + '.png');
  fs.writeFileSync(f, Buffer.from(r.data, 'base64'));
  return f;
};

// Every <img> on either URL in the active leaf, wherever it is, with its load state.
const IMGS = `
  const leaf = app.workspace.activeLeaf; const view = leaf && leaf.view;
  if (!view) return null;
  const R = (el) => { const b = el.getBoundingClientRect(); return { x: Math.round(b.x*100)/100, y: Math.round(b.y*100)/100, w: Math.round(b.width*100)/100, h: Math.round(b.height*100)/100 }; };
  const imgs = Array.from(view.containerEl.querySelectorAll('img')).filter(i => (i.getAttribute('src')||'').startsWith(${JSON.stringify(BASE)})).map(i => ({
    src: i.getAttribute('src'), alt: i.getAttribute('alt'), complete: i.complete, naturalWidth: i.naturalWidth, rect: R(i),
    inEditor: !!i.closest('.cm-content'), inPreview: !!i.closest('.markdown-preview-view'), parentClass: i.parentElement.className,
    visible: i.offsetParent !== null,
  }));
  const st = leaf.getViewState().state;
  return { title: document.title, file: st.file, mode: st.mode, source: st.source, imgs };`;

// Run `fn`, wait for the requests it causes to land, record the delta.
async function step(name, fn, settle = 2000) {
  if (ONLY && !ONLY.test(name)) return null;
  const before = counts(); const t = Date.now();
  try {
    const v = await fn();
    await sleep(settle);
    const after = counts();
    let state = null; try { state = await c.evaluate(IMGS); } catch (e) { state = String(e); }
    out.steps[name] = { ok: true, ms: Date.now() - t, flakyOk, value: v, requests: { flaky: after.flaky - before.flaky, good: after.good - before.good, other: after.other - before.other }, state };
  } catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e) }; }
  save(); return out.steps[name];
}

const OPEN = (file, mode) => `
  for (let i = 0; i < 50 && !app.vault.getAbstractFileByPath(${JSON.stringify(file)}); i++) await new Promise(r => setTimeout(r, 100));
  const ls = app.workspace.getLeavesOfType('markdown');
  const leaf = ls.length ? ls[0] : app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(file)}), { state: { mode: ${JSON.stringify(mode)}, source: false } });
  app.workspace.setActiveLeaf(leaf, { focus: true });
  return leaf.getViewState().state;`;
const MODE = (mode) => `
  const leaf = app.workspace.activeLeaf; const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: ${JSON.stringify(mode)}, source: false });
  await leaf.setViewState(st); return leaf.getViewState().state;`;
const CURSOR = (line, ch) => `const ed = app.workspace.activeLeaf.view.editor; ed.focus(); ed.setCursor({ line: ${line}, ch: ${ch} }); return ed.getCursor();`;
const SCROLL = (where) => `const s = app.workspace.activeLeaf.view.containerEl.querySelector(${JSON.stringify(where === 'rv' ? '.markdown-preview-view' : '.cm-scroller')}); `;

await step('s00-version', () => c.evaluate(`return { title: document.title, version: require('electron').ipcRenderer.sendSync('version'), ua: navigator.userAgent };`), 0);

// Live Preview: the first render, then everything that might ask again.
await step('s01-open-lp', () => c.evaluate(OPEN('Failing.md', 'source')), 2500);
await step('s01b-cursor-top', () => c.evaluate(CURSOR(0, 0)));
await step('s01c-lp-shot', () => shot('lp-failed'), 0);
await step('s02-idle-6s', () => sleep(4000));
await step('s03-cursor-onto-image-line', () => c.evaluate(CURSOR(2, 3)));
await step('s03b-lp-shot-cursor-on', () => shot('lp-failed-cursor-on'), 0);
await step('s04-cursor-off-image-line', () => c.evaluate(CURSOR(0, 0)));
await step('s05-type-on-another-line', async () => { await c.evaluate(CURSOR(0, 9)); await c.typeText('X'); return c.evaluate(`return app.workspace.activeLeaf.view.editor.getLine(0);`); });
await step('s06-type-after-image-on-its-line', async () => { await c.evaluate(`const ed = app.workspace.activeLeaf.view.editor; ed.focus(); ed.setCursor({ line: 2, ch: ed.getLine(2).length });`); await c.typeText(' y'); await c.evaluate(CURSOR(0, 0)); return c.evaluate(`return app.workspace.activeLeaf.view.editor.getLine(2);`); });
// ch 7 is inside the alt, but the caret may not land there: the embed can be an
// atomic range in Live Preview, and the recorded line says where the Z went.
await step('s07-type-at-ch7-of-image-line', async () => { await c.evaluate(CURSOR(2, 7)); await c.typeText('Z'); await c.evaluate(CURSOR(0, 0)); return c.evaluate(`return app.workspace.activeLeaf.view.editor.getLine(2);`); });
await step('s08-scroll-away-and-back', async () => {
  const far = await c.evaluate(`${SCROLL('lp')} s.scrollTop = s.scrollHeight; await new Promise(r => setTimeout(r, 1500)); return { top: s.scrollTop, imgsInDom: app.workspace.activeLeaf.view.containerEl.querySelectorAll('img[src*="flaky"]').length };`);
  const back = await c.evaluate(`${SCROLL('lp')} s.scrollTop = 0; await new Promise(r => setTimeout(r, 300)); return s.scrollTop;`);
  return { far, back };
});
// The same note changed from outside while Live Preview shows it: the image
// line's alt (a new widget on the same URL), then a line elsewhere.
await step('s08c-lp-image-line-changed-from-outside', () => c.evaluate(`const f = app.vault.getAbstractFileByPath('Failing.md'); const t = await app.vault.read(f); await app.vault.modify(f, t.replace('flaky alt', 'flaky alt1')); return true;`), 2500);
await step('s08d-lp-file-changed-elsewhere-from-outside', () => c.evaluate(`const f = app.vault.getAbstractFileByPath('Failing.md'); const t = await app.vault.read(f); await app.vault.modify(f, t.replace('Filler line 2.', 'Filler line two.')); return true;`), 2500);
await step('s09-to-reading-view', () => c.evaluate(MODE('preview')), 2500);
await step('s09b-rv-shot', () => shot('rv-failed'), 0);
await step('s10-rv-scroll-away-and-back', async () => {
  const far = await c.evaluate(`${SCROLL('rv')} s.scrollTop = s.scrollHeight; await new Promise(r => setTimeout(r, 1500)); return { top: s.scrollTop, imgsInDom: app.workspace.activeLeaf.view.containerEl.querySelectorAll('img[src*="flaky"]').length };`);
  const back = await c.evaluate(`${SCROLL('rv')} s.scrollTop = 0; await new Promise(r => setTimeout(r, 300)); return s.scrollTop;`);
  return { far, back };
});
await step('s11-rv-file-changed-elsewhere', () => c.evaluate(`const f = app.vault.getAbstractFileByPath('Failing.md'); const t = await app.vault.read(f); await app.vault.modify(f, t.replace('Filler line 1.', 'Filler line one.')); return true;`), 2500);
await step('s12-rv-image-paragraph-changed', () => c.evaluate(`const f = app.vault.getAbstractFileByPath('Failing.md'); const t = await app.vault.read(f); await app.vault.modify(f, t.replace('flaky alt1', 'flaky alt2')); return true;`), 2500);
await step('s13-back-to-lp', () => c.evaluate(MODE('source')), 2500);
await step('s13b-cursor-top', () => c.evaluate(CURSOR(0, 0)));
// A second switch to the reading view in the same open, and back.
await step('s13c-second-switch-to-rv', () => c.evaluate(MODE('preview')), 2500);
await step('s13d-back-to-lp-again', () => c.evaluate(MODE('source')), 2500);
await step('s14-open-other-note', () => c.evaluate(OPEN('Other.md', 'source')));
await step('s15-reopen-failing', () => c.evaluate(OPEN('Failing.md', 'source')), 2500);
await step('s16-open-same-url-other-note', () => c.evaluate(OPEN('Same.md', 'source')), 2500);
await step('s17-second-tab-same-note', () => c.evaluate(`
  const leaf = app.workspace.getLeaf('tab'); await leaf.openFile(app.vault.getAbstractFileByPath('Failing.md'), { state: { mode: 'source', source: false } });
  app.workspace.setActiveLeaf(leaf, { focus: true }); return leaf.getViewState().state;`), 2500);
await step('s17b-close-second-tab', () => c.evaluate(`app.workspace.activeLeaf.detach(); const ls = app.workspace.getLeavesOfType('markdown'); app.workspace.setActiveLeaf(ls[0], { focus: true }); return ls.length;`));
await step('s18-reopen-failing-again', () => c.evaluate(OPEN('Failing.md', 'source')), 2500);

// Two tabs that both show the URL: switching between existing tabs.
await step('s18b-open-same-in-new-tab', () => c.evaluate(`
  const leaf = app.workspace.getLeaf('tab'); await leaf.openFile(app.vault.getAbstractFileByPath('Same.md'), { state: { mode: 'source', source: false } });
  app.workspace.setActiveLeaf(leaf, { focus: true }); return app.workspace.getLeavesOfType('markdown').length;`), 2500);
await step('s18c-switch-to-first-tab', () => c.evaluate(`const ls = app.workspace.getLeavesOfType('markdown'); await app.workspace.revealLeaf(ls[0]); app.workspace.setActiveLeaf(ls[0], { focus: true }); return ls[0].getViewState().state.file;`), 2500);
await step('s18d-switch-to-second-tab', () => c.evaluate(`const ls = app.workspace.getLeavesOfType('markdown'); await app.workspace.revealLeaf(ls[1]); app.workspace.setActiveLeaf(ls[1], { focus: true }); return ls[1].getViewState().state.file;`), 2500);
await step('s18e-close-second-tab', () => c.evaluate(`app.workspace.getLeavesOfType('markdown')[1].detach(); const ls = app.workspace.getLeavesOfType('markdown'); app.workspace.setActiveLeaf(ls[0], { focus: true }); return ls.length;`), 2500);

// Reload the app (the window's own reload): the view is built from nothing.
await step('s19-app-reload', async () => {
  try { await c.evaluate(`setTimeout(() => app.commands.executeCommandById('app:reload'), 50); return true;`); } catch { /* socket may drop */ }
  await sleep(1500);
  try { c.close(); } catch { /* ignore */ }
  await waitForObsidian(60000);
  c = await connect();
  return c.evaluate(`return app.workspace.getActiveFile() && app.workspace.getActiveFile().path;`);
}, 3000);

// The server now answers 200: which trigger shows it?
flakyOk = true;
await step('s20-server-fixed-idle', () => sleep(4000));
await step('s21-cursor-onto-and-off', async () => { await c.evaluate(CURSOR(2, 3)); await sleep(600); return c.evaluate(CURSOR(0, 0)); });
await step('s22-edit-image-line', async () => { await c.evaluate(`const ed = app.workspace.activeLeaf.view.editor; ed.focus(); ed.setCursor({ line: 2, ch: ed.getLine(2).length });`); await c.typeText('w'); await c.evaluate(CURSOR(0, 0)); return c.evaluate(`return app.workspace.activeLeaf.view.editor.getLine(2);`); });
await step('s22b-lp-shot-loaded', () => shot('lp-loaded'), 0);
await step('s23-loaded-to-rv', () => c.evaluate(MODE('preview')), 2500);
await step('s24-loaded-back-to-lp', () => c.evaluate(MODE('source')), 2500);
await step('s25-loaded-reopen', async () => { await c.evaluate(OPEN('Other.md', 'source')); await sleep(500); return c.evaluate(OPEN('Failing.md', 'source')); }, 2500);
await step('s26-version-end', () => c.evaluate(`return { title: document.title, version: require('electron').ipcRenderer.sendSync('version') };`), 0);

try { c.close(); } catch { /* ignore */ }
server.close();
save();
console.log('done');
process.exit(0);
