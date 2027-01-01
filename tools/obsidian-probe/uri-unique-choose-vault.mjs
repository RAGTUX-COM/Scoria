// `obsidian://unique` and `obsidian://choose-vault`: what each does with
// every parameter, for the vault that is open, one the machine knows but has
// not open, and one it does not know; with the Unique note creator on and
// off. A link is sent the way a browser's arrives: a second `obsidian <uri>`
// on the same data directory (`USER_DATA_DIR`, required).
//
//   u01  unique: no parameter, `vault` by name and by id, a second link in
//        the same minute
//   u02  `content`, `clipboard`, both, `silent`
//   u03  `append`, `prepend`, `overwrite`, and the names `new` takes
//        (`name`, `file`; `path` is x93)
//   u04  `paneType` tab, split, window and a value that is none
//   u05  `zk-prefixer.json` with a folder and a template, then `content`
//   u06  a folder that does not exist; hostile content
//   u07  the plugin off: every link again; then on again
//   c01  choose-vault: no parameter, `vault` of the open vault, other
//        parameters; the windows there are afterwards
//   x80  (own launch) `unique` then `choose-vault` naming a vault that is
//        known and not open
//   x90  (own launch) `choose-vault` naming a vault nobody knows
//   x91  (own launch) `unique` naming a vault nobody knows
//   x92  (own launch) `unique` naming the open vault in upper case
//   x93  (own launch) `unique` with a `path`
//
// Run all of u01..c01 in one launch (`ONLY_STEPS='^[uc]0'`), and each x step
// in a launch of its own: after a link for an unknown vault the window has
// answered nothing more (protocol-handlers.mjs, s06).
// Phases: fixtures | run
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { probe, sleep } from './probe-lib.mjs';

const UDD = process.env.USER_DATA_DIR;
if (!UDD) { console.error('USER_DATA_DIR is required: the URI is sent by a second launch on it'); process.exit(2); }
const VAULT = process.env.VAULT;
const OTHER = VAULT.replace(/\/+$/, '') + '-other';
const CDP = process.env.CDP_BASE || 'http://127.0.0.1:9222';

if (process.argv[2] === 'fixtures') {
  // A second vault the machine knows and does not open.
  fs.mkdirSync(path.join(OTHER, '.obsidian'), { recursive: true });
  for (const f of fs.readdirSync(OTHER)) if (f.endsWith('.md')) fs.unlinkSync(path.join(OTHER, f));
  fs.writeFileSync(path.join(OTHER, '.obsidian', 'app.json'), '{}');
  fs.writeFileSync(path.join(OTHER, 'Other home.md'), 'other\n');
  // The other vault has the Unique note creator on.
  fs.writeFileSync(path.join(OTHER, '.obsidian', 'core-plugins.json'), JSON.stringify({ 'file-explorer': true, 'zk-prefixer': true }));
  const cfg = path.join(UDD, 'obsidian.json');
  const d = JSON.parse(fs.readFileSync(cfg, 'utf8'));
  d.vaults['0123456789abcdef'] = { path: OTHER, ts: 1792373000001 };
  fs.writeFileSync(cfg, JSON.stringify(d));
  for (const f of fs.readdirSync(VAULT)) if (/^\d{12}/.test(f)) fs.unlinkSync(path.join(VAULT, f));
  fs.rmSync(path.join(VAULT, 'Zettel'), { recursive: true, force: true });
  fs.rmSync(path.join(VAULT, '.obsidian', 'zk-prefixer.json'), { force: true });
}

const files = { 'Home.md': 'home\n', 'Tpl.md': 'TEMPLATE {{title}}\n' };
const p = await probe('uri-unique-choose-vault', { files, config: { 'app.json': { livePreview: true } } });
const { ev } = p;
const NAME = path.basename(VAULT);
const enc = encodeURIComponent;

const targets = async () => (await (await fetch(`${CDP}/json`)).json()).filter((t) => t.type === 'page').map((t) => ({ id: t.id, title: t.title, url: t.url.replace(/^.*\//, '') }));
const closeOthers = async (keep) => { for (const t of await targets()) if (!keep.some((k) => k.id === t.id) && t.url !== 'about:blank') { try { await fetch(`${CDP}/json/close/${t.id}`); } catch { /* gone */ } } await sleep(600); };
const notes = (dir) => { const o = {}; const walk = (d, rel) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { if (e.name === '.obsidian') continue; const r = rel ? `${rel}/${e.name}` : e.name; if (e.isDirectory()) walk(path.join(d, e.name), r); else o[r] = fs.readFileSync(path.join(d, e.name), 'utf8'); } }; walk(dir, ''); return o; };
const diff = (a, b) => { const o = {}; for (const k of Object.keys(b)) if (a[k] !== b[k]) o[k] = { before: a[k] ?? null, after: b[k] }; for (const k of Object.keys(a)) if (!(k in b)) o[k] = { before: a[k], after: null }; return o; };
const state = () => ev(`const f = app.workspace.getActiveFile(); return { activeFile: f ? f.path : null, leaves: leaves(), notices: notices(), modals: modals().map((m) => m.text), mode: (leaves().find((l) => l.active) || {}).mode, popouts: app.workspace.floatingSplit ? app.workspace.floatingSplit.children.length : 0, rootGroups: (function count(n) { return n.children ? n.children.reduce((a, c) => a + (c.children && c.children.some((k) => k.children) ? count(c) : 1), 0) : 1; })(app.workspace.rootSplit), rootDirection: app.workspace.rootSplit.direction, editorText: (editor() && editor().getValue()) || null };`);
/**
 * Hands `uri` to the running Obsidian. `VIA=launch` (the default) starts a
 * second `obsidian <uri>` on the same data directory, as a browser's link
 * does; where that second process dies before it has handed the link over
 * (seen on 2026-12-25: exit code 1 and nothing done), and with `VIA=emit`
 * always, the main process is given the same `second-instance` event the
 * hand-over raises, through Electron's `remote`. The answer says which.
 */
const send = async (uri) => {
  if (process.env.VIA !== 'emit') {
    const child = spawn('obsidian', [`--user-data-dir=${UDD}`, uri], { stdio: 'ignore', detached: true });
    const exit = await Promise.race([new Promise((r) => child.on('exit', (code) => r(code))), sleep(8000).then(() => 'still running')]);
    if (exit === 0) return 'second launch, exit 0';
    if (exit === 'still running') return 'second launch, still running after 8 s';
  }
  // Not awaited in the renderer: a link the main process answers with a
  // dialog of its own would hold the call.
  await ev(`setTimeout(() => { try { const r = require('electron').remote; r.app.emit('second-instance', { preventDefault() {} }, ['obsidian', ${JSON.stringify(uri)}], '/'); } catch (e) { window.__sendError = String(e); } }, 0); return true;`);
  await sleep(300);
  const err = await Promise.race([ev(`return window.__sendError || null;`), sleep(3000).then(() => 'no answer')]);
  return err ? `emit failed: ${err}` : 'second-instance emitted in the main process';
};
/** Sends `uri`, waits, and keeps what it caused. */
const fire = async (o, name, uri, wait = 2200) => {
  await ev(`document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`);
  const before = notes(VAULT); const tBefore = await targets();
  const exit = await send(uri);
  await sleep(wait);
  const tAfter = await targets();
  o[name] = { uri, secondLaunch: exit, files: diff(before, notes(VAULT)), ...(await state()), targets: tAfter, newTargets: tAfter.filter((t) => !tBefore.some((b) => b.id === t.id)) };
  await closeOthers(tBefore);
  return o[name];
};
const reset = async () => {
  await p.open('Home.md');
  await ev(`app.workspace.floatingSplit && app.workspace.floatingSplit.children.slice().forEach((w) => { try { w.win && w.win.close(); } catch (e) { /* a window already gone */ } }); return true;`);
  await sleep(400);
};
const plugin = (on) => ev(`const pl = app.internalPlugins.plugins['zk-prefixer']; if (${on}) await pl.enable(); else await pl.disable(); await new Promise((r) => setTimeout(r, 600)); return { enabled: pl.enabled, handlers: Object.keys(app.workspace.protocolHandlers || {}).length ? Object.keys(app.workspace.protocolHandlers) : (app.workspace.protocolHandlers && app.workspace.protocolHandlers.keys ? Array.from(app.workspace.protocolHandlers.keys()) : null) };`);

await p.step('u00', async (o) => {
  o.zk = await plugin(true);
  o.obsAct = await ev(`return { type: typeof window.OBS_ACT, src: typeof window.OBS_ACT === 'function' ? String(window.OBS_ACT).slice(0, 1500) : null };`);
  o.vaultId = await ev(`return app.appId;`);
  o.options = await ev(`const pl = app.internalPlugins.plugins['zk-prefixer']; return pl.instance.options;`);
});

await p.step('u01', async (o) => {
  await reset(); await fire(o, 'plain', 'obsidian://unique');
  await reset(); await fire(o, 'sameMinute', 'obsidian://unique');
  await reset(); await fire(o, 'vaultByName', `obsidian://unique?vault=${enc(NAME)}`);
  const id = await ev(`return app.appId;`);
  await reset(); await fire(o, 'vaultById', `obsidian://unique?vault=${id}`);
  await reset(); await fire(o, 'actionUpperCase', 'obsidian://UNIQUE');
  await p.open('Home.md', 'preview'); await fire(o, 'fromReadingView', 'obsidian://unique');
});

await p.step('u02', async (o) => {
  await reset(); await fire(o, 'content', 'obsidian://unique?content=Hello%0Aworld');
  await ev(`require('electron').clipboard.writeText('FROM CLIPBOARD'); return true;`);
  await reset(); await fire(o, 'clipboard', 'obsidian://unique?clipboard');
  await reset(); await fire(o, 'clipboardTrue', 'obsidian://unique?clipboard=true');
  await reset(); await fire(o, 'clipboardAndContent', 'obsidian://unique?clipboard&content=TYPED');
  await reset(); await fire(o, 'silentContent', 'obsidian://unique?content=SILENT&silent');
  await reset(); await fire(o, 'silentTrue', 'obsidian://unique?content=SILENT2&silent=true');
  await reset(); await fire(o, 'emptyContent', 'obsidian://unique?content=');
});

await p.step('u03', async (o) => {
  await reset(); await fire(o, 'append', 'obsidian://unique?content=APP&append');
  await reset(); await fire(o, 'prepend', 'obsidian://unique?content=PRE&prepend');
  await reset(); await fire(o, 'overwrite', 'obsidian://unique?content=OVER&overwrite');
  await reset(); await fire(o, 'name', 'obsidian://unique?name=Named&content=N');
  await reset(); await fire(o, 'file', 'obsidian://unique?file=Home&content=F');
});

await p.step('u04', async (o) => {
  for (const pane of ['tab', 'split', 'window', 'bogus', 'true']) { await reset(); await fire(o, `pane-${pane}`, `obsidian://unique?paneType=${pane}&content=${pane}`, 3000); }
  await reset(); await fire(o, 'newpane', 'obsidian://unique?newpane=true&content=np');
});

await p.step('u05', async (o) => {
  await ev(`await app.vault.createFolder('Zettel').catch(() => {}); const pl = app.internalPlugins.plugins['zk-prefixer']; pl.instance.options = Object.assign({}, pl.instance.options, { folder: 'Zettel', template: 'Tpl', format: '' }); await pl.saveData(pl.instance.options); return true;`);
  await sleep(600);
  o.json = p.read('.obsidian/zk-prefixer.json');
  await reset(); await fire(o, 'folderTemplate', 'obsidian://unique');
  await reset(); await fire(o, 'folderTemplateContent', 'obsidian://unique?content=CONTENT');
  await reset(); await fire(o, 'folderTemplateSilent', 'obsidian://unique?content=CONTENT2&silent');
});

await p.step('u06', async (o) => {
  await ev(`const pl = app.internalPlugins.plugins['zk-prefixer']; pl.instance.options = Object.assign({}, pl.instance.options, { folder: 'NoSuchFolder', template: '' }); await pl.saveData(pl.instance.options); return true;`);
  await sleep(600);
  await reset(); await fire(o, 'missingFolder', 'obsidian://unique?content=X');
  await ev(`const pl = app.internalPlugins.plugins['zk-prefixer']; pl.instance.options = {}; await pl.saveData({}); return true;`);
  await sleep(600);
  await reset(); await fire(o, 'frontmatterContent', `obsidian://unique?content=${enc('---\ntags: [x]\n---\n# H\n[[Home]]')}`);
  await reset(); await fire(o, 'longContent', `obsidian://unique?content=${'x'.repeat(20000)}`);
  if (o.longContent) for (const f of Object.values(o.longContent.files)) if (f.after && f.after.length > 200) { f.afterLength = f.after.length; f.after = f.after.slice(0, 40) + '…'; }
  if (o.longContent) { o.longContent.uri = o.longContent.uri.slice(0, 60) + '…'; if (o.longContent.editorText) o.longContent.editorText = o.longContent.editorText.length; }
});

await p.step('u07', async (o) => {
  o.off = await plugin(false);
  await reset(); await fire(o, 'offPlain', 'obsidian://unique');
  await reset(); await fire(o, 'offContent', 'obsidian://unique?content=OFF');
  await reset(); await fire(o, 'offVault', `obsidian://unique?vault=${enc(NAME)}&content=OFF`);
  o.on = await plugin(true);
  await reset(); await fire(o, 'onAgain', 'obsidian://unique?content=ON');
});

await p.step('c01', async (o) => {
  await reset(); await fire(o, 'plain', 'obsidian://choose-vault', 3500);
  await reset(); await fire(o, 'again', 'obsidian://choose-vault', 3500);
  await reset(); await fire(o, 'vaultOpen', `obsidian://choose-vault?vault=${enc(NAME)}`, 3500);
  await reset(); await fire(o, 'params', 'obsidian://choose-vault?content=x&paneType=tab&file=Home&path=Home.md', 3500);
  await reset(); await fire(o, 'upperCase', 'obsidian://Choose-Vault', 3500);
  await reset(); await fire(o, 'trailingSlash', 'obsidian://choose-vault/', 3500);
  // Two in a row, the first left open: one chooser or two?
  const before = await targets();
  await send('obsidian://choose-vault'); await sleep(3500);
  await send('obsidian://choose-vault'); await sleep(3500);
  o.twice = { targets: await targets() };
  // What the chooser window is.
  const starter = (await (await fetch(`${CDP}/json`)).json()).find((t) => t.type === 'page' && !before.some((b) => b.id === t.id));
  if (starter) {
    const { connect } = await import('./cdp.mjs');
    const s = await connect(starter.webSocketDebuggerUrl);
    o.twice.starter = await s.evaluate(`return { title: document.title, url: location.href.replace(/^.*\\//, ''), text: document.body.innerText.slice(0, 600) };`);
    s.close();
  }
  await closeOthers(before);
  o.vaultStillOpen = await state();
});

// Each of these in a launch of its own.
const blind = async (o, name, uri, wait = 9000) => {
  const before = notes(VAULT); const otherBefore = notes(OTHER); const tBefore = await targets();
  o[name + 'Sent'] = await send(uri);
  await sleep(wait);
  const quick = (f) => Promise.race([f(), sleep(8000).then(() => 'no answer in 8 s')]);
  const tAfter = await quick(targets);
  o[name] = { uri, files: diff(before, notes(VAULT)), otherFiles: diff(otherBefore, notes(OTHER)), targets: tAfter, newTargets: Array.isArray(tAfter) ? tAfter.filter((t) => !tBefore.some((b) => b.id === t.id)) : null, state: await quick(state) };
  if (Array.isArray(o[name].newTargets)) {
    const { connect } = await import('./cdp.mjs');
    const all = await (await fetch(`${CDP}/json`)).json();
    o[name].newWindows = [];
    for (const t of o[name].newTargets) {
      const full = all.find((a) => a.id === t.id); if (!full) continue;
      try { const s = await connect(full.webSocketDebuggerUrl); o[name].newWindows.push(await Promise.race([s.evaluate(`return { title: document.title, url: location.href.replace(/^.*\\//, ''), vault: typeof app !== 'undefined' && app.vault ? app.vault.adapter.basePath : null, active: typeof app !== 'undefined' && app.workspace && app.workspace.getActiveFile() ? app.workspace.getActiveFile().path : null, text: document.body.innerText.slice(0, 400) };`), sleep(6000).then(() => 'no answer')])); s.close(); } catch (e) { o[name].newWindows.push(String(e)); }
    }
  }
  o.obsidianJson = JSON.parse(fs.readFileSync(path.join(UDD, 'obsidian.json'), 'utf8'));
};
await p.step('x80', async (o) => {
  await blind(o, 'uniqueOtherVault', `obsidian://unique?vault=${enc(path.basename(OTHER))}&content=OTHER`, 12000);
  await blind(o, 'uniqueOtherVaultAgain', `obsidian://unique?vault=${enc(path.basename(OTHER))}&content=OTHER2`, 6000);
  await blind(o, 'chooseOtherVault', `obsidian://choose-vault?vault=${enc(path.basename(OTHER))}`, 6000);
});
await p.step('x81', async (o) => { await blind(o, 'chooseOtherVaultNotOpen', `obsidian://choose-vault?vault=${enc(path.basename(OTHER))}`, 12000); });
await p.step('x90', async (o) => { await blind(o, 'chooseUnknownVault', 'obsidian://choose-vault?vault=no-such-vault-of-the-probe'); });
await p.step('x92', async (o) => { await blind(o, 'uniqueVaultNameUpperCase', `obsidian://unique?vault=${enc(NAME.toUpperCase())}&content=UPPER`); });
await p.step('x93', async (o) => { await blind(o, 'uniquePath', 'obsidian://unique?path=Sub%2FPathed.md&content=P'); });
await p.step('x91', async (o) => { await blind(o, 'uniqueUnknownVault', 'obsidian://unique?vault=no-such-vault-of-the-probe&content=UNKNOWN'); });

if (process.env.ONLY_STEPS && /x/.test(process.env.ONLY_STEPS)) { p.save(); process.exit(0); }
await p.end();
