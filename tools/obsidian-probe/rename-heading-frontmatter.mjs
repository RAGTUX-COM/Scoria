// What `editor:rename-heading` does to links in frontmatter (2026-12-24).
// The 2026-11-09 probe (`panes-workspaces-headings.mjs`, SCEN=rh) only had
// links in the body. Here every link form to the heading sits in properties
// too: a quoted wikilink in a text property, single and double quotes, a
// trailing comment, an alias, a nested heading path, a case-different
// heading, an embed, a Markdown link, two links in one value, a block list
// and a flow list, a nested mapping, `aliases` and `tags` as controls; the
// heading's own note carries `[[#Old]]` in its frontmatter. The same linker
// with CRLF endings and with a byte order mark.
//
// Each case is re-seeded through `app.vault.modify`, the caret put on
// `## Old` in Target.md (Live Preview), the command run, the name typed and
// Enter pressed; every note is then read byte for byte from disk, and the
// metadata cache's `frontmatterLinks` before and after. `s03` seeds the
// heading's own note with a comment, single quotes and a flow list, to see
// whether its own block is re-serialised too.
//
// Phases: fixtures | run   (node rename-heading-frontmatter.mjs <phase>)
// ONLY_STEPS=<regex> narrows the run.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const bytes = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch { return null; } };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
const out = { startedAt: new Date().toISOString(), steps: {} };
all[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

const TARGET = [
  '---',
  'self: "[[#Old]]"',
  'selfAlias: "[[#Old|me]]"',
  'selfNamed: "[[Target#Old]]"',
  'selfList:',
  '  - "[[#Old]]"',
  '---',
  '# A',
  '',
  '## Old',
  '',
  'Body [[#Old]].',
  '',
  '## Other',
  '',
  'More.',
  '',
].join('\n');
// The heading's own note with a block that is not in the serializer's form.
const TARGET_ODD = [
  '---',
  '# own comment',
  "self: '[[#Old]]' # trailing",
  'flowSelf: ["[[#Old]]", "[[#Other]]"]',
  'zlast: 1',
  '---',
  '# A',
  '',
  '## Old',
  '',
  'Body [[#Old]].',
  '',
  '## Other',
  '',
].join('\n');
const LINKER_LINES = [
  '---',
  '# leading comment',
  'zfirst: keep order',
  'up: "[[Target#Old]]" # trailing comment',
  "single: '[[Target#Old|alias]]'",
  'nested: "[[Target#A#Old]]"',
  'case: "[[Target#old]]"',
  'other: "[[Target#Other]]"',
  'note: "[[Target]]"',
  'self: "[[#Old]]"',
  'embed: "![[Target#Old]]"',
  'md: "[x](Target.md#Old)"',
  'plain: see [[Target#Old]] here',
  'two: "[[Target#Old]] and [[Target#Old|b]]"',
  'related:',
  '  - "[[Target#Old]]"',
  '  - "[[Target#Old|alias]]"',
  '  - "[[Target#A#Old]]"',
  '  - plain value',
  'flow: ["[[Target#Old]]", "[[Target#Other]]"]',
  'nest:',
  '  deeper: "[[Target#Old]]"',
  'aliases:',
  '  - "[[Target#Old]]"',
  '  - Old',
  'tags:',
  '  - Old',
  'afirst: 1',
  '---',
  'Body [[Target#Old]] and [[Target#A#Old]].',
  '',
];
const LINKER = LINKER_LINES.join('\n');
const SEEDS = {
  'Target.md': TARGET,
  'Linker.md': LINKER,
  'LinkerCRLF.md': LINKER_LINES.join('\r\n'),
  'LinkerBOM.md': '﻿' + LINKER,
  // Only frontmatter links: does a note with no body link get rewritten at all?
  'FmOnly.md': '---\nup: "[[Target#Old]]"\nkeep: x # c\n---\nNo body links.\n',
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  for (const [f, t] of Object.entries(SEEDS)) fs.writeFileSync(vp(f), t);
  fs.writeFileSync(vp('.obsidian/app.json'), JSON.stringify({ alwaysUpdateLinks: true }));
  save(); process.exit(0);
}
if (phase !== 'run') process.exit(0);

const c = await connect();
const ev = (body) => c.evaluate(body);
async function step(name, fn) {
  if (ONLY && !ONLY.test(name)) return;
  const r = {};
  try { await fn(r); out.steps[name] = { ok: true, ...r }; }
  catch (e) { out.steps[name] = { ok: false, error: String(e && e.stack || e), ...r }; }
  save();
  for (let i = 0; i < 3; i++) {
    const n = await ev(`return document.querySelectorAll('.modal-container').length;`);
    if (!n) break;
    await c.pressKey('Escape'); await sleep(200);
  }
}
async function enterWithKeypress() {
  const p = { key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, text: '\r', unmodifiedText: '\r' };
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', ...p });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', ...p });
}
const fmLinks = () => ev(`const o = {}; for (const f of ${JSON.stringify(Object.keys(SEEDS))}) { const m = app.metadataCache.getCache(f); o[f] = m ? { frontmatterLinks: m.frontmatterLinks || null, frontmatterPosition: m.frontmatterPosition || null, links: (m.links || []).map(l => l.original) } : null; } return o;`);

async function seed(over = {}) {
  const seeds = { ...SEEDS, ...over };
  for (const [f, t] of Object.entries(seeds)) {
    await ev(`await app.vault.modify(app.vault.getAbstractFileByPath(${JSON.stringify(f)}), ${JSON.stringify(t)}); return true;`);
  }
  await sleep(1200);
  const same = {}; for (const [f, t] of Object.entries(seeds)) same[f] = bytes(f) === t;
  return same;
}
async function openTarget() {
  return ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath('Target.md'));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState(); st.state = Object.assign({}, st.state, { mode: 'source', source: false });
    await leaf.setViewState(st);
    await new Promise(r => setTimeout(r, 600));
    const e = leaf.view.editor; e.focus();
    const line = e.getValue().split('\\n').indexOf('## Old');
    e.setCursor({ line, ch: 4 });
    await new Promise(r => setTimeout(r, 200));
    return { line, cursor: e.getCursor() };`);
}
async function renameCase(r, name, over) {
  r.seeded = await seed(over);
  r.cacheBefore = await fmLinks();
  r.caret = await openTarget();
  const before = {}; for (const f of Object.keys(SEEDS)) before[f] = bytes(f);
  r.ran = await ev(`return app.commands.executeCommandById('editor:rename-heading');`);
  await sleep(600);
  r.modal = await ev(`const t = document.querySelector('.modal.mod-file-rename textarea'); return t ? { value: t.value, focused: document.activeElement === t } : null;`);
  await c.pressKey('a', { ctrl: true }); await sleep(80);
  await c.typeText(name, 25); await sleep(150);
  await c.pressKey('Enter'); await sleep(400);
  if (await ev(`return !!document.querySelector('.modal.mod-file-rename');`)) { await enterWithKeypress(); r.committedBy = 'keyDown Enter'; }
  else r.committedBy = 'rawKeyDown Enter';
  // Wait out any later frontmatter write as well as the body's.
  const t0 = Date.now(); const firstChange = {};
  while (Date.now() - t0 < 6000) {
    for (const f of Object.keys(SEEDS)) if (!(f in firstChange) && bytes(f) !== before[f]) firstChange[f] = Date.now() - t0;
    await sleep(100);
  }
  r.changedAfterMs = firstChange;
  r.after = {}; for (const f of Object.keys(SEEDS)) r.after[f] = bytes(f);
  r.unchanged = {}; for (const f of Object.keys(SEEDS)) r.unchanged[f] = r.after[f] === before[f];
  r.cacheAfter = await fmLinks();
}

await step('s00-context', async (r) => {
  r.versions = await ev(`return { title: document.title, apiVersion: String(app.apiVersion), ua: navigator.userAgent };`);
  r.alwaysUpdateLinks = await ev(`return app.vault.getConfig('alwaysUpdateLinks');`);
  r.seeds = SEEDS;
});
await step('s01-rename-to-New', (r) => renameCase(r, 'New'));
await step('s02-rename-with-space-and-hash', (r) => renameCase(r, 'Two#Words'));
await step('s03-own-note-odd-block', (r) => renameCase(r, 'New', { 'Target.md': TARGET_ODD }));
c.close && c.close();
process.exit(0);
