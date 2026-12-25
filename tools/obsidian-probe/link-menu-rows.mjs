// The link rows of the editor's and the reading view's right-click menus
// (2026-12-25): what "Open link in default browser", "Copy URL" and "Create
// this file" do, clicked.
//
//   s01  every external shape and scheme: the menu, what reaches the system's
//        opener, any modal, what is copied and the notice
//   s02  every dangling shape: the menu, the files made, their bytes, the tab
//        and mode, the focus, the notice
//   s03  a note in a folder, `newFileLocation` at each value
//   s04  the reading view: the menu on each, and the rows clicked there
//   s05  a reference link, a link in a table cell and an image's address
//   s06  the open row with the renderer's `window.open` left alone, so the
//        scheme checks of the main process show (its question is answered No); `www.` in the reading view;
//        "Create this file" on a destination that starts with `/`, and with
//        the folder of `newFileFolderPath` there
//
// Nothing leaves the session: `shell.openExternal` is replaced in the main
// process (OBSIDIAN_ARGS="--inspect=<MAIN_PORT>" and MAIN_PORT) and in the
// renderer, and the run refuses to start without both.
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const EXT = {
  https: ['[site](https://example.invalid/a)', 3], http: ['[plain](http://example.invalid/)', 3], bare: ['https://example.invalid/bare?q=1&r=2#f', 12],
  bareEnd: ['https://example.invalid/end.', 12], angle: ['<https://example.invalid/angle>', 12], title: ['[titled](https://example.invalid/t "A title")', 3],
  spaces: ['[spaced](<https://example.invalid/a b>)', 3], escaped: ['[escaped](https://example.invalid/a%20b/%C3%A9)', 3], unicode: ['[uni](https://example.invalid/é)', 3],
  parens: ['[parens](https://example.invalid/a_(b))', 3], alias: ['[a](https://example.invalid)', 1],
  mailto: ['[mail](mailto:a@example.invalid)', 3], email: ['<a@example.invalid>', 4], obsidian: ['[obs](obsidian://open?file=Other)', 3],
  file: ['[file](file:///tmp/nothing-here.txt)', 3], tel: ['[tel](tel:+123)', 2], ftp: ['[ftp](ftp://example.invalid/x)', 2], custom: ['[cus](foo:bar)', 2],
  javascript: ['[js](javascript:alert(1))', 2], data: ['[data](data:text/plain,hi)', 3], www: ['www.example.invalid', 6], absolute: ['[abs](/etc/hostname)', 2],
};
const GONE = {
  plain: ['[[Nowhere]]', 4], alias: ['[[Alias target|shown]]', 17], heading: ['[[Headed#Part]]', 4], folder: ['[[New folder/Inside]]', 4], md: ['[md](Mark%20down.md)', 2], mdNoExt: ['[md](NoExt)', 2],
  mdFolder: ['[md](Sub/there.md)', 2], relative: ['[md](../Up.md)', 2], canvas: ['[[Draw.canvas]]', 4], base: ['[[Data.base]]', 4], image: ['[[pic.png]]', 4], dotted: ['[[v1.2]]', 4], bad: ['[[Bad:name]]', 4], embed: ['![[Embedded]]', 5], selfHead: ['[[#No such heading]]', 6],
};
const REF = { reference: ['[ref][r]', 2], cell: ['| [c](https://example.invalid/cell) | [[Cell note]] |', 4], cellGone: ['| [c](https://example.invalid/cell) | [[Cell note]] |', 40], image: ['![i](https://example.invalid/i.png)', 3] };
const doc = (m) => 'Start.\n\n' + Object.values(m).map(([t]) => t).join('\n\n') + '\n\nEnd.\n';
const line = (m, k) => 2 + 2 * Object.keys(m).indexOf(k);
const DOCS = { 'Ext.md': doc(EXT), 'Gone.md': doc(GONE), 'Ref.md': 'Start.\n\n[ref][r]\n\n| a | b |\n| - | - |\n| [c](https://example.invalid/cell) | [[Cell note]] |\n\n![i](https://example.invalid/i.png)\n\n[r]: https://example.invalid/reference\n' };
const LOC = 'Start.\n\n[[Made here]]\n\n[[Deep/Made]]\n\n[md](Made%20md.md)\n\nEnd.\n';
const p = await probe('link-menu-rows', { files: { ...DOCS, 'Other.md': 'Other.\n', 'Sub/In.md': LOC }, config: { 'app.json': { livePreview: true } } });
const { c, ev } = p;

const MAIN_PORT = process.env.MAIN_PORT;
if (!MAIN_PORT) { console.error('MAIN_PORT is required: no link may open for real'); process.exit(2); }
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
const stub = await mainEval(`const e = require('electron'); global.__shell = []; for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { global.__shell.push({ by: 'main', n, a: a.slice(0, 1) }); return Promise.resolve(''); }; for (const n of ['showMessageBox', 'showMessageBoxSync']) e.dialog[n] = (...a) => { const o = a.find((x) => x && x.message !== undefined) || {}; global.__shell.push({ by: 'main', n, options: { type: o.type, title: o.title, message: o.message, detail: o.detail, buttons: o.buttons, defaultId: o.defaultId, cancelId: o.cancelId, checkboxLabel: o.checkboxLabel } }); const no = o.cancelId ?? (o.buttons || ['']).length - 1; return n.endsWith('Sync') ? no : Promise.resolve({ response: no, checkboxChecked: false }); }; return e.shell.openExternal.toString().includes('__shell');`);
const here = await ev(`
  const e = window.require('electron'); window.__shell = []; window.__copied = []; window.__notes = [];
  for (const n of ['openPath', 'showItemInFolder', 'openExternal']) e.shell[n] = (...a) => { window.__shell.push({ by: 'renderer', n, a: a.slice(0, 1) }); return Promise.resolve(''); };
  const w0 = window.open.bind(window); window.__through = false; window.open = (...a) => { window.__shell.push({ by: 'window.open', a: a.map(String) }); return window.__through ? w0(...a) : null; };
  navigator.clipboard.writeText = (t) => { window.__copied.push(t); return Promise.resolve(); };
  if (e.clipboard) e.clipboard.writeText = (t) => { window.__copied.push(t); };
  new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.querySelectorAll) for (const x of [n, ...n.querySelectorAll('.notice')]) if (x.classList.contains('notice')) window.__notes.push(x.textContent); }).observe(document.body, { childList: true, subtree: true });
  return e.shell.openExternal.toString().includes('__shell');`);
if (!stub || !here) { console.error('the opener could not be replaced'); process.exit(4); }
p.out.stubs = { stub, here };

const heard = async () => {
  const r = await ev(`const r = { opened: window.__shell.slice(), copied: window.__copied.slice(), notices: window.__notes.slice(), modals: modals(), focus: focus(), leaves: leaves(), caret: caret() }; window.__shell.length = window.__copied.length = window.__notes.length = 0; return r;`);
  r.opened.push(...await mainEval(`return global.__shell.splice(0);`));
  return r;
};
const close = async () => { for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.menu, .modal-container');`); i++) { await c.pressKey('Escape'); await sleep(200); } };
const rightClick = async (l, ch) => {
  await ev(`editor().scrollIntoView({ from: { line: ${l}, ch: 0 }, to: { line: ${l}, ch: 0 } }, true); return true;`); await sleep(250);
  const r = await p.point(l, ch); if (!r) throw new Error('no point');
  await c.clickAt(r.x + 2, r.y, { button: 'right' }); await sleep(400);
  return ev(`return menus()[0] || null;`);
};
const rowed = (menu) => menu && menu.filter((r) => /browser|Copy URL|Create this/.test(r.title || '')).map((r) => r.title);
const removeNew = async (before) => { await ev(`for (const f of app.vault.getAllLoadedFiles().filter((f) => !${JSON.stringify(Object.keys(before).map((k) => k.replace(/\/$/, '')))}.includes(f.path) && f.path !== '/').sort((a, b) => a.path.length - b.path.length)) { try { await app.vault.delete(f, true); } catch {} } return true;`); await sleep(400); };
const create = async (file, l, ch, mode, o) => {
  const before = p.tree();
  await p.open(file, mode); await ev(`editor().focus(); return true;`);
  o.menu = await rightClick(l, ch);
  await heard();
  o.clicked = await p.pickMenu('Create this file'); await sleep(900);
  if (o.clicked) {
    Object.assign(o, await heard());
    const after = p.tree();
    o.made = Object.fromEntries(Object.entries(after).filter(([k]) => !(k in before)));
    o.changed = Object.keys(before).filter((k) => after[k] !== before[k]);
  }
  await close(); await removeNew(before);
};

for (const mode of ['live', 'source']) {
  await p.step(`s01-${mode}`, async (o) => {
    for (const [name, [text, ch]] of Object.entries(EXT)) {
      const r = o[name] = { text };
      await p.open('Ext.md', mode); await ev(`editor().focus(); return true;`);
      const menu = await rightClick(line(EXT, name), ch);
      r.rows = rowed(menu); if (name === 'https') r.menu = menu;
      await heard();
      if (await p.pickMenu('Open link in default browser')) { await sleep(400); r.open = await heard(); }
      await close();
      await rightClick(line(EXT, name), ch); await heard();
      if (await p.pickMenu('Copy URL')) { r.copy = await heard(); }
      await close();
    }
  });
  await p.step(`s02-${mode}`, async (o) => {
    for (const [name, [text, ch]] of Object.entries(GONE)) { o[name] = { text }; await create('Gone.md', line(GONE, name), ch, mode, o[name]); if (name !== 'plain') o[name].menu = rowed(o[name].menu); }
  });
}
await p.step('s03', async (o) => {
  for (const [loc, folder] of [['root', null], ['current', null], ['folder', 'Notes here']]) {
    await ev(`app.vault.setConfig('newFileLocation', ${JSON.stringify(loc)}); app.vault.setConfig('newFileFolderPath', ${JSON.stringify(folder || '/')}); return true;`);
    for (const [name, l] of [['bare', 2], ['path', 4], ['markdown', 6]]) { const r = o[`${loc}-${name}`] = {}; await create('Sub/In.md', l, 4, 'live', r); r.menu = rowed(r.menu); }
  }
  await ev(`app.vault.setConfig('newFileLocation', 'root'); return true;`);
});
await p.step('s04', async (o) => {
  const at = async (file, sel) => {
    await p.open(file, 'preview'); await sleep(300);
    const b = await ev(`const e = document.querySelector('.workspace-leaf.mod-active .markdown-reading-view ' + ${JSON.stringify(sel)}); if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 200)); const r = e.getClientRects()[0]; return { x: r.x + 4, y: r.y + r.height / 2 };`);
    if (!b) return null;
    await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(400);
    return ev(`return menus()[0] || null;`);
  };
  for (const [name, file, sel] of [['external', 'Ext.md', 'a.external-link[href="https://example.invalid/a"]'], ['bare', 'Ext.md', 'a.external-link[href*="bare"]'], ['mailto', 'Ext.md', 'a.external-link[href="mailto:a@example.invalid"]'], ['dangling', 'Gone.md', 'a.internal-link.is-unresolved'], ['danglingMd', 'Gone.md', 'a.internal-link[data-href="Mark down.md"]']]) {
    const r = o[name] = {}; const before = p.tree();
    r.menu = await at(file, sel);
    for (const row of ['Open link in default browser', 'Copy URL', 'Create this file']) {
      await close(); await at(file, sel); await heard();
      if (await p.pickMenu(row)) { await sleep(700); r[row] = await heard(); const after = p.tree(); r[row].made = Object.keys(after).filter((k) => !(k in before)); }
      await close(); await removeNew(before);
    }
  }
});
await p.step('s05', async (o) => {
  for (const [name, l, sel] of [['reference', 2, null], ['image', 8, null], ['cell', 6, '.cm-content table a.external-link, .cm-content table .cm-link'], ['cellGone', 6, '.cm-content table .is-unresolved, .cm-content table .cm-hmd-internal-link']]) for (const mode of ['live', 'source']) {
    const r = o[`${name}-${mode}`] = {};
    await p.open('Ref.md', mode); await ev(`editor().focus(); editor().setCursor(0, 0); return true;`); await sleep(200);
    if (sel && mode === 'live') {
      const b = await ev(`const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; const q = e.getBoundingClientRect(); return { x: q.x + 4, y: q.y + q.height / 2 };`);
      if (!b) { r.missing = true; continue; }
      await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(400); r.menu = await ev(`return menus()[0] || null;`);
    } else r.menu = await rightClick(l, name === 'cellGone' ? 40 : 3);
    await heard();
    if (await p.pickMenu('Copy URL')) r.copy = (await heard()).copied;
    await close();
  }
});
await p.step('s06', async (o) => {
  await ev(`window.__through = true; return true;`);
  for (const name of ['https', 'mailto', 'obsidian', 'file', 'tel', 'ftp', 'custom']) {
    const r = o[name] = { text: EXT[name][0] };
    await p.open('Ext.md', 'live'); await ev(`editor().focus(); return true;`);
    await rightClick(line(EXT, name), EXT[name][1]); await heard();
    if (await p.pickMenu('Open link in default browser')) { await sleep(1200); r.open = await heard(); }
    await close();
  }
  await ev(`window.__through = false; return true;`);
  await p.open('Ext.md', 'preview'); await sleep(300);
  const b = await ev(`const e = Array.from(document.querySelectorAll('.workspace-leaf.mod-active .markdown-reading-view a.external-link')).find((a) => a.textContent.startsWith('www')); if (!e) return null; e.scrollIntoView({ block: 'center' }); await new Promise((r) => setTimeout(r, 200)); const r = e.getClientRects()[0]; return { href: e.getAttribute('href'), x: r.x + 4, y: r.y + r.height / 2 };`);
  o.wwwReading = { href: b && b.href };
  if (b) { await c.clickAt(b.x, b.y, { button: 'right' }); await sleep(400); await heard(); if (await p.pickMenu('Copy URL')) o.wwwReading.copied = (await heard()).copied; await close(); }
  o.absolute = {}; await create('Ext.md', line(EXT, 'absolute'), 2, 'live', o.absolute);
  await ev(`await app.vault.createFolder('Notes here').catch(() => 0); app.vault.setConfig('newFileLocation', 'folder'); app.vault.setConfig('newFileFolderPath', 'Notes here'); return true;`);
  for (const [name, l] of [['bare', 2], ['path', 4]]) { const r = o[`folder-${name}`] = {}; await create('Sub/In.md', l, 4, 'live', r); }
  await ev(`app.vault.setConfig('newFileLocation', 'root'); return true;`);
});
await p.end();
