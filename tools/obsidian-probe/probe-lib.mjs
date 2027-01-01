// The part the probe scripts of 2026-12-24 share: the phases, the results
// file, the window title read at the start and at the end, and the readers
// each of them needs (the open menus, the focus, the leaves, a note's bytes on
// disk). Not a probe itself.
//
//   const p = await probe('edit-link-tag', { files: {...}, config: {...} });
//   await p.step('s01', async (o) => { ... });   // o is saved even on a throw
//   await p.end();
//
// `ONLY_STEPS=<regex>` picks steps and keeps the other steps' results; `HOLD=1`
// keeps Obsidian up until `<results>.stop` appears.
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

export { sleep };

/** Run in the renderer: readers the steps prepend to their own code. */
export const LIB = `
  const txt = (e) => ((e && e.textContent) || '').replace(/\\s+/g, ' ').trim();
  const lucide = (e) => { const s = e && e.querySelector('svg'); const m = s && String(s.getAttribute('class') || '').match(/lucide-[\\w-]+/); return m ? m[0] : s ? cls(s) : null; };
  const box = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { x: +b.x.toFixed(1), y: +b.y.toFixed(1), w: +b.width.toFixed(1), h: +b.height.toFixed(1) }; };
  const shown = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0; };
  const cls = (e) => e ? String(e.className && e.className.baseVal !== undefined ? e.className.baseVal : e.className || '') : null;
  const menus = () => Array.from(document.querySelectorAll('.menu')).map((m) => Array.from(m.querySelectorAll('.menu-item, .menu-separator')).map((i) => {
    if (i.classList.contains('menu-separator')) return '---';
    const r = { title: txt(i.querySelector('.menu-item-title') || i), icon: lucide(i.querySelector('.menu-item-icon')), section: i.getAttribute('data-section') };
    if (i.classList.contains('is-disabled')) r.disabled = true;
    if (i.querySelector('.mod-submenu') || i.classList.contains('has-submenu')) r.submenu = true;
    return r; }));
  const modals = () => Array.from(document.querySelectorAll('.modal, .prompt, .suggestion-container')).filter(shown).map((m) => ({ cls: cls(m), title: txt(m.querySelector('.modal-title')), text: txt(m).slice(0, 300), inputs: Array.from(m.querySelectorAll('input, textarea, [contenteditable="true"]')).map((i) => i.value ?? txt(i)) }));
  const notices = () => Array.from(document.querySelectorAll('.notice')).map(txt);
  const focus = () => { const a = document.activeElement; if (!a) return null; const l = a.closest('.workspace-leaf-content'); return { tag: a.tagName, cls: cls(a).slice(0, 120), leaf: l && l.getAttribute('data-type'), row: (a.closest('[data-path]') || a.querySelector(':scope > .is-being-renamed') || { getAttribute() { return null; } }).getAttribute('data-path'), text: txt(a).slice(0, 60), selection: String(window.getSelection()).slice(0, 80) }; };
  const leaves = () => { const o = []; const mode = (v) => v.getMode ? (v.getMode() === 'preview' ? 'preview' : (v.getState().source ? 'source' : 'live')) : null; app.workspace.iterateRootLeaves((l) => { o.push({ type: l.view.getViewType(), file: l.view.file ? l.view.file.path : null, mode: mode(l.view), active: l === app.workspace.activeLeaf }); }); return o; };
  const editor = () => app.workspace.activeEditor && app.workspace.activeEditor.editor;
  const caret = () => { const e = editor(); return e ? { from: e.getCursor('from'), to: e.getCursor('to'), selection: e.getSelection() } : null; };
`;

export async function probe(name, { files = {}, config = {}, title = name } = {}) {
  const phase = process.argv[2];
  const VAULT = process.env.VAULT;
  const RESULTS = process.env.RESULTS;
  if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
  const vp = (rel) => path.join(VAULT, rel);
  const write = (rel, text) => { fs.mkdirSync(path.dirname(vp(rel)), { recursive: true }); fs.writeFileSync(vp(rel), text); };
  const read = (rel) => { try { return fs.readFileSync(vp(rel), 'utf8'); } catch { return null; } };
  /** Every file of the vault (not `.obsidian`), with its text. */
  const tree = (dir = '') => fs.readdirSync(vp(dir || '.'), { withFileTypes: true }).filter((e) => e.name !== '.obsidian').sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((e) => { const rel = dir ? `${dir}/${e.name}` : e.name; return e.isDirectory() ? [[rel + '/', null], ...Object.entries(tree(rel))] : [[rel, read(rel)]]; })
    .reduce((o, [k, v]) => { o[k] = v; return o; }, {});

  if (phase === 'fixtures') {
    for (const [rel, text] of Object.entries(files)) write(rel, text);
    for (const [rel, value] of Object.entries(config)) write(`.obsidian/${rel}`, typeof value === 'string' ? value : JSON.stringify(value, null, 2));
    process.exit(0);
  }
  if (phase !== 'run') process.exit(0);

  const ONLY = process.env.ONLY_STEPS ? new RegExp(process.env.ONLY_STEPS) : null;
  let out = {};
  if (ONLY) { try { out = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch { /* a first run */ } }
  Object.assign(out, { probe: title, startedAt: new Date().toISOString(), steps: out.steps || {} });
  const save = () => fs.writeFileSync(RESULTS, JSON.stringify(out, null, 1) + '\n');

  const c = await connect();
  const vault = (await c.vaultPath()).replace(/\/+$/, '');
  if (vault !== VAULT.replace(/\/+$/, '')) { console.error('wrong vault: ' + vault); process.exit(3); }
  const ev = (js) => c.evaluate(LIB + js);
  await c.send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 950, deviceScaleFactor: 1, mobile: false });
  await sleep(1200);
  // The trust modal of a vault with a community plugin list; a plain vault has none.
  out.trust = await ev(`const m = document.querySelector('.modal.mod-trust-folder'); if (!m) return null; const b = Array.from(m.querySelectorAll('button')).find((x) => /Trust author/i.test(x.textContent)); b.click(); return txt(b);`);
  if (out.trust) await sleep(2500);
  // Whatever else stands open at a first launch (Settings after the trust modal) goes.
  await ev(`if (app.setting && app.setting.close) app.setting.close(); return true;`);
  const context = () => ev(`return { title: document.title, installer: (navigator.userAgent.match(/obsidian\\/[\\d.]+/i) || [null])[0], platform: process.platform };`);
  out.windowAtStart = await context();
  save();

  const step = async (id, fn) => {
    if (ONLY && !ONLY.test(id)) return;
    const o = {}; const t = Date.now();
    try { const v = await fn(o); out.steps[id] = { ok: true, ...o, ...(v && typeof v === 'object' ? v : {}) }; }
    catch (e) { out.steps[id] = { ok: false, error: String((e && e.stack) || e), ...o }; }
    out.steps[id].ms = Date.now() - t;
    save();
    console.error(`[${name}] ${id}: ${out.steps[id].ok ? 'ok' : 'FAILED ' + out.steps[id].error.split('\n')[0]}`);
  };

  /** Close menus and modals, keep one root tab, and open `file` in it as `mode`: live, source or preview. */
  const open = async (file, mode = 'live') => {
    for (let i = 0; i < 3 && await ev(`return !!document.querySelector('.menu, .modal-container, .prompt');`); i++) { await c.pressKey('Escape'); await sleep(200); }
    await ev(`
      const ls = []; app.workspace.iterateRootLeaves((l) => { ls.push(l); });
      for (const l of ls.slice(1)) l.detach();
      const f = app.vault.getAbstractFileByPath(${JSON.stringify(file)}); if (!f) throw new Error('no ' + ${JSON.stringify(file)});
      await ls[0].setViewState({ type: 'markdown', active: true, state: { file: f.path, mode: ${JSON.stringify(mode === 'preview' ? 'preview' : 'source')}, source: ${mode === 'source'} } });
      app.workspace.setActiveLeaf(ls[0], { focus: true });
      return true;`);
    await sleep(600);
  };
  /** The note's text put back through the vault (so an open editor follows), and the disk waited for. */
  const reseed = async (rel, text) => {
    await ev(`const f = app.vault.getAbstractFileByPath(${JSON.stringify(rel)}); if (f) await app.vault.modify(f, ${JSON.stringify(text)}); else await app.vault.create(${JSON.stringify(rel)}, ${JSON.stringify(text)}); return true;`);
    await sleep(300);
  };
  /** Viewport point of the editor's `line`:`ch` (its middle height). */
  const point = (line, ch) => ev(`const e = editor(); const r = e.cm.coordsAtPos(e.posToOffset({ line: ${line}, ch: ${ch} })); return r && { x: r.left + 1, y: (r.top + r.bottom) / 2 };`);
  /** Click the topmost menu's row whose title is `label`; false when it has none. */
  const pickMenu = async (label) => {
    const r = await ev(`const i = Array.from(document.querySelectorAll('.menu .menu-item')).reverse().find((x) => txt(x.querySelector('.menu-item-title') || x) === ${JSON.stringify(label)}); return i && box(i);`);
    if (!r) return false;
    await c.clickAt(r.x + r.w / 2, r.y + r.h / 2);
    await sleep(500);
    return true;
  };
  const shot = async (file) => { const s = await c.send('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(file, Buffer.from(s.data, 'base64')); };
  const end = async () => {
    if (process.env.HOLD) { console.error(`holding; touch ${RESULTS}.stop to end`); while (!fs.existsSync(RESULTS + '.stop')) await sleep(500); fs.unlinkSync(RESULTS + '.stop'); }
    out.windowAtEnd = await context(); out.finishedAt = new Date().toISOString(); save(); c.close(); process.exit(0);
  };
  return { c, ev, out, save, step, open, reseed, point, pickMenu, shot, end, read, write, tree, vp };
}
