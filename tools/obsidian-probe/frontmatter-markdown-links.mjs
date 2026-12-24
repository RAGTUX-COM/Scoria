// What the metadata cache makes of Markdown links in properties (2026-12-24).
// The heading-rename probe (`rename-heading-frontmatter.mjs`) saw
// `md: "[x](Target.md#Old)"` among `frontmatterLinks` and rewritten. Here
// every shape a Markdown link can take in a property value: a bare file, a
// heading, an angle-bracket destination with spaces, `%20`, a URL, a missing
// file, no extension, a folder, an empty text, a title, formatted text, text
// around it, two in one value, a wikilink beside it, an embed, padding inside
// the quotes; in a block list, a flow list, a nested mapping, `aliases`,
// `tags` and `cssclasses`; unquoted (one note each, since some are not YAML).
// Wikilink controls beside them: alone, inside longer text, an embed.
//
// Read for each note: `frontmatterLinks` (key, link, original, displayText),
// `links`, `resolvedLinks` and `unresolvedLinks`; `getBacklinksForFile` and
// the Backlinks pane's linked mentions for each target; the Outgoing links
// pane on Probe.md; the graph's nodes and edges; then Rename this heading on
// `## Old` and three file renames (one into a folder), every note's bytes
// read from disk after each.
//
// Phases: fixtures | run   (node frontmatter-markdown-links.mjs <phase>)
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

const PROBE_LINES = [
  '---',
  '# a comment',
  'md: "[x](Target.md)"',
  'mdHead: "[x](Target.md#H)"',
  'mdAngle: "[x](<Target with space.md>)"',
  'mdPct: "[x](Target%20with%20space.md)"',
  'mdUrl: "[x](https://example.com)"',
  'mdMissing: "[x](Missing.md)"',
  'mdNoExt: "[x](Other)"',
  'mdFolder: "[x](Sub/Deep.md)"',
  'mdEmpty: "[](Other.md)"',
  "mdTitle: '[x](Other.md \"a title\")'",
  'mdFormatted: "[**b** c](Other.md)"',
  'mdSelf: "[x](#Local)"',
  'mdAround: "see [x](Other.md) here"',
  'mdTwo: "[a](Other.md) [b](Sub/Deep.md)"',
  'mdWithWiki: "[[Other]] [x](Other.md)"',
  'mdEmbed: "![x](Other.md)"',
  'mdPadded: "  [x](Other.md)  "',
  'mdBareSpace: "[x](Target with space.md)"',
  "mdSingle: '[s](Target.md#H)' # trailing",
  'mdList:',
  '  - "[x](Target.md)"',
  '  - "[y](Other.md#H)"',
  '  - plain',
  'mdFlow: ["[x](Target.md)", "[y](Missing2.md)"]',
  'mdNest:',
  '  deeper: "[x](Target.md#H)"',
  'aliases:',
  '  - "[x](Target.md)"',
  'tags:',
  '  - "[x](Target.md)"',
  'cssclasses:',
  '  - "[x](Target.md)"',
  'wl: "[[Other]]"',
  'wlAround: "see [[Other]] here"',
  'wlEmbed: "![[Other]]"',
  '---',
  '# Probe',
  '',
  '## Local',
  '',
  'No body links.',
  '',
];
const PROBE = PROBE_LINES.join('\n');
const SMALL_LINES = [
  '---',
  'md: "[x](Target.md)"',
  "mdSingle: '[x](Target.md#H)' # c",
  'mdAngle: "[x](<Target with space.md>)"',
  'mdPct: "[x](Target%20with%20space.md)"',
  'mdOther: "[x](Other.md)"',
  'list:',
  '  - "[x](Other.md#H)"',
  'flow: ["[x](Target.md)"]',
  '---',
  'Body.',
  '',
];
// Narrower shapes, to pin the rule down: each also written as a paragraph of
// ShapesBody.md, so the body's parse of the same text sits beside it.
const SHAPES = [
  '[x](A B)', '[x](A "t")', "[x](A 't')", '[x](A (t))', '[x](A t)', '[x](A) t)', '[x](A)b)',
  '[x](A)(B)', '[x](<A B> "t")', '[x](A  "t")', '[x]( A)', '[x](A )', '[x]()', '[x](<>)',
  '[x](A(b).md)', '[x](A\\)b)', '[a]b](A)', '[a\\]b](A)', '[x] (A)', '[[x]](A)', '[x](A#h|y)',
  '[x](A.md#^blk)', '[x](./A.md)', '[x](../A.md)', '[x](/A.md)', '[x](file:///A)',
  '[x](obsidian://open?file=A)', '[x](mailto:a@b.c)', '[x](www.x.com)', '[x](A.png)', '[x](A.MD)',
  '[x](A%zz)', '[x](<A>)', '[x](<A>b)', '[x](A>)', '[x](A]b)', '[`c`](A)', '[x](A#H#I)',
  '[x](A "t" )', '[x](A\t"t")', '[x]\n(A)', '[x](A\nB)', '[x](A) ', ' [x](A)', '[x](A%20B "t")',
];
const SEEDS = {
  'Target.md': '# Target\n\n## H\n\n## Old\n\nText.\n',
  'Target with space.md': '# Spaced\n',
  'Other.md': '# Other\n\n## H\n',
  'Sub/Deep.md': '# Deep\n',
  'Probe.md': PROBE,
  'Small.md': SMALL_LINES.join('\n'),
  'SmallCRLF.md': SMALL_LINES.join('\r\n'),
  'SmallBOM.md': '﻿' + SMALL_LINES.join('\n'),
  'OnlyMd.md': '---\nup: "[x](Target.md#Old)"\n---\nNo body links.\n',
  'OnlyMdFile.md': '---\nup: "[x](Target.md)"\n---\nNo body links.\n',
  'BodyMd.md': 'Body [x](Target.md) and [y](Target.md#Old).\n',
  'U1.md': '---\nup: [x](Target.md)\n---\n',
  'U2.md': '---\nup: see [x](Target.md) here\n---\n',
  'U3.md': '---\nup:\n  - [x](Target.md)\n---\n',
  'U4.md': '---\nup: >-\n  [x](Target.md)\n---\n',
  'U5.md': '---\nup: x [x](Target.md)\n---\n',
  'Shapes.md': '---\n' + SHAPES.map((t, i) => `s${String(i).padStart(2, '0')}: ${JSON.stringify(t)}`).join('\n') + '\n---\n',
  'ShapesBody.md': SHAPES.map((t, i) => `s${String(i).padStart(2, '0')} ${t}`).join('\n\n') + '\n',
  'A.md': '# A\n\n## h\n',
  'A B.md': '# AB\n',
};
const FILES = Object.keys(SEEDS);

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.mkdirSync(vp('Sub'), { recursive: true });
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
const cacheOf = (files) => ev(`
  const o = {};
  for (const f of app.vault.getMarkdownFiles().map(f => f.path).sort()) {
    const m = app.metadataCache.getCache(f);
    o[f] = m ? { frontmatter: m.frontmatter || null, frontmatterLinks: m.frontmatterLinks || null,
      links: (m.links || []).map(l => ({ link: l.link, original: l.original, displayText: l.displayText })),
      embeds: (m.embeds || []).map(l => l.original),
      resolved: app.metadataCache.resolvedLinks[f] || null, unresolved: app.metadataCache.unresolvedLinks[f] || null } : null;
  }
  return o;`);
const allBytes = () => { const o = {}; for (const f of fs.readdirSync(VAULT, { recursive: true })) { if (String(f).endsWith('.md')) o[f] = bytes(String(f)); } return o; };

await step('s00-context', async (r) => {
  r.versions = await ev(`return { title: document.title, apiVersion: String(app.apiVersion), ua: navigator.userAgent };`);
  r.config = await ev(`return { alwaysUpdateLinks: app.vault.getConfig('alwaysUpdateLinks'), useMarkdownLinks: app.vault.getConfig('useMarkdownLinks'), newLinkFormat: app.vault.getConfig('newLinkFormat') };`);
  r.seeds = SEEDS;
});

await step('s01-cache', async (r) => {
  await sleep(1500);
  r.cache = await cacheOf();
});

await step('s02-backlinks', async (r) => {
  r.api = await ev(`
    const o = {};
    for (const t of ['Target.md', 'Target with space.md', 'Other.md', 'Sub/Deep.md']) {
      const f = app.vault.getAbstractFileByPath(t);
      const b = app.metadataCache.getBacklinksForFile(f);
      const d = {}; for (const k of b.keys()) d[k] = b.get(k).map(x => ({ key: x.key, link: x.link, original: x.original, position: x.position || null }));
      o[t] = d;
    }
    return o;`);
  r.pane = {};
  for (const t of ['Target.md', 'Target with space.md', 'Other.md', 'Sub/Deep.md']) {
    await ev(`
      const leaf = app.workspace.getLeaf(false);
      await leaf.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(t)}));
      app.workspace.setActiveLeaf(leaf, { focus: true });
      app.workspace.rightSplit.expand();
      if (!app.workspace.getLeavesOfType('backlink').length) await app.commands.executeCommandById('backlink:open');
      const bl = app.workspace.getLeavesOfType('backlink')[0]; app.workspace.revealLeaf(bl);
      return true;`);
    await sleep(1500);
    r.pane[t] = await ev(`
      const pane = app.workspace.getLeavesOfType('backlink')[0].view.containerEl;
      const sections = Array.from(pane.querySelectorAll('.backlink-pane > .tree-item-self, .backlink-pane .tree-item.search-result, .backlink-pane .search-result-container')).length;
      const files = Array.from(pane.querySelectorAll('.search-result')).map(s => ({
        file: (s.querySelector('.tree-item-inner') || s).textContent.trim(),
        matches: Array.from(s.querySelectorAll('.search-result-file-match')).map(m => m.textContent.trim()),
        unlinked: !!s.closest('.backlink-pane') && /Unlinked/.test((s.closest('.search-result-container') && s.closest('.search-result-container').previousElementSibling || {}).textContent || '') }));
      return { text: pane.innerText.slice(0, 4000), files, sections };`);
  }
});

await step('s03-outgoing', async (r) => {
  await ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath('Probe.md'));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    app.workspace.rightSplit.expand();
    if (!app.workspace.getLeavesOfType('outgoing-link').length) await app.commands.executeCommandById('outgoing-links:open');
    const l = app.workspace.getLeavesOfType('outgoing-link')[0]; app.workspace.revealLeaf(l);
    return true;`);
  await sleep(1500);
  r.pane = await ev(`
    const pane = app.workspace.getLeavesOfType('outgoing-link')[0].view.containerEl;
    const rows = Array.from(pane.querySelectorAll('.tree-item-self')).map(x => ({ cls: x.className, text: x.textContent.trim() }));
    return { text: pane.innerText.slice(0, 4000), rows };`);
  for (const f of ['OnlyMd.md', 'U2.md']) {
    await ev(`const leaf = app.workspace.getLeaf(false); await leaf.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(f)})); app.workspace.setActiveLeaf(leaf, { focus: true }); return true;`);
    await sleep(1200);
    r[f] = await ev(`return app.workspace.getLeavesOfType('outgoing-link')[0].view.containerEl.innerText.slice(0, 2000);`);
  }
});

await step('s04-graph', async (r) => {
  await ev(`await app.commands.executeCommandById('graph:open'); return true;`);
  await sleep(4000);
  r.graph = await ev(`
    const l = app.workspace.getLeavesOfType('graph')[0];
    const R = l && l.view.renderer;
    if (!R) return null;
    return { nodes: R.nodes.map(n => ({ id: n.id, type: n.type || null })).sort((a, b) => a.id.localeCompare(b.id)),
      links: R.links.map(x => [x.source.id, x.target.id]).sort((a, b) => (a[0] + a[1]).localeCompare(b[0] + b[1])) };`);
  await ev(`for (const l of app.workspace.getLeavesOfType('graph')) l.detach(); return true;`);
});

async function enterWithKeypress() {
  const p = { key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, text: '\r', unmodifiedText: '\r' };
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', ...p });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', ...p });
}
async function settle(before, ms = 5000) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { await sleep(200); }
  const after = allBytes(); const changed = {};
  for (const [f, t] of Object.entries(after)) if (before[f] !== t) changed[f] = t;
  for (const f of Object.keys(before)) if (!(f in after)) changed[f] = null;
  return changed;
}

await step('s05-rename-heading', async (r) => {
  const before = allBytes();
  r.caret = await ev(`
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
  r.ran = await ev(`return app.commands.executeCommandById('editor:rename-heading');`);
  await sleep(600);
  r.modal = await ev(`const t = document.querySelector('.modal.mod-file-rename textarea'); return t ? { value: t.value } : null;`);
  await c.pressKey('a', { ctrl: true }); await sleep(80);
  await c.typeText('New', 25); await sleep(150);
  await c.pressKey('Enter'); await sleep(400);
  if (await ev(`return !!document.querySelector('.modal.mod-file-rename');`)) { await enterWithKeypress(); r.committedBy = 'keyDown Enter'; }
  r.changed = await settle(before);
});

async function fileRename(r, from, to) {
  const before = allBytes();
  r.ran = await ev(`await app.fileManager.renameFile(app.vault.getAbstractFileByPath(${JSON.stringify(from)}), ${JSON.stringify(to)}); return true;`);
  r.changed = await settle(before);
  r.cache = await cacheOf();
}
await step('s06-rename-Target', (r) => fileRename(r, 'Target.md', 'Renamed.md'));
await step('s07-rename-spaced', (r) => fileRename(r, 'Target with space.md', 'Spaced again.md'));
await step('s08-move-Other', (r) => fileRename(r, 'Other.md', 'Sub/Other moved.md'));
await step('s09-final-bytes', async (r) => { r.bytes = allBytes(); });
// On 1.15.1 Shapes.md has no cache at all (`getCache` null) where 1.16.2
// indexes it: each shape alone in a note of its own, after everything above,
// says which one does that. The same text in the body, as a control.
await step('s11-shapes-each', async (r) => {
  await ev(`
    if (!app.vault.getAbstractFileByPath('Each')) await app.vault.createFolder('Each');
    const S = ${JSON.stringify(SHAPES)};
    for (let i = 0; i < S.length; i++) {
      const n = String(i).padStart(2, '0');
      await app.vault.create('Each/s' + n + '.md', '---\\nv: ' + JSON.stringify(S[i]) + '\\n---\\n');
      await app.vault.create('Each/b' + n + '.md', S[i] + '\\n');
    }
    // \`[x]()\` beside a body, headings, a tag and other properties; in a list,
    // inside longer text, with an empty text; and \`[x](<>)\` with a title.
    const X = {
      'Each/whole.md': '---\\nv: "[x]()"\\nother: "[[A]]"\\ntags: [t1]\\n---\\n# H\\n\\nBody [[A]] [y](A.md) #t2\\n',
      'Each/list.md': '---\\nv:\\n  - "[x]()"\\n---\\nBody [[A]]\\n',
      'Each/around.md': '---\\nv: "see [x]() here"\\n---\\nBody [[A]]\\n',
      'Each/emptytext.md': '---\\nv: "[]()"\\n---\\nBody [[A]]\\n',
      'Each/angletitle.md': '---\\nv: \\'[x](<> "t")\\'\\n---\\nBody [[A]]\\n',
    };
    for (const [f, t] of Object.entries(X)) await app.vault.create(f, t);
    return true;`);
  await sleep(4000);
  r.extra = await ev(`
    const o = {};
    for (const f of ['Each/whole.md', 'Each/list.md', 'Each/around.md', 'Each/emptytext.md', 'Each/angletitle.md', 'Each/s12.md', 'Each/s13.md']) {
      const m = app.metadataCache.getCache(f);
      o[f] = { cached: !!m, cache: m ? { frontmatter: m.frontmatter || null, frontmatterLinks: m.frontmatterLinks || null,
          links: (m.links || []).map(l => l.original), headings: (m.headings || []).map(h => h.heading), tags: (m.tags || []).map(t => t.tag) } : null,
        resolved: app.metadataCache.resolvedLinks[f] || null, unresolved: app.metadataCache.unresolvedLinks[f] || null };
    }
    const bl = (p) => Array.from(app.metadataCache.getBacklinksForFile(app.vault.getAbstractFileByPath(p)).keys());
    o.backlinksOfA = bl('A.md').filter(k => k.startsWith('Each/') && !/^Each\\/[sb]\\d/.test(k)).sort();
    o.backlinksOfS13 = bl('Each/s13.md');
    return o;`);
  r.each = await ev(`
    const S = ${JSON.stringify(SHAPES)}; const o = {};
    for (let i = 0; i < S.length; i++) {
      const n = String(i).padStart(2, '0');
      const m = app.metadataCache.getCache('Each/s' + n + '.md');
      const b = app.metadataCache.getCache('Each/b' + n + '.md');
      o['s' + n] = { text: S[i], cached: !!m, frontmatter: m ? m.frontmatter || null : null,
        frontmatterLinks: m ? m.frontmatterLinks || null : null,
        body: b ? (b.links || []).map(l => ({ link: l.link, original: l.original, displayText: l.displayText })) : null };
    }
    return o;`);
  r.shapesNote = await ev(`return !!app.metadataCache.getCache('Shapes.md');`);
});
// The version again at the end: a fresh data folder without `updateDisabled`
// moved itself to 1.16.2 during the first run, so both ends are recorded.
await step('s10-context-end', async (r) => {
  r.versions = await ev(`return { title: document.title, apiVersion: String(app.apiVersion), ua: navigator.userAgent };`);
});
c.close && c.close();
process.exit(0);
