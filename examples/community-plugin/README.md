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

Scoria keeps its enabled ids in the configuration folder's `scoria-community-plugins.json`. It
does not run Obsidian's JS plugins or take Obsidian's enabled list as leave to run a component.
The list is part of the vault and can sync, so enable only components you trust. A vault that
Obsidian on the same machine holds in Restricted mode loads no plugin in Scoria either: turn on
community plugins for the vault in Obsidian, or the row in Settings says why nothing runs. After
replacing a component, disable and re-enable the plugin or reopen the vault.

Command ids follow Obsidian's `<plugin-id>:<command-id>` (`example-plugin:count-words`).
Built-in command ids and namespaces are reserved, and so are the fence languages `mermaid`,
`query` and `base`; a plugin claiming one is not loaded. There is no network, WASI, settings
tab or background work. A component has memory, size and time limits: a ticker advances the
engine's epoch every 5 ms, a check has two ticks and a command or a code block twenty. A call
that runs past its limit, or traps, is reported and the plugin is started again, so whatever it
held in memory is gone. A command that fails changes nothing.
