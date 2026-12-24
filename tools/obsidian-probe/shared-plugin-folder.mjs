// Plugin SDK's open questions (2026-12-23): what does Obsidian do beside a
// plugin folder it shares with Scoria, and where does it keep Restricted mode?
//
// The vault starts with no `community-plugins.json` and three folders under
// `.obsidian/plugins/`: `scoria-only` (a manifest with Scoria's `scoria`
// object, `scoria.wasm`, `data.json`, no `main.js`), `scoria-dual` (the same
// plus a `main.js` that only registers a command) and `scoria-bare`
// (`scoria.wasm` and nothing else), and Scoria's own enabled list,
// `scoria-community-plugins.json`. Around every step the whole `.obsidian`
// folder and the data directory's JSON are snapshotted (sha256, size, mtime) and
// the renderer's localStorage is dumped, so each step records what it changed,
// and a recorder in the page keeps every notice and console error.
//
//   s00  first launch, Restricted mode never touched: what is on disk, in
//        localStorage and in `app.plugins`, and the modal Obsidian raises
//   s01  the modal answered ("Browse vault in Restricted Mode", or with
//        `TRUST=1` "Trust author and enable plugins"), then Settings >
//        Community plugins as shown
//   s02  "Exit Restricted mode" clicked: what changes where, and the
//        Installed plugins list: which of the three folders it shows
//   s03  Check for updates with only Scoria's folders there
//   s04  each listed plugin's toggle clicked on, then off
//   s05  `community-plugins.json` written from outside with the two Scoria ids,
//        an id that has no folder and one whose folder has no manifest, then the
//        page reloaded with the recorder installed before the app boots
//   s06  an Obsidian plugin installed by `app.plugins.installPlugin` at an
//        older version, Scoria's files added to its folder, then Check for
//        updates and Update: what is left of the folder
//   s07  that plugin, then `scoria-only`, uninstalled from the row's More
//        options menu: what is left of each folder
//   s09  quit with community plugins on
//   r00  relaunched: the reads of s00 again, and what the launch rewrote
//   r01  the tab again
//   r02  Restricted mode turned back on ("Turn on and reload"): what changes
//   r03  where the switch is in the data directory's `Local Storage/leveldb`
//
// `FIXTURE` picks what the vault starts with: `full` (the above), `only`
// (`scoria-only` alone), `bare` (`scoria-bare` alone), `empty` (an empty
// `plugins` folder), `none` (no `plugins` folder), `listed` (`full`, with a
// `community-plugins.json` naming both Scoria ids), `listed-dual` (the same,
// naming `scoria-dual` alone). The variants ask whether the first launch raises
// the trust modal, what each answer to it does, and what a launch does to the
// list: run them with `ONLY_STEPS='s00|s01'`, or `'s00|s01|s09|r00|r01'` to
// see the next launch. `RUN_LABEL` names the run's key in the results file
// (default: the fixture).
// `UPDATE_REPO`, `UPDATE_ID`, `UPDATE_OLD` name the plugin s06 uses (network).
// `ONLY_STEPS=<regex>` picks steps; `HOLD=1` waits for `<results>.stop`.
// Buttons and toggles in Settings are clicked with `el.click()`: Settings is a
// window of its own in 1.15 and the question here is what the handler writes.
//
// Phases: fixtures | run | after-restart   (node shared-plugin-folder.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { connect, sleep, waitForObsidian } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const UDD = process.env.USER_DATA_DIR || '';
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const HERE = path.dirname(fileURLToPath(import.meta.url));
const vp = (rel) => path.join(VAULT, rel);
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
const FIXTURE = process.env.FIXTURE || 'full';
// One results file holds every run, each under its label.
const LABEL = process.env.RUN_LABEL || FIXTURE;
all.sharedPluginFolder = all.sharedPluginFolder || {};
const mine = all.sharedPluginFolder[LABEL] = all.sharedPluginFolder[LABEL] || {};
const out = { startedAt: new Date().toISOString(), fixture: FIXTURE, trust: !!process.env.TRUST, steps: {} };
mine[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;

const UPDATE_REPO = process.env.UPDATE_REPO || 'kepano/obsidian-hider';
const UPDATE_ID = process.env.UPDATE_ID || 'obsidian-hider';
const UPDATE_OLD = process.env.UPDATE_OLD || '1.6.2';


// ---- disk snapshots --------------------------------------------------------
const walk = (dir, base = dir, acc = {}) => {
  let ents = []; try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch { return acc; }
  for (const e of ents) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { acc[path.relative(base, p) + '/'] = 'dir'; walk(p, base, acc); }
    else if (e.isFile()) {
      const b = fs.readFileSync(p); const st = fs.statSync(p);
      acc[path.relative(base, p)] = { sha: crypto.createHash('sha256').update(b).digest('hex').slice(0, 16), size: b.length, mtimeMs: Math.round(st.mtimeMs) };
    }
  }
  return acc;
};
// The data directory: only its top-level JSON files (the rest is Chromium's).
const uddSnap = () => {
  const acc = {}; if (!UDD) return acc;
  for (const n of fs.readdirSync(UDD)) {
    if (!n.endsWith('.json')) continue;
    const b = fs.readFileSync(path.join(UDD, n));
    acc[n] = { sha: crypto.createHash('sha256').update(b).digest('hex').slice(0, 16), size: b.length };
  }
  return acc;
};
const diff = (a, b) => {
  const d = { added: [], removed: [], changed: [], touched: [] };
  for (const k of Object.keys(b)) {
    if (!(k in a)) d.added.push(k);
    else if (a[k] !== 'dir' && b[k] !== 'dir') {
      if (a[k].sha !== b[k].sha) d.changed.push(k);
      else if (a[k].mtimeMs !== b[k].mtimeMs) d.touched.push(k);
    }
  }
  for (const k of Object.keys(a)) if (!(k in b)) d.removed.push(k);
  return d;
};
const text = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch { return null; } };
const uddText = (n) => { try { return fs.readFileSync(path.join(UDD, n), 'utf8'); } catch { return null; } };
const CONFIGS = ['.obsidian/community-plugins.json', '.obsidian/scoria-community-plugins.json', '.obsidian/app.json', '.obsidian/core-plugins.json'];
const configs = () => Object.fromEntries(CONFIGS.map((f) => [f, text(f)]));

// ---- fixtures --------------------------------------------------------------
const SCORIA = { apiVersion: 1, readVault: true, pluginData: true };
const manifest = (id, name) => JSON.stringify({ id, name, version: '0.1.0', minAppVersion: '1.0.0', description: 'A fixture of the shared plugin folder probe.', author: 'Scoria probe', scoria: SCORIA }, null, 2) + '\n';
const MAIN_JS = `const { Plugin } = require('obsidian');
module.exports = class extends Plugin {
  onload() { window.__dualLoaded = (window.__dualLoaded || 0) + 1; this.addCommand({ id: 'hello', name: 'Hello', callback: () => {} }); }
};
`;
const DATA_JSON = '{"kept":  "as written",\n "n": 1}';
const WASM = () => {
  // A real component when the checkout has one; the eight-byte header otherwise.
  try { return fs.readFileSync(path.join(HERE, '../../crates/scoria-plugin/tests/guest.wasm')); }
  catch { return Buffer.from([0x00, 0x61, 0x73, 0x6d, 0x0d, 0x00, 0x01, 0x00]); }
};

if (phase === 'fixtures') {
  const P = '.obsidian/plugins';
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Note.md'), '# Note\n\nA note.\n');
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  const full = FIXTURE === 'full' || FIXTURE.startsWith('listed');
  if (FIXTURE !== 'none') fs.mkdirSync(vp(P), { recursive: true });
  if (full || FIXTURE === 'only') {
    fs.mkdirSync(vp(`${P}/scoria-only`));
    fs.writeFileSync(vp(`${P}/scoria-only/manifest.json`), manifest('scoria-only', 'Scoria Only'));
    fs.writeFileSync(vp(`${P}/scoria-only/scoria.wasm`), WASM());
    fs.writeFileSync(vp(`${P}/scoria-only/data.json`), DATA_JSON);
  }
  if (full) {
    fs.mkdirSync(vp(`${P}/scoria-dual`));
    fs.writeFileSync(vp(`${P}/scoria-dual/manifest.json`), manifest('scoria-dual', 'Scoria Dual'));
    fs.writeFileSync(vp(`${P}/scoria-dual/main.js`), MAIN_JS);
    fs.writeFileSync(vp(`${P}/scoria-dual/scoria.wasm`), WASM());
    fs.writeFileSync(vp(`${P}/scoria-dual/data.json`), DATA_JSON);
  }
  if (full || FIXTURE === 'bare') {
    fs.mkdirSync(vp(`${P}/scoria-bare`));
    fs.writeFileSync(vp(`${P}/scoria-bare/scoria.wasm`), WASM());
  }
  if (FIXTURE !== 'none' && FIXTURE !== 'empty') fs.writeFileSync(vp('.obsidian/scoria-community-plugins.json'), '[\n  "scoria-only",\n  "scoria-dual"\n]');
  if (FIXTURE === 'listed') fs.writeFileSync(vp('.obsidian/community-plugins.json'), '[\n  "scoria-only",\n  "scoria-dual"\n]');
  if (FIXTURE === 'listed-dual') fs.writeFileSync(vp('.obsidian/community-plugins.json'), '[\n  "scoria-dual"\n]');
  out.vault = walk(vp('.obsidian'));
  out.udd = uddSnap();
  save(); process.exit(0);
}

// ---- the page --------------------------------------------------------------
// Keeps every notice's text and every console.error / unhandled rejection, from
// before the app boots when installed with addScriptToEvaluateOnNewDocument.
const RECORDER = `(() => {
  if (window.__rec) return;
  const rec = window.__rec = { notices: [], errors: [], warns: [] };
  const str = (a) => { try { return a instanceof Error ? (a.stack || a.message) : typeof a === 'string' ? a : JSON.stringify(a); } catch { return String(a); } };
  const ce = console.error.bind(console), cw = console.warn.bind(console);
  console.error = (...a) => { rec.errors.push(a.map(str).join(' ').slice(0, 600)); ce(...a); };
  console.warn = (...a) => { rec.warns.push(a.map(str).join(' ').slice(0, 600)); cw(...a); };
  window.addEventListener('unhandledrejection', (e) => rec.errors.push('unhandledrejection: ' + str(e.reason).slice(0, 600)));
  const seen = new WeakSet();
  const scan = () => { for (const n of document.querySelectorAll('.notice')) if (!seen.has(n)) { seen.add(n); rec.notices.push(n.textContent); } };
  const start = () => { new MutationObserver(scan).observe(document.documentElement, { childList: true, subtree: true }); scan(); };
  if (document.documentElement) start(); else document.addEventListener('readystatechange', start, { once: true });
})();`;

let c = await connect();
const install = async () => { await c.evaluate(`${RECORDER}; return true;`); };
await install();
out.userAgent = await c.evaluate('return navigator.userAgent');
out.vaultPath = await c.vaultPath();
out.appId = await c.evaluate('return app.appId');
out.obsidianVersion = await c.evaluate(`return require('electron').ipcRenderer.sendSync('version');`);

const drain = () => c.evaluate(`const r = window.__rec; const o = { notices: r.notices.splice(0), errors: r.errors.splice(0), warns: r.warns.splice(0) }; return o;`);
const storage = () => c.evaluate(`const o = {}; for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); o[k] = localStorage.getItem(k).slice(0, 300); } return o;`);
const plugins = () => c.evaluate(`
  const p = app.plugins;
  return {
    isEnabled: typeof p.isEnabled === 'function' ? p.isEnabled() : null,
    manifests: Object.fromEntries(Object.entries(p.manifests).map(([k, m]) => [k, { dir: m.dir, version: m.version, keys: Object.keys(m) }])),
    enabledPlugins: Array.from(p.enabledPlugins),
    loaded: Object.keys(p.plugins),
    dualLoaded: window.__dualLoaded || 0,
    commands: Object.keys(app.commands.commands).filter((id) => /^scoria-/.test(id)),
  };`);
const ROOT = `const root = app.setting.activeTab && app.setting.activeTab.containerEl;`;
// The Community plugins tab as shown: every row's name, description and controls.
const tab = () => c.evaluate(`${ROOT} if (!root) return null;
  const d = root.ownerDocument;
  const shown = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  return {
    activeTab: app.setting.activeTab.id,
    inMainDocument: d === document,
    headings: Array.from(root.querySelectorAll('.setting-item-heading')).map((h) => h.textContent.trim()),
    rows: Array.from(root.querySelectorAll('.setting-item')).filter(shown).map((row) => ({
      pluginId: row.getAttribute('data-plugin-id'),
      name: (row.querySelector('.setting-item-name') || {}).textContent || '',
      desc: ((row.querySelector('.setting-item-description') || {}).textContent || '').slice(0, 400),
      cls: row.className,
      buttons: Array.from(row.querySelectorAll('button')).map((b) => b.textContent.trim() || b.getAttribute('aria-label')),
      extra: Array.from(row.querySelectorAll('.clickable-icon, .extra-setting-button')).map((b) => b.getAttribute('aria-label')),
      toggle: row.querySelector('.checkbox-container') ? row.querySelector('.checkbox-container').classList.contains('is-enabled') : null,
    })),
    modals: Array.from(d.querySelectorAll('.modal')).concat(d === document ? [] : Array.from(document.querySelectorAll('.modal'))).map((m) => m.textContent.trim().slice(0, 600)),
  };`);
const openTab = async () => {
  await c.evaluate(`app.setting.open(); return true;`); await sleep(1200);
  await c.evaluate(`app.setting.openTabById('community-plugins'); return true;`); await sleep(1200);
  // Settings is a window of its own: a notice raised from it is drawn there.
  await c.evaluate(`${ROOT} const d = root && root.ownerDocument; if (!d || d === document || d.__recSeen) return false;
    const seen = d.__recSeen = new WeakSet();
    const scan = () => { for (const n of d.querySelectorAll('.notice')) if (!seen.has(n)) { seen.add(n); window.__rec.notices.push('[settings window] ' + n.textContent); } };
    new MutationObserver(scan).observe(d.documentElement, { childList: true, subtree: true }); scan(); return true;`);
};
// Click the first button whose text matches, in the Settings tab or any open modal.
const clickButton = (re) => c.evaluate(`${ROOT}
  const docs = new Set([document]); if (root) docs.add(root.ownerDocument);
  const want = new RegExp(${JSON.stringify(re)}, 'i');
  for (const d of docs) for (const b of d.querySelectorAll('.modal button, .vertical-tab-content button')) {
    const r = b.getBoundingClientRect();
    if (r.width > 0 && want.test(b.textContent.trim())) { const t = b.textContent.trim(); b.click(); return t; }
  }
  return null;`);
// In the Installed plugins row of plugin `id`: click its toggle, or open More
// options and pick the menu row whose title matches.
const clickInRow = async (id, what) => {
  const FIND = `${ROOT} if (!root) return 'no tab'; const d = root.ownerDocument;
    const row = root.querySelector('[data-plugin-id="${id}"]'); if (!row) return 'no row';`;
  if (what === 'toggle') return c.evaluate(`${FIND} const t = row.querySelector('.checkbox-container'); if (!t) return 'no toggle'; t.click(); return 'clicked';`);
  const opened = await c.evaluate(`${FIND} const b = row.querySelector('[aria-label="More options"]'); if (!b) return 'no More options'; b.click(); return 'opened';`);
  if (opened !== 'opened') return { opened };
  await sleep(600);
  return c.evaluate(`${ROOT} const docs = new Set([document, root.ownerDocument]); const want = new RegExp(${JSON.stringify(what)}, 'i');
    const items = []; for (const d of docs) items.push(...d.querySelectorAll('.menu .menu-item'));
    const titles = items.map((i) => (i.querySelector('.menu-item-title') || i).textContent.trim());
    const hit = items.find((i) => want.test((i.querySelector('.menu-item-title') || i).textContent.trim()));
    if (hit) hit.click();
    return { menu: titles, picked: hit ? (hit.querySelector('.menu-item-title') || hit).textContent.trim() : null };`);
};
const rowState = (id) => c.evaluate(`${ROOT} if (!root) return null; const row = root.querySelector('[data-plugin-id="${id}"]'); if (!row) return null;
  const t = row.querySelector('.checkbox-container'); return { toggleOn: t ? t.classList.contains('is-enabled') : null, name: row.querySelector('.setting-item-name').textContent };`);
const trustModal = () => c.evaluate(`const m = document.querySelector('.modal.mod-trust-folder'); if (!m) return null;
  return { cls: m.className, text: m.textContent.trim(), buttons: Array.from(m.querySelectorAll('button')).map((b) => b.textContent.trim()) };`);

let before = { vault: walk(vp('.obsidian')), udd: uddSnap(), storage: await storage() };
const storageDiff = (a, b) => {
  const d = {};
  for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) if (a[k] !== b[k]) d[k] = { before: a[k] ?? null, after: b[k] ?? null };
  return d;
};
// What a step changed: the vault's configuration folder, the data directory's
// JSON, localStorage, and what the recorder heard.
const effects = async (settleMs = 2500) => {
  await sleep(settleMs);
  const now = { vault: walk(vp('.obsidian')), udd: uddSnap(), storage: await storage() };
  const e = { vault: diff(before.vault, now.vault), udd: diff(before.udd, now.udd), localStorage: storageDiff(before.storage, now.storage), heard: await drain(), configs: configs() };
  before = now;
  return e;
};
const step = async (name, fn) => {
  if (ONLY && !ONLY.test(name)) return;
  console.error('[probe] ' + name);
  const r = {};
  try { await fn(r); } catch (e) { r.ERROR = e.message; }
  out.steps[name] = r; save();
};
// After a reload of the page: a new socket, and the recorder if it is not there.
const reconnect = async () => {
  c.close(); await sleep(3000);
  await waitForObsidian(60000);
  c = await connect();
  await install();
  await sleep(4000);
};
// Where the renderer's localStorage is on disk: the files of the data
// directory's `Local Storage/leveldb` holding the key, and the bytes around it.
const leveldb = () => {
  const dir = path.join(UDD, 'Local Storage', 'leveldb'); const found = [];
  let names = []; try { names = fs.readdirSync(dir); } catch { return null; }
  for (const n of names) {
    const b = fs.readFileSync(path.join(dir, n)); let i = -1;
    while ((i = b.indexOf('enable-plugin-', i + 1)) !== -1) {
      found.push({ file: n, at: i, bytes: b.subarray(Math.max(0, i - 24), i + 40).toString('latin1').replace(/[^\x20-\x7e]/g, (ch) => '\\x' + ch.charCodeAt(0).toString(16).padStart(2, '0')) });
    }
  }
  return { dir: path.relative(UDD, dir), files: names, found };
};
const pluginDir = (id) => walk(vp(`.obsidian/plugins/${id}`));

// ---- the read every launch makes -------------------------------------------
const firstLook = async (r) => {
  r.files = walk(vp('.obsidian'));
  r.sinceFixtures = mine.fixtures ? diff(mine.fixtures.vault, r.files) : null;
  r.configs = configs();
  r.localStorage = await storage();
  r.plugins = await plugins();
  r.obsidianJson = uddText('obsidian.json');
  r.uddJson = uddSnap();
  r.heard = await drain();
  r.trustModal = await trustModal();
  const quit = mine.run && mine.run.steps['s09-quit'];
  if (phase === 'after-restart' && quit) r.sinceQuit = diff(quit.before.files, r.files);
};

if (phase === 'run') {
  await step('s00-first-launch', firstLook);

  await step('s01-answer-modal', async (r) => {
    await sleep(1500);
    r.trustModal = await trustModal();
    if (r.trustModal) r.clicked = await clickButton(process.env.TRUST ? '^Trust author and enable plugins$' : '^Browse vault in Restricted Mode$');
    r.effects = await effects();
    r.plugins = await plugins();
    r.modalAfter = await trustModal();
    await openTab();
    r.tab = await tab();
    r.tabEffects = await effects();
  });

  await step('s02-exit-restricted', async (r) => {
    await openTab();
    r.clicked = await clickButton('^Exit Restricted mode$');
    await sleep(1500);
    r.afterClick = await tab();
    r.effects = await effects();
    r.plugins = await plugins();
  });

  await step('s03-check-for-updates', async (r) => {
    await openTab();
    r.clicked = await clickButton('^Check for updates$');
    await sleep(9000);
    r.updatesKnown = await c.evaluate(`return JSON.parse(JSON.stringify(app.plugins.updates || null));`);
    r.tab = await tab();
    r.effects = await effects(500);
  });

  await step('s04-toggles', async (r) => {
    for (const id of ['scoria-only', 'scoria-dual']) {
      const t = r[id] = {};
      await openTab();
      t.on = await clickInRow(id, 'toggle');
      t.onEffects = await effects();
      t.onPlugins = await plugins();
      t.onDir = pluginDir(id);
      t.rowOn = await rowState(id);
      await openTab();
      t.rowOnReopened = await rowState(id);
      if (t.rowOnReopened && t.rowOnReopened.toggleOn) {
        t.off = await clickInRow(id, 'toggle');
        t.offEffects = await effects();
        t.offPlugins = await plugins();
      }
    }
  });

  await step('s05-list-from-outside', async (r) => {
    await c.evaluate(`app.setting.close(); return true;`);
    await sleep(500); await effects(500);
    const LIST = '[\n  "scoria-only",\n  "ghost-plugin",\n  "scoria-bare",\n  "scoria-dual"\n]';
    fs.writeFileSync(vp('.obsidian/community-plugins.json'), LIST);
    r.written = LIST;
    await sleep(3000);
    r.beforeReload = { effects: await effects(500), plugins: await plugins() };
    await c.send('Page.enable');
    await c.send('Page.addScriptToEvaluateOnNewDocument', { source: RECORDER });
    await c.send('Page.reload');
    await reconnect();
    r.afterReload = { plugins: await plugins(), effects: await effects(1000) };
    r.listAfterReload = text('.obsidian/community-plugins.json');
    await openTab();
    r.tab = await tab();
    // Now make Obsidian write the list itself: the dual plugin off and on.
    r.dualOff = await clickInRow('scoria-dual', 'toggle');
    r.dualOffEffects = await effects();
    r.dualOn = await clickInRow('scoria-dual', 'toggle');
    r.dualOnEffects = await effects();
    r.plugins = await plugins();
  });

  await step('s06-updater', async (r) => {
    const dir = `.obsidian/plugins/${UPDATE_ID}`;
    // The release's manifest is fetched here: the renderer's fetch is refused across origins.
    const old = await (await fetch(`https://github.com/${UPDATE_REPO}/releases/download/${UPDATE_OLD}/manifest.json`)).json();
    r.install = { manifest: old, returned: await c.evaluate(`return await app.plugins.installPlugin(${JSON.stringify(UPDATE_REPO)}, ${JSON.stringify(UPDATE_OLD)}, ${JSON.stringify(old)});`) };
    await sleep(2000);
    r.installedDir = pluginDir(UPDATE_ID);
    r.installEffects = await effects(500);
    // Scoria's half moves in: the component, a data.json, and a `scoria` object in the manifest.
    const m = JSON.parse(text(`${dir}/manifest.json`));
    m.scoria = SCORIA; m.unknownKey = 'kept?';
    fs.writeFileSync(vp(`${dir}/manifest.json`), JSON.stringify(m, null, 2) + '\n');
    fs.writeFileSync(vp(`${dir}/scoria.wasm`), WASM());
    fs.writeFileSync(vp(`${dir}/data.json`), DATA_JSON);
    fs.writeFileSync(vp(`${dir}/notes.txt`), 'an unknown file\n');
    fs.mkdirSync(vp(`${dir}/assets`), { recursive: true });
    fs.writeFileSync(vp(`${dir}/assets/icon.svg`), '<svg/>');
    await sleep(1500);
    r.dirBefore = pluginDir(UPDATE_ID);
    r.manifestBefore = text(`${dir}/manifest.json`);
    await effects(500);
    await openTab();
    r.check = await clickButton('^Check for updates$');
    await sleep(9000);
    r.tabAfterCheck = await tab();
    r.updatesKnown = await c.evaluate(`return app.plugins.updates ? JSON.parse(JSON.stringify(app.plugins.updates)) : null;`);
    r.updateAll = await clickButton('^Update');
    await sleep(12000);
    r.tabAfterUpdate = await tab();
    r.dirAfter = pluginDir(UPDATE_ID);
    r.dirDiff = diff(r.dirBefore, r.dirAfter);
    r.manifestAfter = text(`${dir}/manifest.json`);
    r.dataAfter = text(`${dir}/data.json`);
    r.effects = await effects(500);
  });

  await step('s07-uninstall', async (r) => {
    for (const id of [UPDATE_ID, 'scoria-only']) {
      const t = r[id] = {};
      await openTab();
      t.dirBefore = pluginDir(id);
      t.listBefore = text('.obsidian/community-plugins.json');
      t.menu = await clickInRow(id, '^Uninstall$');
      await sleep(1200);
      t.modal = ((await tab()) || { modals: [] }).modals.filter((m) => !/^Community plugins/.test(m));
      t.confirmed = await clickButton('^Uninstall$');
      await sleep(2500);
      t.dirAfter = pluginDir(id);
      t.folderExists = fs.existsSync(vp(`.obsidian/plugins/${id}`));
      t.effects = await effects(500);
      t.manifestsKnown = await c.evaluate(`return Object.keys(app.plugins.manifests);`);
    }
  });

  if (process.env.HOLD) {
    console.error('[probe] holding until ' + RESULTS + '.stop exists');
    while (!fs.existsSync(RESULTS + '.stop')) await sleep(1000);
  }

  await step('s09-quit', async (r) => {
    r.before = { configs: configs(), files: walk(vp('.obsidian')) };
    await c.quit();
    await sleep(1500);
    r.sinceBefore = diff(r.before.files, walk(vp('.obsidian')));
    r.configs = configs();
  });
  save(); process.exit(0);
}

if (phase === 'after-restart') {
  await step('r00-relaunched', firstLook);
  await step('r01-tab', async (r) => { await openTab(); r.tab = await tab(); r.effects = await effects(); });

  await step('r02-restrict-again', async (r) => {
    await openTab();
    r.pluginsBefore = await plugins();
    await effects(300);
    await c.send('Page.enable');
    await c.send('Page.addScriptToEvaluateOnNewDocument', { source: RECORDER });
    r.clicked = await clickButton('^Turn on and reload$');
    await reconnect();
    r.effects = await effects(1000);
    r.plugins = await plugins();
    r.trustModal = await trustModal();
    await openTab();
    r.tab = await tab();
    r.tabEffects = await effects(500);
  });

  await step('r03-leveldb', async (r) => { await sleep(3000); r.leveldb = leveldb(); });
  save(); c.close(); process.exit(0);
}
