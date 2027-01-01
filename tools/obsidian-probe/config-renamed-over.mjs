// Whether Obsidian follows a config file that another program replaces by a
// rename (a temporary file in the same folder, synced, renamed over the
// file), which is how Scoria writes `.obsidian` since 2026-12-25, as it
// follows one written in place (`config-outside-change.mjs`).
//
//   s00  context: version, the data folder's updateDisabled
//   s01  per file (`TRIALS`): the app's own change first, so it holds the
//        file; then the outside write, once in place and once by rename
//        under Scoria's temporary name; how long until the value in memory
//        follows, the notices, the folder's listing, and what the next
//        change in the app writes
//   s02  the same rename with the temporary file left in the folder for two
//        seconds first, and one left there for good: what Obsidian makes of
//        a name it does not know
//   s03  with SCORIA_BIN: a Scoria started on the same vault with a control
//        socket. A setting toggled and a bookmark added in Scoria, read in
//        Obsidian's memory; a setting and a hotkey changed in Obsidian, read
//        back out of Scoria (the next write's bytes, `list_commands`);
//        Scoria's notices
//   s03b four files of core plugins the first run left out (`daily-notes.json`,
//        `templates.json`, `zk-prefixer.json`, `file-recovery.json`): written
//        from outside in place and by rename, then saved by the plugin
//   s03c with SCORIA_BIN: `workspace.json` renamed over by Scoria while
//        Obsidian holds the vault, then written by Obsidian, three rounds
//   s04  the version again
//
// Phases: fixtures | run. ONLY=<regex> picks steps. SCORIA_LD_LIBRARY_PATH is
// given to Scoria as its LD_LIBRARY_PATH (nix-shell's), which Obsidian's
// electron must not see. Keep TMPDIR short: the control socket is under it. Refuses to run unless
// the `obsidian.json` of USER_DATA_DIR says updateDisabled.
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const { VAULT, RESULTS, USER_DATA_DIR, SCORIA_BIN } = process.env;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
const vp = (rel) => path.join(VAULT, rel);
const cfg = (name) => vp('.obsidian/' + name);
const read = (name) => { try { return fs.readFileSync(cfg(name), 'utf8'); } catch { return null; } };
const ino = (name) => { try { return fs.statSync(cfg(name)).ino; } catch { return null; } };
const listing = () => fs.readdirSync(vp('.obsidian')).sort();

const PLUGIN = `const o=require('obsidian');module.exports=class extends o.Plugin{async onload(){this.data=await this.loadData();window.__p_hook=this;}async onExternalSettingsChange(){this.ext=(this.ext||0)+1;this.data=await this.loadData();}};`;
if (phase === 'fixtures') {
  if (USER_DATA_DIR) {
    const j = JSON.parse(fs.readFileSync(path.join(USER_DATA_DIR, 'obsidian.json'), 'utf8'));
    if (j.updateDisabled !== true) { console.error('obsidian.json of USER_DATA_DIR must say updateDisabled'); process.exit(2); }
  }
  fs.mkdirSync(cfg('plugins/p-hook'), { recursive: true });
  fs.writeFileSync(cfg('plugins/p-hook/manifest.json'), JSON.stringify({ id: 'p-hook', name: 'p-hook', version: '1.0.0', minAppVersion: '1.0.0', description: 'probe', author: 'probe', isDesktopOnly: false }));
  fs.writeFileSync(cfg('plugins/p-hook/main.js'), PLUGIN);
  fs.writeFileSync(cfg('plugins/p-hook/data.json'), '{"a":1}');
  for (const n of ['Alpha', 'Beta', 'Gamma']) fs.writeFileSync(vp(n + '.md'), `---\nprio: 1\n---\n${n}\n`);
  fs.writeFileSync(cfg('community-plugins.json'), JSON.stringify(['p-hook'], null, 2));
  process.exit(0);
}

const T0 = Date.now();
function loadResults() { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } }
const all = loadResults();
const out = (ONLY && all[phase]) ? all[phase] : { startedAt: new Date().toISOString(), steps: {} };
all[phase] = out;
const save = () => { out.elapsedMs = Date.now() - T0; fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1)); };
async function step(name, fn, ms = 600000) {
  if (ONLY && !ONLY.test(name)) return null;
  const t = Date.now(); const r = {};
  let timer;
  try { await Promise.race([fn(r), new Promise((_, rej) => { timer = setTimeout(() => rej(new Error('step timeout')), ms); })]); out.steps[name] = { ok: true, ms: Date.now() - t, ...r }; }
  catch (e) { out.steps[name] = { ok: false, ms: Date.now() - t, error: String(e && e.stack ? e.stack : e), ...r }; }
  finally { clearTimeout(timer); }
  save();
  console.error(`[config-renamed-over] ${name}: ${out.steps[name].ok ? 'ok' : 'FAILED ' + out.steps[name].error.split('\n')[0]}`);
}

const c = await connect();
const ev = (s) => c.evaluate(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${s}`);
const title = () => ev(`return document.title;`);
const notices = () => ev(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent);`);

const tabToggle = (tab, index) => `
  app.setting.open(); app.setting.openTabById(${JSON.stringify(tab)});
  await sleep(150);
  const el = Array.from(app.setting.tabContentContainer.querySelectorAll('.checkbox-container'))[${index}];
  if (!el) return 'no toggle';
  el.click(); await sleep(100); app.setting.close(); return 'toggle';`;
const options = (id) => `return JSON.stringify(app.internalPlugins.plugins[${JSON.stringify(id)}].instance.options);`;

// The files Obsidian reads again when another program writes them in place
// (config-outside-change.mjs, s01), and one it does not, as a control.
const TRIALS = [
  { file: 'app.json', outside: '{"showLineNumber": true, "tabSize": 1@N@}\n',
    mem: `return JSON.stringify([app.vault.getConfig('showLineNumber'), app.vault.getConfig('tabSize')]);`,
    act: `app.vault.setConfig('readableLineLength', !app.vault.getConfig('readableLineLength')); return 'setConfig';` },
  { file: 'appearance.json', outside: '{"baseFontSize": 2@N@}\n',
    mem: `return JSON.stringify([app.vault.getConfig('baseFontSize')]);`,
    act: `app.vault.setConfig('accentColor', app.vault.getConfig('accentColor') === '#ff0000' ? '#00ff00' : '#ff0000'); return 'setConfig';` },
  { file: 'hotkeys.json', outside: '{"editor:toggle-bold": [{"modifiers": ["Mod", "Shift"], "key": "B"}], "future:command@N@": []}\n',
    mem: `return JSON.stringify(app.hotkeyManager.customKeys);`,
    act: `const k = app.hotkeyManager.customKeys['editor:toggle-italics'] ? 'J' : 'I'; app.hotkeyManager.setHotkeys('editor:toggle-italics', [{ modifiers: ['Mod', 'Shift'], key: k }]); app.hotkeyManager.save(); return 'setHotkeys';` },
  { file: 'bookmarks.json', outside: '{"items": [{"type": "file", "ctime": 179822170000@N@, "path": "Beta.md"}]}\n',
    mem: `return JSON.stringify(app.internalPlugins.plugins.bookmarks.instance.items.map(i => i.path + '@' + i.ctime));`,
    act: `const b = app.internalPlugins.plugins.bookmarks.instance; const p = b.items.some(i => i.path === 'Alpha.md') ? 'Gamma.md' : 'Alpha.md'; b.addItem({ type: 'file', ctime: 1798221700149, path: p }); return 'addItem ' + p;` },
  { file: 'types.json', outside: '{"types": {"prio": "number", "outside@N@": "checkbox"}}\n',
    mem: `const m = app.metadataTypeManager; return JSON.stringify([m.getAssignedWidget('prio'), m.getAssignedWidget('outside@N@')]);`,
    act: `const m = app.metadataTypeManager; await m.setType('due', m.getAssignedWidget('due') === 'date' ? 'datetime' : 'date'); return 'setType';` },
  { file: 'backlink.json', outside: '{"backlinkInDocument": true, "futureKey": @N@}\n', mem: options('backlink'), act: tabToggle('backlink', 0) },
  { file: 'switcher.json', outside: '{"showExistingOnly": false, "showAttachments": false, "showAllFileTypes": false, "futureKey": @N@}\n', mem: options('switcher'), act: tabToggle('switcher', 0) },
  { file: 'canvas.json', outside: '{"snapToObjects": false, "snapToGrid": true, "futureKey": @N@}\n', mem: options('canvas'), act: tabToggle('canvas', 1) },
  { file: 'note-composer.json', outside: '{"askBeforeMerging": false, "futureKey": @N@}\n', mem: options('note-composer'), act: tabToggle('note-composer', 0) },
  { file: 'command-palette.json', outside: '{"pinned": ["editor:toggle-bold"], "futureKey": @N@}\n', mem: options('command-palette'),
    act: `const p = app.internalPlugins.plugins['command-palette'].instance; p.options.pinned = (p.options.pinned || []).concat(['switcher:open']); p.saveSettings(app.internalPlugins.plugins['command-palette']); return 'pin';` },
  { file: 'plugins/p-hook/data.json', outside: '{"a": 2, "outside": @N@}\n', mem: `return JSON.stringify([window.__p_hook.data, window.__p_hook.ext || 0]);`,
    act: `const p = window.__p_hook; p.data = Object.assign({}, p.data, { mine: (p.data && p.data.mine || 0) + 1 }); await p.saveData(p.data); return 'saveData';` },
  { file: 'page-preview.json', control: true, outside: '{"preview": false, "futureKey": @N@}\n', mem: options('page-preview'), act: tabToggle('page-preview', 2) },
];
const turns = {};
const outsideOf = (t) => { const n = turns[t.file] = (turns[t.file] || 0) + 1; return t.outside.replaceAll('@N@', String(n)); };
const memOf = (t) => t.mem.replaceAll('@N@', String(turns[t.file] || 0));

async function until(fn, was, timeout, every = 25) {
  const t = Date.now();
  while (Date.now() - t < timeout) { if ((await fn()) !== was) return Date.now() - t; await sleep(every); }
  return null;
}
async function settle(name, quiet = 1500, timeout = 8000) {
  const t = Date.now(); let last = read(name); let since = Date.now();
  while (Date.now() - t < timeout) { await sleep(50); const b = read(name); if (b !== last) { last = b; since = Date.now(); } else if (Date.now() - since >= quiet) break; }
  return last;
}
let temps = 0;
/** Scoria's write: a temporary file beside the target, synced, renamed over it. */
async function writeByRename(name, bytes, hold = 0) {
  const file = cfg(name);
  const temp = path.join(path.dirname(file), `.${path.basename(file)}.${process.pid}-${temps++}.scoria-tmp`);
  const fd = fs.openSync(temp, 'wx');
  fs.writeSync(fd, bytes); fs.fdatasyncSync(fd); fs.closeSync(fd);
  if (hold) await sleep(hold);
  fs.renameSync(temp, file);
  const dir = fs.openSync(path.dirname(file), 'r'); fs.fsyncSync(dir); fs.closeSync(dir);
}
async function seed(t) {
  const was = read(t.file);
  const how = await ev(t.act);
  await until(() => read(t.file), was, 5000);
  await settle(t.file);
  return how;
}
async function trial(t, how, { wait = 5000, hold = 0 } = {}) {
  const r = { file: t.file, how };
  r.seeded = await seed(t);
  const bytes = outsideOf(t);
  const mem = memOf(t);
  r.inoBefore = ino(t.file); r.memBefore = await ev(mem);
  r.outside = bytes;
  if (how === 'rename') await writeByRename(t.file, bytes, hold); else fs.writeFileSync(cfg(t.file), bytes);
  r.inoAfterOutside = ino(t.file);
  r.memFollowedMs = await until(() => ev(mem), r.memBefore, wait);
  r.memAfterOutside = await ev(mem);
  r.fileAfterWait = read(t.file);
  r.rewrittenUnasked = r.fileAfterWait !== bytes;
  r.noticesAfterOutside = await notices();
  r.act = await ev(t.act);
  r.writeMs = await until(() => read(t.file), r.fileAfterWait, 6000);
  r.fileAfterAct = await settle(t.file);
  r.inoAfterAct = ino(t.file);
  r.listing = listing();
  return r;
}

await step('s00-context', async (r) => {
  r.title = await title();
  r.pluginsOn = await ev(`if (!app.plugins.isEnabled()) { await app.plugins.setEnable(true); } return [app.plugins.isEnabled(), [...app.plugins.enabledPlugins], typeof window.__p_hook];`);
  await ev(`document.querySelectorAll('.modal-container .modal-close-button').forEach(b => b.click()); return 1;`);
  if (USER_DATA_DIR) r.updateDisabled = JSON.parse(fs.readFileSync(path.join(USER_DATA_DIR, 'obsidian.json'), 'utf8')).updateDisabled;
});

await step('s01-in-place-and-renamed', async (r) => {
  r.trials = [];
  for (const t of TRIALS) {
    r.trials.push(await trial(t, 'in-place'));
    r.trials.push(await trial(t, 'rename'));
    save();
  }
});

await step('s02-temporary-file-seen', async (r) => {
  const t = TRIALS[0];
  r.held = await trial(t, 'rename', { hold: 2000 });
  const stray = cfg('.app.json.999999-0.scoria-tmp');
  fs.writeFileSync(stray, '{"tabSize": 77}');
  await sleep(3000);
  r.memWithStray = await ev(t.mem);
  r.noticesWithStray = await notices();
  r.listingWithStray = listing();
  r.strayStill = fs.existsSync(stray);
  fs.rmSync(stray, { force: true });
});

/** A line-per-call JSON client of Scoria's control socket. */
function scoriaClient(sock) {
  return new Promise((resolve, reject) => {
    const s = net.createConnection(sock);
    let buf = ''; let id = 0; const waiting = new Map();
    s.on('data', (d) => {
      buf += d;
      for (let i = buf.indexOf('\n'); i >= 0; i = buf.indexOf('\n')) {
        const line = JSON.parse(buf.slice(0, i)); buf = buf.slice(i + 1);
        const w = waiting.get(line.id); waiting.delete(line.id);
        if (w) (line.error ? w.reject(new Error(line.error)) : w.resolve(line.result));
      }
    });
    s.on('error', reject);
    s.on('connect', () => resolve({
      call: (method, params = {}) => new Promise((res, rej) => { waiting.set(++id, { resolve: res, reject: rej }); s.write(JSON.stringify({ id, method, params }) + '\n'); }),
      close: () => s.destroy(),
    }));
  });
}

await step('s03-scoria-beside', async (r) => {
  if (!SCORIA_BIN) { r.skipped = 'no SCORIA_BIN'; return; }
  const home = fs.mkdtempSync(path.join(process.env.TMPDIR || '/tmp', 'sc-'));
  const sock = path.join(home, 's.sock');
  const child = spawn(SCORIA_BIN, [VAULT, '--control', sock], { env: { ...process.env, SCORIA_CONFIG_DIR: path.join(home, 'config'), ...(process.env.SCORIA_LD_LIBRARY_PATH ? { LD_LIBRARY_PATH: process.env.SCORIA_LD_LIBRARY_PATH } : {}) }, stdio: 'ignore' });
  try {
    let sc = null;
    for (let i = 0; i < 300 && !sc; i++) { try { sc = await scoriaClient(sock); } catch { await sleep(100); } }
    if (!sc) throw new Error('no control socket');
    await sc.call('wait_loaded', { timeout_ms: 60000 });
    await sc.call('open_path', { path: 'Alpha.md' });
    const scNotices = async () => (await sc.call('state')).notices;
    r.scoriaNoticesAtStart = await scNotices();
    const steps = r.steps = [];

    // Scoria -> Obsidian: app.json (read again by Obsidian, 515 ms in place).
    const appMem = `return JSON.stringify(app.vault.getConfig('readableLineLength'));`;
    for (let i = 0; i < 3; i++) {
      const s = { what: 'scoria toggles readableLineLength', inoBefore: ino('app.json'), memBefore: await ev(appMem), fileBefore: read('app.json') };
      await sc.call('command', { id: 'editor:toggle-readable-line-length' });
      s.wroteMs = await until(() => read('app.json'), s.fileBefore, 5000);
      s.inoAfter = ino('app.json'); s.file = read('app.json');
      s.obsidianFollowedMs = await until(() => ev(appMem), s.memBefore, 5000);
      s.memAfter = await ev(appMem);
      await sleep(2500);
      s.fileLater = read('app.json'); s.obsidianNotices = await notices(); s.scoriaNotices = await scNotices();
      steps.push(s);
    }
    // Obsidian -> Scoria: a key written by Obsidian in place survives Scoria's next write.
    {
      const s = { what: 'obsidian sets showLineNumber, then scoria toggles', fileBefore: read('app.json') };
      await ev(`app.vault.setConfig('showLineNumber', !app.vault.getConfig('showLineNumber')); return 1;`);
      s.obsidianWroteMs = await until(() => read('app.json'), s.fileBefore, 5000);
      s.fileAfterObsidian = await settle('app.json');
      await sc.call('command', { id: 'editor:toggle-readable-line-length' });
      await until(() => read('app.json'), s.fileAfterObsidian, 5000);
      s.fileAfterScoria = await settle('app.json');
      s.obsidianMem = await ev(`return JSON.stringify([app.vault.getConfig('showLineNumber'), app.vault.getConfig('readableLineLength')]);`);
      s.scoriaNotices = await scNotices();
      steps.push(s);
    }
    // Obsidian -> Scoria: a hotkey set in Obsidian is the command's hotkey in Scoria.
    {
      const s = { what: 'obsidian binds toggle-bold' };
      const bold = async () => JSON.stringify((await sc.call('list_commands')).find((x) => x.id === 'editor:toggle-bold'));
      const was = await bold();
      s.before = was;
      const key = was.includes('shift-y') ? 'U' : 'Y';
      await ev(`app.hotkeyManager.setHotkeys('editor:toggle-bold', [{ modifiers: ['Mod', 'Shift'], key: '${key}' }]); app.hotkeyManager.save(); return 1;`);
      s.scoriaFollowedMs = await until(bold, was, 6000, 100);
      s.after = await bold();
      s.file = read('hotkeys.json');
      steps.push(s);
    }
    // Scoria -> Obsidian: a bookmark added in Scoria (bookmarks.json, 50 ms in place).
    {
      const mem = `return JSON.stringify(app.internalPlugins.plugins.bookmarks.instance.items.map(i => i.path));`;
      // A note with no bookmark yet (s01 leaves Alpha and maybe Gamma).
      const note = ['Gamma.md', 'Beta.md', 'Alpha.md'].find((n) => !(read('bookmarks.json') || '').includes(n)) || 'Gamma.md';
      await sc.call('open_path', { path: note });
      const s = { what: 'scoria bookmarks ' + note, memBefore: await ev(mem), fileBefore: read('bookmarks.json'), inoBefore: ino('bookmarks.json') };
      await sc.call('command', { id: 'bookmarks:bookmark-current-view' });
      await sleep(300);
      await sc.call('keys', { keys: ['enter'] });
      s.wroteMs = await until(() => read('bookmarks.json'), s.fileBefore, 5000);
      s.inoAfter = ino('bookmarks.json'); s.file = read('bookmarks.json');
      s.obsidianFollowedMs = await until(() => ev(mem), s.memBefore, 5000);
      s.memAfter = await ev(mem);
      steps.push(s);
    }
    // Alternating for 20 s: neither side's key is lost, and nothing loops.
    {
      const s = { what: 'alternating 20 s', writes: 0 };
      const end = Date.now() + 20000; let n = 0; let last = read('app.json');
      while (Date.now() < end) {
        if (n++ % 2) await ev(`app.vault.setConfig('tabSize', ${2 + (n % 6)}); return 1;`);
        else await sc.call('command', { id: 'editor:toggle-readable-line-length' });
        await sleep(1700);
        const now = read('app.json'); if (now !== last) { s.writes++; last = now; }
      }
      s.rounds = n;
      s.file = await settle('app.json');
      const before = fs.statSync(cfg('app.json')).mtimeMs; await sleep(5000);
      s.quietAfter = fs.statSync(cfg('app.json')).mtimeMs === before;
      s.obsidianMem = await ev(`return JSON.stringify([app.vault.getConfig('tabSize'), app.vault.getConfig('readableLineLength'), app.vault.getConfig('showLineNumber')]);`);
      s.scoriaNotices = await scNotices(); s.obsidianNotices = await notices();
      steps.push(s);
    }
    r.listing = listing();
    await sc.call('quit').catch(() => {});
    sc.close();
    await sleep(1500);
    r.listingAfterQuit = listing();
  } finally {
    child.kill('SIGTERM');
    await sleep(500);
    fs.rmSync(home, { recursive: true, force: true });
  }
});

// Four more files of core plugins, which Obsidian does not read again
// (config-outside-change.mjs): the outside write in place and by rename, then
// the plugin's own save over each, which is where a renamed-over file could
// tell.
const MORE = [
  { id: 'daily-notes', file: 'daily-notes.json', outside: '{"folder": "Daily@N@", "format": "YYYY-MM-DD"}\n' },
  { id: 'templates', file: 'templates.json', outside: '{"folder": "Tpl@N@"}\n' },
  { id: 'zk-prefixer', file: 'zk-prefixer.json', outside: '{"folder": "Zk@N@", "format": "YYYYMMDDHHmm"}\n' },
  { id: 'file-recovery', file: 'file-recovery.json', outside: '{"intervalMinutes": 1@N@, "keepDays": 8}\n' },
];
await step('s03b-four-more-files', async (r) => {
  r.files = {};
  for (const t of MORE) {
    const f = r.files[t.file] = { trials: [] };
    const id = JSON.stringify(t.id);
    f.enabled = await ev(`const p = app.internalPlugins.plugins[${id}]; if (!p.enabled) await p.enable(true); await sleep(300); return p.enabled;`);
    for (const how of ['in place', 'rename']) {
      const s = { how, inoBefore: ino(t.file), memBefore: await ev(options(t.id)) };
      const bytes = outsideOf(t);
      if (how === 'rename') await writeByRename(t.file, bytes); else fs.writeFileSync(cfg(t.file), bytes);
      s.inoAfterOutside = ino(t.file);
      s.followedMs = await until(() => ev(options(t.id)), s.memBefore, 3000);
      s.memAfter = await ev(options(t.id));
      // The plugin's own save, as its settings tab makes it.
      s.act = await ev(`const p = app.internalPlugins.plugins[${id}]; const i = p.instance;
        try { i.options = Object.assign({}, i.options, { mine: (i.options.mine || 0) + 1 });
          if (typeof p.saveData === 'function') { await p.saveData(i.options); return 'plugin.saveData'; }
          if (typeof i.saveSettings === 'function') { await i.saveSettings(p); return 'instance.saveSettings'; }
          return 'no save found'; } catch (e) { return 'error: ' + e; }`);
      s.fileAfterSave = await settle(t.file, 1000, 5000);
      s.inoAfterSave = ino(t.file);
      try { JSON.parse(s.fileAfterSave); s.parses = true; } catch { s.parses = false; }
      s.notices = await notices();
      f.trials.push(s);
    }
  }
  r.listing = listing();
});

// `workspace.json`, which Obsidian never reads again while it runs: Scoria
// renames a new file over it while Obsidian has the vault open, Obsidian then
// changes its own layout and writes the file, and Scoria writes once more.
await step('s03c-layout-renamed-over', async (r) => {
  if (!SCORIA_BIN) { r.skipped = 'no SCORIA_BIN'; return; }
  const home = fs.mkdtempSync(path.join(process.env.TMPDIR || '/tmp', 'sc-'));
  const sock = path.join(home, 's.sock');
  const child = spawn(SCORIA_BIN, [VAULT, '--control', sock], { env: { ...process.env, SCORIA_CONFIG_DIR: path.join(home, 'config'), ...(process.env.SCORIA_LD_LIBRARY_PATH ? { LD_LIBRARY_PATH: process.env.SCORIA_LD_LIBRARY_PATH } : {}) }, stdio: 'ignore' });
  const parses = (text) => { try { JSON.parse(text); return true; } catch { return false; } };
  const W = 'workspace.json';
  try {
    let sc = null;
    for (let i = 0; i < 300 && !sc; i++) { try { sc = await scoriaClient(sock); } catch { await sleep(100); } }
    if (!sc) throw new Error('no control socket');
    await sc.call('wait_loaded', { timeout_ms: 60000 });
    const steps = r.steps = [];
    for (let i = 0; i < 3; i++) {
      const s = { round: i, inoBefore: ino(W), before: read(W) };
      // Scoria changes its layout; the file is renamed over a second later.
      await sc.call('open_path', { path: ['Beta.md', 'Gamma.md', 'Alpha.md'][i] });
      s.scoriaWroteMs = await until(() => ino(W), s.inoBefore, 5000);
      s.inoAfterScoria = ino(W); s.afterScoriaParses = parses(await settle(W, 800, 4000));
      // Obsidian holds the vault: its own layout change writes the file.
      const mine = read(W);
      s.obsidianAct = await ev(`await app.workspace.openLinkText(${JSON.stringify(['Gamma', 'Alpha', 'Beta'][i])}, '', ${i === 1}); return app.workspace.getActiveFile()?.path;`);
      s.obsidianWroteMs = await until(() => read(W), mine, 8000);
      const theirs = await settle(W, 1200, 6000);
      s.inoAfterObsidian = ino(W); s.afterObsidianParses = parses(theirs);
      s.obsidianWroteItsLayout = (theirs || '').includes(['Gamma.md', 'Alpha.md', 'Beta.md'][i]);
      s.obsidianNotices = await notices(); s.scoriaNotices = (await sc.call('state')).notices;
      steps.push(s);
    }
    r.obsidianAlive = await ev(`return typeof app.workspace.getLeaf === 'function';`);
    r.listing = listing();
    await sc.call('quit').catch(() => {});
    sc.close();
    await sleep(1500);
    r.finalParses = parses(read(W)); r.listingAfterQuit = listing();
  } finally {
    child.kill('SIGTERM');
    await sleep(500);
    fs.rmSync(home, { recursive: true, force: true });
  }
});

await step('s04-version', async (r) => { r.title = await title(); });

save();
c.close();
process.exit(0);
