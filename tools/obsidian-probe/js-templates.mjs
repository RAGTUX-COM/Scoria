// Whether Obsidian highlights the body of a tagged template literal in the
// language its tag names (Prism's `js-templates` component), on the Obsidian
// of the day.
//
//   title      the window title, which carries the version, at the start and
//              again at the end, so an update in the middle of the run shows
//   highlight  per `tools/prism-port/samples/<name>.<variant>.txt`, the
//              reading view's `code` element for a block fenced with <name>:
//              its class, its text, its token classes and its full
//              `innerHTML`. The `templates` variants hold tagged templates in
//              javascript, js, typescript, ts, jsx and tsx, and in the ported
//              languages holding a copy of JavaScript's grammar (n4js,
//              mongodb, parser, wiki) or JavaScript itself (markup's
//              `<script>`); `graphql.description` holds Markdown in a
//              description, which tells whether GraphQL loaded after
//              Markdown. The samples are the ones `tools/prism-port/port.js`
//              renders with Prism, so the HTML compares byte for byte with
//              Prism's corpus.
//   embedded   per block, the `language-*` tokens inside a `template-string`
//              (what the hook makes) and the `embedded-code` tokens left
//              (what the grammar alone makes), counted
//
// Phases: fixtures | run   (node js-templates.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { connect, sleep } from './cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..', '..');
const sampleDir = path.join(repo, 'tools/prism-port/samples');
const SAMPLES = fs.readdirSync(sampleDir).filter((f) => /^[^.]+\.[^.]+\.txt$/.test(f)).sort();

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.jsTemplates = all.jsTemplates || {}; all.jsTemplates[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.mkdirSync(vp('Each'), { recursive: true });
  const samples = {};
  for (const file of SAMPLES) {
    const key = file.replace(/\.txt$/, '');
    const name = key.split('.')[0];
    const source = fs.readFileSync(path.join(sampleDir, file), 'utf8').replace(/\r\n/g, '\n');
    samples[key] = { name, source };
    // Four backticks: the samples hold single ones. The body ends at the
    // fence, and its last newline is the one before it.
    fs.writeFileSync(vp('Each/' + key + '.md'), '````' + name + '\n' + source.replace(/\n$/, '') + '\n````\n');
  }
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  out.steps.fixtures = { samples };
  save(); process.exit(0);
}

const c = await connect();
const title = () => c.evaluate('return document.title;');
out.steps.titleAtStart = await title();
out.steps.version = await c.evaluate(`
  let app_ = null; try { app_ = require('electron').ipcRenderer.sendSync('version'); } catch {}
  return { app: app_, ua: navigator.userAgent };`);
save();

const highlight = {};
for (const file of SAMPLES) {
  const key = file.replace(/\.txt$/, '');
  await c.evaluate(`
    const f = app.vault.getAbstractFileByPath(${JSON.stringify('Each/' + key + '.md')});
    const leaves = app.workspace.getLeavesOfType('markdown');
    for (const extra of leaves.slice(1)) extra.detach();
    const leaf = leaves[0] || app.workspace.getLeaf(true);
    await leaf.openFile(f, { state: { mode: 'preview' } });
    app.workspace.setActiveLeaf(leaf, { focus: true });
    return true;`);
  await sleep(1200);
  highlight[key] = await c.evaluate(`
    const codes = [...document.querySelectorAll('.markdown-reading-view pre > code')];
    return codes.map((code) => ({
      codeClass: code.className,
      text: code.textContent,
      tokenCount: code.querySelectorAll('span.token').length,
      tokenTypes: [...new Set([...code.querySelectorAll('span.token')].map((s) => s.className))].sort(),
      embedded: {
        languageTokens: [...code.querySelectorAll('.token.template-string > .token[class*="language-"]')]
          .map((s) => s.className),
        embeddedCodeLeft: [...code.querySelectorAll('.token.embedded-code')].map((s) => s.className),
      },
      html: code.innerHTML,
    }));`);
  save();
}
out.steps.highlight = highlight;
out.steps.titleAtEnd = await title();
save(); c.close(); process.exit(0);
