// `registerObsidianProtocolHandler` (2026-12-25): what a handler is given,
// and what Obsidian does when two enabled plugins register one action, when
// a plugin registers an action of Obsidian's own, and when nobody has the
// action. Two throwaway plugins written by the fixtures, `probe-proto-a` and
// `probe-proto-b` (enabled in that order), each record every call of a
// handler of theirs. A URI is sent the way a browser's link arrives: a second
// `obsidian <uri>` on the same data directory, which the running one takes
// over. Needs `USER_DATA_DIR` (the runner's), so the second launch finds the
// first.
//
//   s00  context: both loaded, what registering returned or threw, what the
//        workspace keeps
//   s01  an action only A registered: the object the handler is given (a
//        repeated key, a key without a value, escapes, the action in upper
//        case)
//   s02  the action both registered: who is called
//   s03  the same with B disabled, with B enabled again, with A disabled,
//        with A enabled again: who is called each time
//   s04  `open`, which A also registered: is A's handler called, is the note
//        opened
//   s05  an action nobody registered: notices, modals
//   s06  a link whose `vault` names no vault the machine knows
//
// Phases: fixtures | run
import { spawn } from 'node:child_process';
import { probe, sleep } from './probe-lib.mjs';

const main = (who, actions) => `const { Plugin } = require('obsidian');
module.exports = class extends Plugin {
  onload() {
    const log = window.__proto = window.__proto || { calls: [], registered: [] };
    for (const action of ${JSON.stringify(actions)}) {
      try {
        const r = this.registerObsidianProtocolHandler(action, (params) => {
          log.calls.push({ plugin: ${JSON.stringify(who)}, registeredAs: action, params: JSON.parse(JSON.stringify(params)), keys: Object.keys(params) });
        });
        log.registered.push({ plugin: ${JSON.stringify(who)}, action, returned: r === undefined ? 'undefined' : typeof r });
      } catch (e) {
        log.registered.push({ plugin: ${JSON.stringify(who)}, action, threw: String(e) });
      }
    }
  }
};
`;
const A = 'probe-proto-a';
const B = 'probe-proto-b';
const manifest = (id) => JSON.stringify({ id, name: id, version: '0.1.0', minAppVersion: '1.0.0', description: 'Protocol handlers for a probe.', author: 'Scoria probe', isDesktopOnly: false }, null, 2) + '\n';
const files = { 'A.md': 'A\n', 'B.md': 'B\n' };
const config = {
  'app.json': { livePreview: true },
  'community-plugins.json': [A, B],
  [`plugins/${A}/main.js`]: main('a', ['probe-a-only', 'probe-link', 'open']),
  [`plugins/${A}/manifest.json`]: manifest(A),
  [`plugins/${B}/main.js`]: main('b', ['probe-link', 'probe-b-only']),
  [`plugins/${B}/manifest.json`]: manifest(B),
};

const p = await probe('protocol-handlers', { files, config });
const { ev } = p;
const UDD = process.env.USER_DATA_DIR;
if (!UDD) { console.error('USER_DATA_DIR is required: the URI is sent by a second launch on it'); process.exit(2); }

const taken = () => ev(`const c = window.__proto.calls; window.__proto.calls = []; return c;`);
/** Sends `uri` by a second launch, waits, and keeps what it caused. */
const fire = async (o, name, uri) => {
  await ev(`document.querySelectorAll('.notice').forEach((n) => n.remove()); return true;`);
  await taken();
  const child = spawn('obsidian', [`--user-data-dir=${UDD}`, uri], { stdio: 'ignore', detached: true });
  const exit = await Promise.race([new Promise((r) => child.on('exit', (code) => r(code))), sleep(8000).then(() => 'still running')]);
  await sleep(1500);
  const calls = await taken();
  o[name] = {
    uri, secondLaunch: exit, calls,
    calledPlugins: calls.map((c) => c.plugin),
    ...(await ev(`const f = app.workspace.getActiveFile(); return { notices: notices(), modals: modals().map((m) => m.text), activeFile: f ? f.path : null };`)),
  };
};

await p.step('s00', async () => {
  await p.open('A.md');
  return ev(`
    const ws = app.workspace;
    const kept = ws.protocolHandlers;
    return {
      enabled: Array.from(app.plugins.enabledPlugins),
      registered: window.__proto && window.__proto.registered,
      protocolHandlersType: kept ? kept.constructor.name : typeof kept,
      protocolHandlersKeys: kept && kept.keys ? Array.from(kept.keys()) : kept ? Object.keys(kept) : null,
      obsAct: typeof window.OBS_ACT,
    };`);
});

await p.step('s01', async (o) => {
  await fire(o, 'plain', 'obsidian://probe-a-only?x=1&y=two%20words');
  await fire(o, 'repeatedKey', 'obsidian://probe-a-only?k=1&k=2&K=3');
  await fire(o, 'keyWithoutValue', 'obsidian://probe-a-only?flag&empty=&plus=a+b&pct=%E2%9C%93');
  await fire(o, 'noParams', 'obsidian://probe-a-only');
  await fire(o, 'upperCaseAction', 'obsidian://Probe-A-Only?x=1');
  await fire(o, 'vaultParam', `obsidian://probe-a-only?vault=${encodeURIComponent(process.env.VAULT.split('/').pop())}&x=1`);
});

await p.step('s02', async (o) => {
  await fire(o, 'both', 'obsidian://probe-link?n=1');
  await fire(o, 'bothAgain', 'obsidian://probe-link?n=2');
  await fire(o, 'bOnly', 'obsidian://probe-b-only?n=3');
  o.keys = await ev(`const k = app.workspace.protocolHandlers; return k && k.keys ? Array.from(k.keys()) : null;`);
});

await p.step('s03', async (o) => {
  const set = async (id, on) => { await ev(`await app.plugins[${JSON.stringify(on ? 'enablePlugin' : 'disablePlugin')}](${JSON.stringify(id)}); return true;`); await sleep(800); };
  const keys = () => ev(`const k = app.workspace.protocolHandlers; return k && k.keys ? Array.from(k.keys()) : null;`);
  await set(B, false); o.keysBOff = await keys();
  await fire(o, 'bDisabled', 'obsidian://probe-link?n=3');
  await set(B, true); o.keysBOnAgain = await keys();
  await fire(o, 'bEnabledAgain', 'obsidian://probe-link?n=4');
  await set(A, false); o.keysAOff = await keys();
  await fire(o, 'aDisabled', 'obsidian://probe-link?n=5');
  await fire(o, 'aDisabledItsOwn', 'obsidian://probe-a-only?n=6');
  await set(A, true); o.keysAOnAgain = await keys();
  await fire(o, 'aEnabledAgain', 'obsidian://probe-link?n=7');
  o.registered = await ev(`return window.__proto.registered;`);
});

await p.step('s04', async (o) => {
  await p.open('A.md');
  await fire(o, 'openRegisteredByA', 'obsidian://open?file=B');
  const set = async (id, on) => { await ev(`await app.plugins[${JSON.stringify(on ? 'enablePlugin' : 'disablePlugin')}](${JSON.stringify(id)}); return true;`); await sleep(800); };
  await set(A, false);
  await p.open('A.md');
  await fire(o, 'openAfterADisabled', 'obsidian://open?file=B');
  await set(A, true);
});

await p.step('s05', async (o) => {
  await p.open('A.md');
  await fire(o, 'nobody', 'obsidian://probe-nobody?x=1');
});

// Last: on 2026-12-25 the window answered no CDP call after this link, so
// nothing may follow it. What is read is read with a short patience.
await p.step('s06', async (o) => {
  spawn('obsidian', [`--user-data-dir=${UDD}`, 'obsidian://probe-a-only?vault=no-such-vault-of-the-probe&x=1'], { stdio: 'ignore', detached: true });
  await sleep(6000);
  const quick = (js) => Promise.race([ev(js), sleep(8000).then(() => 'no answer in 8 s')]);
  o.calls = await quick(`return window.__proto.calls;`);
  o.after = await quick(`return { notices: notices(), modals: modals().map((m) => m.text), title: document.title };`);
});

await p.end();
