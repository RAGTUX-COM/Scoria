// What a community plugin's `new Notice(text)` shows (2026-12-25): whether
// the notice says whose it is, and what becomes of a line break, a direction
// override, a control character and a long text. One throwaway plugin written
// by the fixtures, `probe-notice`, posts each text when asked through
// `window.__notice`; a notice of Obsidian's own, of the same words, is read
// beside the plugin's.
//
//   s00  context: the plugin loaded, the version
//   s01  a plain text; the words of a notice of the app's; two lines; a
//        direction override; a bell; 5,000 characters: the notice's text,
//        its markup, its classes and its box
//   s02  the same words from the app itself (`new Notice` from the page, as
//        the app's own code posts one): is anything different
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const ID = 'probe-notice';
const main = `const { Plugin, Notice } = require('obsidian');
module.exports = class extends Plugin {
  onload() { window.__notice = (text) => { new Notice(text, 0); return true; }; }
};
`;
const manifest = JSON.stringify({ id: ID, name: 'Probe Notice', version: '0.1.0', minAppVersion: '1.0.0', description: 'Notices for a probe.', author: 'Scoria probe', isDesktopOnly: false }, null, 2) + '\n';
const files = { 'A.md': 'A\n' };
const config = {
  'app.json': { livePreview: true },
  'community-plugins.json': [ID],
  [`plugins/${ID}/main.js`]: main,
  [`plugins/${ID}/manifest.json`]: manifest,
};

const p = await probe('plugin-notice', { files, config });
const { ev } = p;

const TEXTS = {
  plain: 'Saved 3 notes',
  appWords: 'Unrecognized URI action: probe-nobody',
  twoLines: 'first line\nUnrecognized URI action: second line',
  override: 'abc‮def',
  bell: 'a\u0007b',
  long: 'x'.repeat(5000),
};
/** Posts `text` with `post` (an expression for a function of one string) and reads the notice it made. */
const shown = async (post, text) => {
  await ev(`document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`);
  await ev(`(${post})(${JSON.stringify(text)}); return true;`);
  await sleep(400);
  return ev(`
    const all = Array.from(document.querySelectorAll('.notice'));
    const n = all[all.length - 1];
    if (!n) return { count: 0 };
    const rect0 = n.getBoundingClientRect();
    const shownText = n.textContent;
    return {
      count: all.length,
      classes: n.className,
      containerClasses: n.parentElement ? n.parentElement.className : null,
      html: n.outerHTML.length > 400 ? n.outerHTML.slice(0, 400) + '…' : n.outerHTML,
      textLength: shownText.length,
      textStart: shownText.slice(0, 80),
      codePoints: Array.from(shownText.slice(0, 12)).map((c) => c.codePointAt(0).toString(16)),
      innerTextStart: n.innerText.slice(0, 80),
      whiteSpace: getComputedStyle(n).whiteSpace,
      width: Math.round(rect0.width), height: Math.round(rect0.height),
      childElements: n.children.length,
    };`);
};

await p.step('s00', async () => {
  await p.open('A.md');
  return ev(`return { enabled: Array.from(app.plugins.enabledPlugins), posts: typeof window.__notice, title: document.title, globalNotice: typeof window.Notice };`);
});

await p.step('s01', async (o) => {
  for (const [name, text] of Object.entries(TEXTS)) o[name] = await shown('window.__notice', text);
});

await p.step('s02', async (o) => {
  for (const name of ['plain', 'appWords']) o[name] = await shown('(t) => new Notice(t, 0)', TEXTS[name]);
  await ev(`document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`);
  o.titleAtEnd = await ev(`return document.title;`);
});

await p.end();
