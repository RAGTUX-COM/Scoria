// A folder's "Make a copy" (2026-12-24): what happens to the links inside the
// copied notes, and to links elsewhere that point into the folder.
//
//   s01  the folder's menu row clicked on `Box`, `alwaysUpdateLinks` unset: any
//        modal or notice, the new folder's name, every file's text beside its
//        original's
//   s02  the same with `alwaysUpdateLinks` true
//   s03  which file each link of the copied notes resolves to
//   s04  a nested folder copied (`Box/Deep`), then `Box` copied a second time
//   s05  a note's own "Make a copy", its self link and its relative link
//
// Phases: fixtures | run
import { probe, sleep } from './probe-lib.mjs';

const FILES = {
  'Outside.md': 'To [[A]] and [[Box/B]] and [md](Box/A.md).\n',
  'Box/A.md': '---\nrel: "[[B]]"\n---\nBare [[B]]. Path [[Box/B]]. Alias [[Box/B|b]]. Self [[A#Part]] and [[#Part]]. Out [[Outside]].\n\nRelative [b](B.md), [b2](./B.md), root [b3](Box/B.md), up [o](../Outside.md).\n\nEmbed ![[pic.png]] ![[Box/pic.png]] ![p](pic.png). Deep [[Box/Deep/C]] [c](Deep/C.md).\n\n## Part\n',
  'Box/B.md': 'Back to [[A]] and [[Box/A]].\r\nA CRLF line.\r\n',
  'Box/Deep/C.md': 'Up [[Box/A]] and [a](../A.md) and [[C]].\n',
  'Box/Board.canvas': '{\n\t"nodes":[\n\t\t{"id":"1","type":"file","file":"Box/A.md","x":0,"y":0,"width":400,"height":400}\n\t],\n\t"edges":[]\n}',
  'Box/pic.png': 'not really a png',
  'Box/Empty/.keep': '',
};
const p = await probe('folder-copy-links', { files: FILES });
const { c, ev } = p;
const EXPLORER = '.workspace-leaf-content[data-type="file-explorer"]';
const copy = async (folder, o, kind = 'folder') => {
  const before = p.tree();
  await ev(`const v = app.workspace.getLeavesOfType('file-explorer')[0].view; app.workspace.revealLeaf(v.leaf); for (const [k, i] of Object.entries(v.fileItems)) if (i.setCollapsed && k !== '/') await i.setCollapsed(false); return true;`); await sleep(500);
  await c.rightClickElement(`${EXPLORER} .nav-${kind}-title[data-path="${folder}"]`); await sleep(500);
  o.menu = await ev(`return menus()[0];`);
  o.clicked = await p.pickMenu('Make a copy');
  await sleep(800);
  o.now = await ev(`return { modals: modals(), notices: notices(), focus: focus(), renaming: Array.from(document.querySelectorAll('.is-being-renamed')).map((e) => e.getAttribute('data-path')), leaves: leaves() };`);
  await sleep(2500);
  o.later = await ev(`return { modals: modals(), notices: notices() };`);
  const after = p.tree();
  o.created = Object.fromEntries(Object.entries(after).filter(([k]) => !(k in before)));
  o.changed = Object.fromEntries(Object.entries(before).filter(([k, v]) => after[k] !== v).map(([k]) => [k, after[k]]));
  o.identical = Object.fromEntries(Object.entries(o.created).filter(([k, v]) => v !== null).map(([k, v]) => [k, Object.entries(before).filter(([bk, bv]) => bv === v && bk.split('/').pop() === k.split('/').pop()).map(([bk]) => bk)]));
  await c.pressKey('Escape'); await sleep(300);
};
await p.step('s01', async (o) => { o.config = await ev(`return app.vault.getConfig('alwaysUpdateLinks') ?? null;`); await copy('Box', o); });
await p.step('s02', async (o) => { await ev(`app.vault.setConfig('alwaysUpdateLinks', true); return true;`); await copy('Box', o); });
await p.step('s03', async () => ({ resolved: await ev(`await new Promise((r) => setTimeout(r, 1000)); return Object.fromEntries(Object.entries(app.metadataCache.resolvedLinks).filter(([k]) => /Box/.test(k)));`), links: await ev(`const o = {}; for (const f of app.vault.getMarkdownFiles()) { const m = app.metadataCache.getFileCache(f) || {}; o[f.path] = [...(m.frontmatterLinks || []), ...(m.links || []), ...(m.embeds || [])].map((l) => { const d = app.metadataCache.getFirstLinkpathDest(l.link.split('#')[0], f.path); return l.original + ' -> ' + (d ? d.path : null); }); } return o;`) }));
await p.step('s04', async (o) => { o.deep = {}; await copy('Box/Deep', o.deep); o.again = {}; await copy('Box', o.again); });
await p.step('s05', async (o) => { await copy('Box/A.md', o, 'file'); });
await p.end();
