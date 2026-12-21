// Where the flair's word ends in an info string. The CodeMirror 5 run showed
// `asn.1`, `vb.net` and `peg.js` read `asn`, `vb`, `peg`, and `closure template` reads
// `closure`: the flair names the info string's first token. This tries the
// characters that could end it, and the info strings code fences carry in
// the wild (`js {1,3}`, `rust,ignore`, `python title=a.py`).
//
// Phases: fixtures | run   (node flair-tokens.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect } from './cdp.mjs';

const WORDS = ['js{1}', 'js,x', 'js:a', 'js=1', 'js(x)', 'js[x]', 'js-x', 'js_x', 'js/x', 'js;x',
  'js+x', 'js#x', 'js@x', 'js!x', 'js"x', 'js.x', 'js x', 'js\tx', 'JS x', 'python title=a.py',
  'js {1,3}', 'rust,ignore', 'c++ x', 'c# x', 'f#', 'c.x', 'x.js', 'a b', ' js', 'js  ',
  'js\'x', 'js<x', 'js>x', 'js|x', 'js&x', 'js*x', 'js?x', 'js~x', 'js$x', 'js%x', 'js^x', 'js\\x', 'jsé',
  'js中', 'é', 'js1', '1js',
  // Backslash escapes and entities, which CommonMark reads out of an info string.
  'c\\+\\+', 'c&#43;&#43;', 'c&plus;&plus;', '&#106;s', 'j\\s', 'js\\\\', '&amp;js'];

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.flairTokens = all.flairTokens || {}; all.flairTokens[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Words.md'), 'Top.\n\n' + WORDS.map((w) => '```' + w + '\nbody\n```\n').join('\n'));
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  save(); process.exit(0);
}

const c = await connect();
const flairs = await c.evaluate(`
  const leaf = app.workspace.getLeaf(false);
  await leaf.openFile(app.vault.getAbstractFileByPath('Words.md'));
  app.workspace.setActiveLeaf(leaf, { focus: true });
  const st = leaf.getViewState();
  st.state = Object.assign({}, st.state, { mode: 'source', source: false });
  await leaf.setViewState(st);
  const e = leaf.view.editor; e.focus(); e.setCursor({ line: 0, ch: 0 });
  await new Promise(r => setTimeout(r, 900));
  const seen = new Map();
  const sc = leaf.view.containerEl.querySelector('.cm-scroller');
  for (let y = 0; y <= sc.scrollHeight; y += 150) {
    sc.scrollTop = y; await new Promise(r => setTimeout(r, 120));
    for (const f of sc.querySelectorAll('.code-block-flair')) {
      const pos = leaf.view.editor.cm.posAtDOM(f.closest('.cm-line'));
      seen.set(pos, f.textContent);
    }
  }
  const text = e.getValue();
  return [...seen.entries()].sort((a, b) => a[0] - b[0]).map(([pos, t]) => {
    const l = text.slice(pos, text.indexOf('\\n', pos)); return [l.replace(/^\`\`\`/, ''), t];
  });`);
out.steps.flairs = { ok: true, flairs: Object.fromEntries(flairs), count: flairs.length, expected: WORDS.length };
save(); process.exit(0);
