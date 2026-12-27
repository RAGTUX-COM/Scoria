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
- A **settings tab** (Settings > Community plugins > Example Plugin, or the gear on the
  plugin's row) holds the commands' options in the same `data.json`: what is counted (words
  or characters), whether *Count words* adds a reading time and at what speed, whether a
  note is counted as it opens, the line *Append a line* appends, and a button that forgets
  the last vault total.
- It keeps a count of the vault's notes in `data.json` beside the word total, and posts a
  notice when the number moves: its manifest lists the events `create`, `delete`, `rename`
  and `resolved`, and its `events.handle` counts again when one arrives.
- With *Count when a note opens* on, it posts a note's count when that note becomes the
  active one: its manifest lists the workspace event `file-open`, and its
  `workspace-events.handle` counts the last note a batch names.
- A note's **file menu** (a right click on it in the Files view, a link, a tab...) has a
  *Count words* row, and the **editor's menu** has *Count words in selection* while text is
  selected.
- **Count words in a note...** opens a **suggest modal** of the vault's notes and counts the
  one chosen.
- The **link** `obsidian://example-count?path=Folder%2FNote.md` (or the same under
  `scoria://`), opened in a browser or by another program, counts that note: its manifest
  lists the action `example-count` under `protocolHandlers`. Scoria asks before the plugin
  is run.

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
open Settings > Community plugins and enable Example Plugin. The first time in a vault, the page
has only "Exit Restricted mode": press it and answer "Turn on community plugins", and the
installed plugins are listed. Its commands are in the command palette under "Example Plugin".

## Make your own

Copy this directory, choose an id of ASCII letters, digits, `-` and `_` that matches the
plugin's folder, and implement the world's exports. The world is named in `src/lib.rs`
(`wit_bindgen::generate!`): `plugin` is commands and code blocks, and each addition has a
world of `plugin` and itself: `plugin-settings` (a settings tab), `plugin-events` (an event
handler), `plugin-workspace-events` (a handler of the workspace's events), `plugin-menus`
(menu rows), `plugin-suggest` (suggest modals) and `plugin-protocol-handler` (links);
`plugin-events-settings` has the first two. A plugin with one addition names its world; a
plugin with more writes its own, as this one does:

```rust
wit_bindgen::generate!({
    inline: "
        package my:plugin;
        world mine {
            include scoria:plugin/plugin@0.1.0;
            export scoria:plugin/settings@0.1.0;
            export scoria:plugin/menus@0.1.0;
        }
    ",
    path: "../../crates/scoria-plugin/wit",
    world: "my:plugin/mine",
    generate_all,
});
```

`generate_all` is what makes the macro bind interfaces of another package. Scoria looks
each export up in the component and cannot tell such a world from one of the package's.
Leave out what the plugin does not do; a component built for `plugin` before there were
tabs, events or menus loads unchanged. Ask in the manifest's `scoria`
object only for the access the plugin needs: `readActiveNote`, `writeActiveNote`, `readVault`,
`writeVault`, `pluginData`. A key the host does not know stops the plugin loading.

## Events

A plugin that wants to hear of changes is a guest of the world `plugin-events` (or
`plugin-events-settings`) rather than `plugin` (the `world:` in `wit_bindgen::generate!`),
implements `events::Guest::handle`, and lists the events it wants in the manifest: `"events": ["create", "modify", "delete", "rename",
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

## Workspace events

`file-open` and `active-leaf-change`, Obsidian's `workspace.on` names, go in the same
`"events"` list and come to a handler of their own: the plugin exports `workspace-events`
(the world `plugin-workspace-events`, or a line in a world of its own, as here) and
implements `workspace_events::Guest::handle`. They are a second interface rather than two
more cases of `event` so that a plugin built before them still loads; a plugin may have
either handler or both, and Scoria calls them in the order things happened.

- `active-leaf-change(leaf)` says that another tab is the active one, or that the active tab
  shows another view or file. A `leaf` is its `view-type` (Obsidian's `getViewType()`:
  `markdown`, `canvas`, `bases`, `pdf`, `image`, `graph`, `empty`, ...) and its `file`, none
  for a view without one.
- `file-open(file)` follows it when the active file is another one, and is `none` when the
  new leaf has no file (the graph, an empty tab). Going between two tabs on the same note is
  an `active-leaf-change` and no `file-open`; a note renamed is neither.
- Both arrive once when the plugin loads, for the leaf that is active then (`file-open` only
  if it shows a file): the plugin cannot ask what is active, so it is told.
- Nothing is left out as a repeat, and a batch holds every step in order. A plugin that only
  cares what is active now reads the last one, as this one does.
- With `readVault` a plugin hears all of them. With `readActiveNote` alone it hears those
  naming the note that is active when they are delivered and those naming no file: never the
  name of another file.
- The time limit, the three strikes and `rescan` are the vault events', counted together: a
  batch lost by either handler is a strike, and the `rescan` goes to the handler that lost it.
- Not told: a sidebar pane taking the keyboard (Obsidian fires `active-leaf-change` for it).

Scoria keeps its enabled ids in the configuration folder's `scoria-community-plugins.json`. It
does not run Obsidian's JS plugins or take Obsidian's enabled list as leave to run a component.
The list is part of the vault and can sync, so it does not start anything by itself: each vault
is in Restricted mode until you turn that off on this machine, and a vault you moved, copied or
opened on another machine asks again. Turn it off only for vaults whose plugins you trust. After
replacing a component, disable and re-enable the plugin or reopen the vault.

## The settings tab

A plugin does not draw its tab. It exports the `settings` interface, as the world
`plugin-settings` has it, and Scoria draws what it describes with the controls every other
Settings tab uses. Exporting the interface is what gives a plugin a tab: there is nothing to
add to the manifest.

- `display()` returns the rows, top to bottom. A row is a `setting`: an `id`, a `name`, a
  `desc`, `heading` and `disabled`, and a `control`, one of `none`, `toggle`, `text`,
  `text-area`, `dropdown`, `slider` and `button`, each carrying its value. The names follow
  Obsidian's `Setting` (`setName`, `setDesc`, `setHeading`, `setDisabled`, `addToggle`,
  `addText`, `addTextArea`, `addDropdown` with its options, `addSlider` with `setLimits`,
  `addButton` with `setCta` and `setWarning`).
- `change(id, value)` is called when a control is used, with the row's `id` and what it holds
  now (`click` for a button). Save the value with `data.save`; it is written when `change`
  returns `ok`, and an `err` is shown to the user and writes nothing.

Scoria asks `display` when Settings opens and again after every `change`, so the rows may
depend on the values: here the *Reading speed* slider is listed only while *Show reading time*
is on, and the *Forget* button is disabled until the vault has been counted. `display` reads
(`data.load`, and the vault as granted) and changes nothing; `change` may save the plugin's
data and cannot modify the vault, which is a command's to do. A control's `id` is ASCII
letters, digits, `-` and `_`, unique in the tab; Scoria refuses a change that names a row the
tab did not show, a disabled row, or a value the control could not hold, so `change` need not
check for those. A text field tells its value when it is left or Enter is pressed, not at
every keystroke, and a text area is a one-line field for now: a value with line breaks in it
is shown and cannot be edited. A tab has at most 256 rows and a dropdown 256 options; a
slider's limits make at most 10,000 steps, and its track offers up to 60 of them to click.

Without `pluginData` in the manifest a plugin may still show a tab, and Scoria says on it that
nothing is kept: the plugin can hold a value in memory until it is next started, and no longer.

`data.json` is one file for the commands, the tab and the event handler. Scoria runs one of a
plugin's calls at a time and each reads the file as it is then, so load it in the call that
saves it, write back everything it held (this plugin's `Options` carries the handler's note
count for that reason), and keep no copy in memory between calls. Saving it is not an event:
the file is in the configuration folder, which is not among the vault's files, so the handler
is not called for a setting's change.

## Menu rows

A plugin that exports `menus` (the world `plugin-menus`) is asked for rows each time a menu
opens on something its manifest lets it read: `readVault` for any file or folder,
`readActiveNote` for the active note only. Nothing goes in the manifest.

- `items(target)` returns the rows. `target` is `file(path, folder)` for Obsidian's
  `file-menu` (a file or folder of the Files view, a file's row in Backlinks, Outgoing links,
  Search and Bases, a link in reading view, the view header's and a tab's menu) or
  `editor(path, selection, from, to)` for its `editor-menu` (the note, the text that was
  selected before the right click and its byte offsets in the text `vault.read` gives; `from`
  equals `to` at the caret). A row is a
  `menu-item`: `id` (letters, digits, `-`, `_`), `title`, `icon` (a Lucide name; drawn when
  Scoria bundles that icon), `section`, `disabled`, `checked`. At most 16 rows.
- A `section` that names one of the menu's own (`open`, `action`, `view`, `system`, `danger`,
  `selection`, `clipboard`, ...) puts the row after that section's rows, as Obsidian does; no
  section puts it above *Rename...* and *Delete*; a name the menu does not know puts it at the
  very end. Several plugins' rows stand in the order the plugins were enabled.
- `items` has a check's budget, two ticks, and changes nothing: `vault.modify`, `data.save`
  and `suggest.open` are refused and notices are dropped. A plugin that traps or is slow adds
  no rows; three menus in a row and it is not asked again until it is reloaded.
- `click(target, id)` is called when a row is clicked, and runs as a command does. Scoria
  calls it only for a row your last `items` returned for that menu, not disabled.

## Links

Obsidian's `registerObsidianProtocolHandler(action, handler)`. A plugin lists the actions it
answers in the manifest, `"protocolHandlers": ["example-count"]`, exports `protocol-handler`
(the world `plugin-protocol-handler`, or a line in a world of its own, as here) and implements
`protocol_handler::Guest::handle(action, params)`. Then `obsidian://example-count?path=A.md`
and `scoria://example-count?path=A.md` reach it: as an argument to `scoria`, which a second
run hands to the window already open, which is how a browser's link arrives once the desktop
entry is installed.

- An action is lower-case ASCII letters, digits, `-` and `_`, at most 64 bytes, 16 to a
  manifest. Not one of Obsidian's own (`open`, `new`, `search`, `daily`, `unique`,
  `choose-vault`, `hook-get-address`, `show-plugin`, `show-theme`, `plugin-browser`): a plugin
  that lists one is not loaded. Choose a name nobody else will, your plugin's id in it: of two
  enabled plugins that list one action the second in the enabled list is not loaded at all.
- **A link is not the person.** Anything can open one: a web page, a mail, another program.
  So Scoria asks first, every time, showing the plugin, what its manifest lets it do and the
  link's parameters, with the keyboard on Cancel; the person may tick not to be asked again
  for your plugin until the vault is closed or its plugins are loaded again, which then lets
  five links in any ten seconds run it and asks again at a sixth. For its first second the
  question takes no answer but Cancel, so a key typed on into it runs nothing. The toggle that
  enables the plugin says it can "be started by links from web pages and other programs,
  after asking you". Obsidian asks nothing.
- `params` are the link's, in the order written and percent-decoded: a key without `=` has an
  empty value, a key written twice is listed twice, `vault` is among them if the link had it
  (Scoria has already refused a link that names another vault). `action` is the first
  argument and not among them. At most 64 parameters, a key within 256 bytes, 64 KiB in all,
  no NUL: Scoria refuses a link past that without calling you. Within it, **every value is
  whatever its author wanted it to be**. Take the keys you know, check each value for what it
  is meant to be (a path of the vault, a number, a word from a short list), and do not put
  one into a note, a file name or `data.json` just because it was sent.
- `handle` runs as a command does: twenty ticks, the vault and `data.json` as the manifest
  grants, changes made when it returns `ok`. It cannot open a suggest modal. Whatever your
  manifest lets a command change, a link can now ask you to change, so the less a handler
  does with what it is sent the better: this one reads one note and posts its count.
- A handler that traps or runs past its limit three links in a row answers no more until the
  plugin is reloaded; one that returns an error three in a row is still called and its errors
  are shown no more.
- A link whose action no enabled plugin lists is refused as before, "unknown obsidian://
  action".

## Suggest modals

A plugin that imports `suggest` and exports `suggest-handler` (the world `plugin-suggest`) can
open Obsidian's `FuzzySuggestModal` as data: `suggest::open(modal)` from a command, a menu
row's `click` or a `choose`, once per call. The modal has an `id`, a `placeholder`, an
`empty-state-text` and up to 10,000 `items`, each an `id` and the `text` the user sees and
types against. It opens when the call returns `ok`, in Scoria's chooser, which does the
matching. The chosen item comes back to `choose(modal, item)`, which runs as a command does and
may open another modal; Escape closes it without a call. An event handler, a settings tab or
a menu's `items` cannot open one.

Command ids follow Obsidian's `<plugin-id>:<command-id>` (`example-plugin:count-words`).
Built-in command ids and namespaces are reserved, and so are the fence languages `mermaid`,
`query` and `base`; a plugin claiming one is not loaded. There is no network, WASI or
timer; the only work a plugin does unasked is its event handler's, and a link's handler runs
when the person says the link may. A component has memory,
size and time limits: a ticker advances the engine's epoch every 5 ms, a check has two ticks
and a menu's rows two, and a command, a code block, a batch of events, a tab's `display`, a
setting's `change`, a menu row's click, a modal's choice or a link twenty. A call
that runs past its limit, or traps, is reported and the plugin is started again, so whatever it
held in memory is gone. A command that fails changes nothing.
