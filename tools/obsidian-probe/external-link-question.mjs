// The question before a link opens another application (2026-12-25): what
// "Open Link" and "Always open ... links" do, where the choice is kept, which
// odd addresses are asked about, and which places in the app ask.
//
//   q01  Cancel, then Open Link without the box ticked: what reaches the
//        system's opener, and whether the next click asks again
//   q02  Cancel with the box ticked, then a click
//   q03  Open Link with the box ticked: the next clicks on that scheme, on it
//        in capitals and on another scheme, and every file and stored key
//        that changed
//   q04  the same schemes with nothing answered before in this run. Run it on
//        its own (`ONLY_STEPS=q04`) on a new vault, with the `openSchemes` q03
//        found put into USER_DATA_DIR's obsidian.json first (run-block.sh puts
//        that file back at the end), to see whether the choice is read at a start
//   q05  odd addresses, clicked in the reading view: what is asked, what opens.
//        This and q06 in a run of their own (`ONLY_STEPS='q0[56]'`), since q03
//        leaves `foo` and `mailto` without a question
//   q06  a property, a base's cell, a bookmark, a raw <a>, a linked image, a
//        callout and a canvas card, each with a `mailto:` address
//   q07  `file:` addresses, which have a second question: a note, a script, a
//        folder and nothing, with the first box ticked and the second refused
//
// Nothing leaves the session: `shell.openExternal` and the native box are
// replaced in the main process (OBSIDIAN_ARGS="--inspect=<MAIN_PORT>" and
// MAIN_PORT), and the run refuses to start without.
//
// Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { probe, sleep } from './probe-lib.mjs';

const ODD = {
  upperHttps: 'HTTPS://example.invalid/up', upperMailto: 'MAILTO:a@example.invalid', mixedJs: 'JavaScript:alert(1)', tabJs: '<java&#9;script:alert(1)>', newlineJs: '<java&#10;script:alert(1)>',
  leadSpaceJs: '<&#32;javascript:alert(1)>', leadCtlJs: '&#1;javascript:alert(1)', nbspJs: '&#160;javascript:alert(1)', tabHttps: '<htt&#9;ps://example.invalid/tab>', mixedData: 'DATA:text/plain,hi',
  pctColonJs: 'javascript%3Aalert(1)', pctColonFoo: 'foo%3Abar', vbscript: 'vbscript:msgbox(1)', blob: 'blob:https://example.invalid/x', about: 'about:blank', viewSource: 'view-source:https://example.invalid/',
  protocolRelative: '//example.invalid/x', drive: 'C:\\\\x.exe', driveSlash: 'C:/x.exe', unc: '<\\\\\\\\server\\\\share>', fileHost: 'file://server/share', fileUpper: 'FILE:///tmp/x', obsidianUpper: 'OBSIDIAN://open?file=Other', obsidianish: 'obsidian-x:bar',
  httpNoHost: 'http:', httpNoSlash: 'https:example.invalid/ns', httpUser: 'https://example.com@example.invalid/', chrome: 'chrome://version', app: 'app://obsidian.md/index.html', ws: 'ws://example.invalid/', smb: 'smb://server/share', msSettings: 'ms-settings:x', plusScheme: 'web+foo:bar', digitScheme: '1foo:bar',
  bidi: 'foo:a&#x202E;gpj.exe', long: 'foo:' + 'x'.repeat(3000), control: 'foo:a&#7;b',
};
const odd = 'Start.\n\n' + Object.entries(ODD).map(([k, a]) => `[${k}](${a})`).join('\n\n') + '\n';
const p = await probe('external-link-question', {
  files: {
    'Ask.md': 'Start.\n\n[mail](mailto:a@example.invalid)\n\n[tel](tel:+123)\n\n[foo](foo:bar)\n\n[FOO](FOO:bar)\n\n[MAIL](MAILTO:b@example.invalid)\n\n[file](file:///tmp/nothing-here.txt)\n',
    'Odd.md': odd, 'Other.md': 'Other.\n',
    'Places.md': '---\nsite: mailto:prop@example.invalid\nlist:\n  - mailto:list@example.invalid\n---\n\n<a href="mailto:raw@example.invalid">raw</a>\n\n[![pic](https://example.invalid/i.png)](mailto:image@example.invalid)\n\n> [!note] T\n> [call](mailto:callout@example.invalid)\n',
    'T.base': 'filters:\n  and:\n    - file.name == "Places"\nformulas:\n  l: link("mailto:formula@example.invalid")\nviews:\n  - type: table\n    name: Table\n    order:\n      - file.name\n      - site\n      - list\n      - formula.l\n',
    'C.canvas': JSON.stringify({ nodes: [{ id: 'a1', type: 'text', text: '[card](mailto:card@example.invalid)', x: 0, y: 0, width: 300, height: 100 }, { id: 'b2', type: 'link', url: 'mailto:linkcard@example.invalid', x: 0, y: 200, width: 300, height: 200 }], edges: [] }),
  },
  config: { 'app.json': { livePreview: true }, 'bookmarks.json': { items: [{ type: 'url', ctime: 1, url: 'mailto:bookmark@example.invalid', title: 'Mark' }] } },
});
const { c, ev } = p;

const MAIN_PORT = process.env.MAIN_PORT; const UDD = process.env.USER_DATA_DIR;
if (!MAIN_PORT || !UDD) { console.error('MAIN_PORT and USER_DATA_DIR are required: no link may open for real'); process.exit(2); }
async function mainEval(body) {
  const ts = await (await fetch(`http://127.0.0.1:${MAIN_PORT}/json`)).json();
  const ws = new WebSocket(ts[0].webSocketDebuggerUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  const v = await new Promise((res, rej) => {
    ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id === 1) { const r = m.result || {}; r.exceptionDetails ? rej(new Error(JSON.stringify(r.exceptionDetails).slice(0, 800))) : res(r.result && r.result.value); } };
    ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: `(async () => { const require = process.mainModule.require.bind(process.mainModule); ${body} })()`, awaitPromise: true, returnByValue: true } }));
    setTimeout(() => rej(new Error('main eval timeout')), 15000);
  });
  ws.close();
  return v;
}
const stub = await mainEval(`
  const e = require('electron'); global.__shell = []; global.__answer = null;
  for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { global.__shell.push({ by: n, a: a.slice(0, 1) }); return Promise.resolve(''); };
  for (const n of ['showMessageBox', 'showMessageBoxSync']) e.dialog[n] = (...a) => {
    const o = a.find((x) => x && x.message !== undefined) || {}; global.__shell.push({ by: n, options: JSON.parse(JSON.stringify(o)) });
    const r = global.__answer || { response: o.cancelId ?? (o.buttons || ['']).length - 1, checkboxChecked: false };
    return n.endsWith('Sync') ? r.response : Promise.resolve(r); };
  return e.shell.openExternal.toString().includes('__shell');`);
const here = await ev(`
  const e = window.require('electron'); window.__shell = []; window.__notes = [];
  for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { window.__shell.push({ by: 'renderer ' + n, a: a.slice(0, 1) }); return Promise.resolve(''); };
  const w0 = window.open.bind(window); window.open = (...a) => { window.__shell.push({ by: 'window.open', a: a.map(String) }); return w0(...a); };
  new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.querySelectorAll) for (const x of [n, ...n.querySelectorAll('.notice')]) if (x.classList.contains('notice')) window.__notes.push(x.textContent); }).observe(document.body, { childList: true, subtree: true });
  return e.shell.openExternal.toString().includes('__shell');`);
if (!stub || !here) { console.error('the opener could not be replaced'); process.exit(4); }
p.out.stubs = { stub, here };

const answer = (a) => mainEval(`global.__answer = ${JSON.stringify(a)}; return true;`);
const OPEN = { response: 0, checkboxChecked: false }, OPEN_ALWAYS = { response: 0, checkboxChecked: true }, CANCEL = { response: 1, checkboxChecked: false }, CANCEL_ALWAYS = { response: 1, checkboxChecked: true };
const heard = async () => {
  const r = await ev(`return { rendererSaw: window.__shell.splice(0), notices: window.__notes.splice(0), leaves: leaves() };`);
  const m = await mainEval(`return { heard: global.__shell.splice(0), windows: require('electron').BrowserWindow.getAllWindows().length };`);
  return { renderer: r.rendererSaw, notices: r.notices, main: m.heard, windows: m.windows, active: r.leaves.filter((l) => l.active).map((l) => l.file || l.type) };
};
/** One line for each thing that happened: the native box's link, or what was opened. */
const brief = (h) => h && h.main.map((m) => m.options ? `asked: ${m.options.message.split('Link: ').pop().slice(0, 80)} [${m.options.checkboxLabel}]` : `${m.by}: ${String(m.a[0]).slice(0, 80)}`);
const clickEl = async (js, opts = {}) => {
  const b = await ev(`const e = ${js}; if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 250)); const r = e.getClientRects()[0]; return { x: r.x + Math.min(6, r.width / 2), y: r.y + r.height / 2, href: e.getAttribute('href'), cls: cls(e) };`);
  if (!b) return null;
  await heard();
  await c.clickAt(b.x, b.y, opts); await sleep(700);
  return { href: b.href && b.href.slice(0, 200), cls: b.cls, ...await heard() };
};
const link = (text) => clickEl(`Array.from(document.querySelectorAll('.workspace-leaf.mod-active .markdown-reading-view a')).find((a) => a.textContent === ${JSON.stringify(text)})`);
/** Every small file of the data folder and of the vault's config folder, and the renderer's stored keys. */
const kept = async () => {
  const o = {};
  const walk = (root, dir, tag) => { for (const e of fs.readdirSync(path.join(root, dir), { withFileTypes: true })) { const rel = path.join(dir, e.name); if (e.isDirectory()) { if (!/Cache|GPU|blob_storage|Crash/.test(e.name)) walk(root, rel, tag); } else if (e.isFile() && fs.statSync(path.join(root, rel)).size < 200000) o[`${tag}/${rel}`] = fs.readFileSync(path.join(root, rel), 'latin1'); } };
  walk(UDD, '.', 'data'); walk(p.vp('.obsidian'), '.', 'vault');
  for (const [k, v] of Object.entries(await ev(`return { ...localStorage };`))) o[`localStorage/${k}`] = v;
  return o;
};
const changed = (a, b) => Object.fromEntries(Object.keys({ ...a, ...b }).filter((k) => a[k] !== b[k]).map((k) => [k, /json$|^localStorage/.test(k) ? { before: (a[k] || '').slice(0, 1500), after: (b[k] || '').slice(0, 1500) } : 'changed']));

await p.step('q01', async (o) => {
  await p.open('Ask.md', 'preview');
  await answer(CANCEL); o.cancel = await link('mail');
  const before = await kept();
  await answer(OPEN); o.open = await link('mail'); o.again = await link('mail'); o.file = await link('file');
  await sleep(1500); o.changed = Object.keys(changed(before, await kept()));
});
await p.step('q02', async (o) => { await answer(CANCEL_ALWAYS); o.cancelTicked = await link('tel'); await answer(CANCEL); o.after = brief(await link('tel')); });
await p.step('q03', async (o) => {
  const before = await kept();
  await answer(OPEN_ALWAYS); o.first = await link('foo');
  await sleep(2500); o.changed = changed(before, await kept());
  await answer(CANCEL);
  for (const t of ['foo', 'FOO', 'mail', 'tel']) o[`then ${t}`] = brief(await link(t));
  await answer(OPEN_ALWAYS); o.upperMail = brief(await link('MAIL')); await answer(CANCEL); o.mailAfterUpper = brief(await link('mail'));
  await sleep(2500); o.changedAfter = changed(before, await kept());
});
await p.step('q04', async (o) => { await p.open('Ask.md', 'preview'); await answer(CANCEL); for (const t of ['foo', 'mail', 'tel', 'file']) o[t] = brief(await link(t)); });
await p.step('q05', async (o) => {
  await answer(CANCEL);
  for (const k of Object.keys(ODD)) {
    const before = Object.keys(p.tree());
    await p.open('Odd.md', 'preview');
    const r = await link(k);
    o[k] = r && { address: ODD[k].slice(0, 60), href: r.href && r.href.slice(0, 80), cls: r.cls, renderer: r.renderer.map((x) => x.a.map((y) => y.slice(0, 80))), main: brief(r), notices: r.notices, windows: r.windows, active: r.active, made: Object.keys(p.tree()).filter((f) => !before.includes(f)) };
    if (r && k === 'long') o[k].messageLength = r.main.filter((m) => m.options).map((m) => m.options.message.length);
    if (r && /bidi|control/.test(k)) o[k].message = r.main.filter((m) => m.options).map((m) => JSON.stringify(m.options.message.split('Link: ').pop()));
  }
});
await p.step('q06', async (o) => {
  await answer(CANCEL);
  const act = '.workspace-leaf.mod-active';
  const say = (r) => r && { href: r.href, cls: r.cls, main: brief(r), notices: r.notices, active: r.active };
  await p.open('Places.md', 'preview');
  o.raw = say(await link('raw')); o.callout = say(await link('call'));
  o.image = say(await clickEl(`document.querySelector('${act} .markdown-reading-view a img')`));
  await p.open('Places.md', 'live');
  o.properties = await ev(`return Array.from(document.querySelectorAll('${act} .metadata-property')).map((e) => e.outerHTML.slice(0, 900));`);
  o.property = say(await clickEl(`document.querySelector('${act} .metadata-property[data-property-key="site"] .metadata-link-inner')`));
  o.listProperty = say(await clickEl(`document.querySelector('${act} .metadata-property[data-property-key="list"] .multi-select-pill-content .external-link, ${act} .metadata-property[data-property-key="list"] .multi-select-pill-content')`));
  await ev(`const l = app.workspace.getLeaf(false); await l.openFile(app.vault.getAbstractFileByPath('T.base')); return true;`); await sleep(1500);
  o.baseCells = await ev(`return Array.from(document.querySelectorAll('${act} .bases-td')).map((e) => e.outerHTML.slice(0, 600));`);
  for (const [k, a] of [['baseCell', 'prop@'], ['baseList', 'list@'], ['baseFormula', 'formula@']]) o[k] = say(await clickEl(`Array.from(document.querySelectorAll('${act} .bases-td .external-link, ${act} .bases-td a')).find((e) => e.outerHTML.includes('${a}'))`));
  await ev(`app.commands.executeCommandById('bookmarks:open'); return true;`); await sleep(1000);
  o.bookmark = say(await clickEl(`Array.from(document.querySelectorAll('.workspace-leaf-content[data-type="bookmarks"] .tree-item-self')).find((e) => txt(e) === 'Mark')`));
  await ev(`const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); }); app.workspace.setActiveLeaf(ls[0], { focus: true }); await ls[0].openFile(app.vault.getAbstractFileByPath('C.canvas')); return true;`); await sleep(1800);
  await clickEl(`document.querySelector('${act} .canvas-node a.external-link')`); await sleep(600); // the first click selects the card
  o.card = say(await clickEl(`document.querySelector('${act} .canvas-node a.external-link')`));
  o.linkCard = await ev(`const e = Array.from(document.querySelectorAll('${act} .canvas-node')).find((n) => n.querySelector('.canvas-link, webview, iframe')); return e && e.outerHTML.slice(0, 1500);`);
  o.linkCardHeard = brief(await heard());
});
await p.step('q07', async (o) => {
  const root = 'file://' + p.vp('.').replace(/\/$/, '');
  await p.reseed('Files.md', `[note](${root}/Other.md)\n\n[script](${root}/run.sh)\n\n[text](${root}/plain.txt)\n\n[folder](${root}/Folder)\n\n[nothing](${root}/none.txt)\n\n[upper](FILE${root.slice(4)}/Other.md)\n\n[host](file://server/share)\n`);
  p.write('run.sh', '#!/bin/sh\n'); p.write('plain.txt', 'x\n'); p.write('Folder/In.md', 'x\n'); await sleep(500);
  const all = async (tag) => { for (const t of ['note', 'script', 'text', 'folder', 'nothing', 'upper', 'host']) { const r = await link(t); o[`${tag} ${t}`] = r && r.main.map((m) => m.options ? `asked: ${m.options.title} [${m.options.checkboxLabel}]` : m.by); } };
  await p.open('Files.md', 'preview');
  await answer(OPEN); await all('open');
  await answer(OPEN_ALWAYS); await link('note'); await answer(CANCEL); await all('always, then cancel');
});
await p.end();
