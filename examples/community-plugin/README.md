# Scoria community plugins (experimental API 1)

The sample plugin, and the place to start one of your own. The manual's page on Scoria
plugins (`sites/scoria/content/docs/plugins.md` in the scoria-site repository, scoria.cc/docs/plugins/) says what a
plugin may do; the interface is `crates/scoria-plugin/wit/plugin.wit` (WIT package
`scoria:plugin@0.1.0`). The desktop build enables the `plugins` feature by default; build
without it with `--no-default-features`.

What it does:

- **Count words** reads the active note and posts a notice.
- **Append a line** changes the active note through its editor (an editing view only), with
  undo and autosave.
- **Count words in the vault** reads every note (`readVault`) and keeps the last total in its
  `data.json` (`pluginData`), to say how the total moved.
- A ` ```chart ` fence of `label: value` lines is drawn in reading view as a table of bars;
  a line that is not one shows the block's source with the message.
- It keeps a count of the vault's notes in `data.json` beside the word total, and posts a
  notice when the number moves: its manifest lists the events `create`, `delete`, `rename`
  and `resolved`, and its `events.handle` counts again when one arrives.

## Build it

Install Rust, the wasm32-unknown-unknown target, and wasm-tools (for example via
`cargo install wasm-tools`). From this directory:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/scoria_example_plugin.wasm -o scoria.wasm
```

On NixOS, `nix-shell -p lld wasm-tools` supplies the linker and wasm-tools.

Copy `manifest.json` and `scoria.wasm` to `.obsidian/plugins/example-plugin/` in your vault,
open Settings > Community plugins and enable Example Plugin. Its commands are in the command
palette under "Example Plugin".

## Make your own

Copy this directory, choose an id of ASCII letters, digits, `-` and `_` that matches the
plugin's folder, and implement the world's exports. Ask in the manifest's `scoria` object only
for the access the plugin needs: `readActiveNote`, `writeActiveNote`, `readVault`,
`writeVault`, `pluginData`. A key the host does not know stops the plugin loading.

## Events

A plugin that wants to hear of changes is a guest of the world `plugin-events` rather than
`plugin` (the `world:` in `wit_bindgen::generate!`), implements `events::Guest::handle`, and
lists the events it wants in the manifest: `"events": ["create", "modify", "delete", "rename",
"changed", "deleted", "resolve", "resolved"]`, Obsidian's names for `vault.on` and
`metadataCache.on`. A plugin with no list is a guest of `plugin` and is never called for one.

- They need `readVault`. With `readActiveNote` alone the handler hears only of the note that
  is active when the events are delivered.
- `handle` gets a batch: what happened since the last call, oldest first, at most 1,024 at a
  time. An event that only repeats the last one waiting about the same file is left out, so
  ten saves are one `modify`, and the last event about a file is what last happened to it.
  Treat an event as "look again", and read what is true now from `vault` and `metadata`, which
  already hold every change named.
- `rescan` is the one event that is not Obsidian's and not in the manifest: the host could not
  give you everything (more than 65,536 events waited, or your last call trapped or ran out of
  time). It is first in its batch. If you keep anything from events, make it again from the
  vault; this plugin counts the vault's notes on every call, so it has nothing to make again.
  `rename` is a file Scoria moved; one moved by another program is a `delete` and a `create`.
- `resolved` also arrives once when the plugin loads: the place to catch up with what changed
  while Scoria was closed.
- The handler may do what a command may, and its changes are made when it returns. It runs
  beside the window, not in it, so an edit to an open note is dropped (and reported) if the
  note was typed into while the handler ran.
- The handler is not told of its own writes: a `modify` for a file that still holds what the
  handler last left there is kept from it, and so is the `resolved` after it. A command's
  write is told like anybody's.
- A batch has a command's time limit. A handler that traps or runs past it loses the batch
  and the plugin is started again, with `rescan` first in its next batch; three in a row and
  it hears no more until it is reloaded.

Scoria keeps its enabled ids in the configuration folder's `scoria-community-plugins.json`. It
does not run Obsidian's JS plugins or take Obsidian's enabled list as leave to run a component.
The list is part of the vault and can sync, so enable only components you trust. After
replacing a component, disable and re-enable the plugin or reopen the vault.

Command ids follow Obsidian's `<plugin-id>:<command-id>` (`example-plugin:count-words`).
Built-in command ids and namespaces are reserved, and so are the fence languages `mermaid`,
`query` and `base`; a plugin claiming one is not loaded. There is no network, WASI, settings
tab or timer; the only work a plugin does unasked is its event handler's. A component has memory, size and time limits: a ticker advances the
engine's epoch every 5 ms, a check has two ticks and a command, a code block or a batch of
events twenty. A call
that runs past its limit, or traps, is reported and the plugin is started again, so whatever it
held in memory is gone. A command that fails changes nothing.
