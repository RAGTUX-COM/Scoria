// What Obsidian does when a file of its configuration folder is changed by
// another program while it runs, and what it does with one it cannot parse.
//
// For each file a trial: this process (not Obsidian) rewrites it; the value
// Obsidian holds in memory is read every 25 ms to see whether and how fast it
// follows; then a change is made in the app that writes the file, and the
// bytes are read back. `ino` before and after each write and the directory's
// own events (`fs.watch`) say whether a write is in place or a rename.
//
//   s00  context: version, the data folder's updateDisabled, which core
//        plugins have a hook for an outside change
//   s01  one trial per file (`TRIALS`), the outside write well before the
//        in-app change
//   s02  the same with the in-app change in the same task as the outside
//        write (written from the renderer's own `fs`), so nothing can have
//        been reloaded in between
//   s03  an outside write that carries an old modification time, as a sync
//        tool that keeps times makes it
//   s04  workspace.json rewritten outside, then a tab opened
//   s05  a file under snippets/ and one under themes/ added outside
//   s06  each file cut to bytes that do not parse while the app runs, then
//        the in-app change
//   s07  the files cut again and the app quit; `after-restart` reads what a
//        start made of them, makes the in-app change, quits and reads again
//
// Phases: fixtures | run | after-restart. ONLY=<regex> picks steps and
// ONLY_FILES=<regex> trials. Refuses to run unless the `obsidian.json` of
// USER_DATA_DIR says updateDisabled.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep, pageTargets } from './cdp.mjs';

const phase = process.argv[2];
const { VAULT, RESULTS, USER_DATA_DIR } = process.env;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
const ONLY_FILES = process.env.ONLY_FILES ? new RegExp(process.env.ONLY_FILES) : null;
const vp = (rel) => path.join(VAULT, rel);
const cfg = (name) => vp('.obsidian/' + name);
const read = (name) => { try { return fs.readFileSync(cfg(name), 'utf8'); } catch { return null; } };
const ino = (name) => { try { return fs.statSync(cfg(name)).ino; } catch { return null; } };
const listing = () => fs.readdirSync(vp('.obsidian')).sort();

const PLUGIN = (id, hook) => `const o=require('obsidian');module.exports=class extends o.Plugin{async onload(){this.data=await this.loadData();window['__'+this.manifest.id.replace('-','_')]=this;}${hook ? 'async onExternalSettingsChange(){this.ext=(this.ext||0)+1;this.data=await this.loadData();}' : ''}};`;
const CORE = {
  'file-explorer': true, 'global-search': true, switcher: true, graph: true, backlink: true, canvas: true,
  'outgoing-link': true, 'tag-pane': true, properties: true, 'page-preview': true, 'daily-notes': true,
  templates: true, 'note-composer': true, 'command-palette': true, 'editor-status': true, bookmarks: true,
  'zk-prefixer': true, outline: true, 'word-count': true, workspaces: true, 'file-recovery': true, bases: true,
  webviewer: true, slides: false, 'audio-recorder': false, 'random-note': false, footnotes: false, 'slash-command': false,
  'markdown-importer': false, publish: false, sync: false,
};
if (phase === 'fixtures') {
  if (USER_DATA_DIR) {
    const j = JSON.parse(fs.readFileSync(path.join(USER_DATA_DIR, 'obsidian.json'), 'utf8'));
    if (j.updateDisabled !== true) { console.error('obsidian.json of USER_DATA_DIR must say updateDisabled'); process.exit(2); }
  }
  for (const id of ['p-one', 'p-two']) {
    fs.mkdirSync(cfg(`plugins/${id}`), { recursive: true });
    fs.writeFileSync(cfg(`plugins/${id}/manifest.json`), JSON.stringify({ id, name: id, version: '1.0.0', minAppVersion: '1.0.0', description: 'probe', author: 'probe', isDesktopOnly: false }));
    fs.writeFileSync(cfg(`plugins/${id}/main.js`), PLUGIN(id, id === 'p-two'));
    fs.writeFileSync(cfg(`plugins/${id}/data.json`), '{"a":1}');
  }
  fs.mkdirSync(cfg('snippets'), { recursive: true });
  fs.mkdirSync(vp('Templates'), { recursive: true });
  for (const n of ['Alpha', 'Beta', 'Gamma', 'Delta']) fs.writeFileSync(vp(n + '.md'), `---\nprio: 1\n---\n${n}\n`);
  fs.writeFileSync(cfg('core-plugins.json'), JSON.stringify(CORE, null, 2));
  fs.writeFileSync(cfg('community-plugins.json'), JSON.stringify(['p-one', 'p-two'], null, 2));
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
  console.error(`[config-outside] ${name}: ${out.steps[name].ok ? 'ok' : 'FAILED ' + out.steps[name].error.split('\n')[0]}`);
}

const c = await connect();
const ev = (s) => c.evaluate(s);
const title = () => ev(`return document.title;`);
const notices = () => ev(`return Array.from(document.querySelectorAll('.notice')).map(n => n.textContent);`);

// The directory's own events, for the whole run: a write through a temporary
// file shows as names that are not the file's and as `rename` events.
const events = [];
const watchers = [];
for (const d of ['', 'plugins/p-one', 'plugins/p-two']) {
  try { watchers.push(fs.watch(cfg(d), (type, name) => events.push({ t: Date.now(), type, name: path.join(d, String(name)) }))); } catch { /* not there */ }
}
const eventsSince = (t) => events.filter((e) => e.t >= t).map((e) => `${e.t - t}:${e.type}:${e.name}`);

// A Settings tab's control, driven the way a person's input reaches it.
const tabInput = (tab, index, value) => `
  app.setting.open(); app.setting.openTabById(${JSON.stringify(tab)});
  await sleep(150);
  const el = Array.from(app.setting.tabContentContainer.querySelectorAll('input[type="text"], input[type="number"], input:not([type])'))[${index}];
  if (!el) return 'no input';
  el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true }));
  await sleep(100); app.setting.close(); return 'input';`;
const tabToggle = (tab, index) => `
  app.setting.open(); app.setting.openTabById(${JSON.stringify(tab)});
  await sleep(150);
  const el = Array.from(app.setting.tabContentContainer.querySelectorAll('.checkbox-container'))[${index}];
  if (!el) return 'no toggle';
  const was = el.classList.contains('is-enabled'); el.click();
  await sleep(100); app.setting.close(); return 'toggle was ' + was;`;
const options = (id) => `return JSON.stringify(app.internalPlugins.plugins[${JSON.stringify(id)}].instance.options);`;

// file: the config file. seed: what it holds before the trial (written with
// the app's own change, so the app has it in memory). outside: what the other
// program writes, in a layout that is not Obsidian's. mem: the value in
// memory, as a string. act: the in-app change.
const TRIALS = [
  { file: 'app.json', outside: '{"showLineNumber": true, "tabSize": 1@N@, "futureKey": {"b": 1, "a": 2}}\n',
    mem: `return JSON.stringify([app.vault.getConfig('showLineNumber'), app.vault.getConfig('tabSize'), app.vault.getConfig('futureKey')]);`,
    act: `app.vault.setConfig('readableLineLength', !app.vault.getConfig('readableLineLength')); return 'setConfig';` },
  { file: 'appearance.json', outside: '{"baseFontSize": 2@N@, "futureLook": 1}\n',
    mem: `return JSON.stringify([app.vault.getConfig('baseFontSize'), app.vault.getConfig('futureLook')]);`,
    act: `app.vault.setConfig('accentColor', app.vault.getConfig('accentColor') === '#ff0000' ? '#00ff00' : '#ff0000'); return 'setConfig';` },
  { file: 'core-plugins.json', outside: () => JSON.stringify({ ...JSON.parse(read('core-plugins.json')), slides: !JSON.parse(read('core-plugins.json')).slides, futureCore: true }),
    mem: `return JSON.stringify([app.internalPlugins.plugins.slides.enabled]);`,
    act: `const p = app.internalPlugins.plugins['audio-recorder']; if (p.enabled) p.disable(true); else await p.enable(true); return 'audio-recorder ' + p.enabled;` },
  { file: 'community-plugins.json', outside: '["p-one", "not-installed-@N@"]',
    mem: `return JSON.stringify([...app.plugins.enabledPlugins]);`,
    act: `if (app.plugins.enabledPlugins.has('p-two')) await app.plugins.disablePluginAndSave('p-two'); else await app.plugins.enablePluginAndSave('p-two'); return 'p-two';` },
  { file: 'hotkeys.json', outside: '{"editor:toggle-bold": [{"modifiers": ["Mod", "Shift"], "key": "B"}], "future:command@N@": []}\n',
    mem: `return JSON.stringify(app.hotkeyManager.customKeys);`,
    act: `const k = app.hotkeyManager.customKeys['editor:toggle-italics'] ? 'J' : 'I'; app.hotkeyManager.setHotkeys('editor:toggle-italics', [{ modifiers: ['Mod', 'Shift'], key: k }]); app.hotkeyManager.save(); return 'setHotkeys';` },
  { file: 'bookmarks.json', outside: '{"items": [{"type": "file", "ctime": 179822170000@N@, "path": "Beta.md", "futureField": 1}], "futureKey": 1}\n',
    mem: `return JSON.stringify(app.internalPlugins.plugins.bookmarks.instance.items.map(i => i.path + '@' + i.ctime));`,
    act: `const b = app.internalPlugins.plugins.bookmarks.instance; const p = b.items.some(i => i.path === 'Alpha.md') ? 'Gamma.md' : 'Alpha.md'; b.addItem({ type: 'file', ctime: 1798221700149, path: p }); return 'addItem ' + p;` },
  { file: 'types.json', outside: '{"types": {"prio": "number", "outside@N@": "checkbox"}, "futureKey": 1}\n',
    mem: `const m = app.metadataTypeManager; return JSON.stringify([m.getAssignedWidget('prio'), m.getAssignedWidget('outside@N@')]);`,
    act: `const m = app.metadataTypeManager; await m.setType('due', m.getAssignedWidget('due') === 'date' ? 'datetime' : 'date'); return 'setType';` },
  { file: 'graph.json', outside: '{"showTags": true, "scale": 3, "futureKey": @N@}\n', before: `app.commands.executeCommandById('graph:open'); await sleep(1500); return 1;`,
    mem: options('graph'),
    act: `const v = app.workspace.getLeavesOfType('graph')[0].view; const el = v.containerEl;
      const gear = el.querySelector('.graph-controls.is-close .graph-controls-button.mod-open, .graph-controls.is-close'); if (gear) { gear.click(); await sleep(200); }
      for (const sec of el.querySelectorAll('.graph-control-section.is-collapsed .tree-item-self')) { sec.click(); await sleep(100); }
      const t = Array.from(el.querySelectorAll('.graph-controls .checkbox-container'))[1]; if (!t) return 'no toggle'; t.click(); return 'toggle';`,
    after: `app.workspace.getLeavesOfType('graph').forEach(l => l.detach()); return 1;` },
  { file: 'daily-notes.json', outside: '{"folder": "Daily", "futureKey": @N@}\n', mem: options('daily-notes'), act: tabInput('daily-notes', 0, 'YYYY/MM-DD') },
  { file: 'templates.json', outside: '{"folder": "Templates", "futureKey": @N@}\n', mem: options('templates'), act: tabInput('templates', 1, 'YYYY') },
  { file: 'zk-prefixer.json', outside: '{"folder": "Zettel", "futureKey": @N@}\n', mem: options('zk-prefixer'), act: tabInput('zk-prefixer', 0, 'Zettel/New') },
  { file: 'backlink.json', outside: '{"backlinkInDocument": true, "futureKey": @N@}\n', mem: options('backlink'), act: tabToggle('backlink', 0) },
  { file: 'switcher.json', outside: '{"showExistingOnly": false, "showAttachments": false, "showAllFileTypes": false, "futureKey": @N@}\n', mem: options('switcher'), act: tabToggle('switcher', 0) },
  { file: 'canvas.json', outside: '{"snapToObjects": false, "snapToGrid": true, "futureKey": @N@}\n', mem: options('canvas'), act: tabToggle('canvas', 1) },
  { file: 'page-preview.json', outside: '{"preview": false, "futureKey": @N@}\n', mem: options('page-preview'), act: tabToggle('page-preview', 2) },
  { file: 'note-composer.json', outside: '{"askBeforeMerging": false, "futureKey": @N@}\n', mem: options('note-composer'), act: tabToggle('note-composer', 0) },
  { file: 'file-recovery.json', outside: '{"intervalMinutes": 9, "keepDays": 7, "futureKey": @N@}\n', mem: options('file-recovery'), act: tabInput('file-recovery', 0, '7') },
  { file: 'command-palette.json', outside: '{"pinned": ["editor:toggle-bold"], "futureKey": @N@}\n', mem: options('command-palette'),
    act: `const p = app.internalPlugins.plugins['command-palette'].instance; p.options.pinned = (p.options.pinned || []).concat(['switcher:open']); p.saveSettings(app.internalPlugins.plugins['command-palette']); return 'pin';` },
  { file: 'webviewer.json', outside: '{"openExternalURLs": false, "futureKey": @N@}\n', mem: options('webviewer'), act: tabToggle('webviewer', 1) },
  { file: 'workspaces.json', outside: () => JSON.stringify({ workspaces: { 'Outside@N@': JSON.parse(read('workspace.json')) }, active: 'Outside@N@', futureKey: 1 }),
    mem: `const w = app.internalPlugins.plugins.workspaces.instance; return JSON.stringify([Object.keys(w.workspaces), w.activeWorkspace]);`,
    act: `const w = app.internalPlugins.plugins.workspaces.instance; const n = w.workspaces.Mine ? 'Mine2' : 'Mine'; w.saveWorkspace(n); return 'saveWorkspace ' + n;` },
  { file: 'plugins/p-one/data.json', outside: '{"a": 2, "outside": @N@}\n', mem: `return JSON.stringify(window.__p_one.data);`,
    act: `const p = window.__p_one; p.data = Object.assign({}, p.data, { mine: (p.data && p.data.mine || 0) + 1 }); await p.saveData(p.data); return 'saveData';` },
  { file: 'plugins/p-two/data.json', outside: '{"a": 2, "outside": @N@}\n', mem: `return JSON.stringify([window.__p_two.data, window.__p_two.ext || 0]);`,
    act: `const p = window.__p_two; p.data = Object.assign({}, p.data, { mine: (p.data && p.data.mine || 0) + 1 }); await p.saveData(p.data); return 'saveData';` },
].filter((t) => !ONLY_FILES || ONLY_FILES.test(t.file));
// Every outside write of a file differs from the one before: `@N@` is the
// trial's number for that file, in the bytes and in what is read back.
const turns = {};
const outsideOf = (t) => { const n = turns[t.file] = (turns[t.file] || 0) + 1; return (typeof t.outside === 'function' ? t.outside() : t.outside).replaceAll('@N@', String(n)); };
const memOf = (t) => t.mem.replaceAll('@N@', String(turns[t.file] || 0));

/** Waits until `fn()` differs from `was`; the ms it took, or null. */
async function until(fn, was, timeout, every = 25) {
  const t = Date.now();
  while (Date.now() - t < timeout) { if ((await fn()) !== was) return Date.now() - t; await sleep(every); }
  return null;
}
/** Waits until the file has been the same bytes for `quiet` ms. */
async function settle(name, quiet = 1500, timeout = 8000) {
  const t = Date.now(); let last = read(name); let since = Date.now();
  while (Date.now() - t < timeout) { await sleep(50); const b = read(name); if (b !== last) { last = b; since = Date.now(); } else if (Date.now() - since >= quiet) break; }
  return last;
}
/** Makes the in-app change once so the file exists, written by the app, and the app holds what it says. */
async function seed(t) {
  if (t.before) await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${t.before}`);
  const was = read(t.file);
  const how = await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${t.act}`);
  await until(() => read(t.file), was, 5000);
  await settle(t.file);
  return how;
}
async function trial(t, { wait = 5000, text, old = false } = {}) {
  const r = { file: t.file };
  r.seeded = await seed(t);
  const bytes = text ?? outsideOf(t);
  const mem = memOf(t);
  r.fileBefore = read(t.file); r.inoBefore = ino(t.file); r.memBefore = await ev(mem);
  r.outside = bytes;
  const t0 = Date.now();
  fs.writeFileSync(cfg(t.file), bytes);
  if (old) { const then = new Date(Date.now() - 3600e3); fs.utimesSync(cfg(t.file), then, then); r.oldMtime = true; }
  r.inoAfterOutside = ino(t.file);
  r.memFollowedMs = await until(() => ev(mem), r.memBefore, wait);
  r.memAfterOutside = await ev(mem);
  r.fileAfterWait = read(t.file);
  r.rewrittenUnasked = r.fileAfterWait !== bytes;
  r.noticesAfterOutside = await notices();
  const t1 = Date.now();
  r.act = await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${t.act}`);
  r.writeMs = await until(() => read(t.file), r.fileAfterWait, 6000);
  r.fileAfterAct = await settle(t.file);
  r.inoAfterAct = ino(t.file);
  r.memAfterAct = await ev(mem);
  r.noticesAfterAct = await notices();
  r.events = eventsSince(t0).filter((e) => e.endsWith(':' + t.file) || !/\.json$/.test(e) || !e.includes(':change:'));
  r.eventsAll = eventsSince(t1).length;
  r.listing = listing();
  if (t.after) await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${t.after}`);
  return r;
}

await step('s00-context', async (r) => {
  r.title = await title();
  r.updateDisabled = USER_DATA_DIR ? JSON.parse(fs.readFileSync(path.join(USER_DATA_DIR, 'obsidian.json'), 'utf8')).updateDisabled : null;
  r.pluginsOn = await ev(`if (!app.plugins.isEnabled()) { await app.plugins.setEnable(true); } return [app.plugins.isEnabled(), [...app.plugins.enabledPlugins], typeof window.__p_one, typeof window.__p_two];`);
  await ev(`document.querySelectorAll('.modal-container .modal-close-button').forEach(b => b.click()); return 1;`);
  r.hooks = await ev(`const o = {}; for (const [id, p] of Object.entries(app.internalPlugins.plugins)) o[id] = { enabled: p.enabled, hook: !!p.instance.onExternalSettingsChange }; return o;`);
  r.rendererFs = await ev(`return typeof require === 'function' && typeof require('fs').writeFileSync;`);
  r.listing = listing();
});

if (phase === 'run') await step('s01-outside-then-change', async (r) => {
  r.trials = {};
  for (const t of TRIALS) { try { r.trials[t.file] = await trial(t); } catch (e) { r.trials[t.file] = { error: String(e) }; } save(); console.error('  ' + t.file); }
});

if (phase === 'run') await step('s02-same-task', async (r) => {
  r.trials = {};
  for (const t of TRIALS) {
    if (/input|toggle|graph/.test(t.act) && /app\.setting|graph/.test(t.act)) continue; // a Settings tab cannot be driven in one task
    const o = { file: t.file };
    try {
      o.seeded = await seed(t);
      const bytes = outsideOf(t); o.outside = bytes;
      o.fileBefore = read(t.file); o.inoBefore = ino(t.file); o.memBefore = await ev(memOf(t));
      const t0 = Date.now();
      o.act = await ev(`require('fs').writeFileSync(${JSON.stringify(cfg(t.file))}, ${JSON.stringify(bytes)}); ${t.act}`);
      await sleep(4000);
      o.fileAfter = await settle(t.file); o.inoAfter = ino(t.file); o.memAfter = await ev(memOf(t));
      o.events = eventsSince(t0).filter((e) => e.endsWith(':' + t.file));
    } catch (e) { o.error = String(e); }
    r.trials[t.file] = o; save(); console.error('  ' + t.file);
  }
});

if (phase === 'run') await step('s03-old-mtime', async (r) => {
  r.trials = {};
  for (const t of TRIALS.filter((t) => /^(app|bookmarks|hotkeys|types|daily-notes|core-plugins)\.json$|p-two/.test(t.file))) {
    try { r.trials[t.file] = await trial(t, { old: true }); } catch (e) { r.trials[t.file] = { error: String(e) }; } save();
  }
});

if (phase === 'run') await step('s04-workspace-json', async (r) => {
  await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); await app.workspace.getLeaf('tab').openFile(app.vault.getFileByPath('Alpha.md')); await sleep(3000); return 1;`);
  r.fileBefore = await settle('workspace.json', 2500, 10000); r.inoBefore = ino('workspace.json');
  const w = JSON.parse(r.fileBefore);
  r.memBefore = await ev(`return JSON.stringify([app.workspace.leftSplit.collapsed, app.workspace.rightSplit.collapsed]);`);
  w.left.collapsed = !w.left.collapsed; w.futureKey = 1; w.left.futureInner = 2;
  const bytes = JSON.stringify(w); r.outsideLeftCollapsed = w.left.collapsed;
  const t0 = Date.now();
  fs.writeFileSync(cfg('workspace.json'), bytes);
  r.rewrittenUnaskedMs = await until(() => read('workspace.json'), bytes, 6000);
  r.memAfterOutside = await ev(`return JSON.stringify([app.workspace.leftSplit.collapsed, app.workspace.rightSplit.collapsed]);`);
  if (r.rewrittenUnaskedMs !== null) { r.note = 'rewritten before any change in the app'; }
  await ev(`await app.workspace.getLeaf('tab').openFile(app.vault.getFileByPath('Beta.md')); return 1;`);
  r.writeMs = await until(() => read('workspace.json'), read('workspace.json'), 8000);
  const after = await settle('workspace.json', 2500, 10000);
  r.inoAfter = ino('workspace.json');
  try { const a = JSON.parse(after); r.after = { futureKey: a.futureKey ?? null, futureInner: a.left.futureInner ?? null, leftCollapsed: a.left.collapsed ?? false, mentionsBeta: after.includes('Beta.md') }; } catch (e) { r.after = String(e); }
  r.events = eventsSince(t0).filter((e) => e.includes('workspace'));
});

if (phase === 'run') await step('s05-snippets-themes', async (r) => {
  r.snippetsBefore = await ev(`return app.customCss.snippets.slice();`);
  r.themesBefore = await ev(`return Object.keys(app.customCss.themes);`);
  fs.writeFileSync(cfg('snippets/outside.css'), 'body { --probe-outside: 1px; }\n');
  fs.mkdirSync(cfg('themes/Outside'), { recursive: true });
  fs.writeFileSync(cfg('themes/Outside/manifest.json'), JSON.stringify({ name: 'Outside', version: '1.0.0', minAppVersion: '1.0.0', author: 'probe' }));
  fs.writeFileSync(cfg('themes/Outside/theme.css'), 'body { --probe-theme: 1px; }\n');
  r.snippetsMs = await until(() => ev(`return JSON.stringify(app.customCss.snippets);`), JSON.stringify(r.snippetsBefore), 6000);
  r.themesMs = await until(() => ev(`return JSON.stringify(Object.keys(app.customCss.themes));`), JSON.stringify(r.themesBefore), 6000);
  r.snippetsAfter = await ev(`return app.customCss.snippets.slice();`);
  r.themesAfter = await ev(`return Object.keys(app.customCss.themes);`);
});

// Text cut in the middle of a string: what a write stopped half way leaves.
const cut = (name) => { const b = read(name) || '{"key": "value"}'; return b.slice(0, Math.max(9, Math.floor(b.length * 0.6))).replace(/[\s}\]]+$/, ''); };
const BROKEN = ['app.json', 'appearance.json', 'bookmarks.json', 'hotkeys.json', 'types.json', 'core-plugins.json', 'community-plugins.json', 'daily-notes.json', 'workspaces.json', 'plugins/p-one/data.json'];

if (phase === 'run') await step('s06-broken-while-running', async (r) => {
  r.trials = {};
  for (const t of TRIALS.filter((t) => BROKEN.includes(t.file))) {
    try {
      await seed(t);
      const o = await trial(t, { text: cut(t.file), wait: 3000 });
      o.parsesAfterAct = (() => { try { JSON.parse(o.fileAfterAct); return true; } catch { return false; } })();
      r.trials[t.file] = o;
    } catch (e) { r.trials[t.file] = { error: String(e) }; }
    save(); console.error('  ' + t.file);
  }
  // workspace.json: cut, wait, then a tab opened.
  const o = {};
  o.fileBefore = await settle('workspace.json', 2500, 10000);
  const bytes = o.fileBefore.slice(0, 60); o.outside = bytes;
  fs.writeFileSync(cfg('workspace.json'), bytes);
  o.rewrittenUnaskedMs = await until(() => read('workspace.json'), bytes, 5000);
  o.notices = await notices();
  await ev(`await app.workspace.getLeaf('tab').openFile(app.vault.getFileByPath('Gamma.md')); return 1;`);
  o.writeMs = await until(() => read('workspace.json'), bytes, 8000);
  const after = await settle('workspace.json', 2500, 10000);
  o.parsesAfter = (() => { try { JSON.parse(after); return true; } catch { return false; } })();
  o.listing = listing();
  r.trials['workspace.json'] = o;
});

const AT_START = ['workspace.json', 'app.json', 'appearance.json', 'bookmarks.json', 'hotkeys.json', 'types.json', 'core-plugins.json', 'community-plugins.json', 'daily-notes.json', 'workspaces.json', 'plugins/p-one/data.json'];
if (phase === 'run') {
  await step('s07-break-and-quit', async (r) => {
    for (const t of TRIALS.filter((t) => AT_START.includes(t.file))) await seed(t);
    await settle('workspace.json', 2500, 10000);
    r.titleAtEnd = await title();
    r.good = Object.fromEntries(AT_START.map((n) => [n, read(n)]));
    await c.quit();
    for (let i = 0; i < 40; i++) { try { if ((await pageTargets()).length === 0) break; } catch { break; } await sleep(250); }
    await sleep(1500);
    r.afterQuit = Object.fromEntries(AT_START.map((n) => [n, read(n) === r.good[n] ? 'as before the quit' : read(n)]));
    r.broken = {};
    for (const n of AT_START) { const b = n === 'workspace.json' ? read(n).slice(0, 60) : cut(n); fs.writeFileSync(cfg(n), b); r.broken[n] = b; }
    r.listing = listing();
  });
  for (const w of watchers) w.close();
  save();
  process.exit(0);
}

if (phase === 'after-restart') {
  const broken = all.run?.steps?.['s07-break-and-quit']?.broken || {};
  await step('s08-broken-at-start', async (r) => {
    r.title = await title();
    r.notices = await notices();
    r.listing = listing();
    r.files = Object.fromEntries(Object.keys(broken).map((n) => [n, read(n) === broken[n] ? 'still the broken bytes' : read(n)]));
    await sleep(4000);
    r.filesAfter4s = Object.fromEntries(Object.keys(broken).map((n) => [n, read(n) === broken[n] ? 'still the broken bytes' : read(n)]));
    r.mem = {};
    for (const t of TRIALS.filter((t) => broken[t.file] !== undefined)) { try { r.mem[t.file] = await ev(memOf(t)); } catch (e) { r.mem[t.file] = String(e); } }
    r.pluginsOn = await ev(`return [app.plugins.isEnabled(), [...app.plugins.enabledPlugins], typeof window.__p_one];`);
    r.acts = {};
    for (const t of TRIALS.filter((t) => broken[t.file] !== undefined)) {
      const o = {};
      try {
        o.before = read(t.file) === broken[t.file] ? 'still the broken bytes' : read(t.file);
        const was = read(t.file); o.inoBefore = ino(t.file);
        o.act = await ev(`const sleep = (ms) => new Promise(r => setTimeout(r, ms)); ${t.act}`);
        o.writeMs = await until(() => read(t.file), was, 5000);
        o.after = await settle(t.file); o.inoAfter = ino(t.file);
        o.notices = await notices();
      } catch (e) { o.error = String(e); }
      r.acts[t.file] = o; save();
    }
    await ev(`await app.workspace.getLeaf('tab').openFile(app.vault.getFileByPath('Delta.md')); return 1;`);
    await sleep(3000);
    r.workspaceAfterTab = read('workspace.json') === broken['workspace.json'] ? 'still the broken bytes' : (read('workspace.json') || '').slice(0, 80);
    r.listingAfter = listing();
    r.titleAtEnd = await title();
  });
  for (const w of watchers) w.close();
  save();
  try { await c.quit(); } catch { /* gone */ }
  process.exit(0);
}
