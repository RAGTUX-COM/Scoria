// Review of Scoria PR #110: two things about Live Preview's hidden fence
// lines that needed Obsidian. (1) A fence inside a footnote definition: does
// it hide its fence lines and carry a flair? (2) Caret Down into a hidden
// opening fence: where does the caret land, against the goal column?
//
// Phases: fixtures | run   (node fence-hide.mjs <phase>)
import fs from 'node:fs';
import path from 'node:path';
import { connect, sleep } from './cdp.mjs';

const phase = process.argv[2];
const VAULT = process.env.VAULT;
const RESULTS = process.env.RESULTS;
if (!VAULT || !RESULTS) { console.error('VAULT and RESULTS env vars are required'); process.exit(2); }
const vp = (rel) => path.join(VAULT, rel);
const out = { startedAt: new Date().toISOString(), steps: {} };
let all = {}; try { all = JSON.parse(fs.readFileSync(RESULTS, 'utf8')); } catch {}
all.fenceHide = all.fenceHide || {}; all.fenceHide[phase] = out;
const save = () => fs.writeFileSync(RESULTS, JSON.stringify(all, null, 1));

if (phase === 'fixtures') {
  fs.mkdirSync(vp('.obsidian'), { recursive: true });
  fs.writeFileSync(vp('Footnote.md'),
    'Top line of text.[^1]\n\nPlain para.\n\n```js\nplain();\n```\n\nEnd para.\n\n' +
    '[^1]: A footnote.\n\n    ```js\n    in_footnote();\n    ```\n\n    After in footnote.\n');
  fs.writeFileSync(vp('Down.md'),
    'A long first line of prose here\n```js\nlet x = 1;\n```\nafter\n');
  fs.writeFileSync(vp('Down Short.md'), 'ab\n```js\nlet x = 1;\n```\nafter\n');
  fs.writeFileSync(vp('.obsidian/app.json'), '{}');
  fs.writeFileSync(vp('.obsidian/core-plugins.json'), JSON.stringify({ 'file-explorer': true }, null, 2));
  }

const c = await connect();
const ev = (b) => c.evaluate(b);
async function open(file) {
  return ev(`
    const leaf = app.workspace.getLeaf(false);
    await leaf.openFile(app.vault.getAbstractFileByPath(${JSON.stringify(file)}));
    app.workspace.setActiveLeaf(leaf, { focus: true });
    const st = leaf.getViewState();
    st.state = Object.assign({}, st.state, { mode: 'source', source: false });
    await leaf.setViewState(st);
    await new Promise(r => setTimeout(r, 800));
    return app.workspace.activeLeaf.view.file.path;`);
}
const lines = () => ev(`
  const cm = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content');
  return Array.from(cm.querySelectorAll('.cm-line')).map((l) => ({
    text: l.textContent, cls: l.className,
    h: Math.round(l.getBoundingClientRect().height),
    flair: l.querySelector('.code-block-flair') ? l.querySelector('.code-block-flair').textContent : null,
  }));`);
const cursor = () => ev(`return app.workspace.activeLeaf.view.editor.getCursor();`);
const setCursor = (l, ch) => ev(`const e = app.workspace.activeLeaf.view.editor; e.focus(); e.setCursor({line:${l},ch:${ch}}); await new Promise(r=>setTimeout(r,300)); return true;`);
async function step(name, fn) {
  try { out.steps[name] = { ok: true, ...(await fn()) }; }
  catch (e) { out.steps[name] = { ok: false, error: String(e && e.stack || e) }; }
  save();
}

await step('footnote-caret-away', async () => {
  await open('Footnote.md'); await setCursor(0, 3);
  return { lines: await lines() };
});
await step('footnote-caret-inside', async () => {
  await setCursor(12, 6);
  return { cursor: await cursor(), lines: await lines() };
});

for (const [name, file, startCh] of [['long', 'Down.md', 20], ['short', 'Down Short.md', 1]]) {
  await step(`down-${name}`, async () => {
    await open(file);
    await setCursor(0, startCh);
    const before = await cursor();
    const beforeLines = await lines();
    await c.pressKey('ArrowDown'); await sleep(400);
    const after1 = await cursor(); const lines1 = await lines();
    await c.pressKey('ArrowDown'); await sleep(400);
    const after2 = await cursor();
    return { before, beforeLines, after1, lines1, after2 };
  });
}

// Goal column against the hidden fence: from each column of a long prose line
// press Down, and from each column of the line below the block press Up.
await step('down-sweep', async () => {
  await open('Down.md');
  const landed = [];
  for (let ch = 0; ch <= 14; ch++) {
    await setCursor(0, ch);
    await c.pressKey('ArrowDown'); await sleep(250);
    landed.push([ch, (await cursor()).line, (await cursor()).ch]);
  }
  return { landed };
});
await step('up-sweep-from-after', async () => {
  await ev(`const e = app.workspace.activeLeaf.view.editor; e.replaceRange("a long line of text after\\n", {line:4,ch:0},{line:4,ch:5}); return true;`);
  const landed = [];
  for (let ch = 0; ch <= 6; ch++) {
    await setCursor(4, ch);
    await c.pressKey('ArrowUp'); await sleep(250);
    landed.push([ch, (await cursor()).line, (await cursor()).ch]);
  }
  return { landed, text: await ev(`return app.workspace.activeLeaf.view.editor.getValue();`) };
});
await step('hidden-line-geometry', async () => {
  await open('Down.md'); await setCursor(0, 0);
  return { lines: await ev(`
    const cm = app.workspace.activeLeaf.view.containerEl.querySelector('.cm-content');
    return Array.from(cm.querySelectorAll('.cm-line')).slice(1,4).map(l => ({ html: l.innerHTML.slice(0,400), w: l.getBoundingClientRect().width, kids: Array.from(l.children).map(k => [k.className, Math.round(k.getBoundingClientRect().left), Math.round(k.getBoundingClientRect().width)]), left: Math.round(l.getBoundingClientRect().left) }));`) };
});
save(); process.exit(0);
