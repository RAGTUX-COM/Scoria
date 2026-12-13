---
title: Install and run
description: How to download Scoria and start it for the first time on Linux, Windows or macOS, what it needs, how to build it from source, and the command-line options.
---

# Install and run

Scoria comes as a compressed file rather than an installer. Download the one for your
computer, unpack it into a folder you plan to keep, and start Scoria from there.

> **Warning** Back up your vault before you open it in Scoria, and keep backing it up. Scoria
> saves your edits to the files in the vault, and it is still a young program.

## Get a binary

Download Scoria from the [download page](/download/). There is one file each for Linux
(x86-64), Windows (x86-64) and macOS (Apple silicon). There is no version for Intel Macs.

The downloads are not signed with an Apple or Microsoft certificate, so Windows and macOS
warn you when you first start Scoria. Only go past a warning if you downloaded the file from
the links on this site. [Check the download](#check-the-download) says how to confirm that the
file is intact.

### Windows

1. Right-click the `.zip` file and choose **Extract All**.
2. Open the extracted folder and double-click `scoria.exe`.
3. If SmartScreen warns you, choose *More info*, then *Run anyway*.

### macOS

1. Double-click the download to unpack it.
2. Drag `Scoria.app` to your Applications folder.
3. Open it. macOS blocks it the first time, because Apple has not checked the app.
4. Open *System Settings › Privacy & Security*, scroll down and choose *Open Anyway*. On older
   versions of macOS you can instead right-click `Scoria.app` and choose *Open*.

### Linux

1. Unpack the download into a folder you plan to keep.
2. Open a terminal in that folder, the one that holds `scoria` and `install.sh`, and run
   `./install.sh`. This adds Scoria to your applications menu, with its icon. It does not need
   an administrator password.
3. Start Scoria from the menu.

The menu entry points to the folder you unpacked. If you move the folder, run `./install.sh`
again. On NixOS, read [On NixOS](#on-nixos) first. [Desktop entry](#desktop-entry) covers the
installer's options.

### The first window

On the first start, the window has no vault in it and says **No vault** at the bottom left.
[Open a vault](/docs/open-a-vault/#choose-your-vault) takes it from there. You do not need a
terminal.

## Requirements

| Platform | Needs |
|---|---|
| Linux | A graphics driver with Vulkan support, and either Wayland or X11. The libraries libxcb, libxkbcommon and ALSA must be installed; most desktop systems have them |
| Windows | Windows 10 or 11, and a graphics card and driver that support Direct3D 11 |
| macOS | A Mac with Apple silicon |

Linux is where Scoria is developed and used most. The Windows and macOS versions have been run
on real computers since 0.3.1, but used much less.

Larger vaults need more memory, because Scoria keeps the links, headings and tags of every
note in memory. See [performance](/docs/reference/performance/).

## Check the download

This step is optional. It confirms that the file is complete and matches the one that was
published. Download `SHA256SUMS` from the same release into the same folder, then open a
terminal there:

```shell
sha256sum -c --ignore-missing SHA256SUMS         # Linux
shasum -a 256 -c --ignore-missing SHA256SUMS     # macOS
```

On Windows, run `Get-FileHash` on the file in PowerShell and compare the result with the line
for that file in `SHA256SUMS`. The [releases page](/releases/) covers the signature too.

Releases are published on [GitHub](https://github.com/ragtux/scoria/releases) for all three
systems and on [git.ragtux.com](https://git.ragtux.com/ragtux/scoria/releases) for Linux only.
Both are built from the same `v*` tag and commit.

To unpack and start the Linux download in a terminal:

```shell
tar xf scoria-linux-x86_64.tar.gz
cd scoria-v0.8.1-x86_64-unknown-linux-gnu
./scoria ~/notes
```

On macOS, this allows an app copied to Applications to open, instead of *Open Anyway*:

```shell
xattr -dr com.apple.quarantine /Applications/Scoria.app
```

## Build from source

The toolchain is pinned by `rust-toolchain.toml`, and the dependency set is pinned by
`Cargo.lock`. Build with `--locked` and let the lock file decide:

```shell
git clone https://github.com/ragtux/scoria
cd scoria
cargo build --release --locked -p scoria
cargo test --workspace            # library suites, including the conformance ratchets
./target/release/scoria ~/notes
```

> **Note** `gpui` and `gpui_platform` are pinned to an exact release, bumped one release at a
> time after a run on a real GPU; the root `Cargo.toml` explains the pin. This is why
> `--locked` matters: resolving the dependencies freshly can get you a build nobody has run.

Use a release build. The editor reparses the whole note after each edit, on a background
thread, and without the compiler's optimizations that takes much longer.

## On NixOS

GPUI loads its X11, Wayland and Vulkan libraries at run time, so a `nix-shell` supplying
them is the straightforward way to both build and run:

```shell
cd scoria
nix-shell                          # shell.nix at the repository root
cargo run --release -p scoria -- ~/notes
```

The same applies to a downloaded binary: it needs those libraries on the loader path like
any other dynamically linked program, which on NixOS means a shell that provides them (or
`nix-ld`, or patching the binary) rather than running it bare.

## Command line

You do not need the command line to use Scoria. From a terminal, the first argument is the
vault. A bare second argument is taken as a note name, so `scoria ~/notes Welcome` works like
`--note Welcome`. If the `scoria` program is not on your `PATH`, give its full path, or type
`./scoria` in the folder that holds it.

```shell
scoria [options] [<vault>] [<note>]
scoria [options] <file>                     a note, canvas, base or PDF
scoria [options] obsidian://open?file=Note
scoria --help
```

A **file** argument opens the vault that holds it and then the file: the vault is the nearest
folder above it with a `.obsidian` in it, failing that one on your vault list, failing that the
file's own folder. That is what makes *Open With → Scoria* work on a note in a file manager.

A **URI** argument is acted on once the vault has loaded: the `obsidian://` actions `open`
(`file` or `path`), `new` (`name`, `path`, `content` and the `silent`, `append`, `prepend` and
`overwrite` flags), `search` (`query`) and `daily`, and the same grammar under `scoria://`. A
URI whose `vault` names a different vault is refused rather than opened.

With **no argument**, if Scoria is already running with a vault open, it brings the most
recently opened vault's window forward. Otherwise it opens a window with no vault; [open a
vault](/docs/open-a-vault/#choose-your-vault) says how to choose one from there.

### One window per vault

Scoria runs one process per vault — its vault window and any [popout
windows](/docs/app/window/#popout-windows) it has opened — so a second `scoria` on a vault that
is already open does not start a second copy: it hands the note, file or URI to the vault window
and raises it, then exits. That is how `scoria ~/notes Basalt` behaves like a
"go to this note" command from a terminal or a hotkey, and how a `scoria://` link opens in the
window you are already looking at.

The rendezvous is a socket named after the vault, in `$XDG_RUNTIME_DIR/scoria` (the user's own
temporary folder on macOS and Windows). It answers only the handover calls. `--new-window`, or
`SCORIA_SINGLE_INSTANCE=0`, starts a second Scoria instead; a run with `--control` never takes
part, because something outside it is already driving that process.

### Options

| Flag | Effect |
|---|---|
| `--note <name>` | Open this note at startup. Takes Obsidian's link syntax: `Name`, `Name#Heading`, `Name#^block-id` |
| `--source` | Open the note in Source mode |
| `--reading` | Open the note in reading view |
| `--uri <uri>` | Act on an `obsidian://` or `scoria://` URI; a bare argument of that scheme does the same |
| `--new-window` | Start another Scoria rather than handing the arguments to the window already showing the vault |
| `--size <w>x<h>` | Window size in logical pixels |
| `--frame <style>` | `hidden` (the default) or `native`, the desktop's own title bar |
| `--search <query>` | Open with the Search tab filled and run. Takes the full [query grammar](/docs/reference/search-syntax/) |
| `--switcher <text>` | Open with the quick switcher up and this typed into it |
| `--palette <text>` | Open with the command palette up and this typed into it |
| `--pane <name>` | Which right-dock tab is showing: `backlinks`, `outgoing`, `outline`, `tags`, `properties` |
| `--graph [local]` | Open on the graph view; `local` for the local graph of the open note |
| `--settings [tab]` | Open with Settings up, on a tab: `general`, `appearance`, `editor`, `hotkeys`, … |
| `--menu <key>` | Open the Settings dropdown that writes this configuration key |
| `--find <text>` | Open with the find panel up and this matched |
| `--find-all <text>` | As `--find`, then select every match (a cursor per match) |
| `--rename <name>` | Rename the opened note at startup, rewriting links. **Writes to the vault** |
| `--prompt <kind>` | Open a file-operation prompt: `rename`, `move`, `delete` |
| `--cell <n>` | Open this cell of the note's first table for editing |
| `--template <text>` | Open the template chooser and pick the template this matches |
| `--type <text>` | Type this at the cursor in the editor, which is how the completion popup is opened for a screenshot |
| `--accept <keys>` | Press these keys after `--type`: `enter`, `tab`, `shift-tab`, `escape`, `up`, `down` |
| `--command <ids>` | Run these command ids at startup, comma separated |
| `--control <socket>` | Bind the control socket, so a test or an MCP server can drive this window |
| `--synthetic [n]` | Ignore the vault's notes and generate one of `n` lines (default 50,000) |
| `--stress [n]` | Drive `n` self-directed edits on the open note, then report timings (default 600) |
| `--help`, `--version` | Print the flags, or the version, and exit |

Most of the middle of that table exists so a screenshot or a benchmark can be taken without
clicking through the interface, and they are useful for exactly that. A value can be attached
with an equals sign (`--note=Basalt`), and an unknown flag is an error that names itself rather
than being taken for a note.

Three environment variables stand in for flags across a whole session: `SCORIA_FRAME` for
`--frame`, `SCORIA_SINGLE_INSTANCE=0` for `--new-window`, and `SCORIA_CONFIG_DIR` for where
`scoria.json` — the vault list — lives. A fourth has no flag: `SCORIA_CARET_BLINK` is the
caret's blink cycle in milliseconds, 1200 by default as in Obsidian, and `0` keeps the caret solid.

> **Warning** `--rename` and `--stress` both write to the vault you pass them. Use a scratch
> copy.

## Desktop entry

On Linux, `install.sh` adds the menu entry, the window icon and the file associations. In a
download it is beside `scoria`:

```shell
./install.sh                     # use the scoria beside it
./install.sh --binary ~/bin/scoria
./install.sh --obsidian-scheme   # only where Obsidian is not installed
./install.sh --uninstall         # remove the entry and icons, not Scoria itself
```

In the source code it is `tools/linux-desktop/install.sh`. There it uses the `scoria` on your
`PATH`, or the one you name with `--binary`.

The entry offers Scoria for a folder (a vault), for a Markdown file, and for `scoria://` links.
`obsidian://` is left alone unless you ask for it: on a machine that has Obsidian, that scheme
is Obsidian's, and taking it would break its own links.

## Next

- [Open a vault](/docs/open-a-vault/) — choose your notes, and what Scoria reads and writes.
- [Coming from Obsidian](/docs/from-obsidian/) — if you have a vault already.
