// A fence a community plugin's code-block processor claims, in Live Preview
// (2026-12-24, for PR #138): is it Mermaid's widget, or something else?
//
// The vault holds a throwaway community plugin, `scoria-probe` (a main.js and
// a manifest.json written by the fixtures phase), with three processors:
//   probe-list   MarkdownRenderer.render of a list holding [[Target]], an
//                external link and the block's own lines (the usual idiom)
//   probe-dom    the same list built with createEl: an `a.internal-link`
//                and an `a.external-link` the plugin made itself
//   probe-throw  throws `new Error('probe failure')`
// and notes with each fence top level, beside a ```mermaid fence, and inside
// a list item, a blockquote and a callout.
//
//   s00  context: version, the plugin loaded, the processors registered
//   s01  Live Preview, caret on line 0: each line of `.cm-content` and every
//        widget (classes, text, the edit button: aria-label, opacity before
//        and on hover), and how often each processor was called
//   s02  caret put inside each fence (`editor.setCursor`): source or widget?
//        Then typing a letter there and leaving: is the block rendered anew?
//   s03  a real click on each widget away from its links: the caret after it,
//        and whether the source came back
//   s04  a real click on the internal link and on the external link in each
//        plugin block: did the active file change, was window.open called,
//        where is the caret
//   s05  the edit button hovered and clicked: where the caret lands
//   s06  the throwing processor: what Live Preview and the reading view draw
//   s07  the nested cases: rendered or source lines
//   s08  Source mode: any widget at all?
//
// Phases: fixtures | run   (node plugin-fences-live.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);

const MAIN_JS = `const { Plugin, MarkdownRenderer } = require('obsidian');
module.exports = class extends Plugin {
  onload() {
    const calls = window.__probeCalls = window.__probeCalls || [];
    this.registerMarkdownCodeBlockProcessor('probe-list', async (source, el, ctx) => {
      calls.push({ lang: 'probe-list', source, sourcePath: ctx.sourcePath, t: Date.now() });
      const md = '- [[Target]]\\n- [Example](https://example.com/)\\n' + source.split('\\n').map((l) => '- ' + l).join('\\n');
      await MarkdownRenderer.render(this.app, md, el, ctx.sourcePath, this);
    });
    this.registerMarkdownCodeBlockProcessor('probe-dom', (source, el, ctx) => {
      calls.push({ lang: 'probe-dom', source, sourcePath: ctx.sourcePath, t: Date.now() });
      const ul = el.createEl('ul', { cls: 'probe-dom' });
      ul.createEl('li').createEl('a', { cls: 'internal-link', text: 'Target', href: 'Target', attr: { 'data-href': 'Target' } });
      ul.createEl('li').createEl('a', { cls: 'external-link', text: 'Example', href: 'https://example.com/', attr: { target: '_blank', rel: 'noopener' } });
      for (const l of source.split('\\n')) ul.createEl('li', { text: l });
    });
    this.registerMarkdownCodeBlockProcessor('probe-throw', (source, el, ctx) => {
      calls.push({ lang: 'probe-throw', source, sourcePath: ctx.sourcePath, t: Date.now() });
      throw new Error('probe failure');
    });
  }
};
`;
const MANIFEST = JSON.stringify({ id: 'scoria-probe', name: 'Scoria probe', version: '0.1.0', minAppVersion: '1.0.0', description: 'Code-block processors for a probe.', author: 'Scoria probe', isDesktopOnly: false }, null, 2) + '\n';

const MERMAID = 'flowchart LR\n    A --> B';
const NOTES = {
  'Top.md': 'Intro line.\n\n```probe-list\nalpha\nbeta\n```\n\nBetween one.\n\n```probe-dom\ngamma\n```\n\nBetween two.\n\n```probe-throw\nboom\n```\n\nBetween three.\n\n```mermaid\n' + MERMAID + '\n```\n\nOutro line.\n',
  'Nested.md': 'Intro.\n\n- item\n\n  ```probe-list\n  in-list\n  ```\n\n- item two\n\n  ```mermaid\n  ' + MERMAID.replaceAll('\n', '\n  ') + '\n  ```\n\nMiddle.\n\n> quoted\n> ```probe-list\n> in-quote\n> ```\n\nMiddle two.\n\n> [!note] A callout\n> ```probe-list\n> in-callout\n> ```\n\nMiddle three.\n\n> ```mermaid\n> ' + MERMAID.replaceAll('\n', '\n> ') + '\n> ```\n\nOutro.\n',
  'Target.md': '# Target\n\nThe link target.\n',
};

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian/plugins/scoria-probe'), { recursive: true });
  fs.writeFileSync(vp('.obsidian/plugins/scoria-probe/main.js'), MAIN_JS);
  fs.writeFileSync(vp('.obsidian/plugins/scoria-probe/manifest.json'), MANIFEST);
  fs.writeFileSync(vp('.obsidian/community-plugins.json'), '[\n  "scoria-probe"\n]');
  fs.writeFileSync(vp('.obsidian/app.json'), JSON.stringify({ livePreview: true }));
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }));
  for (const [n, s] of Object.entries(NOTES)) fs.writeFileSync(vp(n), s);
  process.exit(0);
}
if (phase === 'after-restart') process.exit(0);

const all = (() => { try { return JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { return {}; } })();
all.notes = NOTES; all.mainJs = MAIN_JS;
all.steps = all.steps || {};
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));
const ONLY = process.env.ONLY_STEPS ? process.env.ONLY_STEPS.split(',') : null;
async function step(name, fn) {
  if (ONLY && !ONLY.some((p) => name.startsWith(p))) return;
  try { all.steps[name] = { ok: true, ...(await fn()) }; }
  catch (e) { all.steps[name] = { ok: false, error: String(e && e.stack ? e.stack : e) }; }
  save();
  console.error(`[plugin-fences] ${name}: ${all.steps[name].ok ? 'ok' : 'FAILED ' + all.steps[name].error.split('\n')[0]}`);
}

const c = await connect();
const ev = (s) => c.evaluate(s);
const vault = await c.vaultPath();
if (vault.replace(/\/+$/, '') !== VAULT.replace(/\/+$/, '')) { console.error('wrong vault ' + vault); process.exit(3); }
await c.send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 1000, deviceScaleFactor: 1, mobile: false });
await sleep(1500);

// Community plugins on: the trust modal's "Trust author and enable plugins",
// else the plugin manager directly.
all.enable = await ev(`
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const o = {};
  const m = document.querySelector('.modal.mod-trust-folder');
  o.trustModal = m ? m.textContent.trim().slice(0, 300) : null;
  if (m) { const b = Array.from(m.querySelectorAll('button')).find((b) => /Trust author/i.test(b.textContent)); if (b) { b.click(); o.clicked = b.textContent.trim(); } }
  await sleep(2500);
  if (!app.plugins.plugins['scoria-probe']) {
    o.fallback = true;
    if (!app.plugins.isEnabled()) await app.plugins.setEnable(true);
    await app.plugins.enablePlugin('scoria-probe');
    await sleep(1500);
  }
  o.loaded = Object.keys(app.plugins.plugins);
  return o;`);
save();

await ev(`
window.__p = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  cls: (e) => e ? (typeof e.className === 'string' ? e.className : e.getAttribute('class')) : null,
  r: (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { x: +b.x.toFixed(1), y: +b.y.toFixed(1), w: +b.width.toFixed(1), h: +b.height.toFixed(1) }; },
  async open(file, mode) {
    const leaf = app.workspace.getLeaf(false);
    const f = app.vault.getAbstractFileByPath(file);
    await leaf.openFile(f, { state: { mode: mode === 'reading' ? 'preview' : 'source', source: mode === 'source' } });
    app.workspace.setActiveLeaf(leaf, { focus: true });
    await this.sleep(1200);
    return true;
  },
  view() { return app.workspace.activeLeaf.view; },
  cm() { return this.view().containerEl.querySelector('.cm-content'); },
  lines() { return Array.from(this.cm().children).map((l) => this.cls(l) + ' | ' + (l.textContent || '').slice(0, 70)); },
  widgets() {
    return Array.from(this.cm().querySelectorAll('.cm-embed-block, .cm-preview-code-block')).filter((w) => !w.parentElement.closest('.cm-embed-block, .cm-preview-code-block')).map((w) => {
      const btn = w.querySelector(':scope > .edit-block-button, .edit-block-button');
      const pos = (() => { try { return this.view().editor.cm.posAtDOM(w); } catch (e) { return null; } })();
      return {
        cls: this.cls(w), rect: this.r(w), text: (w.innerText || '').slice(0, 200), html: w.outerHTML.slice(0, 900),
        atLine: pos == null ? null : this.view().editor.offsetToPos(pos).line,
        button: btn ? { cls: this.cls(btn), aria: btn.getAttribute('aria-label'), rect: this.r(btn), opacity: getComputedStyle(btn).opacity, display: getComputedStyle(btn).display } : null,
        links: Array.from(w.querySelectorAll('a')).map((a) => ({ cls: this.cls(a), href: a.getAttribute('href'), dataHref: a.getAttribute('data-href'), text: a.textContent, rect: this.r(a) })),
      };
    });
  },
  cursor() { const e = this.view().editor; return { ...e.getCursor(), file: this.view().file && this.view().file.path, focus: e.hasFocus() }; },
  calls() { return (window.__probeCalls || []).map((c) => c.lang + ':' + JSON.stringify(c.source)); },
  errors: [],
  hookOpen() {
    window.__opened = [];
    if (!window.__openHooked) { window.__openHooked = true; const o = window.open; window.open = (...a) => { window.__opened.push(a.map(String)); return null; }; window.__origOpen = o; }
    try { const sh = require('electron').shell; if (!sh.__hooked) { sh.__hooked = true; sh.openExternal = (u) => { window.__opened.push(['shell.openExternal', String(u)]); return Promise.resolve(); }; } } catch (e) {}
  },
};
// Console errors and notices from here on.
const ce = console.error.bind(console); console.error = (...a) => { __p.errors.push(a.map((x) => x instanceof Error ? x.message : String(x)).join(' ').slice(0, 300)); ce(...a); };
new MutationObserver(() => { for (const n of document.querySelectorAll('.notice')) if (!n.__seen) { n.__seen = true; __p.errors.push('notice: ' + n.textContent); } }).observe(document.body, { childList: true, subtree: true });
return true;`);

const lineOf = (needle) => ev(`return __p.view().editor.getValue().split('\\n').findIndex((l) => l.includes(${JSON.stringify(needle)}));`);
const setCursor = (line, ch = 0) => ev(`const e = __p.view().editor; e.focus(); e.setCursor({ line: ${line}, ch: ${ch} }); await __p.sleep(700); return __p.cursor();`);
const reset = async (file = 'Top.md') => { await ev(`await __p.open(${JSON.stringify(file)}, 'live'); return true;`); await setCursor(0); };
// The widget whose class names one of `langs`, or else holds `text`.
const widgetIndex = async (want) => ev(`return __p.widgets().findIndex((w) => ${want});`);
const want = {
  'probe-list': `/probe-list/.test(w.cls) || /alpha/.test(w.text)`,
  'probe-dom': `/probe-dom/.test(w.cls) || /gamma/.test(w.text)`,
  'probe-throw': `/probe-throw/.test(w.cls) || /boom|probe failure/.test(w.text)`,
  mermaid: `/mermaid/.test(w.cls)`,
};
const FENCE_LINE = { 'probe-list': 'alpha', 'probe-dom': 'gamma', 'probe-throw': 'boom', mermaid: 'A --> B' };

await step('s00', async () => ({
  version: await ev(`return require('electron').ipcRenderer.sendSync('version');`),
  userAgent: await ev('return navigator.userAgent'),
  title: await ev('return document.title'),
  plugin: await ev(`return { loaded: !!app.plugins.plugins['scoria-probe'], enabled: Array.from(app.plugins.enabledPlugins) };`),
}));

await step('s01', async () => {
  await ev(`(window.__probeCalls || []).length = 0; return true;`);
  await reset();
  await sleep(800);
  await c.mouseMove(5, 990); await sleep(500);
  const r = { lines: await ev(`return __p.lines();`), widgets: await ev(`return __p.widgets();`), calls: await ev(`return __p.calls();`), cursor: await ev(`return __p.cursor();`) };
  r.buttonAtRest = await ev(`return Array.from(__p.cm().querySelectorAll('.edit-block-button')).map((b) => getComputedStyle(b).opacity + ' ' + getComputedStyle(b).visibility);`);
  // The button's opacity with the mouse over each widget.
  r.hover = {};
  for (const [k, w] of Object.entries(want)) {
    const i = await widgetIndex(w); if (i < 0) { r.hover[k] = null; continue; }
    const rect = (await ev(`return __p.widgets()[${i}].rect;`));
    await c.mouseMove(rect.x + rect.w / 2, rect.y + Math.min(rect.h / 2, 20)); await sleep(500);
    r.hover[k] = await ev(`const w = __p.widgets()[${i}]; return w.button;`);
    await c.mouseMove(5, 990); await sleep(300);
  }
  return r;
});

await step('s02', async () => {
  const r = {};
  for (const k of Object.keys(want)) {
    await reset();
    const line = await lineOf(FENCE_LINE[k]);
    await ev(`(window.__probeCalls || []).length = 0; return true;`);
    const cur = await setCursor(line);
    r[k] = { line, cursor: cur, lines: await ev(`return __p.lines();`), widgets: (await ev(`return __p.widgets();`)).map((w) => w.cls + ' | ' + w.text.slice(0, 60)) };
    // On the opening fence line too.
    await setCursor(line - 1);
    r[k].onFence = (await ev(`return __p.widgets();`)).map((w) => w.cls + ' | ' + w.text.slice(0, 60));
    if (k === 'probe-list') {
      await setCursor(line, 5);
      await c.typeText('Z'); await sleep(400);
      r[k].callsWhileTyping = await ev(`return __p.calls();`);
      await setCursor(0); await sleep(800);
      r[k].afterLeaving = { widgets: (await ev(`return __p.widgets();`)).map((w) => w.cls + ' | ' + w.text.slice(0, 60)), calls: await ev(`return __p.calls();`) };
      await ev(`const e = __p.view().editor; e.undo(); await __p.sleep(400); return true;`);
    }
  }
  return r;
});

await step('s03', async () => {
  const r = {};
  for (const [k, w] of Object.entries(want)) {
    await reset();
    const i = await widgetIndex(w); if (i < 0) { r[k] = 'no widget'; continue; }
    const wd = await ev(`return __p.widgets()[${i}];`);
    // Away from links and the button: the block's left part, low in it.
    const x = wd.rect.x + 30, y = wd.rect.y + wd.rect.h - 6;
    const hit = await ev(`const e = document.elementFromPoint(${x}, ${y}); return e ? __p.cls(e) + ' <' + e.tagName + '> ' + (e.textContent || '').slice(0, 40) : null;`);
    await c.clickAt(x, y); await sleep(800);
    r[k] = { at: { x, y }, hit, cursor: await ev(`return __p.cursor();`), widgetsAfter: (await ev(`return __p.widgets();`)).map((w) => w.cls.split(' ').slice(-1)[0] + ' | ' + w.text.slice(0, 40)), lines: (await ev(`return __p.lines();`)).slice(0, 26) };
    // Centre of the block too.
    await reset();
    const wd2 = await ev(`return __p.widgets()[${i}];`);
    const cx = wd2.rect.x + wd2.rect.w / 2, cy = wd2.rect.y + wd2.rect.h / 2;
    r[k].centre = { hit: await ev(`const e = document.elementFromPoint(${cx}, ${cy}); return e ? __p.cls(e) + ' <' + e.tagName + '>' : null;`) };
    await c.clickAt(cx, cy); await sleep(800);
    r[k].centre.cursor = await ev(`return __p.cursor();`);
    r[k].centre.widgetCount = (await ev(`return __p.widgets();`)).length;
  }
  return r;
});

await step('s04', async () => {
  const r = {};
  for (const k of ['probe-list', 'probe-dom']) {
    for (const kind of ['internal', 'external']) {
      await reset();
      await ev(`__p.hookOpen(); return true;`);
      const i = await widgetIndex(want[k]);
      const wd = await ev(`return __p.widgets()[${i}];`);
      const link = wd.links.find((l) => kind === 'internal' ? /internal-link/.test(l.cls) : /external-link/.test(l.cls));
      if (!link) { r[`${k}/${kind}`] = { error: 'no link', links: wd.links }; continue; }
      const x = link.rect.x + link.rect.w / 2, y = link.rect.y + link.rect.h / 2;
      const before = await ev(`return { file: __p.view().file.path, leaves: app.workspace.getLeavesOfType('markdown').length };`);
      await c.clickAt(x, y); await sleep(1200);
      const after = await ev(`return { file: __p.view().file && __p.view().file.path, mode: __p.view().getMode ? __p.view().getMode() : null, leaves: app.workspace.getLeavesOfType('markdown').length, opened: window.__opened, cursor: __p.view().editor ? __p.view().editor.getCursor() : null, widgets: __p.view().file.path === 'Top.md' ? __p.widgets().length : null };`);
      r[`${k}/${kind}`] = { link, before, after };
      // Ctrl+click as well (Obsidian's new-tab gesture).
      if (kind === 'internal') {
        await reset(); await ev(`__p.hookOpen(); return true;`);
        await c.clickAt(x, y, { mods: { ctrl: true } }); await sleep(1200);
        r[`${k}/${kind}`].ctrl = await ev(`return { file: __p.view().file && __p.view().file.path, leaves: app.workspace.getLeavesOfType('markdown').length, cursor: __p.view().editor ? __p.view().editor.getCursor() : null };`);
        // Close every leaf but one.
        await ev(`const ls = app.workspace.getLeavesOfType('markdown'); for (const l of ls.slice(1)) l.detach(); await __p.sleep(400); return true;`);
      }
    }
  }
  return r;
});

await step('s05', async () => {
  const r = {};
  for (const [k, w] of Object.entries(want)) {
    await reset();
    const i = await widgetIndex(w); if (i < 0) { r[k] = 'no widget'; continue; }
    const wd = await ev(`return __p.widgets()[${i}];`);
    if (!wd.button) { r[k] = { button: null }; continue; }
    await c.mouseMove(wd.rect.x + 40, wd.rect.y + 10); await sleep(400);
    const b = await ev(`return __p.widgets()[${i}].button;`);
    await c.clickAt(b.rect.x + b.rect.w / 2, b.rect.y + b.rect.h / 2); await sleep(800);
    r[k] = { button: b, cursor: await ev(`return __p.cursor();`), fenceOpenLine: (await lineOf(FENCE_LINE[k])) - 1, widgetsAfter: (await ev(`return __p.widgets();`)).length, selection: await ev(`const e = __p.view().editor; return { from: e.getCursor('from'), to: e.getCursor('to') };`) };
  }
  return r;
});

await step('s06', async () => {
  await reset();
  const i = await widgetIndex(want['probe-throw']);
  const live = i < 0 ? null : await ev(`return __p.widgets()[${i}];`);
  const liveStyle = i < 0 ? null : await ev(`const w = __p.cm().querySelectorAll('.cm-embed-block, .cm-preview-code-block')[${i}]; const e = w.querySelector('pre, code, div') || w; const cs = getComputedStyle(e); return { tag: e.tagName, cls: __p.cls(e), color: cs.color, font: cs.fontFamily };`);
  await ev(`await __p.open('Top.md', 'reading'); return true;`);
  const reading = await ev(`const v = __p.view().containerEl.querySelector('.markdown-reading-view'); const blocks = Array.from(v.querySelectorAll('.markdown-preview-section > div')).map((d) => ({ cls: __p.cls(d), text: (d.innerText || '').slice(0, 200), html: d.outerHTML.slice(0, 700) })); return blocks.filter((b) => /block-language|probe|mermaid|boom|failure/.test(b.html));`);
  const errors = await ev(`return __p.errors;`);
  return { live, liveStyle, reading, errors };
});

await step('s07', async () => {
  await ev(`(window.__probeCalls || []).length = 0; return true;`);
  await ev(`await __p.open('Nested.md', 'live'); return true;`);
  await setCursor(0); await sleep(800);
  const r = { lines: await ev(`return __p.lines();`), widgets: (await ev(`return __p.widgets();`)).map((w) => ({ cls: w.cls, atLine: w.atLine, text: w.text.slice(0, 80), button: !!w.button })), calls: await ev(`return __p.calls();`) };
  // Caret into the callout's fence: does the callout's source come back?
  const l = await lineOf('in-callout');
  await setCursor(l);
  r.caretInCallout = { lines: (await ev(`return __p.lines();`)), widgets: (await ev(`return __p.widgets();`)).map((w) => w.cls + ' | ' + w.text.slice(0, 50)) };
  await ev(`await __p.open('Nested.md', 'reading'); return true;`);
  r.reading = await ev(`const v = __p.view().containerEl.querySelector('.markdown-reading-view'); return Array.from(v.querySelectorAll('.block-language-probe-list, .mermaid, [class*=block-language]')).map((e) => ({ cls: __p.cls(e), in: __p.cls(e.parentElement) + ' / ' + __p.cls(e.parentElement.parentElement), text: (e.innerText || '').slice(0, 60) }));`);
  return r;
});

await step('s08', async () => {
  await ev(`(window.__probeCalls || []).length = 0; return true;`);
  const r = {};
  for (const f of ['Top.md', 'Nested.md']) {
    await ev(`await __p.open(${JSON.stringify(f)}, 'source'); return true;`);
    await setCursor(0); await sleep(600);
    r[f] = { source: await ev(`return __p.view().getState().source;`), widgets: (await ev(`return __p.widgets();`)).length, lines: (await ev(`return __p.lines();`)).slice(0, 12) };
  }
  r.calls = await ev(`return __p.calls();`);
  return r;
});

c.close();
