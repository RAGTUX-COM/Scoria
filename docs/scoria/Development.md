---
tags:
  - scoria/dev
---
# Development

## Environment

The reference development machine runs NixOS on Wayland with an NVIDIA GPU. The GPUI app links libxcb and libxkbcommon and loads Wayland, Vulkan, and GL at run time, so run cargo commands that touch the `scoria` crate inside `nix-shell` (see `shell.nix` at the repository root).

>[!warning] Pinned dependencies
> `gpui`, `gpui_platform` and `gpui_http_client` are pinned to an exact crates.io release from gpui's own repository, zed-industries/gpui; the root `Cargo.toml` says why and what was run on it. Bump them together, one release at a time, and run the app on a real GPU before committing.

## Commands

```
cargo test --workspace
cargo run --release -p scoria -- <vault>                      # Files, reading view, Backlinks/Outline/Tags
cargo run --release -p scoria -- <vault> --note "Name#Heading" # open a note, scrolled to a heading or ^block
cargo run --release -p scoria -- <vault> --search "tag:#x OR y"  # open with the Search tab filled (for screenshots)
cargo run --release -p scoria -- <vault> --switcher "spc"        # open with the quick switcher up (for screenshots)
cargo run --release -p scoria -- <vault> --pane outgoing          # right dock tab: backlinks, outgoing, tags, properties, outline
cargo run --release -p scoria -- <vault> --graph [local]          # open on the graph view
cargo run --release -p scoria -- <vault> --palette "open"         # open with the command palette up
cargo run --release -p scoria -- <vault> --settings hotkeys       # open Settings on a tab (general, appearance, editor, ...)
cargo run --release -p scoria -- <vault> --note X --source        # open a note in Source mode (--reading for reading view; the default is the vault's defaultViewMode)
cargo run --release -p scoria -- <vault> --note X --stress 40     # self-driven edits on that note, then autosave (use a scratch vault)
cargo run --release -p scoria -- <vault> --note X --source --type '[[al'          # type at the cursor: opens the autocompletion popup for a screenshot
cargo run --release -p scoria -- <vault> --note X --source --type '[[al' --accept down,enter   # and press the popup's keys (enter, tab, shift-enter, up, down)
cargo run --release -p scoria -- <vault> --note X --source --command editor:table-row-after   # run command ids at startup, comma separated (use a scratch vault)
cargo run --release -p scoria -- <vault> --note X --cell 2 --type new --press enter   # open a table cell, type in it, press keys (enter, tab, shift-tab, escape, up, down)
cargo run --release -p scoria -- <vault> --note X --template Daily   # open the template chooser and pick what the query matches
cargo run --release -p scoria -- <vault> --note X --find word     # open with the find panel up and the query matched
cargo run --release -p scoria -- <vault> --note X --prompt rename  # open the rename prompt (move, delete) for screenshots
cargo run --release -p scoria -- <vault> --note X --rename "New"   # rename the note at startup, rewriting links (use a scratch vault)
cargo run --release -p scoria -- <vault> --control /run/user/1000/scoria.sock   # the JSON control socket, see the section below (not with --stress)
cargo run --release -p scoria -- <vault> --frame native            # the desktop's own title bar; the default is Obsidian's hidden frame (SCORIA_FRAME=native does the same)
cargo run --release -p scoria -- <vault> --control <sock> --size 1400x900       # window size for a reproducible screenshot
cargo run --release -p scoria-bench -- generate <dir>
cargo run --release -p scoria-bench -- index <vault>
```

`scoria-mcp` speaks the control protocol as an MCP server over stdio, and
launches the app itself. Register it in `.mcp.json`, with an absolute repo path
since `SCORIA_MCP_BIN` runs through `sh -c` when it contains a space:

```json
{
  "mcpServers": {
    "scoria": {
      "command": "/path/to/scoria/target/release/scoria-mcp",
      "env": {
        "SCORIA_MCP_REPO": "/path/to/scoria",
        "SCORIA_MCP_BIN": "nix-shell --run \"target/release/scoria\"",
        "SCORIA_MCP_SOCKET": "/run/user/1000/scoria-mcp.sock",
        "SCORIA_MCP_SCREENSHOT": "spectacle -b -n -a -o {path}",
        "SCORIA_MCP_TIMEOUT_MS": "15000"
      }
    }
  }
}
```

The app it launches runs with `SCORIA_CARET_BLINK=0`, a caret that does not blink, so a
screenshot never lands in the off half of the blink; set the variable in `env` to see the blink.

In the app: click a file or a link to open it, Ctrl+P opens the command
palette, Ctrl+E toggles reading view and editing (Live Preview unless
`livePreview` is off), `editor:toggle-source` from the palette switches Live
Preview and Source mode, Ctrl+F and Ctrl+H find and replace in the note,
Ctrl+Alt+Left and Right walk the tab's history,
Ctrl+O opens the quick switcher, Ctrl+Shift+F the Search tab, Ctrl+G the
graph (again to return), Ctrl+, opens Settings, Ctrl+S saves (edits also save
on their own two seconds after the first unsaved one), Ctrl+N creates a note,
F2 renames the open one, Ctrl+Q quits. A note opens in the vault's
`defaultViewMode` (editing unless it says `preview`). Every shortcut except
Ctrl+Q is an Obsidian command bound from its default hotkey, so the vault's
`hotkeys.json` rebinds or unbinds it. Right-click a file or folder in Files
for new note, new folder, rename, move, copy and delete; clicking a link to a
note that does not exist, or pressing Enter in the switcher on a name nothing
matches, creates it. In the graph: wheel zooms, drag pans, drag a node to
move it, click a node to open it, Ctrl+0 refits the view.

## Vault Git

Open a vault at the root of an existing Git worktree. The command palette offers
**Git: Copy status**, **Git: Copy diff**, **Git: Commit all changes**, **Git: Pull**,
**Git: Push**, and **Git: Commit and sync**. Copy diff includes staged and unstaged
changes to tracked files. Commit and sync stages and commits changes, pulls from
the branch's upstream, then pushes. Git uses the existing repository configuration
and credentials. Add files such as local workspace state to `.gitignore` before
using Commit all changes if they belong only on the current machine.

**Git runs only where it is allowed on this machine.** Git runs programs that a repository's own
files name (hooks, filters, the ssh command, credential helpers), and a vault received from
somebody can bring all of that. So the first Git command in a vault asks, and auto-sync does not
start before the answer: a vault that is set to it opens with a notice instead. **Git: Allow Git in
this vault...** asks without running anything, and **Git: Stop allowing Git in this vault** takes
the answer back. The answer is per machine and folder, never in the vault; the rules are in
[[Specification#Vault Git (Scoria's own)]].

A folder in the vault that holds something named `.git` (a clone among the notes, a submodule) is
left out as a whole: Commit all changes and Commit and sync name it in their notice and record
neither a new commit of it nor edits to files in it, tracked before or not, and Git runs nothing in
it. Commit those from a terminal, or add the folder to `.gitignore` to have it no longer named.
Pull and sync refuse a merge where both sides moved such a repository. Git 2.27 or later is needed.

A new `std::process::Command::new` fails CI's clippy (`clippy.toml`): each known one carries an
`allow` with its reason. Git is started by `scoria_git` alone, with a `Permit`.

Enable periodic commit and sync in a vault's local repository config and reopen
the vault to apply the setting:

```sh
git config --local scoria.autoSyncMinutes 15
```

Set the interval to `0` and reopen the vault to disable it. Scoria reads the setting itself, without
running Git. Pull can merge divergent
branches. If a merge conflicts, nothing is pushed and the notice names the first three files in
conflict. Resolve them and commit in a terminal, or undo the merge there with `git merge --abort`,
before running sync again. (Until 2026-12-27 the notice gave no reason: Git tells of conflicts on
its standard output, and only the standard error was shown. Any other failure that Git tells of
there alone is now shown from there.)

## Releases

`.github/workflows/release.yml` and `.forgejo/workflows/release.yml` both fire on a `v*` tag. Cut a
release by bumping `version` under `[workspace.package]` in the root `Cargo.toml`, committing that,
then tagging and pushing to both remotes:

```
git tag -a v0.1.0 -m "Scoria 0.1.0"
git push origin v0.1.0 && git push forgejo v0.1.0
```

Either workflow refuses to build when the tag and the workspace version disagree, since the archive
is named from the tag and the binary reports the manifest version. GitHub builds
`x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` — one archive per
target, plus `SHA256SUMS` over all of them — and publishes with `gh release create`. The homelab
Forgejo runner has only the Linux container (see [[#Environment]] and `ci.yml`), so it
builds the x86_64 Linux archive and creates the release through the instance API with the token
Forgejo Actions injects for the run. Release notes on both are the commit subjects since the
previous tag. A tag with a hyphen in it, `v0.2.0-rc1`, is published as a prerelease.

Both builds pass `--locked`, so `gpui` and everything under it come from `Cargo.lock`.

Both workflows sign `SHA256SUMS` with GPG when the repository holds the maintainer's key as the
secrets `GPG_SIGNING_KEY` and `GPG_PASSPHRASE`; without them the release is published unsigned and
its notes say so. The key is `69BF AA44 7DAC E6C3 EF02  6CBA 4EA6 7A61 88DA 92BD`, `ragtux
<ragtux@outlook.com>`, the same ed25519 key that signs the commits here, published on
keys.openpgp.org and named in the README.

What the forges hold is **only its signing subkey**, exported with
`gpg --armor --export-secret-subkeys <fpr>` rather than `--export-secret-keys`: the certify key
stays on the development machine, so a stolen CI secret can sign a release but cannot make new
subkeys, certify another identity, or revoke anything. The primary key is certify-only to begin
with, so the workflow's `--local-user <primary fpr>` resolves to the signing subkey on its own and
needs no change. Set the pair on GitHub with
`gpg --armor --export-secret-subkeys <fpr> | gh secret set GPG_SIGNING_KEY` and
`gh secret set GPG_PASSPHRASE`, and on Forgejo by `PUT`ting `{"data": "<value>"}` to
`/api/v1/repos/ragtux/scoria/actions/secrets/<name>` with the token in
`~/.config/forgejo/token`. Rotating the subkey is the whole recovery procedure if a forge is ever
compromised, and it invalidates nothing already signed. The GitHub workflow also attaches
[build provenance attestations](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations)
to every archive, which need no secret: `gh attestation verify <archive> --repo ragtux/scoria`
confirms the archive came out of this workflow at that commit. Private vulnerability reporting is
enabled on the GitHub repository, and `SECURITY.md` at the root is the policy.

> [!warning] The macOS binary is untested, and Windows is only smoke-tested
> CI builds the app on all three runners and launches it (below), but the runners have no real
> GPU. Nothing is code-signed or notarized yet, so macOS Gatekeeper and Windows SmartScreen will
> both object. Linux x86_64 is the build that runs on the reference machine; see
> [[#Windows smoke test, 2026-10-20]], [[#Windows smoke test, 2026-10-22]] and
> [[#Windows smoke test of gpui 0.3.0, 2026-12-11]] for what the Windows one was seen to do. A
> local macOS build, not the release binary, was run in
> [[#macOS smoke test of gpui 0.3.0, 2026-12-11]].

**The launch step.** `ci.yml` builds the app (debug) and `release.yml` the binary that ships,
and both then run `tools/ci/launch-check.sh` on each runner: `--help` and `--version` must print
into a redirected stdout (scoria.exe is a GUI-subsystem program, and the step runs under bash,
which waits for one where PowerShell would not), then
`crates/scoria-control/examples/launch_check.rs` starts the app on a throwaway vault with
`--control`, waits for the socket, opens a note, waits for three painted frames, checks `state`
names the note, and quits it over the socket, failing on a crash, a timeout or a non-zero exit.
On Linux the app runs on Xvfb with lavapipe and openbox — gpui's X11 backend maps its window but
never starts drawing without a window manager — and the screen is read back with `xwd` and must
hold more than 200 colors. Windows draws with WARP and macOS with the runner's virtual GPU, so
this catches a crash on start, not a fault on real hardware. Run it locally with
`tools/ci/launch-check.sh target/release/scoria` (on NixOS inside `nix-shell`, with `xvfb`,
`openbox`, `xwd` and `imagemagick` on the path, or `SCORIA_LAUNCH_DISPLAY=native` to use your own
display); `jig launch-check` builds the debug app and runs it.

The same script then runs `crates/scoria-control/examples/smoke_check.rs` (2026-12-25), which is
the only automated check of what the app crate does with a key or with another program's write:
that crate has no gpui test harness, and Ctrl+Q saving nothing shipped in every release until it
was driven by hand ([[#Unsaved canvas and base edits, 2026-12-24]]). It starts the app fifteen more
times (fourteen on Windows), each on a throwaway vault with a configuration folder of its own (`SCORIA_CONFIG_DIR`), and
reads the files from the disk itself:

| Check (`--only`) | Driven | Has to hold |
| --- | --- | --- |
| `quit-note` | a new tab, a note opened in it, `type`, and the quit key through `keys` at once | after the exit the note holds the typing and `workspace.json` names the note |
| `outside-change` | `type` on the first line, `write_file` changing the last | the merge notice, and the file holds both lines once the autosave has run |
| | `type` on the first line again, `write_file` changing the first | `state.kept` lists the note as `changed`, the conflict notice, the file is the written bytes |
| | the note's folder made read-only, the quit key | the "Do that again to lose them" notice, the process still there and answering, the file as written |
| | the folder writable again, `notice_action` `copy`, `quit` | `Shared 1.md` holds the edits, exit 0, the file still as written |
| `quit-canvas` | Select all, Right, and the quit key at once | after the exit the card's `x` in the file is right of where it was |
| `term-note` (Unix) | as `quit-note`, with SIGTERM sent to the process in place of the key | exit 0, the note holds the typing and `workspace.json` names the note |
| `config-outside` | `app.json` rewritten by the check itself, then `editor:toggle-readable-line-length` at once | the file is the other program's keys in their order with the one key changed, byte for byte |
| | `bookmarks.json` rewritten with one bookmark, then `bookmarks:bookmark-current-view` and Enter | both bookmarks, the outside one first with its unknown keys |
| | `hotkeys.json` rewritten with a binding for Toggle bold | `list_commands` gives the command that hotkey, without a restart |
| | the config folder listed at the end | no `*.scoria-tmp` left by the writes above, each a temporary file renamed over its target |
| `rename-typed` | `type`, then `workspace:edit-file-title` answered at once | the note open under its new name, saved, the file there holds the typing, no file at the old name and no copy |
| | `type`, then `file-explorer:move-file` answered at once | the same in the folder it moved to |
| | `type`, then the folder above it renamed in the Files view (Up to its row, F2, the name, Enter) | the same under the renamed folder, the old folder gone; after `quit` still so |
| `delete-typed` | `trashOption` `local` and `promptDelete` off, `type`, `app:delete-file` at once | `.trash/` holds the note with the typing, no file left at its name, nothing in `kept` |
| `pane-deleted` | a note in the right of two panes, the left one active, the note deleted by the check itself, then a mouse down and up low in the right pane | the process still there and answering, and the right pane's group active (the click landed); this click once panicked in `TextBuffer::line_range` |
| `rename-kept-canvas` | a card nudged, `write_file` changing the canvas, `workspace:edit-file-title` to `Plan` | `state.kept` names `Plan.canvas` and the canvas is still unsaved, no `Board.canvas`, the file the written bytes; `notice_action` `copy` writes `Plan 1.canvas` with the nudged card |
| `save-failed` | the note made read-only, `type` | `state.kept` lists it as `save-failed` with both buttons once the autosave fails, the file as it was |
| | the folder made read-only too, the quit key twice in one `keys` | the "Do that again to lose them" notice and the process still there |
| | both writable again | the note holds the typing by itself and counts as saved; `quit` writes no copy |
| `pane-reload` | `Alpha.md` in the left pane, `Beta.md` in the right, `alwaysUpdateLinks` on; F2, `Delta`, Enter in the right pane | `Alpha.md` holds `[[Delta]]`, and so does the left group's editor (`groups.items[].editor`) before any click |
| | `editor:focus-left`, Ctrl+End, `type` under the rewritten line (where a stale pane met a conflict and a refused save) | the file is the rewritten link with the typing under it, nothing in `kept`, no notice naming another program or saying "modified externally" |
| | `editor:focus-right`, a line appended to `Alpha.md` by the check itself | the left group's editor holds the line, clean, and the file is as written |
| `restricted-mode` | a vault that arrives with the test guest in it and enabled | the Restricted mode notice, no command of the plugin's, `state.vault.restricted_mode` true |
| | Settings from the keyboard: "Exit Restricted mode", Enter on the question (Cancel), then again with Tab first | nothing changed by Cancel; then the command is there and the enabled list is the bytes it was |
| | started again; "Turn on", then off once more | the command is there from the start, gone at once with "Turn on" |
| | the vault copied beside itself and the copy opened | the notice again and no command, though the first vault is allowed |
| `git-consent` | a vault that arrives with a `.git` folder asking for auto-sync and naming a hook and a file system monitor in the vault | the notice, `state.vault.git_allowed` false and `git_auto_sync` `waiting` |
| | `scoria-git:commit`, Enter on the question (Cancel) | as before, and no program of the vault's ran |
| | again with Tab and Enter in one `keys` | the question still open, the keyboard on Allow, nothing run |
| | Enter once it takes an answer | the commit made, its hook run, `git_auto_sync` `on`, the notice gone |
| | `scoria-git:withdraw`, `scoria-git:commit` | `waiting` again, and the question again |

The quit key is sent as `secondary-q`, which gpui resolves to Cmd+Q on macOS and Ctrl+Q elsewhere,
as the app binds it. Nothing waits a fixed time: each wait asks `state` or reads the file every
25 ms for up to 30 s and fails with what was there instead (the notices, `kept`, the file's
bytes). The read-only folder is tried, not assumed: after `chmod 555` (on Windows an `icacls`
entry denying everyone the right to add a file, since a folder's read-only attribute stops
nothing there) the check creates a file in it, and where that works (root, or a Windows runner
where the entry did not take) the refused quit is skipped with a `SKIPPED` line and the rest
runs. A merge is not taken in until a second after the other program's write and the autosave
runs two seconds after the first key, so `outside-change` cannot take under some two and a half
seconds; the three together took 3.7 s on the debug build under Xvfb and lavapipe here. With the
`cx.defer` of the Quit handler taken out again, all three fail: the note's bytes without the
typing and no `workspace.json`, the app gone with exit 0 where the refusal was to be, and the
card at `x` 0.

The five checks after `config-outside` came on 2026-12-26 for behaviours that had been driven only.
Each was shown to fail with what it guards taken out of a local build: `delete-typed` without
`save_before_delete` (the trashed note held the old bytes), `rename-kept-canvas` without
`kept_renamed` (`kept` emptied and the renamed file loaded in place of the nudge), `save-failed`
without `save_failed`'s record (no `kept` entry) and with `gives_way` ignoring `REFUSED_FOR` (the app
went at the second press), `rename-typed` without the `flush_save` before a rename and the editors'
`set_name` after it (`Renamed.md` without the typing and a `Typed 1.md` beside it; without `set_name` alone it passed,
the flush having put the typing on disk first), and `pane-deleted` with neither the emptying of
another group's editor on a deleted note nor `hit_row`'s line check (the panic; without the line
check alone it passed, the pane being empty by then, so the check fails only when both go). All
ten took 12.4 to 17.1 s in five runs in a row on the debug build here (the five before them 6.0 to
8.6 s of that), and 25.6 and 34.7 s with a release build of the app running beside them.

**The app's tests and lint.** The library job tests and lints every crate but the app
(`--exclude scoria`), since only the app job installs what gpui builds against. After the launch
the app job therefore runs `cargo test -p scoria --locked` and
`cargo clippy -p scoria --all-targets --locked`, under the workflow's `-D warnings`, on the Linux
and Windows runners (since 2026-12-25; before it no job ran the app crate's tests). They are
steps of that job, not a job of their own, so they fall under the required "App build and launch"
checks and reuse the dependencies it has just built: a separate job would build gpui a second
time for the same wall time and keep another cache of over a gigabyte per runner, in a repository
already past GitHub's ten-gigabyte cache limit. macOS is left out for now: its runners are the
scarce ones and its jobs the ones cancelled for capacity, and the tests have not been run there.
None of the tests opens a window, reads the clipboard or reaches the network. `jig ci` runs the
same cargo steps as the library job and these, without the launch.

**The build without plugins.** `crates/scoria` has one cargo feature, `plugins`, on by default: it
pulls in `scoria-plugin` (the wasmtime host) and gates it out of the app in some seventy places.
The other jobs all build with it on, so `ci.yml` has a third job, "App without plugins", that runs
`cargo clippy -p scoria --no-default-features --all-targets --locked` on the Linux runner alone,
under the workflow's `-D warnings`: it fails on a gate that no longer compiles and on code only
the host used. It checks and links nothing: the app job runs the app crate's own tests with the
feature on, and no CI job runs them without it. `jig clippy-no-plugins` is the same lint with the
warnings denied by `-- -D warnings`, and `cargo test -p scoria --no-default-features --locked`
runs the tests.

**Signing, when the certificates exist** (issue #55). macOS: `tools/macos-app/sign.sh` signs
`Scoria.app` with the hardened runtime and `tools/macos-app/entitlements.plist`, notarizes it
with `notarytool` and staples the ticket; the release's Package step runs it after `bundle.sh`,
and it does nothing unless these repository secrets exist: `APPLE_CERTIFICATE_P12` (the
Developer ID Application certificate with its key, exported as .p12, base64),
`APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (`Developer ID Application: <name>
(<team id>)`), `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_PASSWORD` (an app-specific password).
The release notes say the macOS app is signed when `APPLE_CERTIFICATE_P12` is set. None of it has
run: the entitlements (JIT for the plugin host, the microphone for the recorder) are to be
checked on the first signed build, and `Info.plist.in` still lacks `NSMicrophoneUsageDescription`.
Windows has no step yet, because how `signtool` gets the key depends on what is bought: since June
2023 an OV or EV code-signing certificate's key has to live on a hardware token or a cloud HSM,
so there is no .pfx to put in a secret. Azure Trusted Signing (an account, a certificate profile
and an app registration whose client id, tenant id and secret become secrets, used through
`azure/trusted-signing-action` after the build) or a CA's cloud signing service (DigiCert
KeyLocker, SSL.com eSigner) are the two shapes that work on a hosted runner; either signs
`scoria.exe` with `/fd SHA256` and an RFC 3161 timestamp before the Package step zips it.

### Windows smoke test, 2026-10-20

Cut with 0.2.0, on `w11`: Windows 11 Pro (build 26200), rustc 1.98.1 MSVC with the Visual Studio
2022 Build Tools and the cmake they bundle, an NVIDIA GeForce RTX 3060 beside the virtual display
adapter. `cargo build --release --locked -p scoria` compiles the pinned `gpui` revision clean in
3m18s, with no warning of ours; `gpui_windows` builds in place of the Wayland and X11 platform
crates. The binary opens `docs/scoria` and draws the shell: ribbon, file list, tabs, the
properties table, and the reading view with headings, wikilinks and lists. Nothing is written to
stderr.

One thing to know before trusting it: only the opening frame was checked. There is no control
socket on Windows — it is a Unix domain socket, and `--control` says so and carries on — so the
keyboard, editing and saving paths have not been driven there the way the Linux ones are. (Both
were put right two days later: [[#Windows smoke test, 2026-10-22]] and
[[#The control socket on Windows, 2026-10-22]].)

The window wore the desktop's own title bar on the day; see
[[#The hidden frame on Windows, 2026-10-20]] for the fix.

The app has to be started in the interactive session to draw anything: over SSH it lands in
session 0, where there is no desktop. A scheduled task created with `/ru <user> /it` runs it in
the logged-on session, and the same trick takes the screenshot. Point the task at
`powershell.exe -WindowStyle Hidden -File <script>` rather than a `.bat`, or its console window
stands in front of whatever is being photographed.

Beware the coordinates: the test machine is a 3840x2160 display at 150%, and a DPI-unaware caller
like `powershell.exe` is handed the 2560x1440 virtual desktop by `GetWindowRect` and `SetCursorPos`
while `CopyFromScreen` copies real pixels into a bitmap of the virtual size. A window centred by
Windows' own numbers therefore lands right of centre in the screenshot, and is clipped at its
right edge. The app itself is scaled correctly; only the measuring tape is confused.

### The hidden frame on Windows, 2026-10-20

The caption came back because `TitlebarOptions::appears_transparent` was left at its default.
`window_decorations` is the Linux question — Wayland and X11 answer whether the compositor handed
the frame over, and `Decorations::Client` is what the workspace looks for — but Windows has no
implementation of it at all and answers `Server` whatever it does. What the Windows backend reads
is `appears_transparent`: with it set, `WM_NCCALCSIZE` keeps the client area's top edge and the
title bar is gone, while the system keeps the drop shadow and the resize border outside the
window. So the hidden frame now asks for both, and `frameless` asks the platform the question it
can answer: the compositor on Linux, and on Windows what was asked for.

Drawing the row is only half of it. `start_window_move` and `show_window_menu` are no-ops on
Windows; dragging, double-click-to-maximise and the right-click window menu all come from the hit
test instead, by naming the empty part of the title row `WindowControlArea::Drag` so `WM_NCHITTEST`
answers `HTCAPTION`. The three window buttons name themselves `Min`, `Max` and `Close` the same
way and carry no click handler there: gpui performs the action on the non-client mouse-up, and
Windows 11 opens its snap layouts when the pointer rests on a button that answers `HTMAXBUTTON`,
which a click handler could never offer. Each button also needs `occlude`, or the caption hitbox
underneath wins the hit test and pressing a button drags the window.

Verified on `w11` by clicking the buttons through `SetCursorPos` and `mouse_event` from the
logged-on session: the window minimised, then maximised to the full work area, and the title row
holds the three buttons with no caption above it.

### Windows smoke test, 2026-10-22

Cut from `main` at bb888c1 (0.3.0) on `w11`, the same toolchain as above. A cold
`cargo build --release --locked -p scoria` took 14m50s this time, with no warning of ours. The
keyboard, editing and saving paths the 2026-10-20 run left untouched were driven from the logged-on
session with a PowerShell script: `SendKeys` for the keyboard, `SetCursorPos` and `mouse_event` for
the mouse, `CopyFromScreen` for the screenshots, and the script set per-monitor-v2 DPI aware with
`SetProcessDpiAwarenessContext` so `GetWindowRect` and the bitmap agree in real pixels — which is
the fix for the measuring-tape confusion above. The vault was a copy of `docs/scoria`, at 1400x900
logical and 150%.

Seen to work: the hidden frame with its three buttons, maximise to the full work area (3840x2088)
and restore; Ctrl+E between live preview and reading view; typing in live preview, which rendered a
wikilink and bold as typed and autosaved with the "saved" notice, keeping an LF file LF; a CRLF
file written from PowerShell kept CRLF, including the line Scoria inserted; Ctrl+O, Ctrl+P with its
hotkey labels, Ctrl+Shift+F with a click on a result opening the note at its line, a canvas with
cards and an edge, and the Settings modal on Ctrl+,; the watcher, which listed a note created
outside the app and reloaded an open tab whose file was replaced outside; Alt+F4, which exited
with nothing on stderr.

`cargo test --workspace` had never been run on Windows and did not compile: the workspace tests
imported the Unix `symlink`, and the registry round trip's fixture used `/v/two`, which Windows
does not count as absolute and so resolved against the current drive. Both are test-side and fixed
on the day; the symlink half of `vault_paths_cannot_leave_the_vault` skips on Windows without
Developer Mode (`CreateSymbolicLink` wants a privilege, error 1314). All 620 tests pass there now.

The control socket was ported the same day, see [[#The control socket on Windows, 2026-10-22]];
the PowerShell driver was a one-off in the session's scratch folder, and `scoria-mcp` now does its
job there.

### The control socket on Windows, 2026-10-22

Windows has had `AF_UNIX` since Windows 10 1803; what it lacks is the standard library's wrapper,
which only exists under `std::os::unix`. `uds_windows` is that wrapper over WinSock with std's own
API, and it was already in `Cargo.lock`. `scoria-control` now has a `net` module that re-exports
`UnixListener` and `UnixStream` from std or from `uds_windows`, and the app's `control.rs`, the
client and the MCP server's test fakes all take the two types from there, so nothing else about
the protocol changed: `--control <path>` is still a path, `bind` still refuses an existing file,
a stale one is still unlinked first, and a live one is still left alone.

Three things WinSock does differently, each caught by the client's own tests the first time they
ran there:

- Connecting to a socket file that does not exist is `ConnectionRefused`, not `NotFound`. The
  client hands back whichever it got; `scoria-mcp` already read both as "nothing is listening".
- A duplicated handle (`try_clone` is `WSADuplicateSocket`) keeps a receive timeout of its own.
  The client set the timeout on the writer and read from the clone, so `call_timeout` never fired
  on Windows; it now sets it on the handle it reads from, which on Unix is the same socket anyway.
- Reading from a connection whose peer hung up can fail with `ConnectionReset` instead of ending
  the stream. The app's server loop already returned on any read error; the test fakes now do too.

There are no mode bits to set on the socket, so the `0o600` step is Unix-only and the folder's
ACL is the whole protection: `scoria-mcp` keeps the socket in `%TEMP%\scoria\`, and the user's
temp directory is already theirs alone. `sun_path` is 108 bytes there as well, so the path has to
stay short.

In `scoria-mcp`, the shell form of `SCORIA_MCP_BIN` and the screenshot command run through
`powershell.exe -NoProfile -NonInteractive -Command`. There is no `exec`, so the pid the server
holds is the shell's, which waits for the app and ends with it; `quit` goes over the socket before
any kill, and a plain `.exe` path is the better setting on Windows. The default binary is
`target\release\scoria.exe`; the default screenshot is a PowerShell capture of the foreground
window inside DWM's visible frame (the process made per-monitor DPI aware first, so the rectangle
and the pixels agree); and `canonicalize`'s verbatim `\\?\C:\` answer is stripped before the vault
path reaches the app, or the app would title the window with it and write it into the vault
registry as a second entry for the same folder.

Driven on `w11` by piping a batch of JSON-RPC lines into `scoria-mcp.exe`: `scoria_launch` on a
copy of `docs/scoria` (the socket bound under `%TEMP%\scoria`, the index loaded), `scoria_state`,
`scoria_keys` with `ctrl-o`, `scoria_type` with `spec` landing in the switcher's input,
`scoria_screenshot` returning the window's pixels with the switcher open, and `scoria_quit`
exiting 0 and removing the socket file. The repository's `.mcp.json` wraps the binary in
`nix-shell` for the NixOS development machine, which Windows cannot run. Claude Code's local scope
outranks the project file, so on Windows the server is registered there instead, with no
environment at all so the `.exe` defaults apply:
`claude mcp add --scope local scoria -- Z:\repos\scoria\target\release\scoria-mcp.exe`.

### Windows smoke test of gpui 0.3.0, 2026-12-11

The bump to gpui 0.3.0 was run on Linux only, so the branch (`gpui-0.3` at b7eb9b3, 0.8.0) was
cut on `w11` the same day: Windows 11 Pro (build 26300), rustc 1.100.0 MSVC, the NVIDIA GeForce
RTX 3060 (driver 32.0.16.2147) beside the virtual display adapter, at 175%. The branch was cloned
to the local disk and built there, target directory included.
`cargo build --release --locked -p scoria` took 5m36s, and `cargo test --workspace --locked` ran
to the end with no failing test binary.

The app was started by hand on a copy of `docs/scoria-demo` at 1400x900 with `--control` naming
the socket `scoria-mcp` looks for (`%TEMP%\scoria\scoria-mcp.sock`), so the server attached to it
rather than launching its own. Seen to work:

- the hidden frame with its three buttons;
- live preview: typed bold and a wikilink rendered as typed and autosaved, and the LF file stayed
  LF;
- the wheel, which is gpui's `ScrollEvent` now, in the editor, the reading view and the canvas;
- a canvas with cards, images and edges, a PDF, display and inline math, and the graph;
- Settings, Help and a popout, each a window of its own, which is what `open_window` answering
  with a task changed;
- `window:zoom-in` and `window:reset-zoom` on the main window;
- quitting over the socket: exit code 0, and nothing on stderr but the socket's `listening` line.

Three things looked wrong and are not the bump's: the `main` build of the day does each of them
identically on the same vault. The canvas opens small and off-centre with edge labels larger than
the card text; in reading view the note's title stays at the top while the body scrolls under it;
and `window:zoom-in` scaled the main window (1.75 to 1.917) while an open popout stayed at 1.75.

The one difference seen from `main` is line wrapping in the backlinks pane: `main` breaks a line
between the two brackets of `[[` in places, and 0.3.0 keeps them together.

Not driven: a Mermaid diagram (the demo vault has none), a remote image, the title-bar buttons and
a window drag with the real mouse, and a second Settings command while the first window is still
opening.

### macOS smoke test of gpui 0.3.0, 2026-12-11

The same commit (`gpui-0.3` at b7eb9b3, 0.8.0) on a Mac: macOS 27.2.1 on an M4 Mac mini (Metal),
at 2x. The tree was exported to the local disk and
built there. `cargo build --release -p scoria` is refused by rustc 1.99.1, the stable this Mac had,
because `crates/scoria` asks for 1.100; with 1.100.1 it took 2m40s. `cargo test --workspace` was
not run.

`--synthetic 50000 --stress` ran its 600 steps and exited 0, beside the `macos-reopen` branch
(cf7f81d, still on the Zed pin) built the same way:

| | gpui 0.3.0 | Zed pin |
| --- | --- | --- |
| frames | 618 | 614 |
| shape, mean / max | 0.60 / 3.34 ms | 0.82 / 4.28 ms |
| parse, mean / max | 131.0 / 141.5 ms | 132.1 / 142.1 ms |
| edit to decoration | 150.4 ms | 154.0 ms |

Then the app was started on a copy of `docs/scoria-demo` with `--control` and driven over the
socket, and its window looked at. Seen to work:

- the hidden frame with the three traffic lights;
- notes in source mode, Live Preview and reading view, with Properties, the cover image and the
  backlinks pane;
- the canvas, both bases, the PDF, an SVG and a JPEG;
- typing into the editor, which autosaved;
- the command palette, the switcher, Settings, the graph and Search, each opened by its command;
- a resize through `window`;
- quitting over the socket: the process gone, the socket removed, and nothing on stderr but the
  socket's `listening` line.

The canvas opens small and off-centre here too, as [[#Windows smoke test of gpui 0.3.0, 2026-12-11]]
found on both builds.

Not driven: undo, the wheel and the real mouse, a popout, the window zoom, math and Mermaid, and
anything in `Scoria.app` beyond launching it.

## Reader (phase 2)

Started 2026-10-16, after the three spike gates passed. Gate: a daily user can
browse their real vault with no missing content. Passed 2026-10-16, see
[[#Reader gate, 2026-10-16]].

| Reader item | Status |
| --- | --- |
| Open a vault | done: scanned and indexed on a background thread, `.obsidian` config read |
| Files view | done: folder tree, folders first, collapse state, auto-reveal, attachments shown, unknown kinds hidden |
| Reading view | done for text content; see the list below |
| Backlinks | done: linked mentions with the source line, unlinked mentions (names and aliases in plain text outside links and code) |
| Outgoing links | done: resolved and unresolved links of the note, plus unlinked mentions of other notes in it |
| File watching | done: changed, added, removed and moved files re-index in place, links re-resolve, panes and search refresh, an open note reloads keeping its scroll position |
| Outline | done: click scrolls to the heading |
| Tags | done: vault-wide counts merged across inline and frontmatter tags |
| Search | done: full query grammar with Obsidian's explain labels, results grouped per file with context, click opens at the line, the header's four controls, the six sort orders and Copy search results, see [[#Search pane, 2026-10-22]] |
| Quick switcher | done: fuzzy over names, aliases and paths, recent files first, unresolved targets shown as not created; Enter on one creates the note |
| Graph | done: global and local graphs, filters, color groups, forces and display settings from `graph.json`; zoom, pan, drag, hover, click opens |
| Command palette | done: Obsidian's command names and hotkeys, pinned commands from `command-palette.json`, this session's recent commands first; lists only the commands Scoria can run |
| Settings, read-only | done: General, Appearance, Interface, Editor, Files and links, Hotkeys, Core plugins, Community plugins and the Quick switcher and Command palette plugin tabs, every value from `.obsidian/`; nothing was written in this phase (the tabs write since phase 3, and the Command palette tab adds, removes and reorders its pinned commands since 2026-12-25, see [[Specification#Observed pinned commands in Settings, Obsidian 1.15.1]] and [[#Pinned commands in Settings, 2026-12-25]]) |

## Writer (phase 3)

Started 2026-10-17. Gate: the vault round-trips byte-identical after a week
of mixed use in both apps. The gate run opened on 2026-10-18, see
[[#The gate run opens, 2026-10-18]], and the week itself starts 2026-11-04 —
the sheet, the log and the day's procedure are [[Writer gate run]], see
[[#The gate week starts, 2026-11-04]]. **The week ran 2026-11-04 to
2026-11-09 and the gate passes**: every byte that moved in the gate vault is a
person's edit in one of the two apps, see [[Writer gate run#The verdict, 2026-11-09]]
and [[#Day 7, the week closes, 2026-11-09]].

| Writer item | Status |
| --- | --- |
| Source mode | done, see [[#Source editor, 2026-10-16]] |
| Live Preview | done, see [[#Live Preview, 2026-10-16]] |
| File operations and link rewriting | done, see [[#File operations, 2026-10-17]] |
| Tables (editing) | done: the sixteen commands and editable cells, see [[#Table editing, 2026-10-18]]; the cell keyboard, the inline title, the row and column handles and the "+" bars, to the 2026-11-08 probes, see [[#Live Preview tables, driven, 2026-11-08]] |
| Properties | done, see [[#Properties, 2026-10-18]] |
| Autocompletion | links, headings, aliases, embeds, tags and block references, see [[#Autocompletion, 2026-10-18]] and [[#Block references, 2026-10-18]] |
| Templates | done: the three commands and the chooser, see [[#Templates, 2026-10-18]] |
| Daily notes | done: today's note, the template and stepping between them, see [[#Daily notes, 2026-10-18]] |
| File recovery | out of phase 3: Obsidian keeps its snapshots in IndexedDB outside the vault, so it cannot affect the gate |
| Writing settings back | done for every control Obsidian itself offers as one, see [[#Settings writing, 2026-10-18]], [[#Settings dropdowns, 2026-10-18]] and [[#Settings sliders and text fields, 2026-10-18]] |
| Round-trip harness | done, see [[#Round-trip harness, 2026-10-18]] |
| Canvas writer | done: the bytes Obsidian writes on an edited save, see [[#Canvas writer, 2026-10-19]]; the canvas view saves through it |
| Canvas view | done: a `.canvas` opens in the main area, pans, zooms, selects, moves, resizes, draws edges, colours, groups, copies, pastes and undoes, cards are typed into, the menus, controls and commands are Obsidian's, and it autosaves in Obsidian's bytes, see [[#Canvas view, 2026-10-21]] and [[#Canvas view, measured, 2026-10-21]]; the Canvas plugin's settings act on it (snapping to the grid and to cards, the wheel, Ctrl+drag, card names, the zoom threshold, where a new canvas goes), see [[#Canvas settings, 2026-11-16]] |
| Tab groups | done: Split right, Split down, the four focus commands, draggable dividers and `workspace.json`'s `main` tree, see [[#Tab groups, 2026-10-20]]; tabs drag between groups and onto split edges, see [[#Dragging tabs, 2026-10-21]]; the strip's hover is Obsidian's inner box, see [[#Tab hover, 2026-10-22]] |
| Bookmarks | done: the pane, the seven commands and `bookmarks.json` in Obsidian's bytes, see [[#Bookmarks, 2026-10-20]] |
| Files header | done: New note, New folder, the six sort orders, Auto-reveal current file and Expand all / Collapse all, see [[#Files header, 2026-10-21]]; the tree takes the keyboard, see [[#Explorer keyboard, 2026-10-21]], and a row renames on the row rather than in a dialog, see [[#The file tree renames on the row, 2026-11-05]] |
| Folding | done: headings and list parents fold in Live Preview and source mode, headings collapse in the reading view, the five `editor:*fold*` commands run, and the record lives outside the vault, see [[#Folding, 2026-10-26]] |
| Editing commands | done: the insert-block commands, the checklist cycle, Mod+L on a line without a box, the six highlight colours, Clear formatting, per-line inline toggles, the one auto-pair rule and Shift+Tab's column arithmetic, all to the 2026-10-25 probes, see [[#The settled editing commands, 2026-10-26]] |
| The gate itself | open: the harness passes on the real vault (sixteen properties, green 2026-11-05), and the week of mixed use is running on the gate vault with `docs/scoria` watched beside it — days 1, 2 and 3 all pass: day 2 caught an inverted `alwaysUpdateLinks` default and proved the two apps' link rewriters byte-identical, and day 3 brought the first `types.json` in Obsidian's bytes, which showed Scoria's writer leaving out the three seeded defaults (fixed, with Move row up hidden in the first body row as Obsidian 1.15.0 hides it), see [[Writer gate run#Day 3, 2026-11-08]]. Day 4 passes too (2026-11-09): all six suggesters, templates and daily notes in both apps, and the harness has its first `templates.json` and `daily-notes.json` — written by Scoria, rewritten by Obsidian the same night with Scoria's bytes kept, see [[Writer gate run#Day 4, 2026-11-09]]. Day 5 passes (2026-11-09): both canvases over the socket, and Obsidian 1.15.0 kept Scoria's edited-save key order byte for byte, so the canvas writer is a fixed point of Obsidian's; the one divergence was the view's, a dragged card now rises to the end of the array as Obsidian's does, see [[#Day 5, a dragged card rises, 2026-11-09]]. Day 6 passes (2026-11-09): every editing command and the five fold commands over the socket, then the same lines by hand in Obsidian — three shared gestures byte-identical and two Scoria's to fix (a bold over whole bullet lines wraps after the marker; a numbered toggle counts per depth), see [[#Day 6, the marker stays outside the bold, 2026-11-09]]. The prompt day 2's fix made reachable is now Obsidian's three buttons, and its "Always update" gives the harness its first path to an `app.json` holding `alwaysUpdateLinks`, see [[#The third button on the rename prompt, 2026-11-05]]. The sheet and the log are [[Writer gate run]], see [[#The gate week starts, 2026-11-04]] and [[#Day 2, files and links, 2026-11-05]] |

## Parity (phase 4)

Started 2026-10-21 with the canvas. Gate: the core plugins a vault actually
uses behave as Obsidian's do.
The gate's run, its sheet and its log are in [[Parity gate run]].
The gate passed on 2026-12-11 ([[Parity gate run#The verdict]]).

| Parity item | Status |
| --- | --- |
| Canvas | done: the view and the writer, see [[#Canvas view, 2026-10-21]] and [[#Canvas writer, 2026-10-19]] |
| Bases: the format | done: parsed, modelled and written back in Obsidian's own bytes, `scoria-formats::base` |
| Bases: the expression language | done: the parser and the evaluator, held to 277 parse trees and 1044 evaluated statements, see [[#Bases evaluator, 2026-10-25]] |
| Bases: the table view | done, read-only: a `.base` opens on its table, see [[#Bases table view, 2026-10-25]]; the ribbon's button creates one |
| Bases: the rest of the view | done: the cards, list and kanban layouts, the toolbar's six panels, editing through the table, the five `bases:*` commands beyond `new-file`, and an embedded `![[x.base]]`, see [[#Bases: the rest of the view, 2026-10-25]]; the toolbar and panels rebuilt to the 2026-11-01 record, see [[#The Bases toolbar and its panels, 2026-11-01]]; the embed as the live view and the leaf's chrome, see [[#The embedded base and the base leaf's chrome, 2026-11-01]]; the header, summaries, cells and keyboard, see [[#The column header, summaries, cells and the table keyboard, 2026-11-01]]; the kanban's drags and menus, see [[#The kanban board, 2026-11-02]] |
| PDF | done: a `.pdf` opens in a viewer with Obsidian's toolbar, sidebar and find bar, `![[x.pdf]]` embeds and canvas file cards draw the same viewer, see [[#PDF view, 2026-10-26]]; text selection and its copies, `#selection=` links, two-page spreads, Adapt to theme and the password prompt landed 2026-11-15, see [[#PDF selection, spreads, themes and passwords, 2026-11-15]] |
| Math | done: `$x$` and `$$x$$` typeset on a KaTeX-compatible engine and painted natively in reading view, Live Preview and the math block widget, see [[#Math, 2026-10-26]]; MathJax-only syntax shows as source in red |
| The themes subset, URI and CLI | the URI landed 2026-11-02 (see [[#Four small entries and a URI, 2026-11-02]]); the theme registry, the CSS loader, the Appearance tab's pickers and syntax highlighting all landed 2026-11-02, and the Bases, canvas, graph and PDF chrome was repointed to its own tokens 2026-11-04, see [[#The theme registry, 2026-11-02]], [[#The plugin chrome repointed, 2026-11-04]], [[#The Appearance tab's pickers, 2026-11-02]], [[#Syntax highlighting, 2026-11-02]] and [[Theming#Progress]] — the subset is done, and highlighting was widened to 85 languages on 2026-11-04, to 171 on 2026-12-24 and to 184 with the templating hooks the same day, see [[#Syntax highlighting breadth, 2026-11-04]], [[#Syntax highlighting's long tail, 2026-12-24]] and [[#The templating hooks and the flair names, 2026-12-24]]; the command line and the desktop entry landed 2026-11-02, see [[#The command line, 2026-11-02]]; the rest of the Appearance tab — the three font pages, "Quick font size adjustment" and "Custom app icon" — landed 2026-11-04, see [[#The font pages, quick font size and the app icon, 2026-11-04]] |
| Page preview | probed 2026-11-11 on macOS, see [[Specification#Observed page preview, Obsidian 1.15.0]] and [[#Page preview, the probe, 2026-11-11]]; step 1 landed the same day — the popover over links in the reading view and both editing modes, see [[#Page preview, step 1, 2026-11-11]]; step 2 the same day — the tab header and the Files, Bookmarks, Backlinks, Outgoing links and Outline rows, see [[#Page preview, step 2, 2026-11-11]]; step 3 the same day — nested popovers and the click that makes one an editor, see [[#Page preview, step 3, 2026-11-11]]; step 4 the same day — the Bases and Graph sources, the second-link timing and "Click to create", from a second probe pass, see [[#Page preview, step 4, 2026-11-11]] — done; the "Properties view" source followed with the editable File properties pane, see [[#The File properties pane, 2026-11-16]] |
| The File properties pane | done 2026-11-16: edited through Live Preview's property editor, closable from its tab's menu and with Mod+W, Add alias from Source mode lands in it, its links preview, see [[#The File properties pane, 2026-11-16]] and [[Specification#Observed File properties pane, Obsidian 1.15.1 (installer build 1.13.7)]] |
| Mermaid diagrams | done 2026-11-15: laid out by limu (a Rust port of Pele, the renderer Obsidian bundles) and painted natively in the reading view, Live Preview, embeds, hover previews and Export to PDF, see [[#Mermaid diagrams, 2026-11-15]] and [[Specification#Observed Mermaid diagrams, Obsidian 1.15.1]] |
| Slash commands | done 2026-11-11: probed in a headless sway and built on the autocompletion popup, see [[#Slash commands, 2026-11-11]] and [[Specification#Observed Slash commands, Obsidian 1.15.0]] |
| Canvas embeds, audio and video | 2026-11-15: `![[x.canvas]]` is the canvas's minimap as Obsidian draws it, audio plays in a tab and embedded, video is a card with "Open in default app" (no pure-Rust decoder is credible yet), see [[#Canvas embeds, the audio player and video, 2026-11-15]] and [[Specification#Observed canvas embeds, audio and video, Obsidian 1.15.0]]; the player's volume slider, playback speed, Space, one player per embed and Live Preview's margins landed 2026-11-16, see [[#The audio player's extras, 2026-11-16]] and [[Specification#Observed audio player extras, Obsidian 1.15.1]] |
| Paste and drop | done 2026-11-15: pasted HTML as Markdown, clipboard images and files saved as attachments, files dropped from a file manager, see [[#Paste and drop, 2026-11-15]] and [[Specification#Observed HTML paste and file drops, Obsidian 1.15.0]] |
| Spellcheck | done 2026-11-15: probed in a headless sway, then `scoria-spell` (spellbook, a bundled `en-US`), squiggles in both editing modes, the corrections and "Add to dictionary" in the editor menu, the custom dictionary page and the languages row, see [[#Spellcheck, 2026-11-15]] and [[Specification#Observed spellcheck, Obsidian 1.15.0 (installer build 1.13.7)]] |
| Excluded files | done 2026-11-16: `userIgnoreFilters` matched as Obsidian 1.15.1 does and applied to search, the graph, unlinked mentions, the switcher, link autocompletion, the Tags pane and Bases; the Settings row edits it, see [[#Excluded files, 2026-11-16]] and [[Specification#Observed Excluded files, Obsidian 1.15.1]] |
| Some HTML in notes | 2026-11-15: `<sup>`, `<sub>`, `<small>` and `<big>` at their size and baseline, an inline `style`'s colour, background, weight, slant and line, and a raw table's `colspan`, `rowspan` and `<caption>`, see [[#Some HTML in notes: scripts, inline styles and spanned tables, 2026-11-15]]; 2026-12-24: `<samp>` and `<tt>` monospace, `<var>` italic, `<kbd>` and HTML `<code>` at the code size, and `var(--…)` colours read from the theme, see [[#Some HTML in notes: samp, tt, var, the code size and var() colours, 2026-12-24]]; 2026-12-24: the reading view drops an inline `<script>` or `<style>` with its content and unwraps an unknown tag, as the sanitizer does, see [[#The reading view's HTML sanitizer, 2026-12-24]] |
| Settings rows and small gaps | done 2026-11-16: Show tab title bar and Always focus new tabs acted on, Ctrl+Enter in an extraction prompt, File recovery's View and Clear, and a file picker for the template rows, see [[#Tab title bar, new-tab focus, extraction Ctrl+Enter, File recovery's buttons and the template picker, 2026-11-16]] and [[Specification#Observed tab title bar, new-tab focus, extraction Ctrl+Enter, File recovery's buttons and the file picker, Obsidian 1.15.0]] |
| Bases cell ranges and the Search result menu | done 2026-11-16: ranges by Shift and Ctrl+A, copied as tab-separated text, pasted over and emptied; a file row's and a match line's right-click menus, see [[#Bases cell selection and the Search result menu, 2026-11-16]], [[Specification#Observed Bases cell selection, Obsidian 1.15.1]] and [[Specification#Observed Search result menus, Obsidian 1.15.1]] |
| Bases cell undo | done 2026-11-16: Ctrl+Z and Ctrl+Shift+Z over a paste, a Delete, a typed cell and a checkbox, one step per action, the selection put back, an open note's history taking the writes; see [[#Bases cell undo, 2026-11-16]] and [[Specification#Observed Bases cell undo, Obsidian 1.15.1]] |

| New folder and the file pickers' order | done 2026-11-16: New folder makes `Untitled` and renames it on the Files row, a click away commits a row rename, and the template pickers list in `vault.getFiles()` order, see [[#New folder and the file pickers' order, 2026-11-16]] and [[Specification#Observed New folder and the file pickers' order, Obsidian 1.15.0]] |
| The local graph pane | done 2026-11-22: `graph:open-local` splits the main area with a `localgraph` tab linked to the note's tab (the leaves' `group`), as Obsidian 1.15.1 does, following that tab's file; a right-dock `localgraph` leaf from `workspace.json` follows the active file; both keep their Depth, direction toggles and every other setting in the leaf in Obsidian's bytes, see [[#Local graph pane, 2026-11-22]] and [[Specification#Observed local graph pane, Obsidian 1.15.1]] |
| A full path in the template pickers | done 2026-11-22: a query is fuzzy-matched against the whole path, `.md` included and case ignored, and only the shown part is highlighted, as Obsidian 1.15.0's template pickers do; Merge file and the quick switcher keep their own matchers, see [[#A full path in the template file pickers, 2026-11-22]] and [[Specification#Observed a full path typed into the file pickers, Obsidian 1.15.0]] |
| Add alias in reading view | done 2026-11-22: `markdown:add-alias` runs in reading view, typing into the reading view's own properties block when properties are visible and into the File properties pane otherwise, written on Enter or blur, see [[#Add alias in reading view, 2026-11-22]] and [[Specification#Observed Add alias in reading view, Obsidian 1.15.0 (installer build 1.13.7)]] |
| Properties in reading view | done 2026-12-24: the reading view's block is Live Preview's widget, keys, values, the type menu, pills, checkboxes and Add property edited through the editor holding the note in Live Preview's bytes, see [[#Properties edited in reading view, 2026-12-24]] and [[Specification#Observed properties-in-reading-view behavior, Obsidian 1.14.4]] |
| Copy path's submenu | done 2026-11-22: as Obsidian URL, from vault folder and from system root, with their notices, on Search results, the Files view (two rows on a folder), the tab and view headers, a wikilink's editor menu, Backlinks rows and reading-view links; a Bases row keeps the flat row, see [[#Copy path's submenu on every file menu, 2026-11-22]] |
| Link with tab | done 2026-11-22: **Link with tab...** and **Unlink tab** after Pin on every tab menu, the pick of the tab to link with (the target group washed in the accent, a press of any button links, the source or outside ends it), the link icon in the tab header, and linked tabs following each other's files both ways on the leaves' `group`, as Obsidian 1.15.1 does; Pin pins the whole link and a restored link settles on its last tab, see [[#Link with tab, 2026-11-22]] and [[Specification#Observed Link with tab, Obsidian 1.15.1]] |
| Open linked view | done 2026-11-22: the tab menu's (and a base's More options') Open linked view, five rows on a note and Open backlinks elsewhere; each opens a Backlinks, Outgoing links, File properties or Outline leaf of the main area linked to the note's tab, below or right of it as Obsidian 1.15.1 does, following that tab and keeping its own state in the leaf in Obsidian's bytes; `backlink:open-backlinks`, `outgoing-links:open-for-current` and `outline:open-for-current` open the same view unlinked, see [[#Open linked view, 2026-11-22]] and [[Specification#Observed Open linked view, Obsidian 1.15.1]] |
| Accessibility | started 2026-12-24: gpui 0.3.0's AccessKit tree read and checked through AT-SPI, Obsidian 1.15.1's tree probed four times; the ribbon and the pane headers' buttons have roles, names and a click, every text field is a text field with its text, caret and the focus, and the panes' trees are trees with the keyboard's row as the focus; since 2026-12-25 the command palette, the quick switcher, the choosers and the editor's suggestion popup are list boxes of options, the highlighted row the focus wherever a field drives the list, the tab headers are tab lists of tabs with the active one selected, the prompts, the open-link question, Settings and the palettes are modal dialogs, and a notice is announced as a polite live region, and (third pass, 2026-12-25) the nine remaining titled modals are dialogs and the Files header, the view header, the sidebar toggles and "Clear search" are named buttons, and (fourth pass, 2026-12-25) Settings' sections are a tab list and every setting row's control, there and in the modals, is a switch, a combo box, a slider, a field or a button named by its row, which Obsidian's are not; the note is still silent, and on Linux AccessKit's adapter drops a row's level, expanded state and set size, see [[#Accessibility, the lists, the tabs, the modals and the notices, 2026-12-25]], [[#Accessibility, the focus and the trees, 2026-12-24]], [[#Accessibility, the ribbon first, 2026-12-24]], [[Accessibility]] and [[Specification#Observed accessibility tree, Obsidian 1.15.1]] |

### Image embeds in headings, cells and callout titles, 2026-12-24

GitHub issue #57's last unmeasured cases: an image embed in a heading, a table cell and a
callout's title. Scoria had drawn the picture there since 2026-12-11, on the strength of the
corpus's `<p>` rather than a measurement. The truth on `main` first, as tests over the reading
model, Live Preview's widgets and a heading's Live Preview line: `![[pic.png]]`,
`![[pic.png|100]]`, `![alt](pic.png)` and `![](https://…)` were already each the picture, at
its own or hinted size, in every one of the three places and in both views, and a heading that
is only a picture was the picture.

**The probe.** `tools/obsidian-probe/embeds-headings-cells.mjs` on Obsidian 1.15.1 (the window
title at the start and the end of the run) in a private headless sway with its own data folder
(`updateDisabled`), raw results in `results/2026-12-24-embeds-headings-cells.json`, see
[[Specification#Image embeds in headings, table cells and callout titles, Obsidian 1.15.1]].
Obsidian agrees with Scoria everywhere but one place: the reading view, the table widget and the
callout widget stand the picture's foot on the text's baseline, and a cell's `\|100` is the
sized picture while an unescaped `|` cuts the cell, as Scoria's parser does. But in a Live
Preview **line** -- a heading's and a paragraph's alike -- the picture is `vertical-align:
bottom`: its foot is on the line's foot, the text's baseline the room under a baseline above it,
and the line exactly as tall as the picture (60 for a 60 px picture in a 24 px line, a 10 px one
leaving the line 24). Scoria stood it on the baseline and grew the line by that room too (66).

**The change.** `shape_display` grows a line with pictures to the tallest picture's height
(`picture_lift`), and the paint stands every picture on the row's foot, as the missing-image
box already stood. Held by `a_live_preview_line_is_as_tall_as_its_tallest_picture`, with
`every_image_spelling_is_a_picture_in_headings_cells_and_callout_titles`,
`live_preview_pictures_in_headings_cells_and_callout_titles` and
`a_heading_line_draws_every_image_spelling` pinning what was already right.

**Checked in the app**, a debug build on the probe's fixture vault in a private headless sway,
screenshots by grim: in Live Preview the paragraph's, the headings' and the 20 x 10 picture's
feet on the line's foot with the words standing a little above it, the table's pictures on the
baseline; in the reading view every picture's foot on the baseline. The remote image was not
served during that run, and the callouts were below the fold of both screenshots. **Not
checked**: Windows and macOS; a note embed in a heading or a cell (still the link to it, not
probed); Live Preview still grows every wrapped row of a line with a picture, where Obsidian
grows only the row it is on.

### The round-trip harness over every vault here, 2026-12-24

GitHub issue #4 asks for the Writer harness over more real vaults. It ran, release build, over
a throwaway copy of each in a temporary folder (the folders themselves were only read), on
every vault on this machine:

| Vault | Notes | Canvases | Bases | `.obsidian` files | Result |
| --- | --- | --- | --- | --- | --- |
| `docs/scoria-demo` | 28 | 1 | 2 | 4 | 25 passed |
| `docs/scoria` | 12 | 0 | 0 | 5 | 25 passed, 36 s |
| the corpus vault | 1009 | 0 | 0 | 4 | 25 passed |
| a private vault | 60 | 3 | 2 | 17 | 25 passed |
| its newest gate snapshot | 60 | 3 | 2 | 16 | 25 passed |
| a private vault | 120 | 3 | 2 | 1 (`workspace.json`) | 25 passed |
| a private vault | 3756 | 60 | 35 | 1 (empty) | 8 failed, then 1 |

The two larger private folders hold far more than notes, so their copies took only what the
harness reads: `.md`, `.canvas`, `.base` and the top of `.obsidian`. The 60-note vault is the
first to bring a `command-palette.json`, and it round-trips. The 3756-note one is mostly files
no person wrote as notes (READMEs, generated test inputs, this repository's own fixtures among
them), which is what made it worth running: it has the shapes a curated vault does not.

**One real byte loss.** A lone `\r` right before a CRLF ending, in a file whose endings are
mostly LF (`line\r\r\n`), lost its `\r` on the first save after an edit: `FileText::parse` takes
the ending's `\r` and leaves the line's, so the text holds `line\r\n`, and an LF join wrote
exactly that, which reads back as the ending. `FileText::join` now writes such a line with its
CRLF (`line\r\r\n`), the only spelling that keeps the line's `\r`; every other line still takes
the dominant ending. Held by `a_lone_carriage_return_survives_an_edited_save` and two fixture
notes, `Lone cr.md` and `Cr before crlf.md`. A lone `\r` stays a character of its line in
Scoria, where CodeMirror's default splitting would make it a line break; the bytes are what the
gate holds, and they are kept either way.

**One write that could never happen.** A zero-byte config file (that vault's
`core-plugins.json`) was invalid JSON to `Vault::read_config`, so it read as defaults, and
`write_config` refused it as unparseable, so no Core plugins toggle could ever be saved to that
vault. An empty file holds nothing a write could lose: it reads as missing now and takes a
write as a new file would, a lone byte order mark kept
(`an_empty_config_file_reads_as_missing_and_takes_a_write`). The harness reports such a file
instead of failing on it, as it already did for an empty canvas or base.

**Three of the harness's own readings**, which looked like writer failures:

- *The buffer holds no `\r` at all.* Wrong for a lone one, which is the line's. It now holds
  that exactly the endings' `\r`s are gone.
- *Every cursor typed, counted by the word.* A cursor inside the note's own `mult|iple` splits
  one "multi" as it types another, so the count came up one short with every cursor having
  typed. The expected text is built instead (`Inside a word.md` holds the case).
- *A canvas rewrite may only move keys.* Reading a file also moves its groups to the front of
  `nodes` (Obsidian's order, `scoria-formats::canvas`), so a canvas written with a group after
  other nodes, by a plugin, a script, or the API before the file was read, failed. That one
  reordering is allowed now, and `api.out.canvas` joins the fixtures to hold it.

**Left as it is:** the one failure still standing is `scoria-formats/tests/base/broken-filter.in.base`,
a probe *input* the 3756-note walk picked up from this repository. It quotes a scalar
(`'status !!! "done"'`) that Obsidian writes plain, which is what its `.out.base` records and
what the writer writes; `in_obsidians_base_form` cannot see an unneeded quote, and teaching it
would mean the harness judging plainness with the writer's own rule.

No vault here has BOM or CRLF notes a person made (the 60-note vault has neither), nor files
missing where links point beyond the small fixture's. Both shapes are fixtures now instead:
`crates/scoria-text/tests/real-shapes`, fifteen notes committed byte for byte and spelled out in
its `build.sh` (Notepad's mark with CRLF and no final ending, a mark before a properties block,
CRLF in a block, a table, a fence and a callout, endings that change mid-file, lone carriage
returns, a classic Mac file, and a hub of links to one note by four cases and to files that are
not there). The harness walks them with every other note and holds a task toggle, a property
edit, a table cell edit and three renames over them to the bytes each may change; none lost a
byte. They are built to what those editors write, not taken from a vault someone lived in, so
what is left of the issue is runs over more real vaults.

### Heading rename in properties, 2026-12-24

Rename this heading left every link to the heading in a note's properties pointing at the old
name: `heading_link_edits` walked the body's links and embeds and never `frontmatter_links`.
A probe first (`tools/obsidian-probe/rename-heading-frontmatter.mjs`, Obsidian 1.15.1 in a
private headless sway with its own `--user-data-dir`, see
[[Specification#Observed heading rename in properties, Obsidian 1.15.1 (installer build 1.13.7)]]):
Obsidian rewrites a property value that is one wikilink or one Markdown link to the heading,
by the body's rules (the alias kept, case ignored, a nested path left alone, `#` to a space,
`%20` in a bare destination), in the heading's own note and in every note linking to it, a
note linked only from its properties included. A link inside longer text, two links in one
value and an embed stay. It writes those notes by re-serialising the whole block: comments
dropped, quotes made double, flow lists made block lists, a CRLF block's inner lines made LF;
behind a byte order mark it leaves the block alone and puts the body's edit one character
early.

`frontmatter_heading_edits` (in `scoria-cache::links`, called from `heading_link_edits`, so
both the own note and the linking notes get it) takes the links from the parsed block: a
string value whose one inline, start to end, is a wikilink (not an embed) or an inline Markdown
link into the vault. Each that names the heading and resolves to the note is found again in
the YAML as a quoted scalar — the bytes right before and after it the same quote — and only
its subpath is replaced, which is the file rename's in-place edit narrowed to the subpath. So
comments, quoting, flow lists, key order, CRLF and a byte order mark stay as written: a
deliberate difference, the one the properties writer already makes.

One gap was left: Scoria's index listed only wikilinks in properties, so a note whose only link
to the heading was a Markdown link in a property was not among the backlinks the planner walks.
Closed the same day, [[#Markdown links in properties, 2026-12-24]].

Checked by five tests in `scoria-cache` over the probe's own notes: the linker's bytes for
`New`, the space rule for `Two#Words`, the own note's block with comments, single quotes and a
flow list, the note linked only from a property, and the CRLF and byte-order-mark copies.

### Unsaved canvas and base edits, 2026-12-24

Three ways an open canvas or base could lose work, noticed in review of the dropped save. Each was run
first in the debug build in a private headless sway over the control socket, on a scratch vault, a note
beside it as the control:

| Case | Before | Now |
| --- | --- | --- |
| Deleted outside under an unsaved edit | canvas and base let go of, the edit with them, no notice; the note kept its buffer | kept on screen under the note's line, not made again; put back, the file takes the edit |
| The canvas and the note open in its card both deleted | the card's edit lost, with a notice | the canvas stays with the card open |
| An earlier save put back outside | **base only**: the clean view went on showing the later save, and the next save, or one already waiting, wrote over the file. Canvas and note were right | the base reloads, or its save is refused |
| Edits kept over an outside change, then a note opened and the canvas or base again | the edits gone; the last notice said they were "still here" | still there |
| The same, then another canvas, base or note opened in place of it | the same | dropped, as before, and a notice says so |

A card's note was not lost when only its canvas was deleted: letting go of the canvas writes it.

- **Letting go** (`release_canvas`, `release_bases`) asks `keeps_edits`: edits that are in no file stay,
  as `release_buffer` keeps a dirty buffer, unless the user deleted that file here. With nothing open,
  `left_on_screen` picks the view that goes on being painted (`detached` names it, whatever its kind),
  and `holds_screen` keeps one that is behind another file from being painted over it. Such a view's
  save is still tried, against the same check, but no longer reports each refusal.
- **The base's last eight saves** are gone. They were kept so that a late event for an older save would
  not be taken for an outside write, but whoever compares reads the file at that moment, so an older
  event finds the newest bytes: eight saves in 0.2 s were not reloaded over without them. The canvas
  and the note only ever knew the last.
- **Dropping** is named wherever a view takes another file, a group closes or the vault is left or
  reloaded (`report_discarded`). Leaving a vault also empties the views, so that a file of the same
  name in the next one cannot meet the last one's edits.

Three tests hold the decisions; that the workspace asks them was driven only.

**The autosave's timer, 2026-12-25.** `schedule_save` started its two seconds again at every edit and
its comment called that Obsidian's way. It is not
([[Specification#Observed a file changed on disk under unsaved edits, Obsidian 1.15.1 (installer build 1.13.7)]]):
the save comes 2.0 s after the *first* unsaved change. Now an edit while a save is waiting starts
nothing, for the note, the canvas and the base alike, and so for a note in a canvas card and one edited
in a page preview, which share the rule and were not probed apart. A note typed into for five seconds
was on disk at 2.06 and 4.11 s, a canvas and a base edited every 0.3 s at 2.3 s; before, nothing was
written until the typing stopped.

A save now lands in the middle of typing, so each thing it could disturb was driven in the debug build,
over the control socket and a real input method in a private headless sway:

- 5 s of typing without a pause, two saves in it: no key lost, the caret after the last one, and one
  Ctrl+Z took the whole run back, as without a save.
- The link popup open over the save kept its rows and selection; a table cell stayed open and took the
  next key; a property field stayed open, and what was typed in it was not written until Enter.
- **An open composition is written half-typed**: `ni` was in the file while it was being composed, and
  `你好` two seconds after it was committed. It was so before after two idle seconds: a composition is
  in the note's text (a table cell's too), only a property field's is held back. It is kept so, because
  the next save puts it right and holding the save back would leave the typing before it unsaved for as
  long as the composition is open. The composition itself goes on through the save.
- **A card dragged while the save lands** is written where it is at that moment. One dragged back to
  where it began records no step, and until now nothing then wrote the file again; `Scene` remembers a
  save that caught an operation midway (`saved_midway`, tested).
- **The autosave says nothing.** Its `… saved` notice would have stood over the text for as long as one
  types; Obsidian shows none. Ctrl+S and the other asked-for saves still say it.

**A way out for kept edits, 2026-12-25.** A proposal: built, driven, and not yet agreed on. What it
does is in the paragraph "Scoria, with edits not yet saved" of
[[Specification#Observed Bases write behavior, Obsidian 1.14.5 (installer build 1.13.7)]]; this is how.

- **The merge** is `scoria_text::merge`. No crate in the lock file compares lines, and File recovery's
  "Show changes" had its own LCS, so that walk moved here (`line_steps`) and both use it. A run of
  changed lines that can slide (a blank line among blank lines) counts as touching every place it
  could be. The buffer keeps the text of the bytes last read or written (`disk_text`), where it had
  only a fingerprint, since that is what both sides are a change to. Line endings and the byte order
  mark are the outside file's. More than 4000 changed lines a side are one change, not compared.
  A review the same day found that the slide was not enough: a diff also chooses among equally short
  tellings that no slide reaches, and one merge in 110 of small texts with many repeated and blank
  lines came out as `git merge-file` calls a conflict or merges otherwise, or hung on which side was
  called ours. Now only a line that *every* longest common subsequence pairs the same way counts as
  untouched (`hunks`). Of 3.2 million random triples, the 964,478 that merge are all byte for byte
  git's clean merge.
- **What the review changed besides**, each reproduced first in the debug build. A save that ran out of
  disk left the file cut short, and the next save merged the cut as somebody's deletion:
  `write_no_follow` puts the old bytes back. A file written in parts was merged half and saved over
  while its writer went on: a merge waits until the file has been left alone for a second, for ten
  at most (`just_written`). A table cell is open for as long as the caret is in the table, and a merge
  waited for it with no notice and nothing saved: the cell is opened again on its text instead, and
  what a merge does wait for is named after two seconds. A change to a note the autosave had just
  made clean reloaded the buffer under an open composition, whose half stayed in the text beside
  what was committed, and closed an open cell: `Editor::reload` merges then. The Note composer's
  "Merge" took a source with kept edits from the disk and deleted it, edits and all: it refuses.
- **Undo.** The step a merge or "Use the version on disk" makes is marked `outside`; undoing one makes
  the buffer *withheld* (`is_withheld`) and redo ends that. A withheld text is neither saved nor merged
  again: the first would write over the other program without a word, the second would put back at the
  next save what the person just took out. Leaving outside changes out of the history was the other
  way; then Ctrl+Z could not take a bad merge back.
- **One rule for every view** (`workspace/kept.rs`): `held` asks each view what it has unsaved, `fate`
  says what the file on disk allows (save, merge, refused and why) and `settle` does it, reading and
  comparing the file again right before each write, also after a merge. Nothing keeps a list, so a
  notice comes and goes with the state it describes. Notes are settled before the cards on them.
- **The notices** are the ones there were, with more than one button and no timer
  (`Notices::keep_only`). `notice_clear` leaves them up. `state.kept` lists the edits, and the socket's
  `notice_action` presses a button.
- **Dropping** goes through `rescue`: settle, else copy (`Vault::write_copy`, made only if nothing has
  the name, not following a link, and not in a vault folder that is gone), else the text is held without
  a view (`Loose`). `on_quit` answers whether the app may go. "Reload app without saving" still drops
  what a save would have written, as Obsidian does, and copies only what it could not have.
- **An embedded base** whose view was no longer drawn went with its edit. The registry hands such a
  view to the workspace now (`on_orphan`). Reproduced first: its file deleted, the edit stayed on screen
  with a notice, and quitting lost it.
- **Renaming** a canvas or a base in Scoria moves the view's path too (`kept_renamed`). It did not, so
  the renamed file was loaded in place of the edits.
  A file another program deleted is in no list of what a rename moved, so edits kept of one stayed at
  the old path when its folder was renamed or moved, a note's as well, and their copy made the old folder
  again (`F/In 1.canvas` beside a folder that was `G` by then). `path_after` answers for those from the
  rename itself, and the tabs, the history and the line over a view whose file is gone go by it too.
- **Deleting** in Scoria lets go of the edits only once the file is in the trash; it did before, so a
  failed delete lost them. Since 2026-12-25 it also saves them into the file first, so the trashed
  copy holds what was typed in the two seconds before the autosave (`save_before_delete`; Obsidian's
  copy does not, `delete-unsaved.mjs`); what the file cannot take goes to the copy a closing tab
  writes. A permanent delete saves nothing first. Nothing is let go of before the trash has taken
  the file: a delete that then fails (a `.trash` that cannot be written to) leaves the edits in
  their view under their notice, where the first cut had already emptied the view. No "saved"
  notice is shown for it, as Obsidian shows none. Text kept without a view because no copy of it
  could be written (`Loose`) no longer goes with a delete of its file or folder
  (`goes_with_deleted`): it went silently, under a notice saying it was kept. And a note open in
  a second pane with nothing unsaved is emptied there when it is deleted; that pane went on
  painting it under a "New tab" tab, and a click into it panicked (`TextBuffer::line_range`): the
  press makes the pane active, which empties the buffer, and the editor then resolved the press
  against the lines of the frame before. `Editor::display_hit` now hits nothing on a line the
  buffer no longer has, which the same click needed when another program had deleted the file.

Driven in the debug build over the control socket, in a private headless sway on scratch vaults, the
bytes on disk compared each time: a note, a canvas, a base, a card's note, an embedded base and a
popover, each through the cases that apply of merge, undo and redo, both buttons, F6, deletion outside,
another file opened, tab, group and popout closed, rename, deletion in Scoria, reload, another vault and
quitting, and a folder that cannot be written to.

**Not covered:** ~~a quit by signal or a crash~~ (since 2026-12-25 a signal, the session ending and
the compositor going run the quit's save, and a panic on the main thread copies what is unsaved:
`workspace/sudden_exit.rs`, [[Specification#Observed when workspace.json is written, Obsidian 1.15.1]]);
the desktop's own close button, which asks the same
`on_quit` as "Close window" but was not pressed; ~~the relaunch from Settings; a folder with kept edits
deleted in Scoria~~ (both driven 2026-12-25: Relaunch with nothing unsaved left one Scoria on the vault,
and with a quit refused started none and left the notice; a folder trashed with its open note typed in
a moment before held the typing in `.trash/`); a merge waiting for a composition; a click on a notice's button. ~~The copy written at quit is named in a notice nobody sees~~ (said at the next launch now, below), and
only the moment between the last comparison and the write is open, as before.

**Quitting, renaming, embeds and cards, driven again the same day** for a canvas and a base, each case
first in the build as it was, the bytes on disk compared:

- **Ctrl+Q saved nothing**, kept edits or not. The `Quit` action reaches the app while the window that
  took the key is being updated, and gpui cannot update a window from inside its own update: `on_quit`
  was asked through the window, the call failed, and the failure was read as "no window, nothing to
  save". A note typed into less than two seconds before Ctrl+Q lost the typing (`TYPED ` not in the
  file, with a real key from `wtype` as with the socket's `keys`), a kept canvas or base got no copy, and
  the layout was not written. It was so on `main` before the kept edits. The action now waits for the
  dispatch to end (`cx.defer`). The socket's `quit` and "Close window" ask the workspace directly
  and were right.
- **The copy at quit is said at the next launch.** `rescue_all` and `rescue_for_reload` list the copies
  they wrote in `kept-copies/<vault id>.json` under Scoria's configuration folder, where the fold records
  are, never in the vault; opening the vault reads the list, deletes it and puts up one notice for each
  copy that is still there ("When this vault was last closed, your unsaved edits to ... They are in
  ..."). It is the same for a note, whose copy was as unseen. A copy written while the window stays
  (another file opened, a tab closed) is not listed: its notice was on screen. The notice is an ordinary
  one and goes after five seconds. The list holds file names of the vault, the edited file's and the
  copy's, outside the vault, and nothing of their text. It is written in place, not through a temporary
  file: one cut short reads as no list, and the copies are beside their files either way. A review found
  that it was believed as it stood: an entry naming `/etc/passwd` was said like a copy, and forty entries
  made forty notices, the first of them off the top of the window. Now only a file in the vault that is
  no link is named (`Vault::write_path`), and more than five copies share one notice that counts them
  and names four (`left_copy_messages`).
- **A refused quit asked again at once went through.** With a copy that cannot be written (the vault's
  folder read-only), `rescue_all` refuses once and gives way to the second ask. Ctrl+Q runs it since
  the fix above, and two presses in one `keys` call, or the real key held for 1.5 s (`wtype -P q`, the
  key repeating), asked twice before the refusal was drawn: the app went, `TYPED ` was in no file and
  no copy, and nobody had read "Do that again to lose them". A second ask now gives way only a second
  or more after the last refusal (`gives_way`, `REFUSED_FOR`), and each refusal starts the second again,
  so a held key never gets through. Both runs again: the app stayed with the edits under their notice,
  and "Save a copy" wrote them once the folder took a file. The same holds for the window's close
  button, the socket's `quit` and leaving the vault, which ask the same.
- **Renaming and moving** a kept canvas or base, and renaming the folder above it, already took the
  edits along when the file was there (changed outside). Deleted outside, they did not follow the
  folder: fixed as above.
- **An embedded base whose file is deleted or changed**, the edit made through the embed: kept under the
  notice, copied when the note is left, the tab closed or the app quit. Nothing was lost before either.
  Renaming the base in Scoria rewrites the embed's link, which makes it another embed: the edits go to
  a copy beside the new name at once, with the notice.
- **A note in a canvas card** whose file is deleted or changed: kept, and copied at quit.
- **Two holders of one note with different edits.** Not reached on one canvas: opening a second card of
  the note closes the first, whose refused write opens it again in the next frame, so the second never
  takes a key. A tab and a card, or two canvases, do not diverge while the file takes a save, because
  starting the second edit writes the first. They do once the first is refused: a card kept over an
  outside change, the tab then typed into, the note then deleted, left `N 1.md` with the tab's text and
  `N 2.md` with the card's at quit. Both are copied.

Four tests hold the new decisions (`kept_edits_follow_a_rename_also_of_a_file_that_is_gone`,
`copies_written_at_quit_are_listed_until_they_are_said`,
`many_copies_written_at_quit_are_said_in_one_notice`,
`a_refused_quit_asked_again_at_once_is_refused_again`); the Ctrl+Q path needs a window and was driven
only. **Seen and left:** a kept canvas or base moved to a new window stays kept in the group it came
from, behind what that group shows, while the new window shows the file as it is; its copy is written
at quit. An embedded base whose file was deleted outside is kept only for as long as its note's model
is not built again: the embed then resolves to no file, the new model has no base in it, and the view
nothing draws any more hands its edits to their copy (`EmbedViews::sync`, `on_orphan`), with the notice.
Renaming the note that holds the embed does that (driven: `B 1.base` byte for byte the edit, at once);
renaming a file the note does not link to, a new file and a change to another file leave the edits
kept, and so does every one of these when the base was changed outside and not deleted, since the embed
still resolves. "Reload app without saving" keeps the window, so a copy it writes is said twice, by its
own notice and by the list's.

**Saves that fail, 2026-12-25.** Three faults of a save the file allows (`Fate::Save`, `Fate::Merge`),
each reproduced first in the build as it was, in a private headless sway over the control socket, the
bytes on disk compared: a read-only note, a 512 KiB tmpfs filled to the last block, and a script that
writes a note in eight parts half a second apart.

- **A failed save was said in a passing notice and then forgotten.** The note stayed dirty with
  nothing on screen (the notice gone between 8 and 14 s after the edit), and was written again only at
  the next edit or two seconds after the next change to any file of the vault (`retry_held`), a failed
  write on a full disk being such a change itself. Now `settle` records the failure (`FailedSaves`, the one list here, because the
  disk cannot be asked whether a write would work), `review_kept` puts the edits under the kept-edits
  notice with both buttons for as long as it lasts, and the save is tried again after 2, 4, 8, 16, 32
  and then every 60 seconds (`retry_after`). A change to the file or its folder since the failure
  (`seen`: time, length and permissions of both) tries at once; other changes to the vault no longer
  do, the failed write's own among them. Driven: the notice up from the first failure, 4 tries in 23 s
  where there was one; `chmod 644` had the bytes on disk and the notice gone within 0.7 s (between
  1.7 and 4.2 s before); a change in another folder started no try, a new file beside the note did; on the full disk the old 106,000 bytes stayed whole through
  each failure and the edit was written once the filler was deleted; both buttons; quitting meanwhile
  wrote `N 1.md`, as it did.
- **Quitting merged with a file still being written.** `merge_waits_on` waited for nothing once the
  edits were about to go, so a quit 1.3 s into the writer's four seconds merged the first 1002 of 2670
  bytes and saved them; the writer's later parts landed in that save, and the file ended up neither
  program's (`THEIRS ritten by`, five bytes of a line gone). Now such edits wait for nothing open in
  the note, as before, but are not merged with a file changed less than a second ago (`waits_on`):
  they go to the copy, which the next launch names. Driven: `N.md` byte for byte the writer's,
  `N 1.md` the edits. Quitting is not held back for the second: `on_quit` answers at once, in six
  places, and a wait there would freeze the window or need a quit that can be put off. The cost is a
  copy where a merge was possible, when the other program had in fact finished within that second;
  the same goes for a tab closed in that second. Scoria's own save is no such writer: with a note in
  two panes and an edit in each, the first pane's save at quit is the file's last change when the
  second merges with it, and as first written the rule sent the second pane's edits to `N 1.md`
  where the build before merged them. A save notes the file as it left it (`OwnWrite`: time and
  length), and edits about to go do not wait for a file that is still so. Driven: both edits in
  `N.md` and no copy.
- **`write_no_follow` never synced**, so a failure that shows only as the bytes reach the disk or the
  share went unseen, and a save that was not one counted. 200 saves of a 50 KB file, truncate, write
  and close, timed with and without `fdatasync` on the reference machine:

  | Filesystem | Plain, mean | Synced, mean | Synced, median / p95 / max |
  | --- | --- | --- | --- |
  | tmpfs (`/dev/shm`) | 0.7 ms | 0.6 ms | 0.06 / 0.11 / 37 ms |
  | ext4 on NVMe (`/tmp`) | 0.2 ms | 6.8 to 8.7 ms | 6.4 to 7.1 / 10 to 14 / 18 to 104 ms |
  | ZFS (the repository's own mount here, `findmnt -T .`) | 0.1 to 0.2 ms | 3.7 ms | 3.0 / 7.0 / 27 ms |

  That is a few milliseconds for one file and seconds for many, so the choice is by caller, not for
  all: `write_no_follow_synced` is what `settle` writes with (every save of a note, a canvas, a base
  and a card's note: one file, a person's edits, at most every two seconds), and the copy was synced
  already (`Vault::write_copy`). The plain `write_no_follow` stays behind the writes of many files at
  once (the links a rename rewrites, the frontmatter migration, the Note composer, plugins), where 300
  files would take two seconds for 50 ms and every file can be made again from the others. A sync that
  fails is a write that failed: the old bytes go back as for a full disk
  (`a_write_that_fails_halfway_leaves_the_old_bytes` asks both), and a file that cannot be synced at
  all (`EINVAL`, unsupported, and by number `ENOTTY` and Windows' `ERROR_INVALID_FUNCTION` and
  `ERROR_NOT_SUPPORTED`, which have no kind of their own) is not a failure: counted as one, such a
  mount would refuse every save and put the old bytes back each time. **Not measured:** an SMB or NFS share, and macOS, where
  `sync_data` is `F_FULLFSYNC` and may cost tens of milliseconds on the thread that draws; if it shows
  in typing there, sync only the saves that follow a failure and the ones made as edits are dropped.

Six tests hold the rules (`a_file_still_being_written_is_not_merged_with_even_at_quit`,
`a_file_is_ones_own_write_until_it_is_written_again`, `a_failed_save_is_tried_again_later_each_time`,
`a_failed_save_sees_its_file_or_folder_change`, `a_synced_write_writes_the_same_bytes`,
`a_sync_that_fails_puts_the_old_bytes_back`); that the workspace asks them was driven only. The last
hands the write a sync that fails (`write_whole` takes the sync as an argument): the error comes
back, the old bytes are whole again, shorter or longer than the new ones, and a file that was not
there is not left. In the app a sync was made to fail with a preloaded `fdatasync` that answers
`EIO` while a flag file exists: a note with a byte order mark, CRLF and non-ASCII text kept its old
bytes at every look through three failed tries (at 2, 4 and 8 s), under the notice with the system's
words, and was saved within a second of the next try once the sync worked, BOM and line endings as
they were. Timed the same way on a 1 MB note typed into for 40 s (758 keys, 20 saves, debug build,
ext4 on NVMe): each `fdatasync` took 4.8 to 11.3 ms, less than a frame. Leaving the vault forgets its
failed saves and their timer (`forget_failed_saves`); that was read, not driven.

### A folder copy that says what it left out, 2026-12-25

*Make a copy* on a folder left out folders whose names start with a dot, and symbolic links, and said nothing.
Asked first (`tools/obsidian-probe/folder-copy-hidden.mjs`, 1.15.1,
[[Specification#Copying a folder, 2026-12-24]]): Obsidian copies the dot folders, follows every link, and ends
without a word at the first thing it cannot read.

**What changed.** `FolderCopy` (`scoria-vault/src/ops.rs`) replaces the walk. It goes by name order and copies
every folder. A link is resolved with `canonicalize`, and its target copied in its place, only when

- the target is under the resolved vault folder, so nothing outside is read;
- no folder being copied at that moment is the target or lies under it, which is what a cycle is: also a link
  reached through another link, and one to the vault's own top, which holds the copy being written;
- the target is not in the copy itself (a link to `Sub 1` made before there was one pointed at nothing).

The rest goes into `Copied::left_out` with its reason, and `Copied::shortfall` makes the notice's sentence.
`copy_new` still opens with `O_NOFOLLOW` and writes with `create_new`, so nothing is written over.

**Half way.** `Vault::duplicate` used to answer a failed folder copy with the error alone: the notice named the
file, not that a partial copy stood there, and the tree did not show it before the watcher did. Now it answers
`Ok` with `Copied::stopped`, the changes of what was written are indexed at once, and the notice calls the copy
incomplete. Only a copy that never began is an `Err`.

**Checked.** Unit tests over links in, out, broken, to themselves, to the parent, the vault's top and the copy;
a pipe; an unreadable file; a dot folder in a dot folder. **Driven** in the debug build over the control socket in
a private headless sway: the probe's own `Box`, `Cyc`, `Half` and `Gone` copied from the Files view's menu, the
notices read from the state dump and the copies from disk.

**Left as it is.** The copy runs on the UI thread, as before. Folders linking to each other without a cycle
can multiply, as in Obsidian. A copied folder gets the default permissions, its files their own.

### The link rows of the right-click menus, 2026-12-25

*Open link in default browser* and *Copy URL* on an external link or a bare address, *Create this file* on a link
to a file that is not there. Order, icons and sections were on record; what each does was asked first
(`tools/obsidian-probe/link-menu-rows.mjs` and `plugin-menu-rows.mjs` `s05`, 1.15.1,
[[Specification#Open link in default browser, Copy URL and Create this file, 2026-12-25]]).

**What changed.**

- `Spot::OtherLink` stood for every link that names no file. `Spot::External` and `Spot::Dangling` now carry the
  address or the link's text, and `Spot::of_link` decides, given only a way to resolve a link, so it is tested
  without a window. `Target::External` and `Target::Dangling` are the reading view's two menus.
- `Section::Info` holds *Copy URL*. It has `info`'s name and place, so `with_plugin_rows` puts a plugin's `info`
  rows after it with no new case; *Copy path*, which has no section, keeps its rows above it.
- The rows open and create by the paths a click takes: `follow_link` and `create_note_for`. The latter now makes a
  `.base` for a link that names one, as it did for a canvas.
- **The address was read wrong.** A click on `[p](https://e.com/a_(b))` opened `https://e.com/a_(b`, one on
  `[s](<https://e.com/a b>)` stopped at the space, and `www.e.com` and `<a@e.com>` were opened without a scheme.
  `link_span_at` now reads the destination with `edited_part`, which *Edit link* selects by, and `bare_address`
  adds the scheme, for clicks as well as for the rows.

**Checked.** Unit tests over the probe's own links: the menu each gets and the address, the rows' icons, sections
and picks, the plugins' rows on both links. **Driven** in the debug build over the control socket in a private
headless sway, with an `xdg-open` on the app's `PATH` that writes down what it is given: ten external links and
thirteen others in Live Preview, Source mode and the reading view, every row clicked. The opener got the
address and nothing else, the files were made where Obsidian makes them and opened in its modes with the keyboard
in them, and unsaved typing in the note left behind was written. The clipboard's content was not seen: a headless
seat gives the app no selection to own, so only the notice and the string handed over are checked.

### The harness's real shapes, the system trash and the build without plugins, 2026-12-25

Three changes with no probe behind them. Each is written up where its subject stands; this is what
landed and where to read it.

**The round-trip harness over the notes editors leave.** GitHub issue #4 named two shapes no vault here
has: BOM and CRLF notes as a person's editor makes them, and links to files that are not there beyond the
small fixture's. `crates/scoria-text/tests/real-shapes` holds fifteen such notes byte for byte. Its
`build.sh` spells every byte with `printf`, `.gitattributes` marks the folder `-text`, and
`the_real_shapes_are_the_bytes_their_editors_wrote` holds each note to its length, checksum, mark, endings
and final ending, so a hand edit or a converting checkout fails. The harness's walks take the notes in with
the corpus, and four writes are held to the bytes each may change, against an expectation built without
the writer: a task toggle (all 19 tasks), a property edit through the editor and through the path
a note that is not open takes, a table cell edit, and renames with the links updated (a new name, into a
folder, by case alone: exactly the 27 spans that name the note change), the hub moved two folders down and
a note renamed onto the name the missing links use. No byte was lost. Two recorded behaviours are pinned
on the way: an edit of a note with mixed endings in the editor saves every line in the file's dominant
ending, and toggling back restores the file's own bytes; a property written to such a note that is not
open leaves the other endings alone, and the new line takes CRLF when any line of the block has one. The
fixtures are built to what those editors write, not taken from a vault someone lived in, so the issue
stays open for runs over more real vaults. See [[#The round-trip harness over every vault here, 2026-12-24]].

**The system trash on macOS and Windows.** With `trashOption` unset or `system`, only the freedesktop.org
trash existed; the other two systems answered `Unsupported` and every delete went to the vault's
`.trash/`. `crates/scoria-vault/src/system_trash.rs` now moves the item to the Trash on macOS
(`NSFileManager`'s `trashItemAtURL`) and to the Recycle Bin on Windows (the shell's `IFileOperation` with
`FOF_NO_UI | FOFX_ADDUNDORECORD | FOFX_RECYCLEONDELETE`, on a thread of its own), which is what Electron's
`shell.trashItem` does for Obsidian. With every window suppressed the Windows shell would delete for good
what the bin cannot hold, so a progress sink stops the operation in `PreDeleteItem`. `Unsupported` still
means "no system trash for this item" and `Vault::trash` then uses `.trash/`: a volume without a trash, a
refused permanent delete, a Windows path of `MAX_PATH` characters or more that the shell does not take.
Any other error is reported. No crate is new to the lock file. The tests are in `system_trash.rs`,
compiled only on the two systems, with `a_note_past_max_path_is_still_trashed` in `ops.rs`. It was written
on Linux and type-checked for both targets there; CI's macOS and Windows library jobs were its first runs.
**Not covered:** Finder's "Put Back" is not offered for an item trashed this way, as in Obsidian.

**The build without plugins.** Nothing compiled the app with its one cargo feature, `plugins`, off, and
that build failed clippy under `-D warnings` on one thing: `Flag::NativePlugin`, which only a gated block
of `community_plugin_items` builds. The variant is allowed dead when the feature is off, the form the crate
already used for `PluginControl`. `ci.yml` has a third job, "App without plugins (ubuntu-latest)", and
`jig clippy-no-plugins` runs the same lint; see "The build without plugins" under [[#Releases]]. The job
only checks: CI still runs none of the app crate's own tests, with the feature or without.

### Vim visual block mode, 2026-12-25

Vim's visual block mode, with block-wise registers and `gv`. Not probed: like the marks it is written from
codemirror-vim's source and tests (`@replit/codemirror-vim` 6.4.0), the Vim mode Obsidian's editor runs,
and [[Specification#Vim visual block mode, from codemirror-vim's source]] has the whole of it, with where
it follows codemirror-vim rather than Vim and the six places it follows neither.

**What was built.**

- `Ctrl-V` in `scoria_text::vim` is a third visual mode whose selection is the buffer's multiple cursors,
  one a line, between the columns of two corners. The fixed corner keeps a column; the moving one is
  `vhead`, with the `j`/`k` goal standing in for the column a short line cannot hold and for `$`, which
  makes the block ragged. `o` and `O` move the corners; `v` and `V` lead in and out.
- The operators edit every line's part through `edit_many` as one undo step. `I`, `A` and `c` hand the
  editor a cursor a line and leave the typing to its own multi-cursor path, so the text shows on every
  line as it is typed, as in codemirror-vim, and Escape keeps the first cursor.
- A register yanked or deleted in block mode carries a block flag, and `p` and `P` put it back as a block.
- `gv` restores the last visual selection in its mode, for all three visual modes, from two bookmarks and
  a kind kept in the buffer's `Marks`.
- The app's part is one key binding. On Windows and Linux `Ctrl+V` no longer pastes in Vim's normal and
  visual modes, as in Obsidian, and still pastes in insert mode; with the `/`, `?` or `:` line open it
  pastes the clipboard's first line into that line. `Ctrl+Shift+V`, the menu and macOS are unchanged.
  `Ctrl-Q` starts a block on macOS only: elsewhere it is the app's Quit and never reaches Vim.
- The control socket's `state.editor.vim` reads `visual-block`.

**What a review found**, each fixed with a test: a stale `j`/`$` goal made a new block the whole line, so
`d` deleted the wrong text; a text object moved one corner of a block only; `h` and `l` from a corner
resting past a short line's end jumped; and every line of a block but the primary drew its own cursor.

**Checked.** Tests in `vim.rs` and `marks.rs`, the cases with digits being codemirror-vim's own tests with
its results. **Driven** in the debug build over the control socket in a private headless sway, on a
scratch vault with `vimMode` on: `Ctrl+V` in normal mode starts a block and pastes nothing with text on the
clipboard, `j l d` and `u`, `I` typed and seen on three lines before Escape and taken back by one `u`,
`$ A`, `gv`, a block yanked and put back, and `Ctrl+V` in insert mode pasting. **Not checked:** macOS and
Windows, and how the block looks on screen. **Not there:** `.` on a visual-mode change, a count before
`Ctrl-V`, macros and a vimrc; no mode indicator, since Obsidian shows none.

### Accessibility, the lists, the tabs, the modals and the notices, 2026-12-25

The next steps of [[Accessibility#What is next, in order]] after
[[#Accessibility, the focus and the trees, 2026-12-24]], in two changes the same day. Obsidian 1.15.1 has
no list box, tab list, tab or dialog anywhere ([[Specification#Observed accessibility tree, Obsidian 1.15.1]]),
so the roles go past it, as the plan says; the names are Obsidian's.

**A list driven from a text field.** The command palette, the quick switcher, the choosers and the
editor's suggestion popup are list boxes of options: the row's name, `selected` on the highlighted row,
its position and the set's size, and a `click`. The field that drives a list tells the highlighted row as
the focus and the list as what it controls, and the Search pane's field does the same for the keyboard's
row of its results tree. The keyboard is in a field beside the list, so gpui's own active descendant does
not apply, and gpui 0.3.0 hands out no node id for AccessKit's; `a11y::ListFocus` works the row's id out
from its element id path in prepaint. That leans on how gpui 0.3.0 hashes an id path, and a pin that
changes it loses the focus silently. The editor's popup has no focus to give until the editor has a node.

**Tabs, modals and notices.**

| Surface | What a client is told |
| --- | --- |
| A group's tab strip, popouts too | a tab list of tabs named by their titles, the active one selected, a click activating a tab; "Close" in the active tab, or "Unpin" on a pinned one, and "New tab" beside |
| A sidebar's tab icons | a tab list of tabs named by their panes, the one showing selected |
| A prompt, the open-link question, Settings as the vault window's modal | a modal dialog named by its title, the text under it the description, the focus told inside it |
| The palette, the switcher, a chooser | a modal dialog with no name, the highlighted row still the focus |
| A notice | named by its text and a polite live region, announced when it comes up |

`modal` and the live region are set on the raw AccessKit node, gpui having no builder for either.

**Checked** through AT-SPI before and after, debug builds in the private headless session driven over the
control socket, the dumps in `tools/atspi-probe/results/2026-12-25-{lists,tabs,dialogs,notices}-*`; a
client's click activated, closed and unpinned a tab and switched the sidebars. Orca 50.3's log, speech
off, has each dialog's name, "dialog", its description and the focused control, and the notice's text.
`dump.py` gained `--listen` for announcements and `--role` for `--click`.

**What could not be said.** The fields stay entries, not combo boxes. An option's hotkey reaches no AT-SPI
client. An inactive tab has no "Close", and pinned is no state: a pinned tab is known by its "Unpin", as
in Obsidian. A repeated notice is renewed in place and not announced again. **Left without a dialog:** the
Note composer's confirmation, Download attachments, Copy search results, Debug info, the Frontmatter
migration, File recovery, the export modals and Manage workspace layouts; nothing inside Settings has a
node, and a stacked group's spines are no tabs. **Not run:** Orca on the lists, the slash commands' popup,
macOS and Windows.

### A Bases text cell's Enter, a unique link at every cursor and the inline title's tooltip, 2026-12-25

Three small gaps the backlog still listed. The first two were asked first
(`tools/obsidian-probe/text-cell-enter-unique-link-cursors.mjs`, 1.15.1); the third was already on record
in the 2026-12-24 run ([[Specification#The inline title: reading view, and losing the focus]]).

- **A Bases text cell** highlights the first suggestion whenever its text lists any, and Enter and Tab
  write the highlighted row, Tab leaving the cursor on the cell. Shift+Tab, a click elsewhere, and Enter
  after Escape or when nothing matches write what was typed. An empty cell lists every value with none
  highlighted, and Enter there does nothing ([[Specification#Enter and Tab in a Bases text cell, 2026-12-25]]).
  `edit::text_key` and `edit::text_suggestions`.
- **Add unique internal link** writes a link at every cursor (`TextBuffer::insert_unique_links`): bare
  carets share one name, each selection joins the name on its own and stays selected, the name is checked
  per cursor against the vault, and one undo takes every link back. No file is made and no note opens.
  Not copied: with the name taken, Obsidian once replaced the selected text with a bare later name and
  lost the text; Scoria keeps the text and moves the time.
- **The inline title** says why a name is refused in a tooltip under it while it is typed
  (`title_field::title_tooltip`): a taken name, a forbidden character, a leading dot, and the warning for
  `#`, which Enter still takes. An empty name says it only after Enter, and a refused Enter raises no
  notice. Escape in the quick switcher gives the keyboard back to the title, the caret at its start.

**What a review found**, each fixed with a test: Enter on an untouched text cell rewrote the note with
another note's case variant (`Todo` became `todo`); an empty cell that was only opened wrote an empty key
into a note with frontmatter, which it did before this too; and a refused title in a popout window gave no
reason at all, the notice being gone and only the vault window drawing the tooltip.

**Driven** in the debug build over the control socket in a private headless sway: the probe's nineteen
cell cases, the cursors' cases with the second run and the undo, and the title in Live Preview and the
reading view. **Left different:** the tooltip for a forbidden character lists all nine Scoria refuses,
where Obsidian on Linux lists three; with "Automatically update internal links" off, Scoria's question
about the links takes the quick switcher's place; a selection holding `]]`, `|`, `#` or a newline goes
into the unique link as it is, as with one cursor.

### Property suggestions, 2026-12-25

Adding a property row opens a list of the vault's property names under the name field, and a text, list or
tags value lists the values the vault's other notes hold for that key. Asked first
(`tools/obsidian-probe/property-suggestions.mjs`, thirteen steps, 1.15.1,
[[Specification#Observed property suggestions, Obsidian 1.15.1]]) and built to what it showed in Live
Preview's block, the reading view's block and the File properties pane.

**What changed.**

- `scoria_cache::known_properties` gives the names in the order they became known (`types.json`'s, then
  each key where a note first has it) and `property_values` a key's values across the vault.
- `scoria_suggest::property` does the matching (every typed word a substring, any case), the order of the
  matches, the note's own names and items left out, the cap of 100 values, and a text field's rule that a
  query with a capital lists nothing. Its tests are the probe's own queries and rows.
- `editor/property_suggest.rs` works the list out from the open field whenever it is asked for, so no
  editing path has to keep it in step, and handles the keys and the pointer; `suggest::PropertyList` and
  `render_property_list` draw it in the popup's own style, ten rows at a time.
- Enter or a click takes the selected name in place of what was typed; Tab writes the name as typed. Enter
  or Tab from a name into a list value lands in the empty input after the pills.
- The control socket's `state.editor` gained `property_field` and `property_suggest`.

**What a review found**, eight things, each fixed with a test: Enter or Tab in a text value nobody typed
into rewrote the note with another note's case variant; hovering scrolled the list under the pointer, so a
click took the wrong row (the list keeps its own scroll position now and scrolls under the wheel); a click
into the note's text left the field and its list open with nothing written; at the window's bottom edge
the list covered its own field (it hangs above now; Obsidian's placement there is not probed); a value
typed for a key only the vault types was written in the wrong bytes (`k07: "5"` for a number key); long
and multi-line values broke the box; a list that is not tags went on offering `#item` after the note had
it; Tab on a new row's empty name closed the row.

**Driven** in the debug build over the control socket in a private headless sway, on a copy of the probe's
vault, reading `state.editor.property_suggest`: the name list with nothing typed and for sixteen of the
probe's queries, the lit pieces, the selection's keys, Escape once and twice, what Enter and Tab write;
the value lists of text, list, tags, `cssclasses` and a link value, none for aliases, number, date, date
and time and checkbox, the cap, hover and click. In Live Preview and again in the reading view, with a
shorter pass in the File properties pane. **Left different:** notes are met in path order, not the order
of Obsidian's cache, so untyped keys and values that differ only in case can be ordered differently; a key
in no `types.json` takes its row's look from the note's own value. **Not tested:** composing in the field.

### Pinned commands in Settings, 2026-12-25

Settings → Command palette listed the pins and changed nothing, the gate's D8
([[Parity gate run]]). It adds, removes and reorders them now and writes `command-palette.json` in
Obsidian's bytes. Asked first (`tools/obsidian-probe/command-palette-pins.mjs`, 1.15.1,
[[Specification#Observed pinned commands in Settings, Obsidian 1.15.1]]): the "+" and its prompt, Delete,
the drag handle, Alt+Down and Alt+Up, and the file after each. It is created at the first pin, `{}` after
the last Delete, other keys stay in their order, and a pin whose command is not registered is kept in the
file and not listed.

**What changed.** `CommandPaletteConfig::{pin, unpin, move_pin, file_value}` in `scoria-formats`, tested
against the probe's bytes. `Vault::write_command_palette` replaces `pinned` alone in the file as it is at
that moment, since the merge every other config gets would keep the key after the last pin was removed;
unknown keys, their order and a byte order mark survive, and nothing is written without a change. The pins
in `VaultState` follow each write, so the next palette or slash popup lists them. The tab is
`SettingsView::render_pins`: the "+" over the app's chooser, Delete, the drag handle and the probe's keys.

**What a review found**, both fixed with tests: the tab and the palette kept stale pins after the file was
written from outside, and a Delete or an add then did nothing without a word (the vault's watcher reloads
the pins now); a pick over a file that cannot be read was dropped silently (it raises
"command-palette.json could not be read" and leaves the file byte for byte).

**Driven** in the debug build over the control socket in a private headless sway, in the Settings window
and as the vault window's modal: the probe's own sequence of adds, drops, Alt+arrows and Deletes, the file
byte-equal to Obsidian's after each step that has a counterpart in the probe, on the file with other keys
and with an unregistered pin. **Left different:** the move is made when the handle is let go, the target
row lit, where Obsidian shuffles the rows under the pointer, and let go outside the rows nothing moves;
the rows have no command icons, which the registry does not carry; the chooser lists every match, does
not wrap, and closes on Enter when nothing matches.

### The link menus' leftovers and a sidebar tab's menu, 2026-12-25

Two menu gaps, each asked first on Obsidian 1.15.1.

**Links** (`tools/obsidian-probe/link-places.mjs`,
[[Specification#Links in a cell, by reference, in a property and in a base, 2026-12-25]]), what
[[#The link rows of the right-click menus, 2026-12-25]] left:

- `[text][label]` and `[label][]` get the reference row's menu (*Open link in default browser* first,
  *Copy URL* last, no *Edit link*) and are followed on a click in Live Preview and on Ctrl+click in both
  modes. The address of a `[label]: address` line is a link where it stands. A shortcut `[label]` stays
  text, as in Obsidian.
- A link in a table's cell in Live Preview raises the reading view's link menus instead of the editor's
  text menu.
- *Copy* in the reading view's link menu copies the link's words as drawn.
- An address in a property's value or a base's cell is a link by Obsidian's rule: the whole value has a
  scheme and no space, or is a mail address, or is `[text](address)`; not `www.…`, a bare domain,
  `javascript:`, `vbscript:` or `data:`. A click on the words opens it, a click beside them edits, and a
  right click has *Open link in default browser* and *Copy URL*.

Every one opens through `Workspace::open_address`, so
[[#The question before a link opens another application, 2026-12-25|the question]] is asked and what it
refuses is refused.

**A sidebar tab** (`tools/obsidian-probe/side-tab-menu.mjs`,
[[Specification#A sidebar tab's menu, 2026-12-25]]) has Obsidian's menu for its pane: *Close* alone on
Files, Search and Tags, and on the others *Close*, *Pin*, *Link with tab...* and *Move to new window*,
with the splits on the tab its dock shows.

- *Close* is run for every pane, and the pane's command brings it back. A dock left with no tab collapses.
  At a quit `workspace.json` loses the closed panes' leaves, an emptied dock has `"children": []`, and a
  file whose docks lack a pane's leaf is read as that pane closed.
- *Pin* is run on Bookmarks and All properties, where a pin is the flag alone, written as `"pinned": true`
  and read back at the next start.
- Drawn greyed and inert, the way the canvas menus draw what is not built: *Pin* on the panes that follow a
  note, *Link with tab...*, *Move to new window* and *Split down*.

**What a review found**, seven things, each fixed with a test: a start and a quit with no action between
rewrote `workspace.json` in two cases (a one-dock file got a closed Search leaf back; a leaf pinned only
at leaf level gained `state.pinned`); the Live Preview link menu swallowed right clicks on tags, footnote
numbers and property values that are no link; a double click on a property's link or a base cell's address
opened it twice; *Copy* on the second of two links to one address copied the first link's words; a line
that only looks like a reference definition, in a fence or as a paragraph's lazy line, was a link; a folder
bookmark clicked while Files was closed showed Search; and a pane closed from its tab stayed closed after
its core plugin was turned off and on.

**Driven** over the control socket. What *Copy* and *Copy URL* put on the clipboard was not read back, as
before: the headless seat returns nothing. **Left**, and in [[UI parity backlog]]: a click on a link in a
Live Preview table cell opens the cell's field, not the link; a table's own *Row*, *Column* and sort rows;
the pencil beside a property's link and the rows of a list item; in a base only the table layout's text
cells are links.

### The index's long readers, 2026-12-24

The follow-up to [[#The index's locks, 2026-12-24]]: the long readers of the index made short,
stoppable, and taken off the locks. Measured with
`SCORIA_BENCH_VAULT=<dir> cargo test -p scoria --release long_readers -- --ignored --nocapture`
(`workspace/long_readers.rs`) on the 20k-note vault `scoria-bench generate` writes, a release
build on the 128-core machine. The machine was not idle (load average 20 to 40 from other
sessions), so the numbers are a few milliseconds noisy. Each is the median of three to five
runs, on three notes: the first, the middle and the last in path order.

**Where the 2 s went.** Timed in halves, one note's `mention_sections` was 42 ms for the
incoming mentions (the note's own names over every other note) and 0.4 to 1.75 s for the
outgoing ones (every note's names over this note's text: 3.5 KB took 1.75 s, 0.9 KB took
0.43 s). The outgoing search is one regex,
`(?i)(?:^|[^\p{L}\p{N}_])(name|name|...)(?:[^\p{L}\p{N}_]|$)`, over the vault's 28,134 names
and aliases, run line by line. At about 0.5 ms per byte, its cost follows the length of the
note. That fits the regex engine leaving its DFA for an alternation that size and stepping each
byte through all of the names. Building the regex took 450 ms more, once, the first time a note
was opened after the vault loaded. None of this was re-tokenising, case folding per alias,
allocation or lock waits.

**The trie.** `mentions::Finder` is now a trie of the names, folded, walked from each place a
name may start. It finds what the regex found, its rules included: a name starts at the line's
start or after a character outside `\p{L}\p{N}_`, the best-ranked name at the leftmost such
place wins, a name must be followed by such a character or the line's end, the next search
starts one character into the match, and links, code spans and fences are skipped as before.
The rank is the regex's own order, longest escaped name first. The two parts that are easy to
get wrong by hand come from `regex-syntax`, the parser `regex` uses, which was in `Cargo.lock`
already: the simple case folds of each name's characters, and `[^\p{L}\p{N}_]` read under the
case-insensitive flag (with the flag, U+0345 is a word character, because it folds with `ι`). A
text's character is keyed by the least member of its fold class; two tests check that the
classes partition Unicode and that ASCII's key is its upper case. The regex stays in the
tests as the reference. `the_trie_finds_what_the_regex_found_on_the_corpus_and_demo_vaults`
runs both over every note of `tests/corpus/vault` and the demo vault, with every name at once
and with each note's own names (every 20th note in the corpus). 22,358 and 498 mentions agreed.
`the_trie_finds_what_the_regex_found_on_random_text` runs 3,000 random cases from an alphabet
built to make the two part: the Kelvin sign, the long s, `ẞ`, U+0345, link and code syntax,
fences, CRLF. Two mutations were tried: the text side ignoring non-ASCII folds failed both
tests, and ranking by unescaped length failed the random one.

| One note's unlinked mentions | Before | After |
| --- | --- | --- |
| `mention_sections`, 128 threads | 391 to 1,767 ms | 4.8 to 7.0 ms |
| the same with more context | 374 to 1,930 ms | 4.4 to 7.4 ms |
| on 8 threads | — | 18.8 to 22.9 ms |
| on 1 thread | — | 143 to 175 ms |
| of which outgoing | 428 to 1,751 ms | 0.08 to 0.30 ms |
| the vault-wide finder, built once | 451 to 469 ms | 99 to 117 ms |

`linked_mentions` with more context, the Backlinks pane's other half, takes 0.1 ms and runs on
the window. It was never one of the long ones.

**Stopping.** A scan is given a `superseded::Ticket` from its owner's `Generation` and looks
at it before each file. A newer scan, `Generation::stop` (closing the open note) or the owner
being dropped (a Search pane closed) supersedes it, and it returns `None`.
`compute_mentions` (opening a note, a change, "Show more context") and the Search pane's
`run` take tickets. `request_linked_mentions`, for a linked Backlinks view whose note is not
the open one, runs once per file and is never superseded. Measured from the moment of the stop
to the scan returning: `mention_sections` on one thread, stopped 20 ms in, returned 0.2 to
0.3 ms later; `run_search` for `the` on one thread, stopped 50 ms in, returned 4 to 10 ms
later; on 128 threads, stopped 10 ms in, 2 to 11 ms later.

**No lock across a scan.** The texts are an `Arc` of their map now. `texts_snapshot` takes it
under a short read; `index_mut` gives a writer the map through `Arc::make_mut`, which copies it
first when a snapshot is out. `mention_sections` scans a snapshot and reads the cache only for
the note's aliases. `run_search` asks the query what it reads besides the path and the text
(`Search::reads`: tags, blocks, sections, tasks, properties). A query of the text alone runs
over the snapshot without touching the cache. One that reads more copies just those parts out
of the cache under a read, which is the only part a writer can wait for, and matches with no
lock held. Its results equal the single locked pass it replaces:
`a_search_off_the_snapshot_finds_what_the_locked_one_found` keeps that pass as the reference,
and 21 queries, one or more for every kind of term, agree on the corpus and demo vaults.
`a_change_is_taken_in_while_a_long_scan_is_inside_its_loop` parks the mentions, a search of
words and a search of properties inside their loops through the ticket, and a change has to be
taken in (`apply`, through `index_mut`) within 5 s while each is parked. With the texts held
across the mentions, or the cache across the search's matching, it fails ("the change waited
for ..."). `a_change_taken_in_between_two_readers_stops_neither`, the deterministic test from
the lock fix, still passes.

"Before the snapshot" is the build with the trie and the tickets, the search still holding
the cache and the texts.

| A change to one note taken in | Before the snapshot | After |
| --- | --- | --- |
| with nothing reading | 0.2 ms | 0.2 to 0.4 ms |
| while searches for `the` and one note's mentions run back to back on 8 threads, 20 changes | median 39 to 43 ms, slowest 46 to 48 ms | median 3.3 to 3.7 ms, slowest 4.0 to 13.0 ms |

What is left is the copy. A snapshot is out nearly all the time while scans run back to back,
so the change copies the 20k-entry map, path keys included, inside its write locks. That is
likely most of the 3 ms, though it was not timed apart. Keys as `Arc<str>`, or a persistent
map, would cut it.

The search's own time barely moved. Measured interleaved with the locked version, on 128
threads: `the` 63 to 68 ms against 61 to 63 ms, `"graph search"` 7.7 to 9.6 ms against 9.0 to
11.5 ms, `/vault \d+/` 17.7 to 18.1 ms against 19.0 to 19.6 ms. `tag:#rope`, which reads the
tags and so takes the two passes, came out 97 to 108 ms against 87 to 91 ms. On 8 threads the
two were within a few milliseconds on every query (`the` 59 against 57 ms, `tag:#rope` 602
against 590 ms). A first version took every note's inputs out of the cache for every query,
and it cost 8 to 25 ms more. `Search::reads` took that back. The 600 ms for a tag on 8 threads
was there before and is still there: it is the next thing to look at in the search.

The graph's build still holds all three locks while it runs. It is not one of the readers a
user starts again and again, and was left alone.

### Syntax highlighting's long tail, 2026-12-24

[[UI parity backlog#Syntax highlighting covers the 171 names Obsidian highlights]],
from 85 languages to 171, under 230 names with Prism's aliases. (The 2026-11-04 count of 122
names was three short: the table it wrote held 125.)

**The recipe held.** Every one of the 87 names the Obsidian probe saw highlighted and Scoria did
not was looked up in Prism 1.29's components for a hook and for `markup-templating`. Two have
one, and stay out: `soy`, which stands on `markup-templating`, and `xquery`, whose
`after-tokenize` hook is JSX's walk with three differences (a `{{` opens nothing, a comment is
kept, a run of only whitespace goes back to bare text). The other 85 went into `PORT` as they
were — abap, actionscript, ada, apl, applescript, asm6502, autohotkey, autoit, basic, bison,
brainfuck, bro, csp, dns-zone-file, ebnf, eiffel, excel-formula, gherkin, gml, haxe, hlsl,
hpkp, hsts, ichigojam, icon, inform7, io, j, jolie, jq, jsonp, jsstacktrace, keyman, lilypond,
livescript, llvm, lolcode, mel, mizar, mongodb, monkey, moonscript, n1ql, n4js,
nand2tetris-hdl, neon, nsis, opencl, oz, parigp, parser, pascaligo, pcaxis, peoplecode, plsql,
powerquery, processing, pug, puppet, pure, purebasic, purescript, q, qml, qore, reason, renpy,
rip, roboconf, sas, smalltalk, solution-file, sparql, splunk-spl, sqf, stan, stylus, tap,
textile, unrealscript, vala, visual-basic, wiki, xojo and yang — each with a sample of its own
in `tools/prism-port/samples/`, written to reach most of what its grammar knows (Pug's script block
and inline code, Stylus's selectors and mixins, Textile's and Wiki's inline markup).
The script needed no change: every one of their patterns translated and compiled, no grammar
object was claimed by two languages, and re-running it left the 85 existing files byte for byte
as they were.

**The engine needed one.** Two of the 85 differed from Prism, ABAP and Gherkin, by the same
missing `<span>`: Prism makes a token of a match that is empty — ABAP's `string-template`
between a template's `}` and its closing `|`, Gherkin's `important` after a bare
`Background:` — and renders it as an empty span, and the engine was dropping every empty node
when it finished a grammar, tokens included. It now drops only empty text, and `spans` leaves
the empty tokens out, since they paint nothing. No earlier sample had one, so nothing else
moved.

**Checked.** All 171 Prism samples and all twenty Obsidian ones match byte for byte, every
pattern compiles, and the table is unambiguous. 169 of the probe's 171 highlighted names
resolve. The flair is its own table and does not follow: 84 of the 105 new names were in no
flair probe, so until a run of Obsidian names them their flair is the word as written, which is
what a word the probes never covered already shows.

### The trackpad pinch steps the font size, 2026-12-24

The pinch half of "Quick font size adjustment" ([[UI parity backlog]]; Obsidian's description
names Ctrl + Scroll and the trackpad pinch-zoom gesture). gpui 0.3 raises a pinch as a
`PinchEvent` on X11, Wayland, macOS and Windows, whose `delta` is the change in the gesture's
scale since its last event; until now only the canvas listened for it.

`quick_size_layer`, the capture-phase layer over the editor and the reading view that takes
Ctrl+wheel, now takes the pinch too: with `baseFontSizeAction` on it steps the theme's size through
the same `set_font_size` (the window file's `base-font-size`, `appearance.json` untouched),
between the same 10 and 30, and stops the pinch going further; off, the pinch passes through. The
arithmetic is `pinched` and `QuickFontSize::pinch_steps` in `theme/fonts.rs`: the deltas add up and
every 0.1 of scale is one pixel, the remainder carried within a gesture and dropped at the next
`Started`. **The 0.1 is Scoria's choice, unprobed**: the 2026-11-04 probe drove only the wheel and
never tried the pinch, so nothing recorded says how far a pinch moves Obsidian's size.

A canvas card's editor is an `Editor` and carries the layer, so the canvas turns the pinch off on
it (`set_pinch_font_size(false)`): the pinch over a canvas, an edited card included, stays the
canvas's zoom. Ctrl+wheel over that card is as before. The graph never had the layer.

**Checked**: unit tests on the accumulation, the direction, the clamps, a new gesture and the
setting off; `cargo fmt --all -- --check`, `cargo test --workspace --locked`, `cargo clippy
--workspace --all-targets`, `cargo build --locked -p scoria`. **Not checked**: a real trackpad on
any platform, nor whether 0.1 feels like Obsidian's pinch.

### Extending a selection and renaming from the title in reading view, 2026-12-24

Two reading-view gaps of the [[UI parity backlog]], probed first in Obsidian 1.15.1
(`tools/obsidian-probe/reading-selection-and-title.mjs`) and recorded in
[[Specification#The 2026-12-24 pass: the reading view's selection, and the inline title's blur]].

- **`reading/extend.rs` holds the rules without gpui.** A motion takes the note's runs, the head and a
  `Geometry` (where a run is on screen, the caret at an offset, the offset at a point) and answers the new
  head, or that the line it wants is not painted. `Painted` in `reading/view.rs` is the real one, filled by a
  small canvas inside each run as it is painted and cleared every frame. The run's box is its text layout's
  own, not the element's: the element has the block's padding in it, and with that Shift+Down stuck at the
  end of the first paragraph, which driving the app showed and the unit tests could not.
- **The list is virtual**, so a line off screen has no layout. The view scrolls its block in and finishes the
  motion after the next frame (`Awaited`), a few tries at most.
- **Word stops are Unicode's segments** (`next_word_end`, `prev_word_start` in `scoria-text`), held by a test
  to the stops the probe recorded.
- **The title goes through what is there**: `inline_field` for the field, `TitleRename` for the decision,
  `Workspace::rename_from_inline_title` for the name check and the links. The editor's title takes the same
  path and now renames when it loses the focus, by Tab and by Arrow Down, instead of dropping the name.
- **A selection outlives a rebuild that comes to the same runs**, or the click that blurs a title would lose
  its place to the reload its rename causes.
- **Ctrl+A no longer selects the note**: Obsidian shows a notice, and Ctrl+C with nothing selected copies the
  source.

**Driven** in a debug build over the control socket in a private headless sway, on a throwaway vault: every
motion from a range at the top of a 48-block note, 30 presses of Shift+Down and 40 of Shift+Up through the
edge of the view, Shift+click before, after and in a table cell, after a double and a triple click; the
reading title left by Enter, Escape, Tab, Down, Up, a click, the quick switcher, Ctrl+E and another note, and
the editor's by Enter, Tab, a click, Ctrl+E and another note, with the file names and the linking note read
from disk; refused names by Enter, Tab and a click. The clipboard was read with `wl-paste` after keys from
`wtype`, since a key sent over the socket has no input serial and the compositor drops its copy. **Not
checked**: macOS and Windows, a real GPU, a popout window, an input method in the title, and
right-to-left text in the app.

### Vim marks, 2026-12-24

The manual listed marks among Vim's missing keys. They are there now, as
[[Specification#Vim marks, from codemirror-vim's source]] records: `m`, `` ` `` and `'`
as motions, the `` ` ``/`'`, `.`, `<` and `>` specials, `` ]` `` and its three siblings,
the jump list with `Ctrl-O` and `Ctrl-I`, and `:delmarks`.

- **The marks live in the buffer, not in `Vim`**: `scoria_text::marks::Marks` is a field of
  `TextBuffer`, and every place the buffer's text changes (`edit`, `apply_edits`, `undo`,
  `redo`, and through `apply_edits` `absorb_file`) maps them over the replacements it
  applied, as the planted auto-pair closers are. Typing in insert mode, the editor's own
  commands and a Bases write move them without Vim seeing the key, and `load` clears them,
  so a note opened in the editor starts with none. No change to the app crate.
- **The mapping is CodeMirror's `mapPos` with `assoc` -1 and `MapMode.TrackDel`**, which is
  how codemirror-vim's adapter keeps a bookmark; the jump list is its 100-slot ring with
  the same pointer, head and tail, deleted entries skipped the same way.
- **`J`, `>` and `<` became one edit per line**, the joint or the indentation alone, instead
  of one replacement of every line, which would have deleted every mark inside them.
  CodeMirror edits per line for both. The case operators and `r` still replace their range
  whole, as codemirror-vim does, so a mark inside one is gone.
- **What is not there**: `:marks`, which prints a table to a dialog; ~~`gv`, which reselects
  codemirror-vim's last selection rather than `<` and `>`~~ (there since 2026-12-25, with visual
  block mode: [[#Vim visual block mode, 2026-12-25]]); and the `]<character>` symbol
  motions beside `` ]` ``.

Tested in `scoria-text`: the mapping, the names and the jump ring in `marks.rs`; every mark,
motion, operator, the visual and special marks, edits from outside Vim and two buffers under
one `Vim` in `vim.rs`.

### A new note opens with its inline title focused, 2026-12-24

The New note half of the backlog's "The Files header's New folder asks for a name before it
creates anything". Obsidian 1.15.1 opens `Untitled` with the note's inline title focused for
every New note gesture ([[Specification#Which tab a new note opens in]], the 2026-12-07 probe);
Scoria opened a "Rename file" prompt over it. `Workspace::new_note`, which the Files header's
button, the empty tab's pill, `file-explorer:new-file` and its two variants and a folder's menu
all reach, now opens the editor's inline title with its text selected instead
(`Editor::enter_title_from_above`, made public: the state Arrow Up from line 0 leaves it in, read
on 2026-11-08), so the first key typed replaces the name and Enter renames through the title's own
commit. The field's choice is a pure function, `selected_title_field`, held by
`a_new_notes_title_opens_with_all_of_its_name_selected`.

Left as it was, because Obsidian's behaviour there is unrecorded: with `showInlineTitle` off
there is no title to focus and the rename prompt still opens; a new note opens in editing even
under `defaultViewMode: preview`. The New folder half landed on 2026-11-16 (`bc6620a5`); the
backlog entry now says so.

The workspace wiring has no gpui test harness, so it was driven in the app instead: a debug build
on a two-note scratch vault in a private headless sway, over the control socket. With `Plan`
open, `file-explorer:new-file` opened `Untitled.md` in a second, active tab with the focus on
`title-field` and no modal; the keys `H`, `i`, Enter left `Hi.md` (0 bytes) and `Plan.md`
unchanged. With `showInlineTitle: false` the same run opened the Rename prompt (`Untitled`
selected, focus `prompt-input`), as before. Not driven: a folder's menu and the header button's
click (the button runs the same command).

### AND in search, keys in a table cell, Edit link and Edit tag, 2026-12-24

Three places where the record of the same day (Obsidian 1.15.1,
[[Specification#AND is a word, 2026-12-24]],
[[Specification#Typing into an empty table cell, 2026-12-24]],
[[Specification#What Edit link and Edit tag do, 2026-12-24]]) showed Scoria doing something else.

- **`AND` is the word "and".** `scoria-search` had read a trailing `AND` as an operator with
  nothing after it, which matched nothing. `at_dangling_and` is gone, so `foo AND` finds the notes
  with both words and `AND` alone is a search.
- **Every key in a table cell writes the table.** The cell's field used to be written once, when
  the cell was left, and only over the cell's own bytes: `xy` in an empty cell gave `|xy     |`.
  Now `TypedCell` (`scoria_text::table`) keeps the table from the click that opened the cell, and
  each key renders it again with the text in hand (`Table::type_cell`), so the header and the
  delimiter row grow and shrink with it and an autosave holds what has been typed.
  - *Undo.* All the typing between opening a cell and leaving it is one step, as it was. How
    Obsidian groups it was not recorded. `TextBuffer::rewrite` lets the step grow: it keeps the
    first table and the last, not a copy for each key, and goes away when the two are the same.
  - *The caret.* The document's caret follows the field's, at the columns the probe read after each
    key. So Ctrl+Backspace and Ctrl+Delete had to become the cell's: they ran on the document,
    where they can take the pipe.
  - *A space at the end* counts in the width while the cell is open (the probe's right-aligned
    `| xy  |`) and is dropped as padding when it is left. What Obsidian leaves then was not
    recorded; the next click's re-pad drops it too.
  - *The widget is a parse behind the keys*, and a key can move every cell of its table. The open
    cell is therefore drawn, and another cell of that table clicked, by row and column (`NoteCell`)
    and not by byte range.
  - *A table inside a callout* is not one `table_at` finds. Its cell is still written when it is
    left, and only the cell, but the text takes the padding's place there too.
- **Edit link and Edit tag** stand where Format does, on a link and on a tag, a dangling link, an
  external one and a bare address included. They select what one would retype (`edited_part`) and
  write nothing.

**The cost of a key**, release build, a table of six columns, the last cell typed in: 0.08 ms with
100 rows, 0.8 ms with 1,000 (127 kB) and 10 ms with 10,000 (1.3 MB), next to 0.2, 1.9 and 23 ms for
the parse that follows an edit in the background.

**Checked.** The rows and carets of the probe's table, key by key, for its padded, unpadded,
one-space, no-outer-pipe, wide, right-aligned and centred tables; a CRLF file through typing, a
pipe, undo and redo; wide characters, emoji and escaped pipes read back; the selection for every
link and tag shape in the record.

**Driven** in the debug build over the control socket in a private headless sway, on a throwaway
vault, the files read from disk. A CRLF table with `| 1 | |` took `x`, `y`, a space and `z` and held
the probe's bytes after each; one Ctrl+Z took the word back, and undoing everything gave the original
file. Tab past the last cell, arrows, a click into another cell with no pause after a key, and a
callout's table wrote what they should. On a 300-row table the view stayed where it was scrolled while
typing. Edit link and Edit tag, right-clicked and picked in Live Preview and Source mode on seven
shapes, selected what Obsidian selects and left the note unchanged on disk.

**Still open.** *Open link in default browser*, *Copy URL* and *Create this file*, which the same
menus hold in Obsidian, came the day after ([[#The link rows of the right-click menus, 2026-12-25]]). Link suggestions still do not open in a cell. Clicking into the
ragged 300-row table scrolled to its end: the re-pad reveals the caret's line, which is folded
into the table. Leaving a cell that was typed in reveals the same line. Both did so before, and are
fixed in [[#The view under a table cell, and composing in a field, 2026-12-24]].

### Dashes and callout icons in Export to PDF, 2026-12-24

Two of the differences the manual lists for Export to PDF are gone.

- **A Mermaid diagram's dashed lines print dashed.** `Item::Path` carries a dash array (dash
  and gap lengths in turn, empty for solid). `Flow::diagram` hands it the stroke's own
  `Stroke.dash` from `scoria-mermaid`, scaled with the diagram; `dash_array` repeats an odd
  count, as SVG does, and turns an array with a negative length or no length above zero into
  solid. The PDF sets it as krilla's `StrokeDash`, the PNG as tiny-skia's. Every other path
  (math, the done task's tick) stays solid.
- **A callout's icon prints beside its title.** `Block::Callout` has an `icon`, the SVG of the
  Lucide drawing the reading view uses; `workspace::exports` fills it from
  `assets::callout_icon` and the bundled `icons/*.svg`. The layout draws it 16 px square in
  the callout's colour, at the content's left edge and centred on the title's first line,
  and sets the title 8 px after it, as the reading view's row does. The icon is not embedded
  as a picture: `icon_paths` parses it with usvg and turns each stroke into the filled outline
  it paints (its own width, caps and joins, round in Lucide's), so the PDF holds vectors, the zero-length
  dot of `info` is drawn, and the PDF and the PNG draw the same shape. An SVG that does not
  parse leaves the title where it was.
- **Export as image gets both.** A canvas card's note text goes through the same layout and
  the PNG backend draws the same items, so a dashed diagram or a callout in a card exports the
  same way.

**Checked.** Unit tests in `scoria-export`: a `-.->` edge lays out with a dash array and a
`-->` edge without one; a dashed line written to a PDF and rendered back by `scoria-pdf` reads
as ten runs of ink where the solid line reads as one; the callout's title moves 24 px over
with an icon and not without, the `info` circle's outline lands in the 16 px box centred on
the title's line, and the PDF rendered back has ink in the callout's blue where the icon
goes. In the app crate, a callout of four types carries the same SVG bytes the reading view
loads. Not checked: a PDF opened by eye in a viewer, and a multi-line title, whose icon sits
on the first line where the reading view centres it on the whole row.

### The reading view's HTML sanitizer, 2026-12-24

The reading view showed an inline `<script>…</script>` and an unknown tag such as `<foo>` as
muted source, where Obsidian's sanitizer takes the first out with its content and unwraps the
second. Nothing new was probed: the cases are on record in
[[Specification#Sanitizer, 26 single-construct cases]], the 2026-10-25 table of which tags survive
(`<object>` unwrapped to `object body`; `<embed>`, `<style>`, `<link>`, `<meta>` and `<script>`
gone), the 2026-11-04 run's reading view (`Unknown <foo>foo tag</foo> and <script>x</script> end,
<!-- a comment --> after.` rendered `Unknown foo tag and  end,  after.`, read off
`tools/obsidian-probe/results/2026-11-04-raw-html-live.json`) and the corpus's
`edge/Probe Inlines` (`<not an autolink>` vanished, `<script>alert(1)</script>` left two spaces).

**What was built.** `reading::model::RichBuilder` sends a tag outside its drawn subset through
`Sanitized`: `Drop` for `<script>` and `<style>`, which sets `dropping` until the element's own
closer (or the end of the text) so no text, link or image is set meanwhile; `Unwrap` for an
element name the HTML standard does not define, and for `<object>`, `<embed>`, `<link>` and
`<meta>`; `Source`, muted as before, for a real element it cannot draw (`KNOWN_HTML_ELEMENTS`:
`<iframe>`, `<input>`, `<q>`, ...) and for a hyphenated custom-element name, which no probe has
covered. `html_token` reads CommonMark's tag name (a letter, then letters, digits and `-`).
`rich_from_html`, which a raw container block and Live Preview's widget share, skips a script's
raw text to its closer, so `a<b` inside it is not read as a tag. Live Preview is left alone (pull
request #110 works there): `html_inline_widget` builds with `keep_unknown`, which keeps the old
muted fallback, so its output is unchanged.

**Tests.** `inline_html_outside_the_subset_stays_muted_source` pinned the old behaviour and is
now `inline_html_outside_the_subset_is_sanitized`; new beside it: the 2026-11-04 sentence word
for word, a script and a style with Markdown, a link and tags inside, unknown elements and
`<object>`/`<embed>`/`<link>`/`<meta>` with the unclosed `<not an autolink>`, nesting both ways
with `<b>`, an unclosed script stopping at its paragraph, `on*` handlers and `javascript:` hrefs
beside kept `https:` and `obsidian:` ones, the kept-but-undrawn elements, and a container block.

**Left, unprobed.** A custom element (`<my-el>`), an unclosed `<script>` inline (dropped to the
paragraph's end, as the block case is), a stray closer, `<template>`, `<noscript>`,
`<textarea>`, SVG and MathML, an entity-obfuscated `javascript:`, and a script that spans an embed
on its own line. Whitespace either side of a dropped element is kept as written where the browser
collapses it on screen. Live Preview's widget still keeps `<foo>x</foo>` as source where Obsidian
makes a widget of `x`. Not driven in the app: checked by the model's unit tests only.

### Accessibility, the ribbon first, 2026-12-24

[[Accessibility]] said the gpui pin predated AccessKit and that the bump came first. The bump to
0.3.0 on 2026-12-11 was that bump, and nobody had looked at what it brought. This is the look,
and the first surface built on it. The note is rewritten to what was found; this is the day.

**What gpui 0.3.0 has.** Accessibility is on unless the app asks for `new_inaccessible`, and
costs nothing until a client listens: on Linux `accesskit_unix` watches the session bus's
`org.a11y.Status.IsEnabled` and gpui builds a tree only in frames where it is true. A node is
an element with an id and a `.role(…)`; a `div` without a role, and all text that was not given
an id, is not there. The builders cover names, descriptions, toggled, selected, expanded,
values, levels, set positions, table geometry, an active descendant and per-action handlers.
There is no builder for disabled, read-only, live regions or relations; the raw node, reached
through `a11y_synthetic_children`, takes them. A client's click with no handler is a mouse
press and release at the node's centre. `zoom.rs`'s platform wrapper already forwarded the
three window calls, so nothing had to be switched on.

**What Obsidian has** (`tools/obsidian-probe/accessibility-ribbon.mjs`, 1.15.1 in a private
headless sway, [[Specification#Observed accessibility tree, Obsidian 1.15.1]]). Less than
expected. The ribbon's buttons are `div`s with an `aria-label` and nothing else: Chromium serves
each as a `generic` with a name, no role, no state, not focusable, and Tab never reaches one.
The ribbon itself is ignored. The whole window has four real buttons and no toolbar, tab list,
tree or dialog. The names are the tooltips. The fresh data directory updated itself to 1.16.2
between two runs, which is how it was seen that 1.16.2 turned the two sidebar toggles into
focusable buttons named "Toggle left sidebar" and "Toggle right sidebar"; the run was then made
again whole on 1.15.1 with `updateDisabled` written first. Both results are kept.

**What was built.**

- **`crates/scoria/src/a11y.rs`**, the one place a surface says what an element is: the
  `Accessible` trait on anything with an element id, with `.a11y_button(name)`,
  `.a11y_toggle_button(name, pressed)` and `.a11y_toolbar(orientation)`. Its header states the
  rule: Obsidian's names, the role the thing is, Obsidian's keyboard.
- **The ribbon.** `render_ribbon`'s three button closures call it with the label they already
  passed to the tooltip, and the buttons' column (`.side-dock-actions`) has an id and is a
  vertical tool bar. "Start/stop recording" is a toggle button, pressed while a recording runs.
  No button is a tab stop, as none is in Obsidian. Nine lines in `workspace.rs`.
- **The pane headers' buttons.** `tree::nav_button` already took its label; one line there
  gives every dock pane's header buttons the same role and name.
- **`tools/atspi-probe/`**: `session.sh` starts a headless sway under a D-Bus session and a
  runtime directory of its own, turns accessibility on in it and runs commands inside;
  `dump.py` reads the AT-SPI tree with libatspi, as an outline or JSON, and can run a named
  object's action.

**Checked through AT-SPI**, a debug build on a throwaway vault with all eleven ribbon plugins
on, in that private session. Before: `application "scoria"` holding `frame "Alpha - sv -
Scoria"` and nothing else. After: the frame holds `tool bar [vertical]` with eleven children
in ribbon order, ten `button`s and one `toggle button`, each with its label as its name and one
action, `click`, and after it the four `button`s of the Backlinks pane's header. The first
button's extents read 7, 48, 28 × 24; Obsidian's button is at 7.5, 48, 28 × 24. `click` on "Open
command palette" through AT-SPI returned true and the control socket's `state.modal.kind` read
`palette`. Turning `IsEnabled` off took Scoria off the accessibility bus and on brought it back
with the same tree. Both dumps are in `tools/atspi-probe/results/`. Two tests in `ribbon.rs`
hold the labels to the names in the probe's JSON and pin what Obsidian's buttons are.

**Not checked.** What Orca says: the tree is right, the speech is unheard. `pressed` on the
recording button, which needs a recording and so the microphone. macOS and Windows entirely:
AccessKit's adapters are compiled in and no client has been pointed at either.

**Left for the next pass**, because they are drawn in `workspace.rs`, where other branches were
working: the tab headers, the Files pane's header buttons and the two sidebar toggles (which
have no name to take on 1.15.1). The vault profile's Help and Settings have no name in Obsidian
at all. After those, the order in [[Accessibility#What is next, in order]]: a node for whatever
holds the focus comes before any tree or list, because today a screen reader sits on the window
whatever the keyboard does.

**Traps.**

- **The accessibility bus starts its registry through the person's systemd.** `at-spi-bus-launcher`
  runs a dbus-broker with `--scope user`, so a private session's bus asks the desktop's systemd
  for a unit that already exists there, and a client's first call fails with "Could not activate
  remote peer 'org.a11y.atspi.Registry': unit failed". Nothing of the desktop's was changed by
  it. `session.sh on` runs `at-spi2-registryd` inside the session instead.
- **Private means four things at once**: `XDG_RUNTIME_DIR` (the bus socket lives in
  `at-spi/` under it), `DISPLAY` unset (the launcher otherwise writes its address on the X root
  window), `GSETTINGS_BACKEND=memory` (it mirrors `IsEnabled` into GSettings) and a session bus
  from `dbus-run-session`. The desktop's `IsEnabled` read `false` before and after.
- **A `run-block.sh` run under `NIXOS_OZONE_WL=1` leaves its Obsidian running**, and a fresh
  data directory updates itself; both are in `tools/obsidian-probe/README.md`'s traps.

### Properties edited in reading view, 2026-12-24

The reading view's properties block was read-only but for a pill's × and Add alias's field.
Obsidian's is the same live widget as Live Preview's
([[Specification#Observed properties-in-reading-view behavior, Obsidian 1.14.4]]): key inputs,
value fields, the type icon's menu and "Add property". Now Scoria's is too, with no second
implementation:

- **One widget, one write.** `Editor::reading_properties_host` builds the reading view's
  `PropertiesHost` the way `pane_properties_host` builds the File properties pane's, every click
  going to `Editor::surface_property_action` (the pane's handler, generalised over
  `PropertySurface`) with `PropertySurface::Reading`, and from there to the editor's own
  `property_action`. The bytes come from `properties::buffer_edits`, now the one function every
  surface ends in (`scoria_formats::properties::plan`, or a new block over a note with none).
- **Pairing.** The workspace hands each group's reading view its editor as it makes the two
  (`ReadingView::attach_property_editor`), so the field, its keys (`pane_field_keys`), typed text
  and Escape already built for Add alias's field work for every field. The host is only built
  while the editor holds the note the view shows (`reading_edits_note`); otherwise the block is
  read-only, as before.
- **Writing.** The editor's `Edited` already rebuilt the reading view from the buffer and saved
  at once in reading view (`reading_follows_pane_edit`), so no new event was needed. A click on
  an affordance takes the keyboard into the view and stops there, or the view's own press handler
  took it for a click away and wrote the field just opened.
- **Commands.** `markdown:add-metadata-property` in reading view opens its row in the block under
  "visible" and in the File properties pane otherwise, where Add alias goes (inferred for this
  command). `editor:toggle-fold-properties` already folded the reading view's own block; the fold
  is handed across on a mode switch and kept per note in the fold store, as the spec has it.
- **A CRLF bug in the shared path.** A property added to a CRLF note with no block made the block
  with `\r\n` inside the `\n`-ended buffer, which the save wrote back as `\r\r\n`. Now `\n`.

**Tests**: nine in `properties.rs` (`reading_*` and `a_new_block_takes_the_files_line_endings`)
run a reading-view edit end to end through a `TextBuffer` -- the file loaded, rows built, a field
typed and committed, `buffer_edits` applied, the file contents written -- over a block with a
comment, keys out of order, double and single quotes, a checkbox and a block list, each with and
without a BOM and in LF and CRLF: a value edit, a key rename in place, a retype to List, a
checkbox, Add property (`demo:` then `demo: hello`, an unnamed row writing nothing), a pill, the
menu's Remove and an untouched field each change exactly their own line. Two in `workspace.rs`
pin the command's routing and the editor-holds-the-note gate.

**Driven** in the debug build over the control socket in a private headless sway
(`tools/atspi-probe/session.sh` with its own runtime directory) on a throwaway vault whose
`Note A.md` had a BOM and CRLF endings, a comment, `link: "[[Note B]]"` and `quoted: 'single'`:
a click past `alpha-note`, ` edited` typed (file unchanged), a click on the body (file
`zebra: alpha-note edited`); the `count` key clicked, End, `9` and a click away (`count9: 3` in
place); Add property, `demo`, Enter (`demo:` written, focus in the value), `hello` and a click
away (`demo: hello`); the type glyph's menu and its submenu drawn, List picked (`Status:` and
`  - draft`, `types.json` gaining `"Status": "multitext"`); a pill's × (`tags:` then `  - two`);
`zzz` then Escape in a value (file unchanged, keyboard left in the view); the checkbox
(`done: false`); `editor:toggle-fold-properties` folding the block; and
`markdown:add-metadata-property`, `viacmd`, Enter, `x`, Tab (`viacmd: x`). Every read kept the
BOM, every `\r\n`, the comment and both quoting styles.

**Not done**: the × at the end of each row is Live Preview's, where Obsidian has Remove in the
type menu only; ~~the key-suggestion popup a new row opens in Obsidian is not built in either view~~
(built 2026-12-25, with the value lists: [[#Property suggestions, 2026-12-25]]).

### Plugin rows where Obsidian puts them, the header title, Create note to the right, and copies, 2026-12-24

Four gaps the probe batch of 2026-12-24 found (Obsidian 1.15.1; the scripts and results are
`plugin-menu-rows`, `new-note-view` and `folder-copy-links` in `tools/obsidian-probe`), closed.

**A plugin's menu rows** (`file_menu::with_plugin_rows`). Each menu has its sections in Obsidian's
order (`section_order`: the Files view's, More options', a tab's and the editor's). A row goes after
the rows of its section; in a section the menu knows but does not draw, or with none, it gets a group
at that section's place, so a row with no section stands above *Rename...* and *Delete*; any other
name goes to the very end, a group for each. `goes_above` holds what Obsidian adds after it has asked
the plugins, which stays below their rows: *Add file property* and *Export to PDF...*, *Open linked
view*. The menus no probe opened (a link in reading view, a search result, a Bases row, the Links
panes) take the Files view's order.

- **Load order** is `scoria-community-plugins.json`'s: `Runtime` loads the plugins in the order the
  list has them and now keeps it (`order`) beside its map by id. That is Scoria's counterpart of the
  `community-plugins.json` order Obsidian showed. A plugin switched on in Settings goes to the end.
- **The editor's target** carries the selection from before the right click (`ContextMenu::before`).
  The host still keeps the target the rows were asked about and checks a click against it, so the
  click is told the same selection. Which plugins are asked is the read grant's, unchanged.
- **Not matched:** on a wikilink in the editor Obsidian fires `file-menu` and then `editor-menu` on
  one menu; Scoria asks for `editor-menu` alone. The misspelled word a right click selects was not
  probed; the plugin is told the selection before it there too.

**A new note with `showInlineTitle` off** has the view header's title focused with the name selected
(`Workspace::enter_view_title`), for every New note gesture, in a popout as well. With the header
hidden too ("Show tab title bar" off, not probed) the rename prompt stays.

**`file-explorer:new-file-in-new-pane`** makes a group to the right, half the width, with the note
alone in it, titled as the others are. The note is made before the split, so a failure leaves no
empty group. `split_off` is the half of `split_beside` the two share.

**Make a copy.** A folder's copy has its row in inline rename (`name_new_folder`, New folder's own
path) and a note's copy opens with its inline title focused. The copy now takes the files whose names
start with a dot; a *folder* whose name does was not in the probe's fixture and was left out until
[[#A folder copy that says what it left out, 2026-12-25]].
Copying also became stricter: the files are made with `create_new`, so nothing on disk is written
over and no link standing at the new name is written through, and a symbolic link as the source is
refused rather than copied as what it points at. A note's copy with `showInlineTitle` off just opens:
that was not probed.

**Tests.** The probe's own outlines, less the rows Scoria leaves out, on four file menus and two
editor menus with two plugins and fourteen sections (`plugin_rows_stand_where_obsidian_puts_them_*`);
the host's order with two guests enabled both ways round; the header title's text and selection; the
dot file, and the links and names a copy must not touch.

**Driven** in the debug build over the control socket in a private headless sway, on a throwaway vault
with `examples/community-plugin` and a variant of it enabled, whose id sorts first and stands second
in the list. The six menus read as above with *Count words* before the variant's row. With `First
line` selected, a right click on the fifth line moved the caret to byte 37, and the rows and the
click both said `First line`, 0 to 10. The rest: `file-explorer:new-file-in-new-pane` (two groups of
equal width, focus `title-field`), a note copied from the command and from its row, a folder copied
from its row (`Box 1` selected in the field, renamed on Enter, `Empty/.keep` in the copy, a link to
`/etc/hostname` not), and with `showInlineTitle: false` and `defaultViewMode: preview` the header's
title from the three new-file commands, the palette, a folder's menu and in a popout (focus
`view-title`; Enter renames and goes to the editor, Escape leaves the name).

### Editing a note in its canvas card, and Reload page, 2026-12-24

GitHub issue #48's last two rows. The canvas menus had been Obsidian's row for row since the
second pass ([[UI parity backlog#The canvas menus, against the probe of 2026-12-12]]), with two
rows still drawn greyed and tagged "not in Scoria yet": *Edit* on a Markdown file card, and the
link card's *Reload page*. One is built and the other is taken out. Probed first, see
[[Specification#Observed editing a note in its canvas card, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/canvas-card-edit.mjs`, seventeen steps over CDP on Obsidian
1.15.1 in a private headless sway (`WLR_BACKENDS=headless`, `WLR_RENDERER=pixman`, its own
`XDG_RUNTIME_DIR`, session bus, `USER_DATA_DIR` and scratch vault, `CDP_PORT=9517`,
`NIXOS_OZONE_WL=1`, `DISPLAY` and `LD_LIBRARY_PATH` unset), raw results in
`results/2026-12-24-canvas-card-edit.json`. The editor is in an iframe of the card, and the
iframe's document is the page's to read (`iframe.contentDocument`), so one `Runtime.evaluate`
sees the card, the editor's classes and the CodeMirror view behind `node.child.editMode`. What
it corrected or added:

- **Escape does end it.** The second pass read `is-editing` still on the node after Escape and
  wrote "Escape did not end it". The class and the node's flag do linger, but the iframe is
  gone, the rendered note is back and the keyboard has left: a state to read from the DOM, not
  from the flag.
- **A double click is a way in, Enter is not**, and the double click's caret is the editor's own
  `posAtCoords` of the click, which is not the line the rendered card had under the pointer.
- **A card with a `subpath` edits its part of the note alone**: the lines under the heading up to
  the next heading of its level or higher, the heading's own line kept out and shown as the
  title; or the one block.
- **The note is written two seconds after the first unsaved keystroke and at once on the way out**; the
  `.canvas` and the canvas's history are not touched, so the canvas's Ctrl+Z does not undo it.
- **A tab on the same note is the same document**: it showed the keystroke before the disk had
  it, and its Ctrl+Z took the card's edit back.
- An emptied note is an empty file whose card stays; a `\r\n` note comes back `\n`.
- Seen and not followed: a second card over the same note wrote a stale copy of the text around
  its section over the file, bringing back two characters that had been typed, saved and undone.

Three traps for the next probe on this machine. `run-block.sh`'s kill pattern does not match an
Obsidian the nix wrapper started with `--ozone-platform=wayland` (the flags sit between the asar
and `--user-data-dir`), so the instance outlives the run and the next one stops at "Obsidian is
already running": kill it by its data directory. A `pkill -f` on that directory's path kills the
shell that typed it, whose own command line holds the path; anchor the pattern on `^/nix/store`.
And Escape leaves the node's stale `is-editing` behind, so a step that asks `node.isEditing`
after an Escape, or presses *Edit* again on that card, is reading the leftover: the results
file's `note` names the two readings this spoiled.

**What was built.**
- `scoria-canvas::note_edit`: `NoteEdit`, the session without the editor — the file's bytes as
  read, the text before and after the part in the editor, the write for what the editor holds
  (`NoteWrite`: the bytes expected on disk and the bytes to put there), and `heading_body`, the
  span under a heading. The byte rules are the editor's own, through `scoria_text::FileText`
  (now a dependency of the crate): the byte order mark and the dominant line ending go back on,
  and an unchanged text writes nothing. Eleven tests, the probe's bytes among them.
- `reading::model::section_span`: the part of a note a `subpath` names, from the same `section`
  and `block_by_id` the card's drawing uses, as a title and a byte range. One test over the
  probe's five cards.
- `CanvasView`: `CardEditor` gains `note`, the `NoteSession` (path and `NoteEdit`). *Edit*
  (`edit-note`) and a double click call `request_note_edit`, which selects the card and raises
  `CanvasEvent::EditNote`; the workspace answers with `open_note`, and `sync_editor` opens the
  editor through `open_note_editor`: `Workspace::give_editor_the_vault` and `configure_editor`
  as for a tab's editor, Live Preview unless `livePreview` is off, `showInlineTitle` obeyed, the
  caret past the frontmatter or at the click (`Workspace::caret_when_laid_out`, the page
  preview's). An edit raises `NoteEdited`; closing raises `SaveNote` with whatever is unwritten.
  The scene is never touched, so `dirty` and `can_undo` stay false. `invalidate` now also asks
  `note_file_changed`: a session with nothing unwritten re-reads its note, and closes if its
  heading or block is gone. `release` and a `load` of another file end the session through
  `end_note_session`, since no frame will come to close it. The state dump carries
  `canvas.editing_note`.
- `Editor::set_fixed_title`: a title drawn where the inline title is and not a field — the
  note's name, or a section's heading; an empty one (a block card) draws none.
- `Workspace`: `begin_card_note` writes every editor holding the note (`editors_holding`) that
  has unsaved edits before the card opens; `flush_card_notes`, called from `flush_save`, writes
  every canvas's card session, the active group's or not; `write_card_note` refuses while a
  holder is dirty, writes through `VaultState::write_card_note` (the path checked for links, the
  file required to be the bytes the card read, a missing file not recreated), hands the bytes to
  each holder with `Editor::absorb`, takes the File recovery snapshot and re-indexes at once.
- `scoria-canvas::menus`: `EDIT_NOTE` and the two `edit-note` rows lose `not_yet`; the link
  card's `reload-page` row is gone. `Entry::not_yet` and `RowItem::not_yet` stay as fields the
  view still knows how to draw, and a test holds that no row carries them. The one
  thing on the canvas still tagged "not in Scoria yet" is the custom colour swatch of *Set color*,
  which is drawn by the view and is not a row of these lists.

***Reload page*, decided rather than built.** The row acts on the page in the link card's
`webview`. Scoria has no web engine, which is why the nine `webviewer:*` commands are left out
([[#Window zoom, always on top and app reload, 2026-11-15]]), and its link card draws the host
and the address and fetches nothing — no preview, no title, no favicon — so there is no state a
reload could refresh. A row that can never act is the placeholder the issue is about, so it is
removed and listed as a difference: the link card's list is Obsidian's less that one row. If a
link card ever fetches something (the page's title is the obvious first thing), the row comes
back as "fetch it again".

**Tests.** `scoria-canvas`: `note_edit::tests` (11), and the menus' tests moved to the new
lists (`no_row_is_drawn_without_being_built`). `scoria`:
`a_cards_subpath_names_the_part_its_editor_holds`, and
`editing_a_file_card_writes_the_note_and_leaves_the_canvas_alone`, which drives both kinds of
session through `VaultState::write_card_note` on a temporary vault: a note with a byte order mark
and `\r\n` keeps both, the `.canvas` keeps its bytes and its scene has nothing to save or undo, a
stale session is refused, and a deleted note is not made again. The second review made the
scene half of that test real and added three more (below).

**Driven.** The debug build in the same private sway over the control socket, with grim, on a
copy of `docs/scoria-demo` given a canvas of six cards. A selected note card's row read Remove,
Set color, Zoom to selection, Edit, none tagged; its right-click list was Obsidian's with *Edit*
live, and the link card's was *Zoom to selection*, *Change URL...*, *Open external link*, *Copy
URL*, *Remove*. Enter on the selected card opened nothing. A double click opened the editor with
the caret at the click (`ZZ` landed after `# Plan`); the note was unchanged on disk at once and
held `ZZ` 2.6 s later, with the `.canvas` byte for byte the same and `canvas.dirty` and
`can_undo` false; Ctrl+Z took it back in the editor; Escape closed it with the card still
selected. The row's *Edit* and the list's *Edit* both opened it, the row's with the caret on the
first line after the frontmatter. A note with a byte order mark and `\r\n` took `Third.` and
kept both, written within the click that pressed the background (selection cleared); opened
again and left alone for 2.5 s it was not written (same mtime). The `#Goals` card's editor held
`\n- one\n- two\n\n` under a `Goals` title, and `S` wrote `## Goals⏎S⏎- one`, the write landing
on a press on the text card, which was then the selection; the `#^risk1` card's held the block
alone. With the note open in Source mode in a split and `HOLD ` typed into the tab, a double
click on its card less than two seconds later opened an editor that had `HOLD ` (and the disk
had it by then); ` CARD` typed in the card was on disk 2.7 s later and in the tab's buffer, clean;
the tab's Ctrl+Z took exactly ` CARD` back and its autosave wrote that; and the card's editor,
still open, showed the text without it. With *Read-only* on, a double click opened nothing.

**What differs, on purpose.**
- Line endings and the byte order mark are kept (the ground rule); Obsidian normalizes both.
- The tab and the card agree at each save, up to two seconds apart, not at each keystroke; the
  save reaches the other at once (second review, below). If both hold unwritten edits at once
  the later write is refused with a notice ("has unsaved edits in a tab", or "changed on disk")
  and nothing is overwritten. Reaching that takes typing in two panes inside two seconds without
  the first being written, and switching panes writes it.
- The title in the card is not a rename field.
- *Reload page* is not listed.

**Not done, or not checked.**
- The editor in a card is drawn at the window's text size whatever the canvas zoom, as a text
  card's editor is: at a zoom below 1 the card's text grows when it opens.
- A card's editor answers the events a text card's does (edits and links). A slash command, a
  pasted image, a property's type chosen from its menu and the editor's right-click menu need the
  workspace and are not routed from a card.
- Both buffers dirty at once was read, not driven. The note rewritten or deleted by another
  program under a card with unwritten edits was driven in review (below).
- A popout window showing the canvas, and the same canvas open in two groups: driven in the
  second review (below).
- macOS and Windows: this ran on Linux only.
- Seen in passing: a file card over a note that starts with a byte order mark draws its first
  line as text (`# Crlf`) rather than as a heading, since the card's reading model is built from
  the file's bytes with the mark still on.

**Review, 2026-12-24.** Two things found and fixed.
- *A write refused as the editor closed lost the edit.* Driven over the control socket in a
  private headless sway on a scratch vault: a whole-note card opened, `TYPED ` typed, the note
  rewritten by another program before the two-second save, which was refused ("changed on
  disk"); Escape then closed the editor, the refusal repeated, and `TYPED ` was nowhere, in the
  file or the app. The same with the note deleted. Every refusal reachable while the card is
  open ends that way on the way out: the note changed by another program or by git, a tab's
  unsaved edits in the way, a rename or delete outside Scoria. Now `close_editor` holds a note
  editor whose closing write is pending (`closing_notes`) until the workspace answers through
  `note_close_settled`: a landed write lets it go, a refused one opens it again in its card,
  edit, caret and history intact, and the notice says "your edit is still in the card". Driven
  again: after the refusal and Escape the card was open again holding `TYPED `, and Ctrl+Z back
  to what it read let it close with nothing written. The canvas going away with a refused edit
  (its tab shows another file or closes, the vault closes; every such route calls `flush_save`
  first, so it takes a refusal there too) still lost it, as a tab's refused buffer did; since
  2026-12-25 both go to a copy ([[#Unsaved canvas and base edits, 2026-12-24]]).
- *The probe ran on 1.16.2.* The first pass's data directory was fresh without `updateDisabled`,
  which `run-block.sh` wrote on macOS only, and moved itself to 1.16.2 before the run began.
  Both launches were run again on 1.15.1, its window title read at the start and the end
  (`versionAtEnd`, new), and the results file replaced. Every observation above held; the one
  difference is a class: 1.16.2 adds `show-inline-title` to the card's source view and node
  content, 1.15.1 does not, and draws the inline title either way.

Driven and fine: Backspace, Delete, Ctrl+A and Ctrl+Z in a card's editor went to the editor, the
card stayed and the canvas had nothing to undo or save.

**Second review, 2026-12-24.** The first review's open questions, each settled. Driven over the
control socket in a private headless sway (pixman, its own `XDG_RUNTIME_DIR`, a held `wtype`
keyboard so the window is active) on a scratch copy of `docs/scoria-demo` with a board of two
whole-note cards, a `#Goals` card and a card whose `file` is `plan.md`, all over `Plan.md`.
- *A tab's save reached the card late.* Confirmed: with the note in Source mode in a split and
  its card open and clean, `TAB ` typed in the tab, saved, and `CARD ` typed in the card 3 ms
  later; 3.5 s on the file had `TAB ` only, the card `CARD ` only, and its write was refused
  ("changed on disk"), as every later one would have been. The tab's save told the card only
  through the watcher and the index pass. Now `Workspace::note_written`, called as a tab's write
  (`write_buffer`) or a card's write (`write_card_note`) lands, hands the path to every group's
  canvas at once, and the card decides through `NoteEdit::on_disk_change`: re-read when it holds
  nothing unwritten, keep its edit (and be refused its write) when it does. Driven again: the
  file and the card both ended `TAB CARD `.
- *The canvas half of the test proved nothing.* Right: its `Scene` was never touched by the code
  under test. What a card's editor does to the scene is now `scoria-canvas::card_session`
  (`Scene::card_session`, `begin_card_session`, `card_session_edited`, `end_card_session`), the
  only calls the view makes on the scene for either kind of card, and the test drives the scene
  through them for both cards, edits, an emptied note and all, then requires it clean, with no
  history and `to_json` equal to the file. Its own tests set a text card's session beside a
  note's, which does dirty the scene; a mutation that let a note's edit reach the scene failed
  both.
- *A second card on the same note.* Not reproduced in the app: every route found to a second
  card writes the first one first anyway (a press elsewhere on the same canvas closes the open
  editor, which writes; a press in another group activates it, which runs `flush_save`). Driven
  in two groups (whole and whole, whole and `#Goals`, `#Goals` and whole) and in one canvas: each
  card opened on the other's write, both edits landed, nothing came back stale. `begin_card_note`
  now writes every canvas's card editor (`flush_card_notes`) before the tabs, so it does not lean
  on those routes. `two_cards_on_one_note_never_write_back_stale_text_or_lose_an_edit` walks the
  three pairings through the workspace's sequence on a temporary vault, the both-dirty case
  included: the later write is refused, the file keeps the earlier one, and the card keeps its
  edit.
- *Paths.* `editors_holding` compared case-sensitively. Not reachable on Linux, since
  `cards::locate` hands the workspace the vault's own spelling (the `plan.md` card's editor
  reported `Plan.md`), but a file not yet in the scan on a case-insensitive disk keeps the card's.
  `note_edit::same_note` is now the one comparison, in `editors_holding`, `note_file_changed` and
  `note_saved`; `a_card_whose_file_differs_in_case_is_over_the_tabs_note`.
- *Two groups and a popout.* Driven, nothing broke: the board in both groups of a split, the same
  card's editor open in each in turn, typed into in each; then the board in a popout too, the card
  open in the main window and the popout, typed in both. Every edit landed, the editor left open
  in the other window had re-read it when returned to, the `.canvas` kept its bytes and
  `dirty`/`can_undo` stayed false, and closing the popout with an unwritten edit in its card wrote
  it.

### The caret never splits a grapheme cluster, 2026-12-24

Wave 8 of the [[UI parity backlog]] made Backspace, Delete and the arrows step by grapheme cluster
and left the rest: `TextBuffer::clamp_col` and `clamp_offset` snapped only to a character
boundary, so a click, a drag, Up/Down and Page Up/Down with their goal x, add cursor above/below,
Alt+click, Find all, the socket's `set_selection`, a reload and an input method's caret could all
put the caret between a letter and its accent, inside a flag, a skin-tone emoji, a keycap, a
family emoji, Hangul jamo or a Devanagari conjunct. Vim was worse: its `next`/`prev` stepped by
code point, so `w` stopped on a combining mark (which `cls` calls punctuation), and `j`/`k`
counted their goal column in code points.

The rule now lives in `scoria-text` (`floor_grapheme_boundary`, `ceil_grapheme_boundary`,
`nearest_grapheme_boundary`, `is_grapheme_boundary`, on the `unicode-segmentation` the crate
already had): `clamp_col` and `clamp_offset` floor to a cluster's start, the new `snap_col`
takes the nearer edge by the caller's distance (the editor measures x on the hit row, so a click
on the right half of `é` lands after it), `clamp_sel` grows a placed selection outwards, and
`set_cursors` and `set_cursor` use it. Carets an edit or undo leaves are not snapped back but
settle forward to the cluster's end, so a letter typed in front of a stray combining mark keeps
typing order. Line breaks are always boundaries, including the end of a line that kept a lone
`\r` before its CRLF ending, where Unicode's `\r\n` cluster would have hidden it. The inline
title, the boxed inputs, the rename rows and the reading view's selection snap the same way;
their Backspace and Delete still take one character. Rules in
[[Specification#The caret and grapheme clusters, 2026-12-24]].

Held by six `scoria-text` tests over nine cluster kinds at a line's start, middle and end, on a
last line without a newline, beside CRLF endings, and with a goal column inside the cluster; each
fails against the old char-only clamps and code-point Vim steps. Not checked: the clicks and
vertical moves in the running app over a real font's shaping (the x-distance choice is tested
with a synthetic metric only), and an input method composing inside a cluster.

### The canvas's custom colour, a swapped image and two icons, 2026-12-24

The three gaps the canvas menus still had (#48), probed first
(`tools/obsidian-probe/canvas-custom-colour.mjs`, Obsidian 1.15.1 in a private headless sway with
its own data directory, [[Specification#Observed the canvas's custom colour and a swapped image, Obsidian 1.15.1]]).

**What was built.**
- `colour_picker`: the accent picker's model, square and hue bar, moved out of `settings.rs`, so
  Settings and the canvas share one. `take_pick` gives the hex only when it changed: a press on the
  hue bar under black is no pick, as in Chromium's control.
- `CanvasView::custom`: the picker opened by the eighth swatch. The scene's step begins at the
  first pick of a press and is committed when the button is let go. `Scene::selection_colors` and
  `set_colors` put the colours back on Escape as the file spelled them. gpui has no conic gradient,
  so the wheel is forty wedges.
- `Scene::fit_to_image`, called by *Swap file...* with the size from the image's header.
- `Color::parse` reads `#rgb`, which Obsidian draws. Such a card was drawn uncoloured before.
- `align-start-vertical.svg` from Lucide's repository. `edit` is an alias of `square-pen` in
  Lucide's own metadata, and that icon was already bundled.

**Two bugs found while driving it.** *An edit made just after a canvas save was not saved.* The
watcher's echo of the save re-shows the canvas, and `release_buffer` on that path drops the
workspace's pending save. A second pick within moments of the first one's write stayed in memory,
`dirty`, until the next edit; so did two arrow-key nudges, with nothing of the picker involved. The
save is now scheduled again when the scene is dirty at the echo. *The floating row moved* to the
right when the swatches opened under it, being centred on their width; it now stays.

**Held by** the probe's bytes in `scoria-canvas`'s tests: a pick on a group, a hex card, a short hex
card with an edge, and an uncoloured card with an unknown key, each checked against the whole file,
one step each, and Escape giving the file back; the six image shapes, whole file and undo; `#rgb`.
In the app crate: `take_pick`, and every floating-row icon being bundled. The save after an echo
is below.

**Driven**, a debug build on the probe's fixture vault in the same private sway over the control
socket: a drag in the square showed on the card and swatch as it moved and kept following past the
picker's edge, the file unchanged after 2.6 s with the button down and written 2.0 s after it was
let go; a click on the hue bar right after that write was saved too; a press outside kept the
selection and wrote nothing; two undos took the two picks back; Escape on the red card after a
saved pick gave back the file from before it, byte for byte; `#0af` and Enter wrote `#00aaff`;
`pic.png` swapped for `wide.png` wrote 260 by 65, and one undo gave the file back. The accent
picker in Settings was dragged and its hue bar clicked, each writing `appearance.json`.

**Not checked:** a popout's canvas, the dark theme, a press released outside the window, a picker
near the view's bottom edge, a JPEG with an orientation tag, macOS and Windows.

**The dropped save, the rest of it.** The first fix asked only whether the canvas was dirty. The one
autosave timer (`save_task`) also waits for a note edited in a canvas card and for a base, and
`show_file` dropped it for both. Each reproduced in the debug build in a private headless sway over
the control socket, on a scratch vault, the files read from disk:
- *A card's note.* A card nudged, the note in another card opened, `TYPED ` typed as the canvas's
  save landed: the canvas was clean at the echo, and six seconds later the note was still the old
  bytes. The same when another program rewrote the canvas under the open card.
- *A base.* "Add view" run again as the first one's save landed: the third view was never written.
- *A base changed on disk under an unsaved edit* took the new bytes and dropped the edit without a
  word. The arm took a base to be read-only, which it has not been since the toolbar was built.
- *A save put off for ever.* The first fix started the two seconds again at each event, and before
  it the save was dropped: a nudge on a canvas touched every 0.6 s was not written in 8 s.

Now a file shown again hands its waiting save back with the timer it had (`release_buffer_for`,
`resume_save`), and the canvas and the base decide by one rule, `Reshow`: the bytes the view knows
change nothing, a dirty view stays and a notice says the file changed on disk, a clean one reloads.
With no save waiting, one is started only for edits the file has not changed under, so a refused
save is not tried again at each event. Two tests hold the two decisions; that `show_file` asks them
was driven only. Driven again: the note, the third view and the nudge were each on disk about two
seconds after the edit (2.4 s under the touches); the canvas and the base rewritten outside under an
unsaved edit kept the edit on screen and the other program's bytes on disk, with two notices in
twelve seconds, "unsaved edits kept" and then the refused save's; and a clean base rewritten outside
still reloaded. An edit kept that way has no way into the file but undoing the other program's
change, as in a canvas or a note: opening something else dropped it, after the refusal's notice (until
[[#Unsaved canvas and base edits, 2026-12-24]]).

Two traps for the next probe. Chromium's colour popup hears nothing from CDP, and nothing from
sway's own `cursor` commands on a seat with no pointer: Xwayland and `xdotool` reach it, from the
second popup of a session on. And `wtype` keys left the session's virtual keyboard in a state gpui
panics on at start: start a fresh session for the app.

### Search counts by occurrence, 2026-12-24

The Parity gate's D9: Scoria's count added one per matching line, where Obsidian's read 2 for
`line:(react next)` on a line Scoria counted once, and a `path:` query that matched two files
said "0 results". A probe first (`tools/obsidian-probe/search-counts.mjs`, Obsidian 1.15.1 in a
private headless sway, [[Specification#Search result counts]]) read the count, the number beside
each file and each result's own ranges for 34 queries. Obsidian keeps three lists per result,
the text's, the name's and the path's, and the rule falls out of them:

- **The count is every range**, the three lists together. The matcher already merged touching
  ranges the way Obsidian does (`PZ12PZ34` is one), so `FileResult::results` now counts the
  text's ranges (`hits`) instead of its lines.
- **The number beside the file is the text's and the path's**, never the name's, and none at
  all when that is 0. It was the line count before.
- **A `path:` hit is a kind of its own.** `scoria_search::MatchSet` gains `path`, the ranges
  a `path:` term found in the path, which used to be thrown away. A row with any shows the whole
  path with its extension for title (`FileResult::title`), the path's and the name's hits lit,
  and counts the name's hits a second time, as Obsidian copies them into its path list.
- **One is "1 result"** (`count_label`), which the check in the app below caught: Scoria
  wrote "1 results".
- **A canvas** keeps its rule (card lines count nothing) and keeps a `path:` hit only while no
  card has one to show, which is what `path:canvas` against `path:canvas needle` read.

`note_result` is the note's half of `run_search` pulled out, so the test can run the probe's
own vault through it: `search_counts_every_occurrence_as_obsidian_does` checks every query of
the probe's table, count, titles and numbers. The control socket's search dump gains each row's
`title` and `flair`.

**Checked in the app**, a debug build on the probe's own fixture vault in a private headless
sway, the queries typed into the Search pane over the control socket and the pane's dump read
back: `needle` 11 results (Alpha 8, the canvas no number, Needle name 1), `line:(react next)` 4,
`/PZ\d\d/` 4, `path:folder` "1 result" with `Folder/Path only.md` (1), `path:echo echo` 8 with
6, `file:echo` 2 with no number, `-needle` "0 results" over four rows, `path:canvas` 2 and
`path:canvas needle` 1, each as Obsidian read them. The gate vault's own numbers (`/PZ\d\d/`
50 and the rest of D9) were not read again: that is the next gate run's.

One thing to know when running a probe on a fresh `USER_DATA_DIR` on Linux: give it
`{"vaults":{},"updateDisabled":true}` before the first launch. Without it the first run of the
day updated itself to 1.16.2 and deleted the 1.15.1 asar it had been given; its numbers were the
same as 1.15.1's, but the run was thrown away and done again.

### List cells as pills and a wrapping filter row, 2026-12-24

Two Bases entries of [[UI parity backlog]], built to the 2026-11-01 record
(`tools/obsidian-probe/results/2026-11-01-bases-ui.json`, `s24` `cells.tags`, `s25`; its
screenshots are not in this checkout).

**A list or tags cell edits as pills.** It had opened as its comma-joined text in the one cell
field. Now a click, Enter, Delete or a typed character opens it as the run saw: one pill per item
and the field after them, empty and focused, with the property's values suggested less the
cell's own (`glass`, `trip`, `volcanic` beside `rock`). Enter, a press outside or opening another
cell appends what was typed as one item, and Enter leaves the cell. The pick of a suggestion goes
in whole and commits the same way. An empty input writes nothing. The value goes as a built
`Value::List`, never as joined text, through `BasesEvent::SetProperties` and so `write_values`,
the planner the properties block uses, with the workspace's buffer guard and the table's undo
step. The model is the properties block's own: `ListEdit::value` (now `pub`) for what an add or a
remove writes, `pill_step` for the two-press Backspace, and the filter's `value_suggestions` for
the list. The new pieces are in `bases/edit.rs` (`pill_items`, `add_pill`, `remove_pill`,
`pill_backspace`, `EditState::pills`) and `bases/table.rs` (`render_open_pills`, whose Backspace
is caught with `capture_action` before the field's own). The pills are drawn there in the
properties block's tokens rather than shared with it: the reading view's pill is built on its
rich text and its action sink.

Tests: the run's own `Andesite.md` gets `newtag` typed after `rock` and must come out as the run
read it back, byte for byte. A BOM, CRLF note with a comment, odd spacing, a flow list holding a
comma, a quoted scalar and a nested map keeps every byte outside `tags` through an add and then a
remove. A typed `d, e` stays one item. The last pill removed leaves `tags:`. A missing, empty,
`[]` or scalar key opens as pills, a mapping does not. Backspace selects, then removes. The
suggestions leave out the cell's pills.

**Not observed in a cell**, and so either the properties block's behaviour or left as it was:
the × and Backspace (the properties block's record, on the strength of the identical markup); a
typed comma (kept in the item); Tab while editing; whether a clicked suggestion leaves the cell
(it does, as before); and Escape with text typed. `s25` typed `7` on a focused `kinds` cell,
pressed Escape, and the note had changed, but the run did not save what it wrote, so Escape still
discards. The old comment that said the change came "on Enter" was wrong about the key and is
corrected.

**The filter row wraps.** A list row's value box (`.filter-rhs-container`) is a wrapping flex
row now, and the box and its row have a 28 px floor rather than a fixed height, so a third or
fourth pill starts a new line with the input instead of pushing it out of the box. Rows of other
kinds keep their fixed box. Obsidian with several pills in one row was never captured, so this is
a reading, resting on the recorded `min-height: 28px`.

**Driven.** I ran the debug build over the control socket in a private headless sway
(`tools/atspi-probe/session.sh`, its own runtime folder) on a throwaway copy of
`docs/scoria-demo`. In that copy, `Rocks.base`'s first view showed `tags` and `minerals` and had
a five-tag `file.hasTag` filter. Clicking Andesite's `minerals` cell opened three pills with
`alkali feldspar`, `olivine` and `quartz` suggested. Typing `garnet, red` and pressing Enter
added the single line `  - garnet, red` and left the cell. Two Backspaces in the reopened, empty
input selected that pill, then removed it, and the note was byte-identical to the original.
Clicking a pill's × on Rhyolite took out exactly one line and kept the cell open. Ctrl+Z on the
table then put the note back byte for byte. The filter panel drew the five pills over four lines
inside the value box, with the input after the last pill. One fix came from driving it: in a
column too narrow for its pills, the open cell pinned the pills at the start, so the input sat
past the cell's right edge, out of sight. The row is now pinned at its end, so the input and the
pills nearest it stay visible.

The backlog's stale "Still out: shift-click cell selection with Copy, Paste, Undo and Redo" is
corrected: that landed 2026-11-16
([[#Bases cell selection and the Search result menu, 2026-11-16]],
[[#Bases cell undo, 2026-11-16]]).

### List cell keys, an empty group order and Delete summary, 2026-12-24

Four Bases differences the 2026-12-24 probe found
(`tools/obsidian-probe/results/2026-12-24-bases-cell-escape.json`, Obsidian 1.15.1; the
Specification section on leaving a Bases cell came with it, in pull request #177).

**A list cell's keys.** Escape in a list or tags cell threw away what was typed, where Obsidian
writes it as an item. What Enter, Tab and Escape do is now one function over what is typed, the
highlighted suggestion and whether the list has rows, `edit::pill_key`:

| Key | A suggestion highlighted | Text typed, none highlighted | Empty |
| --- | --- | --- | --- |
| Enter | takes it, stays | writes the item, stays | nothing, stays |
| Tab | takes it, stays | writes the item, leaves | leaves |
| Escape | closes the list only | writes the item, leaves (a list still up closes first) | the same, writing nothing |

A clicked suggestion is written and the cell stays open too; in a text cell it is written and the
cell left. Text and number cells still discard on Escape. In every cell one Escape now leaves when
the list has no rows; it took two before, the first closing a list that was not there.

Typing in a list cell highlights the first match, which is what lets `bl` and Enter write `blue`.
The first match is therefore written, so the list is ordered by the fuzzy search's score
(`edit::pill_suggestions`), which gives the recorded `done`, `doing`, `todo` for `do`, and a value
typed in full leads the list.

A cell that stays open over its own writes needed four more things. The press on a suggestion counted
as a press outside the cell, which wrote the half-typed text before the click arrived; the list's box
is now part of the cell. A rebuild of the table follows the open row to where it moved and keeps the
scroll, instead of closing the cell or jumping to the top. The pills are read again from the note on a
rebuild, so an item another program added is not written over. And if the row leaves the view, the
keyboard goes back to the table.

**`groupOrder: []`** is a state: `View::group_order` is an `Option`, as `order` is. It is read, kept and
written, and shows no group and no row. Picking *Manual* writes it at once, *Hide all* writes it, and
the row reads *Show all* while nothing is ticked, writing every group in the order listed. That order
is by label with *None* among the others, not last as the headings have it. The no-value group is
written as Obsidian writes it, `      - ` with nothing after the space, where Scoria wrote `null`; both
read the same. Hiding the last column of a kanban used to drop the key and bring every column back;
it writes `[]` now.

**Delete summary** is the one row of the Add summary page's `more-vertical` menu. It takes the formula
out of the base and the column's use of it out of the view, leaves `summaries: {}` at both levels, and
goes back to the list. `View::summaries` is an `Option` too, so an empty map in a file is kept.
*Hide summary* still drops a key it empties, which no run has contradicted.

**Tests**: the probe's own files byte for byte, for Escape in a filled and an empty list, *Manual*, a
tick, *Hide all*, *Show all* and *Delete summary*; every key case the run pressed; an empty
`groupOrder` and empty `summaries` read and written back beside an unknown key.

**Driven** in the app over the control socket, in a headless compositor on a copy of `docs/scoria-demo`
with a base grouped by `composition`, reading the files back from disk: Escape, Enter, Tab and a click
in the `minerals` list, Escape in a text and a number cell (file unchanged), *Manual*, a tick, *Hide
all*, *Show all*, a reopened base, and *Add summary* then *Delete summary*. That run found two faults the
tests had not. A number cell's first Escape closed a list it does not have. And *Delete summary* wrote
`summaries: {}` above `filters`: each vault event, the view's own save among them, parsed the base again
from its text, and a `summaries` read from a file is written first. `BasesView::invalidate` keeps the
parsed base now, so the key stays after `filters` as recorded.

**Not observed**, and so a reading: the row's icon while it reads *Show all* and the colour of *Delete
summary*; the group list's order under `DESC` or for numbers; *Delete summary* with nothing written yet
(it only goes back) or with another column set to the same summary (left as it is); Shift+Tab with a
suggestion up (writes what was typed and leaves). **Known and left**: in a text cell Obsidian takes the
first suggestion on Enter as well (`do` wrote `done`), where Scoria writes `do`.

### File recovery's folded diff, 2026-12-24

The Parity gate's D37: Obsidian's Show changes folds the lines that did not change ("8 lines
folded"), and Scoria drew the whole snapshot with the changed lines marked. A probe first
(`tools/obsidian-probe/recovery-diff.mjs`, Obsidian 1.15.1 in a private headless sway,
[[Specification#File recovery's Show changes folds]]) put two snapshots of 32 notes in place
and read the diff of each with real clicks on the toggle and on every fold row.

Its first run was the surprise: with one snapshot per note, every diff was the whole note
added. **Show changes compares a snapshot with the snapshot before it**, not with the file now,
and the oldest with nothing. Scoria compared with the file, which for the newest snapshot is
usually the same text, so it mostly showed no change at all. That is fixed with the folding:
`recovery_modal::previous_text` is what a snapshot is compared with, and `Source` loses the
`current` reader it no longer needs.

The folding, `scoria_vault::recovery::fold_unchanged` over the line diff Scoria already had:

- **Three lines of context** on each side of a change.
- **A run at the start or the end folds from six lines**, three folded and three kept; **one
  between two changes from eleven**, five folded and three kept each side. Shorter runs are
  shown whole. The two numbers are what the runs read (five lines at an end and ten between
  were never folded), not a rule Obsidian states.
- **The fold row reads `N lines folded`**, 13 px muted, centred, 17 px tall, and a click opens
  that one fold (the modal keeps the opened folds' first lines, cleared when the snapshot or
  the toggle changes). No fold is shorter than three lines, so there is no singular to write.
- Lines take Obsidian's 15 px and 8 px padding.

**What is left.** Obsidian's diff is by characters, then cut into rows: a line changed only at
its end can come out as an unchanged row, an empty removed row and an added ` changed`, and a
line put in or taken out brings an empty row on the other side. Those partial rows count as
context, so Obsidian folded one more line than Scoria does in those cases. Scoria keeps whole
lines, which is the same in every case where the change covers the line.

The modal's dump over the control socket gains `diff`, its rows as `same`, `removed`, `added`
and `folded`.

**Checked in the app**, a debug build in a private headless sway on a scratch vault with the
interval at 0, driven over the control socket: thirty lines opened (a snapshot), ` changed`
typed after `L15` and saved (a second), File recovery opened and Show changes clicked. The
newest snapshot read `11 lines folded`, `L12`..`L14`, `L15` removed, `L15 changed` added,
`L16`..`L18`, `12 lines folded`, Obsidian's rows for the same two texts; a click on the first
fold showed `L1`..`L11` and left the second; the oldest snapshot read thirty added lines.

### A note that starts with a byte order mark, 2026-12-24

Seen while building canvas card editing: a file card over a note starting with a UTF-8 byte order
mark drew its first heading as plain text. The card was not the cause. Only the source editor's
buffer drops the mark (`FileText::parse`); every other reader hands the file's text to
`scoria-markdown` as it was read, mark included, and the parser took `\u{feff}# Heading` for a
paragraph. `extract_frontmatter` already skipped the mark before a fence, so a note whose
properties come first was fine; one that starts with its heading, a list, a fence or a tag was
not.

The fix is one line in the one parser: `BlockParser::parse` starts line 1 after the mark. Spans
stay offsets into the text it was given, so the mark's three bytes are counted and every edit
planned from the cache (a rename, a property write, a heading rename) still lands on the bytes
it names; nothing is dropped from what is saved, and the Writer gate's `Bom.md` round trips stay
byte-identical. Obsidian's cache counts from after the mark instead — the heading-rename probe
saw its body edit land one character early in such a note — and Scoria does not copy that.

Every consumer was checked, each with a test that failed before the change:

- **Fixed by the parser:** the reading view, embeds (`![[Bom]]`, `![[Bom#Heading]]`), a canvas
  file card (whole and by subpath), page preview (whole and by heading), the metadata cache (the
  heading, its section, its `Pos` at line 0, column 3, offset 3; frontmatter behind the mark was
  already indexed), so the Outline pane and heading rename too, exports (built as the reading view
  is), and a plugin's `metadata.file` (the guest now sees `1 Heading@0`).
- **Fixed on their own:** search result rows and their context (`scoria-search::snippet`) and
  the Backlinks pane's context (`backlinks::context`) showed the mark at the head of line 1, since
  `str::trim` does not take U+FEFF; and a Note composer merge into a note with a mark but no
  properties, prepending, put the mark in the middle of the merged note. The target's mark now
  stays first.
- **Already right:** the source editor and Live Preview (the buffer holds no mark), word counts,
  spellcheck (from the buffer), template insertion (the writer round trip checks a template with a
  mark), a plugin's `vault.read` (mark taken off) and `vault.modify` (put back).

Recorded in [[Specification#Observed Obsidian behavior]] under the byte order mark.

### Backlinks and Outgoing links keyboard, 2026-12-24

The backlog's last open half of "Backlinks and Outgoing are flat per-occurrence lists" was
keyboard navigation of the rows: Down did nothing in either pane, where Tags, All properties
and Outline walk their trees. Nobody had looked at what Obsidian does there, so the probe came
first (`tools/obsidian-probe/backlinks-outgoing-keys.mjs`, Obsidian 1.15.1 in a private
headless sway with its own `--user-data-dir` and `updateDisabled`, the version read from the
window title at the start and the end of each session; see
[[Specification#Observed Backlinks and Outgoing links keyboard, Obsidian 1.15.1]]). The answer
is that there is nothing to walk: neither pane has a `keydown` listener or a scope, no row ever
takes `has-focus`, and every arrow, Home, End, PageUp, PageDown, Enter and Space with the pane
active reached the `body` unprevented and did nothing. Collapsing is by the mouse only. The
Backlinks pane's search field does not reach the rows either. What the panes do have is a
keyboard *position*: a click on the dock tab, the empty space or a section header makes the
pane the active leaf and takes the keyboard away from the note (the arrows no longer move the
caret), and Escape makes the note active again with its caret where it was. A file, link or
match row's click opens the note with its editor focused, a match on its own position.

So the change is small and mostly a matter of where the keyboard sits. Scoria left it on the
workspace root after such a click, where Down was already unhandled but Escape did nothing.
`panes::pane_key` now says, for a pane holding the keyboard, what each key bound to the dock's
tree handle does: `PaneKeyboard::Tree` (the three trees, unchanged) walks, clicks and lets
Escape go; `PaneKeyboard::Inert` (Backlinks and Outgoing links) lets every key go
(`cx.propagate()`, so `keys` still answers `handled: false`) and sends Escape to the note. The
two panes' lists are wrapped in `dock_tree`, `dock_tree_on_screen` counts them, the tab's click
focuses the handle through the existing `focus_dock_tree`, `TreeEscape` is bound to `escape` in
the `DockTree` context, and `keyboard_is_parked` treats the handle in an inert pane as parked,
so a row that opens a note still hands the keyboard to it. No ring is drawn, since nothing ever
moves one.

**Checked.** Two tests in `panes.rs` pin the key table for both kinds of pane. Driven once in
the running app (debug build, the probe's own five notes, the same headless sway, over the
control socket with mouse down and up a frame apart): from the editor on `Target.md`, a click
on the Backlinks tab put the keyboard in `DockTree` (`tree_keyboard: true`); Down, Up, End,
Enter and Space answered `handled: false` with the caret unmoved; Escape answered `handled:
true` and the focus was the editor's at the same offset, the next Down the editor's. A click on
Linked mentions folded it and took the keyboard the same way, and Escape gave it back. A click
on the match `First link to [[Target]].` opened `Alpha.md` at line 2, column 14 with the editor
focused, Obsidian's own position. The Outgoing links tab and its Links header did the same, and
its Alpha row opened Alpha with the editor focused. The Outline still walks (Down handled, the
ring on row 0) and its Escape still goes nowhere.

**Open.** Tab: in Obsidian it walks the browser's tab order into the note's header buttons,
which Scoria has no counterpart for. The probe's s04 and s05 steps (keys on each kind of row)
never reached a row, because no row can be reached; they stay in the script for the day a
version adds a ring.

### Clicks and selection in right-to-left reading-view paragraphs, 2026-12-24

[[#Line numbers, indentation guides and right-to-left, 2026-11-15]] left the reading view's
right-to-left paragraphs deaf: `RtlText` painted its rows and took no mouse at all, so a link in
a Hebrew or Arabic paragraph did not follow and its text could not be selected or copied. It now
takes what a left-to-right paragraph takes, through the same handlers. No probe: Obsidian's
reading view is Chromium's, and a selection there is the browser's own.

- **The hit tests are `rtl.rs`'s, pure and tested.** `RowGeometry` is one laid-out row: the
  paragraph's bytes it holds, its left edge (rows are right-aligned) and its glyphs left to right
  with their clusters. `caret_at` maps a point to the nearest caret (a row's `VisualRow`, so the
  right half of a Hebrew letter is before it and the left half after; right of a row is its
  start, left of it its end, past its trailing space); `glyph_at` is the glyph under the point or
  nothing, which is what a link answers to; `caret_point` is where a byte's caret stands, for the
  page preview's anchor; `range_rects` washes a logical byte range as a browser does, one
  rectangle per run of selected glyphs standing side by side, so a selection from Arabic into a
  Latin link is drawn in two pieces with the unselected letters between them bare. An empty line
  whose line break is selected gets a sliver at its right edge.
- **`RtlText` is interactive the way `InteractiveText` is.** It has an element id, an
  `on_click(ranges, listener)` that fires when a left press and its release land in the same
  range, and the hand cursor over one; `RtlLayout`, its handle, answers the hit tests once the
  frame is painted, as gpui's `TextLayout` does for a left-to-right run. Each `\n` in the text
  starts a row of its own: before, only the first line of a paragraph with hard line breaks was
  laid out. Backgrounds (`==mark==`, inline code) and the selection are painted from
  `range_rects`, since gpui's background painting assumes x rises with the byte and drew them
  wrong on a right-to-left row.
- **The reading view hands it the left-to-right path's handlers.** `TextHit` is the run's layout,
  gpui's or `RtlLayout`, and `selectable` (press, drag, double click for a word, triple for the
  paragraph) and `LinkMenu` (right-click menu, page-preview hover) hit-test through it instead of
  `TextLayout`; `link_clicks` is the click-to-follow both paths build their text with, so a click
  follows, Mod+click opens a new tab, a tag opens its search and a footnote reference jumps to its
  footnote. The selection is the view's own, in logical offsets, so it crosses paragraph boundaries
  and copies in logical order with nothing new; a paragraph flowing around pictures keeps its
  pieces' offsets through the same `Remap`.

**Checked in the app**, the release build on a scratch vault of Hebrew and Arabic notes in a
private headless sway (scale 1), driven over the control socket with press and release a frame
apart, screenshots by grim: a click on `Other` at the end of a wrapped Hebrew paragraph opened
`Other.md`; Ctrl+click on `[[Target|קישור פנימי]]` opened `Target.md` in a second tab; a click
on `#תגית` searched `tag:#תגית`; a click on `[1]` scrolled to the footnote; a right click on
`Target` in an Arabic paragraph raised the link menu for `Target.md`; a drag across three rows of
a wrapped Hebrew paragraph selected bytes 39–274 and washed the first row from the press
leftwards, the second whole and the third from its right edge to the release; a drag from Arabic
into `Target` selected ` 123 هذه فقرة عربية مع رابط Ta` and washed it in two pieces, `Ta` apart
on the left; a double click took `פסקה`, a triple click the whole paragraph; a drag from a
Hebrew paragraph into the English one below covered four runs and read them back in logical
order, a line each. `==הדגשה==` and inline `code` keep their backgrounds, now in the right place.
Not checked: the page preview's hover (a synthetic move over a link, left-to-right or right-to-left,
raised no pending preview in the headless session) and the clipboard itself (Ctrl+C was handled,
but the headless compositor had no seat to hold the selection); both go through the same code as
a left-to-right paragraph.

**Left.** Underlines in a right-to-left paragraph are still painted by gpui, which drew some and
not others (`Other` had one, the resolved `Target` in the Arabic paragraph none); each line of a
paragraph is reordered by its own first strong character rather than the paragraph's; the Search pane's match line in a right-to-left note
renders mostly empty.

### Tagged templates, against Obsidian 1.15.1, 2026-12-24

[[UI parity backlog#Syntax highlighting covers the 171 names Obsidian highlights]]: the
`js-templates` hook, which [[#The templating hooks and the flair names, 2026-12-24]] left.

**First, whether Obsidian runs it.** No earlier record held a tagged template: the 1.14.5
corpus and the fence-names run have only untagged ones, which come out the same either way.
So `tools/obsidian-probe/js-templates.mjs` was run on Obsidian 1.15.1 (the title said
1.15.1 at the start and the end), with a data folder of its own, `updateDisabled`, CDP port
9583 and a private headless sway from `tools/atspi-probe/session.sh`. It renders each
`tools/prism-port/samples/<name>.<variant>.txt` in the reading view. Obsidian does highlight
them, in `javascript`, `js` and `jsx` ([[Specification#Tagged templates, Obsidian 1.15.1]]).
It also differs from Prism loaded the way `port.js` loaded it, in three places. `md` and
`markdown` are not tags. TypeScript and TSX highlight no tagged template. And the hook runs
before JSX's walk, which then flattens an `html` template's text to `plain-text`.

**The load order, not the hook.** Prism's `createTemplate` makes an entry only for a language
that is already loaded, and a language that extends JavaScript copies whatever JavaScript holds
at that moment. Both differences fit one order: Prism's loader order with `typescript` moved
just before `js-templates` and `markdown` just after. That order predicts two more things,
and a second run checked both. A GraphQL description holds no Markdown, because GraphQL has to
load before `js-templates` and so before Markdown. And Markdown's copy of `<script>` has
`js-extras`' doc comments and the tagged-template patterns. Both held. `port.js` now takes the
loader's order, moves those two, and requires the components one by one, since the loader
would re-load their dependents and register their hooks twice. With that order, Prism renders
all thirteen probed blocks, the 1.14.5 corpus and the eighteen fence-names blocks byte for
byte as Obsidian did (51 of 51; the other two corpus entries name no grammar). Ten generated
language files changed: `javascript`, `jsx`, `mongodb`, `n4js`, `parser` and `wiki` lost the Markdown
entry, `typescript` and `tsx` lost the tags from their own template string, `graphql` lost Markdown in its descriptions, and
`markdown` gained the doc comment and the tags. No existing Prism sample's HTML moved.

**The hook.** `port.js` reads what the hook keeps in its closure into
`languages/js_templates.rs`. That is the names it runs for, found by running the
`after-tokenize` hooks on a made-up template under every name, and the two grammars it builds
from JavaScript's interpolation. `hooks.rs` ports `tokenizeEmbedded` with the placeholder walk
and the remap that `markup-templating` already had, made generic. Each `${…}` becomes a
`___CSS_0___` placeholder, the body is tokenized in the language with its hooks, and the
placeholders go back as `interpolation` tokens holding JavaScript, run through the hooks again.
It runs before JSX's walk. One deliberate difference: a placeholder the language splits across
tokens stays in Prism's output as `___CSS_0___`, along with every one after it. Scoria shows
those `${…}` as their source. No sample split one.

**Checked.** There are thirteen new Prism samples, keyed `<name>.<variant>` (the corpus test
takes the name before the dot). `tagged_templates_match_obsidian` holds Scoria to the probe's
thirteen blocks and checks that each block's source is still the sample's. The pattern test
covers the two new grammars. Five unit tests cover the hook. Disabling the hook fails three of
them plus the Prism and Obsidian corpora (javascript, js, jsx); running it after JSX's walk
fails `jsx.templates` in both corpora and one unit test.

### The view under a table cell, and composing in a field, 2026-12-24

Two faults in the editor, both there in 0.8.2.

**The view jumped to the end of a tall table.** A table's source lines are folded into its first
one, which has the whole table's height; the others have none. `reveal_cursor` added those heights
up to the caret's line, so for a caret in any cell it came to the table's foot, and when that was
under the view it scrolled there. Opening a cell of a ragged table asked for a reveal (its re-pad
went through `after_edit`), and so did leaving a cell that had been typed in, a drop of a dragged
row and the "+" bars. Now:

- The table's grid reports its rows' boxes as it is laid out (`TableHost::rows`), the editor keeps
  them by the table's first line (`table_rows`), and `reveal_cursor` takes the caret's row from
  them (`table_row_at`). `least_reveal` moves the view only for a row that is not fully on screen;
  one taller than the view counts as on screen while any of it shows.
- A click asks for no reveal of its own. Closing a cell asks for none either: the key that closed
  it reveals the caret it moves. Where a click does write something first (a property field, a cell
  in a callout), the reveal waits for the frame, when the caret is in the clicked cell.
- With the row known, a key that opens a cell now follows it off the screen, and so does typing in
  a cell the view was scrolled away from. Before, neither did.

**Composed text went to the document.** The editor's input handler gave a commit to the open field
but everything else to the buffer: `replace_and_mark_text_in_range`, `marked_text_range`,
`selected_text_range`, `text_for_range`, `bounds_for_range` and `unmark_text` knew of no field, the
inline title included, whose `marked` nothing in the editor set. So a composition in a property's
value wrote its preedit into the frontmatter at the document's caret, the commit went to the field,
and the preedit stayed behind: typing `漢字` over `kan` left `kantitle: old` in the note. In the File
properties pane and the reading view the same happened, and with only a type menu open there even
plain typing reached the note, since that handler is registered for the menu too.

The title's half (`inline_field`) now works on a trait, `Composing`, that `Editing` and
`properties::Field` implement, and the editor's handler asks `Editor::composing` for the open field
before it looks at the buffer. `Field` gained its `marked` range, dropped by any other edit or caret
move, and a `CaretBox` its clones share, which the caret element fills as it is laid out: that is
where the candidate window goes, on every surface. With no field open and another surface's menu
holding the keyboard, the handler answers nothing. The reading view's own title already used
`inline_field` in full.

**Driven** in debug builds from before and after, each in a private headless sway. A ragged table of
300 rows, over the control socket (scroll in pixels into the table):

| | Before | After |
| --- | --- | --- |
| click a cell at the top of the note | 9052 | 0 |
| scrolled to 2884, click a cell | 9052 | 2884 |
| type there, click another cell | 9052 | 2884 |
| type, scroll on to 4884, click a cell | under the table | 4884 |
| click the text above, a cell typed in | 9052 | 0 |
| at 5448, drag a row two down | 9153 | 5448 |

Then 40 times Arrow Down and 60 times Arrow Up in the cells, typing after scrolling 2000 px away,
Enter on the last row, undo and Ctrl+Home, each with the caret's row on screen.

The input method was a real one as far as the app can tell: a small client of sway's
`input-method-v2` that set a preedit `ni`, then `に𝒳`, cancelled it, and committed `漢字` over `kan`,
and then `wtype` for a dead acute and `e`. In a table cell, a property's value and key, a list's
trailing input, the inline title, the pane's value and the reading view's value and title, the text
landed in the field alone and the note held exactly what the field committed; before, all but the
reading view's title wrote into the note. One Ctrl+Z took a cell's whole composition. The rectangle
sent to the compositor (`set_cursor_rectangle`) was in the field. It follows the caret a step late,
as in the document: gpui asks before the frame that draws the new text.

**Unit tests.** `inline_field` runs a composition through the title and each kind of property field:
UTF-16 ranges after multi-byte text, a commit with text on both sides, the three ways a platform
cancels, a selection replaced, a key ending a composition; `editor` has a cell's composition against
the note's bytes and its undo, and the row geometry of a 300-row table.

**Not checked.** A real input method (fcitx, ibus), X11, macOS and Windows; a popout; a composition
in a callout's table. The property fields still have no selection, and no composition is underlined
anywhere.

### The question before a link opens another application, 2026-12-25

Every external link went to the system's opener on a click, whatever its scheme. A note may come from someone
else, so this was a safety gap as well as a difference from Obsidian. What its question's answers do was asked
first (`tools/obsidian-probe/external-link-question.mjs`, 1.15.1,
[[Specification#The question before a link opens another application, 2026-12-25]]).

**What changed.**

- `open_link::judge` decides: *open*, *ask* or *refuse*. The address is read once, by the URL parser browsers
  share, and the text that parser writes is what is judged, shown and handed over, so the three cannot differ.
  What it cannot read as an absolute address is refused. A scheme on neither list is asked about.
- `Workspace::open_address` is the only caller of `judge` and the only place a vault's address reaches the opener.
  `clippy.toml` disallows `gpui::App::open_url`, so a new caller fails CI's clippy; the three `allow`s are the list
  of what may call it: `open_address`, the Help window's own pages and the PDF an export just wrote.
- `LinkQuestion` is the modal. The keyboard starts on *Cancel*; Tab and the arrows move it, Enter and Space press.
  The second press of a double click on the link answers nothing. Controls, bidirectional marks and characters
  that show nothing are drawn as `‹U+202E›`; an address over 8,000 characters keeps its two ends and says how many
  are left out.
- *Always open … links* is `openSchemes` in `scoria.json`, the key and shape Obsidian writes in `obsidian.json`.
- A missing picture inside a link was a second link under the same click, and both were opened. The outer one is
  the only one now.

**Who opens what**

| Caller | Address from | Now |
| --- | --- | --- |
| `follow_link`: clicks and *Follow link* in Live Preview, Source mode and the reading view, *Open link in default browser*, embeds, callouts, linked images, popovers, footnotes, canvas cards and a link card's *Open external link*, what a plugin renders | the vault | judged |
| a bookmark of an address, in its pane and in the quick switcher | the vault | judged |
| the release notes' links | Scoria | judged too, all `https` |
| the Help window's pages | Scoria | as before |
| the PDF after *Export to PDF* | Scoria | as before |
| *Open in default app*, *Show in system explorer*, *Reveal*, the themes and snippets folders | a path the person picked, not an address | as before |

**Checked.** Unit tests over the probe's addresses and over ways round the rules: case, leading spaces and
controls, tabs and line ends in the scheme, percent-encoded colons, look-alike letters, no scheme, drives and
network paths. **Driven** in the debug build over the control socket in a private headless sway, with an
`xdg-open` on the app's `PATH` that writes down what it is given: fourteen addresses in each of the three modes, a
raw `<a>`, a linked image, a callout, an embed, a footnote, a canvas text card and link card, both menus' row, a
bookmark in its pane and in the switcher, a popout; and every answer by keyboard and mouse, the choice kept over a
restart. The opener was given the address after *Open Link* and nothing otherwise.

**Not checked.** A link in a page preview and in a plugin's output, which take the same `follow_link`; a screen
reader on the question; Windows and macOS.

### The index's locks, 2026-12-24

The window stopped answering, for good, during a burst of files changed outside the app with
a note open, on a machine under load. It was found while a hang on the plugin events branch
(#143) was hunted, and it is not the plugins': it was caught with no plugin enabled, the
functions involved are as they are on `main`, and 0.8.2 has it. `eu-stack` on a stuck build of
that branch showed three threads that were not idle:

- a background worker in `VaultState::absorb` (from `apply`, from `files_changed`), inside
  `RwLock::write` of the texts: it holds the cache for writing, taken on the line before;
- a background worker in `mention_sections` (from `compute_mentions`, the open note's unlinked
  mentions, started again after each batch of changes), inside `RwLock::read` of the cache: it
  holds the texts for reading, taken on the line before;
- the main thread in `VaultState::texts`, from `search::describe`, from `Workspace::describe`,
  from the control socket's `state`.

The two workers each hold what the other wants. The main thread is stuck too because the
standard library's `RwLock` keeps a new reader behind a writer that is waiting, so its read of
the texts queues behind `absorb`, and every later read of the index from the window does the
same. The two acquisitions are a line apart in both functions, which is why it takes a machine
where a thread is taken off the CPU between two lines. The same rule opens a wider door, which
the test goes through: the window holds the cache while it draws, `absorb` queues behind it, the
mentions take the texts and then wait behind `absorb` for the cache, the window lets go, and
`absorb` has the cache and waits for the texts forever. Putting every reader in one order was
not the fix: the vault, the cache and the texts are read two and three at a time in a dozen
orders (the graph's build, the switcher, `rename`, `rename_preview`, the search, the bases'
rows, the Note composer), and the next reader written would be the next hang.

The fix is in the locks, two rules that make every order safe (`IndexLock` and
`VaultState::index_mut` in `workspace.rs`). The three are `parking_lot` locks read with
`read_recursive`, which never waits behind a writer that is itself still waiting. And the one
writer that takes two of them, the cache and the texts together, never holds one while it
waits for the other: it tries the second, and if that is busy gives the first back and waits
for the busy one instead. So a reader is only ever stopped by a writer that has everything it
needs, and a writer waits holding nothing. The file list's writers (`apply`, `create_note`,
`duplicate`, `rename`, `trash`, `add_attachment`) take it alone and let it go before the cache
and texts are taken. The standard library's poisoning was already ignored on every one of
these (`unwrap_or_else(|e| e.into_inner())`), so `parking_lot` having none changes nothing.
The guards stay in the app crate: no `no gpui` crate sees `parking_lot`, and the dependency
was in `Cargo.lock` already, through gpui.

What a writer pays is waiting for as long as reads overlap with no gap. The window's reads are
a few lines each. The long ones are background tasks: a search holds the cache and the texts
for the whole of `run_search`, the mentions hold both for the whole of `mention_sections`, the
graph's build holds all three. On the 20k-note vault `scoria-bench generate` writes, a release
build on the 128-core machine with no load of its own, `run_search` took 74 ms for `the` (18,063
results) and 9 ms for a word that is nowhere, and `mention_sections` for one note took 2.0 s:
it runs the open note's names over every text. Most of these are started by a change being
taken in (`after_changes` reruns the search and `refresh_panes` the mentions), so they cannot
start while `absorb` waits. The ones that can are started by the user, or by a client of the
control socket: opening a note (`show_file`), the backlinks' context toggle and a typed query.
None of them is cancelled when a newer one replaces it, only its result is dropped, so opening
a note more often than every 2 s keeps the mentions' reads overlapping, and a change waits
until that stops and the last scan ends: unbounded in principle, in practice the length of a
run of clicks plus one scan, longer under load. Nothing in the app does that by itself. If it
ever matters, the cheap fix is for a superseded scan to stop (its generation checked inside the
loop over the texts); the thorough one is for long readers to take a snapshot (an
`Arc` of the texts' map, swapped by the writer) and hold no lock while they scan.

`a_change_taken_in_between_two_readers_stops_neither` holds it: a reader holds one lock, a
change arrives and waits, readers in the mentions', the graph's and the switcher's orders start
behind it, the first reader lets go, and all of them and the change must come back; once for
each of the three locks held first. With the test alone on `main` it stops at the first ("a
reader never came back (cache held)", after its 20 s); with the fix it passes in under a second.

Driven on debug builds of both, in a private headless sway: a scratch vault of 502 notes with
`Loop.md` open, `state` asked over the control socket every 50 ms, and bursts of 3,000 notes
written into a new folder (each naming `Loop`), the folder removed once the window answered
again, under `stress-ng --cpu 500` on all 128 cores. `main` stopped in its fourth burst: `state`
went unanswered for 90 s, the load average at 512, and the window never came back. The fixed
build went through twenty bursts. Its slowest `state` took 7.6 s, and the load average reached
873 because another session's load was on the machine too. No stacks were taken of the stuck
`main` run. Its symptom matches the description above, and the test shows the cause.

### A remote image that fails to load, 2026-12-24

A remote image that failed once was never requested again for the life of the app (gpui's
asset cache keeps a failure as it keeps a load), and Live Preview showed the failed image's
source as link text where the reading view shows the alt. The record said a 404 was asked for
again "on every render" without saying which, so a probe counted the requests of each step
(`tools/obsidian-probe/remote-image-retry.mjs`, Obsidian 1.15.1 in a private headless sway with
its own `--user-data-dir`, the image served by the script on 127.0.0.1, see
[[Specification#The 2026-12-24 pass: when a failed remote image is asked for again]]): Obsidian
asks again when a view builds a new `<img>` -- the note opened (again, in another tab, or
another note on the same URL), the reading view's first render in that open, the reading view
re-rendering the paragraph holding the image, `app:reload` -- and never on a timer, the caret,
typing, scrolling, a tab switch, a second switch to reading or a change elsewhere; Live Preview
keeps its broken image until the note is opened again, even after the reading view loaded it.

Scoria now keeps the failed URLs (`remote::Failures`) and, on those triggers, forgets the
failures among the URLs the trigger covers in gpui's cache, once each; the request is made by
whichever view then draws the image, so nothing off screen is fetched. The workspace marks an
open (`opening_note`: a file opened, back or forward, a split); Live Preview asks when the
opened note's parse lands, the reading view at its first render of it, and a reading-view
rebuild asks for the images of top-level blocks whose source hash changed (`Model::remote`).
Live Preview draws a failed image as its alt in the body colour, one line tall
(`PictureSource::Broken`). The tests drive the record against a stand-in for gpui's cache that
counts requests (`remote.rs`), so none touches the network. Driven once in the app as well (a
debug build in a private headless sway over `--control`, the image served on 127.0.0.1): one
request for the opened note, none idle, on typing, on a second switch to reading or back to
Live Preview, one on the first switch to reading, on reopening, on another note with the URL,
on an open in reading view and on `app:reload`, and the fixed image loaded on the next open;
both views drew `flaky alt` as plain text. Not mirrored: `app:reload` also
re-requested a *loaded* image. Unprobed, and asking nothing: a note first opened in reading
view then switched to Live Preview, hover previews, embeds, canvas cards, a refused
connection, a hinted 404's box.

### The quick switcher's keys, footer, rows and bookmarks, 2026-12-24

Parity gate D10, D11 and D12 were three halves of one modal: Obsidian's quick switcher lists
bookmarks, opens a row in a new tab, to the right or in a window by its modifiers, names three of
those keys in a footer, and draws its rows differently. What the gate run had not recorded was
probed first (`tools/obsidian-probe/switcher-keys.mjs`, Obsidian 1.15.1 in a private headless
sway, [[Specification#Observed the quick switcher's keys, rows and bookmarks, Obsidian 1.15.1]]):
the footer's words, what Ctrl+Alt+Enter and Ctrl+Alt+Shift+Enter do, every combination of the
three modifiers with Enter on four kinds of row, clicks with modifiers, the empty query's order,
and what Enter does on a folder, a search and a URL bookmark. The data folder's `obsidian.json`
was written with `"updateDisabled": true` before the first launch; the window title read 1.15.1
at the start and the end of both sessions.

All of it is in `switcher.rs`:

- **Keys and clicks.** `Place` (here, a new tab, to the right, a new window) and a `Gesture`
  (open the row, or create the query) for each Enter: Mod+Enter, Mod+Alt+Enter and
  Mod+Alt+Shift+Enter open the row in a new tab, a new group to the right and a popout; Shift+Enter
  and Mod+Shift+Enter create the query here or in a new tab; Alt and Alt+Shift are plain Enter,
  bound so they never reach the field. A click takes Mod (new tab), Mod+Alt (to the right) and the
  middle button (new tab); Shift and Alt change nothing, as Obsidian's did. `event_for` turns a row
  and a gesture into the event; the bindings are spelled per platform (`ctrl-` or `cmd-`), since
  `KeyBinding::new` panics on the menus' `secondary-`.
- **The footer.** `ctrl ↵ to open in new tab`, `ctrl alt ↵ to open to the right`,
  `shift ↵ to create`, 12 px, muted, the keys in weight 600. The macOS words were not seen; Scoria
  writes `⌘ ↵`, `⌘ ⌥ ↵` and `⇧ ↵` there.
- **Rows.** A file is its path as shown (`Folder/Beta`, `Board.canvas`): the name is matched first,
  the whole path at a small penalty and lit where it matched, and the `.md` is no longer part of
  what is matched, which also closes the difference
  [[Specification#Observed a full path typed into the file pickers, Obsidian 1.15.0]] had left.
  An alias is the alias over its note's path with the forward icon, a link target no file has
  carries the file-plus icon, and a query nothing matches becomes the create row, `Enter to
  create` on its right, where Scoria had a line of text. The list is a scrolled column rather
  than a `uniform_list`, because a row with a note under it is taller.
- **Bookmarks.** Every bookmark but a group or a graph is a row: its title, behind its group's,
  over its path and subpath, query or address, with the bookmark, search or globe icon, ranked
  with the files (a quarter point under a file of the same words) and never in the empty query's
  list. They are rebuilt each time the switcher opens, since a bookmark edit changes no file.
- **The empty query.** Obsidian lists `lastOpenFiles`, which takes a file when it is left. The
  switcher took the active tab's history; it now takes the workspace's `lastOpenFiles` through
  `recent_files`, which moves the active file down a place when it is first and drops it when it is
  alone. Scoria's list takes a file when it opens, so that is Obsidian's order when the active file
  was the one left just before the last and not otherwise; recording the file left instead would
  change `workspace.json` and the Note composer's list too, and was left for its own change.
- **Text.** The placeholder is `Find or create a note...` (three full stops, as the probe read it) and
  the empty state `No recent files found. Type to search...`. The control socket's modal dump
  gains `notes`, `empty` and `instructions`.

`workspace.rs` changed where the events land: `open_switched` sends a row to `open_file`,
`open_in_new_tab`, `open_to_right` (then to the subpath) or `open_path_in_new_window`; a create
with a place goes through `new_note_file`, split out of `create_note_for`, and then the same
call. Folder, search and URL bookmarks take the bookmarks pane's own calls.

**Checked in the app**, a debug build on a copy of `docs/scoria-demo` with a `bookmarks.json`
added (a block, a folder, a search, a group), in a private headless sway, driven over the control
socket: `basalt` listed `Rocks/Basalt`, then the grouped bookmark `Trip/Basalt` over
`Rocks/Basalt`, then two images with their folders; Enter, Alt+Enter, Ctrl+Enter,
Ctrl+Alt+Enter and Ctrl+Alt+Shift+Enter put Basalt in the tab, the tab, a new tab after Home, a
group to the right and a popout; Shift+Enter and Ctrl+Shift+Enter made `Check shift-enter.md` in
the tab and `Check ctrl-shift-enter.md` in a new tab; `^vesicle` opened Glossary with the caret on
the block's line; `Rocks` listed the folder bookmark first and Enter showed Files; `zzzq` and
`Rocks/Basalt.md` listed only the create row; a click, Ctrl+click, Ctrl+Alt+click and Shift+click
on `pumice` opened Pumice in the tab, a new tab, a group to the right and the tab, creating
nothing; the empty query read "No recent files found. Type to search..." with only Home opened,
and `Glossary, Rocks/Basalt, Home` after Home, Basalt, Glossary, Basalt, which is Obsidian's
order. Not checked: macOS, a middle click, a URL bookmark (it would open a browser).

### Markdown links in properties, 2026-12-24

The heading rename above left one gap: the index listed only wikilinks in properties, so a note
whose only link to a heading was `up: "[x](Target.md#Old)"` was not among the backlinks, and
neither was it in the backlinks pane, the outgoing links, the graph or the counts. A probe first
(`tools/obsidian-probe/frontmatter-markdown-links.mjs`, Obsidian 1.15.1 in a private headless
sway with its own `--user-data-dir` and `XDG_RUNTIME_DIR`, see
[[Specification#Observed Markdown links in properties, Obsidian 1.15.1 (installer build 1.13.7)]]):
`frontmatterLinks` holds a value that is one Markdown link, start to end, with the body's `link`
(angle brackets off, `%20` decoded, `.md` and the subpath kept) and its text as written for
`displayText`; text around it, padding, an embed and a URL are not in it, and neither is a
wikilink inside longer text or a wikilink embed. Every view that reads links shows them, and
both renames rewrite them. What surprised: the value is taken apart by a looser pattern than an
inline link — the text to the first `](`, the destination to the last `)`, an unquoted second
word allowed — so `[a](Other.md) [b](Sub/Deep.md)` is one link to `Other.md)`, and
`[[Other]] [x](Other.md)` one to `Other.md` with the text `[Other]] [x`. Forty-five narrower
values pinned that down.

The first run was on 1.16.2, not 1.15.1: on Linux `run-block.sh` wrote `updateDisabled` only on
macOS, and the fresh data folder updated itself on first launch (its window title said so; the
run was kept as `…-frontmatter-markdown-links-1.16.2.json`). Run again on 1.15.1 with
`updateDisabled`, and a version step added at the end, every observation was the same but two
values: `[x](<>)` is a link with the link `""`, the note itself, where 1.16.2 lists none; and
`[x]()` as a whole value leaves the note with no cache at all on 1.15.1 (its body links,
headings and tags with it), which `Shapes.md` hid by holding all forty-five at once, so the
probe now also writes each value into a note of its own.

`scoria-cache::value_link` is the one test now, for the index and through it for both renames:
the one parser reads the value as a single wikilink (no embed) or a single inline link with a
destination into the vault, the whole string; an empty destination counts only when written
`<>`. That drops what the index used to add, a wikilink
inside longer text or an embed in a property, which Obsidian never listed. It is not Obsidian's
looser pattern: the values only that pattern takes (eleven of the forty-five, `two` among them)
stay text, written down as a difference rather than a second tokenizer. A `[x]()` value is no
link and the note is indexed as 1.16.2 does: copying 1.15.1, which drops the whole note's
metadata and so every rewrite a rename owes it, would lose links. The heading rename's own
`whole_value_links` went, since the index's list is now the same list. A file rename rebuilds a
property's Markdown link with the body's `rebuild_markdown_link` — the `.md` added, `<…>` or
`%20` kept as written, a title and subpath kept — and every rewrite, and the line a backlink
shows, finds the value again only where it stands as a whole scalar: between two of the same
quote, or alone on its line as a block scalar's. Before, a file rename would also have rewritten
the same text inside a longer value.

Checked by eight tests in `scoria-cache` over the probe's notes: `Probe.md`'s list key by key,
the unquoted and folded values, the forty-five shapes and two more against 1.15.1's entries (the
eleven differences spelled out), `[x](<>)` counted as the note's link to itself,
`resolvedLinks` and the backlinks of a note linked only from a property,
the heading rename on that note, and the three file renames' bytes in LF, CRLF and behind a byte
order mark.

### The templating hooks and the flair names, 2026-12-24

[[UI parity backlog#Syntax highlighting covers the 171 names Obsidian highlights]],
what [[#Syntax highlighting's long tail, 2026-12-24]] left: from 171 languages to 184, under 247
names.

**`markup-templating` is ported whole, not once per language.** PHP's hook was already in
`hooks.rs`, written for PHP alone with its pattern copied out of `prism-php.js`. Twelve more
languages stand on the same pair of hooks — django (and jinja2), ejs, erb, etlua, ftl,
handlebars, latte, liquid, smarty, soy, tt2 and twig — and each one differs only in the pattern
its `before-tokenize` swaps out. Those patterns are local variables inside Prism's closures,
and FreeMarker's and Smarty's are built at load time, so `port.js` does not copy them. It reads
them off the hooks: every name `Prism.languages` holds is run through `before-tokenize` once,
with a `code` whose `replace` records the pattern it is called with. A name counts when the hook
left a `tokenStack` behind. The patterns are written to `languages/templating.rs` along with
the grammar each hook switches to. That grammar is markup everywhere except Latte, which has a
markup of its own. `hooks.rs` runs them all through one function, the old PHP walk made
generic. Three things are code rather than a pattern, so they are ported by hand: PHP's hook
does nothing unless the code holds a `<?`, Liquid leaves `{% raw %}…{% endraw %}` alone, and
Smarty and Soy leave `{literal}…{/literal}` alone.

**The hooks are keyed on the name, not the grammar.** Prism's hooks check `env.language`, the
word the block asked for. `jinja2` has a hook of its own, and its islands are `jinja2` tokens.
`hbs`, `mustache` and `eta` name the handlebars and ejs grammars, but no hook is registered for
them, so their whole block is tokenized in the template's grammar with no markup at all.
Obsidian 1.15.1 renders all four that way. `hooks.rs` now dispatches on the lowercased name,
and the Markdown walk names `md` beside `markdown`, as Prism's own hook does.

**XQuery's walk is JSX's with three changes.** A `{` followed by another `{` (or preceded by a
`plain-text` `{`) opens no expression, a `comment` is left alone, and text that is only
whitespace goes back to bare text instead of a `plain-text` token.

**Deep copies are shared.** XQuery is `extend('markup')` and Latte's markup is another copy, so
written out naively each would carry a full copy of CSS and JavaScript, the way `xml` carries
its own copy of markup (`xquery.rs` came out at 1095 lines). While these thirteen languages are
claimed, `port.js` writes a reference instead of a copy whenever the copy matches an owned
grammar entry for entry, down to the same RegExp objects. `xquery.rs` is 220 lines. The rule is
kept to these languages, so every earlier file is still byte for byte what it was. The one
exception is Pug, whose `:atpl` filter now refers to `twig::TWIG` instead of holding its own copy.

**Checked.** There are sixteen new samples: one for each of the thirteen languages, and
`jinja2`, `eta` and `hbs` to pin the name keying. The templating ones hold real template syntax
inside HTML (filters, loops, comments, a `{% raw %}` and a `{literal}` block), and XQuery's holds
element constructors with text, `{…}` and `{{`. Unit tests cover a placeholder the source
already spells out and PHP with no `<?`. All 187 Prism samples match byte for byte. The same
eighteen blocks rendered by Obsidian 1.15.1 (`results/2026-12-24-fence-names.json`, one per
name plus PHP in HTML) match Scoria's HTML byte for byte too. The placeholder patterns compile
in `every_pattern_compiles`. `js-templates` is still unported: it is not a placeholder swap but
its own tokenizer over a template's interpolations, so it did not fall out of this work.

**The flair names, probed.** `tools/obsidian-probe/fence-names.mjs` ran the same day on
Obsidian 1.15.1, in a private headless sway with a data directory of its own and updates
switched off. It renders the eighteen blocks above, and it also builds a word list from the
highlighter's own table: every name and alias, minus the words the flair table already has and
the words any earlier flair run tried. That left 94 words, among them all 84 the long tail had
left unprobed. Each is fenced once as written and once in capitals, which tells a name that
happens to equal the word apart from a word shown as written. All 188 fences came back as
written, in their own case. None of the 94 has a name. That fits the earlier runs: the flair's
names are CodeMirror 5's mode table, and `cm5-words.mjs` had already tried every name and alias
in it. So `FLAIR_NAMES` gains no row, and the word-as-written fallback is already right for
every name Scoria highlights. Two smaller things showed up in the run. `window.Prism` is not a
global in 1.15.1. And the `eta`, `hbs` and `mustache` blocks carry no markup tokens at all,
which is what pinned the name keying above.

### A probe batch: seven questions the backlog was waiting on, 2026-12-24

No Rust changed. Seven behaviours that notes here called unprobed were read out of Obsidian 1.15.1 (the
window title at the start and end of every run) by seven scripts, each on a throwaway vault in a private
headless sway, with a data folder of its own whose `obsidian.json` held `"updateDisabled": true` before the
first launch. What each found is in the Specification. What Scoria did was read in the code, not driven; its
column is brought up to date with what was built from the table later the same day.

| Question | Obsidian | Scoria |
| --- | --- | --- |
| [[Specification#What Edit link and Edit tag do, 2026-12-24\|Edit link, Edit tag]] | select the link's inside or the tag's name; write nothing | the same |
| [[Specification#AND is a word, 2026-12-24\|Search: `AND`]] | the word "and" | the same |
| [[Specification#Typing into an empty table cell, 2026-12-24\|Typing in an empty table cell]] | `\| xy  \|`, the table re-padded on every key | the same |
| [[Specification#Leaving a Bases cell, its list keys and three panels, 2026-12-24\|A Bases cell and three panels]] | Escape discards text and a number but **keeps** a list's typed item; Hide all writes `groupOrder: []` | the same |
| [[Specification#A new note without an inline title, in reading mode, and in a new pane\|A new note]] | the view header's title when there is no inline one; edits in reading mode too; a split for the new pane | the same |
| [[Specification#Where a plugin's menu rows land, 2026-12-24\|A plugin's menu rows]] | no section goes before Rename... and Delete; load order; the selection from before the click | the same, but no `file-menu` rows on a wikilink in the editor |
| [[Specification#Copying a folder, 2026-12-24\|Copying a folder]] | bytes copied, no link rewritten | the same; folders whose names start with a dot too since 2026-12-25 |

**Three earlier readings were wrong**, each because the run that made them could not tell two explanations
apart: `foo AND` found nothing because the notes held no "and", not because an operator dangled; "typing
re-pads nothing" came from a plugin's edits and one key that happened to fit; and `iterateRootLeaves` does
not miss a new tab (the probe README said so): it stops when its callback returns something truthy, as
`(l) => list.push(l)` does.

**The backlog was read against the code** in the same pass: its counts, several "still open" sentences whose
half had landed since, and nineteen entries whose Landed line stood below the paragraphs it overrules, moved
up so that *read the `Landed` lines first* holds.

**What it left to build, smallest first**, all of it built the same day
([[#AND in search, keys in a table cell, Edit link and Edit tag, 2026-12-24]],
[[#Plugin rows where Obsidian puts them, the header title, Create note to the right, and copies, 2026-12-24]],
[[#List cell keys, an empty group order and Delete summary, 2026-12-24]]): drop `at_dangling_and`; the two Edit rows; keep a list cell's typed item on
Escape; a plugin's row without a section before Rename... and Delete, and rows in load order; the view
header's title focused on a new note without an inline title, and rename started on a copied folder; the
split for `new-file-in-new-pane`; an empty `groupOrder`; and the re-pad on every key, the largest, since the
cell is a field of its own here.

### Accessibility, the focus and the trees, 2026-12-24

The second pass of the day, on top of [[#Accessibility, the ribbon first, 2026-12-24]], taking
the next things in [[Accessibility#What is next, in order]]: the tooling that pass asked for, a
node for the focused text field, and the panes' trees. The suggestion lists were to follow only
if these came out solid, and they did not get built; why is the most useful thing found.

**What Obsidian has** (`tools/obsidian-probe/accessibility-trees.mjs`, 1.15.1 with
`updateDisabled` written before the first launch, the title read in `s00`;
[[Specification#Text fields, trees and suggestion lists]]). A text field is the one thing with
a real role, `textbox` or `searchbox`, and its name is its placeholder because nothing labels
it. No tree is a tree: a row of Files, Bookmarks, Outline or the search results is an unnamed
`group` (Chromium's word for a draggable `div`) around its text, a tag's row is bare text, and
open, marked and the keyboard's row are classes. The keyboard never moves the document's focus
onto a row. A suggestion list is text with one `is-selected` class; the input names no active
descendant.

**What was built.**

- **`a11y_tree` on the control socket** (`scoria_a11y_tree` over MCP), the table's 28th method:
  the tree gpui last built for a window, nested, with the node the platform is told has the
  focus and an outline as text; `raw` adds gpui's dump, which names each node's view and source
  line in a debug build. `a11y::tree_report` shapes it and is tested on a canned dump. It needs
  accessibility on (gpui builds nothing otherwise) and no bus client.
- **The text field** (`text_input.rs`, through `Accessible::a11y_text_field`): a text input, or
  a search box for the fields Obsidian makes `type="search"` (`TextInput::set_search`, set by
  `tree::filter_input` and the Search pane), named by its placeholder, holding its text. Its
  `div` has an id now, which is all the focus needed to land on it. The text is told a second
  time as `TextRun` children with each character's byte length and the word starts, and the
  selection is set on the raw node: without the runs AccessKit offers no text interface, and a
  screen reader could read the name and nothing in the field. A client's `SetTextSelection`
  moves the caret and the selection. `accesskit` is a direct dependency for this, pinned to the
  version gpui resolves, since gpui re-exports the role and not the node.
- **The trees.** `Accessible` gained `a11y_pane`, `a11y_tree`, `a11y_tree_item(level, expanded,
  marked)` and `a11y_tree_row(name, set, keyboard)`, and `a11y::set_positions` counts a flat list
  of rows into sets by their depths. `tree::row`, which Tags, All properties, Outline, the
  linked Outline and Bookmarks all draw with, says the role, the level, `expanded` from its
  fold, `selected` from its `active` and the flair as the description; each caller adds the
  name, the set and whether the row is the keyboard's. Files and the search results draw their
  own rows and say all of it themselves. In `workspace.rs` that is additions only, 22 lines as rustfmt lays them out: `.a11y_tree()`
  on the three lists, a line counting the sets and a line naming the row in each loop, and one
  `label.clone()`.
- **Where the keyboard is.** A pane that holds the keyboard has a node (Files and Bookmarks
  hold it on the whole pane, so the pane is a `group` around the tree; the `DockTree` panes
  hold it on the list, which is the tree), and its ringed row claims the active descendant:
  the pane keeps the focus, as in Obsidian, and the row is what the platform is told.
- **The switcher's placeholder** ended in an ellipsis character; Obsidian's ends in three full
  stops. Found by the test that holds the placeholders to the names in the probe.
- **`tools/atspi-probe`**: `session.sh start` holds a virtual keyboard on the seat; `dump.py`
  shows attributes and the Text interface, and has `--focused` and `--select`.

**Checked through AT-SPI**, a debug build on a throwaway vault in the private session.

- Before, with the palette open and text typed: the frame, the tool bar, four buttons; the
  focus on nothing. After: `entry "Select a command..." [editable focusable focused
  selectable-text single-line] text="bold thing" caret=10`. Shift+Left twice read `caret=8
  selection=8..10`. `SetCaretOffset(2)` and `SetSelection(5, 10)` through AT-SPI moved them,
  and the next typed character replaced the selection ("bold X"). Escape put the focus back on
  the frame. The Search pane's field, a pane's filter and the switcher's field read the same
  way, each by its placeholder.
- Files: `panel > tree > tree item` rows named by the file, `posinset` counted within the
  folder, `selectable selected` on the open file, and `focusable focused` on the ringed row
  after each arrow key, a row inside an opened folder included. `click` on a row through
  AT-SPI returned true.
- Bookmarks: the same shape; Down, Down put the focus on the group. Outline and Tags: a `tree`
  with `focusable`, the ringed row focused after a click in the pane's empty space and an arrow
  key, Left folding a heading and the rows under it leaving the tree. Tags and All properties
  carry the count as the description. The search results: file rows and match rows, the counts
  as descriptions.
- Orca 50.3 in the same session, speech off, its debug log kept: it follows the focus onto
  each row and says its name, says "Select a command..." "entry." for the palette, and shows
  the field's text in braille. [[Accessibility#How to check]] has the lines.

Dumps in `tools/atspi-probe/results/`: `focus-before`, `focus-after`, `trees-before`,
`trees-after`, `trees-after-bookmarks-tags`, `trees-after-search`, and `orca.log`.

**Not checked, and not right yet.**

- **The level, the expanded state and the set size do not reach AT-SPI.** They are in the tree
  gpui builds (`a11y_tree` shows `level=2 expanded=false position_in_set=0 size_of_set=2`), and
  `accesskit_atspi_common` 0.19.1 maps none of the three: it has no mapping for a level or for
  expanded and collapsed at all, and reads a set's size from the container, which a flat list
  of rows cannot answer for a nested set. The Windows adapter maps the first two. On Linux a
  listener hears a row's name and not that it is a folder, open, or two levels down. Nothing
  in Scoria can add it; it moves with the gpui pin.
- **The search results' keyboard row is not told.** The field keeps the keyboard there.
- macOS and Windows entirely. Whether AccessKit's level counts from one is not settled by its
  source (the Windows adapter writes it raw into `aria-properties` and plus one into the UIA
  level); Scoria hands it the ARIA count, from one.
- A listening. The Orca pass is a log with the speech off.

**Why the suggestion lists were not built.** gpui reports an active descendant only for a row
*under* the focused element. A palette's rows are beside the field that has the focus, and so
are the search results. AccessKit's own `active_descendant` on the field's node would do it,
and its adapters follow it, but it wants the row's node id, and gpui keeps the id of a real
element crate-private. The ways through (synthetic rows whose ids are known, or an accessor
upstream) are in [[Accessibility#What is next, in order]], first.

**Traps.**

- **AccessKit counts a position in a set from zero**; its adapters add one. The first dump
  read `posinset=2` for the first row.
- **A headless seat has no keyboard, so nothing is ever focused.** sway's `seat0` had
  capability 0, the window was never active, and AccessKit tells a client an unfocused window
  has no focused object: the field had `focusable` and never `focused`. A virtual keyboard
  fixes it, and `wtype -s <ms>` holds one while it waits. One wait is at most 71 minutes: wtype
  sleeps in 32-bit microseconds, and `-s 86400000` wrapped to eight minutes and took the focus
  with it mid-run. `session.sh` gives it a day of 66-minute waits.
- **AT-SPI cannot set a field's text through AccessKit.** The adapter has no EditableText, so
  a `SetValue` handler written first could not be reached and was taken out again; the caret
  and the selection can be set, and are.
- **`Atspi.Accessible.get_text` shadows `Atspi.Text.get_text`** in pygobject: call the
  interface's methods on its class (`Atspi.Text.get_text(obj, 0, n)`).
- **A click on an Outline row hands the keyboard to the editor**, as Obsidian's does; to walk
  a `DockTree` pane with the arrows from a script, click its empty space.
- **The Search pane keeps its last query** across a restart, so a second typed query is
  appended to the first unless the field is cleared (Mod+A).

### Some HTML in notes: samp, tt, var, the code size and var() colours, 2026-12-24

Three of the gaps the section above left: `<samp>`, `<tt>` and `<var>` passed through as plain
text, `<kbd>` and an HTML `<code>` were drawn at the text's size, and a `var(--…)` colour in a
`style` was dropped, because `css_color` refused any `var(` and resolved against an empty table.
Probed first, see [[Specification#The 2026-12-24 pass: the monospace tags, the code size and var() colours]].

**The probe.** Most of it was on record already: the 2026-11-15 run's JSON has every computed
style of the five tags, and two of the Specification's rows had read it wrong. `<var>` is
italic there, not unstyled, and the reading view's `<code>` has a border of width 0, not
`1px`; both rows are corrected. What was not recorded, `tools/obsidian-probe/html-samp-var.mjs`
asked Obsidian 1.15.1 by `getComputedStyle` in a private headless sway (its own
`XDG_RUNTIME_DIR`, `USER_DATA_DIR` and `TMPDIR` under one folder in `/run/user`,
`CDP_PORT=9417`, `DISPLAY` unset): the code size is `.875em` and so relative (20.468 px in an H2,
11.667 px in a `<sup>`); `<samp>` is the generic `monospace` at the parent's size; Live
Preview's widget `<code>` is that too, at any size; and a `var()` colour takes its fallback,
is case-sensitive in its name, works inside `rgba()`, and moves with a theme switch while the
note stays open. `<font color="var(…)">` is HTML's legacy colour and comes out a garbled purple.

**What was built.**
- `reading::model`: `<samp>` and `<tt>` set a new `mono` flag, `<var>` sets `italic`, and
  `<code>` sets `html_code` beside `code`. `InlineStyle::script()` sets `<kbd>` and
  `html_code` at seven eighths of the size around them, compounding with `<sup>`, `<sub>`,
  `<small>` and `<big>`, so they go through the same placeholders and overlay as a
  superscript; Markdown's backticks do not. `InlineStyle::monospace()` is the one test of the
  family. `html_inline_widget` turns an HTML `<code>` into `mono` for Live Preview, which is
  what Obsidian draws there.
- The colour of a run is a `CssColor`: a literal, or the declaration's value, interned so the
  style stays `Copy`, for anything naming a custom property. `CssColor::resolve` reads it
  against a table when the run is painted. A value keeps its case for this (`--Mine` is not
  `--mine`); `<font color>` takes literals only.
- Theme plumbing: `Theme::vars` is the mode's whole winning custom-property table, Obsidian's
  defaults with the theme, the snippets and the accent over them, built once with the tokens
  (`themed`). The reading view's `highlight` and Live Preview's `style_html_run` resolve
  against it, so a reload of the theme or a light/dark switch repaints the colour without a
  reparse. The resolver's colour functions now spread a `var()` that stands for several
  channels (`rgba(var(--mono-rgb-100), 0.5)`), which a theme's own sheet relies on too.
- Live Preview needed three small pass-throughs in `editor.rs`: the palette carries the
  table, a `mono` run takes the monospace family, and the placeholder of a scripted run is
  measured in it.

**Checked.** `cargo test --workspace`, with model tests for each tag (`samp`, `tt`, `var`, a
style over them), the code size over 16 px, 15 px and inside a `<sup>`, Live Preview's
`<code>`, and a `var()` colour in both base themes, a snippet's mixed-case property, a
fallback, a missing one, `rgba(var(…))` and `<font color>`; and a value-grammar test for the
spread channels. Then a debug build in a private headless sway over the control socket, with
grim, on a scratch vault with a snippet: in both views `<samp>` and `<tt>` monospace (in an H2
and inside `<b>` too), `<var>` italic and its `style` upright, `<kbd>` and the reading view's
`<code>` smaller in their box, Live Preview's `<code>` plain monospace, and the `var()`
colours (accent, fallback, the snippet's property, a background) moving to the light values
on `theme:toggle-light-dark` with the note open.

**Traps.** The session scratchpad is shared by every agent of the session, and a log named
`clippy.log` in its root is anyone's; keep a run's files in a folder of its own. At a
heading's size DejaVu Sans Mono Bold and Inter Bold are hard to tell apart on `hs`: a longer
run (`hshshs`) beside the same letters in the text font settles it. And a fresh Obsidian data
folder can update itself mid-probe; this run read 1.15.1 from the window title at its start
and never relaunched, but the next one should put `"updateDisabled": true` in that folder's
`obsidian.json` first.

**Left.** `<samp>` and `<tt>` take the vault's monospace font, where Obsidian's is the
platform's generic `monospace` even with a code font set. The box of `<kbd>` and `<code>` has
no padding or radius (an older gap) and Markdown's inline code is still the text's size,
though Obsidian sets it at 14 px too. `defaults.rs` holds only the registry's closure, so
`var(--mono-rgb-100)` and other Obsidian properties outside it resolve only when a theme
declares them. `<font color>` with a value that is not a colour is ignored rather than read
as HTML's legacy colour. Export to PDF draws `<samp>` and `<tt>` in the text font.

### Window zoom with a popout open, 2026-12-12

GitHub issue #73: Zoom in scaled the vault window and left an open popout at its old scale. A
probe first (`tools/obsidian-probe/popout-zoom.mjs`, Obsidian 1.15.1 in a private headless sway,
[[Specification#Window zoom with popouts open]]) showed that this half is Obsidian's behavior,
not a bug: every window has a zoom level of its own, and the three commands move the vault
window's from wherever they run, never a popout's. What Scoria lacked was the rest:

- **A popout opens at the vault window's level of the moment** and keeps it. `show_popout` hands
  `zoom_level` to `PopoutWindow::open`, which sets it before the first frame; that covers a new
  popout, the ones a launch restores and the ones a reload reopens (Obsidian's all came back at
  the vault window's level, whatever their node recorded).
- **The zoom keys are the View menu's, and the menu zooms the window it is used in.**
  `secondary-=` / `secondary-shift-=` / `secondary--` / `secondary-0` are bound to
  `window_zoom::{ZoomIn, ZoomOut, ActualSize}` instead of the commands: in the vault window they
  go through `zoom_main` as before (kept in `window/<vault id>.json`), in a popout they step that
  popout alone. Obsidian's menu items were clicked from the main process with the popout handed
  in as the focused window; a real key press in a popout could not be seen in the headless
  compositor.
- **A popout's node records its own `zoom`**, rewritten with the bounds on each frame, and its
  width and height stay the desktop's pixels: `render_popout` multiplies the zoomed viewport back
  by the factor, and the margin the surface is opened and resized with is the zoomed one.

`zoom_main(level, cx)` keeps its name and signature.

**Checked in the app**, a debug build on a copy of `docs/scoria-demo` in a private headless sway
(scale 1), driven over the control socket, scales read with `window`: the commands from the vault
window and from the popout moved the vault window 1 → 1.0954 → 1.2 → 1.0954 → 1 and left the
popout at 1; `ctrl-=` / `ctrl--` / `ctrl-0` sent to the popout stepped it alone (1.0954, 1.2,
1.0954, 1) and sent to the vault window stepped it alone and wrote `{"zoom":0.5}`; a popout moved
out with the vault window at 1.2 opened at 1.2 and stayed there when the vault window went to
1.3145; quit wrote that popout's node with `"zoom": 1.5` after its own `ctrl-=`, and the relaunch
brought it back at the vault window's 1.0954. Not checked: a floating (untiled) desktop, where
the recorded size is what decides the popout's size, and a display scale other than 1.

### The caret's blink, 2026-12-11

GitHub issue #62: the caret never blinked. It does now, on CodeMirror's 1200 ms cycle, as
[[Specification#The caret's blink, from CodeMirror's documentation]] records.

- **The clock is `scoria_text::blink`**, no gpui and no clock of its own: `Blink::frame(key,
  live, now)` says whether the caret is drawn this frame, and `next_toggle(now)` when that next
  changes. The *key* is a hash of everything a caret change touches; the editor's
  (`Editor::caret_key`) is every selection, the text's length and undo depth, the composition,
  Vim's block and the open field's caret, so no edit path had to be taught to restart the blink:
  a new key at the next frame does it. A click restarts it explicitly, since a click can land
  the caret where it already was. Tested there, with the time passed in.
- **The timer is `crate::caret::CaretBlink`**, one per field: the editor (whose field carets,
  the inline title, properties and table cells, share it through `Renderer::with_caret_shown`),
  `TextInput`, and the three `inline_field` hosts (Files and Bookmarks renames, the view-header
  title). It is asked at prepaint; a new run of blinking starts a task that sleeps to the next
  toggle and notifies the view. It runs only while the caret is live, which is focused *and*
  `window.is_window_active()`, so a focus or activation change drops it (gpui refreshes the window
  for both). A view that stops being drawn while it still holds focus (a tab sent to the
  background) stops its own timer: a wake that finds no frame came of its last notify ends the
  task, and the next frame that draws the caret starts another.
- **The cost is one window frame per half cycle while a caret blinks**, and nothing otherwise:
  gpui redraws the whole window for a notify, as it does for a hover. In a headless sway
  (pixman, software Vulkan) the Wayland log showed two presents a second with the editor
  focused and none with the focus on the workspace.
- **Screenshots.** The socket's idle notion is frames plus `is_parsing`, and the blink is
  neither, so `wait_idle` answers as before (two frames in under 0.13 s in the off half). But a
  screenshot can land in the off half, so `tools/readme-recording/record.sh` and the app
  `scoria-mcp` launches set `SCORIA_CARET_BLINK=0`, a solid caret; a socket driven by hand
  blinks unless it sets the same. In a headless sway set up as the recordings' is
  (`WLR_LIBINPUT_NO_DEVICES=1`) `window.active` read false: the seat has no keyboard, and gpui
  counts a window active only while it holds the keyboard focus. Giving the seat a keyboard (`wtype -s 120000 -k F24 &`)
  and `swaymsg '[app_id="scoria"] focus'` makes `window.active` true; that is how the blink was
  checked: twelve `grim` shots 0.2 s apart after a typed letter read the caret column on, on,
  on, off, off, off, on, on, off, on, on, off against their times, and Vim's block and the
  palette's input showed on at 0.15 s and gone at 0.85 s.
- **`--stress`** edits every 8 ms, so the caret is shown throughout; only the settle wait at
  the end adds a few blink frames to the editor's frame samples.

### Open linked view, 2026-11-22

The view header's More options and the tab's menu carry "Open linked view" in Obsidian, and the
differences page said Scoria had no linked panes. The local graph's work had given every tab a link
id ([[#Local graph pane, 2026-11-22]]); this builds the other views of the submenu on it. Probed
first, see [[Specification#Observed Open linked view, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/open-linked-view.mjs`, eight steps and a relaunch over CDP in
a private headless sway (`USER_DATA_DIR` and `XDG_RUNTIME_DIR` under `/run/user/1000/olv`,
`CDP_PORT=9492`, `--ozone-platform=x11` on that sway's XWayland, `LD_LIBRARY_PATH` unset, sway's
store binary run directly). It corrected the brief twice. The submenu has **five** rows on a note —
Open local graph, Open backlinks, Open outgoing links, **Open file properties**, Open outline — and
Open backlinks alone on a canvas, a PDF, an image and a base, on the view header and the tab menu
alike. And the commands are **not** the rows: `backlink:open-backlinks`,
`outgoing-links:open-for-current` and `outline:open-for-current` open the view **unlinked** in a new
group to the right, and `properties:open-local` is the dock's leaf. What else it found: Backlinks,
Outgoing links and File properties split **below** the note, Outline and the local graph to its
right; every run a new group; a linked leaf follows its note's leaf over every file kind and, with
that leaf closed, loses its `group`, takes its plain title and follows the active file (dropping
`file` over an empty tab); the linked Backlinks leaf keeps collapse, context, sort, search and folds
of its own, away from the dock's, and takes them along; a row clicked in a view opens in the note's
leaf.

**What was built.**
- `file_menu`: `Section::View`, `linked_view_row` and `Pick::LinkedView(LinkedRow)` — the row after
  Copy path in the view menu and so in the active tab's menu, its submenu by file kind.
- `workspace/linked_view.rs`: a view tab is a tab with no file whose leaf is `backlink`,
  `outgoing-link`, `file-properties` or `outline`. Its leaf's whole `state` object is held as the
  tab's `DocBacklinks` options (`DocBacklinks::for_view`), so the Backlinks view runs on the
  Backlinks-in-document block's own handlers (`SectionsOwner::Doc` of its group, the group's filter
  field) and the leaf is written back key for key, unknown keys kept. A row (`open_linked_row`)
  links the active tab and splits beside it; the commands make the view unlinked to the right.
  `sync_linked_views`, every frame and before the layout is written, sets each view's file, link,
  title and leaf, asks for its file's unlinked mentions on the background executor, and keeps a
  Backlinks or Outline view's search text in its group's field. The Outgoing links view draws the
  dock's sections over `SectionsOwner::Outgoing` (the leaf's `linksCollapsed`, `unlinkedCollapsed`);
  the Outline view the dock's rows with folds of its own; the File properties view the dock pane's
  rows (`properties_element`, split out of the dock's render) through a small entity, editable
  through the editor of the group showing the note, whose buffer is written at once when that group
  is not the active one.
- One follow path for every follower: `link_sources` (a link's file is its first tab that is not a
  local graph or a view and shows a file, the one file [[#Link with tab, 2026-11-22]] keeps its
  note tabs on), `follower_follow` (what an unlinked one follows) and `follower_target` (where a
  click in one opens). The local graph's sync and node clicks now go through them, so a view in the
  same link is never taken for the note. A row clicked in a Backlinks or Outgoing links view, or an
  Outline heading, makes the note's tab active first; the open then marks that tab moved, so
  `sync_linked_tabs` carries it to the link's other note tabs.
- **Beside Link with tab.** A view never leads: the probe saw one made active stay on its file and
  its clicks open in the note's leaf, so it is no member `linked_tabs::followers` moves (its
  `linked_file` is none, having no path) and it follows only through `sync_linked_views`, after
  `sync_linked_tabs` has settled the note tabs. A view's tab menu offers **Unlink tab** (its
  `Target::Tab` is `linked`), after which it follows the active file, and Link with tab... on an
  unlinked view joins it to the target's link. A link left with a view alone is dissolved by
  `lone_links`, as closing its note does in Obsidian.
- While a follower is the active tab, the dock's Outline and File properties leaves keep the file
  they had, as Obsidian's did.
- The state dump carries `linked_views` (leaf id, group, link, type, file, title, the leaf's state,
  and what it lists).

**Driven.** The release build in the same private sway over the control socket, with grim, on the
probe's notes. A right click on Alpha's tab, a hover on Open linked view and a click on Open
backlinks put `Backlinks for Alpha` below the note, linked; its four buttons, File name (Z to A),
`Gam` typed in its filter and its two sections folded wrote the probe's values into its leaf, the
dock's untouched. A click on its Gamma row opened Gamma in the note's tab, and the view followed
to Gamma keeping all of it. The other four rows from the tab menu nested their groups as
Obsidian's did (the Outline wrapping the note's group in a vertical split); Alpha opened in the
note's tab moved all five; an Outline click on Two put the note's caret on line 10, as Obsidian's;
`backlink:open-backlinks` made an unlinked `Backlinks` to the right that followed Delta. Closing
the note's tab unlinked every view, which then followed Delta and Epsilon. On a canvas the views
read "No headings found.", "No properties found." and "No backlinks found.", and the submenu held
Open backlinks alone. The vault Obsidian left after its relaunch (five views linked to Alpha)
opened linked, and quitting untouched left `workspace.json` byte for byte as Obsidian wrote it; a
value typed in the linked File properties was on disk at once, that line alone changed. Rebased
onto Link with tab and driven again: the note's tab and both views drew the link icon, Beta opened
in the note moved both views, the Backlinks view's tab menu read Close, Pin, Unlink tab, Move to
new window, Split right, Split down as Obsidian's does, and its Unlink tab left it following the
active file (Delta in a new tab) while the Outline stayed on its note, Gamma; on quit the note and
the Outline carried the `group`, the unlinked Backlinks none.

**What differs, on purpose.** A note's view header has no More options in Scoria, so the submenu
is reached from the tab's menu (and from a base's More options). A view's header draws the graph
button rather than Bookmark and More options, and its title is the leaf's from the start where
Obsidian's header read the plain name until the first change of file. The quirk the Link with tab
probe recorded, a linked Backlinks leaf passing an unlinked tab's active file on to its note, is
not built. The rows are offered whether or not their core plugin is on. A view's Outline marks no
current heading and `followCursor` is kept but does nothing. The keyboard stays where it was after
a row, where Obsidian's left it nowhere (File properties takes it in both).

**Traps.** A fresh data directory updated itself from 1.15.0 to 1.15.1 on its first relaunch; the
probe was run again whole and `document.title` is read every run. `app.workspace.iterateAllLeaves`
missed the leaf a submenu row had just made; the probe walks the split tree itself. The menu's rows
are nested below `.menu`, not its direct children, and a submenu row must be reached by moving the
pointer straight across from its parent. In Scoria the dock writer used to drop the dock Outline's
`file` (and move a key) whenever a non-file tab was active — a view made that common, so it is
kept now. A linked File properties edit in a group that is not the active one was never saved
until it wrote its editor itself.

### Link with tab, 2026-11-22

The local graph's record left two gaps: the tab menus had no Link with tab or Unlink tab, and
links were one-way, the local graph following its note while two note tabs in one link stayed
where they were. The 2026-11-09 tab-menu probe had clicked "Link with tab..." and found no
trace of it. Probed first, see [[Specification#Observed Link with tab, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/link-with-tab.mjs`, twelve steps and a relaunch over CDP
with real mouse events, in a private headless sway (`USER_DATA_DIR`, `CDP_PORT=9491`,
`--ozone-platform=x11`), after a hand-driven pass through the same build to find the mode. Why
the earlier probe saw nothing: the row starts a mode that draws nothing until the pointer
moves; then the group under it gets the drop overlay a dragged tab shows, below its strip, and
a press of any button there links. The source joins the target's `group`, or both take a new
id; linking opens nothing; from then on whichever linked tab opens a file, the others open it
too, on their own histories and in their own modes. What surprised: Escape does not end the
mode (a press on the source or outside the groups does); Pin on a linked tab pins the whole
link; an empty tab in a link does not follow; the Files, Search and Tags panes are not targets
while Bookmarks, Backlinks, Outgoing links, All properties and Outline are; after a relaunch a
linked pair saved on two files settles on the later one in the layout, whichever was active;
and the tab header's icon (`mod-linked`, `lucide-link` in the accent) turns into `unlink` under
the pointer and tints every leaf of the link. The first run was on 1.15.0 until its relaunch
updated the data folder, so it ran again whole on 1.15.1; a third run settled two rows the
second had left unsure (the header icon's click, which unlinks and closes nothing, and the
scroll).

**What was built.**
- `workspace/linked_tabs.rs`, on the link id the local graph gave every tab (`Tab::link`, the
  leaf's `group`), no second mechanism. The pure rules, each with a test: `joined_link` (the
  target's id or a new one), `lone_links` (a link with one tab is dissolved), `followers` (who
  follows a tab that moved: every other member showing a file, not one already on it, never an
  empty tab) and `settled_leader` (a restored link's last member showing a file wins).
- **Following.** `open_file` and back/forward mark the active tab as moved
  (`linked_tab_moved`); `sync_linked_tabs`, run each frame before the local graphs sync and
  before the layout is written, dissolves lone links, settles a restored layout's links once
  (`apply_layout` asks for it) and brings the moved tab's link to its file. `follow_in` opens
  the file in a follower: the live tab directly, a tab not on screen in its slot, a tab on
  screen in another group by making that group live for the open and the active one live
  again. A follower pushes the file onto its own history, keeps its mode, and follows even when
  pinned; the keyboard stays put. The global graph, an empty tab and a local graph do not
  follow this way (the local graph keeps its own sync).
- **The menus.** `file_menu::Target::Tab` carries `linked`; `tab_items` puts **Link with
  tab...** or **Unlink tab** (`link`, `pane`) after Pin on every tab's menu, the inactive
  tab's short one and a local graph's included (`Pick::LinkWithTab`, `Pick::UnlinkTab`). The
  menu tests now expect the row.
- **The pick.** `start_link_pick` holds the source; while it lasts each group records its box
  and a deferred layer over the window takes every move and press (`render_link_pick`, in the
  vault window and each popout). The group under the pointer is washed below its strip in the
  accent at half strength, rounded 8 px (`render_link_marks`); a press of any button on a group
  makes it active and links the source with the tab it shows; a press on the source or outside
  the groups ends the mode with nothing linked.
- **Unlink and Pin.** `unlink_tab` takes one tab out; the next sync dissolves a link left with
  one. Pin and Unpin, from the menu, the command or the header's pin, give the pin to every tab
  of the link (`pin_link_of`).
- **The header.** A linked tab draws `link` (14 px, `--text-accent`, an 18 px box rounded 8 px)
  between its title and its close button; under the pointer it becomes `unlink` on a tenth of
  the accent and every group showing a tab of that link is washed in a quarter of it; a click
  unlinks the tab. Lucide's `unlink` joins the bundled icons.
- **The link core**, changed in three places only: `sync_local_graph_tabs` now takes its
  source file from the first tab of the link that shows one (an empty tab used to blank the
  graph when it came first); `Workspace` gained one field, `linking`; and `render`,
  `save_layout`, `open_file`, `navigate_history`, `apply_layout`, `render_group`, the tab strip
  and the two window roots each gained one call into `linked_tabs`. `Tab`, `tab_from_leaf`,
  `leaf_json`, `set_group` and `graph:open-local` are unchanged.
- The state dump: every tab's `link` under `groups.items[].tabs` and `tabs.items`, and
  `linking` (the pick's source, the hovered group, the hovered icon).

**Driven.** The release build in the private sway over the control socket, with grim, on the
probe's notes. Alpha's menu read Pin, Link with tab..., Backlinks in document; the row clicked,
a move over Gamma's group washed it in the accent below its strip, Escape left the mode on, and
a click on Gamma linked the two (both headers drew the link, a new id, neither file moved,
Gamma's group active). A real click on Gamma's `[[Beta]]` took Alpha's tab to Beta, and a click
on Alpha's `[[Delta]]` took Gamma's; Gamma in Reading view stayed in it while Alpha opened the
canvas and Alpha.md, and `app:go-back` moved both. Beta, an inactive tab, joined from its short
menu by a click on Gamma's tab strip, and the next open moved all three, Beta's hidden tab
included. Pin on Gamma pinned all three, `workspace:toggle-pin` unpinned all three. Hovering
Alpha's link icon showed `unlink` and tinted both groups; its click unlinked Alpha alone, and
Unlink tab on Beta then left Gamma alone, which lost its link. A press on the ribbon and one on
the source ended the mode with nothing linked; a right click on Gamma linked. `graph:open-local`
from the linked Alpha put the graph in the same link (three members), and Gamma opened in the
right-hand note moved the note and the graph; closing that note kept the other pair, unlinking
the note dissolved the graph's link (`Local graph`, following the active file), and Link with
tab... on the graph's own tab, then a click on Beta's note, linked it and it read `Graph of
Beta` at once. On quit the three leaves carried the id after `state`, in Obsidian's key order.
A layout edited by hand to a link on Alpha and Delta (Delta later, an unknown key on its leaf)
opened with both on Delta and the graph on Delta, and the key survived the quit. The vault
Obsidian left after the probe (a linked pair on Gamma) opened linked, and quitting wrote its
linked leaves back byte for byte; the one line that changed was the collapsed right dock's
Outline leaf, which Obsidian had left on Alpha and Scoria wrote on the active file, as it
already did before this work.

**What differs, on purpose.** Only the main area's tabs can be linked: the docks' panes are not
tabs in Scoria, so they are not targets, have no tab menu row, and a linked Backlinks or Outline
leaf in a `workspace.json` is not followed (its `group` is kept). Scroll does not follow:
Obsidian scrolls two linked tabs on one note together, and an open at a line moves both. A click
on a target's tab strip links the tab it shows without also bringing the clicked tab forward,
and a right click that links opens no menu after. No command carries the rows, in Scoria as
in Obsidian. Popouts were not driven: the pick's layer is drawn in each window over that
window's groups, untried there.

**Traps.**
- An inline `PRE` of host-side clicks given to two probe calls in one shell helper ran twice:
  the second click landed on the close button that had slid under the vanished link icon and
  closed a tab, which first looked like Obsidian's icon closing tabs. One action, one call.
- The linked Backlinks pane twice took the active file of an unlinked tab and passed it on to
  its note when that note moved in the background; a hand check with the note active did not.
  Recorded as observed, not built.
- A fresh data folder updates itself at its first relaunch (1.15.0 to 1.15.1): read
  `document.title` every run.

### Local graph pane, 2026-11-22

The differences page's row "The local graph as a side pane" said the graph, global or local, was
a view of the main area, and the 2026-10-30 entry had left the local graph's Depth and direction
options to the session because Scoria wrote no `localgraph` leaf. The brief was a sidebar pane
that follows the active note. Probed first, see
[[Specification#Observed local graph pane, Obsidian 1.15.1]]. A first build made the command open
the sidebar pane, since Scoria had no linked tabs; the choice was then to match Obsidian, and the
second build below gave Scoria the links.

**The probe.** `tools/obsidian-probe/local-graph-pane.mjs`, nine steps and a relaunch over CDP in a
private headless sway (`USER_DATA_DIR`, `CDP_PORT=9481`, `--ozone-platform=x11` under that sway's
XWayland, `XDG_RUNTIME_DIR` pointed at a folder of its own so the sockets could not meet another
agent's). It contradicted the brief at once: `graph:open-local` does **not** open a sidebar leaf. It
splits the main area with a new tab group holding a `localgraph` leaf **linked** (a shared `group`
id) to the note's leaf, a new group on every run, and that leaf follows its note's leaf rather than
the active file. The sidebar pane exists only as what that tab becomes when dragged into the dock,
which the probe then did with a real HTML5 drag: unlinked, titled `Local graph`, sixth after
Outline, following the active file (a note, a canvas, an image; with none the leaf's `file` key goes
and the graph is blank), its options edited in place in the leaf and back after a relaunch,
`graph.json` untouched. A node's click opened the note in the main area's active tab, Ctrl+click in
a new tab; `Ctrl+G` put the global graph in the main area's active tab and the pane went blank.

**What was built.**
- `scoria_formats::local_graph`: the leaf's `options` block in Obsidian's 23 keys and order,
  `LocalGraphOptions` (a `GraphConfig` and the four `local*` options) read from it, and `write_into`,
  which rewrites only a key whose value changed (numbers compared at the `f32` the view keeps, so
  `0.518713248970312` stays those digits), puts a missing key after the one Obsidian writes before
  it, and leaves unknown keys alone; `write_state` (`file` dropped with no file) and `new_leaf`.
  Seven tests, one of them the probe's edited block written back unchanged.
- **Linked tabs** (`workspace/local_graph_tab.rs`): `Tab::link`, the leaf's `group`, read from and
  written to every leaf (after its other keys, gone when unlinked), kept by a tab that moves on to
  another file or to another group. Nothing but the local graph acts on a link yet; "Link with tab"
  and "Open linked view" can be built on it.
- **The local graph tab.** Like a release-notes tab, a tab with no file whose leaf is a
  `localgraph` leaf; `tab_from_leaf` now takes such a leaf before its `file`, which it used to
  restore as that file's tab. `graph:open-local` gives the active tab a link id if it has none and
  splits the main area with a new group right of it holding a local graph in that link, active, the
  keyboard left where it was; each run another group. Every frame (and before the layout is
  written) `sync_local_graph_tabs` centres each one on the file of the other tab in its link, or,
  with no such tab left, unlinks it and has it follow the active file; it titles it `Graph of
  <name>` or `Local graph`, makes its `GraphView` the first time (one per leaf id) and writes the
  file and the view's options into the leaf. A node's click opens the note in the linked tab (else
  the last group whose tab is not a local graph), never over the graph; Mod+click opens a new tab in
  the graph's own group.
- `GraphView::new_pane`: the local graph's view, `pane: true`, always local and centred on the file
  it is given, blank with none, its settings set from the leaf (`set_pane_options`) and read back
  (`pane_options`), never loaded from or written to `graph.json`; no Local/Global chip and no node
  count over its panel. It opens at scale 1 but zooms out until a graph wider than the view fits. A
  node clicked with Mod raises `GraphEvent::OpenInNewTab`.
- `workspace/local_graph_pane.rs`: the right dock's `localgraph` leaf, restored from `workspace.json`
  only (Obsidian gets one by dragging the tab there, which Scoria cannot): `RightTab::LocalGraph`
  last in the dock (`git-fork`, "Local graph"); it follows the active file, keeps its file while a
  local graph's tab is the active one, and goes blank under the global graph; its leaf is rewritten
  in place with every other key kept; the tab's menu closes it.
- The state dump carries `local_graph` (the dock pane) and `local_graph_tabs` (each tab's leaf id,
  group, link, file, title and node count), each with every node's drawn position under
  `positions`, for a driver.

**Driven.** The release build in a private headless sway (gles2, `XDG_RUNTIME_DIR` of its own) over
the control socket, on the probe's notes. The first build's dock pane: Filters expanded, Neighbor
links and Incoming links clicked and the Depth thumb dragged to 3 gave the five notes, as Obsidian's
did; a node click and a Ctrl+click opened the note in the active tab and in a new one; `graph:open`
blanked it; on quit the leaf was the probe's sidebar leaf byte for byte with those options, and two
unknown keys added by hand survived a relaunch. The second build: `graph:open-local` on Alpha split
the main area with `Graph of Alpha` (3 nodes) active, the keyboard still in the editor's context;
run again from the note it put a second group directly right of the note, the first one pushed
along, as Obsidian's did; Beta opened in the note's tab moved both to `Graph of Beta` (4 nodes),
and Delta in a new tab of that group left them there. A click on Gamma's node in a graph opened
Gamma in the note's tab and made it active; a Ctrl+click on Beta's opened Beta in a new tab in the
graph's own group. On quit both graphs' leaves and the note's carried the same `group`, the leaves
in Obsidian's key order (`id`, `type`, `state`, `group`); a relaunch restored them linked. Closing
the note's tab unlinked both (`Local graph`, no `group`) and they followed the active file, Delta
then Epsilon. Finally the vault Obsidian itself left after the probe (a linked graph beside Alpha,
the sidebar pane at Depth 3) opened with the linked tab `Graph of Alpha` and the pane, and quitting
wrote nothing: `workspace.json` stayed byte for byte as Obsidian wrote it.

**What differs, on purpose.** ~~The tab's menu has no Link with tab or Unlink tab~~ (closed in
[[#Link with tab, 2026-11-22]]), the note's More options no Open linked view, and the dock pane's
tab menu is Close alone; a tab cannot be dragged into the dock, so the dock pane comes only from a
file that has one. ~~Linked tabs follow only in one direction, the local graph after its note: two
note tabs sharing a link (which Obsidian keeps on the same file) are each left where they are.~~
(closed there too: linked note tabs follow each other, the graph still follows its note). The tab's header title is `Graph of <name>` from the
start, where Obsidian's read `Local graph` until its first change of file. Scoria's local graph has
no canvas node for a canvas's cards (Obsidian's graph of Alpha also showed `Board.canvas`).

**Traps.** A fresh `USER_DATA_DIR` updated itself to 1.15.1 at its first relaunch, so the first run
was 1.15.0 before it and 1.15.1 after; the probe was run again whole. A node's position read before
a click goes stale while the simulation is still moving: on 1.15.1 the probe's plain click and the
first plain click here both missed for that reason, and reading the position right before clicking
fixed it. The control socket's coordinates are window-local while grim's are the output's: under a
sway title bar they differ by its height (25 px here).

| Editing a note in its canvas card | done 2026-12-24: *Edit* and a double click on a Markdown file card open the note, or the card's heading section or block, in an editor in the card; the note is written under the byte rules and the `.canvas` is not touched; the link card's *Reload page* is taken out of the list, see [[#Editing a note in its canvas card, and Reload page, 2026-12-24]] and [[Specification#Observed editing a note in its canvas card, Obsidian 1.15.1]] |

### A full path in the template file pickers, 2026-11-22

The Note composer's row of the differences page: a full path typed with its `.md` matched
nothing in Scoria's template picker, and the 2026-11-16 record said Obsidian picks that file.
Probed first, see [[Specification#Observed a full path typed into the file pickers, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/composer-picker-path.mjs`, Obsidian 1.15.0 in a private
headless sway (its own `XDG_RUNTIME_DIR` under `/run/user/1000`, a dead session bus,
`USER_DATA_DIR` there, `CDP_PORT=9483`, `OBSIDIAN_ARGS=--ozone-platform=x11`), five steps in one
pass: Merge file's modal, the quick switcher and the three template pickers, nine queries each.
What surprised: the three do not share a matcher. Only the template pickers take a `.md` — they
match the whole path, extension and all, and light what of it the row shows (`Note.md` lights
`Note` alone in `Folder Note md`); Merge file's modal says "No files found." to any `.md`, as
Scoria's already did; and the quick switcher lists no file for it either but opens the file
through its "Enter to create" row. That Enter also made a stray `Folder/Note.m.md` in the probe's
vault, which the later steps then listed — and which showed where a highlight stops.

**What was built.**
- `scoria_search::fuzzy_match_path(query, path, label)`: the fuzzy match against the path, its
  ranges clipped to the label, a prefix of the path; a label that is not one is matched alone.
  Unit tests in `scoria-search` hold the probe's first rows and highlights.
- The template pickers' `filter_choices` (`settings.rs`) matches through it; the rows, the order
  with no query and what a pick writes are unchanged. Merge file and the quick switcher are
  untouched.

**Driven.** The debug build in the same private sway over the control socket, with grim, on a
scratch copy of the probe's vault: Note composer's picker with `folder/note.md` listed
`Folder/Note`, `Other/Folder/Note`, `Folder/Sub/Note`, `Folder/Notebook` with Obsidian's
highlights, and Enter wrote `"template": "Folder/Note.md"`; `Note.md` put `Note` first, lit
`Note` in `Folder Note md`, and wrote `Note.md`; Merge file with `Folder/Note.md` answered "No
files found." and Enter did nothing.

**Left.** `older/Note.md` puts `Other/Folder/Note` first in Scoria (`O` + `lder` scores the
path's start) where Obsidian puts `Folder/Note`: the fuzzy scorer's, not the `.md`'s, and the
same without it. Scoria's quick switcher still lists `Folder/Note` for `Folder/Note.md` (a path
match at a penalty) where Obsidian lists only its create row; both open the same file.

### Add alias in reading view, 2026-11-22

`markdown:add-alias` was left out of reading view: the palette did not offer it, because there
Obsidian types into the reading view's own properties block and Scoria's was read-only. Probed
first, see [[Specification#Observed Add alias in reading view, Obsidian 1.15.0 (installer build 1.13.7)]].

**The probe.** `tools/obsidian-probe/add-alias-reading.mjs`, Obsidian 1.15.0 in a private
headless sway (its own `XDG_RUNTIME_DIR`, `DISPLAY` unset) with `USER_DATA_DIR` and
`CDP_PORT=9484`, seventeen steps in one run. What it settled: the command is offered in
reading view whatever the note holds; where the field goes follows `propertiesInDocument`, not
what reading view draws — the reading view's own block under `"visible"`, the File properties
pane under `"hidden"` and under `"source"` (where reading view still draws the table); with
the field in the block the pane is left alone, open or closed, and a folded block unfolds; the
key is written at once, nothing while typing, the alias on Enter or on a click away, at once;
an empty Enter writes nothing and keeps the input; the first Escape leaves the field and the
second leaves the keyboard in reading view, where from the pane it returns to the note. The
bytes are Live Preview's in every case.

**What was built.**
- The editor's `property_in_pane` flag became `PropertySurface` (`Note`, `Pane`, `Reading`): the
  surface that owns the open field. The field, its keys, its input handler and its writer stay
  the editor's, so there is still one property editor; the reading view's block is a third
  place to draw it. `Editor::add_alias_on(surface)` is the pane's old `add_alias_in_pane` with
  the surface named, and the pane's keep-field-open, leave and Escape methods take a surface.
- `PropertiesHost` gains `edits_rows`. Live Preview and the pane set it; the reading view's host
  (`Editor::reading_properties_host`, present only while the reading view owns a field) does
  not, so the renderer draws the field and the selected pill among rows that stay read-only — no
  value opens, no type menu, no `×`, no Add property — and a pill's remove control keeps going
  through the reading view's own handler.
- `ReadingView::edit_alias_with` takes the editor, unfolds the block, takes the keyboard and
  subscribes to the editor (a redraw per keystroke) and to its own focus going out (which writes
  the field). While a field is open the view wears `PropertyPane` instead of `ReadingView`, so
  the pane's key bindings and `pane_field_keys` hand the keys to the editor, registers the
  editor's input handler against its own handle, measures the properties block again each frame
  (the list cannot see the field grow), and writes the field on a press anywhere but the field.
  Escape abandons the field; a second does nothing.
- `markdown:add-alias` leaves `EDITOR_ONLY` for a rule of its own in `can_run`: an editing
  mode, or reading view over a Markdown note the editor holds, with the keys in the note.
- An edit the editor makes in reading view (the block's field or the pane) is written at once
  rather than on the two-second autosave, as Obsidian wrote it; a pill removed while the field
  is open writes the field first; and `Editor::set_text` drops any open properties field, which
  would otherwise have been committed into the next note.
- The state dump's `reading_property_field`, and the focus name `reading-field`, which takes the
  socket's `type` while reading view is painted.

**Driven.** A debug build in a private headless sway over the control socket, with grim: the
palette offering "Add alias" in reading view over both seeds; under `"visible"` the field in the
block over no frontmatter, a list and other keys (focus `reading-field`, the pane untouched),
`N` as a real keystroke and `ewAlias` through `type`, nothing on disk until Enter, then the
probe's bytes, Escape and Escape leaving the keyboard in reading view; the same with the pane
open (it stayed on its tab, empty of a field); `Blurred` left by a click in the body (written);
an empty Enter (nothing) and a click away with nothing typed (the bare key kept); the block
folded by a click on its heading and unfolded by the command; and under `"hidden"` and
`"source"` the field in the pane, the second Escape back in reading view. Every file matched the
probe's bytes, and a note the runs never touched stayed byte-identical.

**Traps.**
- `propertiesInDocument: "source"` is not "the table is not drawn": reading view draws it, and
  the command still goes to the pane. The choice reads the setting, never the screen.
- The reading view is a `list`, which caches each item's height: a field that grows as it is
  typed into is clipped unless its block is measured again every frame it is open.

### Copy path's submenu on every file menu, 2026-11-22

The last clause of the manual's "Search result context menu" row: a result's **Copy path** was
one row copying the vault path, where Obsidian opens a submenu of three. Every other file menu
in Scoria drew the same flat row. The 2026-11-16 record had the submenu's rows, icons and
strings from one Search match row; a probe read the rest, see
[[Specification#Observed Search result menus, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/search-copy-path.mjs`, in a private headless sway with
`USER_DATA_DIR` and `CDP_PORT=9482`, seven steps run twice: `s00`-`s03` on 1.15.0 (the
submenu on each Search file row and a match row, each row clicked for the clipboard and any
notice, the same in the Files view on a note, a canvas, a PDF and a folder), then `s04`-`s06`
on 1.15.1 after the data folder updated itself (the tab header and the view header on a note,
a canvas and a PDF, a wikilink in Live Preview and Source mode, a reading-view link, a
Backlinks row). What it settled: every one of those menus draws the same submenu; *from vault
folder* drops only `.md` (a canvas keeps `.canvas`); every row raises the notice its command
shows ("URL copied to your clipboard", "Copied to your clipboard"); a folder's submenu has no
URL row. The first `s04`-`s06` run missed every selector: detaching all leaves before each
open left no active root leaf in time. A run held open (`HOLD=1`) and short CDP scripts
showed the menus were there; the script now reuses the one leaf and waits for its selectors.

**What was built.**
- `file_menu::copy_path_row(folder)`: Copy path with the three rows in one group, `link`,
  `vault` and `hard-drive`, each a `Pick::CopyPathAs(CopyAs)`; on a folder the two path rows.
  It is the Copy path of the Search result menus, the Files view's file and folder rows, the
  view header (and so the tab header, which takes the view header's file rows), a wikilink's
  editor menu, and `Target::Linked` (Backlinks and Outgoing links rows, reading-view links).
  `file_menu::vault_folder_text` is the `.md`-dropping path. `describe` reports an open
  submenu's rows as `submenu_items`, so a harness that hovered one can read it back.
- `Workspace::copy_path_as`: the string and the notice for each `CopyAs`, the one place that
  writes them. The Files view's `ExplorerEvent::CopyPath` carries the `CopyAs` to it, and
  `workspace:copy-url` and `workspace:copy-full-path` go through it too, so the commands and
  the rows cannot drift apart.
- Two icons from Lucide: `hard-drive`, and `vault` standing in for Obsidian's own `vault`
  drawing (its `svg` has no `lucide-` class).
- `copy_path_is_obsidians_submenu_on_every_probed_menu`: the rows, icons and picks on nine
  menus, the folder's two, the icons bundled, the `.md` rule, and the Bases row still flat. The
  explorer's every-row-has-an-event test now walks submenu rows.

**Driven.** The debug build in the private sway over the control socket: the Search match and
file rows' menus, the Files view's note row (three rows) and folder row (two), the tab header, a
wikilink's editor menu and a reading-view link's menu, each with Copy path hovered
(`submenu_items` read back, the screenshot the submenu beside it) and a row clicked (the menu
closed, the notice up). A markdown leaf's header has no More options button in Scoria (only a
base's does), so the view header's menu was reached through the tab header, which draws its
rows. Seen on the way and left alone: the reading view's hover preview of the link opened over
the menu raised on it, and the tab menu's Split down row draws no icon. The
headless compositor's clipboard stayed empty, as on 2026-11-16 (gpui's write under synthetic
input never reaches it, and a paste into the editor read nothing back), so the strings rest on
the unit tests of `open_url`, `full_path_text` and `vault_folder_text`.

**Traps.**
- The login profile here sets `LD_LIBRARY_PATH` to an `alsa-lib` built on a newer glibc, and
  Electron dies loading it ("GLIBC_2.43 not found"), which `run-block.sh` reports only as no
  booted `app`. Unset it for the probe; keep `nix-shell`'s for Scoria.
- Running sway through `nix-shell -p sway --run` drags the same mismatch in; start the store's
  `sway` binary directly.

**Left out.** A Bases row's menu keeps the flat row (the vault path, extension kept, silent):
no probe has opened its Copy path. The Backlinks row's menu in 1.15.1 is the Search result
file row's (Delete file, then Copy path last) and a reading-view link's adds Copy, where
Scoria's `Target::Linked` keeps the older order with neither; only Copy path's submenu moved
here.

### The 2026-11-16 merge and 0.7.0

Six worktrees went out at once from `3c7c6ed`, each under the rule of the phase: probe first,
then build to the observation. Five closed rows of the manual's differences page (Excluded
files, the File properties pane, the Settings rows and small gaps, Bases cell ranges with the
Search result menu, and the HTML in notes), and the sixth was phase 5's runtime spike, kept
outside the workspace. Every conflict was two additions at one spot — the probe README's table,
the specification's appended sections, `differences.md`'s rows, `file_menu::Target`'s path
match (one side added `SideTab`, the other `Search`) and `settings.rs`'s fields — and all were
resolved by keeping both. The gate on the merged tree: 80 test binaries and 1,864 tests passed,
the corpus at 1,008 of 1,009 and CommonMark at 652 of 652, `cargo fmt --check` and
`just clippy-ci` clean, and the site built with every link resolving.

**A harness trap, new.** The agents shared one session scratchpad, and two of them wrote a
`drive.py` under the same name: one ran the other's script, against the other's app, three
times before noticing. Nothing in the repo was touched, but a scratch vault was. Give each
agent a scratch folder named after itself from the start.

### 0.9.0, 2026-12-27

The release branch was cut from `main` at `cfa32604`, 104 commits after the `v0.8.2` tag, and
#239 was merged into it after. The minor number is for how much is in it and for one change of
behaviour: community plugins (#236) and Git (#237) are off in every vault, those that used them
before included, until they are allowed for that vault on this machine. The release notes open
with it.

`v0.8.2` was tagged on 2026-12-23 but its release was published only on 2026-12-27: GitHub gave
the macOS build no runner, and the publish job needs all three builds. Running the failed job
again (`gh run rerun <run> --failed`) got one at the second try.

Left out: the outside pull requests #110, #117 and #130, which 0.8.2's entry had meant for
0.9.0. A pull that ended in a merge conflict showed a blank error; #239 has it name the files.
Nobody has tried Restricted mode or the Git question by hand on macOS or Windows.

The release branch changes no app code. The releases page gains a section for 0.9.0; its date,
28 December, is the planned one and has to match the day of the tag. The site's copy of the
page (`jig releases`) and the manual's paragraphs on Restricted mode and Git are commits in
scoria-site.

The gate on the branch: `cargo test --workspace --locked` passed 2,947 tests with none failed
and 6 ignored, and `cargo fmt --check` was clean. `jig clippy-ci` and the launch check on the
three runners were left to CI on the pull request.

### 0.8.2, 2026-12-23

Cut from `main` at `338cc7e`, ten days after 0.8.1: 20 commits, none of them a merge. What a
user sees is three fixes against Obsidian 1.15.1, the highlight's reading of `=` runs and of
its closer (#121, #123), heading lines sized in Source mode (#119) and the code block flair's
names (#111, #115, #116). The rest is the README's recordings filmed on macOS (#105, #124),
the social card (#106), the site's move to its own repository, and dependency bumps: symphonia
0.5.5 to 0.6.1, png 0.18.1, hayro 0.8.0 to 0.10.0, ureq 3.6.0, notify 8.2.0 to 9.0.0 and two
cargo-patch groups. CI passed on each bump; none was looked at in the running app before the
branch was cut, and notify 9 and the last patch group (#125, #126) were merged the same day.

Three pull requests were open and left out: the fence lines hidden in Live Preview (#110),
hidden files and folders (#130) and the heading box with the view menu's last rows (#117).
They are for 0.9.0.

The release branch changes no behaviour. The releases page gains a section for 0.8.2 above
0.8.1's and 0.8.0's, which both stay sections. The site is a repository of its own now, so its
version strings and its copy of the releases page are a commit there (`jig releases`), made
after the tag.

The gate on the branch: `cargo test --workspace --locked` passed 2,159 tests with none failed
and 3 ignored, and `cargo fmt --check` was clean. `just clippy-ci` and the launch check on the
three runners were left to CI on the pull request.

### 0.8.1, 2026-12-13

Cut from `main` at `34a3140`, two days after 0.8.0, because of one fix: on Windows a click on a
tab could take the app down (#96). It carries everything merged since `v0.8.0` with it, 58
commits without the merges: the canvas menus and their second pass, More options on every
leaf, the ribbon page and Settings as a modal, the popout zoom, Cmd on macOS, the macOS
reopen, inline image embeds, the caret's blink, gpui 0.3.0, the vault's Git commands
([[#Vault Git]]) and the plugin host, which is in the default features and so in the archives.
The patch number is for why it was cut, not for how much is in it.

The last two of the 58 (#97, #98) landed after the branch was first cut at `d1143b4` and
touch only CI's token and the site's preview server; the branch was moved up onto them.

The release branch changes no behaviour. The releases page gains a section for 0.8.1 above
0.8.0's, which stays a section rather than joining the table of earlier releases: it is two
days old and *Show release notes* reads either. The plugins page no longer says plugins are
in no release, and the README's phase 5 row names the host crate.

Six Dependabot bumps were merged the same day (resvg 0.45.1 to 0.49.0, sha2 0.11.1, md-5
0.11.0, the cargo-patch group of seven, marked on the site, the workflow actions). CI passed
on each; none was looked at in the running app before the branch was cut.

The gate on the branch: 2,151 tests passed and none failed, `cargo fmt --check` clean, and the
site built with every link resolving. `just clippy-ci` was left to CI on the pull request.

### 0.8.0, 2026-12-11

Cut from `main` at `7313be3`, the merge that closed the gate ([[Parity gate run#The verdict]]):
53 commits since `v0.7.0`, the linked tabs and views, the canvas and Bases work and every fix
of the gate's seven days among them. The release branch changes no behaviour but one line of
`--help`, which said a run with no vault opens the vault manager; it raises the window of the
vault opened last, or opens a window with none.

The manual had marked what came after 0.7.0 ("after 0.7.0", "in 0.7.0 it ..."). Those marks are
gone and the pages state what 0.8.0 does; the differences page's *Since 0.7.0* list became the
release's notes on the site's releases page, which is also what *Show release notes* draws.

The gate on the branch: 80 test binaries and 2,001 tests passed, `cargo fmt --check` and
`just clippy-ci` clean, and the site built with every link resolving.

### Bases cell undo, 2026-11-16

A paste over a range of a base's cells, or a Delete emptying one, could not be undone: the
differences page said so. Probed first, see [[Specification#Observed Bases cell undo, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/bases-cell-undo.mjs`, eleven steps over CDP in a private
headless sway (`USER_DATA_DIR`, `CDP_PORT=9472`, `--ozone-platform=x11` under the sway's
XWayland). The first step listed every name on the view, the app and the workspace that speaks
of undo, which found the table view's own `undoStack` and `redoStack` at once and made the rest
a matter of checking each question against them. What surprised: an undo is value-wise and
guarded by the frontmatter's values only, so a body edited from outside keeps its edit under the
undone values while any other frontmatter change makes the undo do nothing at all, silently; an
undo leaves behind a key or a block the action added (it assigns the old values over the new
ones); and the table's writes are steps of an open note's own history, so the note's Ctrl+Z
takes them back too. `Ctrl+Y` is not redo there.

**What was built.**
- `scoria::bases::undo`: `CellHistory` (the two stacks, one `Step` per action holding each
  note's bytes before and after and the selection the action left) and `revert`, which takes a
  note back only while it is what the step left: the same bytes come back exactly, the same
  frontmatter values under a new body get the old block over that body, anything else is left
  alone. Seven tests, named for the probe's steps.
- The view binds `ctrl-z` and `ctrl-shift-z` in the `Bases` context while the table shows and
  nothing is open over it (no cursor needed: Escape twice still undid), puts the step's
  selection back, and raises `BasesEvent::RevertCells`. `BasesEvent::SetProperties` now carries
  every row of a paste or a Delete, so the workspace writes them as one step and hands the
  written bytes back (`record_cell_step`); a typed cell and a checkbox (`SetProperty`) are
  steps too. The history is dropped when the view loads another file or lets go of the base,
  and kept across a view switch and a reload, as Obsidian's is. The state dump reports its
  depth as `cell_history`.
- `TextBuffer::absorb_file` (`scoria-text`) and `Editor::absorb`: a note open in an editor
  takes a cell write, or its undo, as one step of its own history instead of a reload that
  drops the history, and stays clean. Three tests. Only the Bases writes go this way; any other
  outside write still reloads.

**Driven.** The debug build in a private headless sway over the control socket, with grim and
wl-clipboard, on the probe's fixture: a paste of `Q` over three rows, `Ctrl+Z` (all three notes
byte for byte), `Ctrl+Shift+Z`, `Ctrl+Y` doing nothing, `Ctrl+Z` again; a Delete over the
`note` column of Charlie, Delta and Echo undone to the exact bytes (Charlie's added `note:` and
Echo's new block gone, Delta's quotes kept); a typed cell committed by Enter and undone; and,
with `cells/Alpha` open in Source mode in a split, a table paste taken back by the note's own
`Ctrl+Z` and redone by its `Ctrl+Shift+Z` (the autosave writing each), then a table undo that
the note's `Ctrl+Z` reverted in turn, as Obsidian's did. Opening another note in the table's
group dropped the history, as observed.

**What differs, on purpose.** Obsidian's undo re-assigns values, so it leaves an added `key:`
and a created block behind and re-renders the block bare; Scoria keeps bytes, so an untouched
note comes back byte for byte. Scoria's checkbox takes no focus of its own, so `Ctrl+Z` straight
after a click on one undoes it, where Obsidian's focus sits on the checkbox and the key does
nothing.

**Traps.** A fresh `USER_DATA_DIR` updated itself between two runs of the same morning (1.15.0,
then 1.15.1): read `document.title` every run. The view's `undoStack` holds `TFile`s, whose
`vault` and `parent` are circular, so a dump of it needs a replacer that stops at depth.

### The font size kept, and the backlinks block's sort and filter, 2026-11-16

Two rows of the manual's differences page: the font size the two font-size commands set lasted
the session, and the backlinks block at the foot of a note drew no sort menu and no search
filter. Probed first, see
[[Specification#Observed font size persistence and the backlinks block's sort and filter, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/font-size-backlinks-block.mjs`, Obsidian 1.15.0 in a
private headless sway (`XDG_RUNTIME_DIR` and `USER_DATA_DIR` under `/run/user/1000`,
`CDP_PORT=9475`, `OBSIDIAN_ARGS=--ozone-platform=x11`), eleven steps and an after-restart phase
in one pass. What it changed: the earlier note here said Ctrl+wheel writes nothing and the
slider writes `baseFontSize` (both true of 1.14.5); on 1.15.0 **every** way of changing the size
— both commands, Ctrl+wheel, the slider and its Restore default — writes the local storage key
`<vault id>-base-font-size` and none writes `appearance.json`. The first read with no key copies
the file's `baseFontSize` in, and after that the file is ignored: rewritten from outside with 24
it changed nothing, and a relaunch drew the key's 18. The block's sort menu is the pane's six
orders with its corner at the pointer, and the pick is the leaf's `sortOrder` only (the dock pane
kept its own, no `backlink.json`). The filter field sits on the buttons' row at `100% - 150px`;
Escape empties it and keeps it open; the button again hides it, empties the query and gives the
note the keyboard. Typing does not ask for a layout save, so the query reached `workspace.json`
neither within 2.5 s nor at quit.

**What was built.**
- The size is kept beside the window zoom, in Scoria's own `window/<vault id>.json`, under
  `base-font-size` (`theme::fonts::STORE_KEY`): local storage is Obsidian's data directory's,
  not the vault's, the way the zoom's window file is. `fonts::set_font_size` is what the
  commands, Ctrl+wheel and the slider all call; `keep_vault_size` puts the kept size on every
  theme rebuilt from `appearance.json` and copies the file's size in on the first read, as
  Obsidian does; `main.rs` reads it, without copying, for the first frame. The session-only
  `QuickFontSize` size and its "the file changed under it" rule are gone. A cache by vault root
  lets the slider read the size every frame without the disk.
- The Font size slider writes `SettingChange::FontSize`, handled like the frame style before it
  reaches the vault: nothing under `.obsidian` is written. Scoria's slider still has no Restore
  default.
- The block: "Change sort order" opens `doc_sort_menu_element` (the pane's rows, drawn from the
  block itself so it lands in whichever window the note is in, and in `sync_menu_focus` so
  Escape reaches it), and "Show search filter" draws a field from the group's own
  `doc_filter` input. Each tab group has one field; `sync_doc_filter`, run as the footer is
  built, gives it the shown tab's `searchQuery` when the tab changes, judged against
  `doc_filter_synced` (the query field and tab last agreed on) rather than the field's text —
  comparing the text reset each keystroke the field had not yet reported, and "kiwi" typed came
  out "i" in the first drive. The filter is `render_section_list`'s, as the pane's.

**Driven.** The debug build in a private headless sway over the control socket, with grim: the
size seeded at 20 from `appearance.json` into the window file, two Increases to 22, a relaunch,
one more to 23, `appearance.json` untouched; the block's sort menu opened by a click, "Modified
time (new to old)" picked (Alpha, Zulu, Mike; the dock pane still A to Z); the filter opened with
the keyboard in it (`backlinks-in-document-filter`), "kiwi" leaving Mike alone with the count at
1, Escape emptying it with the focus kept, the button hiding it with the query emptied and the
focus back on the editor. Not driven: the Font size slider in the app (the unit test covers what
it writes), a relaunch with the block's `showSearch` on (the scratch runs end with a kill, which
writes no `workspace.json`), the block in a popout window.

### New folder and the file pickers' order, 2026-11-16

Two rows of the differences page: New folder asked for a name in a prompt, and the template
pickers listed in reverse path order where Obsidian put new files first. Probed first, see
[[Specification#Observed New folder and the file pickers' order, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/new-folder-picker-order.mjs`, Obsidian 1.15.0 in a private
headless sway (its own `XDG_RUNTIME_DIR` under `/run/user/1000`, a dead session bus,
`USER_DATA_DIR` there, `CDP_PORT=9473`, `OBSIDIAN_ARGS=--ozone-platform=x11` on the sway's
XWayland), fourteen steps in one pass, the vault on ext4 so that a readdir order could not pass
for a sorted one. What surprised: the header's New folder, the command and the empty space's
menu all go to the vault root whatever `newFileLocation` says and whichever row is focused; a
cancelled rename never removes the folder; and "files created since the vault opened first" was
only half right. The list is `vault.getFiles()`, which walks the folder tree depth first with
each folder's children in reverse of the order they joined it, so a new file heads *its own
folder* (`B/Mid new` came after `Proj/Plan`, not first), a renamed file or folder is new again,
and a folder's files ride along with it in the order they had.

**What was built.**
- `scoria_vault::Vault::file_order`, that walk. The vault keeps an `arrived` map from a path to
  the turn it came in on (a file or folder `refresh_path` adds, so Scoria's own writes and the
  watcher's alike); a folder's children sort by turn, newest first, then the ones the vault
  opened with by name, descending in byte order. `rename` carries the turns of what moved under
  a renamed folder and gives the renamed item a fresh one; a removal forgets the path. The
  folder walk that `refresh_path` makes sorts what it finds, so files arriving together are
  numbered the same on every filesystem.
- `settings::file_choices` lists in that order: the three "Template file location" rows.
- New folder: `start_new_folder` makes `available_path(parent, "Untitled", "")` at once, shows
  the Files pane and calls `FileExplorer::start_rename` on the new row. Enter, the empty and the
  taken name go through the row rename that F2 already had (`commit_row_rename`); Escape leaves
  the folder. `PendingOp::NewFolder` and its prompt are gone, and so is `--prompt folder`.
- A click away commits a Files row's rename (Obsidian's `onTitleBlur`, recorded on 2026-10-25 but
  never built): the workspace watches the field's focus handle with `on_focus_out` and commits
  what was typed; a name the rename refuses drops the edit, since nothing would hold the field.
  `start_rename` scrolls to the row without marking it the open file, and a rename that went
  through leaves the focus ring on the new name.

**Driven.** The debug build in the same sway over the control socket: `file-explorer:new-folder`
made `Untitled` with the field open on the row and the name selected; `Fresh` + Enter renamed it;
Escape left `Untitled 1`; an emptied field and `Proj` (taken) each stayed open on Enter and
Escape left the folder; with the window active, typing `Blur` and clicking in the editor renamed
the folder `Blur`, and an emptied or taken name clicked away from left `Untitled N`.

**Traps.** A headless sway with no input device never gives a window the keyboard, so gpui
reports the window inactive and delivers no focus events at all (the click away seemed not to
commit). `wtype -s 900000 -P shift_l -p shift_l` in the background holds a virtual keyboard open;
after `swaymsg '[app_id=scoria] focus'` the window is active. A field left open by the inactive
run then swallowed the next New folder's focus (the keys went to the note), so restart the app
after making the window active.

**Left.** Whether the command shows a hidden Files pane in Obsidian is unprobed (Scoria shows
it, since the field is on the row), and what a click away does with an empty or taken name.

**Tests.** `scoria_vault::tests::file_order_is_obsidians_get_files` (the probe's fixture and
steps against the `getFiles()` lists Obsidian printed),
`ops::tests::a_new_folder_is_untitled_then_numbered`, and
`settings::tests::the_file_suggester_lists_filters_and_writes_the_path` with two notes created
after the vault opened.

### The audio player's extras, 2026-11-16

The manual's differences page listed what the 2026-11-15 player left out: Chromium's volume
slider and playback-speed menu, Space, a player per embed, and Live Preview's spacing. Probed,
then built on `scoria-audio`'s player. See [[Specification#Observed audio player extras, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/audio-extras.mjs`, Obsidian 1.15.1 (installer 1.13.7) in a
private headless sway with its own `XDG_RUNTIME_DIR`, a dead session bus, `USER_DATA_DIR` and
`CDP_PORT=9476`. Chromium's control lives in a user-agent shadow root that `querySelector`
cannot reach; CDP's `DOM.describeNode` with `pierce: true` on the `<audio>`'s remote object
returns it whole, every part named by its `pseudo` attribute, and `DOM.getBoxModel` and
`CSS.getComputedStyleForNode` by backend id give its boxes and paint. What it settled: the
slider opens only over the mute button and closes the moment the pointer leaves (unless it has
the focus); a press maps through the thumb's half-width at each end; moving it unmutes; the ⋮
menu has one row for audio, Playback speed, whose list is 0.25, 0.5, 0.75, Normal, 1.25, 1.5,
1.75, 2 with the pitch kept; Space works only once the `<audio>` has the focus, and the seek bar
takes the arrows instead; two embeds are two players; a playing embed scrolled far off is
paused (its element dropped) while a background tab keeps playing; and in Live Preview the
48 px embed touches the lines around it.

**Three harness traps.** The nix wrapper launches Obsidian on Wayland, so a probe whose sway
was reached through XWayland's `DISPLAY` alone dies in a core dump with "Failed to connect to
Wayland display" (pass `WAYLAND_DISPLAY`). Chromium's singleton socket path is capped like any
Unix socket, and a `TMPDIR` inside the session scratchpad is too long ("Socket path too long"):
point `TMPDIR` and `USER_DATA_DIR` under `/run/user/1000`. And ALSA's null device is not paced,
so the first run's players ran a minute's file to its end within a click: the second ran with
`--disable-audio-output`, Chromium's own paced fake sink. `DOM.describeNode` by object id also
needs a `DOM.getDocument` first, or every node id after it is unknown.

**What was built.**
- `scoria-audio::stretch`, no gpui: a streaming WSOLA time stretcher (40 ms Hann frames, a
  20 ms hop, each frame moved within ±10 ms to the offset best correlated with the previous
  frame's continuation, a coarse pass then a fine one); rate 1 passes the samples through.
  `player::Convert` chains remix, resample and stretch for the worker; `Engine::set_rate`
  re-anchors at the current place (a seek, so the queue stretched at the old rate goes) and
  the position counts output frames times the rate.
- `media`: the registry keys a player by the view drawing the note (the editor or the reading
  view, a new `Renderer::with_media_host`), the note, the file and the embed's ordinal among the
  note's embeds of it (counted in the model builder beside the bases' ordinals, so a rebuild
  keeps it). Probes stay per file. A slot keeps the settings (volume, mute, rate) and, once a
  paused player has not been drawn for a minute, its place, closing the device. The controls
  gain the slider (52 px, the thumb's run, opened by hover or a drag), the ⋮ button and its menu
  (a deferred, anchored element over the button: the Playback speed row, then Options and the
  eight speeds with the current one checked, scrolling at 250 px), and the focus: a press on the
  player gives it a focus handle, recording which part (button, seek bar, slider) has the keys.
  The keys are actions in an `AudioPlayer` key context beneath the editor's, so the arrows,
  Home and End reach the player rather than the editor's caret commands (an `on_key_down`
  handler never saw them: the editor's bindings consumed them first). Space with nothing
  focused in the player still types or scrolls as before.
- Live Preview: a widget that is one audio embed is laid out tight, without the paragraph gap
  (14.4 px at 16 px text) the reading renderer puts under a paragraph.
- `circle-play` (Lucide) for the Playback speed row; `state.audio` on the control socket lists
  every player with its note, file, ordinal, settings, menu page and focused part.

**Driven** in the private sway over the control socket on a scratch vault with a two-hour MP3
(the null device again plays faster than real time). In Live Preview: play, then Space paused
and played it with the caret left at 1:1 and the note's bytes unchanged; the slider opened over
the button and not over play, a press 13 px in read 0.175, Up and Right 0.185 and 0.195, Home
0 and End 1, the caret still at 1:1; mute, then the slider, unmuted at 0.5; the pointer away
closed it. A press on the seek bar, then Right and Left stepped 72 s of 7200, and Space there
did nothing. The menu, Playback speed, the list scrolled, 1.5 picked and checked; Escape closed
an open menu. Two `![[long.mp3]]`: playing one left the other at 0; the second kept playing in
a background tab and was there, still playing, on the way back; the reading view of the same
note had players of its own. The embeds now stand 72 px apart and touch the lines around them,
as Obsidian's.

**Tests.** `scoria-audio`: `stretch::tests` (rate 1 is the identity; 0.25 to 2 keep a 1 kHz tone
at its pitch and amplitude with no step at a joint and scale the length; block sizes do not
matter; stereo stays apart) and `player::tests::the_rate_speeds_the_clock_and_keeps_the_pitch`.
The app: `media::tests` (the slider's value, mute against the slider, keys by focused part, the
speed list, two embeds as two players) and the model's ordinal and owner in
`a_canvas_embed_is_its_minimap_and_media_embeds_read_nothing`.

**Left.** The controls keep the theme's colours rather than Chromium's grey; a playing embed
scrolled out of view keeps playing (Obsidian's pauses); the speed list opens scrolled to its
top, where Chromium scrolls the checked row into view; an audio tab still sits in the readable
column; the slider does not stay open while it has the focus after the pointer leaves; real-time
pacing of the speed on a real device was not listened to.

### Canvas settings, 2026-11-16

The Canvas tab's rows were written to `canvas.json` for Obsidian and read by nothing. Each now
does in Scoria's canvas what it does in Obsidian 1.15, probed first, see
[[Specification#Observed Canvas settings, Obsidian 1.15.x]].

**The probe.** By hand on 1.15.0, then `tools/obsidian-probe/canvas-settings.mjs` through
`run-block.sh` on 1.15.1, in a private headless sway with its own runtime folder and dead bus,
`USER_DATA_DIR`, `CDP_PORT=9471` and `OBSIDIAN_ARGS=--ozone-platform=x11`; eight steps, every
option set through the tab's own controls. What surprised: the two missing keys are
`newFileFolderPath` and `zoomBreakpoint`, and every write carries both snap keys first; the zoom
threshold does not move `mod-zoomed-out` at all (it stays at -1.7) but where each card swaps its
content for its placeholder, at `-1.7 - zoomBreakpoint`; `/Canvases/` and a missing folder both
put a new canvas at the root; snapping to objects is 15 screen pixels, lines (left, centre,
right; top, middle, bottom) rather than edges alone, only along an axis the drag moved, and
never to a group; the grid only rounds a moved axis too; and an unsnapped position is rounded to
whole units.

**What was built.**
- `scoria-formats`: `CanvasConfig` gains `new_file_folder_path` and `zoom_breakpoint` (a
  `serde_json::Number`, so 0 writes `0`), and `with_snap_keys`, which `VaultState::apply_setting`
  runs on every `canvas.json` write so the file starts as Obsidian's does.
- `scoria-canvas::options`: `Options` (the six settings with Obsidian's defaults, from a
  `CanvasConfig`), `wheel_zooms`, `content_hidden`, `shows_card_label`, and the snapping:
  `snap_targets`, `object_snap`, `drag_correction` (objects, then the grid, then whole units, per
  moved axis), `snap_resize` and `guides`.
- `scoria::canvas::view`: the view reads `Options` from the vault state on every use, so a
  change in Settings reaches an open canvas at once. A drag and a resize snap through the model
  and draw the guides (`paint_guides`: the accent line and 8 px dots); Alt still suspends both.
  The wheel swaps zoom and pan under `zoom`. Ctrl (Cmd) + drag on the background draws the
  rectangle (`Drag::Create`) and, on release, opens the creation menu (*Add card*, *Add note from
  vault*, *Add media from vault*, *Create group*) or does what the setting names: a text card or
  an `Untitled group` filling it, or the note or media picker whose pick fills it
  (`pending_rect`, drawn until then). File and link card names follow "Show card names" and hide
  at -1.7; `cards.rs` hides content at the setting's threshold.
- `Workspace`: `canvas:new-file` asks `VaultState::new_canvas_folder` (the explorer's "New
  canvas" still uses its folder).
- Settings: the Canvas tab's eight rows are untagged; the folder row is a text field over
  `newFileFolderPath`, and the slider writes `zoomBreakpoint` (a `Number` gained `step` and
  `divisor`, so it keeps hundredths and offers a cell per tenth).

**Driven.** The debug build in the same sway over the control socket, with grim: a card dragged
412 units toward another landed on 400 with the guides at x 400 and 500; dragged onto the other's
row it drew five guides; Ctrl+drag under "Show menu" opened the creation menu at the pointer and
*Create group* made `Untitled group` at (103, 607), 304 by 206; with `card` the card was made
there, open for editing; with `note` the chooser came up and `Plan` filled the rectangle; with
both snaps off a 33.4 by 7.3 drag landed on whole units; under `zoom` a plain wheel zoomed by a
third, Ctrl panned and a sideways wheel did nothing; with `hover` the file card's name showed
only under the pointer; at threshold -0.7 and zoom -1.01 the cards showed their placeholders
with the name still above; `canvas:new-file` with `folder`/`Canvases` wrote
`Canvases/Untitled.canvas`; and the slider's cell wrote `"zoomBreakpoint": 0.3`.

**Left.** "Add web page" does nothing, as Scoria has no web page card to make; its row is not in
the creation menu. The background menu's and the settings button's *Snap to grid* and *Snap to
objects* rows are still missing. Two runs saw a card with only grid snapping on refuse to move
under Alt; Scoria moves it unsnapped. Whether a moving group's frame snaps and whether cards out
of view are targets were not probed: Scoria snaps every moving node's lines to every other
non-group node.

**Tests.** `scoria-canvas`: `options_tests::absent_keys_and_unknown_strings_are_obsidians_defaults`,
`ctrl_swaps_what_the_wheel_does`, `the_zoom_threshold_moves_where_card_content_hides`,
`card_names_follow_show_card_names`, `cards_snap_to_each_others_lines_within_fifteen_pixels`,
`an_axis_the_drag_did_not_move_along_does_not_snap`,
`objects_win_over_the_grid_and_alt_leaves_whole_units`, `groups_are_not_snapped_to`,
`a_resized_side_snaps_to_objects_then_the_grid`, `guides_run_through_every_point_on_a_shared_line`;
`scoria-formats`: `config::tests::core_plugin_option_files_round_trip_with_an_unknown_key` (the two keys and
the first write's bytes); `scoria`: `workspace::tests::a_new_canvas_goes_where_the_canvas_location_setting_says`,
`settings::tests::the_canvas_tab_shows_obsidians_rows_and_writes_its_observed_keys`, the
ratchet `only_the_toggles_scoria_reads_are_untagged` with the two snap rows,
`every_slider_and_field_writes_its_own_key_and_nothing_else` and
`a_slider_and_a_field_read_back_what_they_wrote` over the new slider and field, and
`canvas::view::tests::resize_delta_is_the_moving_sides_displacement`.

### Focus on last note, the caret's menu and Random note, 2026-11-16

The last two rows of [[#The unrunnable commands, 2026-11-09]]'s table still marked "done, to
confirm". The evening of 2026-11-09 had already watched most of them — the menu's anchor and rows,
Focus on last note over a canvas and an empty tab, and all of Random note — so
`tools/obsidian-probe/focus-random-menu.mjs` went after what that left: Focus on last note over a
base, a PDF and across tab groups, the menu where it has no room, Random note from odd places, and
the three submenus of the editor menu nobody had opened. Obsidian 1.15.1 in a private headless
sway, CDP port 9474; the observations are the last section of [[Specification]].

**Focus on last note was too narrow.** Scoria gave the keyboard to the editor only when the active
group showed one. Obsidian takes the Markdown leaf active last, anywhere, and focuses it when its
group shows it in an editing mode: a note on screen in one group takes the keyboard from a canvas,
a base, a PDF or an empty tab in another, and the last note hidden behind a tab stops the command
even with an older note on screen. Each tab now carries a stamp, set at every paint that finds it
the active tab over a note (Obsidian's `activeTime`), and `last_note_to_focus` picks by it; the
probe's eleven cases are its test. One difference: Obsidian moves the keyboard into the note and
leaves its active leaf on the canvas until the first key; Scoria's keyboard lives in the active
group, so the group moves at once.

**The menu turns over.** Near the window's bottom Obsidian's menu, a right click's and the
command's alike, opens upward with its bottom at the point; near the right edge, leftward. Scoria's
menus slid along the edge instead. `file_menu::render` now uses gpui's own `SwitchAnchor` fit,
which is the same turn; Obsidian's leftward menu ends 4 px further left, not followed.

**The submenus.** Format, Paragraph and Insert are drawn now, and Format's Highlight with its six
colours and Default. Every row is the command of its name: the probe clicked each on a fresh note
and then ran the command by id on another, and note, caret and selection agreed for all 25 (New
base differing only in the base's free number). So a row is `Pick::Command(id)`, run after the
keyboard is handed back to the note, which the command's check wants. Paragraph checks Heading N on
a heading and Body elsewhere; Format checks Bold, Italic and Code with the caret inside them, read
off the editor's highlight spans. `Menu.submenu` became `Submenu { row, nested }`, so one submenu
opens at a time and a second level can, and the nested box has a hover flag of its own: without it
a press on Highlight > Red counted as outside the menu and closed it unpicked, which the headless
drive caught. Lucide's drawings came in for the nineteen icons (Obsidian's `code-2`,
`check-square`, `file-signature` and `sigma-square` under their current names).

**Random note** needed nothing: from an empty tab, a canvas, a pinned tab, the search field and a
split it opens where `open_file` does, a canvas, base or PDF never comes up, and a pick of the open
note leaves the history alone, all as observed. The ribbon's order is the plugins' load order,
which a plugin turned on while running puts last.

**Driven.** A debug build in a private headless sway over the control socket: Focus on last note
from a canvas in a split moved the keyboard and the active group to the note; the caret's menu on
the lowest line opened upward; Format > Highlight > Red over `beta` wrote `==🔴beta==`.

**A harness trap, new.** Insert > Table leaves an Obsidian session unable to run the next editor
command or open the next submenu (the commands return true and change nothing). The probe runs
each submenu's rows last-first and opens every case on a fresh note in a fresh tab; rewriting one
note under its open editor merged the previous case's bytes back in.

### Excluded files, 2026-11-16

Excluded files had been a row in Settings that showed the rules and did
nothing else. It is now a page that edits them, and the rules hide or demote
files where Obsidian's do.

**What was probed.** `tools/obsidian-probe/excluded-files.mjs` ran Obsidian
1.15.1 in a private headless sway (its own `USER_DATA_DIR`, CDP port 9361).
The matcher was answered by `metadataCache.isUserIgnored` over 33 filter
shapes and 23 paths, and `metadataCache.userIgnoreFilters` showed what each
shape compiles to, which made the rules plain: trim, `/…/` with something
inside is a regex searched anywhere, everything else is an escaped prefix,
and both ignore case. Then each surface with `Archive/` excluded: search, the
switcher, link autocompletion, both graphs, backlinks, the Tags pane, the
explorer and a Bases table; then the Settings page and its modal, with the
`app.json` bytes after every add and delete.

Three answers were not what the setting's own description suggests. Linked
mentions still list an excluded note; only unlinked mentions drop it. The
Tags pane does not count an excluded note's tags. And Bases leaves excluded
files out of every view. The description names none of that.

**What was built.** The matcher is `scoria_search::ExcludeFilters`, compiled
on the `regex` crate with case folding, with the probe's whole table as its
test. `VaultState` keeps one compiled copy, rebuilt whenever `app.json` is
written through Settings, and every surface asks it: the search pane's
runner, the graph's builder (notes, attachments and link targets, the local
centre excepted), `unlinked_incoming`, the quick switcher's ranking (now a
plain function, `rank`), the link suggester (`Vault::excluded`, a
`downranked` flag on each row), the Tags pane through the cache's new
`tags_without`, and the Bases row set. A downranked row is drawn in
`--text-muted`, as Obsidian's `mod-downranked` computed to.

The Files and links row is navigable now, with the value Obsidian shows
(the rule, or "N rules"). Its page lists the rules with a Delete each and a
+ that opens the Add exclusion form: the field, folder suggestions and a
`+ typed` row from `scoria_search::exclude::offers`, the help line, Done and
Cancel. Obsidian draws the form as a modal over Settings; Scoria draws it as
a card at the top of the page, which is how the Spellcheck dictionary was
done too. It was driven in a headless sway over the control socket: a folder
picked by Enter wrote `Other/`, a typed regex wrote itself, and a delete
removed the right row, with the unknown key in the test's `app.json` left
where it was.

**The traps.** Deleting the last rule writes `"userIgnoreFilters": null`.
`Option<Vec<String>>` cannot say that and still give back a `[]` or a
missing key unchanged, so the field is now a double option read through a
small `present` deserializer: missing, `null`, `[]` and a list each come back
as they were read, and `AppConfig::set_ignore_filters` writes `null` for an
empty list. In the probe, the Settings window of 1.15 is a popout window:
`app.setting.containerEl` was never connected to the main document, `.modal`
queries found nothing, and a real CDP click on the row's rect landed in the
main window and closed Settings. The probe reaches it through the row's
`ownerDocument` and drives its inputs by setting values and dispatching
events in that window. The regex crate is not JavaScript's: lookaround and
backreferences do not compile here, and such a rule is dropped as Obsidian
drops one that does not compile.

**Left.** Whether the Outgoing links pane's unlinked mentions should drop
an excluded note's name, and whether tag search and tag autocompletion count
excluded notes, were not observed, so both are unchanged.

### The File properties pane, 2026-11-16

The right dock's `file-properties` leaf (`properties:open-local`) was read-only, could not be
closed, its links did not preview, and in Source mode `markdown:add-alias` wrote the key and
opened a pane that could not be typed into. Probed first, see
[[Specification#Observed File properties pane, Obsidian 1.15.1 (installer build 1.13.7)]].

**The probe.** `tools/obsidian-probe/file-properties.mjs`, Obsidian 1.15.1 in a private headless
sway with `USER_DATA_DIR`, `CDP_PORT=9362` and a private `XDG_RUNTIME_DIR`, nine steps in one
run: the command's leaf and focus, the command run again, the pane under five kinds of file and
no file, the tab menu and its Close, the leaf made again, Mod+W, Add alias from Source mode with
the leaf open and closed, and edits typed into the pane. What it settled: the command reveals an
existing leaf rather than making a second; Close and Mod+W remove the leaf from `workspace.json`
and the dock shows the tab before it; focus after Add alias is in the pane's aliases input, and
the second Escape hands it back to the note; the pane's bytes are Live Preview's, with Tab after
a new key writing the bare key at once.

**What was built.**
- The pane draws its rows with the renderer Live Preview's properties block uses, through a
  `PropertiesHost` the editor builds (`Editor::pane_properties_host`), and every click goes to the
  editor's own `property_action`. There is no second property editor: the field, the pill
  Backspace, the type menu, Add property and the writer (`apply_property_changes`, one undo step,
  the note's BOM and line endings) are the ones Live Preview runs. The editor remembers which
  surface opened the field (`property_in_pane`) and each surface draws the field, the selected
  pill and the menu only when they are its own, so a field opened in the pane has no twin caret
  in the note's block.
- The pane has a focus handle of its own and the `PropertyPane` key context. The keys a field
  takes (arrows, Home, End, Backspace, Delete, Enter, Tab) are bound there to the editor's
  actions and forwarded to the editor's handlers while the pane has a field or menu open
  (`editor::pane_field_keys`); typed text reaches the field through the editor's own input
  handler, registered against the pane's handle. Escape closes the menu or abandons the field,
  and a second Escape returns the keyboard to the note. The pane losing the keyboard writes its
  field, as leaving a field in the note does.
- In reading view the hidden editor still holds the note, so the pane edits there too, and the
  reading view is rebuilt from the buffer after each edit.
- `properties:open-local` makes or reveals the leaf, expands the dock and focuses the pane; a
  click on its dock tab focuses it too. A right click on the File properties or Footnotes tab
  raises a menu with Close (`file_menu::Target::SideTab`); Close, and Mod+W while the pane has
  the keyboard, remove the leaf, show the tab before it and hand the keyboard back to the note.
  `workspace.json` loses the leaf with its group's `currentTab` moved as Obsidian moved it, and a
  leaf made again becomes the current tab.
- `markdown:add-alias` where the note draws no properties table opens the pane and puts the
  caret in its aliases input, writing what Live Preview writes.
- Links in a value preview under Mod, as the `properties` hover source (`Source::Properties`,
  `page-preview.json`'s `properties`).
- The pane draws no "Properties" heading and cannot fold, as observed, and the type menu now
  opens under its row rather than beside it (in the 300 px dock the menu beside the value had
  squeezed it to a letter a line), in Live Preview too.
- The state dump's `docks.right.file_properties` gains `editable`, `field` and `menu`; the focus
  names `file-properties` and `file-properties-field`, the latter taking the socket's `type`.

**Driven.** A debug build in a private headless sway over the control socket, with grim: the
pane opened by the command with the keyboard in it; the `title` value clicked, cleared with
Backspace (real keystrokes), retyped through `type` and a real `z` keystroke, committed with
Enter (`title: New title` on disk); `two` appended to `tags`; Add property, `status`, Tab
(`status:` on disk), `done`, Enter; the type menu under its row in the pane while Live Preview's
block showed none; Add alias in Source mode on `Body only.\n`, `Al2`, Enter, Escape, Escape
(`---\naliases:\n  - Al2\n---\nBody only.\n`, the keyboard back in the editor); an edit from the
pane in reading view, the reading view following; Ctrl+hover on `Target` raising the popover, a
plain hover raising none; the tab's menu and Close (Outline shown); Mod+W after a click in the
pane; a canvas showing "No properties found."; and `workspace.json` after quitting with the leaf
open (`{"file": "Props.md"}`, `lucide-info`, `currentTab: 5`) and after closing it (the leaf
gone, `currentTab: 4`). Every byte matched the probe's.

**Traps.**
- The pane's handle wears the key context itself rather than borrowing the editor's handle: the
  editor's bindings live in the `Editor` context its own element carries, and that element is not
  painted in reading view, where a handle off screen is outside the dispatch tree and its keys
  reach nothing.
- The editor's single `property_field` is what both surfaces read, so the field needs the
  surface it belongs to; without it a field opened in the pane would also draw its caret in
  Live Preview's block.
- The probe's scratchpad was shared with another agent's: a `drive.py` of the same name was
  overwritten under this run and the other agent's script was run three times against its own
  app before the clash was noticed. Keep drive files in a folder named for the agent.

**Left.** The sidebar tab menu has Close only (Pin, Link with tab, Move to new window and the
splits are not run in a sidebar; since 2026-12-25 every sidebar tab has Obsidian's whole menu, with
Close run on every pane and Pin on two, see
[[#The link menus' leftovers and a sidebar tab's menu, 2026-12-25]]); the pane's key column keeps Live Preview's 160 px, which leaves
a narrow value column in a 300 px dock; Undo after a pane edit and the pane in a popout were not
probed.

### Tab title bar, new-tab focus, extraction Ctrl+Enter, File recovery's buttons and the template picker, 2026-11-16

Four small gaps the differences page listed: two Settings rows written for Obsidian only ("Show
tab title bar", "Always focus new tabs"), Ctrl+Enter in an extraction's prompt, File recovery's
inert View and Clear, and the template rows drawn as path fields. Probed first, see
[[Specification#Observed tab title bar, new-tab focus, extraction Ctrl+Enter, File recovery's buttons and the file picker, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/settings-gaps.mjs`, Obsidian 1.15.0 in a private headless
sway with its own `XDG_RUNTIME_DIR` under `/run/user/1000`, a dead session bus, `USER_DATA_DIR`
on that runtime folder and `CDP_PORT=9363`. Two passes: the whole script, then `ONLY='s01|s06'`
on a fresh vault. What surprised: "Show tab title bar" lives on the Interface tab in 1.15, not
Appearance (the first pass looked in the wrong tab and clicked nothing); a link's new tab goes
right after the active one, not at the strip's end where `workspace:new-tab` puts its own; the
quick switcher's Ctrl+Enter ignores "Always focus new tabs" while a Files row's menu honours it;
an extraction's Ctrl+Enter always makes a new note, numbering a name that is taken and naming an
empty query `Untitled`; Enter does not answer File recovery's "Clear history" even with Clear
focused; and the Unique note creator's template picker lists every file, extensions and all,
while the other two list notes.

**What was built.**
- "Show tab title bar": `Workspace::show_view_header` reads `showViewHeader`, and a group, a
  stacked pane and a popout draw no view header while it is off; the tab strip stays. Live as
  the row is clicked.
- "Always focus new tabs": `open_link_in_new_tab` for a link (Ctrl or middle click, either view,
  `editor:open-link-in-new-leaf`), a Files row, a bookmark, the ribbon's random note and the file
  menus' "Open in new tab". On, it is `open_in_new_tab`; off, `open_in_background_tab` puts a tab
  holding the file (`Tab::unloaded`: the path and one history entry) after the active one and
  leaves the active tab, and the keyboard, where they were. `open_in_new_tab` itself now places
  the tab after the active one (`place_new_tab`); `workspace:new-tab` still appends.
- Ctrl+Enter in an extraction: `composer_prompt::create_new_event` turns it into the "Enter to
  create" choice for the query (or `Untitled`), so the note is named, numbered and placed by
  `composer_new_path` and goes through the template like any new note. The merge's rule is
  unchanged.
- File recovery's buttons: `Control::Button` rows carry a `ButtonAction`. View emits
  `SettingsEvent::ViewSnapshots`, and the workspace opens the snapshots modal with no file chosen
  over the vault's window and raises it. Clear opens the question in the Settings window — the
  app's `Prompt`, rendered over the panel, with a new `destructive` button style
  (`mod-destructive mod-cta`) and a `no_enter` flag — and Clear there emits
  `SettingsEvent::ClearSnapshots`: `SnapshotStore::clear`, then the notice "Local history
  cleared.".
- The template picker: Settings had no suggest input, so the existing pieces make one rather than
  a new widget: the row is `Control::File` over the row's own `TextField` (so it reads and writes
  exactly what the path field did), its list is a popover under the button like the dropdowns',
  closed by the same `menu` rule, with a `TextInput` "Search..." box and a `uniform_list` of rows
  filtered by `scoria_search::fuzzy_match`. Up, Down, Enter, Escape and a click behave as observed;
  the × writes `""`. Daily notes' row got it too, with Obsidian's "No file selected".

**Driven.** The debug build in the private sway over the control socket, with grim: the Files
and links and Interface rows untagged; "Always focus new tabs" clicked off wrote
`{"focusNewTab": false}`, after which `editor:open-link-in-new-leaf` on `[[Other]]` put Other
after Links with Links still active (on, Target had opened active); "Show tab title bar" clicked
off wrote `{"showViewHeader": false}` and the header went from the open note at once, the inline
title moving up; Clear's question drawn over Settings, Enter leaving it up, Clear removing the
vault's store file and raising "Local history cleared."; View opening "File recovery" with
"Choose a file..." empty over the main window; the Note composer picker listing the notes, `nes`
leaving `Templates/Deep/Nested` with `Nes` bold, Enter writing
`"template": "Templates/Deep/Nested.md"`; and Ctrl+Enter on "Existing target" in Split's
extraction prompt making `Existing target 1.md`, the link `[[Existing target 1]]` left behind.

**Traps.** The nix `obsidian` wrapper picks Wayland through its ozone hint and traps (SIGTRAP,
no log line) with `WAYLAND_DISPLAY` unset: `OBSIDIAN_ARGS=--ozone-platform=x11` puts it on the
sway's XWayland. A `USER_DATA_DIR` in the session scratchpad crashed the same way, apparently on
its path length; `/run/user/1000/<dir>/udd` worked. Over the socket, Settings' window-local
coordinates are grim's pixels minus the `move position` the sway rule gives it, not minus the
frame's visible corner, which sits 24 px further in.

**Left.** Obsidian lists files created since the vault opened at the top of the picker; Scoria
keeps reverse path order throughout. A full path typed with `.md` matched in Obsidian; Scoria's
fuzzy match runs against the row's text, which has no `.md`. A background tab does not keep a
link's heading or block (it opens at the top when shown), and Scoria's quick switcher has no
Ctrl+Enter at all. View opens the modal over the vault's window rather than over Settings, and
Clear's notice shows there too.

**Tests.** `settings::tests::the_template_rows_are_file_suggesters`,
`the_file_suggester_lists_filters_and_writes_the_path`,
`file_recovery_view_and_clear_are_live_buttons`, and the ratchet
`only_the_toggles_scoria_reads_are_untagged` with the two rows added;
`workspace::tests::a_tab_opened_from_a_link_goes_after_the_active_one`,
`focus_new_tab_and_show_view_header_default_on`;
`workspace::composer_prompt::tests::ctrl_enter_creates_from_the_query_and_an_extraction_always_does`;
`workspace::note_composer::tests::ctrl_enter_in_an_extraction_makes_a_new_note_named_from_the_query`;
`workspace::file_recovery::tests::clear_history_empties_the_store_and_the_clock_starts_over`.

### Bases cell selection and the Search result menu, 2026-11-16

Two rows of the manual's differences page: a base's table had no range of cells, and a Search
result had no right-click menu. Both were probed first, see
[[Specification#Observed Bases cell selection, Obsidian 1.15.1]] and
[[Specification#Observed Search result menus, Obsidian 1.15.1]].

**The probe.** `tools/obsidian-probe/bases-cells-search-menu.mjs`, Obsidian 1.15.1 in a private
headless sway with `USER_DATA_DIR` and `CDP_PORT=9364`, nine steps: the cursor and the range by
keys and by Shift+click with their computed look, every clipboard type a copy carries, Delete
and Backspace with undo, 32 pastes of outside text and of the table's own copies over every
property type, a grouped table, and the Search pane's two menus and what each of their rows
does. Most of it was found first by hand, through a run held open (`HOLD=1`) and short CDP
scripts against it, then written down as the script's steps and run once whole. What surprised:
1.15.1 changed two things 1.14.5 did (leaving a field keeps the cursor; Delete on a lone cell
empties it rather than opening its editor), external text is always written as a string whatever
the property's type, and a paste more than one column wide is broken in Obsidian (every cell of
a row takes the clipboard's value at the index of the target's first column). That last one is
a bug that scrambles notes, so Scoria does not follow it and says so on the differences page.

**What was built.**
- `scoria-bases::selection`, no gpui: `Selection` (the cursor, the far corner, Ctrl+A's range),
  `CellRange`, the group `Bounds` a range stays in, the copy's text (`copy_text`, `encode_tsv`
  with the CSV-style quoting) and its typed cells (`copied_value`), the paste's parse
  (`parse_text`: one value over a lone cursor when there is no tab, else naive line and tab
  splits), `paste_plan` (one value fills, a block lands at the top-left, cut at the table's edge,
  each cell its own value), `delete_plan` and `by_row`. Fifteen tests, each named for what the
  probe saw.
- `scoria::bases::select`: the selection over the table's flattened lines, Shift+arrows,
  Shift+click, Ctrl+A, Ctrl+C, Ctrl+V and Delete, and one `BasesEvent::SetProperties` per row,
  which the workspace writes through `bases::edit::write_values` (every key in one write, the
  values as they are, a new block for a note with none) under the same unsaved-buffer guard as
  a single cell. gpui's clipboard carries text only, so the table's own copy keeps its typed
  cells in a global and a paste whose text is still that copy's takes them; anything else is
  outside text. The cursor's ring (#555, or the accent at a range's cursor) and the range's wash
  are drawn only while the view itself has focus. Escape on a range drops it; leaving a field
  keeps the cursor.
- `file_menu::Target::Search`: the observed rows, Delete on a file row only, Copy path last, and
  the Search pane's rows raising it on a right click (`SearchEvent::ContextMenu`). The picks go
  through the workspace's existing handlers.

**Driven.** The debug build in the private sway over the control socket, with grim and
wl-clipboard: the cursor's ring after Escape, a two-by-three range, Escape dropping it,
Shift+click, Ctrl+A, a paste of the table's own two-by-two copy (`price: 1.5` written as a
number), outside text into a number column (`price: abc`), a two-cell block at the cursor
(`items: a`, `note: b`, each its own value), Delete over a note with no frontmatter (a new block
of two empty keys), both Search menus as the socket's `file_menu` reports them, and *Open to the
right* from a match row (a new group on the note).

**Traps.**
- The session's scratchpad was shared with other agents; one overwrote this session's sway
  config and another ran an Obsidian on a `udd` folder of the same name. Keep every scratch file
  in a folder named for the task, and give `run-block.sh` a short `TMPDIR`: Chromium's
  `SingletonSocket` lives there and a scratchpad path is past the 108-byte socket limit (the
  launch dies with "Socket path too long").
- `run-block.sh` is not executable on the share; run it with `bash`.
- A fresh `USER_DATA_DIR` updates itself (to 1.15.1 here) on its first launch on Linux, so label
  the run with `document.title`.
- A click near a date cell's right edge hits *Open daily note* and creates the day's note; reach
  date and checkbox cells by the arrows.
- `wl-copy` adds a newline unless given `-n`, which made the table's own copy look like outside
  text; and it stays alive serving the selection, so a `| tail` on the drive never ends.
- A synthetic Ctrl+C under the headless compositor leaves its clipboard empty (as the memory
  notes say); the internal round trip was checked by putting the same bytes there with
  `wl-copy -n`.

**Left out.** Ctrl+Z does not undo a paste or a Delete (the table has no undo stack of its own
yet); the clipboard gets only the text, not Obsidian's `text/markdown`, `obsidian/table` and
`obsidian/bases-cells`; a Search result's Copy path is one row, not Obsidian's submenu of three,
as on every other file menu; a lone cursor's Escape leaves the cursor, as observed, so nothing
clears it short of leaving the view.

### Some HTML in notes: scripts, inline styles and spanned tables, 2026-11-15

The "Some HTML in notes" row of the manual's differences page listed three gaps: `<sup>` and
`<sub>` drawn at body size, an inline `style` ignored, and a raw table's `colspan`, `rowspan`
and `<caption>` dropped. Probed first, see
[[Specification#The 2026-11-15 pass: sizes, baselines, inline styles and spanned tables]].

**The probe.** `tools/obsidian-probe/html-inline-tables.mjs`, Obsidian 1.15.0 in a private
headless sway with its own `XDG_RUNTIME_DIR`, `USER_DATA_DIR` and `CDP_PORT=9365`. Two notes,
both themes, the reading view and Live Preview. Baselines were read by putting a zero-size
`inline-block` beside and inside each element of the rendered DOM; the notes were never edited.
What it settled: the sizes and shifts are Chromium's own rules (`smaller` is 5/6, `super`
raises by a third of the parent's size plus a pixel, `sub` lowers by a fifth plus a pixel), so
one formula covers the body, headings and nesting; every inline `style` property takes effect
in both views, `var(--…)` included; a raw table's grid follows the HTML table model to the
letter (a `colspan` past the last column stops there, `rowspan="0"` runs to the end of its
section); and the caption is as wide as the table, centred, and widens it only by its longest
word.

**What was built.**
- `reading::model`: `InlineStyle` gains `small`, `big`, `color` and `background`, and
  `InlineStyle::script()` answers a run's size and rise as a `Script` (sup, sub, a footnote
  reference, small, big). `<small>`, `<big>` and `<code>` are tags of their own now.
  `InlineCss` reads a tag's `style` (`color`, `background-color` or a `background` colour,
  `font-weight`, `font-style`, `text-decoration`) and `<font color>`; colours go through the
  theme loader's value grammar (`theme::value`), whose named colours grew from 19 to all 148.
  A raw table's cells keep their spans, `place_cells` puts them on the grid, and the block
  carries `HtmlTableExtras` (caption, side, places, column count); a table with neither a
  caption nor a span keeps the old shape.
- The reading view: `rich_at` sets each scripted run as a placeholder of no-break spaces its
  own width (the nearest run of spaces, a hair short or over, `SpaceWidths::nearest`) and
  `math::Overlay` paints the text over it at its size and rise, centred, in the inherited text
  style with the run's highlight. A `Remap` carries offsets between the paragraph's text and the
  laid-out string both ways, so a selection or a click across a `<sup>` (or a formula, which had
  the same drift) lands on the paragraph's own bytes. An inline `style`'s colour and background
  are part of `highlight`. `spanned_table` draws a table with spans as a gpui grid: every cell
  placed by line, columns sized from the one-column cells with a spanning cell's shortfall
  shared over its columns, and a zero-height row pinning each column's width. `captioned` puts
  the caption above or below either kind of table.
- Live Preview: `preview::display_line_scripted` swaps the scripted runs of an inline HTML
  widget for placeholders (`InlineHtml::scripts`), and the editor paints them at the line's
  scale like an inline formula. `<mark>` in a widget is the browser's yellow behind black, and
  the inline `style` applies there too, as the probe showed.
- Export to PDF draws a spanned table's cells in their first column and the caption as a
  paragraph before it.

**Driven.** The release build in a private headless sway over the control socket, with grim,
on a scratch vault holding the probe's two notes, in both themes: the superscripts and
subscripts raised, lowered and smaller in paragraphs, a heading and a list in both views, H₂O
without a gap, the footnote reference raised, every `style` case coloured as in Obsidian's
shots, and the probe's tables with their spans, a three-row cell, both caption sides and the
over-wide and zero spans.

**Traps.** Another agent's drive shared the session scratchpad and drove the app on this run's
socket, so scratch notes and scripts have to live in a folder of the run's own. And
`Table::resolve` was test-only; the inline colours made it public.

**Left.** The line box does not grow around a raised or lowered run (Obsidian's 24 px line is
26.33 px with a `<sup>` and 28.17 px with a `<sub>`): a gpui paragraph has one line height.
Nesting draws one level (`<sup><sup>` is one superscript, not 11.1 px and two shifts). `<kbd>`
and HTML `<code>` stay at the text's size rather than 14 px, `<samp>` and `<tt>` are not
monospace, and `var(--…)` colours and every other `style` property are dropped. The caption
widens its box to its longest word but not the table under it. A right-to-left paragraph keeps
its scripted runs at body size (`RtlText` has no placeholders), and Live Preview's `cm-footref`
(12.8 px, raised 5.5 px) is still drawn at body size. Obsidian's cells have a minimum width (a
one-letter column is 54.9 px) that neither Scoria's Markdown nor raw tables apply; that is an
older gap, noted here because the probe measured it.

### Canvas embeds, the audio player and video, 2026-11-15

Two rows of the manual's differences page ("A canvas embedded in a note", "Audio and video
players"), probed first, then built. See [[Specification#Observed canvas embeds, audio and video, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/embeds-media.mjs`, Obsidian 1.15.0 in a private headless
sway with its own `XDG_RUNTIME_DIR`, a dead session bus, `USER_DATA_DIR` and `CDP_PORT=9355`;
the media fixtures were made by ffmpeg 8.1.3 (`MEDIA_DIR`). What it changed: the brief assumed
an embedded canvas is a live, read-only canvas viewport, and it is not — it is a static SVG
minimap of the cards' outlines and edges under the file's name, and a click anywhere on it opens
the canvas. The geometry was read off the SVG (`viewBox`, every `rect` and `path`, the computed
paint in both themes) and three more canvases pinned the margin (5 % of the longer side), the
edge width (`sqrt(0.1 × longer side)`) and the control points (the canvas view's reach, without
its inset). It also found that Obsidian draws no picture for a canvas holding an edge with no
recorded side, which Scoria does not copy. Audio is Chromium's `<audio controls>`; every one of
the eight audio extensions played, and Theora was the one video codec that did not.

**What was built.**
- `scoria-canvas::minimap`, no gpui: `Minimap::of(&Canvas)` (the view box, groups, edges, cards,
  the edge width), `fit` (`xMidYMid meet`) and `picture_height`; seven tests hold the probe's
  own numbers.
- `scoria-audio::player`, no gpui: `Source` opens a file with symphonia 0.5 (MP3, WAV and ADPCM,
  FLAC, Vorbis, AAC in MP4/M4A/3GP, the Ogg, Matroska and WebM containers) and decodes Opus,
  which symphonia demuxes but cannot decode, with `opus-decoder` 0.1.1 (MIT OR Apache-2.0, pure
  Rust, no unsafe, one dependency); it drops Opus's pre-skip, seeks accurately and falls back to
  decoding forward from the start where a container cannot seek. `Engine` sits between a worker
  thread that decodes half a second ahead (resampled linearly to the device's rate, channels
  remixed) and the cpal callback: play, pause, seek, volume, mute, the position, the end (paused
  at the length, as `<audio>` stops; play again starts over). `Player` is the engine with its
  worker and a cpal output stream in any of f32, i16, i32, u16. `probe` reads the length
  without decoding (adding packet durations up when the container does not say).
  `opus-decoder` shifts a `u8` past its width on some CELT bands, which panics with overflow
  checks on: the workspace turns them off for that crate in the dev profile (release wraps,
  which keeps the low bits as libopus does), and the decode runs under `catch_unwind` so a bad
  packet loses that packet, not the player.
- `scoria-audio::video`, no gpui: the picture size (turned by the track matrix), length and
  codecs from MP4/QuickTime boxes (skipping `mdat` wherever it sits; QuickTime's second `hdlr`
  in `minf` caught by the drive), Matroska/WebM elements (unknown-size clusters included), or a
  Theora header; `codec_name` turns `avc1` and `V_MPEG4/ISO/AVC` into "H.264".
- The app: `EmbedKind::Canvas`, `Audio` and `Video` in the reading model (the canvas read and
  reduced to its minimap when the note is built; media read nothing), drawn by the reading
  renderer's embed dispatch, which is Live Preview's too. `canvas::minimap` draws the title row
  and the picture (quads for the cards, the stroke centred on the edge as SVG's is; gpui paths
  for the edges); a `.canvas` file card on a canvas draws the picture filling the card. `media`
  keeps one entry per file in an app-wide registry: the header read on the background executor,
  and once played, the `Player`; the controls are built where gpui hands the element an `App`
  (a small deferring element, as the PDF embed's frame does), and the windows are redrawn four
  times a second while anything plays. An audio or video file in a tab is its own embed, the way
  an image is; its leaf is Obsidian's (`audio` with `lucide-file-audio`, `video` with the plain
  file, the title without the extension). A dangling `![[Missing.canvas]]` says "is not created
  yet. Click to create." and the click now makes `Missing.canvas`, not `Missing.canvas.md`
  (OBSERVE: what Obsidian writes for that click). Six Lucide icons were added (`play`, `pause`,
  `volume-2`, `volume-x`, `file-audio`, `film`).

**Video: why there is no player.** Searched 2026-11-15, crates.io:

| Codec | Pure-Rust decoder | Licence | First published | Note |
| --- | --- | --- | --- | --- |
| H.264 | `rust_h264` 0.6.1; `rusty_h264-decoder` 0.17.2 | MIT/Apache-2.0; BSD-2-Clause | 2026-04; 2026-06 | the second claims Baseline, B-slices and most of High, bit-exact against OpenH264 |
| H.264 | `openh264` 0.9.10 | BSD-2-Clause | — | compiles Cisco's C++ source: not pure Rust, and the H.264 patent licence covers only Cisco's own binary |
| HEVC (phones' `.mov`) | `rust_h265` 0.4.1 | MIT/Apache-2.0 | 2026-04 | Main and Main 10; widely pulled in by HEIC decoders |
| AV1 | `rav1d` 1.1.0 | BSD-2-Clause | 2025 | a port of dav1d; its speed is assembly that needs nasm, the Rust fallback is slow |
| VP9 / VP8 | `vp9dec`, `rusty_vp9`; `vp8-decoder` | MIT; Apache-2.0; MIT/Apache + BSD-3 | 2026-07; 2026-11 | — |
| Containers | symphonia 0.5 `isomp4`/`mkv` (no video track parameters until 0.6's experimental video codecs), `matroska-demuxer` 0.8.1, `mp4parse` 0.17 | MPL-2.0; MIT/Apache/Zlib; MPL-2.0 | — | — |

A path exists on paper — H.264 and HEVC cover what phones and cameras write — but every
pure-Rust decoder for them is under eight months old and from one author, with no record yet on
real files, and a player needs more than a decoder: B-frame reordering, YUV to RGBA for every
frame and its upload to gpui, audio and video kept in step, seeking to keyframes. That is a
project of its own and not a credible one yet, so the fallback was built: a card with the name,
`320 × 240 · 0:03 · H.264 / AAC · 46 KB`, and "Open in default app" (gpui's `open_with_system`).
No webview and no system ffmpeg. Worth revisiting when `rust_h264`/`rust_h265` have a year
behind them and symphonia 0.6 reports video tracks.

**Tests.** `scoria-canvas`: seven `minimap::tests`. `scoria-audio`: `player::tests` (the clock,
a WAV decoded whole and seeked, remixing, resampling in blocks with no step at the joins, the
engine through play/pause/volume/mute/seek/the end, a seek kept within the file, unreadable
files), `video::tests` (codec names, synthetic MP4 with `mdat` first, a turned matrix and
QuickTime's second `hdlr`, synthetic WebM with an unknown-size cluster, audio-only and junk),
and `tests/formats.rs` over real files in `tests/data` (half a second of 1 kHz by ffmpeg 8.1.3:
`-f lavfi -i sine=frequency=1000:duration=0.5` as MP3 22.05 kHz 32 kbps, FLAC 16 kHz, Vorbis
22.05 kHz q0, Opus 48 kHz 24 kbps, AAC in 3GP 16 kHz, Opus in WebM, IMA ADPCM WAV 8 kHz, and
64 × 48 `testsrc` clips as H.264 MP4, VP9 WebM and Theora Ogg): every format's length and
pitch, a seek into each within 40 ms (Vorbis loses its first block after a seek, 34 ms), the
recorder's own `.m4a` decoded at 1000 Hz, and the video probe against ffmpeg's files. The app:
the minimap embed's name and height (438 px at 700 wide, 129.9 for the wide canvas, as observed),
an empty or broken canvas as the title alone, the model's three new kinds, the leaves, the
size and facts strings. The gate: 71 test binaries, 1,713 passed; clippy clean.

**Driven.** The private headless sway, the release build on a scratch vault, the socket, and ALSA
pointed (`ALSA_CONFIG_PATH`) at a `file` plugin over `null`, so nothing reached a speaker. Seen:
the board's minimap in reading view and Live Preview, its colours and its curve matching
Obsidian's screenshot; a click on the picture (Live Preview) and on the title (reading view)
opening `Board.canvas` in the tab; the nested embed; `Self.canvas`'s card drawing its own
minimap; the edges canvas drawn where Obsidian draws nothing; the empty canvas as its title;
the missing one's line. Nine audio embeds reading `0:00 / 0:03`; play showing pause and the bar
moving, then the end; the file the ALSA plugin wrote held 144,000 frames of 440 Hz at 48 kHz
stereo f32 — the 44.1 kHz WAV, resampled; a press on the bar before any play seeking to
`0:01` with the caret left at line 1 in Live Preview; mute. The video embeds and a `.mov` tab
as cards with their facts.

**Left.** Space to play and pause, the volume slider and playback speed; a player per embed
rather than per file; the audio tab's full width (it sits in the readable column); the
null device is not paced, so playback in the drive ran faster than real time and the timing on a
real device was not watched; macOS and Windows output untried; what Obsidian writes when the
missing-canvas line is clicked; a video player.

### Mermaid diagrams, 2026-11-15

A ```` ```mermaid ```` fence showed as plain code. Probed first, then built on a dependency
rather than a parser of our own. See [[Specification#Observed Mermaid diagrams, Obsidian 1.15.1]].

**What Obsidian runs.** Not Mermaid: since 1.15 Obsidian bundles **Pele** (`lib/pele.min.js`,
"Pele 1.13.0 | MIT License" in 1.15.1), its own Mermaid-compatible renderer. That decided the
reference: the target is Pele's numbers, not Mermaid's.

**The choice.** Searched crates.io and GitHub. `merman` (MIT/Apache, used by Zed) and
`mermaid-little` port Mermaid itself (12.3 and 11.14) and write SVG; `mermaid-rs-renderer`,
`mermaid-render`, `ferrigura` are independent layouts; `flowmaid` is GPL. **`limu` 0.2.1**
(MIT, standard library only, github.com/firede/limu-rs) is a port of Pele itself, follows Pele
1.13.0 exactly, holds its tests to Pele's output number for number through pele-oracle's
fixtures, and stops at a *scene* — shapes, paths and text runs — with a `Measurer` trait for
text and a `Canvas` trait for drawing: the architecture `scoria-math` has, already built, for
33 diagram types. Writing our own would have meant porting the same 115k lines to reach what
limu has. Pinned with `=0.2.1` (0.x). `rustybuzz` (already in the tree through krilla)
measures text; `lyon` (already in through gpui) names stroke caps and joins.

**What was built.**
- `crates/scoria-mermaid` (no gpui): `render(source, max_width, theme)` lays a fence out with
  limu, measuring text with rustybuzz in the Inter the app bundles (`set_fonts`, bold at
  SemiBold, as Obsidian's `--bold-weight` 600), and draws the scene through a recording
  `Canvas` into a drawing list: filled and stroked paths (rotations applied to the points) and
  anchored text runs of spans, colours settled from a `Theme` whose fields are Obsidian's
  `--mermaid-*` variables. Cached on source, whole-pixel width and theme; an error is cached
  with Pele's message.
- `crates/scoria/src/mermaid.rs`: the theme mapped from Scoria's tokens; `DiagramElement`, a
  gpui element measured through `request_measured_layout` so the diagram is laid out for the
  width it is given and shrunk to it when still wider; paths through `PathBuilder` (non-zero
  fill, lyon stroke options, dashes), text shaped with `shape_line` in the interface face and
  set from each run's anchor; the error as mono text at 0.8 em in `--text-error`.
- Reading view: the code-block arm draws a `mermaid` fence as the diagram (no band, no copy
  button, 6 px under it). Embeds and hover previews share that renderer. Live Preview: a
  `mermaid` fence is a widget (`build_widgets`) with the **Edit this block** button the base
  embed has.
- Export to PDF: `scoria-export` lays a fence out at the column's width and emits its paths and
  glyph runs (dashes solid); an error prints in the error colour.

**Tests and fidelity.** `crates/scoria-mermaid/tests/data/obsidian-1.15.1.json` is the probe
reduced by `tools/obsidian-probe/mermaid-fixture.py`. `tests/obsidian.rs` lays out all 24 cases
and compares: every error message byte for byte; diagram sizes — 10 of 21 diagrams exact,
flowcharts and sequence diagrams within 3 px (e.g. flow-td 185×489 vs 184×489, sequence 545×419
vs 542×419), the rest within 11 (ER, whose capitals gather the most); node boxes within 5.5 px
for flowcharts and sequence diagrams; text centres within 6 px; the colours of nodes, edges and
text in both themes; and the six narrow-column layouts. The residual is the face: Scoria's
static Inter 4.0 against Obsidian's InterVariable at optical size 16 differ by up to a pixel a
word ("Rethink" 56.2 vs 57.2). The one larger gap is a label with 日本語, a line taller in
Obsidian (its fallback face's line box). Plus five unit tests in `scoria-mermaid`, one in the
reading model, one in the export.

**Driven.** The release build in the private headless sway over the control socket: flow-td,
sequence, sequence-full (Live Preview, with the button), class, gantt, a syntax error and an
embed, compared by eye with Obsidian's captures of the same notes — the same shapes, places and
colours.

**Left.** `click` links and tooltips (limu keeps them in the scene; nothing hit-tests them);
icons (`fa:`) and images in nodes; a halo under text and rotated text (gpui cannot stroke or
turn glyphs; an axis title would draw level); dashes in the PDF; the CJK line height; and
measuring in InterVariable, which would close most of the pixel gap.

### PDF selection, spreads, themes and passwords, 2026-11-15

The PDF viewer's last pieces: its text, the two-page spreads, "Adapt to theme" and an encrypted
file. Probed first, then built. See [[Specification#Observed PDF text selection, Obsidian 1.15.0]]
and [[Specification#What building PDF selection settled, 2026-11-15]].

**The probe.** `tools/obsidian-probe/pdf-selection.mjs`, Obsidian 1.15.0 in a private headless
sway with its own runtime dir and bus, `USER_DATA_DIR` and `CDP_PORT=9356`; nine steps, several
re-run with `ONLY_STEPS`. What decided the design: a `#selection=a,b,c,d` link counts pdf.js's
`getTextContent()` items, empty `hasEOL` items included and marked content left out, so the
numbering only matches if the items are cut where pdf.js cuts them; the run recorded every item of
a hand-written file built to exercise each way two text runs meet, and of the tagged typst file.
Also: the selection menu has the three copy rows and nothing else (no highlight colours), a
selection over two pages offers Copy alone, `Ctrl+A` does nothing, a followed link marks the text
in yellow and leaves the window's selection empty, `&color=` is ignored, Adapt to theme turns HSL
lightness over and leaves images alone (read back from the canvas), and a locked file shows an
in-view password field rather than a modal. Two harness traps: a click on an internal link in the
reading view sometimes did nothing (the script clicks twice, then falls back to `openLinkText`),
and the Display options button sometimes needed a second click after a theme change.

**What was built.**
- `scoria-pdf`: `Document::text_items` (`items.rs`) cuts pdf.js's items from hayro's glyph runs and
  marked-content events, each with its characters' edges, baseline and size;
  `Document::open_with_password`; `Document::render_with` and `Theming` (`themed.rs`), which
  renders over transparency, turns lightness over outside the images' placement boxes and lays the
  page on the ground colour; `Subpath::selection`. `tests/probe.rs` holds the crate to pdf.js's
  recorded items for both files (strings, `hasEOL`, positions within half a point), the two
  encrypted files with the right and a wrong password, and the canvas samples of Adapt to theme;
  the probe's PDFs are committed under `tests/fixtures/probe-*`.
- `crates/scoria/src/pdf/selection.rs`: hit testing, words, page ranges, the selected text, the
  copy and quote strings, and a link's `selection=` both ways, with unit tests on the observed
  strings.
- The view (`pdf/view.rs`): a drag, a double click and a triple click select; the selection is
  drawn as accent boxes at the text layer's 0.2; `Ctrl+C` copies; a right-click on a selection
  opens Copy / Copy as quote / Copy link to selection (Copy alone across pages), and the workspace
  writes the link with the file's link path (`PdfEvent::CopyLink`). `Workspace::scroll_to_subpath`
  now hands a `selection=` to `PdfView::go_to_selection`, which waits for the page's text, marks the
  range in yellow with a 4 px pad and lands its first line 37 px down. Two-page (odd) and (even)
  lay the pages in centred rows and fit two pages across; the spread is remembered with the page
  for the session. Adapt to theme is an app-wide toggle (`pdf::documents::AdaptToTheme`) that the
  leaf, its thumbnails, the embeds and the canvas cards all follow; the page cache keys renders by
  it. A locked file shows the lock, the two lines and a masked field that has the keyboard; Enter
  tries the password on the background executor, a refusal says "Invalid password", and a password
  that worked is kept for the session. `documents.rs` also reads and caches each page's text items
  in the background. `rectangle-vertical-double` (Obsidian's own icon name) and Lucide's `lock`
  joined the bundled icons.

**Driven.** The release build in the private sway over the control socket, grim for the pictures:
a drag over three lines selected `Hello world\nKern ed\nWide `, the right-click menu showed its
three rows; `open` of `doc.pdf#page=2&selection=8,0,8,17` landed on page 2 with `This is page two.`
marked; Two-page (odd) put pages 1 and 2 side by side at 0.42; Adapt to theme drew the pages on
`#1C1C1C` with light text; `locked.pdf` showed the prompt with the field focused, `wrong` gave
"Invalid password", `secret` opened five pages; a double click took `world`, a triple click item 23,
`First wrapped line of a paragraph that goes on`, the item Obsidian numbers 23. The clipboard of the
headless session takes no writes, so the copied strings are held by the unit tests instead.

**Left.** The landing margin's origin; the embeds' own selection, spreads and Display options menu
(the embed's chevron stays inert); whether thumbnails recolour; a find match's highlight; Adapt to
theme surviving a restart.

### Paste and drop, 2026-11-15

What a paste or a drop does in the editor: probed first, then built. See
[[Specification#Observed HTML paste and file drops, Obsidian 1.15.0]] and, for the attachment
names, [[Specification#Observed attachment paste behavior, Obsidian 1.14.4]].

**The probe.** `tools/obsidian-probe/paste-html-and-drops.mjs`, Obsidian 1.15.0 in a private
headless sway with its own `USER_DATA_DIR` and `CDP_PORT=9351`. HTML goes on Electron's
clipboard with `clipboard.write({ html, text })` and a real Ctrl+V reads it back; files go on it
as a `text/uri-list` buffer; drops are `Input.dispatchDragEvent` at a point found with
CodeMirror's `coordsAtPos`. Three passes: the first lost its later paste steps (a `setViewState`
mode switch leaves the keyboard off the editor, so every Ctrl+V after it reached nothing — click
into `.cm-content` before each paste), the second re-ran them, the third added fifteen fixtures
to settle `ol start`, link escaping, table cells, inline code with markup and CRLF. `wl-copy`
from the probe never reached Obsidian (the compositor hands the selection to a focused client
only), so every clipboard in the run is Electron's own. What surprised: Ctrl+Shift+V is the
plain paste and an HTML-only clipboard then pastes nothing; inline code converts the markup
inside it; a table cell's line breaks become `<br>`; a file already in the vault is dropped at
the **caret**, not the pointer, and the caret then jumps to the pointer; and the editor itself
renumbers a pasted `<ol start="5">` that follows another list.

**Built.**

- `crates/scoria-paste` (no gpui): `html::to_markdown`, the converter, parsing with html5ever
  (the WHATWG parser, pure Rust, MIT/Apache-2.0; new to the tree with `markup5ever_rcdom`, its
  reference DOM) and writing Markdown by the observed rules — a whitespace pass first, then a
  walk that joins blocks at two newlines at most. It is held to all 51 probe fixtures
  (`tests/obsidian-html-paste.json`, html beside the editor text Obsidian held), plus unit
  tests for code spans, fences, joins and destinations. Two fixtures record the conversion
  rather than the editor's text, with the observed text and the reason beside them (the
  renumbered list, and a table the Live Preview table editor had padded). `attachment` names
  what is saved (`Pasted image <local yyyyMMddHHmmss>.png`; a file keeps its own name) and joins
  several embeds; `clipboard` decodes a `text/uri-list` into paths and clipboard text by its
  byte-order mark.
- The editor: Ctrl+V reads files, then an image, then HTML (while `autoConvertHtml` is on),
  then text; Ctrl+Shift+V and the menu's **Paste as plain text** read the text only. Files and
  images go to the workspace as `EditorEvent::Attachments`; it saves them through the existing
  `add_attachment` / `import_attachment` (now also sending an `attachmentFolderPath` that names
  a file to the root, as `Blocker.md` showed in 2026-10-18), and the editor writes the embeds as
  one undo step: at every cursor for a paste; for a drop, the copied files at the drop point and
  the in-vault ones at the caret. A clipboard image that is not PNG is re-encoded as PNG with
  `image`, since every clipboard image reaches Obsidian as one; an SVG keeps its bytes.
- The clipboard on Linux. gpui's (the pinned Zed commit's `gpui_linux`) reads `text/plain` and
  the image types only, on both Wayland and X11, and keeps its data offer private. A second
  Wayland connection cannot read the selection without data-control, and a patched gpui means a
  fork of the pin, so `crates/scoria/src/clipboard_extra.rs` asks the desktop's own tools —
  `wl-paste --list-types` / `wl-paste --type T` under Wayland, `xclip -selection clipboard -t
  TARGETS|T -o` under X11 — for `text/uri-list` and `text/html`, with an 800 ms deadline per
  call. gpui's own offer (`pid/<pid>` in the type list) is skipped, since asking this process
  for it from a tool would wait on the thread that asks. Without the tools a paste is what it
  was. macOS and Windows read nothing extra yet.
- Drops. gpui hands a file manager's drag over as an `ExternalPaths` drag, but its `on_drop`
  asks whether the element is hovered, and after any keystroke nothing is: a platform drop is
  not pointer input, so the keyboard modality survives it and every drop after typing was
  ignored. The editor follows the drag with `on_drag_move` (not hover-gated) and catches the
  release in its own mouse-up listener by bounds.
- The control socket's `drop` method sends a platform file drop (enter, hover, release) at a
  window point, which is how the drops were driven.

**Driven.** The release build in the private sway on a scratch vault with
`attachmentFolderPath: "Attachments"`, the clipboard set with `wl-copy` and a virtual keyboard
held by `wtype` so the window had the selection. In Source mode and Live Preview: copied HTML
(a heading, marks, a link with a space, a nested list) pasted as Obsidian writes it; a
`text/uri-list` of two files pasted `![[photo.png]]\n\n![[notes.txt]]` and copied both; an
`image/png` pasted `![[Pasted image 20261115195041.png]]`; one Ctrl+Z took each back and left
the files; two files dropped on `line |one` wrote `line ![[photo.png]]\n\n![[notes.txt]]one`
with the caret after; `Inside.png` from the vault dropped there went in at the caret instead;
both at once matched Obsidian's mixed drop. `wl-copy -t text/html` also offers its bytes as
`text/plain`, so a Ctrl+Shift+V of it pastes the HTML source: that is the tool, not Scoria.

**Left.** Text or HTML dragged from another app (gpui has file drops only); paste and drop in a
canvas and in an editing page preview; the extra formats on macOS and Windows; and the editor's
renumbering of a pasted list that continues another.

### Window zoom, always on top and app reload, 2026-11-15

The last ids a desktop clone can run. Five run now — `window:zoom-in`, `window:zoom-out`,
`window:reset-zoom`, `window:toggle-always-on-top` and `app:reload` — and 210 of the 244 do;
the other 34 are Obsidian's mobile, service or retired ids, each in the table below. See
[[Specification#Observed app reload and the last unregistered ids, Obsidian 1.15.0]] and
[[Specification#Window zoom]].

**The probe.** `tools/obsidian-probe/commands-reload.mjs`, Obsidian 1.15.0 in a private headless
sway with its own data directory (`USER_DATA_DIR`, `CDP_PORT=9357`) and Node's inspector on the
main process for the menu. Three answers: the registry, read again on 1.15.0, has none of the
caret, clipboard, undo, toolbar or `-duplicate` ids and no `markdown-importer` plugin, which
settles the lead's question about them (they stay out, see below); the View menu's Zoom In / Zoom
Out / Actual Size carry `Ctrl+=` / `Ctrl+-` / `Ctrl+0` and step exactly as the commands do; and
`app:reload` keeps the layout, popouts, search query, zoom and font size, re-reads the config
(a snippet enabled from outside took effect), and loses the caret, scroll, history and an edit
made inside the autosave's two seconds. Trap: a data directory without `"updateDisabled": true`
updates itself — the second run came up as 1.15.1, and was redone on 1.15.0. `run-block.sh` only
writes that key on macOS.

**The zoom.** gpui keeps a window's scale factor to itself, and Scoria paints in logical pixels,
so the zoom goes one layer down: `crate::zoom::ZoomPlatform` wraps the platform `main.rs` starts
gpui on, and each window it opens is a `ZoomWindow` that delegates everything but reports the
display's scale × 1.2^level, a content size divided by the factor, and every pointer position
(and pixel scroll delta, and drop position) divided by it on the way in — Chromium's
`devicePixelRatio`, which is what Obsidian's zoom is. gpui then lays out a smaller logical window
and rasterizes text and paths at the larger scale, so every surface zooms, sharp, with nothing
in the views knowing. A step is `Window::bounds_changed`, which re-reads both. Half a level a
press, −2.5 to +3, on the vault window wherever the command runs; the level is written to
`window/<vault id>.json` under Scoria's configuration folder (`{"zoom":1}`, the key and name of
Obsidian's window file, never Obsidian's folder) and read back when the vault opens.
`secondary-=`, `secondary-shift-=`, `secondary--` and `secondary-0` run the commands as the
menu's accelerators, bound in the Workspace context so a canvas or the graph keeps its own
zoom keys. The client frame's resize edges now measure the window in the zoomed pixels
(`zoom::window_size`). Left: the IME's caret rectangle is asked of gpui's private
`PlatformInputHandler`, which the wrapper cannot reach, so a composition window opens off by the
factor; popouts are never zoomed (a recorded popout `zoom` is still kept, not applied), and
after a reload Obsidian's popout took the vault window's level, which Scoria's does not.

**Always on top.** The wrapper also holds each window's native handle, so the call is the
desktop's own: a `_NET_WM_STATE` client message adding or removing `_NET_WM_STATE_ABOVE` on X11
(x11rb's pure-Rust connection), the window's level (`NSFloatingWindowLevel`) on macOS, and
`SetWindowPos(HWND_TOPMOST)` on Windows. Offered only in a popout that is not maximized; nothing
written. Wayland has no protocol for it, so there the command says "This desktop does not let a
window keep itself on top". X11 was driven under Xvfb with openbox: six runs alternated
`_NET_WM_STATE` between `_NET_WM_STATE_ABOVE` and empty on the popout, and the vault window was
never touched. The first cut closed its connection straight after the flush, and about one
message in three never reached openbox; the send is now checked, a round trip. The macOS and
Windows calls compile only on their targets and have not been run.

**App reload.** `reload_app` defers to the vault window (the groups it makes belong to that
window), takes `layout_json`, drops the pending autosave and the note in hand, closes every group
and popout through `forget_vault` (`leave_vault` less `on_quit`'s writes), clears the history and
loads the vault again; `set_state` then rebuilds the command registry and keys and applies the
kept layout instead of `workspace.json`. Driven headless: two groups and a history before, the
same two groups and an empty history after, an `X` typed just before the command absent from
the file and the view, and an `accentColor` written into `appearance.json` from outside drawn.
That drive found an older fault: `set_system_dark` runs before the vault is read and so rebuilt
nothing, and a light desktop opened Scoria dark until something reloaded the theme; `set_state`
now rebuilds the theme every time.

**Left out, and why.** The 34 ids that do not run:

| Ids | Why |
| --- | --- |
| `editor:copy`, `editor:cut`, `editor:paste`, `editor:undo`, `editor:redo` | not registered on a desktop (1.15.0 registry); the mobile toolbar's. On a desktop these are the editor's own keys and the Edit menu's roles, which Scoria's editor already has. (2026-12-11, issue #56: the three clipboard ids now run by id, each doing what its key does, and stay out of the palette for want of a desktop name) |
| `editor:go-start`, `editor:go-end`, `editor:move-caret-up`, `-down`, `-left`, `-right` | not registered on a desktop; the mobile toolbar's caret buttons |
| `editor:configure-toolbar`, `editor:toggle-keyboard` | not registered on a desktop; the mobile toolbar and keyboard |
| `mobile:quick-action` | registered on a desktop but its check never passes there: mobile only |
| `app:show-tab-switcher` | not registered on a desktop (1.15.0, and the 2026-11-09 probe) |
| `editor:table-row-duplicate`, `editor:table-col-duplicate` | not registered: 1.12's names for `editor:table-row-copy` and `-col-copy`, which run |
| `markdown-importer:open` | not registered and no such internal plugin; the Format converter lives on only as `app:migrate-frontmatter`, which runs |
| `publish:open-in-live-site`, `publish:publish-file`, `publish:view-changes` | Obsidian Publish, a paid service |
| `sync:open-sync-log`, `sync:open-sync-view`, `sync:setup`, `sync:view-version-history` | Obsidian Sync, a paid service |
| `webviewer:open`, `webviewer:search`, `webviewer:focus-address-bar`, `webviewer:open-history`, `webviewer:save-to-vault`, `webviewer:toggle-reader-mode`, `webviewer:zoom-in`, `webviewer:zoom-out`, `webviewer:zoom-reset` | the Web viewer needs a web engine, which Scoria does not have |

**Tests.** `zoom::tests` (4): the factor table to four places, the half steps and both limits
over 20 and 40 presses, the window file (another key kept, a whole level written as an integer,
a hand-written 9 held to 3, nothing in the vault), and a pointer position shrunk by the factor.
`the_observed_app_and_window_commands_are_runnable` now holds the five ids runnable and
`app:show-tab-switcher` out. The gate: 70 test binaries, 1,689 passed, 694 in the app's bin.

### Spellcheck, 2026-11-15

The `spellcheck` setting and `editor:toggle-spellcheck` already wrote Obsidian's bytes; now they
check. Probed first, see [[Specification#Observed spellcheck, Obsidian 1.15.0 (installer build 1.13.7)]].

**The probe.** `tools/obsidian-probe/spellcheck.mjs`, Obsidian 1.15.0 in a private headless sway
with its own data directory and CDP port 9353. Two harness traps cost most of the time: the
renderer had no dictionary at launch (every word read as correct) until the session's checker
was switched off and on and the page reloaded, and only *typed* text is ever squiggled, so every
word-rule step types its text first and then right-clicks each word. What surprised: digits and
capitals exempt nothing (`zorp42`, `MISPELED` are flagged); a joined word (`foo.bar`,
`rock'n'roll`) passes when its parts do; the wikilink target and raw HTML attributes are checked
while tags, URLs, code, math and the whole frontmatter are not; the languages live in local
storage (`spellcheck-languages`), not in `app.json` as Scoria's config type had guessed; and the
Spellcheck row carries a cog that opens the custom dictionary.

**The checker.** `scoria-spell`, no gpui, on [spellbook](https://crates.io/crates/spellbook)
0.4 (MPL-2.0, used unmodified): pure Rust, reads Hunspell `.aff`/`.dic`, checks and suggests the
Hunspell way. Chosen over zspell (suggestions behind an unstable flag, no stated licence on
crates.io) and the native wrappers (spellkit, hunspell, hunspell-sys: C hunspell or the
platform checker). MPL-2.0 is already in the tree (option-ext).

**The dictionaries.** `en-US` is bundled: SCOWL's `en_US` (size 60, 2020.12.07, from the
`dictionary-en` package), the dictionary Chromium's own `en-US` is built from, under SCOWL's
permission notice with Ispell's BSD and WordNet's licences (all permissive, kept beside it as
`crates/scoria-spell/dictionaries/en_US/LICENSE`). The GPL-licensed `en_US` spellbook ships for
its tests was not used. Other languages come from the desktop's Hunspell folders — `$DICPATH`,
`$XDG_DATA_HOME/hunspell`, each `$XDG_DATA_DIRS/{hunspell,myspell}` (NixOS profiles included),
`/usr/share/hunspell`, `/usr/share/myspell`; `~/Library/Spelling` and `/Library/Spelling` on
macOS; `%APPDATA%\Microsoft\Spelling\<tag>` on Windows — and first from `dictionaries/` under
Scoria's configuration folder. UTF-8 and ISO-8859-1 files are read. Chromium's `.bdic` files are
a format of its own and are not read.

**What is checked.** `scoria_spell::text::checked_ranges` walks `scoria-markdown`'s tree (the one
parser) for the text Obsidian leaves to the checker, and `for_each_word` breaks it the way
Chromium did; the probe's 60-word line is a unit test (`the_probes_words_are_flagged_as_chromium_flagged_them`)
and every verdict matches Obsidian's. A word still being typed (the caret at its end after a
letter) waits for a space or a move, as Chromium's does.

**The editor.** The check runs in the background parse every edit already pays for, so the
squiggles update with the decorations. The speller remembers each distinct word's verdict and
takes its lock once per note. Measured with `--synthetic 50000 --stress` (4.2 MB, 50,000 lines,
release, this machine): parse mean 308 ms with the check, of which the check is 38 ms (271 ms
with spellcheck off); a typical note costs well under a millisecond. The stress report now
prints the check's share. The squiggle is painted by `crate::spellcheck::paint_line`, its own
module, after the text: Chromium's wave measured off the probe's pictures (`#ff0000`, period
6 px, 5 px tall, bottom on the font box's bottom), only over text shown as typed, so hidden
markup and rendered widgets never carry one.

**The menu.** A right click on a squiggled word selects it and leads the editor menu with up to
three corrections (`lucide-repeat`, section `correction`) or a disabled "No suggestions...",
then "Add to dictionary" (`lucide-folder-tree`); a correction replaces the word as one undo
step if the word is still there. The custom words go to `Custom Dictionary.txt` under Scoria's
configuration folder in Chromium's bytes (the MD5 checksum line included), so the file can be
copied across from Obsidian's data folder; every editor rechecks at once.

**Settings.** The Spellcheck toggle is live and has the cog, which opens a "Spellcheck
dictionary" page of the words with a × each. "Spellcheck languages" is Obsidian's pills, restore
and "+" dropdown, over the languages a dictionary was found for (named as Obsidian names them);
the list is kept in `scoria.json` as `spellcheck-languages`, the default dropping the key.
`AppConfig.spellcheck_languages` (an `app.json` key Obsidian never writes) is gone.

**Driven.** The release build in the private sway over the control socket: the squiggles under
`heding`, `teh`, `recieve`, `seperate`, `liist`, `Untill`, `wrold`, `qzxqzxqzvv` and none under
code, the tag, the URL or the fence; the right click on `wrold` drew world, wold, ---, Add to
dictionary, ---, Add link, ..., with `wrold` selected; picking world wrote it; "Add to
dictionary" on `qzxqzxqzvv` wrote Obsidian's exact bytes and the squiggle went; the cog's page
listed it and its × left `checksum_v1 = d41d8cd98f00b204e9800998ecf8427e`; adding French (a
dictionary dropped in the configuration folder) drew two pills, the restore icon and wrote
`["en-US","fr"]`; the toggle and `editor:toggle-spellcheck` took the squiggles away and back.

**Left.** Text already in a note is checked where the probe's Obsidian only marked what was
typed (deliberate: a checker that finds nothing until you retype is the harness's, or Chromium's,
limitation, not a behavior to copy); the properties view's fields and the title are not
checked; corrections across two languages are interleaved, an order not observed; the
"Spellcheck dictionary" is a page of Settings rather than a modal over it; macOS's system
checker is not imitated.

### Line numbers, indentation guides and right-to-left, 2026-11-15

Three Editor-tab toggles Settings showed and wrote but the editor ignored. Probed first, see
[[Specification#Observed line numbers, indentation guides and right-to-left, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/gutter-guides-rtl.mjs`, Obsidian 1.15.0 in a private
headless sway with `USER_DATA_DIR` and `CDP_PORT=9352`. Nine steps in one run: the gutter's box,
numbers and computed styles in both modes and both themes, its width from 1 to 10 000 lines, the
numbering beside Live Preview's widgets, the fold markers' place, the toggle command, the guides'
spans and `::before` styles in three modes, the lit guide for six carets, and right-to-left in
three modes with the caret walked across Latin, Hebrew and mixed lines. What surprised: the
gutter takes its room out of the text, not the margin; a line's direction never depends on the
setting (each line's own first strong character decides, in the editor and the reading view);
and the guides are drawn on code and continuation lines too, not only list items.

**What was built.**
- `scoria-text::gutter`, no gpui: the gutter's digits and width, a line's indent units (a tab or
  `tabSize` spaces), and the guide the caret lights (`active_guide`: the item's depth on its
  subtree). `scoria-text::bidi`: a line's direction (first strong character, else the line
  above's, else `rightToLeft`), `VisualRow` (caret x and click index among glyphs laid out right
  to left) and `break_rows` (rows broken in logical order). New dependency `unicode-bidi` 0.3,
  already in the tree under cosmic-text, pure Rust, MIT/Apache-2.0: the crate the shaper itself
  reorders with, so the two agree on each glyph's direction.
- `scoria::gutter`: the column split (`columns`), the numbers (interface font, 12 px, tabular
  figures, `--text-faint`, right-aligned, centred on the line's first row), the guide quads, and
  `Chrome` (the three toggles from `app.json`). The editor shifts its text by the gutter and the
  24 px margin and keeps the inline title, the properties block and the footer at the column;
  every text line and every widget but the properties block gets its first line's number; fold
  markers stay with the text. Guides are painted over the runs' backgrounds (a code block's is
  one) and under the text; the lit one in `--indentation-guide-color-active`.
- `scoria::rtl`: right-to-left lines laid out by Scoria. The pinned gpui shapes RTL correctly
  but keeps the glyphs in byte order with falling x, and its wrapping and byte-to-x maps assume
  rising x: a Hebrew paragraph never wrapped (every width measured negative) and ran off the left
  edge, and the caret stood at the wrong end. `rtl_rows` breaks the line in logical order from the
  unwrapped advances, shapes each row on its own and right-aligns it; the editor's `Shaped` maps
  carets, clicks, selections and find matches through it; Home and End are logical, the arrows
  swap on an RTL line, quote bars and fold markers move to the right. `RtlText` does the same for
  a reading-view paragraph or heading; list items and quotes whose first paragraph runs right to
  left put their marker and bar on the right. The reading view draws a guide down each nested
  list under its parent's marker.
- Settings: the three rows lose "not in Scoria yet"; `apply_app_config` and `configure_editor`
  hand the editor and the reading views the toggles, so `editor:toggle-line-numbers` and the rows
  take effect on the next frame.

**Driven.** The release build in the private sway over the control socket, with grim: the gutter
in Source mode (numbers 1-26, the wrapped line numbered once) and Live Preview (none beside the
properties, numbering from 5, the code block's lines numbered), `rightToLeft` moving it right;
the guides in both modes and on code lines, the lit one on the children of the caret's item;
the reading view's nested-list guides; the RTL note in all three modes: Hebrew lines
right-aligned, a 42-word Hebrew paragraph wrapped into four right-aligned rows, a selection across
its rows, clicks along a Hebrew line giving 0, 2, 11, 28, 31 from right to left, and Right on
column 0 going to the line above.

**Left.** Scoria's caret on a line of mixed direction moves by the line's direction, not
visually through each run (Obsidian walked the Hebrew run of an LTR line backwards); a link in a
right-to-left reading-view paragraph does not follow and its text cannot be selected (`RtlText`
takes no clicks; done on 2026-12-24, see
[[#Clicks and selection in right-to-left reading-view paragraphs, 2026-12-24]]); inline math in an RTL reading-view paragraph keeps gpui's path; under
`rightToLeft` the reading view's code blocks stay left-aligned; Scoria's Live Preview tab is
narrower than Obsidian's 36 px unit, so the guide stands a quarter em into the unit (under
Scoria's bullet) rather than 0.85 em; and a wrapped list line's guide stops with its first row,
since Scoria has no hanging indent for the rows after it. The active line's number is drawn like
the rest, as in Obsidian's default theme.

### Slash commands, 2026-11-11

The one core plugin Scoria had not built, and the one with no command id: probed first, then
built on the autocompletion popup. See [[Specification#Observed Slash commands, Obsidian 1.15.0]].

**The probe.** `tools/obsidian-probe/slash-commands.mjs`, Obsidian 1.15.0 in a private headless
sway (`WLR_BACKENDS=headless`, its own `XDG_RUNTIME_DIR` under `/run/user/1000`, its own session
bus, `DISPLAY` unset) with `USER_DATA_DIR` and `CDP_PORT=9347`, so the desktop's Obsidian and its
`obsidian.json` were never touched. Eleven steps; `s09` and `s10` were re-runs with
`ONLY_STEPS=s00|s01|s09` (the plugin is off in the fixture and `s01` turns it on by its toggle).
What surprised: the plugin has nothing of its own — no options, no tab, no command, no file —
and is the palette's list in an editor popup; the rows close rather than say "No match found"; a
space ends the query; Up and Down **wrap**, where the link popup's clamp; Tab does nothing; one
undo takes back the command and the removal of the `/query` together; and a command run from it
is not one of the palette's recent ones. The palette's own empty query, read on the way, is by
name, not by registration order as Scoria's had it. And the run turned up a toggle difference
that has nothing to do with slashes: a bare caret that takes the word (`/bold` before `Hello`)
stays a caret in Obsidian, where Scoria left the word selected.

**What was built.**
- `scoria-suggest::slash`, no gpui: `slash_trigger` (the last `/` before the caret, at a line start
  or after whitespace, no whitespace after it), `slash_accept_edit` (the `/` through the caret
  out, the caret at the `/`), `rank_commands` (pinned in the file's order, then recent, then
  `name_order`, which reproduces Obsidian's hundred-row list exactly; a query fuzzy matched, score
  then length then name) and `slash_rows` (at most 100, as `Item::Command` suggestions carrying
  the id and hotkeys). The command palette now ranks with `rank_commands` too, so the two lists
  cannot drift, and its pins keep `command-palette.json`'s order.
- The editor: `update_suggest` falls through to `update_slash` when no link or tag query is open
  and the plugin is on. The first `/` emits `EditorEvent::SlashCommands`; the workspace answers
  on the next frame (`pending_slash`, since the check callbacks need the window) with what
  `can_run` lets the palette list, and the editor filters that on every keystroke. Enter or a
  click takes the `/query` out and emits `EditorEvent::RunCommand`; the workspace runs it without
  recording it as recent, then `finish_slash_command` merges the removal and the command's edits
  into one undo step (`merge_undo_from`). Tab is swallowed, Shift+Enter closes and is a newline.
- `scoria::suggest` draws the slash box to the probe's measurements: 31.5 px rows and a 1 px gap,
  15 px text, hotkey pills, 6 px padding, radius 8, at most 500 × 300, 5 px under the line, left
  at the `/`; the width is estimated from the longest row. `SuggestState::slash` wraps the arrows
  and pages by 8.
- Settings: the Core plugins row was already there (Obsidian's name, description and place);
  it is now the one core plugin row Scoria honours, read by `apply_app_config`.
- `scoria-text`: a bare caret that takes the word stays a caret, moved with the text, both ways
  (`a_toggle_with_no_selection_takes_the_word_under_the_caret`).

**Tests.** `crates/scoria-suggest/tests/slash_commands.rs` holds the probe's own rows in
`data/slash-rows-1.15.0.json` (the palette's 150 names, the first 100 rows of `/`, ten queries):
the empty query's order exactly, the rows kept by nine queries, the order of four of them, the
trigger matrix, pinned and recent ordering, 21 accepted rows' bytes and carets through
`TextBuffer`, the one-step undo, and `/bo|ld`. Plus seven unit tests in `slash.rs` and two in
`scoria::suggest` (the wrap and the page).

**Driven.** The private headless sway, the release build on a scratch vault with
`slash-command: true`, over the control socket with `keys` (grim for the pictures): in Source mode
and Live Preview, `/` opened the box under the `/` with the hundred rows by name and the
session's recent command on top; `/ta` bolded the matched letters and drew the hotkeys as pills;
Up wrapped to the last row and Down back to 0; Tab left `/ta`; Escape closed it with `Hello /ta`
kept, and `b` reopened it on `tab`; `/bold` Enter wrote `Hello ****` with the caret at 8, and two
Ctrl+Z gave `Hello /bold` then `Hello `; `/table` on the line after `Intro` wrote the table;
`hello/` and `/ ` opened nothing; `/palette` Enter opened the palette with `Text ` left; `/bold`
before `Hello` wrote `**Hello**` with the caret at 2. With `slash-command: false`, `/` opened
nothing.

**Left.** The order inside a query where Obsidian's scores tie differently (`/bold`, `/toggle`,
`/ta`); the box's exact width; the popup in an editing page preview; and the "Not settled" list.

### Page preview, step 4, 2026-11-11

The probe's `s11` went back for what the first pass skipped, with Obsidian on the Mac again
(`ONLY_STEPS=s11`, merged into the same results file): the File properties view, a base's table, a
graph node, a second link while a popover is up, and a click on a missing note's popover — see
[[Specification#Observed page preview, Obsidian 1.15.0]], "More sources" on.

**Bases.** The table's file name cell wraps its text in `hover_row`, and `BasesView` emits
`BasesEvent::Hover`; the workspace finds the group the view is in (an embedded base's is the
active group's) for the window. The text takes a 17 px line box, the height of Obsidian's inline
span, so the popover hangs where Obsidian's does; the cell centres it, so nothing moves. Checked:
plain nothing, Cmd anchored at (352, 186, 17), its bottom at 203 against Obsidian's 201.6 (it was
(352, 184, 21) before the line box, 3.4 px low). Cards, list and kanban
titles and embedded bases' tables do not report: only the table was probed.

**Graph.** `GraphView` reports the hovered node when it changes (`GraphEvent::Hover`), a note or
an attachment only, anchored on a 20 px box around the node's screen centre, which is what the two
observed placements (20.4 px under, 19.8 px over) give. The view already clears its node when the
pointer leaves it, and that clearing now reports too (`source_left`). Checked: plain nothing, Cmd
on Beta's node raised Beta.

**Hide timing.** A popover now goes on its own hide delay from the pointer leaving the link that
raised it, rather than staying until another link's popover replaces it (Obsidian removed the
first at 336 ms and added the second at 401 ms). `HoverPreview::kept` keeps a popover while the
pointer is on its own link (the pending link's anchor and depth are the popover's), over it or
over one above it, or while it edits, and the popover a pending link sits in; the hide timer has
no generation any more, since `kept` reads where the pointer is when it fires; and a new pending
link arms a hide timer as well as the show timer.

**Click to create.** A click on a missing note's popover creates the note through
`create_from_link` (empty, at the new-note location), which opens it in the active tab in its
editing mode with the keyboard in it, as observed.

**Properties view** stays tagged: it is Obsidian's File properties view (`file-properties`), a
pane Scoria does not have.

Over the socket, a pointer has to let a frame go by between moves (`wait_idle`) for a view's link
to report: a scan that sends moves back to back can find nothing while the same point found with
an idle reports at once.

### Page preview, step 3, 2026-11-11

Nested popovers and the editing popover. `HoverPreview.shown` is a stack now: the first popover
went up from a view or a pane, each later one from a link in the one before. A `Pending` carries
the `depth` its link is at (0 in a view or a pane, `n` in the `n`th popover), a new popover
replaces everything above its link's own, and a leaving is honoured only from the depth that
reported the link. Each `Shown` keeps whether the pointer is over it; the hide timer keeps every
popover up to the last one the pointer is over or that is editing, and all of them while the
pointer rests on a link (`HoverPreview::kept`), which is how leaving a nested popover for its
parent keeps the parent and leaving both removes both, as observed. A popover's render reports
its links through a `HoverHost` of its own on the reading view's rules (no Mod).

A click on a popover's text that is not on one of its links (the popover's hover tracker says
which) makes it an editor: a new `Editor` entity, given the vault and `app.json` as a group's
editor is (`configure_editor`), in Live Preview, with no inline title and no readable line length,
in the box the render had (its height inside the border, measured each frame until it edits and
frozen then). The caret goes where the click was, read through the editor's own first layout
(`Editor::caret_at_point`, retried over a few frames until there is one), which is what
CodeMirror's `posAtCoords` on the new editor does in Obsidian. A popover showing a section opens
the whole note with the caret at the section's start: not probed, the probe clicked a whole note.
The open note's edits are flushed first, so the popover starts from the disk. Its edits save two
seconds after the first unsaved one through the same checked write as the open note's (`write_buffer`,
split out of `flush_save`), and are flushed when it goes; the open note, if it is the same file,
picks the write up from the watcher as it does any other (since 2026-12-25 at once, when it
holds nothing unsaved: `Editor::takes_a_save`). It stays when the pointer leaves;
Escape closes it and puts the keyboard back on the main view, a press outside closes it and
leaves the keyboard where the press put it, and the popovers under it then go unless the pointer
is over them. A link under an editing popover raises nothing that would replace it (inferred from
"stays until Escape or a click outside"). Links in the editor preview with Mod, as an editor's do,
and a click on one opens it in the main area. `state.hover_preview.popovers` lists the stack
(`shown` is still the first), each with its height, `over` and `editing` (path, dirty, selection).

Checked over the socket on macOS: a link in the Beta popover raised Gamma's over it; back on Beta
left one, off both left none; a click on Beta's first paragraph put the caret at offset 18 ("Beta
first|"), typing `ZZ` wrote `Beta firstZZ paragraph…` to disk after the 2 s save, the popover
stayed after the pointer left and kept its 291 px; Escape and a click outside each closed it; a
click on the `Beta#Second` popover put the caret at the heading (56); editing Alpha from a popover
nested in Gamma's while Alpha was open in the reading view saved, and the reading view's counts
followed.

### Page preview, step 2, 2026-11-11

The sources away from the note. `hover_preview::Source` grew `Files`, `TabHeader`, `Bookmarks`,
`Search` and `Outline`, each reading its own `page-preview.json` key and needing Mod when the key
is absent, as every one of them did in the probe (`plain: 0`, `mod: 1`). A row reports through
`hover_row`, which hangs an absolute `canvas` on the row to learn its bounds and passes them, with
`window.modifiers()`, from the row's `on_hover`: the row's whole box is the anchor, which is what
put Obsidian's popover 10 px under a 25 px row and under the 34 px tab (6 + 34 + 10 = 50). The
Files row draws a 2 px ring border of its own and an absolute child sits inside the border, so it
uses `hover_row_bordered` to reach back out over it. The Files view and Bookmarks are entities of
their own and emit `Hover` events; the tab, Backlinks, Outgoing links and Outline rows are drawn
by the workspace and call `row_hover` directly. What each previews: a file's row, a tab and a
Backlinks file row their file; a folder's row nothing; a file bookmark its file at its
`#Heading` or `#^block`; an Outgoing links row its link as written, subpath and all, resolved from
the note; an Outline row its own heading's section (`path#Heading`). A path is handed over rooted
(`hover_preview::exact`, `/Beta.md`) so a root-level note is never looked up by basename against
a same-named note in a folder. Leaving a row clears the pending link only when it is still that
row's, since the next row's arrival can be reported first. The five settings rows lost their tag.
The Search pane's rows do not report: they raised nothing in the probe.

Checked over the socket on macOS (a mouse move carries `mods`, so a Cmd hover is
`mouse move … mods: ["cmd"]`): a plain hover on a Files row raised nothing and a Cmd hover raised
the note anchored at (48, 130, 25), the row's full box; the folder row reported nothing; the tab
anchored at (352, 6, 34); a Backlinks row at x 736 put the popover at 562, pushed in from the
right as the probe's was; the Outline's `Lower` row showed `Lower` and its line (2 blocks); the
Outgoing links rows reported `Beta`, `Gamma` and `Beta#Second`; the `Alpha#Lower` bookmark showed
the section, anchored at x 56 as Obsidian's was; with `"file-explorer": false` a plain hover on
a Files row raised it. A `page-preview.json` edited outside the app is read at the next launch,
as before.

### Page preview, step 1, 2026-11-11

`crates/scoria/src/hover_preview.rs` holds what needs no workspace: the two sources built so far
(`preview` for the reading view, `editor` for Live Preview and source mode) and their
`requires_mod` from `page-preview.json`, Mod as `Modifiers::secondary` (Cmd on macOS, where the
probe saw Ctrl raise nothing), the 300 ms delays, the 450 × 400 box, the left-edge clamp, what a
link shows (`content`) and the element (`render`). **What it shows**: a whole note is built as the
reading view builds it; a link with a subpath, or to anything not a note, is built as the embed
`![[path#subpath]]` would be and the embed's blocks are taken, which is what gives a heading link
its section and a block link its block, and draws an image, base or PDF as the embed draws them; a
missing target says so in Obsidian's words. There is no inline title (Obsidian's popover holds one
and hides it) and the properties block starts folded, as the probe's popover had it. **Where**:
`anchored()` at the anchor's top less 10 px with an offset of its height plus 20, so the normal
place is 10 px under the line and gpui's anchor switch, when the box would leave the window, puts
its bottom 10 px over the line; the x is clamped before, so the switch never flips it sideways.
**Reporting the pointer**: the reading view's `LinkMenu` element now also listens to moves, and
reports a link only when the pointer comes onto it and the leaving only from the text that
reported it (`HoverHost.current`, shared by the view's texts); the editor reports from its own
move listener through `link_under`, which anchors at the link's first source byte as
`row_and_x` places it. The workspace keeps a `HoverPreview` — the link under the pointer, the
popover up, whether the pointer is over it, a generation every change bumps so a timer acts only
if nothing moved — and both window roots listen for modifier changes, which is how Mod pressed
over a resting link raises the popover. A view that stops painting never reports leaving, so
opening a note, switching modes and loading a tab or group reset the state and every view's
remembered link (`reset_preview`). A link clicked in the popover resolves against the note the
popover shows and opens in the main area. The socket's `state.hover_preview` names the pending
link and the popover's window, note, anchor, left edge and content, and a new `modifiers` method
holds or releases modifiers with nothing else moving.

Checked over the socket on macOS against a copy of the probe's vault: in the reading view the
popover was up between 150 and 500 ms after the pointer settled and gone between 150 and 500 ms
after it left; a pointer crossing the gap into it kept it up (`over_popover`), the wheel scrolled
it and not the note; `[[Missing]]`, an image and a section link showed what the probe saw; a link
near the window's bottom put it above; in Live Preview and source mode a plain hover raised
nothing, Cmd pressed over the link raised it between 150 and 500 ms after the key, releasing Cmd
left it up, Ctrl raised nothing and a Cmd move raised it. Screenshots matched Obsidian's
placement to the pixel the probe recorded. Not built: the Files, tab header, Bookmarks,
Backlinks, Outgoing links, Outline, Properties, Bases and Graph sources (their settings rows stay
tagged), nested popovers, the `is-editing` popover a click makes, and Escape.

### Page preview, the probe, 2026-11-11

Multi-window closed with the tab header's menu, so phase 4 went back to the core plugins a vault
uses, starting with the ones that are on by default and missing: Page preview first, then Note
composer. `tools/obsidian-probe/page-preview.mjs` was the first probe run on the Mac:
`run-block.sh` grew a Darwin branch that always runs under its own data directory and starts the
bundle's binary. What it found that the build hangs on: about 300 ms to show and to hide, timed in
the renderer; a reading-view render in a 450 × 400 box, 10 px under the hovered element, flipped
above or pushed in to 10 px from the window's edge; a heading or block link shows only its
section; `page-preview.json`'s keys mean *require Mod*, and only the reading view does without it
by default; a click on the text turns the popover into a Live Preview editor that writes the note
and stays until Escape or a click outside. A search result raised nothing in the run, and a
second link hovered while a popover is up was not settled.

### Export as image, and both exports driven, 2026-11-11

`canvas:export-as-image` runs, the second of the two exports
[[#The last five ids probed, 2026-11-10]] left ([[Specification#Export as image]]). The
pinned gpui cannot paint off screen, so `scoria-export::canvas` draws the canvas itself with
tiny-skia from the model (`scoria-canvas`'s geometry: the same edge curves, stubs, arrow heads
and label pills the view paints) in the colours of the theme on screen, which the app hands in
(`workspace::exports::canvas_palette`). 203 of the 244 ids run, 41 do not.

**The modal.** `crate::export_modals::ImageExport`: "Export as image", `Export “Board” as a
PNG file with the settings below.` in the muted colour, Viewport (Full canvas / Viewport only,
with Obsidian's description), Zoom (a cell slider from −1 to 1 in steps of 0.05, its value
shown as `2^z` to two places, its description the live estimate `Estimated image dimensions:
1,050px x 700px`), Show logo — whose line says "a Scoria logo", the mark being Scoria's —
and Privacy mode, then Save. Every opening starts from the defaults; nothing is written
anywhere. Offered on a canvas only.

**The image.** Full canvas: the nodes' bounds plus 100 px on every side, times `2^zoom`
(a guess the spec marks presumed), RGBA, on the canvas background with its dot grid, the
groups' tinted frames and label pills, the edges with their arrows and stubs, the cards on
`--background-primary` with their tint and border, the file cards' names above them, and the
edge labels. Viewport only: the pane's visible area at the view's zoom, times `2^zoom`, RGB
with no alpha. Show logo adds an 80 px strip (scaled with the zoom) with Scoria's mark
(`assets/logo.svg`, drawn by resvg) and "Scoria" in Rubik Black at the bottom left. Privacy
mode draws each word as a rounded bar of its colour, cards, group labels, file names and edge
labels alike. A card's text is the reading view's model of its Markdown — a text card's own,
a note's or its `subpath` section's — laid out by the PDF export's layout at the card's width
and clipped to it; an image file card draws the image contained; a link card its address;
any other file its name. The longest side is capped at 16384 px. Save asks the save dialog
for `<basename>.png`; once written the modal closes, with no notice and nothing opened.

**Driven.** A private headless sway with its own session bus (`dbus-run-session`), a
private `XDG_RUNTIME_DIR` and `xdg-desktop-portal` with the GTK backend on that bus, so the
save dialog opened inside the session and not on the desktop; Scoria on a scratch copy of
`docs/scoria-demo` over the socket, `grim` on every stage. Export to PDF on `Rocks/Basalt`:
the modal as recorded, the toggle clicked, Export to PDF wrote
`{"pdfExportSettings": {"includeName": true, "pageSize": "Letter", "landscape": false,
"margin": "0", "downscalePercent": 100}}` into an `app.json` that was `{}`, and the portal's
dialog opened titled "Save File" with `Basalt.pdf` in its name field. The dialog could not be
confirmed: `wtype` typed into it but Return never activated Save, and the seat has no pointer
for `wlrctl`; killing it left the modal open and nothing written, which is the cancel path.
Reopened, the modal showed Include file name on, read back from the file. On `Rock cycle`
the PDF command was not offered and Export as image was: the estimate read 2,300px x 960px, a
click near the slider's end made it 1.93 and 4,443px x 1,855px, Viewport only 1,460px x
1,584px, and a reopening was back at Full canvas and 1.00. The files themselves were made by
the same code paths outside the app (the reading model, the conversion, `scoria-export`) on
the demo vault and looked at: `Basalt`, `Home` and `Glossary` as PDFs read back and rendered
by `scoria-pdf` (the image at its `|560` width, the callout on its tint, the YAML and Python
fences highlighted, the rocks table with its alignments), and `Rock cycle.canvas` as a PNG
and its privacy twin. That look found a header row left alone at a page's foot, fixed in its
own commit.

**Left out of the first cut.** Card content below Obsidian's zoom threshold is still drawn in
full, not as the zoomed-out title; a canvas or base embedded in a card draws nothing but its
name; images inside a card's Markdown are drawn, remote ones are not; card text is clipped,
not scrolled or faded; the selection ring, connector dots and floating menu are never drawn
(as Obsidian leaves them out); Privacy mode bars words rather than whole runs.

**Tests.** `scoria-export`: 4 in `canvas_tests`
(`full_canvas_is_the_bounds_plus_a_hundred_and_the_strip_eighty`,
`the_zoom_slider_scales_by_a_power_of_two`, `viewport_only_is_the_panes_area_without_alpha`,
`the_canvas_is_drawn_in_its_colours_and_privacy_hides_text_under_bars`) and
`a_tables_header_row_goes_over_with_its_first_row`. The app: `export_as_image_is_runnable`
and `a_canvas_exports_its_cards_and_scorias_mark` in `workspace::exports`. The gate after
both: 66 test binaries, 1,591 passed, 3 ignored.

### Export to PDF, 2026-11-11

`workspace:export-pdf` runs, built on what [[#The last five ids probed, 2026-11-10]] settled
([[Specification#Export to PDF]]). Obsidian prints its reading view through Chromium; Scoria
has neither a print path nor a PDF writer in gpui, so the pages are laid out and written by
a new crate, `scoria-export` (no gpui), from the reading view's own model of the note — the
one parser's tree, embeds resolved, footnotes gathered — converted to plain blocks by
`workspace::exports`. 202 of the 244 ids run, 42 do not, with the 2026-11-11 Slides, timelapse, migration and File recovery merged beside it.

**The modal.** `crate::export_modals::PdfExport`: "Export to PDF", the line `Export “Note” to
PDF with the settings below.`, the five rows with no descriptions (Include file name as
title, Page size A3…Tabloid, Landscape, Margin Default/Minimal/None, Downscale percent
10–100 as a cell slider showing its value), Export to PDF (accented) and Cancel. It opens with
`app.json`'s `pdfExportSettings`, Obsidian's defaults for whatever is missing. Offered for a
note in all three modes; not for a canvas, an image or an empty tab.

**The run.** Export to PDF writes `pdfExportSettings` (`margin` a string; `includeName` only
once the toggle has been touched or the file already had it; unknown keys kept), asks the
desktop's save dialog for `<basename>.pdf` starting in the vault folder, lays the pages out
and writes them on a background thread, closes the modal, says `PDF Saved to <absolute
path>` and opens the file with the system's viewer. Cancelled at the dialog, nothing is
written and the modal stays open. The text is the editor's buffer when the note is being
edited, the file otherwise.

**The pages.** krilla 0.8 (MIT OR Apache-2.0) writes them, embedding subsets of the faces it
is handed: the app's Inter for text, KaTeX's Typewriter for code (the one monospaced face
the workspace already carries, through `scoria-math`; Inter stands in for a glyph it lacks)
and the KaTeX faces for math. Advances come from `ab_glyph` and krilla draws the glyph ids
the layout placed, with their text, so the PDF's text extracts. Page sizes are Chromium's,
in points; the content box starts 51.75 pt in with the Default margin and 24 pt with
Minimal and None, as measured; Downscale scales the content inside it. The look is the
reading view's in the light theme over white (`Theme::light`, now outside the tests): 16 px
text on a 1.5 line, Obsidian's heading scale, the 0.9 em block gap, inline code on its
ground, highlights, struck and underlined runs, links underlined with a `/Link` annotation
for a web link (a link into the vault is drawn as one and goes nowhere), bullets, numbers
and task boxes (a done one struck and muted), code blocks highlighted through
`scoria-highlight` and wrapped, display and inline math typeset by `scoria-math` (glyphs,
rules and paths), quotes and embeds with their bar, callouts on their tint in their colour,
tables with their rules and alignments, rules, and images (PNG, JPEG, GIF and WebP as they
are, anything else `image` reads as RGBA) scaled to the column and the page. A container
broken across pages paints its bar or ground on each, slice by slice. The frontmatter is
left out, as Obsidian leaves it. Metadata: Title the basename, Creator `Scoria`.

**Left out of the first cut.** Chromium's exact pagination (the 60-paragraph fixture is 5
Letter pages in Obsidian, the same neighbourhood here, not the same breaks); a table row or
an image taller than a page is not split; no header row repeated on a new page; callout
icons and fold chevrons; a font fallback beyond Inter (CJK and emoji draw the missing-glyph
box); embedded bases, PDFs, canvases and remote images (their link text stands in); `<sup>`
raised but `<sub>` not lowered; no outline, no tagged PDF; a community theme's light colours
are not used, the default light theme is. `includeName`, when it joins a file that already
has `pdfExportSettings`, lands after the other keys rather than first: the config merge
keeps the object's order. Whether the settings are written when the dialog is cancelled is
unobserved; Scoria writes them at the button.

**Tests.** `scoria-export`: 16 — the settings and geometry (`page_sizes_are_chromiums_points_and_landscape_swaps_them`,
`margin_values_are_obsidians_strings_and_the_text_edge_is_where_it_was_measured`,
`downscale_widens_the_content_box_in_layout_pixels`), the layout and pagination
(`sixty_paragraphs_take_several_letter_pages_and_fewer_at_tabloid_landscape_and_half_scale`,
`nothing_is_drawn_below_the_content_box`, `the_title_comes_first_only_when_asked_for`,
`a_long_word_is_broken_rather_than_overflowing`, `a_heading_is_bold_and_larger_than_body_text`,
`code_is_set_in_the_typewriter_face_and_highlighted`, `math_is_typeset_in_the_katex_faces`,
`a_container_broken_across_pages_paints_its_bar_on_both`, `lists_draw_markers_and_tables_their_rules`)
and the written file read back by `scoria-pdf` (`the_pdf_reads_back_with_its_pages_size_title_and_text`,
`a_landscape_a5_pdf_has_the_swapped_size`, `an_empty_note_is_still_one_page`,
`an_image_is_drawn_into_the_pdf`). The app: 5 in `workspace::exports` (the runnable test, the
settings read and written, a rich text's runs cut into inlines, and a note with an embed, an
image, a task list, code and frontmatter through the whole path to pages hayro reads, the
frontmatter absent). `scoria-formats`:
`pdf_export_settings_keep_obsidians_order_a_string_margin_and_unknown_keys`.

### Eleven more ids probed, five of them run, 2026-11-10

Of the 54 ids left by [[#The probes ran, and what they unblocked, 2026-11-09]], 35 are not
Obsidian's on a desktop or belong to a service (the caret, clipboard and undo ids, the two table
duplicates, the tab switcher, the mobile ids, `app:reload`, Sync, Publish, the web viewer) and
four wait on gpui. Eleven of the other fifteen went to two worktrees under the same rule, each
with a probe of Obsidian 1.15.0 in a private headless sway (`attachments-app-info.mjs`,
`stacked-tabs.mjs`, `slides.mjs`, `graph-animate.mjs`, `file-recovery.mjs`, results under
`2026-11-09-`); the observations are the last six sections of [[Specification]]. Five ids run,
49 of the 244 are left, and all eleven are now on record.

**Attachments and spellcheck.** `editor:toggle-spellcheck` is `settings::toggle_command` again:
`{}`, then `"spellcheck": false`, then `true`, no notice. `editor:attach-file` copies the picked
file where `attachmentFolderPath` says, numbers a taken name (`pic one 1.png`) and writes
autocompletion's embed over the selection. `editor:download-attachments` offers each remote
`![alt](url)` once in a gallery modal, fetches one after another, names each from the URL's last
segment (`Image.<ext>` from the content type without one) and rewrites the embeds only when every
fetch succeeded; the first failure stops silently, the files already saved staying, as Obsidian's
did. The pure half is `scoria_vault::attachments`, the embeds found by the one parser. Left out:
Obsidian also downloads frontmatter values that are a bare URL, and which values qualify is not
settled.

**Open file.** `app:open-file` opens a pick inside the vault in the tab in hand. A pick outside
is refused in Scoria's own words: Obsidian opens it in a new tab on a `file:/abs` leaf and saves
back to it, and Scoria has no such leaf. The dialog was stubbed at Obsidian's main process, so
what follows it is observed and the dialog is not.

**Stacked tabs.** `workspace:toggle-stacked-tabs` writes `"stacked": true` last in the `tabs`
node and removes the key when off, popouts too. Each tab is a 40 px spine and a pane clamped to
`[(W−40n)/n, W−40n]`; `workspace/stacked.rs` holds the geometry, tested on the measured rects and
the six scroll offsets. Scoria's own: only the active pane is live (the other notes draw through
a reading view, anything else is a header over nothing), the scroll jumps where Obsidian eases
for 0.4 s, the turned titles are Inter rasterized with ab_glyph whatever the interface font, and
spines do not drag.

**File recovery.** The snapshots are in IndexedDB (`<vault id>-backup`), which Scoria cannot
share, so `file-recovery:open` stays out. `file-recovery.json` (`intervalMinutes`, `keepDays`) is
a type and the tab's two fields write it; the rows keep their "not in Scoria yet".

**Probed and not built.** Each has its section and its "Not settled" list:

| Commands | What stands in the way |
| --- | --- |
| `app:migrate-frontmatter` | 45 shapes observed; Obsidian re-serialises the whole block (comments gone, flow lists made blocks, quotes normalised) and Scoria's properties writer is surgical; also the progress modal and Undo |
| `slides:start` | the cut is settled (top-level thematic breaks, empty slides dropped); drawing needs a second style table for the reading renderer |
| `graph:animate` | nodes return in ctime order, but the step lengths (0.2–0.6 s, the same each run) are unexplained. The graph's ▶ button only restarts the layout and is not this |
| `file-recovery:open` | a store of Scoria's own |

Not probed: `workspace:export-pdf`, `canvas:export-as-image`, `markdown-importer:open` and the
two `audio-recorder` ids.

**Traps.** gpui's file dialog reaches the desktop's portal through `$XDG_RUNTIME_DIR/bus` even
with `DBUS_SESSION_BUS_ADDRESS` unset: a headless drive points both somewhere private, or the
dialog opens on the desk. A commit from a worktree raises the GPG pinentry there too. Obsidian's
file input opens nothing without a user activation (`userGesture`), `run-block.sh` needs a short
`TMPDIR`, and the Settings window is a CDP target of its own. Possibly a fault of the settings
fields: a click from one number field straight into another lost the typed value, Enter did not.
The gate on the two branches together: 64 test binaries, 1,548 passed, 632 in the app's bin.

### The last five ids probed, 2026-11-10

The ids [[#Eleven more ids probed, five of them run, 2026-11-10]] listed as never probed, run in
one script, `exports-importer-audio.mjs`, in a private headless sway with the main process's save
dialog stubbed over Node's inspector and Chromium's fake microphone; the record is
[[Specification#Observed exports and the audio recorder, Obsidian 1.15.0 (installer build 1.13.7)]].
Nothing was built: each of the four that remain needs something Scoria does not have.

**Not Obsidian's.** `markdown-importer:open` is not registered in 1.15.0: there is no such
internal plugin, enabled or not. It was already counted with the ids that have no desktop name
(`names.txt` has none for it); the probe confirms why, and 47 of the 244 are still left.

**What each needs.**

| Commands | What stands in the way |
| --- | --- |
| `workspace:export-pdf` | settled: the modal, `pdfExportSettings` in `app.json` (`margin` a string), the dialog's `<basename>.pdf`, the notice, the page sizes in points. Obsidian prints the reading view through Chromium; Scoria has no PDF writer and gpui no print path, so this needs a renderer of its own from the reading view's blocks to PDF pages |
| `canvas:export-as-image` | settled: the bounds plus 100 px, the 80 px logo strip, Viewport only, privacy bars, nothing remembered. Needs the canvas painted off screen to pixels, which the pinned gpui does not offer; and the logo is Obsidian's, so Scoria's would be its own mark |
| `audio-recorder:start`, `audio-recorder:stop` | settled: `Recording YYYYMMDDHHmmss.m4a` in the attachment folder, `\n![[…]]\n` over the selection in a note, an `audio` leaf elsewhere, nothing in reading view. Needs microphone capture and an AAC-in-MP4 encoder, two dependencies Scoria has none of |

**Traps.** sway's socket path must fit `sun_path`: an `XDG_RUNTIME_DIR` in the scratchpad
aborted it at start, `/run/user/<uid>` works. A probe's modal left open is under every later
step's: the 1.15.0 close button is `.modal-header-button`, not `.modal-close-button`, so the
script's tidy-up closed nothing, and the converter's step read the PDF modal's rows (moot, the
plugin being gone). `require('obsidian')` does not resolve in the renderer over CDP.

### Debug info and release notes, 2026-11-10

Two of the ids [[#Eleven more ids probed, five of them run, 2026-11-10]] left as a decision,
decided: Obsidian's chrome around Scoria's own values. No probe was run for them, the 2026-11-09
`attachments-app-info.mjs` run having recorded every byte and, stubbed at Obsidian's main process,
what the debug modal's buttons do. Built on `phase4-commands` and taken onto this branch, where
`app:open-file` had already been built on the same observation; the branch's own copy of it was
dropped at the cherry-pick, the two having been the same function. 197 of the 244 ids run, 47 do
not; the gate on the merged branch: 64 test binaries, 1,562 passed, 646 in the app's bin.

**Show debug info.** `crate::debug_info` is the modal: the title "Debug info", one read-only
text box, no close button, and Copy to clipboard, Sandbox vault and Done, none accented. The
text keeps Obsidian's shape — `SYSTEM INFO:`, a tab before each value, a blank line before
`RECOMMENDATIONS:`, a final newline — with Scoria's values: `Scoria version`, the kernel's
version and release as `Operating system` (the platform's name off Linux), `Language: en`, Live
preview, Base theme, Community theme and Snippets enabled from the vault's config, and
`Restricted mode: on`, Scoria running no community plugin whatever the vault enables. Installer
version, Login status and Insider build are left out, Scoria having none of them, and the plugin
lines never appear. A theme or a snippet brings Obsidian's one recommendation for them, word for
word; Scoria has a sandbox vault for it to point at. Copy to clipboard copies the text, closes
the modal and says "Debug info copied to your clipboard"; Sandbox vault closes it and runs
`app:open-sandbox-vault`, Obsidian's sending its main process `sandbox`; Done and Escape close.
`moonstone` reads "light" as observed; `obsidian` reading "dark" is Scoria's.

**Show release notes.** A new tab at the end of the strip, active, its leaf
`{"type": "release-notes", "state": {"currentVersion": "0.5.0"}, "icon": "lucide-book-up",
"title": "Release Notes 0.5.0"}`, the tab and the view header named the same. The notes are
Scoria's: the repository's only written release notes are the site's `releases.html` (the tags
say no more than `Scoria 0.5.0`), so the page is compiled in and the `<section>` whose heading
names the running version is cut into Markdown — headings, paragraphs, code spans, links and
emphasis, everything else escaped — and drawn by a reading view of its own through the one
parser, followed by a rule and a link to the published page. Nothing is fetched; Obsidian fetches
its changelog every time. A version the page has only in its table shows that row, one it does
not have says so. A test holds that the page has a section for the manifest's version, so a
release that bumps the version without its notes fails the gate. The tab is a release-notes tab
while its leaf is that and it holds no file and no history; a note opened in it takes it over, as
in Obsidian, and the leaf written is then the note's. `workspace.json` round-trips the leaf as
read, an Obsidian leaf naming 1.15.0 included, whose tab says "Release Notes 1.15.0" over
"The releases page has no notes for 1.15.0." The header draws no graph or mode button there.

**Driven.** A headless sway, a one-note scratch vault, the socket: the modal's text and buttons
as above and Escape closing it; the notes tab drawn with the section's six cards as headings and
its code spans; `workspace.json` after the quit holding the leaf in Obsidian's shape with
`currentTab` on it. The open dialog was not driven: it goes through the desktop portal.

**Left.** Whether a relaunch shows a stale
`currentVersion`'s notes or the running one's, and whether an update opens the tab by itself, are
unobserved and on the spec's "Not settled" list; Scoria shows the leaf's version and never opens
the tab by itself. The 13 new tests, by name: 5 in `debug_info`, 8 in
`workspace::release_notes`, and the runnable test in `workspace::app_info`.

### Slides and the graph timelapse, 2026-11-11

Two of the rows [[#Eleven more ids probed, five of them run, 2026-11-10]] left as probed and not
built, built to [[Specification#Observed Slides, Obsidian 1.15.0 (installer build 1.13.7)]] and
[[Specification#Observed graph timelapse, Obsidian 1.15.0 (installer build 1.13.7)]]. No new
probe. 199 of the 244 ids run, 45 do not.

**Slides.** `slides:start` is offered on a Markdown note in any mode. `crate::slides` cuts the
reading view's model (the one parser) at its top-level `ThematicBreak`s and drops empty slides;
the properties block counts as something, so a frontmatter-only first slide stays and shows
blank. The second style table is `reading::view::BlockStyle`: the renderer took its heading,
paragraph-gap and code metrics from it, `READING` being the old numbers and `SLIDE` reveal's
(h1 2.5em … h4 1em at 600, line height 1.2, capitals, 20 px gaps, code 0.55em on a 42 px body).
A slide is that renderer on a 960 × 700 stage scaled by `min(W·0.96/960, H·0.96/700)` (the
canvas cards' `Scaled` sets the rem), centred, over the whole window (ribbon and title bar
included), `#191919` with white text dark, `#222` on white light; the close button
(`x-square`, 16 px, `#666`), the two arrows that lead somewhere and the 3 px progress bar in
`#42affa`. Keys as observed: next, previous, Home, End, `f` fullscreen, `b`/`.` black,
Escape closes and puts the keyboard back on the view it came from. Scoria's own: the keys are
live at once (Obsidian's wait for a click on the slide), the text is Inter (no Source Sans
Pro), a code block is its own width rather than 90 %, the arrows are Lucide chevrons in a row,
and a link on a slide does nothing. The editor menu's Start presentation row is still left out.

**Timelapse.** `graph:animate` is offered only while a global graph is the active view; the
closed panel draws the wand (`wand-2`) under the cog, which runs the same. `graph::timelapse`
schedules: files one a step in `ctime` order (path breaks a tie), a node that is not a file
one step after its first linker, which puts the probe's `Missing` with Banana. The view keeps
the whole graph aside and applies the shown subgraph each step, so a node joins the running
layout, started beside a placed neighbour; edges come with their second end. Running it again
starts over; a vault change ends it and shows the whole graph. **The step is Scoria's
approximation**: a fixed 0.39 s, the mean of the observed intervals, where Obsidian's run
from about 0.2 to 0.6 s for reasons not found.

**Driven.** A headless sway, a nine-note scratch vault made a second apart, the socket.
Slides: four slides from the probe's deck, Right through to the last and no further, Home, `b`
paused and back, Escape closing to the editor; screenshots of the first, the code and the
table slides. Timelapse: Deck, Mango, Apple, Zebra, Kiwi, then Banana with Missing, Orphan,
Cherry, Lemon, about 0.4 s apart; the closed panel's wand drawn and clicked. Not driven: the
light theme, a popout, `f`.

**Tests.** 16 new, by name: in `slides`, `every_spelling_of_a_top_level_break_cuts`,
`a_break_in_a_fence_or_a_quote_does_not_cut`, `a_setext_underline_is_a_heading_not_a_cut`,
`a_trailing_break_leaves_no_empty_slide_and_an_empty_note_none`,
`the_frontmatter_rides_in_the_first_slide_and_alone_is_a_blank_one`,
`the_probes_deck_is_four_slides`, `the_stage_scales_to_the_tighter_side`,
`the_deck_stops_at_either_end_and_jumps_home_and_end`, `a_slides_metrics_are_reveals_on_the_stage`,
`capitals_keep_every_byte_range`; in `graph::timelapse`,
`files_come_back_in_creation_order_and_missing_with_the_note_after_its_linker`,
`the_gaps_between_creation_times_do_not_show`, `equal_times_fall_back_to_the_path`,
`a_node_linked_from_the_last_file_takes_a_step_of_its_own`,
`a_node_linked_from_two_files_follows_the_first_shown`,
`the_first_step_is_there_at_once_and_one_more_comes_each_step`. The gate: 64 test binaries,
1,578 passed, 662 in the app's bin.

### Frontmatter migration, 2026-11-11

`app:migrate-frontmatter` runs, to the 45 notes of the 2026-11-09 probe
([[Specification#Format converter: Frontmatter migration]]). 200 of the 244 ids run, 44 do not.
The gate: 64 test binaries, 1,572 passed, 650 in the app's bin.

**The conversion.** `scoria_formats::migrate` decides each note from its bytes on disk: the plural
key (matched ignoring case) converted when its value is a string; a lone singular renamed in place
and converted; a singular beside its plural left; a string split on spaces and commas (aliases on
commas only), `#` kept, nothing left becoming `[]`. A note it changes has its **whole block
re-serialised**, as Obsidian's is: comments and blank lines go, flow lists become block lists,
quotes are only where YAML needs them (the properties writer's `render_scalar`), and the inner lines
take `\n` while the fences keep their `\r\n`. That serialiser is reached by nothing else: the
properties writer stays surgical for every other edit. A note it does not change is not written; a
BOM before the fence, no block, or a block that is not a mapping is left; a block that will not
parse counts under Failed. `matches_every_observed_note_byte_for_byte` holds all 45 before/after
pairs, copied from the probe's JSON, and `a_second_run_changes_nothing` the probe's second run.

**The modal and Undo.** `crate::migrate_modal`: the title, the close button, the two paragraphs,
Cancel and Start conversion; then "Finished!", Processed files, Modified files and Failed (hidden
at 0), Go back and Done. The run goes off the UI thread after the open note is saved; a Stop
button stands in for the two while it runs (unobserved: the probe's run was over before its first
look). Done closes the modal and puts up **Updated N files.** with an **Undo** button — notices
can now carry one — and Undo writes each file's bytes back, unless the file changed again since,
then says **Reverted changes to N files.**

**Driven.** A headless sway, a six-note scratch vault, the socket: the modal drawn, Start
conversion clicked, the four files that should change rewritten byte for byte as Obsidian wrote
them (the CRLF note's fences kept), the flow-list note and the plain note untouched, the counters
6 and 4, Done's notice and its Undo drawn, Undo putting every byte back; a run with a converted
note open in Source mode reloaded the editor with the new block.

**Left, unobserved:** where a renamed key goes in a block with other keys (Scoria keeps it in
place; a JavaScript rename would put it last); a singular in another case (`Tag:`, renamed to
`tags` here); what a block that will not parse does; the notice after a run that modified
nothing (Scoria shows none); whether closing the Finished page without Done offers Undo (Scoria
treats it as Done). The new tests: 6 in `scoria_formats::migrate`, 4 in
`workspace::migrate_frontmatter`.

### The Audio recorder, 2026-11-11

`audio-recorder:start` and `audio-recorder:stop` run, to the 2026-11-10 probe
([[Specification#Audio recorder]]). 205 of the 244 ids run, 39 do not. The gate: 69 test
binaries, 1,642 passed, 682 in the app's bin; clippy clean after four `is_multiple_of` lints
the rust-version raise brought (a commit of their own).

**The encoder, chosen by measurement.** Two pure-Rust AAC-LC encoders were built in a scratch
crate (`target/aaceval`, outside the workspace) and fed a 1 kHz sine and a 50 Hz–15 kHz log
sweep, 5 s, mono, amplitude 0.5, at 44.1 and 48 kHz, asking 96 kbps; each stream was put in
Scoria's own `.m4a` and decoded by ffmpeg 8.1.3 and by symphonia 0.5, which agreed to 0.1 dB.
ffprobe read all eight as `aac`, `profile=LC`, in `mov,mp4,m4a,3gp,3g2,mj2`, with no decode
error; the SNR is after the best alignment, the edges left out:

| Encoder | Size, 5 s | Encode time, 5 s | SNR sine 44.1 / 48 | SNR sweep 44.1 / 48 |
| --- | --- | --- | --- | --- |
| oxideav-aac 0.1.7 (MIT) | 25.8–30.3 KB (≈ 46–48 kbps) | 6.23–6.82 s | 61.9 / 62.3 dB | 64.8 / 64.5 dB |
| rusty_aac 2.0.1 (Apache-2.0, `rff-codec-aac`'s) | 56–58 KB (≈ 90 kbps) | 0.01 s | 24.4 / 24.5 dB | 28.0 / 26.9 dB |
| ffmpeg's own `aac`, the yardstick | ≈ 62 KB | — | 40.3 / 44.3 dB | 38.7 / 48.3 dB |

Every sine decoded at 1000.0 Hz. oxideav-aac was chosen, encoding while recording; it runs at
about 0.75× real time, and turning TNS and PNS off changed neither speed nor output. It treats
the bitrate as a ceiling: 96 kbps asked, 46–48 written.

**What was built.** A crate, `scoria-audio`, with no gpui:

- `capture`: the default input device through cpal 0.18 (Apache-2.0; ALSA on Linux, so
  `shell.nix` gains `alsa-lib`), any of f32, i16, i32 and u16 taken as f32; the callback only
  queues each block and returns.
- `session`: a worker thread per recording, fed over an unbounded channel (a bounded one would
  make the audio callback wait or drop samples, and the worker falls behind by about a third of
  the recording, so that backlog has to queue). It encodes each 1024-sample hop as it arrives
  and keeps only the encoded frames (≈ 6 KB a second); the queued blocks are the microphone's
  own and go once encoded, so no recording-long PCM is held. At the stop it drains, writes
  `.<name>.m4a.part` beside the destination, syncs it and renames it into place, numbering a
  taken name. `wait_pending` holds a quitting app until every worker is done.
- `encode`: the mono downmix and hop cutting (`Framer`) and oxideav's `StreamEncoder`;
  `m4a`: the file, `ftyp`, `moov` with one `mp4a`/`esds` track and one chunk, `mdat` last;
  `file_stem` and `embed_insertion`: `Recording YYYYMMDDHHmmss` and `\n![[…]]\n`.

In the app, `workspace::audio_recorder`: start is offered while nothing records, stop while
something does; the ribbon's "Start/stop recording" (`lucide-mic`, fetched from Lucide) sits
after Random note and shows active with a dot while recording, and a click toggles. At the stop
the name takes the local time and the folder `attachmentFolderPath`, the active file standing in
for the note; once the file is in place a note being edited gets the embed over its selection
(the selection then, the drain having taken a while), a note in reading view nothing, and
anything else opens the recording, in the same tab when it was empty. Until then "Saving
recording…" is renewed every four seconds: Scoria's own, Obsidian has none. Quitting stops a
recording still capturing and keeps it, and waits for every drain.

**Tests.** `scoria-audio`: `the_name_is_the_local_time_at_the_stop`,
`the_embed_goes_on_a_line_of_its_own`, `the_framer_cuts_any_blocks_into_mono_hops`,
`samples_are_clamped_and_nan_is_silence`, `an_odd_rate_is_refused`,
`the_boxes_and_the_chunk_offset`, `the_audio_specific_config`,
`a_taken_name_is_numbered_and_the_part_file_goes`, `the_mp4_epoch_is_1904`, and the round trip
`a_tone_fed_in_blocks_comes_back_from_an_independent_decoder` (a stereo 1 kHz tone in 10 ms
blocks through the worker to a `.m4a`, decoded by symphonia: mono, 48 kHz, 1000 Hz, SNR over
40 dB, the part file gone). The app: `the_recorder_commands_are_runnable_and_obsidians`,
`a_vault_path_is_slash_separated`.

**Driven.** A headless sway, the socket, and ALSA pointed (`ALSA_CONFIG_PATH`) at a `file`
plugin over `null` reading a 1 kHz tone, so no real microphone was ever opened. cpal opened it as
48 kHz stereo f32. With the caret after `One` in Source mode, `One line.\n` became
`One\n![[Recording 20261111151337.m4a]]\n line.\n` in `Attachments/`, as Obsidian wrote it;
ffprobe read the file as AAC-LC at 48 kHz mono and it decoded at 1000.0 Hz, peak 0.402 for
0.4 in. Seen: the ribbon's mic active with its dot, "Saving recording…" after the stop. Reading
view saved the file and left the note; an empty tab opened the recording in that tab, on the
"Audio files are not supported yet" placeholder. A quit straight after a stop waited for the
drain (3.7 s) and left the finished file and no `.part`. **The drain was not measured on a real
microphone**: the null device is not paced, so it delivered audio far faster than real time
(2.7 s of audio in 0.3 s, saved 3.6 s after the stop) and a 10 s run queued minutes of audio
and close to 1 GB before it was stopped. On a paced device the drain should be about a third of
the recording, from the encoder's measured speed.

**Left.** Live Preview (unprobed in Obsidian, the same path here); the format on macOS and
Windows, which were not built or run (cpal's CoreAudio and WASAPI hosts are untried); what a
missing or refused microphone shows (Scoria says "No microphone was found" or the host's
error); a recording across midnight; a note left during the drain gets no embed; no audio player
yet; whether Obsidian opens the recording in a new tab over a canvas (Scoria does).

### File recovery, 2026-11-11

`file-recovery:open` runs, over a snapshot store of Scoria's own
([[Specification#Observed File recovery, Obsidian 1.15.0 (installer build 1.13.7)]]). 201 of the
244 ids run, 43 do not. The gate: 64 test binaries, 1,585 passed, 657 in the app's bin.

**The store.** `scoria_vault::recovery`: Obsidian's record, `{path, ts, data}`, one JSON object
per line in `file-recovery/<vault id>.jsonl` under Scoria's configuration folder, the folder the
fold records and `scoria.json` live in — **never in the vault**, which gains no file (a test
lists the vault folder after snapshots and a restore). Obsidian's own snapshots stay in its
IndexedDB, so neither app sees the other's. A snapshot of a note or a canvas is taken when it is
opened, when Scoria saves it and when it changes on disk, each only once `intervalMinutes` has
passed since the file's last snapshot (none within it, as Obsidian took none for two modifies and
typing inside five minutes), and never twice of the same text. `keepDays` prunes when the vault
opens. The File recovery tab's two fields lose their "not in Scoria yet"; History length reads
as taking effect on restart. With the plugin off in `core-plugins.json` nothing is taken. Tests
keep their stores in memory, so no run writes under the developer's configuration folder.

**The modal.** `crate::recovery_modal`: the search field ("Choose a file...", the active file's
name in it), the chosen file's snapshots newest first, each its date in moment's `llll` shape
over its size ("13 B"), the newest selected; the file's name, **Show changes**, **Copy**,
**Restore** and the close button over the snapshot's text; "Please select a file on the left to
view snapshots." with none. A query that names no file lists the files with snapshots whose path
holds it, and a click or Enter chooses one. Show changes draws the snapshot's lines against the
file now, removed and added lines tinted (Obsidian's diff markup is unobserved). Restore writes the
snapshot over the file at once, the editor reloading it, and says "Successfully restored version
from a few seconds ago", the time in moment's `fromNow` words; the modal stays up, as Obsidian's
did. Copy puts the text on the clipboard.

**Driven.** A headless sway, a two-note scratch vault with `intervalMinutes: 0`, the socket: the
open and a typed save made two records in the store under the scratch configuration folder and
nothing in the vault; the modal drawn with both, the older picked, Show changes marking the typed
line added, Restore writing `Version one.\nSecond line.\n` back with the notice, the editor clean.

**Left.** The tab's **View** and **Clear** buttons stay inert, like every button in the Settings
window; deleting `file-recovery/` clears the history meanwhile. A rename does not carry a file's
snapshots to its new path. Sizes past 1 KB, the diff's look, Copy's exact text and the modal's
keyboard are Scoria's, unobserved. The new tests: 6 in `scoria_vault::recovery`, 2 in
`recovery_modal`, 5 in `workspace::file_recovery`.

### The Note composer, driven, 2026-11-10

The one thing the 2026-11-09 work had not been seen doing. A headless sway, a five-note scratch
vault, the three commands over the socket and `grim` on every stage: the prompt sits where the
quick switcher does, with its two instructions and "Enter to create" at the row's right; the
confirmation is `Merge file`, the sentence, the checkbox, Merge before Cancel, and Space then
Enter wrote `"askBeforeMerging": false`; the Update links question follows it. A merge of a note
with two frontmatters and five link forms to it left the union, the target's keys first, and
`Updated 5 links in 1 file.`; an extraction left `[[First part]]` and a note of the section;
Shift+Enter put a selection at the top of `Sub/Target.md`; Ctrl+Enter does nothing with no row
listed. A heading named as its own note makes `Long 1.md`, unless a fuzzy match outranks the
create row, which it does as in any prompt.

**The save's echo.** The drive raised `Long.md changed on disk; unsaved edits kept` on a file
nobody else had touched, once in three runs. `is_own_write` and `show_file` both asked whether the
file is the buffer; a save whose watcher event arrives after the next edit is not, though it is
still the bytes the buffer last wrote. Both now also take a dirty buffer whose `disk_unchanged`
holds. Typing through an autosave could raise the same notice and re-centre the Files list. Five
replays of the sequence at the timings around the one that failed, and twelve saves each followed
by a keystroke 0 to 220 ms later, raised nothing; there is no unit test, the rule living where a
window is needed.

### The probes ran, and what they unblocked, 2026-11-09

The table of [[#The unrunnable commands, 2026-11-09]] was answered the same evening. Three CDP
probes of Obsidian 1.15.0 (`app-window-commands.mjs`, `note-composer-unique.mjs`,
`panes-workspaces-headings.mjs`, results beside them under `2026-11-09-`) each ran in a private
headless sway with a data directory and a port of its own, three Obsidians at once beside the
desktop's and nothing on its screen; the observations are the last sections of [[Specification]].
Six worktrees then built to them. Twenty more ids run, and 54 of the 244 are left.

**The app's commands.** `theme:toggle-light-dark` swaps `obsidian` and `moonstone` in
`appearance.json`; under `system`, or with no key, it writes nothing and turns the session's
scheme over (`scheme_flipped`). `app:toggle-ribbon` is the Interface tab's Show ribbon as a
command, `app:toggle-default-new-pane-mode` flips `defaultViewMode` with Obsidian's two notices,
and `settings::toggle_command` now takes the `VaultState` and reads the config inside, so no
caller can hold the guard across the write. `workspace:copy-url` is `uri::open_url`, the vault's
folder name and the path each encoded as `encodeURIComponent` encodes them, `.md` dropped; the
two path commands say "Copied to your clipboard" as Obsidian's do. `workspace:show-trash` is
offered only under `trashOption: "local"`. The two font-size commands step the Ctrl+wheel's
session size, a pixel between 10 and 30: Obsidian keeps theirs in local storage under the vault's
id, Scoria has no place Obsidian would read, and `baseFontSize` would be a byte Obsidian never
wrote, so it lasts the session. The caret's context menu opens where Obsidian's does, a pixel
past the caret at the middle of its line; the active-file commands need a file; Focus on last
note needs a Markdown leaf. Left: the zoom (limits +3 and −2.5 on record, still nothing in gpui
to apply it to) and always on top (a popout's command only); `app:show-tab-switcher`, which
Obsidian does not register on desktop; Show debug info, Show release notes and Open file.

**Rename heading and Add alias.** `MetadataCache::plan_heading_rename` sits beside the
file-rename planner and keeps Obsidian's oddities: only a link whose whole subpath is the heading
follows, ignoring case, so `[[Note#Parent#Old]]` stays; display text never changes; `#`, `|`
and `^` in the new name become spaces in links while `[` and `]` go in raw; a space is `%20`
bare and raw in `<…>`; an unchanged name still normalises `[[Note#old]]`. Offered on an ATX
heading line only; `alwaysUpdateLinks` is not asked, Obsidian with it off having written the
same bytes. Unwatched and unbuilt: frontmatter links (since watched and built, see
[[#Heading rename in properties, 2026-12-24]]), a duplicated heading. `markdown:add-alias`
needed no new writer — the properties writer already gave every byte the probe read, `[]` and a
scalar turning into block lists included. In Source mode it writes the key and opens File
properties, which is read-only here; in reading view it is not offered.

**Workspaces.** `workspaces.json` is a type in `scoria-formats`: the layouts by name, then
`active`, each layout `workspace.json` without `lastOpenFiles` and with `mtime` last. The probe's
ten file states replay through it to Obsidian's bytes, the delete of the active layout that
leaves `"active"` naming it included. A load closes every group and popout and hands the layout
to `apply_layout`, the half of `restore_layout` the launch uses; `workspace.json` waits for the
quit, where Obsidian wrote it a second later. Driven over the socket: a layout saved from the
probe's own `workspace.json` equals Obsidian's bar `mtime`. The drive found the keyboard left on
a closed group after a load, fixed.

**Unique note creator and Random note.** `zk-prefixer.json` holds `folder`, `template`, `format`,
and the Settings tab's rows write it. A taken name gets no counter: the time moves on a minute
until no note in the vault has that basename (`scoria_vault::unique::pick_name`, the clock passed
in). *Add unique internal link* creates nothing, is always a wikilink, and with a selection
checks the whole link text for the name. Random note lost the notice Scoria had made up. The
ribbon gained three buttons in the order `core-plugins.json` lists their plugins — unique note,
random note, workspaces — which fits both probes, each of which saw only its own; `dice` is
Lucide's `dice-3`, `sheets-in-box` Scoria's own drawing, both being Obsidian's art.

**Footnotes view and backlinks in document.** `footnotes:open` appends the `footnotes` leaf as
Obsidian wrote it, File properties' leaf being the model; the rows are
`scoria_cache::footnote_rows` over the one parser, first-reference order numbered 1..n, an
unreferenced definition last. Rows are read-only: the probe's one edit from the pane also rewrote
another definition's four-space indent as a tab. The backlinks block is a leaf's: no key on a
fresh one, `"backlinks": true` and `backlinkOpts` when on, `"backlinks": false` when off, and
the `backlinkInDocument` setting showing it on every leaf without a key. It draws the pane's own
rows (`render_section_list`) as a footer under the editor's last line and as the reading view's
last item. Both were driven headless; turning the block off while scrolled into it left blank
space, fixed. The block's sort menu and search filter are not drawn, the probe never having
driven them. The Backlinks pane got back one row per file with its matches under it.

**Note composer.** The bytes are `scoria-composer`'s, tested on the probe's before-and-after
files: the part that comes first is padded to end in a blank line with a bare `\n`, the second
untouched; two frontmatters become one, the target's keys first, a scalar clash taking the
source's value and a list clash the union. Links to a merged note are the rename planner's, the
link an extraction leaves is `scoria_suggest::file_link`, autocompletion's own. The source goes
through the delete path, so `trashOption` decides — the probe could not watch the system trash.
Inferred, not watched: an empty first part takes no padding; extract-heading under `embed`,
`none` and Markdown links; where the merged tab lands. Not driven: no agent could start a
compositor for this one, so the prompt and the confirmation have not been seen on screen.

**The merge.** Eight branches met in `workspace.rs`'s lists and `can_run`; every conflict was two
additions at one spot, bar the ribbon's array, whose declared length both sides had raised by
one. The target-directory trap is wider than first written: a worktree must isolate every crate
it changes, not `scoria` alone. The gate on the whole: 64 test binaries, 1,525 passed, 617 in
the app's bin.

### The unrunnable commands, 2026-11-09

With every row of the table above done, what phase 4 still lacks was counted the plain way:
`commands.txt`'s 244 ids against `EDITOR_ONLY` and `RUNNABLE` left 84 that could not be run. Four
clusters of them went out to four worktrees under one rule — build what the spec or a probe result
settles, and for the rest bring back the observation it needs rather than a guess. Ten ids run
now; the larger result is the list of what has never been watched.

**What runs.** `random-note` opens one of the vault's Markdown files (`Vault::random_note`, a roll
modulo the notes, so a canvas or a PDF never comes up) in the tab in hand; its ribbon button is
not drawn, the ribbon's captures never having shown it. `workspace:copy-path`,
`workspace:copy-full-path`, `open-with-default-app:open` and `open-with-default-app:show` are the
file menu's rows for the active file, and their names say which string each copies: "from vault
folder" is what `copy_path` wrote, "from system root" is `full_path_text`, the vault root joined
with the path and made absolute, because a vault opened by a relative path keeps that as its
root. `properties:open-local` opens File properties, the right dock's sixth tab: the first run
appends a `file-properties` leaf after the Outline — `{"file": <note>}`, icon `lucide-info`,
title "File properties", the shape Obsidian 1.13.7 wrote in the 2026-10-19 properties probe
(`file_properties_leaf_is_appended_in_obsidians_shape`) — and the pane draws the note's block
through the reading view's `Renderer::properties`, from the editor's buffer, so it follows
typing; no editing in the pane yet, and the leaf cannot be closed. `editor:toggle-line-numbers`
and `editor:toggle-readable-line-length` are the Editor tab's rows run from the palette:
`settings::toggle_command` maps each id to the `AppFlag` its row writes, so the two cannot
disagree about the key (line numbers are still only written, for Obsidian to read).
`editor:context-menu` raises the right-click menu of 2026-10-30 under the caret's row, and
`editor:focus` puts the keyboard back on the note the main area shows. Those last two rest on
their names; where Obsidian anchors the menu, and what Focus on last note does over a canvas,
are unprobed.

**A deadlock on the way.** `VaultState::app()` returns a read guard. Taken inside an `if let`
condition, or as an argument to `apply_setting`, it lives until the write lock is asked for: the
toggle commands' first cut hung their own test for forty-five minutes and would have frozen the
app. A change is built in a statement of its own, then written.

**Left out on purpose.** The caret, clipboard and undo ids (`editor:go-start`, `editor:copy`,
`editor:undo` and nine more) and the 1.12.7 `editor:table-row-duplicate` /
`editor:table-col-duplicate` are not in `names.txt`: Obsidian registers none of them on desktop,
the last two having become `-copy`, which run. `app:reload` has no renderer to reload.

**Blocked on gpui.** The window zoom's step is on record — a zoom level of ±0.5, factors 1.0954
and 0.9129, from the PDF probe's `webFrame` reads — but gpui keeps the scale factor to itself
and Scoria paints in pixel literals, some 1,900 of them, so there is nothing to apply it to;
the same reason a popout's recorded `zoom` is kept and not applied.
`window:toggle-always-on-top` is fixed at window creation in the pinned gpui, and Wayland has
no protocol for it.

**Waiting on a probe.** Each of these would write bytes or a string nobody has observed, so none
was built:

| Commands | The observation wanted |
| --- | --- |
| `note-composer:merge-file` | the merged bytes for Enter and Shift+Enter (the separator, with and without a trailing newline, and two frontmatters); what links to the source become (`[[A]]`, `[[A#H]]`, `[[A\|x]]`, `![[A]]`, `[x](A.md)`); where the source goes; the confirmation's text; Ctrl+Enter's new note |
| `note-composer:split-file`, `note-composer:extract-heading` | the prompt; the new note's and the source's bytes under each `replacementText` and link format; whether the heading line moves; the default name; the template key in `note-composer.json` and how `{{content}}`'s absence is handled |
| `zk-prefixer`, `insert-unique-link` | the three keys of `zk-prefixer.json`; the created path and bytes with the file empty; the second name within one minute; the template's expansion; the text the link command inserts |
| `random-note` (confirmed 2026-11-16) | current tab or new; whether the open note is drawn again; the empty vault's notice; the ribbon button's icon and place |
| `app:increase-font-size`, `app:decrease-font-size` | the step from 16 px, the clamps, whether `baseFontSize` is written, whether it needs `baseFontSizeAction` |
| `window:zoom-*` | the limits, a popout's `zoom` after one press, whether the main window's survives a relaunch |
| `theme:toggle-light-dark` | `appearance.json` after a run from `obsidian`, `moonstone` and `system` |
| `app:toggle-ribbon`, `app:toggle-default-new-pane-mode` | the file and key each flips over two runs, and any notice |
| `workspace:copy-url` | the clipboard for `Sub/My Note.md` in a vault with a space in its name |
| `workspace:show-trash`, `app:show-tab-switcher` | what opens, under each `trashOption`; the switcher's DOM and keys |
| `app:show-debug-info`, `app:show-release-notes`, `app:open-file` | what each shows |
| `backlink:toggle-backlinks-in-document` | the key on the markdown leaf's state, on and off; the block's DOM in both views |
| `footnotes:open` | the leaf's view type, state, icon, title and dock; the rows, the empty states, what a click does |
| `workspaces:*` | `workspaces.json` after two saves, a delete, a rename and a load; the modal's DOM; whether a load rewrites `workspace.json` at once |
| `editor:rename-heading` | whether it hides off a heading line; the modal; the bytes in the heading and in every link form to it; odd names; `alwaysUpdateLinks` off |
| `markdown:add-alias` | what is written before and after a value, over no frontmatter, `aliases: []`, a list and a scalar; where focus lands |
| `editor:context-menu`, `editor:focus` (confirmed 2026-11-16; Focus on last note widened, the menu turns over, its submenus built) | the menu's anchor and rows; Focus on last note over a canvas, a base, a PDF and an empty tab |

**The site, made true.** `compatibility.md` and `differences.md` had fallen three weeks behind;
every row of both was checked against the code. Eleven "not yet" rows came out (HTML in notes,
remote images, heading folding, the base view, `cssTheme`, the graph's depth and its
`graph.json`, drags in Files among them), about twenty real gaps went in, and three numbers
moved: the Core plugins tab has 29 plugins, not 35 (`CORE_PLUGINS`); the corpus ratchet is 1,008
of 1,009, the one note `edge/Probe Inlines.md`; the bundled font is Inter. Still stale and not
touched: the README and [[Specification]]'s header say 35, the site's index says 1007, `graph.md`
says depth is fixed at one, `commands.md` counts 133 runnable. And one fault of the app's:
`settings.rs` tags Inline title, Fold heading, Fold indent and Use [[Wikilinks]] "not in Scoria
yet", though all four are acted on. Brought up to date 2026-11-10, each number counted again
rather than copied: the README's phase 4 row and both "35"s (29 is the tab's, and the header now
says the spec's 35 is 1.12.7's strings), 1,008 on the index, the glossary, the architecture page
and [[Specification]]'s invariant, the local graph's Depth slider and the written `graph.json`
in `graph.md`, 190 runnable and the 54 that are not in `commands.md`, `switcher.md` and
`window.md`, and the four tags off, with the honesty ratchet's list growing by four. On the way
the index's known gaps, the reading view's and the Files pages' "not yet" rows and the Settings
page's list of rows not acted on were found as stale and corrected too.

**A harness trap.** Worktrees sharing one target directory overwrite each other's `scoria`
artifacts: a test run "Finished" and listed none of its new tests. `--config
'profile.dev.package.scoria.codegen-units=17'` gives a worktree's crate artifacts of its own
without rebuilding gpui. The gate was run again on the five branches together: 555 in the app's
bin, every new test by name.

### Multi-window, the design, 2026-11-09

Phase 4's one recurring blocker: *Open in new window* in every file menu, the `-window`
family of commands and `editor:open-link-in-new-window` all wait on a second window. The first
step was the observation, `tools/obsidian-probe/popout-windows.mjs`, recorded in
[[Specification#Observed popout windows, Obsidian 1.15.0]]: a popout is a root split of tab
groups and nothing else — no ribbon, docks or status bar — titled like the vault window; the
five commands move, copy, open a link into, open empty, and close one; and `workspace.json`
grows a `floating` split of `window` nodes, each a split with `x`, `y`, `width`, `height`,
`maximize`, `zoom` after its `direction`, absent until the first popout exists.

**The design, on what the code already has.** Every `TabGroup` owns its editor, reading view,
canvas, bases and PDF entities (the stash of `stash_active_group`), so a popout is a shell
over groups, not a second workspace: a `PopoutWindow` view per window, holding the
`Entity<Workspace>` and a window id, whose render asks the workspace for the groups assigned to
that window and draws them through `render_group` with the strip's new-tab and tab-list buttons
and no sidebar toggles, inside the same `frame_window_options` frame the Settings and Vaults
windows use. The workspace keeps a `Vec<WindowNode>` beside its root layout — id, the group
tree, bounds — that `layout_json` writes as `floating` after `right` (and omits while empty)
and `restore_layout` reopens on launch at the recorded bounds. The commands: `move-to-new-window`
takes the active tab out into a fresh window, leaving an empty tab when the group would be
empty; `open-in-new-window` copies it; `open-link-in-new-window` resolves the link and opens it
in a fresh window; `new-window` opens an empty one; `close-window` closes the focused window and
drops its groups; the file menus and the tab header's rows call the same three. Focus: gpui's
focus is per window, so `focus_main` and `refocus_main` have to act on the window the active
group is in, which means `active_group` carries its window; the control socket's `Scope::win`
becomes "the window the active group is in", with the Settings window's rule as the precedent.
What the gate-vault's `workspace.json` must survive: a `floating` key written by Obsidian is
held byte-identical by the layout writer today (unknown keys ride along), and must stay so
when Scoria starts writing its own.

**Order of work.** 1. the layout model and writer with the round-trip test over Obsidian's
recorded bytes; 2. `PopoutWindow` rendering one existing group in a second gpui window, with
focus and the control socket following; 3. the five commands and the menu rows, each checked
over the socket; 4. restore on launch; 5. drags between windows, if gpui's drag crosses
windows at all. Each step lands on its own.

**Step 1 landed, 2026-11-09.** `WindowNode` — an id, the group tree, and the node's own keys as
read — sits beside `layout_tree` as `windows`; its groups are in `groups` but not in the main
tree, so `close_group` and the last-tab rule count the main area's groups alone. `read_floating`
reads `floating` as `main` is read (a window whose files are all gone is dropped), and
`restore_layout` makes the popouts' groups without showing them; `active` naming one of their
leaves falls back to the main area until step 2. `layout_json` writes `floating` right before
`active` through `window_node_json`, which puts `children` and `direction` after `type` and the
bounds after those, and drops the key when no window is left — which needed `save_layout` to
write the file whole (`replace_config`) instead of merging into it: the merge kept every key the
fresh value had taken out, a sidebar's `collapsed` among them. The round-trip test reads the
probe's four-popout `workspace.json` (`crates/scoria/tests/fixtures/workspace-four-popouts.json`)
and writes it back byte for byte; over the socket, `groups.windows` lists each window's id,
bounds and tree. Checked in the app on a scratch vault seeded with that file: the write differed
in `active` alone, plus the `collapsed` a sidebar toggle removed.

**Step 2 landed, 2026-11-09.** `crates/scoria/src/popout.rs` is the `PopoutWindow` view: it holds
the workspace and a `WindowNode` id, redraws on the workspace's notifications, and its render asks
`Workspace::render_popout` for that window's groups — drawn through `render_layout` and the same
`render_group`, under `window_controls`, with no ribbon, docks or status bar, inside `client_frame`.
A `rendering_window` field names the popout while its groups render, which is how the strips know
their window's corners (the window buttons' padding, no sidebar toggles) and how a `DividerDrag`
names its tree; `tree`/`tree_mut` pick a popout's tree or the main area's, and `place_beside`,
`close_group`, `focus_neighbor` and the dimension helpers go through them, so a popout can be split
and closes with its last group. `workspace:move-to-new-window` is the one command wired: the active
tab leaves for a new group in a new window (the main area's only group is left holding an empty
tab, as observed; any other emptied group closes), opened with `cx.defer` because a window's first
frame is drawn inside `open_window`, and that frame reads the workspace — opening it from the
workspace's own update was a circular lease. The popout opens at 1024 × 800 inner, centered, and
its node records the bounds every frame — the surface less the frame's margin on each untiled
edge, since gpui's own inner bounds lag the inset by a configure and a window the compositor never
resized would be written at its outer size — so `floating` carries where the window ended up. The title follows the window's own most recently active group, and so does the
main window's now. Focus: `focus_main` puts the keyboard on the window the active group is in
(`active_window_handle`, without asking whether the window is up, since a window inside its own
update is out of the app's table and reads as closed), and each window's render honours
`refocus_main` for its own active group only. Closing: the desktop's close and the window buttons
run `drop_popout` (every group closed, the node gone, the keyboard back on the main area); a
popout's last tab closing closes the group and the window, which from inside the window itself is
done by the popout's render noticing its node is gone. The control socket follows the active group:
`keys`, `type`, `click`, `mouse`, `scroll`, `window`, `state` and `focus` act on or describe that
window, `state.groups.active_window` and `state.window.popout` say which, each window in
`state.groups.windows` has `open` and `title`, and the input methods take `window` (`"main"` or a
popout's id) for the one thing a person does that nothing else can — clicking into the other
window. Checked in a headless sway session over the socket: move, type into the popout (the text
reached the file), click back into the main window and into the popout by id, close the popout's
tab, the desktop's close, and a quit with a popout open wrote `floating` with the compositor's
size (900 × 700) and `active` naming the popout's leaf. Left for the later steps: the other four
commands and the menu rows (3), reopening popouts on launch (4), drags between windows (5); the
file menu and the modals still draw in the main window whichever window raised them, and a new
group's editor subscribes its find fields to the window it was made in.

**Step 3 landed, 2026-11-09.** The other four commands, each a few lines over what step 2 built:
`workspace:open-in-new-window` copies the active tab the way a split does (`copy_of_active_tab`,
now shared with `split_beside`) into `open_group_in_new_window`; `workspace:new-window` sends one
empty tab there; `editor:open-link-in-new-window` resolves the link against the source note
*before* the window opens — the new window's tab has no note to resolve from — then opens the
file in it, or makes the note a dangling link names, as following one does (an external link goes
to the browser, there being nothing to show in a window); and `workspace:close-window` closes the
window the command ran in, which is the focused one as the probe saw Obsidian pick it, not the
one holding the active group: a popout's groups go through `drop_popout` and the window with
them, and the main window's is the title bar's ×, edits and layout saved first, the popouts going
down with the workspace. The menu row: **Open in new window** (`lucide-picture-in-picture-2`, now
bundled) sits third in the `open` section of every menu the captures had it on — the Files view's
file row, a Links row, a Bases row, a bookmark (a group opens one window per note, inferred from
its "Open to the right" splitting once per note), the editor's link menu, and the view header's
More options after Split down, where it copies the leaf as the command does; everywhere else it
is a fresh tab on the row's file, as "Open to the right" makes one. The socket's `command` method
took a `window` parameter like the input methods, and runs the command in the active group's
window by default — a hotkey pressed there would — which is what lets `close-window` reach a
popout from outside. Checked in a headless sway session over the socket on a scratch copy of the
demo vault: new-window (one empty tab, "New tab - vault - Scoria", the active window), close-window
by default and by name, open-in-new-window (Home in both the popout's group and the main one),
Ctrl+Shift+W dispatched inside the popout, open-link-in-new-window on `[[Field card]]` from source
mode (Field card in the popout, Home untouched in the main area), the Files view's row through the
real menu (right click, the row read back over the socket, a click on it), and close-window named
`main` with a popout open, which quit the app and wrote `floating` with that popout. Left for the
later steps: reopening popouts on launch (4) and drags between windows (5); the tab header's own
menu (Close, Pin, Link with tab, Move to new window) is not drawn at all, so its "Move to new
window" row waits on that menu rather than on this; the canvas file card's menu has no open rows
yet either. The site's manual still describes v0.5.0 and gets the window commands with the release.

**Step 4 landed, 2026-11-09.** `restore_layout` makes the popouts' groups beside the main area's,
fills every group's views (the active one last), lets `active` name a popout's leaf, and ends in
`open_restored_popouts`, which opens each window at its recorded place through the same
`show_popout` the commands use: `maximize` honoured, a position on no display any more centred,
the window holding the active group opened last so it is the one in front, and the vault window
asked to come forward when the active group is its own — which a Wayland compositor may refuse
without an input token, so the active group also **follows the desktop's focus**:
`window_activated` makes the focused window's most recently used group active, in the main window
and in every popout, the way Obsidian's active leaf follows the window in front. Before this, a
window brought forward with Alt+Tab took the keys into the group of another. `zoom` is kept but
not applied.

Getting the size to survive a relaunch took three corrections, each found by reopening the probe's
four-popout file three times in a headless sway session and reading what was written back. The
rule: the opener asks for the inner size plus the frame's margin when Scoria's own frame is on
(Linux), and the recorder takes that same margin back off — **what Scoria asked for, not the
frame the compositor settled on**, because that is not known for some frames and a window opened
and recorded by the same rule reopens at the size it closed at whatever it got (step 2's recorder
read the negotiated decorations, and a window that came up with the desktop's frame grew by the
margin on every launch, 47 px a time in an XWayland run). The inset is set in the window's
constructor, before the first commit. And during the negotiation gpui reads Scoria's frame, then
the desktop's, then Scoria's again (sway does this with or without `border csd`); in the middle
phase the inset is 0, the compositor takes the whole surface for the window, and configures it at
that once the inset is back, so the window grows by exactly the margin on both axes — that grow,
before anything else changed the size, is put back once with `window.resize`. A window measuring
within a pixel of the size it was opened for is written at that size, against a fractional
scale's rounding. Checked: three launches, every popout written back at Obsidian's 980 × 759 and
1024 × 800; a fresh `new-window` records 1024 × 800; `active` round-trips. With a virtual keyboard
on the seat (`wtype -s 90000 -k F24`, held for the length of the drive — headless sway has no
keyboard otherwise, and gpui reads a window as active only on a keyboard enter), focusing Alpha,
Beta, the empty popout and the vault window with `swaymsg` moved `groups.active_window` each time,
and text typed through that keyboard landed in the window in front. Left: drags between windows
(step 5), the file menu and modals still drawing in the main window, and the tab header's menu.

**Step 5 landed, 2026-11-09: tab drags between windows, where the platform allows.** Observed first
([[Specification#Observed popout windows, Obsidian 1.15.0]], `drag-between-windows.mjs`): another
window's strip and content take a dragged tab exactly as their own do, a popout whose last tab
leaves closes, and a tab let go over no window makes nothing. gpui keeps the drag app-wide but
dispatches its drop only in the window that gets the release, and while the button is held the
desktop's implicit grab sends every move and the release to the window the drag started in — the
other window never hears it. So the source window does the work: its root's `on_drag_move` puts
the pointer on the screen (its own `window.bounds()` origin plus the position), finds the other
window whose screen bounds hold it, and runs the existing `tab_drag_moved` / `strip_drag_moved`
over that window's groups in that window's coordinates, from bounds every strip, tab and content
area measures while a drag is on (`measure_for_drag`, a `canvas` child writing into
`DragBounds`); the other window draws the lit zone or bar from the shared state. The root's
`on_mouse_up_out` drops there through the same `drop_tab_at_bar` / `drop_tab_on_group`, and the
active group then follows the desktop's focus, still on the source window — as Obsidian's active
leaf stayed with its focused window. **Wayland is left out**: a Wayland window is never told where
it is on the screen, so there the drag stays in its window (`compositor_name() == "Wayland"`);
crossing would need gpui to start a real `wl_data_device` drag. The drag ghost is drawn only in the
source window, where gpui draws it. Two fixes came with it: a tab dragged out of the main area's
only group leaves that group an empty tab (`keep_last_main_group`) rather than going through
`close_group`, whose last-group rule works on the active group — by then the target, whose tabs it
would have emptied; and the end-of-drag clean-up runs in every window's frame (`tab_drag_frame`),
not the main window's alone, so a drag ending in a popout no longer leaves the zones drawn
elsewhere. Checked under XWayland in a headless sway at scale 1, over the socket (which plays the
grab, every event to the source window) and with a real pointer — a `zwlr_virtual_pointer_v1`
client fed moves, press and release on stdin, since headless sway has no pointer and XTEST through
XWayland reaches nothing: vault window → popout strip (the bar lit in the popout, the tab after
Beta), popout → the vault window's right edge (the zone lit there, a split), a popout's last tab
out (the popout closed, its X11 window gone), the main area's only tab out (an empty tab left), a
drop over no window (nothing), and on Wayland a drag out of the window changing nothing while a
reorder inside it still works. In that harness a window's last frame after a drop reached the
screen only with its next one — the render log had the right strips and a pointer move over the
window showed them — which matches XWayland under a headless compositor rather than anything
here; the other desktops were tried the same day, see [[#Drags on X11 and macOS, 2026-11-09]].

**Modals and the file menu draw in their own window, 2026-11-09.** Until now every modal (the
quick switcher, the palette, the prompts, the choosers, Copy results) and the file menu was drawn by
the vault window's render alone, so one raised from a popout came up behind it, in the other
window, while its input held the keyboard in the popout. Now `overlay_home` latches a window when
one goes up: the active group's, which is where the keys or the click that raised it came from (a
right click and the header's More options both make their group active first). The window's render
draws the overlay only when it is that window (`render_modal_overlay`, `render_file_menu`), and the
menu's keyboard is taken and given back by that window's render alone (`sync_menu_focus`). Another
window's "no menu here" would otherwise throw away the place to go back to. A popout closed under
its overlay hands it back to the vault window. The node's handle stands for the window being open,
because reading the handle fails inside that window's own render, where its root is leased: the
first try did that, and nothing drew anywhere. The socket's `modal.window` names the popout, or
null for the vault window. Checked over the socket in a headless sway: the switcher opened and
picked from inside a popout (the note opened in the popout's group), the editor's right-click menu
drawn at the click in the popout, with Escape and a pick (Select all) returning the keyboard to the
editor there; the palette raised from the vault window drawn in the vault window, and one raised
and dismissed in the popout. Notices followed the same day.

**Notices show in their own window, 2026-11-09.** A notice went up in the vault window's corner
whatever window raised it. In Obsidian a Notice shows in the active window, so each notice now
records the active group's window when it goes up (`report`), and keeps it: one raised in the
vault window stays there after a popout takes the focus, and a renewal of the same text moves it
to the window of the renewal. Each window's render draws only its own (`render_notices`), the
popout 16 px off its bottom edge since it has no status bar. A popout closed under its notices
hands them to the vault window, by the same test as the overlays (`popout_open`, the handle
standing for the window). The socket keeps `notices` as the texts and adds `notices_window`
beside it, the popout's id or null for each. Checked over the socket in a headless sway: a notice
raised in the vault window read null and stayed null once `workspace:new-window` had opened a
popout; one raised there read the popout's id and was drawn in the popout's corner with the vault
window's empty (grim); closing the popout turned both to null.

**The tab header's menu and pinned tabs, 2026-11-09.** The last row the popouts waited on, *Move to
new window* on a tab, needed the tab header's own menu, which was not drawn at all. Probed first
(`tools/obsidian-probe/tab-header-menu.mjs`, [[Specification#Observed tab header menu and pinned tabs, Obsidian 1.15.0]]),
then built as `file_menu::Target::Tab`: the close rows (Close tabs after only with a tab to the
right, Close others and Close all only beside another), Pin or Unpin, Move to new window, and on the
active tab the splits, Open in new window and the view header's file rows, a markdown tab adding
Add file property, Find... and Replace.... A right click leaves the active tab where it is, so the
target names its group and index and the close and move rows act on that tab (`tab_menu_pick`);
an inactive tab's menu stops after Move to new window, as Obsidian's did. Left out for want of
anything behind them: Link with tab... (no linked panes, and the probe found no trace of what it
starts), Backlinks in document and the two view-mode rows (their labels in the other modes were
not captured), Merge, Export to PDF, Export as image, Open version history and the Open linked
view submenu. **Pinning** came with it: `Tab::pinned`, read from the leaf and kept whatever file
the tab moves to; `workspace:toggle-pin` is wired; a pinned tab draws its pin where the close
button was, always, and a click on it unpins; `workspace:close` on it unpins instead of closing;
`open_file` from a pinned tab opens a new tab first, which covers every way of opening a file;
Close others, Close all and `workspace:close-others` keep pinned tabs, Close all leaving the first
of them active. `set_pinned` writes `"pinned": true` after the leaf's `type` and again after its
state's inner `state`, and drops both when unpinned, byte for byte against the probe's file
(`a_pinned_leaf_is_written_in_obsidians_shape`). The socket's tabs carry `pinned`. Checked over the
socket in a headless sway: the inactive tab's short menu and the active tab's long one, Pin, a note
opened from the pinned tab landing in a new one, Ctrl+W unpinning, Close others and Close all from
the menu keeping the pinned tab, Move to new window on an inactive pinned tab carrying the pin into
the popout, and the quit writing both keys.

### Drags on X11 and macOS, 2026-11-09

Step 5's drags were checked under XWayland only. On a real X server (Xvfb with openbox, a
reparenting window manager, real XTEST input through `xdotool`), every case passed: a vault tab
onto the popout's strip, a popout tab onto the vault window's right edge (a split), a popout's last
tab out (the popout and its X window gone), the main area's only tab out (an empty tab left), the
only tab of another main group out (the group gone), and a drop over no window from either side
(nothing). Two things came out of it. **The ghost**: gpui paints the active drag in every window
that draws a frame, each at its own last pointer, so the window a drag lit up showed a frozen ghost
where the pointer had last left it; `TabDragPreview` now names its source window and draws nothing
elsewhere. **Positions after an un-maximize (gpui, not fixed)**: gpui's X11 backend takes a
`ConfigureNotify`'s `x`/`y` as the window's place on the screen, but a real (non-synthetic) one
under a reparenting window manager is relative to the manager's frame, and `set_bounds` drops the
origin on a resize. After openbox un-maximized a popout, `window.bounds()` read (1, 20) with the
window at (1551, 320): every drag to or from it then did nothing until a plain move sent a
synthetic event, and `floating` recorded the wrong place. The fix belongs in gpui
(`translate_coordinates` to the root for a non-synthetic event); it waits on a gpui pin bump or an
upstream change. On macOS the drags were driven over the socket only (from ssh the app may not
inject input or capture the screen): vault tab onto the popout's strip, popout tab onto the vault
window's strip, and drops over no window all passed, and an instrumented build showed the screen
arithmetic right; the split onto an edge and a popout's last tab out were not run, a person having
come to the machine. **Windows is untried**: the test box was offline. The control socket works
there, so the same drive plus a `SendInput` script in a `schtasks /it` task is what it takes.

### The week's leftovers, 2026-11-09

The verdict of [[Writer gate run]] named five things left open. Four needed no desk, only an
observation, and one probe took them all (`tools/obsidian-probe/gate-leftovers.mjs`, results
`results/2026-11-09-gate-leftovers.json`, Obsidian 1.15.0 under its own data directory): what
the second Mod+B does over `- **text**` lines, what the numbered toggle's second press leaves,
what `theme:switch` opens, and which button of the Update links prompt carries `mod-cta`. The
fifth, the table's re-pad on *entering* a cell, had been observed on 2026-11-08 and was waiting
on a decision, not a probe.

**What the probe said, and what changed.** The second Mod+B strips `- **one**` / `- **two**`
back to the bullets, and so does Scoria's — no change — but **one whole bullet line selected** is
wrapped after its marker too (`- **one**`, the selection kept from the line start), where
Scoria's single-line path had wrapped marker and all; `wrap_pieces` now starts a one-line piece
at the item's text and the selection keeps its own start when it took the marker in
(`one_whole_list_line_is_wrapped_after_its_marker`). One quirk recorded and not copied: over
task lines Obsidian's second press changes nothing, the bold staying; Scoria strips, and the spec
says why. The numbered toggle's second press **leaves bare lines**, indentation kept, and a
third numbers them again — Scoria's `line_prefix_plan` already did exactly that, now pinned by
`numbered_list_second_press_leaves_bare_lines`. `theme:switch` opens a **suggester prompt** —
Default with an Active flair, then the installed themes — and a pick writes `cssTheme`; the
workspace now opens its chooser with those rows (`ChooserPurpose::Theme`, a `flair` on
`chooser::Row`) and writes through the Appearance tab's own `SettingChange::Appearance`, so the
command is in `RUNNABLE` and `Alt + T` from `hotkeys.json` reaches it. **No button of the Update
links prompt is accented** and focus starts on Always update; Scoria's "Just once" lost its
`.cta()`, and Enter keeps updating once because the probe's Enter did nothing it could see.
Every observation is in [[Specification]] beside the paragraph it extends.

**The decision on the cell.** Obsidian re-pads a table on the first click into a cell with
nothing typed, and the ground rule is Obsidian's bytes, so Scoria's `open_cell` now does the
same: `table::repad` renders the table the writer's way, the editor applies it as one undo step
when the bytes differ, and the cell opens on its padded span (every entry path goes through
`open_cell`, so arrow keys and Tab re-pad too, which is a reading beyond the click). A padded
table is untouched, so a cell click on the gate vault's tables — all of them padded by day 3's
commands — writes nothing.

**Two harness traps.** This session's shell exports `LD_LIBRARY_PATH` for an alsa-lib, and
Obsidian's electron then fails on `GLIBC_2.43' not found` before a window opens; `env -u
LD_LIBRARY_PATH` in front of `run-block.sh` is the fix, written into the probe README. And a
script that does not close its CDP socket keeps `node` alive after its last step, so the runner
waits on it; the results file was complete, the kill was the way out.

### Day 7, the week closes, 2026-11-09

The last day of [[Writer gate run]]: chrome, bookmarks, settings and a hotkey. Scoria's half
split right and down, dragged a tab between groups, bookmarked a view, a titled heading and a
section (the section writing its block id into the note, as Obsidian's does), and wrote a
toggle, a dropdown and two sliders — the gate vault's first `bookmarks.json`, three keys on
`app.json`, the first on `appearance.json`. Obsidian's half rewrote all of them and **kept every
byte Scoria had written**, appending its own: the bookmark writer is a fixed point of Obsidian's
the way the canvas writer proved to be on day 5. `hotkeys.json` is Obsidian's, from nothing — the
last config file the harness had no real copy of — and Scoria reads it (`theme:switch` shows its
`Alt + T`, `custom`; the command got its handler that evening, see [[#The week's leftovers, 2026-11-09]]).

**The day's finding was the harness's, on the watched vault.** Obsidian had rewritten
`docs/scoria/.obsidian/workspace.json`, and `every_workspace_json_is_written_back_byte_identical`
failed on a dock width: `231.65450286865234` came back `231.65450286865232`, one ulp lower, a
different double. `ryu` prints both right, so the loss was serde_json's default float parser,
which is a fast path that is not correctly rounded in the last bit; the workspace `Cargo.toml`
now turns on `float_roundtrip`, and sixteen are green with the gate vault named. Every
`.obsidian` file goes through that parser; the deciding vault's own widths happened to parse
exactly, which is why six days never showed it.

One view fault fixed with the day, not a writer's: the Settings rows list kept one scroll
offset across tabs, so Appearance opened scrolled where Editor had been left (`select_tab` resets
a tracked handle now). Open after the week: the second
Mod+B over `- **text**` lines and the numbered toggle's second press (day 6), copy and paste on a
canvas (day 5), and `theme:switch`.

### Day 6, the marker stays outside the bold, 2026-11-09

The Writer gate's editing day, [[Writer gate run#Day 6, 2026-11-09]]. The Scoria half ran the
checklist cycle, Mod+L, the six highlight colours, Clear formatting, the inline and line toggles,
Shift+Tab and the five fold commands over the control socket on one note of the gate vault, each
checked on disk and round-tripped byte-identical, most without undo. Two view faults fell out and
are fixed: a fold that closed over the scroll anchor (`fold-more` up to the H1 from the middle of the
note) left the pane blank, and `refresh_folds` now moves the anchor to the hiding fold's own line
(`fold::hiding_line`); and Clear formatting over a selection with nothing to clear pushed an empty
undo step, because the prefix pass emitted an empty cut for every line without a prefix.

The Obsidian half, by hand, agreed byte for byte on Mod+L, a colour over a plain highlight,
same-colour-again and the reading-view click, and disagreed on two. Mod+B over two whole bullet lines writes
`- **text**` in Obsidian 1.15.0, the marker outside the pair, where Scoria wrote `**- text**` from the
probe's plain-line rows. Each line's piece of a multi-line wrap now starts at the item's own text
(`crates/scoria-text/src/buffer.rs`, `wrap_pieces`; test
`a_multi_line_selection_is_wrapped_per_line`), task boxes and ordered markers skipped by the same
prefix parse, which the specification marks as the parser's reading rather than an observation.
And `toggle-numbered-list` over four lines with two nested wrote `1.`, `2.`, `\t1.`, `3.`: Obsidian
numbers per depth, as its smart lists do, where Scoria's toggle counted straight down the selection;
`format::line_prefix_plan` now keeps a counter per indent width.

### Day 5, a dragged card rises, 2026-11-09

The Writer gate's canvas day, [[Writer gate run#Day 5, 2026-11-09]]. The Scoria half ran every
operation on both of the gate vault's canvases over the control socket and undid each to
byte-identical, and the first edit to the canvas Obsidian had rewritten on day 1 moved all of its
node lines into the edited-save key order the specification records — the rule's prediction, and a
28-line bet on Obsidian 1.15.0 still following a 1.14.4 probe. It does: one card moved by hand in
Obsidian came back with the other 28 lines byte for byte. Scoria's canvas writer is a fixed point of
Obsidian's.

The same save showed the one thing the API probe could not: a card dragged by hand goes to the end
of the nodes array. Obsidian's drag lifts the card to the top of the z-order, and the array is the
z-order. Scoria's view had `Scene::raise_selection` and never called it, so its drags left the line
in place. Now the first movement of a drag past the threshold raises the selection, inside the
move's `begin`/`commit`, so one undo restores the order with the position and a card already on
top records no step (`crates/scoria/src/canvas/view.rs`, `scoria-canvas` test
`a_raise_inside_a_move_is_one_undo_step_with_it`). Whether selecting without dragging raises too
is unprobed; the specification's write-behavior section carries the observation and that gap.

### Live Preview tables, driven, 2026-11-08

Three reports from the desk — Enter at the end of a table would not end it and typing then stopped
working; the note's title could not be edited; the caret vanished when arrowing down through a table —
turned into three probes against Obsidian 1.15.0 (`table-keys.mjs`, `inline-title-and-table-entry.mjs`,
`table-handles.mjs`), three records in [[Specification]], and the evening's five commits. The backlog
holds the per-entry account under [[UI parity backlog#The table cell keyboard, against the probe of 2026-11-08]];
this is the shape of it and what the drive at the end settled.

**The cell field lets go.** The stuck typing was a `CellEdit` that nothing closed when the caret left its
table, so every key went to a cell nobody could see. A cell now closes on undo, redo, a table command, a
click off the grid and any movement through the document; Arrow Up and Down walk the cells and leave above
the header or below the last row; Enter in the last row and Tab in the last cell append a row; Escape
writes the cell rather than discarding it, because Obsidian's typed text is already in the note.

**The inline title is the editor's field** (`title_edit`): a click edits it, Arrow Up from the first line
enters it selected, Enter hands a changed name to `rename_with_links`, Tab, Arrow Down and Escape return to
the document. An arrow key into a table opens its first cell, which is where Obsidian puts the caret.

**The handles and the "+" bars.** Grips above each column and left of each row, hidden until their strip is
hovered; a press selects the line, a drag moves it with the accent bar marking the edge it would land
beside, before or after by the pointer's half (`scoria_text::table::move_line`); 16 px strips under the last
row and past the last column append a line (`table::append_line`) and open its first cell. The commit
messages carry the mechanics: the bar follows the pointer out of the table, clamped to the nearest edge
line, and the editor's own mouse-up makes the move, so a release anywhere drops the line.

**The drag was driven after all.** Both records said the control socket could not make one; the
Bookmarks entry of the day before had already used `mouse` with a `button` on a `move`, which is exactly
a gpui drag. It ran in a **private headless sway session** rather than on the desktop:
`nix-shell -p sway grim`, `WLR_BACKENDS=headless WLR_RENDERER=gles2` with a 2400×1600 output at scale 2,
Scoria launched *inside the repo's own `nix-shell`* against that `WAYLAND_DISPLAY` (launched from the
sway shell it panicked with `NoWaylandLib`), `grim -o HEADLESS-1` for the screenshots, and the eight
drags the probe recorded replayed from the screenshot's geometry — nothing on the desktop touched or
captured, which is the same arrangement `tools/readme-recording` uses. All eight gave the probe's
orders (1 7 4, 4 1 7, 4 1 7, 1 7 4; A C B, B A C, B A C, A C B); the cursor landed in the moved row's
first cell (`6:2` for the row dropped last, the probe's own position) or the moved column's header cell;
the drop re-padded every cell to the delimiter's three characters, as the probe's bytes are padded;
autosave wrote the same bytes; and Escape then Undo returned the buffer and the file to byte-identical
each time. The screenshots show the grip appearing beside the hovered row alone, and while held the
handle filled in the accent with white dots, the row outlined and tinted, and the 4 px bar drawn under row 7,
where the pointer's lower half said the row would land.

Two traps for the next headless drive. A Unix socket path is at most 108 bytes, and the session's
scratch directory is longer than that: sway's `Unable to bind IPC socket` and the app's missing socket
were both that, and `/run/user/<uid>` is the place for them. And a screenshot of a scaled output is
physical pixels: window-local logical is the image coordinate divided by the scale, less the window's
position, which the first attempt got wrong by a factor and aimed every drag at the sidebar. The window
reports `active: false` in that session and takes every mouse and key event regardless.

**Still out:** the re-pad on *entering* a cell, which is a byte question (Obsidian rewrites the table on a
click into it) and wants its own decision before the gate week closes; the table commands, which act on
the buffer's caret and so do nothing for an open cell; the reading view's inline title; and what the title
does when it loses focus, which the probe did not ask.

### The Bookmarks pane, against Obsidian 1.15.0, 2026-11-07

The pane was the last dock pane never measured: text glyphs for icons, 24 px rows cut with an
ellipsis, a heading-style header, a one-item menu. `tools/obsidian-probe/bookmarks-pane.mjs` drove a
real 1.15.0 over it under its own `--user-data-dir`, and the pane is rebuilt to the record
([[Specification#Observed bookmarks pane, Obsidian 1.15.0]]).

**One tree for every dock pane.** `nav_button`, `pane_header`, `tree_row` and the filter field moved
out of `workspace.rs` into `crates/scoria/src/tree.rs`, generic over the host view, so the Bookmarks
pane — its own entity — draws with the code the Tags, All properties and Outline panes use, and a
measurement taken on one moves them all. The workspace keeps one-line wrappers.

**What it does now.** Lucide icons per kind (five fetched from Lucide: `bookmark-plus`, `folder`,
`globe-2`, `toy-brick`, `wrench`); rows that wrap; bookmarks of missing files not drawn; the active
mark on the open note's own row; "Collapse all" turning into "Expand all"; the search filter with
the groups above a match, its state in the leaf's `showSearch`/`searchQuery`; the tree keyboard;
Ctrl and middle clicks to a new tab; each kind's menu (a `Target::Bookmark` in `file_menu.rs`,
pinned by a test against the capture) with the row ringed while it is up; Rename on the row through
`inline_field`; New group as an "Untitled group" named on its row; a group's "Bookmark the active
tab..." landing in that group; drags that reorder or drop into a group, with the drop bar and the
accent fill. The model's moves (`get`, `update_at`, `insert_at`, `move_item`, `set_title`) are in
`scoria-formats::bookmarks` with their own tests.

**Every menu changed a little.** Obsidian writes two separators before a danger item and hides the
second; Scoria drew both. `file_menu::render` now draws one line per break, while `drawn` still
reports both, as the DOM has them.

**Checked over the control socket** on the probe's fixture vault: the pane against the
screenshot, a row's menu, Rename writing `title` after `path`, New group's bytes
(`type, ctime, items: [], title`), a click elsewhere committing a name, the filter's `del`, Escape
hiding it, the ring under the arrows, Collapse all. **Not driven:** a drag, since the socket has no
drag; it rests on the unit tests of `move_item`, `drop_zone` and `insertion_path`.

**The same day, the two bookmark modals and the header action.** `PromptSpec` gained `rows`:
a prompt drawn as Obsidian's settings-style modal — a fixed field, the text field and a dropdown,
each a `setting-item`, and a danger button alone at the left — measured off the probe's DOM. "Add
bookmark" and "Edit bookmark" use it, the dropdown listing the groups depth first, indented as
Obsidian indents them; a group's own "Bookmark the active tab..." preselects that group, and Save
on "Edit bookmark" moves the item when the group changed. Two traps, both found by driving it: the
dropdown's list hangs below the modal, so a pick there was a press outside the modal and cancelled
it; and the list is drawn deferred, so a pick took the keyboard away and Enter did nothing. A
second probe, `view-header-bookmark.mjs`, settled the header action: "Bookmarked", filled in the
accent, only while the file has a bookmark, and a click opens "Edit bookmark" — built with a
filled cut of Lucide's `bookmark`.

**Then the Files view's drags**, which closed that last item. A third probe,
`explorer-drag-look.mjs`, measured what the 2026-10-25 pass had only named: the dragged row's
accent fill, the target folder's whole block washed with its name in the accent, no wash at the
root, and the ghost — icon and name, then `Move into “Dest”` — 5 px off the pointer. The explorer's
rows are now a drag source carrying a `FileDrag`; the target is the folder under the pointer (a
file row's parent, the root below the rows), and a drop moves through the same rename path as
"Move file to...", so links follow `alwaysUpdateLinks` and the "Update links" question, and a
clash takes `available_path`'s ` 1`. A drop on the folder the item is in, or a folder on itself or
below itself, does nothing (`explorer::drop_moves`). The Bookmarks pane takes the same payload,
and its dock tab opens under a held drag, since Scoria shows one left pane at a time.

**Driven, not only tested.** The control socket's `mouse` method makes real gpui drags (a move
that names the held button), so `Gamma` → `sub`, a Files row through the Bookmarks tab to above
Alpha, `Image.png` into "Group one", and `Alpha` onto a `sub` that already has an `Alpha.md`
(arriving as `sub/Alpha 1.md`, the other untouched) all ran in the app with the bytes checked.
Once in that session a click and `file-explorer:open` were both ignored until a stray mouse-up
went in — consistent with a drag gpui still held — and five attempts to repeat the sequence never
did; noted, not explained.

**Bookmarks follow renames.** The clash drop showed the bookmarks of `Alpha.md` left pointing at
nothing — true of every rename Scoria made, not only drags. `bookmarks-rename.mjs` settled what
Obsidian writes: each `path` rewritten in place, folders taking their contents, a delete leaving
the bookmark. `Bookmarks::rename_path` does that from `finish_rename`, and only writes when a
bookmark is touched.

### The file tree renames on the row, 2026-11-05

The other gap day 2 filed
([[UI parity backlog#The explorer renames in a modal where Obsidian edits the row in place]]).
Obsidian names a file on the row in the tree; Scoria opened a dialog in the middle of the window.
F2 on a focused row and the menu's "Rename..." now both turn the row's own label into a field
with the name selected, and no dialog appears on either path.

**One implementation, not a second one.** Obsidian has two inline renames — the view header's
`.view-header-title` and the tree's `.nav-file-title-content` — and they behave alike, so the
header's machinery was lifted into `inline_field.rs` and the header was moved onto it in the same
change rather than the tree getting a copy. The module holds the shaping and painting (the text as
a shaped line, with the selection and the caret drawn into it), the press that lands the caret at
the offset the pointer hit, the platform input method's half so composition and dead keys work,
and the editing keys — the same `text_input` actions under the same key context, so a field edited
in place takes the keys a field in a box does. A host says only where its field is and what
committing means: `Host::editing`, `Host::commit`, `Host::cancel`, three methods each for the
workspace and the explorer. `title_field.rs`, the text model, is unchanged and still free of GPUI.
The extraction is what makes the tree's field *proven* rather than new, because the code it runs
is the code the header has been running since 2026-10-29.

**What the tree's field does, each line of it measured.** The 2026-10-25 pass is the record
([[Specification#The 2026-10-25 pass: real drags, and the inline rename committed]]), and every
row of its table was driven in the app afterwards on a scratch vault:

| | Obsidian | Scoria |
| --- | --- | --- |
| F2 on a focused row | the label becomes the editor, the **basename** selected (`Beta`, `cover` — never the extension) | the same |
| typing | the name changes on the row, the file keeps its old one | the same |
| Enter on a free name | renamed, editor closes | renamed, editor closes, then the Update links prompt where links move |
| Enter on a `.png` | `cover` → `renamed cover` gives `renamed cover.png`, the extension kept unasked | the same |
| Enter on a taken name | **refused silently**: tree unchanged, no notice, no modal, the editor stays open | the same |
| Enter on an empty name | the same | the same |
| Escape | the editor closes, the name is as it was, the row keeps its ring | the same |
| the menu's "Rename..." | the same editor, name selected, no modal | the same |
| a press inside the field | — | the caret lands where the pointer did, as the header's does |

**The silent refusal cost a split in the vault.** Obsidian's answer to a name the filesystem will
not take is to *leave the field open* and say nothing — the probe typed `Alpha` over an existing
`Dest/Alpha.md` and then an empty name, and both times the tree was unchanged, `notices` was empty
and the editor was still up with the typed text. That is not this crate's usual habit, and the row
is the right place for it: the field is where the answer is, so there is nowhere a notice would
belong. But it only works if the refusal is known *before* the field closes, and Scoria's
collision check lived inside `Vault::rename`, which cannot be asked without doing the rename. So
`Vault::check_rename` is now the validation half on its own — the name, the source, a destination
already taken, a folder moved into itself — and `rename` calls it, which is what keeps the two
answers from drifting. `check_rename_answers_for_rename_without_touching_anything` pins both
halves: every refusal, the three allowed cases (a free name, a case-only rename, a rename onto
itself), and that asking moves no byte.

The first attempt closed the field and raised the Update links prompt on a colliding name, which
the app caught and no test would have.

**A field is painted, so it needs a height.** The first build put the shaped line in the row and
drew nothing at all: a `canvas` has no size of its own, and the row's label had no height to give
it. The state dump was right the whole time — `renaming: { text: "Beta", selection: [0, 4] }` —
which is the argument for the control socket seeing what the painting sees.

**The keyboard, and the ways a field has to go away.** An open field takes the keyboard under the
`TextInput` context, so the tree's own keys are off while it is up and Enter and Escape reach the
field; `MenuFocus`, the "focus while open, restore after" helper a menu uses, puts the keyboard
back on the tree afterwards. Four things close a field besides Enter and Escape: a press on
another row, the context menu opening, the tree being focused or revealed from outside, and the
row leaving the tree. The last is the one that matters — a field whose row no longer exists is
painted by nothing and would hold the keyboard with nothing on screen.

**Still as it was:** the view header's menu "Rename..." and `workspace:edit-file-title` keep the
centre prompt, and so does the Files header's New note. What Obsidian does on those is either
unprobed or different in its own way, which is filed as
[[UI parity backlog#The Files header's New folder asks for a name before it creates anything]] —
and correcting that is how this entry's own claim about New note turned out to be wrong.

### The third button on the rename prompt, 2026-11-05

The gap day 2 filed and argued for closing inside the week rather than after it
([[UI parity backlog#The "Update links" prompt is two buttons and Scoria's own wording]]).
"Always update" is the only control a person reaches in either app that writes
`alwaysUpdateLinks: true`, so until it existed the gate's harness had no way to get an `app.json`
holding the key — which is the week's second job, the same reason days 4 and 7 go looking for
`templates.json`, `daily-notes.json`, `switcher.json`, `types.json` and `hotkeys.json`.

**The modal is now Obsidian's, string for string.** Title **Update links**, two lines that name
neither the file nor the new name — "Do you want to update internal links that link to this
file?" and "This will affect 3 links in 2 files." — and three buttons in Obsidian's order with no
Cancel: **Always update**, **Just once**, **Do not update**. The record is the drag pass
(`tools/obsidian-probe/results/2026-10-25-explorer-dnd.json`, step `s05`), whose counts were both
1, so the singular is what was observed and the plural is the inference — Obsidian writing "1 link
in 1 file" rather than "1 link(s)" is what says it pluralises at all.

**`PromptSpec` grew a row rather than a third label.** `confirm` and `secondary` name buttons but
not their order, and the default row puts Cancel between them, so a field for a third button could
not have produced Obsidian's three-in-a-row-with-no-Cancel. `buttons: Vec<PromptButton>` is the
whole row when a prompt states one — each a `{ label, action, cta }`, where the action is one of
the four things the default row already did — and empty, which every other prompt leaves it, is
that default row built from `confirm` and `secondary` exactly as before. `detail` became a `Vec`
in the same change, because Obsidian's two lines are two lines. The row is computed in one place
(`Prompt::buttons`) that both the painting and the control socket's state dump read, so a driver
can now see `["Always update", "Just once", "Do not update"]` instead of aiming at pixels.

**Escape is "Do not update", which the entry had not noticed.** Obsidian has no Cancel because by
the time its modal is up the file has already been renamed — the drag pass dismissed it with
Escape and the linking file stayed byte-identical *while the move stood*. Scoria asked first and
renamed after, so Escape abandoned the whole rename: a fourth answer Obsidian does not have.
Escape and a click outside now finish the rename without rewriting. Scoria still asks before it
renames rather than after, which is not observable — all four answers leave the same bytes — and
is left that way because the ask-path already validates the new name before anything moves.

**Always update writes the setting before it renames, and a failed write takes the rename with
it.** The order matters for exactly the reason this button exists: a rename that rewrote links
while `app.json` still said to ask is the divergence the day-2 fix closed, so if the config write
cannot reach disk the prompt stays up with the error on it and nothing moves.

**Driven in the app on a scratch vault**, never the gate vault, all four answers against a vault
whose `app.json` held only `trashOption` and whose `Two.md` had no trailing newline:

| Answer | The file | The 3 links in 2 files | `app.json` |
| --- | --- | --- | --- |
| Always update | renamed | rewritten | `alwaysUpdateLinks: true`, `trashOption` kept |
| Just once | renamed | rewritten | untouched, byte for byte |
| Do not update | renamed | untouched, same sha256 | untouched |
| Escape | renamed | untouched, same sha256 | untouched |

and the rename after **Always update** asked nothing and reported "Updated 3 links in 2 files.",
which is the written key being read back.

Two unit tests, both checked against deliberate breakage rather than trusted for being green:
`the_update_links_prompt_is_obsidians_three_buttons_and_two_lines` pins the strings, the order and
which button is accented (swapping the plural's arms and dropping the `cta` each fail it), and
`always_update_writes_the_key_and_the_next_rename_reads_it` pins the config write — the key true
in the file, the key already there surviving, and `update_links_automatically` reading it without
a reload.

**Still unprobed:** which of the three buttons Obsidian gives `mod-cta`. The probe recorded labels
and not classes. Enter therefore keeps doing what it did before the third button arrived —
updating once — and "Just once" is the accented one.

### Day 2, files and links, 2026-11-05

The sheet's day 2 in Scoria — rename, move, delete, a note created from an unresolved link, the
Files header's New note and New folder, two sort orders — with the run, the evidence and what is
still owed in [[Writer gate run#Day 2, 2026-11-05]]. The writer came out of it clean on every item;
what the day caught was a default, and the default had been hiding a feature.

**`alwaysUpdateLinks` read an absent key as on; Obsidian reads it as off.** The gate vault's `app.json`
holds only `vimMode`, so the rename of `Note F` — 6 inbound links in 6 files, two
aliased — rewrote all six **silently**. Obsidian would have raised its **Update links** modal and
written nothing but the rename unless the person chose a button. The evidence was already in the
repository: Obsidian's row reads "Turn off to be prompted to update links after renaming a file",
and it rendered that toggle **off** on a vault whose `app.json` the probe wrote as `{}`
(`tools/obsidian-probe/results/2026-10-25-ui-rules.json`) — the gate vault's situation exactly. The
2026-10-25 drag pass, which set the key to `false` deliberately, saw the modal on every basename
change.

[[Specification]] had said both things at once: its file-operations line gave the default as on
while its own Files and links table gave the toggle as off. The table is the probe's, so the line
was wrong, and `CLAUDE.md`'s rule applies in the mild form — the spec disagreed with itself, and the
observation decided it.

**Two defaults, and dead code came alive.** `Workspace::update_links_automatically` now reads an
absent key as `false` and `ALWAYS_UPDATE_LINKS`'s row default matches it. Nothing else needed
changing, which is the part worth recording: `rename_with_links` has carried the whole ask-path
since file operations landed — it previews the rename, skips the question when no link would move,
and opens an "Update links?" prompt otherwise — and **one inverted default had made all of it
unreachable on every vault that has never written the key**, which is every vault nobody has
changed the setting in. Rebuilt, the inverse rename raised the prompt for the first time on a real
vault, and confirming it restored the six files byte-for-byte.
`a_vault_with_no_always_update_links_key_asks_before_rewriting` pins the default, asserting first
that the fixture does not write the key — a default test that writes the value it is testing
asserts nothing — and then that something is actually there to ask about, so the `links == 0`
shortcut cannot pass it vacuously.

The prompt's *shape* is not Obsidian's: two buttons where Obsidian has three, Scoria's own sentence,
and the file name spelled with its extension. Filed as
[[UI parity backlog#The "Update links" prompt is two buttons and Scoria's own wording]]. The missing
third button is **Always update**, which writes `alwaysUpdateLinks: true`; `PromptSpec` has
`confirm` and `secondary` only, so it needs a field. Worth building inside the week, because that
button is the only path by which either app writes the key, and the week's second job is to leave
the harness a real copy of the config files nothing has ever written.

**What the day proved about the writer, beyond the sheet.** Three properties the harness cannot
reach, each now shown on a real vault:

- **The rename is its own inverse.** Six links rewritten and rewritten back left every one of the
  six files byte-identical to `snapshot-2026-11-04b`. Both aliases survived both directions, and the
  renamed note's own bytes — its `# Note F` heading included — never moved.
- **The link rewriter preserves a missing trailing newline.** `Note B.md` and
  `Note A.md`, two of the five notes Obsidian left without a final newline on day 1, each had a
  link rewritten and each still ends without one. Day 1 proved this of the editor; the rewriter is
  a different write path, reading and writing the file without the editor in it at all.
- **A move and a delete rewrite nothing.** The move, because `shortest` plus a unique basename
  leaves `[[Note C]]` resolving from anywhere — `rename_preview("B.md", "Sub/B.md")` is
  `(0, 0)` in the unit tests and now on a real vault too. The delete, because Obsidian rewrites no
  links on one: the linking note came back with the same sha256, and its link reported as uncreated.

**A claim withdrawn before it was filed.** The "Move file to…" chooser offered no vault-root row
with the file at the root, which read as a missing row; with the file inside `Archive` it offers `/`.
It excludes the folder the file is already in. Whether Obsidian does the same is unprobed, and it is
recorded as a question rather than a gap.

**The Obsidian half ran by hand, and day 2 passes.** It could not be driven from here:
`tools/obsidian-probe/README.md` forbids pointing the harness at the gate vault while a byte-level
run is open, and the rule is right — a probe script in the deciding vault would give it a third
author, which is the one thing that vault is chosen for. Two of its four answers were a person's
eyes, and one of those two mattered more than any byte in the diff.

**The two link rewriters are byte-identical on a real vault**, which is the result only Obsidian
could give. Obsidian rewrote the same 6 linking files in one batch at `00:06:02.899`–`.906` and left
`Note F.md` itself untouched at day 1's mtime — a rename's signature, since the rename is
a directory operation and the links live elsewhere — and all six then verified OK against
`<vault>-2026-11-04b.sha256`. Scoria had already renamed away and back to the same bytes, so both
writers are exact inverses of themselves *and* agree with each other, aliases included.

**The modal appeared, so the default is settled on this vault and not merely inferred.** That was
the fix's premise, and `app.json` corroborates the button: it still holds only `vimMode`, so the
answer was Just once rather than Always update, which writes the key. The methodological point is
worth keeping: **the bytes could not have settled this.** "Default off, prompted, answered Just
once" and "default on, rewrote silently" leave identical bytes — the same `app.json`, the same six
rewritten files. A gate that reads only diffs would have confirmed the inverted default. The day's
central finding was reachable only because someone watched the screen, which is the argument for the
mixed-use half of this gate existing at all.

**One gap filed from the other half.** Obsidian named the new note by editing the row's own label in
the file tree; Scoria opens a centre prompt for both F2 and the header's New note. Filed as
[[UI parity backlog#The explorer renames in a modal where Obsidian edits the row in place]] — and it
is wiring rather than new behaviour, since `title_field.rs` is already the `contentEditable` text
model for the view header's inline rename and was deliberately kept free of GPUI to be reused.

`app.json`, `appearance.json` and `core-plugins.json` were all rewritten with identical content when
a settings pane was opened — the documented trap, mtimes moved and no bytes — so they are attributed
and dismissed. `snapshot-2026-11-05` closes the day.

Worth saying once, because the note itself says it: **days 1 and 2 ran on the same calendar night**,
half an hour apart. The week is a week of operations so far, not of elapsed time.

### The gate week starts, 2026-11-04

The gate's other half — a week of a person using both apps on the same
folder — is set up and running, and [[Writer gate run]] holds the sheet, the
traps and the log. Three things had to be settled first.

**The harness still passes.** Fifteen properties over the corpus and over
The gate vault, green in 3.6 s with everything recompiled. Worth re-running before
starting the week rather than trusting the 2026-10-18 result: the theme
registry, 85 languages of highlighting and the whole Bases run landed in
between, and a week of mixed use spent on a writer that had regressed would
be a week wasted.

**The October blocker is gone, and the clean diff means nothing.** The vault
was registered in Obsidian on 2026-10-22 12:50 — which is what wrote its
`app.json`, `appearance.json` and `core-plugins.json` — so "the vault is not
registered in Obsidian yet" no longer holds. `diff -r snapshot-2026-10-25`
is clean, but every file in it was last touched on 2026-10-22 or earlier, so
that is the diff of an inert folder. **A clean diff over a vault nobody
touched is zero evidence, not a pass**, and saying otherwise is the one way
this gate can be passed without being met.

The registration bought something real, though: the gate vault's `.obsidian` now
holds four modelled files, and the config property's per-set
`checked > before` assertion means they genuinely round-tripped — where
[[#Four small entries and a URI, 2026-11-02]] recorded that set as passing
vacuously on a `.obsidian` that held only `workspace.json`.

**Two vaults, and only one decides.** The verdict rests on the gate vault because
only Scoria and Obsidian ever write to it, so a moved byte has exactly two
suspects — which is the question a diff has to answer. `docs/scoria` is the
folder actually lived in (edited today; Obsidian rewrote its `.obsidian` on
2026-10-30 and 2026-11-02), so it is watched for free through git, but a byte
that moves there has a third possible author in the repo's own tooling and
cannot settle anything. The thinness of the deciding vault is the price of
attribution, and it is why the week is driven by a sheet covering all twenty
Writer items rather than by organic use: ten notes used organically would
touch three of them.

`tools/writer-gate/gate.sh` is the procedure, wrapped as `just gate-check`,
`just gate-baseline` and `just gate-status`. It keeps the layout
[[#The gate run opens, 2026-10-18]] established — copies in
`$SCORIA_GATE_DIR`, not hashes alone, because a hash says a file
moved and the next question is always which bytes — and adds the daily shape:
check against yesterday's snapshot, attribute whatever moved, then take
today's. `check --from-first` gives the cumulative diff. `snapshot-2026-11-04`
is the baseline, 17 files, its manifest verifying against the vault.

Beyond the diff, the week has a second job. `templates.json`,
`daily-notes.json`, `switcher.json`, `hotkeys.json` and `types.json` are
modelled and written but ratcheted nowhere, because Obsidian creates none of
them until a setting in that plugin is written and no set on this machine has
one. Days 4 and 7 write exactly those settings, so the week should leave the
harness its first real copy of each.

One trap found in the setup and recorded in the note: this vault's `app.json`
has `"vimMode": true`. Scoria models the setting and writes it back, but
nothing in the editor acts on it — there is no modal editing anywhere in
`scoria-text`. Obsidian's editor is modal this week and Scoria's is not, so
the same keystrokes will not produce the same text. It stays as it is: it is
the user's real setting, and the gate is about their real vault.

### Syntax highlighting breadth, 2026-11-04

[[UI parity backlog#Syntax highlighting covers the 171 names Obsidian highlights]],
from eleven languages to 85, under 122 names with Prism's aliases.

**The grammars are written out by a script, not by hand.** Prism builds most
of its languages at load time: TypeScript is `extend('javascript')`, C++ is
`extend('c')` with keys spliced in by `insertBefore`, `js-extras` reaches
into JavaScript after it has loaded, and `jsdoc` adds a `doc-comment` to it.
The grammar a language *ends up* with is only known once everything has
loaded, and the key order — which is load-bearing — is the order those
operations leave. Re-deriving that chain by hand for fifty languages is
where a port goes wrong, so `tools/prism-port/port.js` loads Prism, walks the
finished grammar objects and writes each one out as the crate's `static`
data, key for key. A grammar object two languages share is written once, in
the first one's file, and a language reaching another's top level (markup's
`<script>` holds JavaScript) refers to it. The script also translates the
regexes from JavaScript's syntax to `fancy-regex`'s: `/…/i` to `(?i)`, `\/`
and the other identity escapes to the bare character (Rust reads `\<` as a
word boundary), `[`, `&` and `~` escaped inside a class, a bare `{` that is
no quantifier escaped, `[^]` and `[]`, `\uXXXX`, and the one pair of UTF-16
surrogates Prism uses for "an astral character", which Rust has no
surrogates to name. All 3,654 patterns compile.

**The load order had to be Obsidian's, and the corpus settled it.** Loaded
through Prism's own `loadLanguages()`, Prism reproduced every Obsidian sample
but one: JavaScript's `regex-source` came out with its pattern tokenized,
where Obsidian's `ab+c` is a bare string. That is what loading `regex`
before `javascript` does, and the loader re-loads a language when one of its
optional dependencies arrives. Loading `prism.js` (markup, css, clike,
javascript) first, every other component through the loader, and `regex`
last on its own reproduces all twenty Obsidian samples byte for byte, so
the script loads it that way. Two finds from the walk: `xml` is not an alias
of `markup` but a clone taken before CSS and JavaScript gave markup its
`<style>` and `<script>`, so it is its own language (with `ssml`, `atom` and
`rss`); and loading `cilkc` turns `c` itself into Cilk C, so `cilk-c` and
`cilkc` are aliases of `c`, as they are in Obsidian.

**A second corpus, from Prism itself.** The Obsidian corpus has twenty
samples. `port.js` also renders a longer sample per ported language from
`tools/prism-port/samples/` through the same Prism and writes
`tests/corpus/prism-1.29.0.json`; since that Prism matches Obsidian on all
twenty of Obsidian's, it stands in for Obsidian on the rest. Every
language in the table must have a sample there
(`every_ported_language_has_a_prism_sample`), and all 85 match byte for
byte. It caught the hand-ported Nix, which was not Prism 1.29's grammar —
`rec` was a keyword and `-` was not an operator — so Nix is generated now
too. The other hand ports (clike, css, diff, go, ini, json, python, rust,
toml, yaml) matched as written and stay hand-written.

**Three hooks are ported, because they change colour.** `hooks.rs` holds
`tokenize_language`, which is `Prism.highlight` without the stringify, and
both views paint from it. JSX's `after-tokenize` turns the text between a
tag's open and close into one `plain-text` token, so `<p>if "x"</p>` does
not paint `if` as a keyword. Markdown's highlights a fenced block's body in
the fence's language (Prism does it in its `wrap` hook; here it happens on
the tokens, so the painter sees the runs). PHP's, through
`markup-templating`, treats code holding a `<?` as markup with PHP islands:
each `<?…?>` is swapped for a placeholder, the rest tokenized as markup and
the islands put back as `php` tokens — and since the engine's nodes are
ranges of the text it was given, the markup's ranges are mapped back from
the placeholder text onto the source. Markup's `wrap` hook, an entity's
`title`, is reproduced in `to_html` for the corpus only. Not ported:
GraphQL's, which adds aliases no rule styles, and `js-templates`', which
highlights a tagged template's body (`` html`…` ``, `` css`…` ``) in its
tag's language — Scoria paints that body uncoloured, filed in the backlog.

**What came in.** The list asked for — TypeScript, JSX, TSX, C, C++, C#,
Java, Kotlin, Scala, Swift, Ruby, PHP, Lua, R, Haskell, SQL, GraphQL,
Markdown, LaTeX, PowerShell, Batch, Makefile, Dockerfile — with what they
stand on (JavaScript, markup, Bash), and, since the script makes one more
language a sample and a line, the next tier by what notes hold: shell
sessions, Objective-C, Dart, Perl, Julia, Elixir, Erlang, Clojure, OCaml,
F#, Zig, SCSS, Sass, Less, regex, JSON5, Protobuf, HCL, nginx, Apache,
properties, systemd, git, CSV, Vim, Groovy, MATLAB, Arduino, CMake,
CoffeeScript, Crystal, D, Elm, Fortran, GLSL, Lisp, NASM, Nim, Pascal,
Prolog, Racket, Scheme, Solidity, Tcl, VB.NET, Verilog, VHDL and WebAssembly.
84 of the 171 names the Obsidian probe saw highlighted now resolve. The
generated files are some 17,000 lines, mostly because JSX and TSX are
clones of markup with JavaScript inside; they cost nothing until a fence
names them, since a grammar's regexes compile on first use.

### Dock pane keyboard and the outline highlight, 2026-11-04

Probed first, on Windows this time: `tools/obsidian-probe/dock-menus-keys.mjs`
drove Obsidian 1.14.5 with its own `--user-data-dir` on port 9235 (raw run in
`tools/obsidian-probe/results/2026-11-04-dock-menus-keys.json`, two screenshots
beside it), and the findings are
[[Specification#Observed dock pane menus and keyboard, Obsidian 1.14.5]] and the
highlight paragraph of the outline section. The 2026-10-22 run had seen no menu
on a tag or outline row and left open whether its right click had even arrived;
this one moved the pointer first, recorded every `contextmenu` on the document in
the capture phase with whether it was default-prevented, and read
`getEventListeners` up each row's ancestors. The answer is plain: those rows
have no `contextmenu` listener, the event arrived and nobody took it, so there
is no menu to build. The property row, the control, did raise its menu, and
showed something new: on `tags`, `aliases` and `cssclasses` Rename and Delete
property are `is-disabled`. The keyboard was never focus on an element --
`document.activeElement` stays `body` -- but the active leaf's scope: once the
pane is the active leaf (its dock tab, its empty space), Down and Up move a
`has-focus` ring, starting at the first row or the last, stopping at the ends;
Left folds an open parent or climbs to the parent; Right only opens a folded
row; Enter and Space are the row's click; everything else is not the pane's.
The highlight is one rule, `.suggestion-highlight { font-weight: bold }`.

Built: `panes::tree_key` is the keyboard as a function of the visible rows
(`NavRow`: depth, children, folded) and the ringed index, returning a
`NavMove`, unit-tested on the probe's tags tree. The workspace has one
`dock_tree_focus` handle for the three lists, which carry the `DockTree` key
context and its five actions (`dock_tree::TreeUp`, `TreeDown`, `TreeLeft`,
`TreeRight`, `TreeActivate` on enter and space); a press anywhere in a list, or
a click on the pane's dock tab, takes the keyboard, and a row's own click then
hands it on (the search box, the editor) as before. Each pane remembers its
ringed row by its own key -- the tag's lowercased path, the property's name,
the heading's index, which goes with the note as the folds do -- and the ring,
a 2 px `--background-modifier-border-focus` border laid 2 px outside the row
with a 10 px radius so nothing moves, is drawn only while the handle holds
focus, as Obsidian draws it only in the `mod-active` leaf. (It was a
zero-blur spread `BoxShadow` first, Obsidian's own shape, and on this machine
that painted nothing at all; the PDF find bar's miss ring is drawn the same
way and is worth a look on Windows.) The tags and properties lists gained scroll handles so the
ring stays in view. `keyboard_is_parked` treats the handle as parked once its
pane is off screen. The outline's matches are bold in the row's own colour
rather than the accent, and the property menu disables Rename and Delete on the
three reserved keys. The dump's `tags_options`, `properties_options` and
`outline_options` gained `focused`, and `right` gained `tree_keyboard`.

Seen working over the control socket on a debug build, on a copy of the
probe's vault: the Tags tab's click gives the tree the keyboard (`DockTree` on
the focus stack), Down twice rings `common` then `project`, Left folds
`project` and Right opens it, Up stops on `common`, Enter searches
`tag:#project` with the search box focused; on All properties Up from nothing
rings the last key (`status`), Space searches `["status"]`; on the Outline
Left climbs from `Third level under second` to `Second level`, a second Left
folds it, Right opens it, Enter and a row click both put the cursor on the
heading and the editor in focus. The ring was checked on a screenshot.

Not built, on purpose: Escape, Home, End, F2 and Delete in the panes, which
Obsidian leaves alone (F2 reaching the note title is the global hotkey, which
Scoria already has).

### The font pages, quick font size and the app icon, 2026-11-04

The last of the Appearance tab. [[#The Appearance tab's pickers, 2026-11-02]] left three things in
[[UI parity backlog]]: the font rows were text fields where Obsidian's are pages, and two rows were
missing because nobody had seen what they write.

**The probe.** `tools/obsidian-probe/font-pages.mjs`, run on the Windows machine with a
`--user-data-dir` and a CDP port of its own so the person's Obsidian stayed open beside it. It
clicks through a font page — three picks, a typed name, a drag, every Delete — and diffs
`appearance.json` after each; toggles Quick font size adjustment and wheels a note with Ctrl held;
and presses Choose on Custom app icon, with the native dialog answered from inside the renderer
(`@electron/remote`'s `dialog.showOpenDialogSync` patched to hand back a PNG the probe drew), while
every file under the vault *and* the user-data folder is diffed. The record is
[[Specification#Observed font pages, quick font size and app icon, Obsidian 1.14.5]]. Two harness
lessons for the next Windows run: a popout behind another window stops answering
`Input.dispatchMouseEvent`, so every click raises its target first (`Page.bringToFront`); and a
`mouseWheel` event never returns at all, so the wheel is a `WheelEvent` dispatched from the page.

**What it settled.**

- A font field is a **list joined by a bare `,`**, never quoted: `Segoe UI,Arial,Courier New`. A
  pick appends, the drag handle reorders, Delete removes, and the last Delete writes `""` with the
  key kept. The page says the first family the system has is applied — so `theme::first_font`,
  which took the first entry whatever it was, was wrong for any list that opens with a family the
  machine lacks. `theme::fonts::first_installed` replaces it, against the families gpui reports,
  read once at startup (`installed_families` in `main.rs`, which drops gpui's own fallback names
  unless asking for one really lands on it, and the bundled Rubik).
- "Quick font size adjustment" is **`baseFontSizeAction`**, and the size the wheel reaches is
  **written nowhere** — not `baseFontSize`, not local storage, not on a clean quit. One pixel a
  notch, between 10 and 30. That made the behaviour cheap: a session value, not a write path.
- "Custom app icon" is not the vault's at all: Obsidian copies the file into its user-data folder
  as `icon.png` and writes `"icon": "icon.png"` into `obsidian.json`. Scoria's counterpart of that
  file is `scoria.json`, which already holds `frame` for the same reason.

**What was built.** `Page::Font(FontSlot)` and `render_font_page`: the description that changes
with the list, the applied rows in their own faces with a `lucide-x` Delete and a `lucide-menu`
drag handle (gpui's `on_drag`/`on_drop`, a `FontMove` payload) and the "This font is not detected on
your system." warning, then the `Enter font name...` box over a `uniform_list` of the installed
families — so only the rows on screen load their face — with the typed name offered first.
`FontEdit` is the list arithmetic, `font_choices` what the lower card offers, both tested against
the probe's own sequence of bytes. The row reads nothing, the family, or "*N* fonts". `menu.svg` is
Lucide's, added to the bundle.

Quick font size: the toggle is an `AppearanceFlag`, and `Theme::quick_font_size` carries it.
`fonts::quick_size_layer` is a `canvas` laid over the source editor and the reading view that
listens to the wheel in the *capture* phase, so a Ctrl+wheel it takes never reaches the scrolling
underneath and every other wheel passes; a notch is a step, a touchpad's pixels add up to one per
50. The size lives in a `QuickFontSize` global, and `reload_theme` keeps it across rebuilds until
the file's own `baseFontSize` changes — the slider moved, or the file was rewritten — which is
the last size asked for.

Custom app icon: `VaultRegistry::install_icon` copies a PNG, ICO or ICNS beside `scoria.json` as
`icon.<ext>`, deleting an earlier copy of another kind, and records it; `clear_icon` deletes and
drops the key. The row shows the copy at 64 px in place of its description, Restore default only
while one is chosen, and Relaunch once it has changed this session — which saves as a quit does
and, only when the quit is not refused, spawns `scoria <vault> --new-window` and quits (the spawn
came first until 2026-12-25, and a quit refused for edits that could be written nowhere left two
Scorias on the vault). **What Scoria cannot do is wear the icon.** gpui takes a
window icon only on X11 (`WindowOptions::icon`, which `custom_window_icon` now fills for every
window); on Windows the icon is the executable's resource and on macOS the bundle's, so there the
row keeps the choice and is tagged "not in Scoria yet", and on Linux "on restart".

**Verified in the app** over the control socket, on a scratch vault holding
`"textFontFamily": "Probe Sans,Georgia"` and an unknown key, with `SCORIA_CONFIG_DIR` pointed at a
scratch folder: the Text font row read "2 fonts"; its page showed Probe Sans with the warning and
Georgia in Georgia, over 186 installed families each in its face; picking Arial wrote
`Probe Sans,Georgia,Arial` and Delete on Probe Sans wrote `Georgia,Arial`, the unknown key kept;
the note rendered in Georgia; typing "Probe Serif" offered it alone with the warning and picking it
appended it; six Ctrl+wheel notches took the note from 16 to 22 px with `appearance.json`
untouched; and with an icon recorded the row showed it, and Restore default deleted the copy and
the key and brought Relaunch up.

**Not built**: the trackpad pinch (gpui raises it as a `PinchEvent`, not a Ctrl+wheel); a filter on
the icon dialog, which gpui's `prompt_for_paths` cannot take, so another kind is refused after the
pick; and the drag's insertion line — the row under the pointer is washed instead. gpui reports
DirectWrite's family names, which fold a few of the faces Obsidian lists on their own (`Arial
Black`, `Arial Narrow`) into their family.

### Inline HTML in Live Preview and the raw table, 2026-11-04

What the raw-HTML entry of [[UI parity backlog]] still had open, taken
against a new probe, `tools/obsidian-probe/raw-html-live.mjs`, run on
Windows with a data directory of its own (results and screenshots under
`tools/obsidian-probe/results/2026-11-04-raw-html-live*`, written up in
[[Specification#The 2026-11-04 pass: Live Preview, and a raw table]]). Two
of its answers were not what the backlog assumed.

**Live Preview does not hide the tags; it replaces the element.**
`<b>bold</b>` with no cursor in it is one `cm-html-embed` widget holding the
rendered element, its content literal: `<b>**md**</b>` draws `**md**` in
bold, where the reading view parses it. A cursor anywhere in the element,
its edges included, brings back the source of that element only.
`preview::html_elements` pairs the line's tag spans -- each inline HTML token
is its own span, so a span holding more than one tag is an HTML block's line
and is left alone -- into outermost elements, an opener with the closer that
balances it on the same line; an untouched one becomes a substitution whose
text is `model::html_inline_widget`, the reading overlay run over the
element's own source with Markdown left as text. `DisplayLine::html` carries
its styled runs, and `runs_for_display` paints them through
`style_html_run` over whatever the element sits in (a heading's weight, an
enclosing `**strong**`), never in the muted colour of its source. What the
overlay cannot draw keeps its source: `<script>` (Obsidian agrees), an
unclosed opener (agrees), a lone `<br>`, an unknown tag.

**A raw table is never a Live Preview widget.** `<div>`, `<pre>`,
`<details>`, `<center>` and `<p>` blocks are `cm-embed-block` widgets, which
the 2026-11-02 work had assumed and the probe now confirms; a `<table>`, on
one line or several, stays highlighted source with the cursor anywhere. So
`HtmlBlockKind::Table` renders in the reading view only, and the widget
predicate excludes it. The reading view draws it as `RBlock::Table`, because
Obsidian gives a raw table the Markdown table's own `div.el-table` and cell
styles: the `<thead>` row or a first row of `<th>` is the header, a body
`<th>` is bold, the first row's `align` sets each column, ragged rows are
padded, and with no header row the view now draws none. The table carries no
cell spans, so nothing offers to edit it in place.

`<sup>`/`<sub>` stay at body size. gpui's `TextRun` has no size or baseline
offset; OpenType `sups`/`subs` (which bundled Inter has) could ride on the
run's `Font`, but `HighlightStyle`, which the reading view styles through,
cannot carry font features, so doing it would mean a second run builder for
the reading view and glyph coverage that stops at digits. The backlog entry
keeps it with that reason.

Driven on Windows over `scoria-mcp`: the probe's two notes in Live Preview
and the reading view, with the inline widgets, the literal Markdown in
`<b>**md** inside</b>` and the four raw tables as the screenshots show them.

### Remote images, and images inside lists and quotes, 2026-11-04

Two backlog entries that meet in the same widget.

**Remote images.** `![alt](https://…)` was a link run with an External
target. The reading model now builds `EmbedKind::Remote(url)` for an `http:`
or `https:` destination of an inline image, a reference image and a raw
`<img src>`, the `|WxH` hint read off the alt by the same `alias_parts` a
vault image goes through, and the URL kept as written -- a raw `<img>`'s src
is percent-decoded only when it is a vault path. `![[https://…]]` is still a
missing file and `//host/x.png` still a vault path naming nothing, as
Obsidian has them. Both views draw the embed through gpui's `img()`, whose
`Resource::Uri` loader fetches with whatever HTTP client the app sets and
whose default client refuses everything; `crates/scoria/src/remote.rs` is
that client, ureq on rustls with ring and the webpki roots (no system TLS
and no cmake on any platform), one thread per request handing its answer
back over a oneshot, `GET` only, `http(s)` only, Chromium's image `Accept`,
no cookies or referrer, a 64 MB body cap. gpui caches a loaded image for the
session, which is the one-request-per-URL the spec records. A failed load
draws the alt text through `with_fallback`: the brief said blank, but the
probe below saw Obsidian show the alt beside Chromium's broken-image glyph,
so the alt it is.

**Images nested in lists and quotes.** Probed first, as the backlog asked
(`tools/obsidian-probe/nested-images.mjs`, Obsidian 1.15.0 on this Windows
machine, launched on its own `--user-data-dir` and port 9232): Obsidian draws
`- ![[pic.png]]` as one line as tall as the picture, the image at the item's
text column and the bullet at the line's foot; ordered, task, nested and
quoted lines the same; a lazy continuation or a loose item's image gets a
no-bullet line at the item's indent. `build_widgets` now walks lists and
quotes at any depth (`nested_widgets`) and makes every paragraph that is
one embed a widget whose span starts at the embed. `widget_lines` still
widens it to its line, so the editor -- which paints a widget *instead of*
its lines -- re-draws what the widget's span leaves out: `nested_prefix`
runs the bytes before the embed through the line's own Live Preview
display (`- ` is `•`, `1. ` stays, `- [ ] ` is `☐`, `> ` is nothing with
its quote depth), the prefix is shaped like any line, painted at the
widget's foot, the quote bars run the widget's height, and the embed is
laid out after it in the width left. No model type changed for it: the
prefix is the span's offset into its line.

The lazy continuation shares its paragraph with text, so it is the
inline-placement case and stays open in the backlog.

Driven on `w11` through this worktree's own `scoria-mcp.exe` on a copy of the
probe's note, with a local server serving the PNG and logging requests: in
Live Preview the bullet, `1.`, nested bullet, task box and quote bar sit
beside their images as in the probe's screenshots, the remote image draws
in a bullet, `|60x30` sizes it in a quote, the 404 shows `missing alt` on
its bullet's line, and the reading view matches. The server logged one
`GET /remote.png` per launch, carrying `User-Agent: Scoria/0.3.2` and the
image `Accept`, however many times the URL was drawn.

### The command line, 2026-11-02

The last line of [[#Parity (phase 4)]]. There was nothing to clone here:
`obsidian --help` parses no flags at all — it opens a window, and (on this
machine) downloaded an update while doing it — and Obsidian's installed
desktop entry is four interesting lines, `Exec=obsidian %u` with
`MimeType=x-scheme-handler/obsidian` and no file types. So the surface is
Scoria's own, and the one behaviour borrowed is the only one a person would
notice: **one window per vault, raised by the second launch**, which
Electron's single-instance lock gives Obsidian for free and a one-window
app has to arrange for itself.

**The crate.** `crates/scoria-cli` has no gpui in it, so the command line
builds and tests in `cargo test --workspace` without a display. `args.rs`
holds `FLAGS`, one entry per flag with its metavar, its default when given
bare, its section and its help line: `parse` looks a flag up there to
decide whether to take the next argument, and `usage` prints the same
table, so a flag cannot work and be undocumented. `the_table_and_the_parser_agree`
parses every entry and asserts it changed something, which is what catches
a flag added to the table and forgotten in the `apply` match.

**The parser is strict, where the old one swallowed everything.** `_ =>
args.note = Some(a)` meant `--surce` was a note name and a run with a typo
opened the wrong thing silently. Now an unknown flag, a missing value, a
third positional and a bad number are each an error naming themselves, and
the status is 2. `--flag=value` is accepted, since a desktop entry and a
shell script both write that. Two older sharp edges went with it: an
optional-value flag no longer eats the flag after it (`--graph --source`
was one flag), while a required value is still taken whatever it looks like
(`--type ---` types three hyphens).

**A file argument.** `scoria Rocks/Basalt.md` opens the vault that holds
the note and then the note: `target.rs` walks up for the nearest folder
with a `.obsidian`, failing that a folder on the machine's own vault list,
failing that the file's own folder — any folder is a vault, and that is
what a person opening a loose note means. The file is then opened **by
path** rather than as a link (`Args::open_path`, the control socket's
`open_path`), because a `.canvas`, `.base` or `.pdf` is no link target and
two notes of one name in different folders are different files.

**The handover.** A run that opens a vault binds a second socket named
after it — FNV-1a over the canonicalized path, in `$XDG_RUNTIME_DIR/scoria`
(`$TMPDIR` on macOS, the user's temp folder on Windows; a machine with
neither gets no handover rather than a socket in shared `/tmp`). A later
`scoria` on the same vault connects, sends `wait_loaded` and then its note,
file or URI, asks for `window {activate: true}` and exits 0; nothing
listening means the file is stale or absent, and this run opens the window
instead. A URI with no vault of its own goes to the window used most
recently, by `ts` in `scoria.json`; a URI whose `vault` names one goes to
that vault's window, which is what makes `obsidian://open?vault=Rocks`
land in the right place rather than being refused by the wrong window.
`--new-window`, `SCORIA_SINGLE_INSTANCE=0`, a spike (`--synthetic`,
`--stress`) and `--control` all opt out: a driven run was spawned by
something that wants *that* process, so handing its arguments to an earlier
Scoria would leave the caller waiting on a window that never comes.

**The handover socket answers eight methods, not thirty.** Its path is
predictable, so `scoria_control::INSTANCE_METHODS` is what it serves —
`ping`, `protocol`, `wait_loaded`, `open`, `open_path`, `set_mode`, `uri`,
`window` — and anything else comes back as "the handover socket does not
answer `keys`; run the app with --control for that". `--control` is
unchanged: the whole protocol, on a path the caller chose.
`control::start` takes a `Scope` and `SOCKETS` is a list now, so a quit
takes both files away. Writing that list turned up a drift the protocol
table was supposed to make impossible: `uri` was handled by the socket and
missing from `METHODS`, so `protocol` never listed it. It is in the table
now, with its params.

**The desktop entry.** `Exec=scoria %u` (one argument, and it may be a
URL), and `MimeType=inode/directory;text/markdown;x-scheme-handler/scoria;`
— a folder, a note, and Scoria's own scheme, which is the `obsidian://`
grammar under a name Obsidian does not own (`uri::parse` takes either
prefix). `install.sh --obsidian-scheme` claims `obsidian://` as well, for a
machine without Obsidian, and warns first if `obsidian` is on PATH.
Being in `MimeType=` only offers the entry, so the script also runs
`xdg-mime default` for the schemes — and only when `--prefix` is the
calling user's own data directory, because that list is always the caller's
`mimeapps.list` whatever `--prefix` says, and a system-wide install has no
business rewriting root's choices. (Found the hard way: a smoke test with
`--prefix` pointing at a temp folder still hijacked `obsidian://` on this
machine.)

**Tests.** 22 in `scoria-cli`: the flag table against the parser and
against the help text, the aliases, the equals form, the optional-value
rule, every error message, the vault-of-a-file ladder, the socket name
(two spellings of one folder are one instance, the folder is 0700), and
the handover itself against a fake instance — the exact method sequence
per argument shape, the mode passed along, `activate: true` at the end, a
note the vault has not got reported rather than passed off as opened, and
each opt-out leaving the instance untouched.

Driven headless on two copies of the demo vault: the first run binding its
socket, then a second run with `--note`, with a file path, with a bare
`obsidian://` URI routed through the vault list, and with
`scoria://open?vault=…` — each one changing the running window's title and
adding no second window; a URI for another vault refused with status 1; a
missing note reported with status 1; `keys`, `write_file` and `state`
refused on the handover socket; `--new-window` opening a second window;
two vaults at once keeping a window and a socket each, with a second run on
each reaching the right one; and a `SIGKILL`ed Scoria's leftover socket
file taken over by the next run rather than refused.

**What is left.** A `SIGTERM`ed app leaves its socket file behind — the
next run unlinks it, as it already did for `--control`, so this is
self-healing rather than broken. macOS needs the open-URLs Apple Event
before `scoria://` works from a browser there; a URI on the command line
works on all three platforms today, and the handover does too.

### The last window closed on macOS, 2026-12-11

GitHub issue #63: on macOS, closing the window left Scoria running with no window, and launching it
again did nothing. Both ways back were missing. gpui's `QuitMode::Default` quits on the last
window's close everywhere but macOS, so the process stayed, as macOS apps do; but nothing listened
for `Application::on_reopen`, which is how the Dock icon and the Finder reach a running app (macOS
starts no second process for it), and the handover socket was still bound, so a second `scoria`
from a terminal connected, and every call after `ping` failed on the closed window's handle
("window not found", after `wait_loaded` had waited out its 15 s), because the handle was
captured once at startup in `main.rs` and `control::start`.

`crate::main_window` now owns the main window's handle and the `Opener` that `main` builds (the
window options, the workspace, the `theme: "system"` check), and remembers the vault the window
last showed as the workspace is released. `ensure` reopens the window when it is gone and arranges
it as a flagless launch does (default mode and first note unless `workspace.json` restored the
tabs, then `mark_started`, so `wait_loaded` answers for it). It is called from `on_reopen`, and
by the control socket before every call `scoria_control::reopens_window` names: the handover
calls that show the person something, not `ping` or `protocol`, and nothing a `--control` driver
sends. The control socket and the Quit action read the handle at each use instead of holding the
first one. Nothing is `cfg(target_os = "macos")`: on Linux and Windows the window and the process
still end together, and gpui never fires `on_reopen` there.

Checked on Linux in a headless sway with a build that gave gpui macOS's lifetime
(`QuitMode::Explicit`, not committed): the window killed from sway left the process running with
no window; `scoria <vault> --note Second` exited 0 and the window came back showing Second; killed
again, a bare `scoria` brought it back on the restored layout; a run while it was open opened
nothing new. The unmodified build still exits when its window is killed. The macOS path itself
was not run there: no Mac, and no `aarch64-apple-darwin` standard library.

It was run on a Mac the same day: the branch at cf7f81d, built with
`cargo build --release -p scoria` and wrapped by `tools/macos-app/bundle.sh`, on macOS 27.2.1 (an
M4 Mac mini), opened on a copy of `docs/scoria-demo`. Five steps, each as hoped:

1. The red button closed the window; the process stayed, the handover socket stayed bound, and the
   Dock icon kept its dot.
2. A click on the Dock icon brought the window back on that vault, on the tab it had.
3. Closed again, `Scoria.app/Contents/MacOS/scoria <vault> --note Basalt` from a terminal exited 0
   in 56 ms, started no second process, and the window came back showing Basalt.
4. Quit from the Dock's menu ended the process.
5. The socket under `$TMPDIR/scoria` was gone with it; the folder stays, empty.

A run while the window was open (`--note Glossary`) exited 0 in 10 ms and switched the note in the
one window, as on Linux.

Not settled there: the application menu in the menu bar listed no items when read through
accessibility, so Quit may be reachable on macOS only from the Dock and by Cmd+Q. It was not looked
at by eye, and Cmd+Q was not pressed.

**On gpui 0.3.0** (merged after both), `open_window` answers with a task, so the `Opener` returns
one (the `theme: "system"` check runs in it once the window exists), `init` and `ensure` resolve
to the window rather than return it, and `main`'s startup follows the first window into a task.
While a main window is on its way, `MainWindow::waiting` holds everyone waiting for it: a second
`ensure` before gpui is done joins that list instead of opening a second window, as a second
Settings or Help command finds `settings_opening`. `on_reopen` drops the future (the window opens
all the same); the control socket awaits it, so a handover call runs against the window once it
is up, arranged and raised. Re-checked in a headless sway with `QuitMode::Explicit` (not
committed): the window killed, `scoria <vault> --note Glossary` exited 0 and the window came back
on Glossary; two `--note Credits` launches fired together exited 0 and left one window, and so did
a build whose handover called `ensure` twice back to back, the first dropped, as `on_reopen` and a
handover call arriving together would. The unmodified build still exits when its window is
killed, and removes its socket.

### The theme registry, 2026-11-02

Step 1 of [[Theming]], first half: the vocabulary, with the call sites still
to follow.

**The probe.** `tools/obsidian-probe/theme-registry.mjs` answers "which
custom property is this surface painted from" for 330-odd elements of the
shell, the Files pane, the reading view, Live Preview, source mode, the
right-dock panes, the file menu, the palette, the switcher, Settings and
the notice, tooltip, empty tab and autocompletion popups, by walking the
CSSOM for the rules that match each element and ranking them by
importance, specificity and order, so the winning declaration comes back
with its `var()` intact; hover states were read under a real pointer, and
the Settings rows through the popout window's document, which the opener
can reach. It also dumps every custom property declared under `:root`,
`body` and the two theme classes with its raw declaration per selector and
the value computed on `body`, in both themes. The run took four passes:
`require('obsidian')` does not resolve from the console (the view is
`app.workspace.activeLeaf.view`); CodeMirror keeps only the viewport's
lines in the DOM, so the editor is read with the caret parked on a
succession of lines; the search box's own suggestion popup covered the
results until it was removed; and three hover targets were off-screen
until `scrollIntoView`. The condensed record is
[[Specification#Observed theme tokens, Obsidian 1.14.5 (installer build 1.13.7)]].

**A second Obsidian beside the desktop's.** `run-block.sh` takes
`USER_DATA_DIR`: Obsidian launched with `--user-data-dir` on that folder
keeps its own `obsidian.json`, IndexedDB, update and single-instance
lock, so the probe no longer needs the person's Obsidian closed and never
swaps `~/.config/obsidian/obsidian.json`. The newest `obsidian-*.asar`
of the real config is copied in once; `CDP_PORT` picks a port the desktop
copy is not on.

**The registry.** `crates/scoria/src/theme/` is a module now.
`registry.rs` declares 313 tokens through a macro, each under Obsidian's
property name with a kind (`Color`, `ColorOpt` for the `inherit` ones,
`Number`, `NumberOpt`, `Length`, `Shadow`) that picks the field's type and
the reader; a value of the wrong shape keeps the default theme's.
`value.rs` is the CSS value grammar those declarations use — `var()` with
fallback, `hsl()`/`rgba()` in both syntaxes with `calc()` channels,
`color-mix(in oklch, …)` (a mix with `transparent` is the colour at that
alpha; two opaque colours interpolate in OKLCH), `calc()`, lengths,
keywords, shadow lists — parsed once and resolved against a table with
memoisation and a cycle guard. `defaults.rs` is written by
`theme-defaults.py` from the probe record: the 317 declarations the tokens
reach, as three layers (`:root` and `body`, then `.theme-dark` or
`.theme-light`), chains intact. `Theme::from_appearance` builds the tokens
once per base theme (`OnceLock`), lays `accentColor` over them as
`--accent-h/s/l` the way Obsidian's inline style does, and derives the old
short fields from the tokens, so the 750 call sites are untouched and the
app paints what it painted — verified by a capture of the docs vault in
each theme from the binary before and after: zero differing pixels.

**Tests.** `theme::tests` resolves every token from the defaults and
compares it with the value Obsidian computed for it, in both themes,
whatever syntax the computed value came back in (`#b3b3b3`, `rgba()`,
`hsl(calc(258 - 3), …)`, `color-mix()`, `calc(400 + 200)`); the short
fields are asserted against the probed shell colours; the accent setting
is shown to recolour links, tags and the tag wash; a malformed override
keeps the default and a palette override propagates. `value::tests`
cover the grammar.

**What the measurement found.** The light theme's `--interactive-accent`
is `--color-accent-1` (`hsl(257, 88.9%, 71%)`), where Scoria had painted
the dark theme's `hsl(258, 88%, 66%)` in both; and `==highlight==` is
`--color-yellow` at `--highlight-opacity` 30 percent, not `#ffd700` at 40.
Both are now the registry's. Neither shows on the Welcome note the
capture was made on.

**The first surfaces repointed, the same day.** The shell went over
first: the explorer's rows (`--nav-item-color`, `-active`, `-hover`, the
chevron `--nav-collapse-icon-color`, the extension tag `--nav-tag-color`),
every `clickable-icon` (`icon_button`, the explorer's and the panes'
header buttons, the dock tabs, the new-tab button: `--icon-color` at
`--icon-opacity`, `--icon-color-hover` opaque under the pointer,
`--icon-color-focused` while active), the tab strip
(`--tab-container-background`, `--tab-outline-color`, `--tab-divider-color`,
`--tab-background-active`, the three `--tab-text-color-focused*` titles,
`--tab-inner-background-hover`), the ribbon, the docks, the view header,
the vault profile and the status bar. Then the editor's palette, the
context menu (`--menu-*`, `--text-error` for a warning row, which also
retired the two literal reds the Bases toolbar carried), the command
palette (`--prompt-background`, `--prompt-border-color`, the hotkey chip
as `--code-normal` on `--hotkey-background`), and the reading view's
inline runs, task boxes, list markers, rule, code blocks, tables,
properties block and pills. Each pass was captured against the binary
from before the registry; every differing region was a colour the table
said was wrong, which is the finding the design note predicted: icons
sit at 0.85 opacity until hovered; an inactive tab's title and an
unsupported file's row are muted, not faint; the new-tab plus is the
icon colour, not the text's; the vault name is weight 500; a
`nav-action-button` that is active is the normal text colour on the hover
wash, not the accent; `<del>` keeps its colour; a list marker and an
unchecked box are the faint colour; the table header has no background
of its own; the properties title is the normal colour at weight 500 and
a pill is a bordered transparent box; the palette sits on the primary
background and highlights its matches in bold alone; the prompt's key
hints are muted. `code_bg` is the first short field retired.

**The rest, the same evening.** The right dock's rows went over to the
nav tokens (`--nav-heading-color` and `-collapsed` for a section's
header, `--nav-item-color-active` for a file's title, which Obsidian
keeps at the normal colour, `--nav-indentation-guide-color` for the
tree guides, `--collapse-icon-color` for the chevrons, `--text-selection`
for a hovered match, `--search-result-background` for the card); the
search pane the same plus `--search-icon-color`,
`--search-clear-button-color` and the toggle's
`--background-modifier-border-hover` track under a `--toggle-thumb-color`
knob; the Settings window its own record (`--modal-background`,
`--modal-sidebar-background` — the sidebar sits on the modal's ground,
not the secondary colour — nav items in `--text-normal` whether active
or not, `--dropdown-background`, `--background-modifier-form-field`
inputs, `--slider-track-background` and `-fill-`, buttons as
`--text-normal` on `--interactive-normal`); the switcher, the chooser and
the prompt on `--prompt-background`; the autocompletion popup on
`--suggestion-background`; every text field on
`--background-modifier-form-field` with the focus ring in
`--background-modifier-border-focus` rather than the accent. Everything
the record does not name — the Bases, canvas, graph and PDF chrome, the
bookmarks, help and vault manager — was renamed mechanically to the
token each short field already was, which a capture of the graph and
the welcome note confirmed invisible, and the short fields are gone:
`Theme` is `dark`, the fonts, the base size, the canvas palette and
`tokens`.

**Step 2, the loader, the same night.** `theme/css.rs` is the property
scanner the design note asked for and nothing more: a tokenizer that
walks blocks, strings and parentheses, descends into `@media`,
`@supports`, `@layer` and `@container`, skips `@font-face` and
`@keyframes` whole, and keeps a declaration only when its property
begins `--` and its rule's selector is a compound of `html`, `:root`,
`body`, `.theme-dark` and `.theme-light` (the most specific readable
part of a list). Every other selector is skipped without being
understood. The declarations go into a `Cascade` with the scope
(inherited from the root, or on the body), the theme class, the
specificity and the order, and `!important`; `table(dark)` picks one
winner per property the way CSS does on `<body class="theme-dark">`: a
body-level declaration beats an inherited one, then importance, then
specificity, then order. That rule is what lets a theme's
`.theme-dark { --color-base-00 }` beat the app's and keeps a theme's
`body { --x }` from beating the app's `.theme-dark { --x }` — which is
why community themes are written the way they are. Obsidian's own
declarations enter the cascade first: `defaults.rs` now carries each
with the selector it was declared under, and the generator keeps every
declaration per property in sheet order. `Theme::load` reads
`themes/<cssTheme>/theme.css` and then each `enabledCssSnippets` entry
under `snippets/`, a missing file skipped; `accentColor` goes in as an
inline declaration, which outranks any sheet short of `!important`.

**Reload.** The vault watcher already covered `.obsidian/`; the
workspace now rebuilds the theme global and repaints when a path it is
handed is `appearance.json`, a `theme.css` under `themes/` or a `.css`
under `snippets/`, and at once when the Settings window writes an
appearance change. The window's answer to the desktop's scheme lives on
the workspace (`set_system_dark`), read each frame, so a vault on
`theme: "system"` follows a desktop switch too.

**Tests.** The scanner against a sheet in a community theme's shape
(comments with braces, `@charset`, `url()` with a semicolon, a string
with a brace, a last declaration without its semicolon, `!important`, a
rule nested in `@media`, `@font-face` and `@keyframes`, a descendant
selector); the cascade's five rules; a palette override propagating
through the app's chain while the theme's private variables resolve;
and `Theme::load` on a temp vault with a theme, an enabled snippet, a
snippet not enabled and one missing, in both base themes.

**Next.** A probe of the surfaces the record has not got — Bases,
canvas, graph, PDF — so their mechanical names can become their own;
and, separately, syntax highlighting (step 3). (The Appearance tab's
pickers followed the same day:
see [[#The Appearance tab's pickers, 2026-11-02]]; the probe of the four
surfaces on 2026-11-04, see [[#The plugin chrome repointed, 2026-11-04]].)

### The plugin chrome repointed, 2026-11-04

The last of step 1: the Bases, canvas, graph and PDF call sites had been
renamed mechanically to the token each old short field was, and now read
the token Obsidian paints the surface from.

**The probe.** `tools/obsidian-probe/theme-plugins.mjs`, on Windows 11
against 1.14.5; the record is
[[Specification#The Bases, canvas, graph and PDF chrome, 2026-11-04]].
The CSSOM walk moved out of `theme-registry.mjs` into `theme-lib.mjs` so
both scripts share it. Unlike the first probe this one names no elements:
each state walks the whole view and reads one element per tag-and-class
signature, which is what turned up the toolbar badge, the hidden card
labels and the cards' title rule that nobody would have listed. What a
walk cannot reach — a focused canvas node, a dragged kanban card, the
graph's colour elements, which the renderer makes and drops while it
reads them — came from a dump of every rule naming the four surfaces.
Three things the run taught: `run-block.sh` has a Windows twin,
`run-block.ps1`; the data directory's `obsidian.json` needs
`updateDisabled`, because the first pass was quietly upgraded to 1.15.0
after its first launch and had to be thrown away; and the walks overrun
`cdp.mjs`'s 15 s call limit on a machine running five builds, so
`CDP_TIMEOUT_MS` raises it. `theme-defaults.py` writes LF on Windows now.

**The registry.** 35 more tokens: the 22 `--bases-*` the views read, the
six `--canvas-color-N` the presets are, `--pdf-background`,
`--pdf-sidebar-background`, `--pdf-shadow`, `--pdf-thumbnail-shadow`,
`--flair-background`, `--flair-color` and `--slider-thumb-background`.
Their declarations were already in the 2026-11-02 record, so `defaults.rs`
was regenerated from it rather than from this run, and every line it had
is byte-for-byte what it was. Two helpers read the shadow tokens:
`theme::ring` (the colour of a `0 0 0 1px` ring, which Scoria paints as a
border) and `theme::box_shadows` (the outer layers as gpui shadows; gpui
has no inset). `CanvasColors` reads its presets from `--canvas-color-N`,
has the control item's hover colours, and gives the light theme's card
menu the primary background.

**What moved.** About 150 of the four surfaces' 400 call sites changed
token; the rest the probe confirmed. Where the colour moved too:

- the graph: tags `--graph-node-tag` (green, was the accent), attachments
  `--graph-node-attachment` (yellow, was faint), unresolved notes
  `--graph-node-unresolved` at half opacity, links `--graph-line` opaque
  (was the faint grey at 0.6), arrowheads `--text-normal` at half
  opacity, the open note `--graph-node-focused`, labels `--graph-text`;
  the panel a menu, its toggles and sliders the Settings ones, its "New
  group" button `--interactive-normal`;
- Bases: cards on `--bases-cards-background` with the
  `--bases-cards-shadow` ring, deepening under the pointer instead of
  washing; kanban cards the same, kanban columns on
  `--bases-kanban-column-background` in a border, covers on their own
  tokens; no row wash in the table; the header row on its own ground and
  rule, its resizer `--divider-color-hover`; the edited cell's ring from
  `--bases-table-cell-shadow-focus`; summary rows on the group or footer
  ground, name and value muted, the footer without column rules and its
  "Summary" placeholder shown only under the pointer; titles never
  link-coloured on cards and kanban cards; card, kanban and list values
  in the normal colour, the list's separators muted and its markers
  `--list-marker-color`; pills and checkboxes their own tokens; text
  boxes, comboboxes and the formula editor form fields, filter rows
  `--bases-filter-input-background`; the toolbar's active button
  `--icon-color-active` and its open one the normal colour; every panel
  and menu `--menu-background` in `--menu-border-color`, the combobox
  and cell-value lists `--suggestion-background`;
- the canvas: the selection ring, the marquee (now 2 px) and the card
  menu's hover `--color-accent`; a card's fill `--background-primary`;
  the floating menu and the colour row the primary background, the
  menu's icons `clickable-icon`s; the right-click list a menu; the
  tooltip the shell's dark one; a control under the pointer
  `--text-normal` on `--interactive-hover`; the zoomed-out text card's
  icon its colour at 0.3;
- the PDF view: the toolbar's and find bar's bottom rule, the sidebar's
  end border, `--pdf-background` and `--pdf-sidebar-background`, the
  pages' and thumbnails' frames from `--pdf-shadow` and
  `--pdf-thumbnail-shadow` (the light theme's thumbnails gain their drop),
  the buttons `--icon-color` and, active, `--icon-color-active` on
  `--background-modifier-active-hover`, the find bar's miss ring
  `--background-modifier-error` at 0.6 in both themes; the embed's
  viewer ground `--pdf-background`, its page box a form field and its
  pages framed.

**Tests.** `theme::tests` gains two: the plugin tokens against the
probed colours in both themes (with the old wrong value named beside
each that moved), and a theme sheet that sets
`--bases-kanban-column-background`, `--graph-node-tag`,
`--pdf-background` and `--canvas-color-1` reaching all four.

**Not done.** The group heading keeps its one shape for every layout
(Obsidian puts the property name above the value and has no count); an
embedded base still has no frame of its own (`--bases-embed-border-color`
reads only on the fallback box); the graph's unresolved node is still a
ring rather than a filled circle; a coloured group's label text is still
chosen by theme rather than by the colour's lightness
(`mod-foreground-light`/`-dark`); the Bases error block's colour
(`.bases-error` is `--text-warning`) was not tied to Scoria's block,
whose element was not identified.

### The Appearance tab's pickers, 2026-11-02

The third of [[Theming]]'s loose ends: until now a theme was chosen by
writing `cssTheme` and `enabledCssSnippets` into `appearance.json` by
hand, because the Themes, CSS snippets and Accent color rows were all
tagged "not in Scoria yet".

**The probe.** `tools/obsidian-probe/appearance-tab.mjs` reads the tab
through two handles at once: the vault window's JS, which can query the
Settings popout through `app.setting.activeTab.containerEl` whatever
document it lives in, and a bare CDP client attached to the popout's own
page target, which is the only thing that can inject a click into it or
capture it. Eighteen steps: every row's name, description, control and
markup; what picking a theme, toggling a snippet, setting an accent and
picking a font each write; both sections with nothing installed; and the
three questions below. The record is
[[Specification#Observed Appearance tab, Obsidian 1.14.5 (installer build 1.13.7)]].

**Three things the probe settled that guessing would have got wrong.**

- A theme folder is listed **only when its `manifest.json` names the
  folder**. `folder-name` with a manifest saying `Display Name` was
  dropped, and so was a folder with no manifest; only the one whose name
  and folder agreed was offered. `Vault::css_themes` is that rule, and it
  means `cssTheme` is simultaneously the folder, the manifest name and
  the dropdown value.
- **Enabled snippets cascade in the snippets folder's order, not the
  enabled list's.** Enabling `tabs`, `wider`, `dim` in that order left
  the `<style>` elements as `dim`, `tabs`, `wider`; and `zz-last`
  enabled first beat `aa-first` enabled second. Obsidian rebuilds the
  whole set on every toggle from its sorted file list. `theme::sheets_of`
  had read them in the file's order since the loader landed that night,
  which was wrong for any pair that set the same property; it now sorts,
  and `enabled_snippets_cascade_in_the_folder_s_order` pins it.
- **The tab is a drill-in.** "CSS snippets" and the three font rows are
  `.setting-item.mod-navigable.tappable` that push a `.setting-page`
  with a back chevron and its own title; the snippets are not rows on
  the tab. The first pass looked for them there and found none. Escape
  on a page backs out to the tab and leaves Settings open, which
  `escape_closes` now has as a rung of its own between a popover and the
  modal.

**What was built.** `Control` gained `Color` and `Navigable`; `Item`
gained a `Picker` (a dropdown whose options are the vault's rather than
a static `Typed` table), a `Page` and a `folder` button. The Themes row
is a `Picker` over `Vault::css_themes()` with the `lucide-folder-open`
"Open themes folder" button beside it; "Current community themes"
counts them, with the plural following and the "Check for updates"
button dropped at zero, as Obsidian does. The accent row is a swatch
behind a `lucide-rotate-ccw` "Restore default": GPUI raises no colour
dialog, so the swatch opens the row's text field and a hex is typed,
and `normalize_accent` stores the lowercase `#rrggbb` Obsidian's native
picker would have — or the empty string, which is what "Restore
default" writes and what Obsidian reads as "no accent set". The CSS
snippets page is `render_snippets_page`: the reload and folder buttons,
a `Search snippets...` box and one toggle per snippet, in the folder's
order, backed by a new `Flag::CssSnippet` that appends on the way on and
removes on the way off.

`Vault::css_themes` and `css_snippets` do the folder reading, and
`SettingsView` caches them in `CssFolders`, refreshed when the modal
opens, when the vault's state is set again and when the page's reload
button is pressed — `items` is called per render, so a folder scan
cannot live there. The "*N* enabled" the collapsed row shows counts the
enabled snippets whose file still exists, which is why a name left
behind by a deleted `.css` stops counting; Scoria had "None enabled" at
zero, where Obsidian says "0 enabled".

**Base color scheme, the fonts and the font size lost their "on
restart" tags.** They were right when `Theme` was built once at startup;
since the loader landed, `reload_theme` rebuilds the whole global —
fonts and base size included — from `appearance.json` on every write, so
all five rows are live. Only "Current community themes" keeps a tag.

**Verified in the app**, on a scratch vault with two themes (plus one
Obsidian would drop) and three snippets: the dropdown offered Default,
Ember and Zephyr and not `folder-name`; picking Ember recoloured the
Settings window and the workspace as the click landed; the three
snippet toggles wrote `["tabs", "wider", "dim"]` and dimmed what `dim`
dims; the accent wrote `#16a34a` and "Restore default" wrote `""`;
Escape backed out of the page; and the collapsed row read "3 enabled".

**Not built**, and filed in [[UI parity backlog]]: the "Manage" button
(Obsidian's community theme browser — the probe could not record it
offline, and Scoria will not download themes), the three font pages, and
the "Quick font size adjustment" and "Custom app icon" rows, whose keys
the probe did not record.

### Syntax highlighting, 2026-11-02

Step 3 of [[Theming]], and the last of the themes subset.

**The probe came first and changed the plan.** `code-highlight.mjs` found
that Obsidian runs **two** highlighters over one palette — Prism in the
reading view, CodeMirror in the editor — and that they disagree with each
other: a JSON key is `--code-property` rendered and `--code-function` in
the editor, a Python decorator is punctuation in one and `--code-comment`
in the other. Both resolve to the same eleven `--code-*`, which the
registry has had since step 1, so no token was added for this.

It also found that Obsidian's `.token` rules are unreachable through
`document.styleSheets` — a dump returned 184 CodeMirror rules and none of
Prism's, with 39 token spans on screen. The question was put to the
renderer instead: a span of each candidate class placed inside a real
rendered block, its computed colour read back and matched to the variable
holding it. **Thirty-three classes are styled; everything else inherits
`--code-normal`.** `--code-operator` and `--code-tag` hold the same value
in both themes, so only the cascade record separates them. The table is in
[[Specification#Observed code highlighting, Obsidian 1.14.5 (installer build 1.13.7)]].

**Prism was ported, not wrapped.** [[Theming]] had expected `syntect` to
be the quick way to breadth; measuring it killed that: its bundled set is
75 syntaxes against the 171 names Obsidian highlights, with no TypeScript,
TOML, Kotlin, Swift, Nix, Dockerfile or GraphQL — and breadth was the
whole argument for it. Prism's grammars are MIT and upstream, which is the
same footing as the Lucide icons this repo already cuts from source, and
Prism's token names are what a theme addresses, so porting the engine buys
*exactness* that no mapping from another engine's scopes can.

`crates/scoria-highlight` is that port.

- `engine.rs` is `matchGrammar` from `prism-core.js`. Prism's output
  depends on its grammar's key order, on a greedy pattern's right to reach
  across tokens already made, and on the rematch that follows when one
  does, so the algorithm had to come over whole. Two things differ and
  neither changes the output: a `Vec` with the same splice points instead
  of the linked list, and every node a **byte range** rather than a string,
  since Prism only ever stores slices of what it was given. Prism's list
  has a head sentinel and a `Vec` has not, which cost one bug — the first
  run tokenized nothing at all because `startNode.next` had become
  `start + 1` past the end.
- `grammar.rs` is the data: an ordered map of name to patterns, with
  Prism's four flags. `lookbehind` is not a regex lookbehind — the first
  capture group is context that is not part of the token — and `greedy` is
  what lets a string win over what is inside it.
- `compiled.rs` compiles a grammar once and memoises it by address. The
  grammars are `static`s of pure data because **a `static` holding any
  interior mutability cannot be const-promoted at all**, so the cache
  cannot live in the pattern; keying by address also settles the recursion,
  since Prism's grammars refer to themselves (a Nix interpolation holds
  Nix, a Python format field holds Python) and compiling eagerly would not
  terminate.
- `palette.rs` is the thirty-three-class table, and `languages/` the
  grammars.

**The corpus is the ratchet.** `tests/corpus/obsidian-1.14.5.json` holds,
per language, a sample and the exact `innerHTML` Obsidian rendered it to. A
grammar is correct when Scoria's HTML is identical, which compares every
token's name, its aliases, its nesting and its boundaries in one
assertion. Eight languages match byte for byte — css (with `css-extras`,
which Obsidian loads and which is where `unit`, `hexcode` and the selector's
`pseudo-class` come from), diff, go, json, python, rust, toml and yaml —
and clike, ini and nix are ported without a sample. Two mismatches were
real finds: `>` has to be escaped because `innerHTML` serialises it that
way, and CSS without `css-extras` is visibly poorer than Obsidian's.
`every_pattern_compiles` guards the translation from JavaScript's regex
syntax, where `/…/i` becomes `(?i)…`, `\/` is not an escape and a `[`
inside a class must be.

**Both views paint from it.** The reading view's block is a `StyledText`
with one highlight per run; the editor computes per-line runs in the same
background parse as the markdown spans and lays them over the run list, so
the mono family and the block's background stay what the markdown said
while the colour and the emphasis come from the token. The body the parser
hands back has its fence and indentation stripped, so an offset in it is
not an offset in the document: the mapping is done a line at a time, since
a body line is a suffix of the document line it came from and the
difference in length is the prefix removed. A line the parser rebuilt
rather than sliced is left plain rather than placed wrongly.

Scoria's two views therefore agree with each other, where Obsidian's do
not, and both match Obsidian's rendered block.

### Four small entries and a URI, 2026-11-02

The open backlog's concrete entries, taken together.

**The reading model is lazy in the editing modes.** `show_file` used to
build the reading model for every markdown open; now a note opened in Live
Preview or Source mode reaches the reading view as text
(`ReadingView::set_note_later`), and the model is built on the first read:
the view's render, a fold sync on the way into reading view, or the
control socket's state dump, which calls `Workspace::ensure_reading_built`
first so a dump still describes the note. The built note is tracked apart
from the shown one so a reload of the same note keeps the reader's place
and another note drops the stale model at once.

**Raw HTML blocks.** The reading model classifies an HTML block by its
first tag, a leading comment skipped: `<pre>` becomes a code block with
`wrap` set and `copyable` only for a `<code>` child, as observed;
`<details>` becomes `RBlock::Details`, its summary and body built through
`rich_html`, which tokenizes raw HTML into the same overlay inline HTML
takes, decodes entities and collapses whitespace; a container keeps its
content as a paragraph; the rest stays source. The reading view wraps a
`wrap` block and draws the copy button only when `copyable`; a details
block folds through the callout's toggle. Each renders as a Live Preview
widget, since the widget predicate asks the same classifier.

**The All properties row's menu.** `file_menu::Target::Property` draws
Rename, Property type ▸ and Delete property; items gained `warning`,
`checked` and a `submenu`, which the menu draws beside the row the pointer
last rested on (`Menu::submenu`, set through the new `on_submenu`
callback), flipped to the row's left when the menu stands near the
window's right edge. Rename prompts (`PendingOp::RenameProperty`) and then
`rewrite_property_everywhere` plans `Change::Rename` over every note whose
cached frontmatter carries the key, under the cell edit's unsaved-buffer
guard; Delete plans `Change::Remove` the same way; both take the
`types.json` entry along through `VaultState::rename_property_type` and
`remove_property_type`. Property type writes `types.json` as the Bases
header's submenu does.

**`obsidian://` URIs.** `crates/scoria/src/uri.rs` parses the four
documented actions -- `open` with `file` or `path`, `new` with `name`,
`path`, `content` and the `silent`, `append`, `prepend` and `overwrite`
flags, `search` with `query`, and `daily` -- from Obsidian's public help,
and `Workspace::handle_uri` acts on them, refusing a `vault` that names
another vault. A URI reaches the app as a bare `obsidian://` argument, as
`--uri`, or over the control socket's `uri` method; the scheme is not
registered with the desktop, which Obsidian owns on a machine that has
it.

**The Writer harness.** The config round trip over the real vault failed
for a reason that was not a round-trip failure: that vault's `.obsidian`
holds only `workspace.json`, which Scoria neither models nor writes, so no
modelled file existed to check. The test now says so and passes
vacuously; the fourteen note round trips are the gate there.

Driven headless: the pre, details, container and table cases in both
views; a note opened live then switched to reading; Rename writing
`colour` into eight notes and Delete removing it from the same eight; the
four URI actions over the socket, with the wrong-vault refusal.

### Escape closes every menu, 2026-11-02

The backlog's oldest small bug: the file menus closed on a press outside
and on nothing else. The fix is one mechanism rather than one binding per
host. `file_menu::MenuFocus` is a focus handle a host hands to its menus,
and `menu_box` makes a list box a menu: it tracks that handle under the
`Menu` key context, where Escape is bound to `CloseMenu`, so the menu
holds the keyboard while it is up and Escape reaches it before the
editor's, the explorer's or the Bases view's own Escape. The host calls
`MenuFocus::sync` from its render with whether any of its menus is open:
the first render with one open takes focus, remembering where it was, and
the first render with none gives it back -- so a pick, a press outside and
Escape all restore focus the same way, with no window needed at any close
site. The workspace's file menu and its backlinks, tags and properties
sort menus, and the explorer's row and sort menus, go through it; the
canvas's own Escape closes its context menu before clearing the
selection; the Bases menus already closed through their view's layers.

### The kanban board, 2026-11-02

The last entry of [[UI parity backlog#Bases]], built to `s10-kanban`,
`s20-fix-kanban` and `s26-kanban-rest` of the 2026-11-01 record.

A column is the observed 46 px header — the group's property and value,
the count, *Create new note* on hover — over its cards and a 41 px *New*
footer. A card drags (`CardMove`, with a title preview at the pointer and
the source drawn faint); the board, not the column, computes the drop
target from the pointer, because a drag-move listener in gpui fires only
for the element the drag started on, so a column cannot watch for another
column's card. A card-sized placeholder stands at the slot in the target
column — the uniform list holds one more item there — and the drop asks the
workspace to set the grouped property of the note to the column's value,
through the same `SetProperty` path a cell uses; the no-value column clears
it. A column header drags (`ColumnMove`) with an accent line at the slot;
the drop reorders `KanbanState::order` in memory, which a resolve keeps by
mapping the old keys onto the new columns, and writes `groupOrder` only
when the view's order is already Manual. *Hide column* writes `groupOrder`
as every drawn column but that one, which is what makes the order Manual
in the first place, exactly as the record shows after hiding *done*. *Add
item*, the header's plus and the footer's *New* put the column's value
into the new note's frontmatter beside the filters' keys
(`KanbanState::pending_group`, consumed by `take_new_item`). *Edit
groups...* opens the Group panel through the new `show_panel`. Escape
closes the column menu like every other layer.

Driven headless on the demo's Volcanoes board: the menu, a card dragged
from *active* to *dormant* with the placeholder showing and `status:
dormant` written to Kīlauea, a column dragged in memory with the file
untouched, *Hide column* writing `groupOrder: [extinct, dormant]`, the next
column drag writing the new order, *New* creating a note with `status:
dormant`, and *Edit groups...* opening the Group panel.

### The column header, summaries, cells and the table keyboard, 2026-11-01

The two large entries of [[UI parity backlog#Bases]] and the small one on
card and list menus, built as one campaign against the record.

**The header.** Each header is its type icon and name — the properties
panel's own icon for the same id — with a `chevron-down` or `chevron-up`
while the column sorts, a 6 px resizer that turns accent under the pointer,
and a header drags to another slot: `HeaderMove` on the header, the drop
line drawn at the nearest column edge over the table's own height, and
`writes::move_column` rewriting `order` on the drop. The context menu is
`edit::header_menu_rows` per `HeaderKind`, with icons, the checked sort,
the warning-coloured *Clear sort*, and a *Property type* list beside its
row on hover that asks the workspace to write `types.json`. *Group by this
property* writes `groupBy` ascending; *Edit property...* and *Edit
formula...* open the properties panel's own pages, hung under the header
through the toolbar's new `pinned_at`; Escape closes the menu first.

**Summaries.** `scoria_bases::summary` is the engine side: the class of a
column's values, the options it offers in Obsidian's case-insensitive
alphabetical order with the base's own `summaries` statements among them,
and what each computes — two decimals, date-times, a humanized date range,
a custom statement evaluated with `values` bound. The engine's `round` now
takes the digits argument the fixture's own `customMean` uses. In the app,
`bases::summary` draws the footer under an ungrouped view's rows and
`Line::Summary` under each group heading when the view has any summary, and
the Summarize page as `Panel::Summary` — opened from the header's row or a
summary cell, picking writes `summaries.<id>`, *Hide summary* removes it,
*Add summary* is drawn inert because what it creates was never observed.

**Cells.** The name cell is a link whose right click raises the file menu
(`file_menu::Target::Row`, also on a card and a list line's link, through
`BasesEvent::FileMenu`); a frontmatter cell opens its field inside the
accent ring with the value selected; a text or list cell shows the
property's distinct values under it (`infer_properties` gathers them with
the kinds), narrowed by the typed text or the list item being typed, walked
with Up and Down, taken by Enter or a click; a list cell draws pills and
edits as its comma-joined text; a date cell carries *Open daily note*,
which `Workspace::open_daily_on` answers for that day; `file.*` and formula
cells take no click.

**The keyboard.** `TableState::focused` is the invisible cursor: Tab,
Shift+Tab, Left, Right, Up and Down move it (the toolbar's own actions
first, the cursor when nothing is open), Enter and Delete open the cell — a
formula's Edit formula page, a checkbox flipped — a printable key opens it
holding that character through the root's `on_key_down`, Enter in the field
commits and keeps the cursor, and the second Escape leaves the cell with
the cursor gone.

Driven headless on a scratch base over the rocks and volcanoes with list,
text, number and date columns: the menu and submenu, the drag writing the
new order, Group by, the Edit page under the header, the Summarize page
with its values, a footer and group rows, Hide summary by keyboard, typing
`fel` + Down + Enter writing `felsic`, the row and card menus, the daily
note of `1943-02-20` opened from a cell, and the cursor's every move. Open
after this: *Add summary*, shift-click selection, the list cell's own
pills-with-input editor, and the kanban entry.

### The embedded base and the base leaf's chrome, 2026-11-01

Two more entries of [[UI parity backlog#Bases]], built to the same record.

**The embed is the view.** Obsidian's `![[x.base]]` is the whole Bases view
working in place — toolbar, panels, the layout the view names, cell editors,
*New* — in a box with no title, border or padding, as tall as its content
and scrolled by the note. So an embed is now a live `BasesView`, the same
entity a leaf shows, in an *embedded* mode: `bases::embed` keeps a registry
of those views (`EmbedViews`), one per host and embed; the reading model
carries only the path, the view the `#subpath` names and the embed's ordinal
among the ones naming the same base and view, so the same base written
twice is two views. A host — a reading view or an editor — syncs the
registry whenever its model changes, which makes a view for each new
embed, keeps the ones still drawn with their open panels, and drops the
rest; the workspace subscribes to every view the registry makes (through a
deferred `on_create`, since the view is made inside the host's own update),
saves the ones that edit their file through the same `flush_base_view` as
the leaf's, re-resolves them on every vault change and reloads them when
their `.base` is rewritten on disk. In embedded mode the table and list lay
their lines out in full rather than through a virtualised `list`, the cards
grid drops its scroll box, and the kanban board is as tall as its tallest
column (unobserved: the run embedded a table and a cards view). Live
Preview draws Obsidian's **Edit this block** over the embed, occluding the
*New* button it overlaps, and a click puts the caret on the embed's line.
The canvas, which has no registry, draws a titled box that opens the base.

**The leaf's chrome.** The tab icon is `lucide-table`; the base leaf's
header draws back, forward, the title and **More options** alone, which
opens the observed menu right-aligned under the button, less the three rows
Scoria cannot run — `file_menu::Target::View`, with "Split right", "Split
down" and "Delete file" routed to the group's splits and the delete prompt.
Every ribbon button carries its observed tooltip. A new base is one `file
name` column over every file of the vault: `implied_columns` is `file.name`
alone now, and `rows::env_for` hands the engine every scanned file rather
than the notes, an attachment's row carrying its names, size and stamps and
no cache fields. The explorer's doubled separator before Rename on a
`.base` row turned out to be Obsidian's own.

Driven headless on a copy of the demo vault with a note embedding the
cards, list and board views, a view name no view has, a missing base and
the same base twice: every panel opened inside the embed, a row click
opened its note, *New* created `Rocks/Untitled.md` with the filter's
prefill, removing a sort through the embed wrote `Rocks.base` after the
autosave and the leaf then opened on the new bytes. One lesson for the next
drive: `open` with `Name#Heading` puts the embed at a repeatable position,
where a pixel scroll does not.

### The Bases toolbar and its panels, 2026-11-01

The first build against the Bases record of 2026-11-01
([[UI parity backlog#Bases]]): the bar and the six surfaces its buttons open,
rebuilt to the observation rather than to the readings `toolbar.rs` had
carried since 2026-10-25.

- **The bar** is Obsidian's eight `text-icon-button`s in a 40 px header —
  the view switcher, *N results*, Sort, Group, Filter, Properties, Search,
  New — labelled, iconed, accent-coloured while their control holds a value,
  and with no tooltips. Search drops a `Find...` row under the bar that
  narrows the rows by their displayed cells; New creates the note
  `bases:add-item` does, with the frontmatter the filters imply.
- **Panels hang under their button** and close on Escape, on a second click
  of the button and on a press outside, one layer at a time; the views and
  properties panels focus their search field, where Down, Up and Enter walk
  and pick. Every combobox opens a `suggestion-container` of its own under
  its trigger, with a search field when Obsidian's has one.
- **Views**: search, the rows with their gear, Add view (named `View`, the
  fifth included). The Configure page carries the name field, the Layout
  combobox, the layout's own rows under Obsidian's labels, and the
  `more-vertical` menu — Default view, Duplicate view, Delete view.
- **Properties**: shown columns first, then the hidden `file.*`, formulas
  and note properties, faint; Add formula (`Untitled: ""` and its column),
  Hide all (`order: []`), `Add "x" property`; the gear's pages — display
  name and property type, or display name and the formula with its live
  *Valid formula* / *Invalid formula* line.
- **Filter**: rows of property, operator and value from
  `scoria_bases::rule`, with the observed operator lists per kind, pills for
  a list, a checkbox for a boolean, the advanced toggle to the statement and
  back, Add filter and Add filter group, and the collapsible sections with
  their count flairs.
- **Sort and group**: *Sort by* with grips that reorder by drag, *Add sort*
  appending a row that waits for its property; *Group by* with *Manual*,
  which is `groupOrder`, and the group list under it with its checkboxes
  and grips.
- **Results**: *Show all* faint until a limit is set, *Copy to clipboard*,
  *Export CSV...* through the desktop's save dialog.

Behind it, in the gpui-free crates: `View.order` is `Option<Vec<String>>`
so `order: []` round-trips; `groupOrder` hides the groups it does not name;
`scoria_bases::rule` parses a statement into a row and prints the row back;
`scoria_bases::csv` and the view, formula and display-name helpers in
`layout.rs`.

**Three things the headless drive taught.** The control socket's `type`
never reaches a pane's own `TextInput` — send `keys` one character at a
time. A deferred panel positioned from a measurement must read the
measurement *before* the frame that clears it, or it lands at the click
point and covers the bar; the box map now lives across frames and is pruned
when a panel closes. And a panel that moves by 15 px invalidates every
coordinate a script learned from the previous screenshot — read the state
dump after each click rather than trusting the aim.

Not built here, filed to stay: the list layout's *Indent properties* toggle
(its key is still unobserved), *Hide all* in the group list (an empty
`groupOrder` is not representable), the formula editor's completions and the
value fields' suggestion lists.

### Eight backlog entries, and the probe that unblocked three, 2026-10-30

A pass over what was left of [[UI parity backlog]], run as parallel worktrees
with the integration done here. What landed:

- **The local graph's Depth and direction options.** `localJumps`,
  `localBacklinks`, `localForelinks` and `localInterlinks` on `GraphView`, the
  Filters section drawing the Depth slider and three toggles in local mode, and
  a `local_subgraph` that records each node's BFS depth, walks out to
  `localJumps` hops and follows an edge only in the directions the flags allow.
  With Neighbor links off it keeps only edges whose endpoints differ by one
  depth, which hides the neighbour-to-neighbour edge. The options live for the
  session: Scoria writes no localgraph leaf, so there is nowhere to persist
  them.
- **Inline HTML as styles.** A tag stack in `RichBuilder` maps the measured
  subset onto runs, with four new `InlineStyle` flags (`underline`, `kbd`,
  `sup`, `sub`); an unclosed opener runs to the end of its paragraph, which is
  what the sanitizer capture records. A block of nothing but comments and
  `<script>` elements now draws nothing at all. `<pre>` is deliberately not
  promoted: Obsidian wraps it and gives it a copy button only with a `<code>`
  child, and the reading view's code block does the opposite on both counts, so
  the model promotion waits on two changes in the view.
- **Markdown image size hints and embeds outside a paragraph.** One
  `alias_parts` helper serves both spellings, so `![a|100](p.png)` and
  `![[p.png|100]]` cannot disagree again; an embed in a heading or a table cell
  falls through to the link arm rather than showing its own brackets.
- **The reading view's property pills** got their remove control, through one
  narrow sink (`ReadingHost::on_remove_item`) rather than the whole
  `PropertiesHost`. The workspace takes the event the way it takes
  `TaskToggled`, through the editor's buffer, so a pill writes the same bytes
  whichever view was clicked.
- **The file menu became `file_menu.rs`**, drawn once for every view that
  raises it, and the Backlinks and Outgoing links rows raise it now. **Show in
  system explorer** came with it (the D-Bus `FileManager1.ShowItems` call, with
  `xdg-open` on the parent folder as the fallback), and **Make a copy** on a
  folder: `Vault::duplicate` walks what the scanner would index and copies every
  file's bytes verbatim, rewriting no link, because what Obsidian does to a
  copied folder's links is unobserved.
- **The inline title.** `showInlineTitle` had no reader; the note's name now
  sits above its first block at h1 size in both views, as a *sibling* of the
  reading view's list so block indices and folds keep their meaning, and the
  editor reserves the same height above line 0 so a mode switch does not move
  the text.
- **The window frame style has a store**: the `frame` key of `scoria.json`,
  beside the vault list, where Obsidian's `obsidian.json` keeps its own.

Three more landed on the probe's own evidence, later the same day: **every
remaining core-plugin options tab** (Backlinks, Canvas, Page preview, Note
composer, Unique note creator, File recovery and Web viewer, each with its own
config type and `SettingChange`, every row tagged "not in Scoria yet" because
nothing reads these keys yet, and the rows whose key the probe never reached
drawing but writing nothing); **the editor's context menu**, which places the
caret and builds its rows from the selection the way the probe recorded, as an
extension of `file_menu` rather than a second widget; and **selection and copy
in the reading view**, an anchor and a head over a document-order walk of the
note's runs, with the handlers hung off each run of text because gpui can only
answer "which byte is under this point" for text that has been prepainted, and
`list` measures items it never paints.

**The probe is the part worth keeping.** Three entries had been filed as
"nobody has observed Obsidian", so `tools/obsidian-probe/editor-menus.mjs` went
and looked: the editor's right-click menu, the view header's actions, and every
core plugin's options tab with each toggle flipped twice, each dropdown walked,
and the `.obsidian` files diffed after every click, so each control's key is
observed rather than guessed. Both write-ups are in [[Specification]]. Three
things in it are worth remembering: a right click **places the caret** and the
rows are built from the selection as it stood; the **reading view has no text
menu at all**, only a link raises one; and the view header's **Bookmark action
has a zero rect** in the ordinary state, so it is hidden rather than missing.

**Driving the running app is what found the unfiled bug.** With everything
merged, the app was opened on the real vault over the control socket: the
inline title draws at one height in both modes, a scroll down and back returns
to an exact top, and the new Backlinks row menu matches the capture row for
row. Then Escape, which closes no context menu in Scoria and never has --
two passes of reading the code had missed it, and it is filed now.

**One integration trap, twice.** Several worktrees share one
`CARGO_TARGET_DIR`, and cargo's path-source metadata hashes do not include the
checkout path, so a build in one checkout is handed another's stale artifacts:
twice this showed up as `cargo` insisting a function that plainly exists is
missing. `touch` the files you edited, and check your new tests appear by name.

### The Daily notes and Templates options tabs, 2026-10-30

The backlog's "Every core-plugin options tab but two shows one 'Options not
shown yet' row". The configs were there (`DailyNotesConfig`, `TemplatesConfig`,
both round-tripping byte-exact), the rows were not, and neither were the
labels: the project rule is Obsidian's exact strings, observed, and the
Specification had none for these two tabs.

`tools/obsidian-probe/plugin-options.mjs` read both tabs off
`app.setting.activeTab.containerEl` and drove every control, reading the
plugin's file after each (`results/2026-10-30-plugin-options.json`, and
[[Specification#Observed Daily notes and Templates tabs, Obsidian 1.14.5]]).
Two things it settled that a guess would have got wrong:

- **"Date format" is a dropdown, not a field**, with four presets labelled by
  today's date in each (`2026-10-30`, `2026.10.30`, ...) and a fifth, Custom,
  that writes nothing and reveals a "Custom format" field. A preset writes the
  pattern as `format`, the default included: picking `YYYY-MM-DD` on a vault
  with no `daily-notes.json` creates `{"format": "YYYY-MM-DD"}`.
- **There is no toggle.** The "Open daily note on startup" row (`autorun`) the
  backlog entry named is not in 1.14.5's tab, so Scoria does not draw one.

The rows are the existing `TextField` and `Typed` shapes on the two config
types, with two additions to `Typed`. `label_of` renders an option's label
from its value, which is what makes the four presets read as dates rather
than patterns (and keeps `every_dropdown_writes_its_own_key_and_nothing_else`
true, since the write is still the static value). `local` names the option
that is a pick rather than a value: `pick` remembers it in
`SettingsView::local_pick` instead of writing it, `selected_of` shows it, and
`plugin_items` reveals the Custom format row for it — or for a stored format
that is none of the presets, which `shape` maps to the same option. The
descriptions carry Obsidian's "Your current syntax looks like this:" sample,
rendered from `workspace::now()` through `scoria_templates::format`, falling
back to the placeholder's pattern when the field is empty, as Obsidian's does.

`SettingChange` grew `DailyNotes` and `Templates`; `apply_setting` writes
`daily-notes.json` / `templates.json` through the same `write_config` the
switcher uses, whose bytes already match (two-space, no trailing newline),
and updates the `RwLock` the daily-note and template commands read from, so
every row is live and none is tagged.

Left as Obsidian has it only in shape: "Template file location" is a file
suggester there and a text field here, and its placeholder was not observed.

### Bases property ids, 2026-10-30

Obsidian 1.14.5 rewrote the demo vault's `Rocks.base` while it was open there:
every `note.composition`, `note.silica` and `note.density` in `order` and `sort`
came back bare, `properties` kept its `note.silica` key, and a header drag had
written `columnSize` keyed `note.silica` beside an `order` that now said
`silica`. The 2026-10-25 probe never saw this because none of its fixtures put
a qualified id in `order` or `sort`; `layout::qualify` was built on what it did
see — a bare `status` came back `status`, the image picker wrote `note.aliases`
— and wrote `note.x` for every id the UI added.

`tools/obsidian-probe/bases-ids.mjs` asks the question directly: one base with
every id-bearing key in both spellings, opened, saved through `setLimit(7)`,
then a drag on the `status` column. The answers, all from the one file
(`results/2026-10-30-bases-ids.json`, fixtures `ids.in.base` / `ids.out.base`):

- The loader qualifies in memory: the `Bare` view's `order: [file.name, status,
  price]` was `["file.name", "note.status", "note.price"]` in `q.views[2].order`.
- The serializer strips `note.` from `order`, `sort[].property`,
  `groupBy.property` and the keys of a view's `summaries`. `file.` and
  `formula.` ids pass through. The top-level `summaries` is keyed by summary
  name and is not an id map at all.
- The keys of `properties` are written as they are: `note.price` and a bare
  `status` both survived. So does `image: note.cover`.
- `columnSize` is keyed by the qualified id and never normalized: the fixture's
  `note.status: 150` sized the status column (150 px measured) while `order`
  said `note.status` and again after it said `status`, and the drag wrote
  `note.status: 239` in place.

Scoria now does the same, at the writer rather than the model.
`scoria_formats::base::written_id` strips `note.` in `View::to_value` for the
four keys, so the model keeps the file's spelling (the toolbar still adds
`note.x` through `qualify`, as Obsidian holds it) and the bytes come out as
Obsidian's. `TableLayout::width_of` looks an id up qualified first and as
written second, which is what makes `order: silica` find `note.silica: 90`;
`set_column_size` writes the qualified key and `clear_column_size` drops both
spellings. The demo vault's `Rocks.base` and `Volcanoes.base` were normalized to the
bare ids by hand so Obsidian stops rewriting them, which
`the_demo_vaults_bases_are_the_bytes_obsidian_writes` now insists on; the sorts
and widths that Obsidian session added to `Rocks.base` are in a stash, not in
the file, because `the_demo_vaults_rock_table_shows_the_rocks` reads the
committed view as "densest first".

Unprobed: whether a `columnSize` key written bare (`status: 150`, as an older
Scoria or a hand would write) sizes its column in Obsidian. `width_of` honours
it either way.

### Settings in a window of its own, 2026-10-30

Asked for: Settings should come up in a real window. Obsidian's does not — its
Settings is `.modal.mod-settings`, a modal over the workspace that owns the keyboard
until it closes (and, oddly, has no `.modal-bg`; see the Specification's note). This is
a deliberate divergence, taken on the grounds that the vault manager and Help are
already windows and that a settings panel is a thing you keep open beside the vault
rather than in front of it.

`SettingsView` stays where it was, on the workspace: it is the panel, it holds the open
tab, the open dropdown and the field being typed into, and the workspace still listens
to it for every `SettingChange` it writes. What moved is the frame around it.
`SettingsWindow` is a root view holding that one entity, opened with the desktop's own
decorations at 1100x720 — Obsidian's modal width, and a height to match — and the panel
lost the border, rounding, shadow and `max_w` it wore as a modal, because the frame
around it is now a real one. `Modal::Settings` is gone from the workspace's modal enum
altogether, which is the point of the change: `hotkeys_live` and `note_has_keys` are
both `self.modal == Modal::None`, so with Settings out of that enum the vault behind it
keeps its hotkeys and its focus.

Three things had to be kept whole across the move:

- **The socket's contract.** `state.modal.kind` has said `"settings"` since protocol 2,
  with the open tab's rows under it, and a caller should not have to learn that it is a
  window now. `describe_modal` reports `"settings"` when the window is up — the handle
  is checked with `WindowHandle::read`, so one left behind by a window the desktop
  closed reads as gone — and `focus_name` answers `"settings"` for the same reason: the
  focus is in another window and is not the workspace's to report.
- **Input.** `Ctl::input` is the window a caller is driving: the Settings window while
  it is up, the workspace's own otherwise. Keys, typing, clicks, the mouse, the wheel
  and `wait_idle`'s frame chain all go through it, and so does `window`'s activation
  and the size it reports back, since click coordinates are window-local and a
  screenshot captures whatever is in front. A resize still sizes the app's own window.
- **The window's lifetime.** The panel writes through the workspace, so a Settings
  window outliving it would show a vault that is gone and write nothing; worse, gpui
  quits on Linux only when the *last* window closes, so the orphan would keep the
  process alive with no workspace in it. `SettingsWindow` holds a release subscription
  on the `Workspace` entity and takes itself down with it. Verified by closing the main
  window with a KWin script while Settings was up: both windows went and the process
  exited.

Checked on the real app over the socket: `app:open-settings` raises the window and a
second one raises the same window rather than a second; a click at window-local
coordinates switches tabs; Escape and the panel's × close it and the editor takes focus
back in the main window; a toggle clicked in the window wrote `readableLineLength:false`
into the test vault's `app.json` and changed nothing else; and a dropdown's options
still paint over the rows below them.

Left as it was: a write that fails still reports into the workspace's notice corner,
which is now behind the Settings window rather than under its backdrop. The dropdowns
are still the panel's own popovers, clipped by the window as they were by the modal —
Obsidian's are native `<select>` popups, which the platform draws in a window of their
own and never clips.

### The vault manager, and a menu that would not close, 2026-10-29

Two reports against the switcher that had landed that morning: its menu stayed open
when the footer row was clicked a second time (it flickered and came back), and
"Manage vaults..." should raise a window to pick a vault from, the way Obsidian's
does.

**The menu that would not close** is the ordering of two handlers. The menu closes on
`on_mouse_down_out`, and a click on the footer row *is* a mouse down outside the menu:
the press closed it, then the click that ended the same press ran the row's toggle and
opened it again. Anything built this way has the bug, so the fix is the one a row with
a menu hanging off it needs: the row tracks its own hover, and the out-handler returns
without closing while the pointer is on the row, leaving the press to the row's own
toggle. The flicker was the frame between the two.

**The window** had never been read, only inferred: the switcher probe knew only that
`app:open-vault` left no modal behind. It leaves no modal because it opens a *window* —
`app://obsidian.md/starter.html`, a CDP page target of its own with no `app` in it, so
`cdp.mjs`'s `connect()` (which waits for a booted vault window) cannot see it.
`tools/obsidian-probe/vault-manager.mjs` drives the vault window to open it, attaches to
the new target by hand, and reads it (`results/2026-10-29-vault-manager.json`).

Three findings shaped the build. A row is the folder's **name over its parent folder's
path**, with the full path as the tooltip — not the full path twice. The list is **`ts`
descending**, which is *not* the switcher menu's order: the same registry draws its rows
in document key order in the menu and most-recent-first in the window, and the second
probe run proved it by sorting the file on disk six ways and matching only that one. And
the ellipsis is a seven-row menu; Scoria draws the three that do not move the user's
folders about (Copy vault ID, Reveal vault in system explorer, Remove from list) and
leaves "Rename vault..." and "Move vault..." for their own change.

Where Obsidian offers Sync, Scoria's third row is the sandbox vault, so the two rows the
switcher's tail used to carry both live in the window now; the menu's tail is Obsidian's
single "Manage vaults...". Obsidian had also pruned the missing vault's entry from
`obsidian.json` by the time the window was up; Scoria drops the row and keeps the entry,
on the grounds that a vault on an unplugged drive should not be forgotten.

There is no input automation on this desktop, so the ellipsis menu could not be clicked
to check where it lands: the window was built once with the first row's menu forced open
behind a throwaway environment variable, screenshotted, and the hook taken out again.

### The vault switcher, 2026-10-29

Reported as a bug: the switcher's menu was "showing duplicate vault paths" — two
dozen rows all reading `vault`. The registry was innocent; its 43 entries were 43
distinct folders, most of them scratch vaults a probe or an agent session had opened
under `/tmp`, and a row is the folder's name. So the question was what Obsidian does
with a list like that, which [[Specification#Observed shell typography and chrome, Obsidian 1.14.4 (installer build 1.13.7)]]
had been guessing at since 2026-10-21. `tools/obsidian-probe/vault-switcher.mjs` registered two vaults
named `vault` under different parents and one whose folder had been deleted, opened
the menu and read it (`results/2026-10-29-vault-switcher.json`).

Obsidian draws the duplicates exactly as Scoria did: a row is a `.menu-item-title`
holding the folder's name, with no path, no `aria-label` and no icon, so two vaults
named `vault` are two identical rows. What it does differently is drop a vault whose
folder is gone — Scoria listed it faint — and list the rows in the registry
document's key order rather than by recency, which the spec had claimed and
`VaultRegistry::vaults` had sorted for. Both are now matched: the sort is gone (a
vault keeps the place it was first opened in, a new one goes last), missing folders
are filtered out of the menu but kept in `scoria.json`, and the path stays as the
row's tooltip, which Obsidian has no equivalent of. Obsidian's tail row is a single
"Manage vaults..." opening its vault-manager window, which Scoria did not have then;
it does now, and the tail matches — see the next note.

### The explorer's context menus, 2026-10-28

The UI-rules pass of the same day captured the file-explorer menus but did not
build them, and filed an entry saying nine of the items were commands Scoria
has not got. Auditing that before building turned out to matter: **four** are.
`ExplorerEvent::OpenInNewTab` and `Workspace::open_in_new_tab` were already
there for Ctrl+click, tab groups had landed so "Open to the right" is a split
with a file of its own, `cx.write_to_clipboard` was already used in three
places, and `Search::set_query` behind `show_search` makes "Search in folder"
two lines. So the job was mostly drawing after all.

- **The model is a list, not a drawing.** `menu_items(&Target)` returns one
  `MenuItem` per row -- label, lucide icon, `Section`, and the
  `ExplorerEvent` it emits -- and `separators_above` puts a separator wherever
  the section changes, with **two** above `Danger` for the empty section
  Obsidian emits there. Nothing writes a separator down one at a time, so the
  menus cannot drift out of the shape the capture recorded, and both are a
  unit test that reads as the spec's own table. `Target` is `File`, `Folder`
  or `Blank`, which is also the whole of what the right-click has to decide.
- **The empty space below the last row** is Obsidian's third menu, the four
  `action-primary` items rooted at the vault. `uniform_list` hands an event
  outside every row straight through, so the list is wrapped in a div that
  takes the right-click, and a row's own handler calls `cx.stop_propagation()`
  so exactly one of the two menus opens.
- **Five icons** were cut from Lucide's source: `clipboard`, `folder-open`,
  `folder-search`, `separator-vertical` and `pen-line`. Two names in the
  capture are Obsidian's older aliases and resolve to drawings under current
  names -- `lucide-edit` is `square-pen`, already bundled, and `lucide-edit-3`
  is `pen-line` -- both read out of Lucide's own `aliases` metadata rather
  than guessed, the same trap the callout icons hit with `check-circle-2`.
- **Four new handlers.** "Open to the right" factored `split` into
  `split_beside`, where `None` duplicates the active tab (what a split is) and
  `Some(path)` is a fresh tab on that file with no history or view state to
  inherit; the flush and stash stay *above* the tab construction, because the
  `view_state` a split copies is the one the stash just wrote. "Copy path"
  writes the vault-relative path and shows no notice, because Obsidian shows
  none. "Open in default app" is one `std::process::Command` per platform and
  adds no crate. "Search in folder" writes `path:"<folder>/"`, the trailing
  slash keeping `Notes/` from also matching `Notes archive/`. `new_canvas` and
  `new_base` grew a `folder` argument; the commands still pass the vault root.
- **Obsidian's file row has no creation items.** Scoria's offered "New note"
  and "New folder" on a file -- the one thing in these menus that was wrong
  rather than missing. A test asserts no file-row item begins with "New ".
- **The socket reports the menu.** `state.docks.left.explorer.menu` carries
  the target, its path and the rows a reader would see, `"---"` per separator.
  Without it a harness could right-click and not read back what came up, which
  is what had kept these menus untestable from outside the process -- the same
  fix `state.modal.rows` got on 2026-10-24.

Driven through the release binary in a headless sway session, so nothing on
the desktop was touched. The three menus read back exactly as the capture
records them. The file menu's rows were then mapped by *effect* rather than by
guessing their geometry -- clicking every third pixel down the menu and
recording what changed -- which produced the bands below, and they are the
menu: nine items, every separator where Obsidian has one, and the doubled
separator above Rename visibly twice the width of the singles.

```
+  6..+ 33  a tab opened        Open in new tab
+ 36..+ 60  a group appeared    Open to the right
+ 63..+ 69  -                   separator
+ 72..+ 99  a file was copied   Make a copy
+102..+156  a prompt opened     Move file to... / Bookmark...
+159..+165  -                   separator
+168..+195  (menu closed only)  Copy path
+198..+204  -                   separator
+207..+234  (menu closed only)  Open in default app
+237..+252  -                   separator x2   <- 16 px against 7
+255..+297  a prompt opened     Rename... / Delete
```

Two rows show only that the click landed. "Copy path" is the clipboard
limitation the backlog already records under
[[UI parity backlog#Blocked by the harness, not by the code]]: a Wayland
client cannot own the selection without a real input serial, and a headless
session driven by synthetic events has none, so `wl-paste` reads back empty
however the handler behaves. "Open in default app" has no desktop handler to
answer it there. Both are pinned by unit tests on the string each produces
rather than by the harness.

What is left out, and why, is
[[UI parity backlog#Five context-menu items wait on features Scoria has not got]].
Two payloads the capture never recorded are marked OBSERVE in the spec: what
Obsidian's "Copy path" actually writes, and what its "Search in folder" puts
in the box.

### The settled UI rules, 2026-10-28

The backlog's "Settled by the probes of 2026-10-25 — the UI rules" entry held
fifteen answers and, it said, no code. That turned out to be half wrong: the
entry had gone stale, and eleven of its fifteen items had been built by the
work of the week after it was written without anyone striking them off. So this
pass began with a verification sweep rather than with code, and the sweep is
the reason it is worth writing down — it found three bugs that the stale text
had been hiding, one of them bad enough that it had been quietly wrong for
every vault.

What was already there, verified item by item against the running tree: the
callout icons for all 28 types, the ephemeral fold chevron and the absent
affordance on a callout with no `-` or `+`, the setext underline at body size,
the struck-through and muted done task, clearing every property down to
`\nbody\n`, Ctrl+E swallowed inside a text input, `graph:open-local` not
offered with no file open, the local graph's own scale 1, the collation tie
broken by the full path descending, and three of the four property-pill
gestures. Six of those eleven had no test pinning them, which is how an entry
like this goes stale in the first place.

- **The vacuous `All`**, the worst of what the sweep found. `foo OR` matched
  *every note in the vault*: the dangling branch parsed to a `Query::All([])`,
  and `eval`'s `All` arm returned true with no children to check, so the `Any`
  above it was satisfied by everything. `Any([])` already answered false, so
  the asymmetry was the bug. It is fixed in the matcher rather than in
  `Search::is_empty`, because `foo (` and `foo AND` do hold a matcher —
  Obsidian runs the search and prints "No matches found.", a real zero and not
  a gated pane — and because every other consumer of a `Search` inherited the
  same default. One of them was doing so visibly: a graph colour group with an
  empty query coloured every note in the graph. That now reads the empty query
  explicitly, the way the graph's search filter already did, so the behaviour
  is stated where it happens instead of falling out of the matcher.
  A dangling `-` no longer searches for a literal hyphen either, and `foo (`
  keeps its empty group instead of having it flattened away. All ten of the
  spec's shapes are a fixture now, asserting the match outcome rather than the
  parse tree, since two of the three bugs parsed fine and failed at eval.
  Whether `AND` is an operator at all is still unprobed and deliberately not
  implemented: the probe vault's `foo` notes contain no `and`, so the observed
  zero is consistent with "dangling operator" and with "ordinary word that
  matches nothing", and only the trailing shape is built.
- **The callout colours were the light theme's, in both themes.**
  `Theme::callout_color` took `&self` and never read `self.dark`, so every
  callout but `quote` was the wrong colour on the theme Obsidian ships. The
  values it needed were all already in the tree — `--callout-color` is a
  `--color-<name>` token, the same six the canvas presets and the highlight
  washes draw from — so the hue is picked by type now and the value comes from
  the theme. `CanvasColors`' own doc comment had claimed those presets were
  "the ones `Theme::callout_color` has for the same hues" since the canvas
  landed; it is true as of this pass. A fourth test locks the callout hues and
  the highlight washes to one source so they cannot drift apart again, and it
  caught the light blue being `0x086dff` here and `0x086ddd` in
  `highlight_color` for the one token — the spec records `#086ddd`.
- **The property pills take Backspace twice.** The gesture is a pure state
  machine (`PillStep` in `properties.rs`), and `Field::backspace` returns it
  as a `#[must_use]` rather than offering a plain delete beside it: the old bug
  was exactly a key path taking the character route and skipping the gesture,
  so now no caller can. Press one selects the last pill and writes nothing,
  press two issues the existing `remove_item` change, and the walk backwards
  rebuilds the trailing input from the row as it then stands — `ListEdit`'s
  items are a pre-removal snapshot, and committing one would write the removed
  item back. Enter now leaves the input open the way Obsidian does, with the
  bytes it writes unchanged, and the remove control is `lucide-x` instead of a
  `×` character.
- **The empty tab** is Obsidian's: `New tab` wherever its name is shown — the
  tab strip had it, the view header and the window title still said "No file is
  open" — four pills (`New note Ctrl + N`, `New base`, `New canvas`,
  `Go to file Ctrl + O`) each running the command it names through the existing
  registry, so `hotkeys.json` applies and a pill whose plugin is off is left
  out; no mode switch in the header; and a status bar that reads `0 properties`,
  `0 words`, `0 characters` rather than nothing. The `self.report("No file is
  open")` status messages are a different string for a different thing and were
  left alone. The logo stays above the pills, where Obsidian has pills only.
- **The view-header title renames in place.** A single click puts the caret at
  the clicked offset, typing edits while the file keeps its name, Enter commits
  through the existing `rename_with_links`, Escape abandons. It is not a
  `TextInput`: that paints its own bordered box and exposes no way to place a
  caret, so the title has a small model of its own (`title_field.rs`) and the
  header paints a shaped line in a `canvas` so a click maps to a byte offset.
  The resting look is unchanged plain header text. Two gpui traps showed up
  and are worth remembering: a `canvas` host has no intrinsic height, so the
  title vanished until it was given one, and a focus handle only joins the
  dispatch tree with the frame that paints it, so the first click needs
  `window.on_next_frame` — the same rule as
  [[#The frame, the type and the icons, 2026-10-20]].
- **Both location dropdowns** are selects now rather than text fields. The
  attachment one writes the four shapes Obsidian writes (`/`, `./`,
  `./Attachments`, `Attachments`) and reveals Subfolder name or Attachment
  folder path off the *selected option*, so the dependent row appears the
  moment the option is picked and all three are absent at the default
  settings; the first pick on an empty `app.json` leaves exactly
  `{"attachmentFolderPath": "/"}`. Where each shape sends a file is
  `scoria_vault::ops::attachment_path` — a leading `./` is relative to the
  note's folder, anything else is vault-absolute, `/` and `""` are both the
  root — with the spec's six rows as tests. It has no caller: Scoria creates
  no attachments yet, which is also why all three rows keep their
  `not_yet()` tag. `Honored::No` is "not read at all yet: the value is written
  for Obsidian", and a resolver with no caller honours nothing; the tag the row
  shows reads "not in Scoria yet", and that is still true. It comes off with
  the first caller.
- **A click that dismisses a dropdown is spent on the dismissal**, and Escape
  over an open list closes the list rather than the modal. Both are pure
  decision functions (`popover_swallows_click`, `escape_closes`) called by
  every clickable in the modal, so the next control added cannot forget them.
- **The spec gained two corrections and lost one wrong row.** "Default location
  for new notes" was recorded as "the same four values as attachments"; the
  2026-10-25 capture itself holds that row as *three* options over
  `newFileLocation`'s own enum (`root`, `current`, `folder`), which is what
  `Specification.md` says now. The half-typed-query prose that ended "Scoria
  gating only a wholly empty query is right for the first group and wrong for
  the second" is now the record of what was built, with the `AND` question
  marked OBSERVE. The callout table says which of its values were read and
  which are the same token's light value rather than an observation.

Left undone on purpose, each for a stated reason: the reading view's pills
still have no remove control, because `PropertiesHost` is built only by
`EditorElement` and a dead × is worse than its absence (the handoff is an
event beside `TaskToggled` plus one subscription, written down in
`reading/view.rs`); the explorer's context menus stay a short subset, because
the captured menu wants `Open in new window`, `Merge entire file with...`,
`Open version history`, `Open in default app` and `Show in system explorer`,
commands Scoria has not got, and listing a row that cannot run is the thing
the palette refuses to do; the empty tab's header has no Bookmark or More
options, which no view header in the app has yet; and the `.inline-title` in
the note body is a separate element and a separate job.

### Folding, 2026-10-26

Four backlog entries said the same thing from four sides: no heading or list
folding in the editor, no heading folds in the reading view, `foldHeading`
with no consumer, and `editor:toggle-fold-properties` a no-op from a preview
leaf. All four are closed, to
[[Specification#Observed heading fold behavior, Obsidian 1.14.4]] and its
2026-10-25 pass; the extents in both tables are unit tests in
`crates/scoria/src/fold.rs`, and the commands, the hover indicators, the
reading-view chevron, the mode-switch hand-over and the relaunch were driven
through the release binary on the probe's own note.

- **`fold.rs`** holds the model: `foldables` walks the one parse for the
  lines that fold — top-level headings through the line before the next of
  the same or a higher level, trailing blanks included and the last one to
  the end of the file; list items with lines under them, the blank line
  after excluded; nothing in a blockquote or callout, no setext underline,
  no heading on an unterminated last line. A fold is remembered by a
  `FoldKey` (kind, text, which of the lines with that text), resolved
  against the foldables after every parse: an edit above a heading moves
  its fold with it, an edit to the heading's text re-keys it by line, a
  heading that goes takes its fold away. `fold-more` and `fold-less` walk
  outward and back, as observed.
- **The editor** keeps `folds`, the resolved `hidden` runs and the
  foldables from each parse. Hidden lines take no height, prepaint steps
  over them, a vertical move passes them, and the folded line shows `…`
  (a display-only piece of the `DisplayLine`) in Live Preview and source
  mode alike. The indicator is a chevron 15 px left of a heading line and
  10 px left of a list line, shown on hover and always while folded; a
  mouse-down on it toggles. A fold command leaves the caret where it is,
  as CodeMirror does, so `fold-less` from inside a folded section still
  finds it; a caret that *arrives* in a fold — a link, a search hit, an
  outline row, an edit — opens it. Only the parse of the current text
  settles the folds: a stale parse's foldables would drop them.
- **The reading view** collapses a heading's section — the blocks after it
  to the next heading of the same or a higher level return empty, so they
  are absent rather than hidden — behind Obsidian's
  `heading-collapse-indicator`: a chevron 28 px into the left margin,
  revealed on hover, that only its own click toggles; the heading's text
  and the space beside it do nothing, as observed. The heading is drawn by
  the view itself so its margins sit outside the box the chevron is placed
  in, and the box reaches into the margin so hovering the chevron counts.
  List folds do not collapse anything here; they ride along in the key set.
- **The two views share one set.** A mode switch hands the keys and the
  properties fold across, so the editor's fold collapses the same section
  in reading view and a section collapsed there is folded on the way back.
- **The record** is Obsidian's `{"folds":[{"from","to"}],"lines"}`, per
  note, in `note-fold/<vault id>.json` under Scoria's configuration folder
  (`~/.config/scoria`, where `scoria.json` lives) and never in the vault.
  It is written on leaving a note and on quit, read as a note opens, and the
  editor re-derives each `from` line's extent from the heading — a stored
  `to` is advisory, as observed. A rename carries the record with the
  note. `{0,0}` is the properties fold, kept and restored with the rest.
- **`foldHeading` and `foldIndent`** gate the two kinds at parse time; with
  `foldHeading` off the reading view draws no chevron.
- **`editor:toggle-fold-properties`** from a preview leaf now folds the
  reading view's own properties block.

What this build decided on its own is listed in
[[Specification#What building folding settled, 2026-10-26]].

### The settled editing commands, 2026-10-26

The backlog's "Settled by the probes of 2026-10-25 — the editing commands"
entry held thirteen answers and no code. All of it is implemented now, to the
bytes in
[[Specification#Observed editing command behavior, Obsidian 1.14.5 (installer build 1.13.7)]]
and the 2026-10-25 block of
[[Specification#Observed auto-pair behavior, Obsidian 1.14.4]]; each shape in
those tables is a unit test in `scoria-text`, and the whole set was driven once
through the release binary over the control socket on a scratch vault, which
read back the same bytes.

- **Fourteen command ids join `RUNNABLE`**: `editor:insert-callout`,
  `-codeblock`, `-mathblock`, `-horizontal-rule`, `-tag` and `-footnote`
  (`format::block_insert_plan`); `editor:cycle-list-checklist`
  (`cycle_checklist_plan`); the six `editor:toggle-highlight-<colour>`
  commands; `editor:clear-formatting` (`clear_formatting_plan`, which walks
  the one parser's tree, so `snake_case` and the inside of a code span are
  safe); and `editor:set-heading`, registered as a command that runs and
  changes nothing, with a comment saying that this is what Obsidian does.
- **Mod+L inserts `- [ ] `** on a line without a checkbox — after a list
  marker, a `> `, leading whitespace — and the caret moves with it; over a
  selection the decision is taken once (flip all, add to all, or invert
  each), blank lines ignored. The "no checkbox to toggle" notice is gone.
- **The cycle** is bullet → `[ ]` → `[x]` → bullet, the marker kept, a
  custom status discarded on the first press. Over a selection with a line
  that is not a list item every line is pulled back to a bullet; otherwise
  each line advances one step — the converging rule where Obsidian's own
  output oscillates.
- **Highlight colours** write one emoji after the opening `==`. The parser's
  `Highlight` node now carries `color: Option<HighlightColor>`, taking the
  emoji off its first text node, so the reading view paints `<mark
  data-highlight="red">` without showing it; the HTML renderer writes the
  attribute. The wash is the theme's `--color-<name>` at 0.3 alpha; only red
  was measured (`oklch(0.659737 0.216875 23.8105 / 0.3)`, the dark theme's
  `#fb464c`), the other five take the canvas preset tokens. Live Preview
  still shows the emoji in the source text; whether Obsidian's does is
  unprobed.
- **Inline toggles wrap each line** of a multi-line selection (blank lines
  skipped, mid-line edges kept), `toggle-comments` excepted; a bare caret
  takes the word under it. After a multi-line wrap the selection covers the
  wrapped text, markers included, so a second press strips every line.
- **Auto-pairing is the one rule**: a bracket closes when the character
  ahead is whitespace, the end of the line or a closing bracket; a quote or
  marker needs that and whitespace or the start of the line behind. No
  context suppresses it. Skip-over is provenance: `TextBuffer::planted`
  holds the closers the editor wrote, shifted by every edit, dropped by
  undo, by a vertical move or a click (`forget_planted`) and by any edit
  that lands on them, so `x|)` typed `)` writes `x))` and `[[Ty|]]` plus
  `]` `]` steps out. The old unmatched-opener scan is gone.
- **Shift+Tab** takes one unit of display columns off, a tab counting
  `tabSize`, and writes the rest back as tabs then spaces (`useTab`) or
  spaces; with `useTab: false` the unit — for Tab too — is four spaces
  whatever `tabSize` says, as observed. Enter on an empty nested item keeps
  its own one-step rule, which the probes did not touch.

What this build decided on its own is listed in
[[Specification#What building the editing commands settled, 2026-10-26]].

### Math, 2026-10-26

`$x$` and `$$x$$` showed their TeX in the accent colour; they are now typeset.
The engine is [RaTeX](https://github.com/erweixin/RaTeX) 0.1.15 (MIT), a
KaTeX-compatible TeX math engine in pure Rust that was chosen over the
alternatives on crates.io for coverage: the whole of KaTeX's math syntax plus
mhchem, with a display list as output rather than an image. Obsidian uses
MathJax, which accepts more (`\require`, `\newcommand` living across
formulas, some AMS extensions); where the two disagree the formula fails to
parse here and is shown the way a syntax error is shown there.

- `scoria-math` (no gpui) wraps the engine: `typeset(tex, display)` parses,
  lays out in display or text style and flattens RaTeX's `DisplayList` into
  a `Formula` of glyphs, rules, rectangles and paths in em units, with the
  baseline at `y = height`. Every result, errors included, is cached
  process-wide behind a mutex, because a frame asks for the same formula
  several times and the views have no state of their own to keep it in. The
  KaTeX faces (SIL OFL, twenty TrueType files, 590 KB) come through
  `ratex-katex-fonts`; `Face` names the family, weight and style, and
  `rasterize` draws a character of one at a device size and subpixel offset
  with `ab_glyph`. A glyph is named by the character, not a glyph id: RaTeX
  lays bold and script letters out by their Unicode mathematical
  alphanumeric code points, but KaTeX's files keep those glyphs at the ASCII
  letter, and `katex_ttf_glyph_char` undoes that. Black, the engine's
  default, becomes "the text colour"; a `\textcolor` keeps its own.
- The faces are **not** registered with gpui's text system, and the first
  build did exactly that and drew nonsense: gpui's cosmic-text backend drops
  any face whose cmap has no `m` when a family is loaded (a guard against
  icon fonts), which is every KaTeX size face, AMS, Caligraphic and Script,
  so big operators, matrix parentheses and `\mathbb{R}` fell back to Inter;
  and the KaTeX italic files set no italic bit (`fontdb` reads every one as
  `Normal`, angle 0), so the family matcher handed `KaTeX_Main` regular out
  as the italic file and digits and `\text` came out slanted. Both are
  properties of the files and the backend, not of this code. Registering
  them would also have put twenty `KaTeX_*` families in the Settings font
  pickers.
- `scoria::math` paints a `Formula`: each glyph as a bitmap (the text colour
  with coverage as alpha, straight BGRA as gpui takes images), snapped to a
  quarter device pixel horizontally and a whole one vertically and placed so
  its pixels land on the grid one to one, cached per face, character, size,
  subpixel variant and colour; quads for rules and boxes; `PathBuilder` fill
  or stroke for radicals, stretched delimiters and wide accents. Rules are
  never thinner than a device pixel. A `FormulaElement` is the fixed-size
  element the reading view's `$$` block and the Live Preview widget lay out.
- **Inline math is the hard part**: gpui shapes text and nothing else, so a
  line has no slot for an element. An inline formula is therefore laid out
  as a run of no-break spaces (figure space, no-break space, narrow no-break
  space, measured in the text font at the size in force) at least as wide as
  the formula, which wraps, selects and maps clicks like text; the formula
  is painted over the run afterwards, on the row's baseline and centred in
  the run's slack, which is under the narrowest of the three spaces. In the
  reading view `Renderer::rich_at` rebuilds the paragraph string with the
  placeholders, carries the other runs and the links across the edits, and
  wraps the `InteractiveText` in an `Overlay` element that reads the
  `TextLayout` after prepaint for where each placeholder landed. In Live
  Preview `preview::display_line_with` takes a placeholder provider and
  substitutes the whole `$...$` span (the Sub piece maps every source byte
  of the formula to the placeholder's start, so a click lands inside the
  construct and reveals it); `DisplayLine::math` records each formula's
  display range, `shape_display` grows the row for a formula taller than the
  font's ascent and descent, and the paint pass draws the formulas after the
  text. The editor measures the three spaces at the start of every prepaint,
  so the first frame already has placeholders. A formula that does not parse
  falls back to the old behaviour there (dollars hidden, source in the
  accent colour); in the reading view the source is shown in MathJax's error
  red.
- `$$x$$` on one line inside a paragraph is display math: the reading model
  splits the paragraph at it (`Segment::Math`) and draws it as a centred
  block, as MathJax's `display="true"` container does; in a heading, a table
  cell or Live Preview's line it stays inline, in display style.
- A `$$` block wider than the note scrolls sideways, as MathJax's container
  does, instead of wrapping or clipping.

Seen over the control socket on a scratch note and on the demo vault's
`Vesiculation` and `Magma viscosity` notes, which now carry a formula each:
inline fractions, sums with limits and `\sqrt{2}` on the baseline in the
reading view, in a heading at the heading's size and in list items; a `$$`
block centred with a full-height integral and matrix parentheses from the
size faces and `\mathbb{R}` from the AMS face; `aligned` rows; a one-line
`$$...$$` splitting its paragraph; both error forms in red; the same note in
Live Preview with the matrix line and the wide line grown to hold their
formulas; the cursor placed inside `$e^{i\pi}$` bringing its source and
dollars back; a click on the rendered `\sqrt{2}` landing on its opening
dollar; the dark theme painting the formulas in its text colour.

Not probed against Obsidian, and said so in `Specification.md`: the error
rendering (MathJax's `merror` is remembered as red source text; the message
is in a tooltip there and shown nowhere here), the vertical margins of a
display block, whether an inline formula grows its line in Live Preview the
way it does here, and a one-line `$$x$$` in Live Preview, which stays on its
line here in display style where Obsidian's CodeMirror shows a block widget.

### PDF view, 2026-10-26

A `.pdf` opened on the "not supported yet" placeholder; it now opens in a
viewer, and `![[x.pdf]]` draws the same viewer inside a note. Four pieces,
built in parallel and joined on a shell that was written first:

- `scoria-pdf` rasterizes pages with [hayro](https://github.com/LaurenzV/hayro)
  0.8, a pure-Rust PDF renderer (Apache/MIT; its own test suite is the pdf.js
  and PDFBox corpora). `Document::open` parses the bytes, `render(page,
  scale)` gives straight RGBA over white, `outline()` walks `/Outlines`
  through named destinations and GoTo actions, `title()` decodes the Info
  dictionary, `page_text()` is a text-only `Device` for find, and
  `parse_subpath` reads `#page=3&height=400`. `Document` is `Send + Sync`;
  nothing panics on garbage, truncations or an empty file. A text-only A4
  page renders in 3–5 ms at 1x and 10–12 ms at 2x in release. The fixtures
  are typst output (`tests/fixtures/pages.typ`) plus two hand-written PDFs
  for a rotated and a blank page.
- `scoria::pdf::documents` is the one place a file is parsed and a page
  rendered: an app-wide cache filled on the background executor, answering
  "not yet" until the work lands and refreshing the windows then. A page is
  an `ImageSource::Custom` closure, so an `img` asks for its page on first
  paint and nothing renders for a page nobody drew; rendered pages are
  bounded at 256 MB and the least recently drawn are let go, telling gpui to
  drop the texture too.
- `scoria::pdf::view` is the leaf: the 38 px toolbar, the 140 px sidebar
  with thumbnails and the outline tree, the find bar, pdf.js's zoom ladder
  and its page-number rule, Right/Left paging, `#page=` from links and the
  socket, and `state.pdf` on the control socket.
- `scoria::pdf::embed` is the same viewer in a box: one page tall by
  default, `#height=` otherwise, lazily built, scrolling its own pages until
  it runs out and then the note's; the canvas's file card draws it too, at
  the node's `subpath` page. Live Preview needed nothing: an embed-only
  paragraph already renders through the reading renderer.

Nothing of the chrome was guessed: `tools/obsidian-probe/pdf.mjs` ran 36
steps against Obsidian 1.14.5 first, and
[[Specification#Observed PDF view behavior, Obsidian 1.14.5 (installer build 1.13.7)]]
is what the view was conformed to. Three of its findings shaped the build.
**The leaf is file-only**: `workspace.json` carries
`{"type":"pdf","state":{"file":"doc.pdf"}}` and never a page or a zoom; those
live in pdf.js's own `localStorage['pdfjs.history']`, outside the vault, so
Scoria writes nothing either and keeps a tab's page and zoom in memory for
the session only (the same reasoning that put file recovery outside phase
3). **There is no zoom select and no rotate**: two step buttons on a ×1.1
ladder rounded to tenths, and a Display options menu; `Ctrl+=` is the
window's zoom, not the viewer's, so it is not bound here. **An embed is a
whole viewer**, toolbar included, sized to its first page — which is why
the embed and the leaf share one drawing rather than the embed being a
picture of a page.

The probe cost one trap worth recording: pdf.js's history is keyed by the
document's fingerprint and shared across vaults, and a rotation left in it
by the first pass came back on every later open of the same fixture, in
leaves, embeds and canvas cards alike. The clean `b` steps of the results
file are what the spec reads. [[Specification#What building the PDF view settled, 2026-10-26]]
lists what is this build's reading rather than an observation.

Not built, and said so in the menus: two-page spreads, Adapt to theme, the
find bar's settings toggles, text selection with its three copy strings
(there is no text layer), the sidebar resizer, the hover popover, the
embed's *Open* menu (the button opens the file), *Save current position in
document* on a canvas card (the probe saw it do nothing), match
highlighting, and password-protected files (`Error::Encrypted`).

On the method: the split was five agents — the probe, the crate, the view,
the embeds, and this write-up — with the renderer's API frozen in the brief
and the cache written before the view and the embeds started, so the two
could build against the same thing without waiting on each other. Two
things went wrong that the next split should know. An agent that starts a
long command in the background ends its turn when the command does not,
and nothing wakes it; long commands belong in the foreground with a
timeout. And a usage limit cut all three builders off at once mid-run;
each resumed from its transcript without losing work, but a shared icon
file was deleted by one and restored by another in the gap, which is the
kind of thing a frozen file list prevents.

### Bases: the rest of the view, 2026-10-25

A `.base` is four layouts over one engine, and the view drew one of them,
read-only. The rest landed in a day, in one shape: the shell (`bases::view`)
holds the parsed file, the showing view and the table it resolved to, and each
layout adds its own methods and its own state to it. Every layout draws the
**same resolved table**, so `groupBy`, `groupOrder`, `sort` and `limit` are
answered once in `scoria-bases` and nothing in the app reorders a row.

- `scoria-bases::layout` reads a view's layout keys off its own map and writes
  them back as Obsidian writes them: an integral number bare, a default
  dropdown value as an *absent* key, and a layout change keeping the previous
  layout's keys in place. All three are observed.
- **cards** is a wrapping grid, **list** a virtualised line per row, **kanban**
  a column per group with each column virtualising its own cards. A card's
  image comes from the `image` property, which the engine evaluates beside the
  cells because it is not one of the columns.
- **the toolbar** is six panels rather than menus of rows, which is what the
  run observed, and every write goes through `edit_view`/`edit_base`.
- **editing through the table** writes the *note's* frontmatter, planned over
  that note's own bytes, so its CRLF, its BOM and every key the edit did not
  name survive.
- **an embedded base** resolves through the same engine on the file's first
  view, with a per-model cache: one resolve of a 20 001-row view is 66 ms, and
  a note with two embeds of it builds in 112 ms.

Two decisions are worth keeping. A note is written by the **workspace**, not
by the view: a base's row is another file, it may be open in a buffer with
unsaved edits, and a write behind that buffer's back would be thrown away by
its own next save — so the cell reports the change it wants and the workspace
guards it, the way the unlinked-mention write does. And `bases::writes` holds
one implementation of each view write, because the toolbar's panels and the
column header's menu both write `sort` and `order`; consolidating the two
copies turned up a checkbox that collapsed a view with no `order` to a single
column.

The work was split six ways over the files — the layouts, the toolbar, the
editing, the commands, the embed — which worked because the shell was built
and frozen first and each piece owned its own file. What it cost is the
duplication the split invited: four helpers and the scroll-body walk existed
twice before the consolidating pass moved them into `bases::cells`, and two
surfaces had grown their own `prepend_sort`.

Almost nothing in this build is a new observation: the runs rendered a table
and nothing else. [[Specification#What building the rest of the Bases view settled, 2026-10-25]]
is therefore a list of **readings** rather than of behaviors — what a card's
title is, what a kanban column's header says, whether a cell can be edited in
place at all (the one captured cell control is a *disabled* checkbox, which
argues against it), and three toolbar controls left inert because what each
writes is not derivable. "Hide all" is the sharpest of those: `order` is
exactly the shown columns, but an absent `order` shows the implied ones, so a
list meaning "none" has no spelling. Each is one click of a probe.

### Bases table view, 2026-10-25

A `.base` opens on its table instead of the "not supported yet" placeholder.
Read-only: the file is drawn, never written. Six pieces, which is also how the
work was split —

- `scoria-bases::table` resolves a view against the vault: the base's filters
  and the view's own, the columns of `order`, the cells, `sort`, `groupBy` and
  `limit`. It reads no vault; the caller hands it one `FileData` per note.
- `scoria-bases::cell` is what one cell shows, which is **not** `toString()`:
  null and a boolean are empty, a List joins with a bare `,` while each element
  keeps its own rendering, a Link is its text.
- `scoria::bases::rows` is the bridge from the vault's scan and cache to those
  values, with no disk reads at all — 114 ms over 20 000 notes, against the
  2 s index gate and the 256 ms the load itself costs.
- `scoria::bases::view` draws it: a 30 px header row, rows in a reset-not-
  spliced variable-height list, a disabled checkbox for a boolean, group
  headers, the parse-error banner.
- The workspace wires it as it wires the canvas: `MainView::Bases`, a
  `FileKind::Base` arm in `show_file`, `release_bases`, the socket's `bases`
  state, a `lucide-layout-list` leaf.
- `tests/table_conformance.rs` holds the observed rules, and
  `docs/scoria-demo/Rocks.base` and `Volcanoes.base` are the dogfood.

A base is a view over the *whole vault*, which is the one place it differs from
every other view in the shell: a canvas card is rebuilt when its own file
changes, but any change at all may change a base's rows. So `after_changes`
invalidates every group's base, and the table follows the vault live — adding a
note that matches takes the demo's table from 8 rows to 9 without reopening it.

What the build settled against the observations is in
[[Specification#Observed Bases table view, Obsidian 1.14.5 (installer build 1.13.7)]]:
the header's `displayName` lookup is by the *qualified* id, a `file.*` column's
header is Obsidian's own label rather than the id's last segment, an empty
`.base` is one default table of the whole vault, and the no-value group leads
under an ascending `groupBy`. The one thing nobody should mistake for observed
is `groupOrder`: it is in the schema and in the view object's own property
list, but nothing in either probe run ever wrote one, so the implementation's
ordering is a guess with a probe named for it.

### Bases evaluator, 2026-10-25

`scoria-bases` evaluates a statement as well as parsing one. The crate reads no
vault: the host implements a `Context` and fills in a `FileData` per row, so
nothing here depends on `scoria-vault` or on gpui, and a test builds a row in
memory.

The ratchet is the point, as it was for the parser. The same CDP run that
captured 277 parse trees also captured what Obsidian *answered* for each
statement it evaluated, so `tests/obsidian_values.tsv` holds 1044 of those —
the statement, the rendered text and the `lucide-*` type tag, or Obsidian's
exact refusal — and the harness pins the clock to the run's own second and
rebuilds the run's row. 1166 observations were read and 122 dropped with a
reason each: the wall clock and `random()`, the values the probe could not
serialize (a Link or a File alone: `String(value.data)` cannot say which it
read), and the steps keyed by a label rather than by a statement, which is the
trap the parser's extractor hit.

Three rules decide most of the behaviour, and all three are observed. **Null
absorbs**: a missing property is null and null answers every call and every
access with null, with exactly three exceptions — `isEmpty()` is true,
`isTruthy()` is false, `toString()` is the String "null". **Comparison coerces
where arithmetic refuses**: `"3" > 2` is true while `1 + true` is
`Invalid operator between Number and Boolean`. And **comparison against null is
three-valued**: `nosuchprop > 1` is null rather than false, where `"abc" > 1`
*is* false — two failures that are easy to collapse into one and must not be.

What the build itself settled, against the summary written the day before, is
in [[Specification#What building the evaluator settled, 2026-10-25]]: the
refusal order every function follows, `this` as the base file's own context
rather than a File, `key` and `value` as what an Object's `filter` binds, a
Tags value naming itself `List`, and eight smaller corrections. The one that
cost real work is the Duration: its properties are fractional *totals*, and
`months` is the duration laid on the calendar from the Unix epoch, which is the
only reading that reproduces the recorded `9.761398643219833` — a fixed-length
month gives 9.7449, 9.7513 or 9.8868.

What is not built: the view. Nothing in the app calls the evaluator yet.

### The active tab joins the view, 2026-10-22

The tab strip drew its outline as a bottom border, which ran under the active tab
too and cut it off from the view header. The outline is now a 1 px hairline laid
along the strip's bottom edge: the active tab reaches that edge and paints over it,
so it joins the header below in one colour, and the other tabs stop a pixel short
and keep the line under them, as Obsidian's root tabs do. The join has Obsidian's
feet too: outside each bottom corner a 10 px region (the top radius again) between the
tab's edge, the strip's bottom and a quarter-circle, painted as a path in the tab's
colour so the tab's edge curves out into the header. Only that region is painted: a
first cut covered the square with a strip-coloured rounded block, which showed as a
square whenever the neighbouring tab's hover wash lit up under it. They are painted
deferred so that wash stays underneath the curve.

### Tab hover, 2026-10-22

Scoria washed the whole 34 px tab outline on hover; Obsidian washes a smaller rounded
box inside it. Probed over CDP first (`tools/obsidian-probe/tab-hover.mjs`, four tabs,
each hovered in turn, the close button, the active tab and a dock tab, both themes,
with a screenshot of the strip per state): the tab is padded `1px 4px 4px` around
`.workspace-tab-header-inner`, a 4 px-rounded box padded `0 3px 0 6px`, and hover
paints `--background-modifier-hover` on that inner box only. The title keeps its
colour, the close button appears and brightens its cross under the pointer without a
wash of its own, the active tab shows nothing, and no divider hides: the divider is
the inner box's `::after` at the tab's right edge in `--tab-divider-color` (#3f3f3f
dark, #dadada light), bare only around the active tab. Two earlier notes fell: the
spec's "a hovered tab hides its own divider" and its #555555, both read off a
screenshot. Findings in [[Specification#Observed shell typography and chrome, Obsidian 1.14.4 (installer build 1.13.7)]]'s "Chrome"
paragraph; raw data in `results/2026-10-22-tab-hover.json`.

Built: `render_tab_strip` pads the tab 1/4/4 and puts the title and close button in
an inner box that takes `bg_alt` through `group_hover("tab")` when the tab is not
active; the divider no longer hides on hover; the close button lost its hover disc
and its cross goes `text_muted` → `text` through a `tab-close` group; `tab_divider`
is now the measured token in both themes. Seen over the control socket at 1.45x:
the hovered tab's wash is a box inset from its outline, measured at gray 54 over the
strip's gray 40, which is 6.7 percent white, the lines on both sides of it still
there, nothing on the active tab. The strip's 2 px gap between tabs went the same day:
Obsidian's tabs touch, and with the gap the divider on a tab's left edge sat 6 px from
the box on its left and 3 px from the one on its right. The tabs now touch, the line
straddles the edge (`left(-0.5)`), and at 1.45x it measured 6 device pixels from the
hovered box on either side; the new-tab button keeps its 8 px by margin.

The strip's right end followed (`tools/obsidian-probe/tab-list.mjs`, findings in the
spec's "The strip's right end"). Three changes: the divider moved to each inactive tab's
right edge, Obsidian's `::after`, so a hairline now parts the last inactive tab from the
new-tab button; the new-tab button, the tab-list button and the sidebar toggles sit at
Obsidian's y 8.66 and y 8 (margins 7 and 8 under the strip's bottom) instead of 5, which
puts them on the titles' line, measured at 1.45x as plus, chevron and titles all centred
on logical y 45.5; and the strip gained the tab-list button, `chevron-down`, whose menu
is Obsidian's: Stack tabs (runs `workspace:toggle-stacked-tabs`, which Scoria still
reports as not available), Bookmark N tabs... (the group's tabs with a file, through
`BookmarkDraft::Tabs`), Close all (`close_group`), then a row per tab with a check on the
active one. Two more Lucide icons came in for it, `layers` and `file`. The menu hangs off
a `relative` wrapper around the button like the explorer's sort menu; a wrapper lays the
anchored menu out *below* the button, so the offset is the 2 px gap, not the button's
height.

A regression on the way, caught by the user: once the divider moved to the tab's right
edge, the next tab, painted later with an opaque background, covered the half of the
line astride the edge, and whether any sliver survived depended on where the edge fell
between device pixels at 1.45x. One line showed, its neighbour did not. The divider is
now `deferred`, like the active tab's feet, so it paints after every tab.

New tab, probed the same day (`new-tab.mjs`, the second of four tabs active): Obsidian
appends the new tab at the strip's right end and activates it, from the button and from
`workspace:new-tab` alike, and a second press appends another after it. Scoria had been
inserting it right after the active tab; `new_tab` now pushes to the end, which
`open_in_new_tab` inherits.

### Explorer keyboard, 2026-10-21

Probed first again: `tools/obsidian-probe/explorer-keyboard.mjs` found that a click
which opens a file hands the keyboard to the editor — so the first run's arrow keys
all landed in the editor — and the second run entered the tree through
`reveal-active-file` instead. The findings are
[[Specification#Observed file explorer keyboard behavior, Obsidian 1.14.4 (installer build 1.13.7)]]:
arrows walk the visible rows without opening anything, Enter opens, Right opens a
folder or steps into it, Left climbs to the parent and closes it, Escape goes back
to the editor, F2 renames and Delete asks.

Built: `FileExplorer` holds a `FocusHandle` under an "Explorer" key context, with
the row the keyboard is on kept by path (`focused`, a 2 px border in
`border_focus`, the new theme colour). `file-explorer:open` focuses the tree where
it was, `reveal-active-file` puts the ring on the open file; a folder click or a
click on the open file's row focuses the tree, and an `Open` from a row or Enter
hands the keyboard to the main area through `focus_main`, since `request_focus_main`
only moves a parked keyboard. The socket's `focus` method and the MCP tool take
`explorer`, and the state dump's `explorer` carries `focused`. Seen over the control
socket: six Ups from Alpha to a folder, Right opening it and Right again ringing its
first child, Escape back to the editor, Enter opening the next row with the editor
focused, Left at the root doing nothing and F2 opening the rename prompt.

Also on the way: `run-block.sh` killed whatever Obsidian was running when it refused
to start because one was running. It now only kills the one it launched.

### Files header, 2026-10-21

The Files pane's `nav-header`, probed first: `tools/obsidian-probe/explorer-header.mjs`
drove Obsidian over CDP through the five buttons, every sort order, the auto-reveal
toggle with a note opened in a collapsed folder either way, and the Expand all /
Collapse all swap, and the findings are
[[Specification#Observed file explorer header behavior, Obsidian 1.14.4 (installer build 1.13.7)]].
What that settled that a guess would have missed: folders keep their name order under
every sort, the six orders live in the leaf's `sortOrder` in `workspace.json` and never
in `app.json`, the last button's label follows the tree (one folder opened by hand
makes it "Collapse all"), and turning auto-reveal on reveals the open file at once.

Built: `SortOrder` in `explorer.rs` with Obsidian's strings and labels; `FileTree`
keeps its folder tree and re-lists the files of each folder on `set_sort`, by name,
`mtime` or the new `VaultFile::ctime` (the birth time, the mtime where the filesystem
has none); `collapse_all` and `expand_all` lost their `cfg(test)`; the header is a
40 px row of 28 by 24 icon buttons with tooltips, the sort menu hangs under its
button with a check on the order in force, and the auto-reveal button wears the
accent while on. `FileExplorer::follow` replaces the unconditional `reveal` where a
file becomes the open one: the row is highlighted, and only with auto-reveal on are
its folders expanded and the row scrolled to. `set_tree` no longer reveals anything,
so a write elsewhere in the vault no longer moves the list. The two keys are read
from the file-explorer leaf in `workspace.json` at restore and written back in place
at save, in Obsidian's key order (`explorer_leaf_state_is_read_and_written_in_place`).
The header's New note runs `file-explorer:new-file`; New folder opens the existing
prompt at the vault root, where Obsidian's inline rename is still a backlog entry.
The socket's `explorer` state gained `sort_order`, `auto_reveal` and `any_expanded`.

Seen working in the app over the control socket on the probe's own vault: the menu
with its check, the rows in `byModifiedTime` order, the toggle revealing
`Projects/Deep/Inner.md` through two collapsed folders and leaving `Archive/old.md`
alone once off, Collapse all, both creation buttons, and the two keys coming back
from `workspace.json` after a quit. One fix on the way: a menu item's click also
reached the explorer row under it until the menu was `occlude()`d.

### The frame, the type and the icons, 2026-10-20

Three asks in one session: lose the desktop's title bar, make the shell look typeset, and make
sure the panels collapse. The last was already true (`app:toggle-left-sidebar`,
`app:toggle-right-sidebar`, the toggles in the title row), so the work was the first two plus
the one panel thing Obsidian had and Scoria lacked: a draggable sidebar width.

**What Obsidian does was probed first** ([[Specification#Observed shell typography and chrome, Obsidian 1.14.4 (installer build 1.13.7)]]).
Three CDP scripts read the running app's computed styles, bounding boxes, icon class names and
`workspace.json` writes. Two traps cost a run each: `require('obsidian')` is not in the renderer's
scope, and **Obsidian 1.14 opens Settings in a popout window**, so `document.querySelector('.setting-item')`
in the vault window finds nothing — the rows are reached through
`app.setting.activeTab.containerEl`, which is a different document. The "Window frame style"
setting turned out to live in the Interface tab, to default to **Hidden** on Linux, and to write
nothing under `.obsidian` whichever option is chosen, so there is no vault key for Scoria to honour.

**The frame.** The window opens with gpui's client-side decorations and a transparent background,
and `workspace::client_frame` wraps the shell the way gpui's `window_shadow` example does: a 24 px
margin that holds a soft shadow and the resize edges (the pointer gets the right cursor from a
hitbox canvas, a press on the margin calls `start_window_resize`), a one pixel border, and none of
it on an edge that is tiled or maximised, so a snapped window meets the screen without a gap.
The margin was 12 px until 2026-10-21, with a shadow of sigma 12 at 40 % that the margin cut off
while it was still an eighth black, which read as a dark band around the window. Obsidian's
hidden frame measures black at 32 %, sigma 13, pushed 12 px down, in margins of 23 px at the
sides, 15 above and 46 below ([[Specification#Observed shell typography and chrome, Obsidian 1.14.4 (installer build 1.13.7)|the spec records the profile]]);
gpui's client inset is one value for all four sides, so Scoria keeps Obsidian's side margin and a
shorter shadow (sigma 11, 6 px down, the same 32 %) that is as dark at the content's edge and gone
before the margin ends.
Since 2026-10-21 the corners are rounded 10 px, which is what Obsidian's hidden frame measures on
this desktop (`--window-border-radius` is unset in its CSS, so the rounding is the frame's own):
gpui clips children to rectangles, so `WindowCorners` works out which corners meet no tiled edge
and every element that reaches one — the workspace's own root box, the ribbon, a sidebar, the tab
strip, the close button, the status bar, the Settings backdrop — rounds that corner itself, as
Zed's title bar does. The root box is the one that is easy to miss: it paints `theme.bg` over the
whole content, so left square it fills each corner with a notch outside every rounded child, and
the window looks square with a dark fleck in the corner. A canvas
tab paints its own background and still squares a corner it reaches with the ribbon hidden and the
left sidebar collapsed. The
40 px title row is Obsidian's hidden frame: the left sidebar toggle above the ribbon, the dock tab
headers and the tab strip, the right toggle at the right end of whichever header is rightmost, and
three 44 by 40 window buttons overlaying that header's right end (which gets 132 px of padding to
stay clear). Empty parts of the row are `window_handle`s: a press drags the window, a double click
zooms it, a right click opens the compositor's window menu. `--frame native` (or
`SCORIA_FRAME=native`) asks the desktop for its own frame instead, and the Interface tab shows the
choice as Obsidian's "Window frame style" row, inert until a per-user settings store exists.

**The type.** The app bundles Inter's six static faces (OFL, `crates/scoria/assets/fonts`) and
registers them before the window opens, so the shell no longer depends on what the machine has,
and `Theme` defaults both families to it; `appearance.json` fonts still override. The palette is
the one Obsidian computes: #1C1C1C / #282828 / #333333 with #dadada, #b3b3b3 and #666666 text
in the dark theme, #ffffff / #f6f6f6 / #e4e4e4 with #222222, #5c5c5c and #ababab in the light,
the accent `hsl(258, 88%, 66%)`, and hover and active rows a 6.7 percent wash of white or black
rather than a flat colour. Sizes are `theme.rs` constants now — 13 px UI small, 12 px smaller,
15 px medium, 40 px headers, 44 px ribbon, 16 px icons, 300 px sidebars — and headings use the
observed scale (h1 1.618em at 700 down to h6 1em at 600, 1.2 and 1.3 line heights) in the reading
view and in Live Preview alike. The status bar became Obsidian's bottom-right tab rather than a
bar across the window.

**The icons.** Every control that Obsidian draws with a Lucide icon names it in the DOM
(`svg.lucide-search`), so Scoria fetched those drawings from Lucide's own repository (ISC,
`crates/scoria/assets/icons`) and serves them through an `AssetSource`; `assets::icon(name, size,
color)` is the one way to draw one. The ribbon, the dock tabs (icons only, like Obsidian's), the
tab strip's close and new-tab buttons, the view header's arrows and actions, the explorer's folder
chevrons and the window buttons all use them. Where Obsidian uses an icon of its own (the sidebar
toggles, backlinks and outgoing links, the folder triangle) Scoria picks a Lucide neighbour
(`panel-left`, `arrow-down-left`, `arrow-up-right`, `chevron-right`), which the clean-room rule
requires and which reads the same.

**The sidebars.** Each dock is `workspace.json`'s `left.width` / `right.width` wide (300 when the
file has none), and a 3 px handle on its inner edge — a hairline at rest, the accent under the
pointer — drags it between 150 px and what leaves the main area room. The width is written back
only once a drag moved it, so a file's `300` stays the integer Obsidian wrote. `state.docks.*.width`
reports it over the socket, and a drag is driven with `mouse down/move/up` (the MCP tools have no
drag).

Verified on the desktop over the MCP server: the window has no KWin bar, maximise and restore work
from the corner buttons and the shadow goes away while maximised, the right toggle and the window
buttons move onto the tab strip when the right dock collapses, and a 120 px handle drag widened
the left dock. Not done, and filed: the explorer header buttons (#24), the tab list button, the
view header's bookmark and "More options" actions, and a store for the frame style.

### Tabs, the layout file, the ribbon, the Hotkeys tab and the graph panel, 2026-10-20

The five largest entries left in [[UI parity backlog]] after the campaign were builds rather than
fixes, and they went in one after another, each driven over the control socket on a scratch copy of
this vault before it was committed.

**Tabs.** A `Tab` is a path, a mode and its own history. The active tab's fields are the ones the
workspace always had — `current`, `mode`, `history`, `history_ix` — so every route that opens a
note is unchanged, and `tabs[active_tab]` is a snapshot refreshed before anything reads it. That
shape was chosen over accessors because seventy call sites read those fields and none of them
needed to know. The editor still holds one buffer: switching tabs saves and reloads, the way opening
a note does, which is also why a tab switch loses the scroll position the way history navigation
does (the open entry on history covers both). The last close leaves Obsidian's empty "New tab", and
a closed tab remembers its index so `undo-close-pane` puts it back where it was.

**workspace.json.** Reading it is a walk of the leaves under `main`, depth first across groups —
Scoria has one strip, so a split layout is flattened to show it. Writing it back is the decision
the backlog had left open under the vault-is-truth rule; the answer is to write only what the
session changed and only what Scoria models: a restored leaf keeps its id and every key Obsidian
gave it, a new tab gets a sixteen-hex-digit id, `lastOpenFiles` is brought up to date, the dock
`collapsed` keys follow the toggles, and a main area with more than one tab group is left exactly
as it was, because flattening it on disk would lose the user's layout the next time Obsidian
opened the vault. The quit write goes through the merging config writer, so an unchanged layout is
byte-identical. The diff of the scratch vault's file after a session that closed every tab was
one leaf, `active`, and the order of `lastOpenFiles`.

**The ribbon** is five command buttons and Settings; `left-ribbon.hiddenItems` hides by the plugin
id its key starts with, and a disabled core plugin's entry is not drawn. The sidebar toggles were
the real gap: with the ribbon hidden, a collapsed left dock had no way back from the window.

**The Hotkeys tab** turned up a writer bug worth remembering. The merging `write_config` keeps a
key the new value lacks — right for every config file that is a struct, wrong for `hotkeys.json`,
which *is* a map of entries, where dropping a command's entry is what restores its defaults. The
first live run showed the tab on defaults while the file still held the custom chord. The fix is a
second writer, `Vault::replace_config`, that writes the value whole, used for that file alone. The
chord itself is a gpui `Keystroke` turned into Obsidian's spelling: `KeyboardEvent.key`
(`ArrowLeft`, `F5`, ` ` for space, letters upper-cased), modifiers alphabetical, Ctrl as `Mod`,
Super as `Meta`. Rebinding is a clear of every key binding and all of them again from the rebuilt
registry; one false alarm during the run was pressing Escape and the new chord in the same socket
request, before the frame that restores the workspace's handlers after a modal closes had painted.

**The graph panel** replaces the chip row. Its sliders are canvases with their own hitbox, and the
panel occludes, which is what keeps a slider drag from also panning the graph: the graph's canvas
used to accept any mouse-down inside its bounds and now asks its hitbox. `graph.json` is written a
third of a second after a change. A vault without the file gets the twenty keys in Obsidian's
order — the test pins it at the 494 bytes Obsidian's own creation write measured — and a vault
with it gets the changed keys merged in so `0.518713248970312` keeps its digits; whole numbers are
written without a decimal point the way JavaScript prints them, and the last group removed is
written as `[]`, both of which the merge would otherwise have got wrong. Force changes reach the
running layout's `forces` and reheat it; filter and group changes rebuild; display changes repaint.

### The parity campaign, 2026-10-20

[[#Control socket and MCP server, 2026-10-19]] ends with the first thing the socket caught: three
backlog entries that were one bug seen from three panes, settled by asking the running app what the
editor did after a heading jump. This is what happened when that question was asked of the whole
window.

**What the socket made possible.** Every flag under [[#Commands]] arranges a state at startup and
then the app is on its own, so an audit over those flags is an audit of screenshots: you can see
that something looks wrong and you cannot ask why, or what the app thinks it just did. Over the
socket a finding is a transcript — the keystroke, the `state` before, the `state` after — and the
reviewer reads the same transcript the auditor did. Two measuring tricks came out of the run and
are worth keeping, because the state dump exposes no *rendered* text (`Editor::describe` reports
the cursor, selection, scroll and visible lines, never the `DisplayLine`), so colour, weight, pills
and labels are simply not observable from outside. The first is a y-scan: click every second pixel
down the editor and read back which line each point resolves to, which gives every row's exact
height — a 24 px text row, a 56 px collapsed callout, a ~104 px image widget — and so separates a
laid-out widget from a line of text without a screenshot. The second is an x-scan: sweep across one
row and map display columns back to source columns, which shows exactly which bytes are hidden or
substituted, and settles a question like `Note#Heading` versus `Note > Heading` to within a
character width. Both are race-free. The other thing the socket bought is plain parallelism: eight
agents, one subsystem and one app each, at the same time.

**The shape of the audit.** Eight probes ran in parallel — Files, Live Preview, reading view, right
dock and graph, search and the modals, Settings, the source editor, the workspace shell — and every
finding then went to an adversarial reviewer whose main job was the *Obsidian* half. That is where
the previous pass had failed: of its four refutations, all four were Scoria behaving correctly
against an Obsidian behaviour the auditor had remembered rather than observed. The pass confirmed 82
findings over seven subsystems and refuted seven, and two of the refutations
are worth remembering by anyone who drives the app this way, because they were the harness, not the
app: "Tab types a literal tab into the find field" and "Shift+Enter inserts a newline into the
prompt" both come from gpui's `Window::dispatch_keystroke`, whose first line is
`keystroke.with_simulated_ime()` — it fabricates a `key_char` for `tab`, `enter` and `space`
whenever control, alt and platform are absent, and *shift is not excluded*. No user can reproduce
either. A socket-driven claim about a key needs that check before it is filed.

**The accident: there were two audits.** That first pass did not finish in one sitting — it hit a
session limit partway and was resumed. The resumed probe agents did not replay from cache; they
re-ran, and what came back was a genuinely independent second audit of the same window, worded
differently and reaching 92 findings where the first reached 82. Nobody noticed at the time. The
fix campaign took the first pass plus the second pass's Live Preview file — which is the only Live
Preview file either run produced — and worked from those 95, while the second pass's other 79
findings sat unread. That is a process error, and the arithmetic it produced is what gave it away:
the counts in the notes did not add up.

It was also the luckiest thing that happened. Two blind audits of one window, graded against each
other, say more than either alone. Triaging the second pass's 79 against the *finished* binary
gave a result that is worth more than a re-read of the first pass's list: 27 were already fixed, 52
still reproduced, and the triage's evidence is against the current code rather than the code as it
was, so where the two passes overlap its line numbers and its repros are the ones to act on. It
corrected the first pass in both directions — it narrowed the properties-in-reading-view finding to
one third of its filed scope, settled the `0` chip question against the backlog's own prediction,
showed that the published fix sketch for the empty-rename error pointed at the wrong file, and
caught a fix the first verification pass had scored as complete when only one of its two routes was
closed. And it found, by a route neither audit had used, the worst bug in the campaign. Two
independent passes is not a cost to apologise for; the thing to fix is that only one of them was
read.

Seven waves of fixes followed, each wave a set of agents partitioned by file ownership, with
`cargo fmt --all`, `cargo check`, `cargo clippy --workspace --all-targets` and
`cargo test --workspace` as the gate between waves. Two fleets of verification agents then drove
the rebuilt release binary: the first found 35 fixes confirmed, 12 partly done, one not done and 11
regressions, and the second re-drove the repairs and swept the window unscripted.

**What the fixes found that code reading had not.** The Writer gate turned out to be the sharpest
tool in the campaign, because `drive_session` now runs every new editing command over all 1000
corpus notes and over the real vault. It caught two byte hazards nobody had predicted: the first
`swap_lines` happily swapped the last content line with the phantom empty line a file's trailing
newline creates, which would have stripped that newline from every file it touched, and
`delete_paragraph` can empty a note to zero bytes — correct behaviour, but the harness's "the
session wrote something" guard had to be made honest about it. Auto-pairing produced a second one
only a test could see: wrapping two *touching* selections wrote `(alpha()beta)`, because
`apply_edits` sorts back to front and an opener and a closer landing at the same offset are
order-sensitive; writing the wrap as one edit over the whole selection removed the whole class.
The frontmatter-link fix was reproduced as a unit test before it was written, and the test showed a
self-contradiction inside one cache — `resolved_links("Source.md")` counted the property link while
`backlinks("Target.md")` was empty. And the setext fix proved a negative: dumping what
`highlight_lines` actually emits showed the clipped heading span covering the whole of *both* rows
(`0..2` over `==` and `0..2` over `==`), so a pure function of one line's text and spans cannot tell
a title row from an underline row, whatever heuristic it uses. That is what moved the fix into the
parser, where `BlockKind::Heading` has carried a `setext` flag all along and `collect_blocks` was
throwing it away.

**The three things only an unscripted pass could have found.** The second verification fleet was
told to drive the rebuilt binary the way a person would rather than to re-run the repros, and that
is where the campaign's own damage surfaced. Two of the three were regressions this campaign
introduced, and both compiled, passed clippy and passed every test.

The first is focus after a delete. The fix for "typing into a deleted note is silently discarded"
parks the keyboard on the workspace handle when the main area goes empty — correct — and nothing
ever hands it back, because `open_file` never called the new `focus_main`. So: delete the open
note, then open any other note by any route — the switcher, an explorer row, history — and the
editor paints the note while `focus` is still `{workspace, ["Workspace"]}`, `type` answers
`{"target":"none"}` and the arrow keys answer `handled: false`. Every note opened for the rest of
the session is keyboard-dead until the user happens to click inside the editor. No test could have
caught it: focus lives in a painted frame's dispatch tree, and `crates/scoria` has no gpui window
harness.

The second is an empty list property. The property-pill work routes a click on a list-valued row's
value cell to `PropertyAction::EditItem { index: items.len() }` — the empty input Obsidian keeps
after the pills. For `aliases: []` the pill strip has no children, so the flex container has zero
height, so gpui gives it no hitbox, so the handler never runs and the click falls through to the
editor behind. The visible result is worse than a dead cell: the next keystrokes go to the editor
caret, and the sweep that found it left `Zed, Alpha` on its own line *inside* the YAML fences —
corrupted frontmatter from two clicks and a word. The cause is layout, not the action, and the fix
is `Row::is_blank()` drawing the same faint placeholder an absent value draws, so the row has a
height and therefore a hitbox.

The third was not ours, and it is the widest: clicking any dock row — an explorer row, a search
result, an outline row, a backlink — blurs the editor. The root div's `track_focus` focuses the
workspace handle on any mouse-down outside a focusable child, and none of those row handlers asked
for the keyboard back, so the note opens and then neither typing nor the arrow keys do anything
until the user clicks inside the text. It had been true all along; nobody had written a repro for
"open a note the way a person opens a note, then try to type". All three are fixed, the first two
in wave 7 through one rule — when what the main area shows changes, the keyboard goes to whatever
that area paints, requested by the handlers that have no `&mut Window` and honoured at the top of
the next `render`.

The honest reading of that is that parallel agents editing one tree produce regressions, and the
gates did not catch them because a regression of this kind compiles and passes. The live sweep did.
Budget for it: a wave of fixes is not finished when the gate is green, it is finished when somebody
has driven the thing.

**Wave 8: the bug nobody was looking for.** The triage agents were asked, among other things, to
try the app with text that is not ASCII. One of them wrote a note holding 45 letters, a non-breaking
space, and then the search term — and the window disappeared. The log:

```
thread '<unnamed>' panicked at crates/scoria/src/search.rs:552:31:
start byte index 46 is not a char boundary; it is inside '\u{a0}' (bytes 45..47)
thread 'main' panicked at async-task-4.7.1/src/task.rs:452:45: Task polled after completion
```

The snippet windowing walked back to the whitespace before the hit with
`body[start..first].find(char::is_whitespace)` and then `start += sp + 1`, which is correct only
while whitespace is one byte; U+00A0, U+2009 and U+3000 are not, and the slice two lines later cut
inside the character. Reproduced again with the ideographic space. Note where the panic ended up:
it was raised on the background `run_search` task and still took the main thread down with it, so
*any* panic in search is fatal to the process and to whatever the user had not saved.

The second thing is the same shape without the crash, filed by the second audit pass — the one the
campaign never read — and confirmed live by the same triage. Backspace and the arrow
keys stepped by `char`, so one Backspace turned `é` into a bare `e`, split 🇩🇪 into a lone regional
indicator, or left a dangling zero-width joiner at the end of a family emoji — and two seconds later
the autosave wrote that into the vault. That is the only silent corruption either audit turned up,
and the ground rule it breaks is the first one in the repo.

Both are now fixed. The windowing moved out of the gpui crate into a pure
`crates/scoria-search/src/snippet.rs` whose `floor`/`ceil` helpers snap every window edge — and
every hit range, so a stale range widens instead of slicing — to a character boundary, with the
live panic written as a unit test *before* the fix and a second test sliding a lead-in of emoji,
CJK, a combining accent and an NBSP past the window edge one byte at a time. The agent then went
looking for siblings of the class and found one in `fuzzy.rs`, where `simple_search` mapped
lowercased byte offsets back to the candidate by counting characters; it now carries a per-byte
source map, and `İstanbul` is its test. `scoria-text` steps by grapheme cluster for Backspace,
forward Delete, Left/Right, the shifted variants and word motion, and the auto-pair rule only
treats a single-character cluster as half of a pair. Wave 8 also closed the second route into the
typeable empty state: deleting the open note was hardened in wave 1, but `Editor::new` still seeded
the name `"untitled"`, which is exactly the thing `main_view` tests to decide whether a buffer has
a file behind it — so every launch that opened no markdown, an empty vault or a vault holding only
a canvas, handed the user a live editor over nothing and discarded what they typed into it.

**The second lesson.** The two deepest defects in the whole campaign — a process-killing panic and
a silent corruption that reached the vault — were found by typing unusual text into the running
app. Not by reading code: both sites read perfectly well, and one of them had been read by an
auditor who filed four other findings in the same file. Not by a scripted repro either, because a
repro is written from a hypothesis and nobody hypothesised a non-breaking space. They came from an
agent with a licence to try odd input against a live binary. A vault of real prose is full of
pasted NBSPs, CJK punctuation, accented names, flags and family emoji, and every one of them is an
input the test corpus does not contain. The class to grep for is narrow and worth grepping for
again: an offset into user text computed by arithmetic — `+ 1`, `len()`, `chars().count()` — rather
than taken from `char_indices`, a regex engine or a grapheme cursor.

**The lesson worth keeping.** Partitioning by file ownership is what let eight agents edit one tree
at once, and it worked — the waves landed with no merge conflicts and the gate was green between
each. What it cost is every item that needed two owners. The list property is the worked example.
Wave 4a built the whole per-item model in `properties.rs`, with tests proving a comma survives the
round trip; wave 4b built the renderer in `reading/view.rs` that draws an open field in its pill's
place. Both landed, both were correct, and the user-visible behaviour did not change at all,
because the only route from a click to an open field runs through `Editor::property_action`, whose
`match` over `PropertyAction` is exhaustive — adding the variant the pills needed would have left
`editor.rs` not compiling for every other agent in the wave. Three waves of careful handoff notes
later, the item was fixed in one wave by one agent holding `editor.rs`, `reading/view.rs` and
`properties.rs` together. The same shape explains the callout chevron (fold state has to live on
`Editor`, the chevron is drawn in `reading/view.rs`), the modal focus theft (two `.occlude()` calls
in `workspace.rs`, useless without the hitbox the editor agent had already added), and the
frontmatter links (the cache half shipped a wave before the pane that reads it). The rule to carry
forward: scope a group by the *change*, not by the file, and when a change needs two files, give
one agent both — a handoff note across a wave boundary costs more than the conflict it avoids.

**Where it ended.** 501 tests pass, clippy is clean across the workspace, and the Writer gate over
the real gate vault still round-trips 14/14 byte-identical, which is the number that matters:
nothing in a campaign's worth of UI work moved a byte in a vault, and the one path that *was*
moving bytes it should not — the grapheme split — is closed. Of the 95 findings the waves worked
from, 54 are fixed. Of the second pass's other 79, 27 were already fixed by that work and two more
by wave 8, leaving 50 that still reproduce — most of them the same large gaps the first pass had
filed, a dozen of them sharper than the first pass had them, and twenty that nobody had filed at
all. All of it, with the probes the declined items are waiting on, is in [[UI parity backlog]].

### Control socket and MCP server, 2026-10-19

The flag list under [[#Commands]] kept growing, and every flag on it does the
same kind of thing: it arranges a state at startup and then the app is on its
own. `--type` can open the autocompletion popup for a screenshot, but it cannot
ask whether the popup opened, which row is selected, or what the status bar said
afterwards. [[#The probe batch, 2026-10-18]] recorded why the obvious escape is
shut: there is no `xdotool` on this machine and a synthetic event carries no
focus, so input has to be driven from inside the process — which is what
`--stress`, `--type` and `--accept` already were, self-driven input one scenario
at a time, compiled in. A socket keeps the self-driven input and moves the loop
outside the binary, so whatever drives can read the answer and decide what to
do next.

It is the Scoria-side counterpart to `tools/obsidian-probe/`. That harness
drives a real Obsidian over CDP to learn what Obsidian does
([[#Driving Obsidian over CDP, 2026-10-18]]); this one drives Scoria to check
what Scoria does against it. Two apps, the same shape of harness, and neither
belongs in CI.

Protocol 2 added three things an audit of the Settings modal and the window
frame needed: `state.modal` carries the open Settings tab's **rows** (every
row's name, description, control kind and value, and the tag saying how far
Scoria gets with it; the Hotkeys tab reports commands instead, with their ids
and bound chords), `state.window` and `window` both carry the window
**title**, and `state` carries `status_bar`, the right half of the status bar
as it is on screen.

**The protocol.** `--control <path>` binds a Unix domain socket (on Windows too, see
[[#The control socket on Windows, 2026-10-22]]) and speaks
newline-delimited JSON over it: one request per line, one response line per
request, in order.

```
--> {"id":1,"method":"state","params":{"text":false}}
<-- {"id":1,"result":{...}}
<-- {"id":2,"error":"unknown method: frobnicate"}
```

Positions are window-local logical pixels. Byte offsets are zero-based into the
note's UTF-8 bytes, like Obsidian's `Pos`, and line and column are zero-based
too. Every failure — unknown method, a parameter of the wrong type, no vault
open, a path outside the vault — comes back as a plain string in `error`.
Nothing that crosses the socket may panic.

| method | params | result |
| --- | --- | --- |
| `ping` | – | `{"ok","protocol","version"}` |
| `protocol` | – | the method table as JSON |
| `wait_loaded` | `timeout_ms?` | `{"loaded","timed_out"}` |
| `wait_idle` | `frames?`, `timeout_ms?` | `{"frames","parsing","timed_out"}` |
| `state` | `text?`, `rows?` | the state dump |
| `open` | `name` (`Note#Heading`, `Note#^id`), `mode?` | `{"current"}` |
| `open_path` | `path`, `mode?` | `{"current"}` |
| `set_mode` | `mode`: reading, live, source, graph | `{"mode"}` |
| `uri` | `uri`: an `obsidian://` or `scoria://` URI | `{"status"}` — refused when it names another vault |
| `command` | `id` | `{"status"}` — the status bar after it ran |
| `keys` | `keys`: gpui keystrokes, `["ctrl-shift-f","enter"]` | `{"handled","pending"}` |
| `type` | `text` | `{"target"}`: editor, input or none |
| `click` | `x`, `y`, `button?`, `count?`, `mods?` | `{"ok"}` |
| `mouse` | `action`: down, up, move; `x`, `y`, `button?`, `mods?` — a `move` naming a `button` is a drag in progress | `{"ok"}` |
| `scroll` | `x`, `y`, `dx`, `dy`, `unit?`: pixels, lines | `{"ok"}` |
| `set_selection` | `start`, `end?` (byte offsets) | `{"cursor"}` |
| `scroll_to` | `line` | `{"ok"}` |
| `focus` | `set?`: workspace, editor, reading, graph | `{"name","context_stack"}` |
| `window` | `activate?`, `width?`, `height?` | `{"width","height","scale","active","title"}` |
| `a11y_tree` | `raw?`, `window?` | `{"active","frame","tree","focus","outline"}`: the accessibility tree the window last built, nested, with the node the platform is told has the focus; `tree` is null until assistive technology listens (added 2026-12-24, [[#Accessibility, the focus and the trees, 2026-12-24]]) |
| `read_file` | `path` | `{"text","bytes"}` |
| `write_file` | `path`, `text` | `{"bytes"}` |
| `list_files` | `folder?` | path, kind and size per file |
| `list_commands` | – | id, name, hotkeys and whether it is runnable |
| `notice_clear` | – | `{"ok"}`; a notice about edits that cannot be saved stays |
| `notice_action` | `action`: copy, disk, undo; `path?` | `{"ok","copy"}`: presses that button of the newest notice that has it, or of the one about `path`; `copy` is the copy's path or null (added 2026-12-25) |
| `panic` | – | no reply: panics on the main thread inside the window's update, to test what a crash leaves on disk (added 2026-12-25) |
| `quit` | – | `{"ok"}`, written before the app exits; an error, and no quit, when unsaved edits could be written nowhere, until asked again |

A run that opens a vault binds a second socket of its own, named after the
vault, so that the next `scoria` on it can hand its arguments over rather
than open a window — see [[#The command line, 2026-11-02]]. That socket
answers eight of the methods above and refuses the rest by name: `ping`,
`protocol`, `wait_loaded`, `open`, `open_path`, `set_mode`, `uri` and
`window`, which is what a launcher needs and nothing that presses a key,
reads the window back or writes a file. Its path is predictable, where
`--control`'s is the caller's own choice.

**The state dump.** `state` answers one object in which every key is always
present and absence is `null`, so a driver can index into it without guarding
each step. `vault` is the root, name and load state; `file` the open path, mode,
dirty flag and tab history; `tabs` the strip — each tab's path, mode and
title, and which is active; `docks` the explorer's rows and the search pane's
query, counts and results on the left, backlinks, outgoing links, tags, all
properties and the outline on the right; `modal` which of the switcher, palette, Settings, prompt or
chooser is up and its query, selection and row labels; `editor` the cursor,
selection, scroll, visible line range, line count, find panel and suggest
popup, and `widgets`, each Live Preview widget the last frame painted (its
`lines` as a half-open range, its box in window pixels, and whether it keeps
its clicks), which is where a `click` at a widget aims; then `reading`, `graph`, `status`, `focus` and `window`. The note's text
is there only when `params.text` is true, and list-valued keys are cut to
`params.rows` entries with a sibling `*_total` saying how many there were.

**What the MCP server adds.** `scoria-mcp` is the thing a user registers in
`.mcp.json`: a Model Context Protocol server over stdio, JSON-RPC 2.0, with no
dependencies beyond `scoria-control`, `serde` and `serde_json`. Stdout carries
the protocol, so everything it logs goes to stderr. Three things it does that
the socket cannot: it launches and reaps the app itself, so `scoria_launch`
spawns the binary with `--control`, waits for the socket to appear and then
blocks on `wait_loaded`; it takes screenshots, through `spectacle` into base64
image content; and it builds its tool input schemas from
`scoria_control::METHODS` and `params_schema` instead of hand-writing them, so
a method's parameters and its tool's parameters are the same list by
construction and renaming one cannot leave a model calling the old name. The
*table* of tools is still written by hand, though, and that is a trap worth
knowing: a method added above does **not** become a tool on its own, and a
method nobody lists is a method no model can reach. `mouse` sat unexposed that
way long enough for [[UI parity backlog#Blocked by the harness, not by the code]]
to record drag-select as unverifiable, when what was missing was the entry. After any tool that changes state it
calls `wait_idle` before returning, so the next `scoria_state` or screenshot is
current rather than one frame behind. A tool that fails is `isError: true`
content, not a JSON-RPC error — only an unknown method or malformed parameters
are those.

**Six pitfalls, in the order they are likely to bite.**

- **Focus decides where keys go.** `type` routes text to whatever is focused
  and reports which of the editor, a text input or nothing received it; `focus`
  names the focused handle and returns the key context stack. Read one of them
  before typing, not after wondering where the text went.
- **A modal captures keys.** While `modal.kind` is anything but `none`, the
  switcher, palette, prompt, chooser or Settings has the keyboard, and keys
  meant for the editor go there instead. `state.modal` carries its query,
  selection and rows, which is also how a driver tells a modal apart from a
  slow frame.
- **Autosave's two-second delay makes `read_file` stale.** Edits save on their
  own two seconds after the first unsaved keystroke, so a `read_file` straight after a
  `type` reads the bytes from before the edit. Either wait the delay out or run
  the save command — `list_commands` has its id — before reading.
- **`wait_idle` can time out with nothing wrong.** KWin stops delivering frame
  callbacks when the monitors sleep, so a wait for the next frames never
  completes; it answers `timed_out: true` rather than hanging, and the fix is
  at the desk, not in the code. Wake the display before a run that needs
  repaints.
- **Wayland reports no window origin.** `Window::bounds().origin` is always
  zero there, so `window` answers size, scale and active state and no position,
  and the screenshot grabs the *active* window (`spectacle -a`) rather than a
  rectangle on the screen. The window sets its `app_id` to `scoria` for that
  reason: KWin honours the xdg-activation token `activate_window()` asks for
  only from a window it can identify, and without it a screenshot can catch
  whatever had focus before.
- **The clipboard moves only while the window has focus.** A socket-driven
  click *does* write it -- a click on a code-block flair or the reading view's
  copy button left `wl-paste` holding the block's body -- but a Wayland client
  cannot set a selection without focus and a real input serial, so the same
  click aimed the same way while another application held focus changed
  nothing at all. `window` with `activate` first, then assert by reading
  `wl-paste`; the copy button's check reverts at 1000 ms, which is shorter
  than a screenshot round trip, so a screenshot is the wrong instrument for
  it. [[UI parity backlog#Blocked by the harness, not by the code]] records
  what this unblocks.

**The first thing it caught.** Eight readers went over the window looking for
places where Scoria and Obsidian disagree, and the list is in
[[UI parity backlog]]; what the socket added was a way to settle one of them
without squinting at a screenshot. Three of those findings were the same bug
seen from three panes: following `[[Note#Heading]]`, clicking an outline row,
a backlink or a search hit only scrolled the reading view. Asking the running
app, in Live Preview, what the editor did after a heading jump:

```
live    scroll   0 ->   0  cursor   0 ->   0  visible [0, 33]
```

Nothing. The jump went to a view that was not on screen, and Live Preview is
the default mode, so the whole of that navigation did nothing a user could
see. `Workspace::reveal_offset` now moves both views and `Editor::reveal_offset`
puts the cursor on the target, revealing it on the next paint through the
editor's own `pending_reveal` (there is no window at hand on that path, so the
scroll cannot be computed where the click is handled). The same question
afterwards:

```
live    scroll   0 ->  89  cursor   0 -> 123  visible [89, 123]
```

Obsidian also flashes the target line, which is still missing.

### Canvas writer, 2026-10-19

[[#What opening the vault in Obsidian changed, 2026-10-18]] left
`Canvas::to_json` as a known byte loss waiting for phase 4 to connect it,
with three open questions. Rather than fix it to the one observed file, the
questions went to the CDP harness first: `tools/obsidian-probe/canvas.mjs`
writes scratch canvases with every node and edge type, every optional key in
a scrambled order and unknown keys at every level, then opens, closes,
drags, moves and creates in a real Obsidian and reads the bytes back. Four
runs, a few minutes each. The answers are in
[[Specification#Observed canvas write behavior, Obsidian 1.14.4 (installer build 1.13.7)]];
what follows is what they changed in the design.

**The key order is not a table, it is an algorithm.** The first file
suggested a fixed order with `text` before the geometry. The scrambled
fixture showed the truth: Obsidian's `getData` starts from the object it
read, with the keys the model owns deleted, and assigns the model's keys
onto it — JavaScript keeps an existing key's position and appends a new
one. So `text`, `type`, `file`, `url`, `backgroundStyle` and any plugin key
stay where the file had them, and `x, y, width, height, color` always land
after them. That is why the gate vault's `id, x, y, ..., type, text` became
`id, type, text, x, y, ...`, and why a node Obsidian creates (no file order)
is written `id, x, y, width, height, type, text` — an order that is *not* a
fixed point of its own reader. `Node`, `Edge` and `Canvas` now carry the
file's key order and write through that algorithm; a node made in Scoria
carries none and comes out as an app-made one.

**Two mistakes the fixtures caught.** The first draft sorted groups first
on every write, because the loaded fixtures came back that way. The nodes
created through the API did not: Obsidian partitions on *load* and appends
afterwards, so the partition moved into the reader. The second draft
asserted that every Obsidian-written fixture round-trips byte-identical,
and two did not — the app-made ones, for the reason above. Both are now
tests that say the opposite of what the draft assumed.

**The formatter rule is `typeof`.** A container stays on one line unless
one of its values is `null`, an object or an array — JavaScript's
`typeof v === 'object'`, null included, which took a fourth run with
`[true,false]` against `[null]` to separate from "has a nested container".
Numbers follow `JSON.stringify` (`1e3` → `1000`, `-0` → `0`), so `Node`'s
geometry is `f64` now; a canvas with `"x":0.5` parsed in Obsidian and
would have been refused by the old `i64`.

**Closing is a write.** Opening a canvas writes nothing; closing it
rewrites the file through the formatter even when nothing was edited,
keeping the file's own key order. For the gate run that means a canvas
Obsidian merely looked at will show in the diff — reformatted, not
reordered — and Scoria, which writes nothing on close, will not do the
same. That asymmetry is recorded rather than copied.

**Checked against the real vault.** The harness has a new property: every
`.canvas` in Obsidian's layout is written back byte-identical. The gate
vault's `Mindmap.canvas`, the 4731-byte file Obsidian wrote
on 2026-10-18, passes; `Mindmap.canvas` is reported as authored
elsewhere, since Obsidian itself will rewrite it whole the first time it is
saved there. Nothing in the app calls the writer yet; when phase 4 does,
the bytes are settled.

### Porting two checklist blocks to CDP, 2026-10-19

The first two blocks of [[Interaction probes]] — the search pane and
properties in the reading view — were ported from hand steps to scripts
under `tools/obsidian-probe/` and run against Obsidian 1.14.4 (installer
build 1.13.7) in fresh scratch vaults. Each script runs in three phases:
`fixtures` with Obsidian down (the notes are written with `fs`, mtimes set
with `utimes`), `run` with it up, and `after-restart` if `run` ended by
quitting it — which is how "does the sort survive a restart" and "does the
fold survive a restart" are answered with a real relaunch. `run-block.sh`
owns the lifecycle: fresh vault, fresh id, `obsidian.json` swapped in and
restored byte-identical. Search took 31 steps and properties 15, no
failures, and the observations are in [[Specification]] under the two
sections' 2026-10-19 paragraphs.

**Three traps in the runner, each found the hard way.**

- The anchored kill pattern from the plugin days,
  `^/nix/store/[^ ]*electron /nix/store/[^ ]*obsidian`, never matches an
  Obsidian launched with `--remote-debugging-port`: the flag sits between the
  binary and the asar. So the kill was a no-op, the survivor's single-instance
  lock swallowed the next launch, and the properties script drove the
  **search** vault for thirteen steps while believing otherwise. The script
  had even recorded `vault: "vault-search"` in its first step and carried on.
  The runner now waits for both the process and the CDP endpoint to be gone,
  and `launch` refuses to proceed unless `app.vault.adapter.basePath` is the
  vault it asked for.
- A vault id in `obsidian.json` must be sixteen hex characters. A malformed
  one is silently ignored and no vault window opens.
- Reusing an id across folders inherits that id's IndexedDB cache: a search
  on a brand-new vault returned the previous vault's files until the re-index
  caught up. Fresh id per scratch vault, and no trust dialog is involved when
  no plugin is enabled — CDP needs none.

**The copy-results detour.** "Copy search results" lives in the result-count
menu, and a real click on it left the clipboard untouched for two seconds,
with no notice. Calling the handler directly threw on `preventDefault`;
reading its source gave `function(e){e.preventDefault(),new
x2(this.app,this.dom).open()}` — it opens a **modal**, and three scripts had
watched the clipboard and the menus without once looking for one. The modal
has a Show path toggle, Link style (None, Wikilink, Markdown link) and List
prefix (None, Dash, Asterisk, Numbered) dropdowns, a preview textarea and a
`Copy results` button; a fourth script enumerated all twenty-four
combinations and pressed the button, and the clipboard matched the preview
byte for byte. The lesson is general: after a click, also ask the DOM whether
a `.modal-container` appeared.

**A second kind of mistake, caught by reading the output.** The first
twenty-four-variant run looked complete and was wrong: it set the *first*
`<select>` for every setting, so the List prefix rows measured the Link style
control being handed values it did not have. The rows did not change, which
read as "List prefix does nothing" until the script was reread. A probe that
reports its own input back is the failure mode the verifier stage exists for;
here it was caught before that stage by noticing the rows were identical.

### Driving Obsidian over CDP, 2026-10-18

[[#The probe batch, 2026-10-18]] concluded that interaction could not be
probed on this machine, because a synthetic DOM event carries no focus and
there is no `xdotool`. That conclusion was wrong, and the correction matters
more than the batch did.

**Obsidian is Electron, so it speaks the Chrome DevTools Protocol.** Launch
it as `obsidian --remote-debugging-port=9222` and `http://127.0.0.1:9222/json`
lists the page target. CDP's `Input.dispatchKeyEvent` and
`Input.dispatchMouseEvent` are injected by the *browser*, not by JavaScript,
so they carry focus and run the same input path a person's keyboard does —
exactly what `el.dispatchEvent` cannot do. Node 24 has a built-in
`WebSocket`, so the client needs no dependencies at all; the throwaway
plugin is not needed either, since `Runtime.evaluate` reaches `app`.

The endpoint also settles the version question the batch left open: the
target title reads **Obsidian 1.14.4** while the user agent reads
`obsidian/1.13.7 Chrome/150.0.7871.47 Electron/43.1.0`. App 1.14.4 on
installer 1.13.7.

The first run typed thirteen characters and answered the whole auto-pair
item — the one [[Interaction probes]] ranked first and estimated at fifty
minutes of hand work — in about a minute, including the question the batch
had flagged as confounded: **skip-over is provenance-tracked** (Obsidian
skips only a closer it inserted; a planted `)` is pushed along) while
**backspace-deletes-both is positional** (it fires on any empty pair).
Both are now in [[Specification#Observed auto-pair behavior, Obsidian 1.14.4]].

**What this means for the rest of [[Interaction probes]].** Nearly every
block in it is CDP-automatable: real clicks on the search sort dropdown,
real typing into a property field, real mouse drags in the file explorer,
a real anchor click, a scripted quit-and-relaunch for the cold-load case.
What stays human is aesthetic judgement — how `<sup>` looks, whether a
hover affordance feels right — which is a small residue, not eight hours.

**It does not belong in CI, and the reason is not the plumbing.** These
runs assert *Obsidian's* behavior, not Scoria's: a red build would mean
Obsidian changed or the app flaked, which is not a reason to block a merge,
and Obsidian is proprietary, needs a display, and would have to be pinned
and installed on a self-hosted runner. The division that works is the one
this repo already uses for autocompletion in
`scoria-suggest/tests/obsidian_rows.rs`:

- **CI, every push:** Scoria asserted against the *recorded* observation
  tables. Pure Rust, deterministic, no Obsidian. A failure here is a real
  Scoria regression.
- **On demand, when the Obsidian pin moves:** the CDP harness re-derives
  those tables from the live app and the diff is read by a person. A change
  here is news about Obsidian, and it is the moment to update the tables
  and the spec together.
- **By hand, rarely:** the aesthetic residue.

### The probe batch, 2026-10-18

Eleven of the thirteen small-backlog items were blocked on the same thing:
the project implements from observed Obsidian behavior, and nobody had
observed it. So they were probed in one batch rather than one at a time.

**Method.** A throwaway plugin in a disposable scratch vault under the
already-trusted id `5c0r1ac0rpu50001`, eleven independent scenarios run in
sequence from `onLayoutReady`, each in its own `try`/`catch` behind a 25 s
`Promise.race`, with the result file rewritten after every scenario so a
later hang could not cost the earlier answers. A local HTTP server on
127.0.0.1:8731 served images and logged request headers. `obsidian.json` was
backed up, pointed at the scratch vault, and restored byte-identical after
each of the four launches. The gate vault was untouched: the gate vault's mtimes all
predate the run and it still matches `snapshot-2026-10-18` exactly.

Three traps, all new:

- **Obsidian's CSP blocks the plugin's own `fetch`.** The run's
  `fetch('http://127.0.0.1:8731/log')` failed with `TypeError: Failed to
  fetch` even though the renderer had just loaded twenty images from that
  same origin. Read a probe server's log from the shell, not from the plugin.
- **A dispatched click on a raw `<a>` navigates the frame.** The HTML
  scenario would have taken the whole app down mid-batch; it needs a
  bubble-phase listener that records `defaultPrevented` as Obsidian left it
  and then cancels the default itself.
- **One hung step loses the whole scenario.** `html-render` burned both a
  25 s and a 90 s budget inside a single step. Bounding every *step*, not
  just the scenario, recovered eleven of its thirteen steps.

**Version.** `apiVersion` reports **1.14.4** while the installer build and
the HTTP user agent both say **1.13.7** (`obsidian/1.13.7 Chrome/150`). The
new sections are labelled 1.14.4 with the installer build named, since the
running code is what was observed.

**Outcome.** Ten new `## Observed ...` sections in [[Specification]], every
one ending in an `**Unprobed:**` paragraph. Each section was written from a
first pass that an adversarial reader then checked claim by claim against the
raw JSON; the checks killed real errors, among them a graph.json claim about
zoom that its own timestamps contradicted, and an attachment-name claim about
percent-encoding that the run never exercised.

**No item came back ready to build.** The limitation is structural and worth
recording: there is no input automation on this machine, and a synthetic
event does not carry focus. Anything that needs a real keystroke or a real
drag — typing into a property field, opening the search sort dropdown, F2
with the explorer focused, a drag with timing — returned nothing. The probe
settled formats, storage, DOM shapes and command ids; it could not settle
interaction. Those remainders are listed per feature in [[Specification]],
and closing them wants a person at the keyboard, not a bigger plugin.

**One result reversed a planned change.** See
[[#The checkbox the padding hid, 2026-10-18]]: clicking a task with a custom
status writes `[ ]` in Obsidian too, so Scoria already matches and
`editor.rs` stays as it is.

### The checkbox the padding hid, 2026-10-18

Planning the reading view's checkbox toggle turned up a defect in the one that
already ships. Live Preview's checkbox came from `highlight.rs`, which placed
the brackets by arithmetic:

```rust
let start = item.marker.end + 1;
```

The block parser is looser than that. `- [x]` may carry **1 to 4 spaces or a
tab** between the marker and the brackets (`block.rs`, `spaces_after_marker` in
`1..5`), so `marker.end + 1` is right for one space, right for a tab by
coincidence, and wrong for every other padding. A `starts_with('[')` guard
caught the miss and dropped the span, so nothing corrupt was ever written —
the checkbox simply **was not there**: `-  [x] a` parsed as a task, rendered
without a box, and ignored the click. Confirmed before the fix across the five
paddings; only one space and a tab produced a span.

The repair is the ground rule applied literally. `ListItem` now carries
`task_span` alongside `task`, recorded in the one place that already knows
where the brackets are — the detection site in `block.rs`, where `self.offset`
is absolute and container markers are consumed, so a task inside a blockquote
or callout spans correctly for free. `highlight.rs` reads that span instead of
recomputing it, and the arithmetic is gone. One parser, one answer.

Two tests pin it: every padding the parser accepts yields exactly one span
that starts and ends on a bracket, and the shapes it rejects (`- [ ]` at end
of line, `- [ ]no space`, five spaces) yield none. Both ratchets are unmoved —
1007/1009 corpus notes and all 652 CommonMark examples — because `render_html`
never read the old derivation.

One thing that looked like a second defect is not one. Clicking a task writes
`[ ]` whenever the status byte is not a space, so `[X]`, `[?]`, `[-]` and
`[>]` all collapse to empty, and the corpus has all four
(`tests/corpus/vault/edge/Blocks.md`) while [[Specification]] commits to "task
items with any single character". That looked like data loss — but the probe
run the same day shows **Obsidian does exactly the same thing**, so
`editor.rs` is right and stays as it is. See
[[#The probe batch, 2026-10-18]].

### What opening the vault in Obsidian changed, 2026-10-18

The vault was opened in Obsidian once, to start the mixed-use half. Sixteen of
the seventeen files came back byte-identical. The one that moved is worth the
whole exercise.

**The four `.obsidian` files were all rewritten and all byte-identical.**
Every one carries a fresh mtime from the moment Obsidian opened the vault, and
every hash matches. So Obsidian rewrites its config set on open and reproduces
it exactly — which is the behavior `Vault::write_config` was built to match,
now confirmed from the other side.

**`Mindmap.canvas` changed.** The pre-open bytes were recovered
from Obsidian's own file-recovery store
(`~/.config/obsidian/IndexedDB/app_obsidian.md_0.indexeddb.leveldb`, the
canvas text sitting in the log in the clear) and they hash to the baseline
exactly, so the diff is a real one and not a guess. It has two separable
halves:

- **Geometry.** Six nodes have different `x`, `y` or `height`. That is content,
  not formatting, and it is a canvas that was open in front of a person.
- **Format, for the whole file.** 6215 bytes became 4731. The old file was
  2-space pretty-printed with every field on its own line and the key order
  `id, x, y, width, height, type, text, color`. Obsidian wrote back **one node
  per line**, tab-indented, `"nodes":[` with no space after the colon, and the
  key order `id, type, text, x, y, width, height, color`. Neither file ends in
  a newline.

So a canvas written by anything but Obsidian is rewritten whole the first time
Obsidian saves it — the same shape as a table command rewriting its whole
table, one level up. Worth knowing before phase 4 writes one.

**And Scoria could not reproduce that file today.** `Canvas::to_json` uses
serde_json's pretty formatter with a tab, which puts every field on its own
line, and `Node`'s field order puts `text` after `color`. Fed the canvas
Obsidian had just written, it returns 6011 bytes for 4731 in — every line
different. Nothing is broken by it yet, because nothing in Scoria writes a
canvas: `to_json` has no caller outside its own test, and that test only
asserts the output starts `{\n\t"nodes"` and re-parses equal, which a
semantically faithful but byte-different file passes. It is a byte loss
waiting for phase 4 to connect it, and the fix is known: Obsidian's key order
and a formatter that holds a node on one line.

### The gate run opens, 2026-10-18

Every Writer item is done, so the gate is the work. It has two halves. The
half that is ours to decide — every path from a keystroke to a file's bytes —
is the harness, and it now passes over the real vault: all thirteen
properties, `SCORIA_ROUNDTRIP_VAULT="$SCORIA_GATE_VAULT"`,
nothing written to the vault (checked after the run by mtime, as the harness
promises: every edit happens in a buffer in memory). The other half is a week
of a person using both apps on the same folder, which has not run.

A **baseline snapshot** makes that week measurable rather than remembered.
It is a copy, not a list of hashes: a hash says a file moved, and the next
question is always *which bytes*.

```
GATE=$SCORIA_GATE_DIR; VAULT=$SCORIA_GATE_VAULT
rsync -a --exclude workspace.json "$VAULT"/ "$GATE"/snapshot-<date>/   # take it
diff -r "$GATE"/snapshot-<date> "$VAULT" --exclude workspace.json      # after the week
```

Seventeen files on 2026-10-18. `workspace.json` is left out for the reason it
is left out of the harness: Scoria neither models nor writes it, and Obsidian
rewrites it constantly. A file the diff reports is the gate's evidence — then
the question is which app moved it, and whether the move was a user's edit or
an app rewriting bytes nobody touched.

A hash manifest is kept beside the snapshot for a quick check, but note that
its paths are relative to the vault root, so it only means anything run from
there:

```
( cd "$VAULT" && sha256sum -c "$GATE"/vault-2026-10-18b.sha256 )
```

The vault is not registered in Obsidian yet (`~/.config/obsidian/obsidian.json`
holds only `docs/scoria`), so the mixed-use half cannot start until it is
opened there once with **Open folder as vault**.

Three gaps came out of pointing the harness at a real vault, all in the
configs rather than the notes:

- **The config round trip ignored the vault.** `config_dirs()` named the two
  sets in the repository and nothing else, so `SCORIA_ROUNDTRIP_VAULT` covered
  a person's notes but never their `.obsidian` — the set that has what a repo
  fixture cannot invent: files missing outright, an `appearance.json` that is
  a bare `{}`, no trailing newline on any of them. It now includes the named
  vault's, and all four of the gate vault's round-trip byte-identical.
- **The test could not tell whether the vault had run.** It asserted
  `checked >= 7` against a total the two repository sets reach on their own
  (they hold eight files between them). Each set now has to contribute a file
  of its own, so naming a vault that round-trips nothing fails instead of
  passing quietly.
- **`switcher.json` is written by the app and ratcheted nowhere.**
  `Workspace` writes `app.json`, `appearance.json`, `switcher.json`,
  `core-plugins.json`, `community-plugins.json` and `types.json`; the harness
  listed neither `switcher.json` nor the other per-plugin files. All four are
  listed now, but Obsidian does not create any of them until a setting in that
  plugin is written, so no set on this machine has one and they still cover
  nothing. The same is true of `hotkeys.json`, which no set here has either —
  though Scoria never writes that one. `types.json` has its own round trips in
  `scoria-vault`.

**Thin, and worth saying plainly:** the real vault adds ten hand-written notes
to the corpus's thousand. Pointing the harness at the whole
the gate vault's parent tree finds 214 more `.md` files, but they are
`node_modules` READMEs rather than notes a person wrote — breadth of Markdown,
not breadth of vault. The corpus is still what covers the shapes; the real
vault covers that a real `.obsidian` survives a write.

### Table editing, 2026-10-18

Obsidian's sixteen table commands work: add, move, duplicate and delete
rows and columns, set a column's alignment, and insert a table. They are in
the palette, bound through their own command ids, and hidden unless the
cursor is in a table — which is what Obsidian's own check callback does.

The commands were probed the way the suggester was, by calling each
command's `editorCheckCallback` over eight shapes of table with the cursor
in two cells, then reading the note back; 186 of the 480 runs had the check
pass, and only those were used. Two traps: the check needs `editor.focus()`
first (without it `executeCommandById` returns true and does nothing), and
it only ever passes in **Live Preview** — in raw source mode Obsidian will
not run a table command at all. Scoria runs them in Source mode too, since
its Source mode is a real editing mode rather than a fallback.

The finding that shapes everything: **a table command rewrites the whole
table.** Obsidian pads every cell to its column's width (minimum three, what
the delimiter needs), adds outer pipes to a table written without them,
fills short rows out with empty cells, and grows the delimiter to match
(`:-----`, `:----:`, `-----:`). So "edit one cell" is never a small diff,
in either app — which is fine for the gate as long as Scoria pads
identically, and `scoria-text/src/table.rs` holds the observed rows as
tests.

The table under the cursor comes from the one Markdown parser, not from
looking for pipes: `BlockKind::Table` already carries the alignments and a
span per cell, so a `|` inside a code span splits a cell here exactly where
it splits one in the reading view. That turned up a real difference:
`` | `a|b` | **bold** | `` has three header cells against a two-cell
delimiter, so GFM — and Scoria's parser — call it a paragraph, while
Obsidian's table editor rewrites it into a three-column table. Scoria does
nothing there rather than turn prose into a table.

The planner is `scoria-text::table`: `tables` and `table_at` (which table,
which cell), `apply` (the text a command writes and where the cursor lands)
and `insert_table`. `TextBuffer::table_command` applies it as one undo step.
The round-trip harness runs eight of the commands over every table in the
corpus and a real vault: nothing outside the table's own bytes moves, and
undo restores the note.

Cells are editable too. Clicking one opens a field in it, the way a
property row's value opens; Tab and Shift+Tab walk the cells, Enter drops
into the cell below, Escape abandons the edit, and the column grows with
what is typed. A table now stays a grid wherever the cursor is, as
Obsidian's `table-editor` does, instead of unfolding to its pipes — Source
mode is where the markdown is edited directly.

A second probe settled what a cell edit writes, which the first had left
open: **ordinary typing re-pads nothing.** A cell changed through the
editor API kept every other byte of the table as it was, through the cursor
moving to another cell and out of the table entirely. So the padded form is
what the commands write, not an invariant, and committing a cell replaces
that cell's bytes and nothing else. Two rules of Scoria's own: a `|` typed
into a cell is written `\|` and a newline becomes a space, because either
would otherwise restructure the table (`table::cell_text`); and a commit
writes nothing unless the cell still holds the bytes the field was opened
on, so a document that moved underneath is left alone.

**Unprobed:** where Obsidian leaves the cursor after each command (the
columns it reported came from an unfocused editor and disagreed with
themselves), whether a column counts characters or display columns for CJK
and emoji — Scoria counts characters — and what Obsidian writes for a `|`
typed into a cell.

### Daily notes, 2026-10-18

`daily-notes` opens today's note, creating it from the configured template
when it is not there; `daily-notes:goto-prev` and `daily-notes:goto-next`
step between the notes that exist. All three are the legacy unprefixed
command ids Obsidian still registers.

The probe settled the three rules that matter:

- **The configured folder has to exist.** Obsidian refuses with
  "Failed to create daily note. Folder “X” not found." and writes nothing,
  rather than creating it — while folders the *format* names
  (`YYYY/MM/YYYY-MM-DD`) are created on the way.
- **An existing note is opened, not rewritten.** The probe's note had a
  byte order mark, CRLF endings and the body "hand written, do not touch";
  its bytes, size and modification time were all the same afterwards.
- **Stepping skips the empty days.** From a note on the 10th with the 9th
  missing, previous is the 2nd and next is the 20th.

Stepping needs the open note's own date, and a moment format cannot be read
backwards — `DD-MM-YYYY` and `YYYY/MM/DD` would each need their own parser.
So `daily_note_day` renders instead: it walks a window of days around today
and takes the one whose rendered path is the path in hand. The same walk
finds the neighbour, which is why a format that does not sort
chronologically still steps correctly. A format Scoria cannot render is
refused outright, because here the format is a path and a wrong one is a
note in the wrong place.

### Driving the app's writes from a test, 2026-10-18

The gate review's other finding was that no test drove a write from the app
to the disk: the harness reaches `scoria-text` and the corpus ratchets
reach `scoria-cache`, but everything the app itself writes went through
`VaultState` or GPUI with nothing exercising the bytes that land.

Four tests close most of it, in the app crate against a temporary vault:
writing a block id reaches the target's bytes and a second write of the
same plan is refused; a CRLF note keeps its endings when an id goes in;
creating a daily note writes the template expanded and leaves the template
itself alone, and a second run finds the note rather than making another;
and a daily note whose folder is missing creates nothing at all.

`Workspace::flush_save` is the one left. It needs a GPUI window, and gpui's
`TestAppContext` is behind a `test-support` feature that pulls a leak
detector and proptest — too much weight for the three lines of IO around a
guard that is itself tested in `scoria-text` and was verified in the
running app with `--stress`. Worth revisiting if the app grows more of
these.

### Line endings and the byte order mark, 2026-10-18

The specification has carried an **Unprobed** note since the reader
milestone: what Obsidian itself writes for a file whose line endings
disagree. It is answered now, and the answer is stronger than the question.

**Obsidian's editor normalizes on save.** Every ending becomes `\n` and a
UTF-8 byte order mark is dropped — not just for a mixed file but for a
uniform CRLF one, which comes back all LF after a single character is
typed. A note that is only *opened* is not touched; the normalization
belongs to the save.

Scoria keeps doing the opposite, deliberately: it writes the file's own
dominant ending and puts the mark back. That means Scoria never introduces
a difference, while a vault used in both apps drifts towards LF with no
mark, driven by Obsidian. Keeping more of the user's file than Obsidian
does is the safe side of this to be on, and it is now a recorded decision
rather than an open question.

The first run of this probe reported that an untouched file *had* been
rewritten. It had not: the probe opened each case in the same leaf, so
opening the next file saved the previous one. Re-running that case alone,
with nothing opened after it, showed the file byte-identical. Worth the
second run.

### A config file with a byte order mark, 2026-10-18

Found while closing the gate gaps, and the same class of loss. A byte order
mark is not JSON, so `serde_json` refused a config file carrying one: every
setting in it read as its default, and the first write replaced the file
wholesale — taking every key Scoria does not model with it. Windows editors
leave such a mark, so this was reachable with no misuse at all.

The mark is now stripped for parsing on both sides and written back on
save, since it is the user's byte and not Scoria's to drop. A file that is
genuinely unparseable is still replaced rather than merged into, which is
the existing documented decision and has its own test; this was never about
that case.

### Adapt to system, and an invented clamp, 2026-10-18

Two bugs found while landing the Settings dropdowns, neither of which
writes a byte, so neither was a gate problem — but the first made a
setting a lie.

`Theme::from_appearance` matched `moonstone` and sent everything else to
the dark theme, so `theme: "system"` — Obsidian's default, and what a vault
with no theme key means — rendered dark forever, while the Settings row
promised "on restart". The scheme now follows the desktop: gpui's
`Window::appearance` answers it, and since the theme global is built before
a window exists, it is rebuilt once there is one.

The other was `base_font_size.clamp(10, 40)`, a range Scoria invented. The
probe settled both halves of it: Obsidian's own slider offers 10 to 30, and
Obsidian neither clamps nor rewrites a file holding something else — 99 sat
in `appearance.json` through a whole session untouched. So the file's value
is honoured, with a floor that only keeps a zero out of the layout, and the
slider's own range is the observed one.

### The save that would not refuse, 2026-10-18

A gate review of every path by which Scoria writes into the vault turned up
the one that loses data, and it is the shape the phase 3 gate is actually
about: a note open and edited in Scoria while Obsidian saves the same note.

`Workspace::flush_save` wrote the whole buffer over the file with no
comparison against what was there, and the watcher deliberately does not
reload a note whose buffer is dirty — it reports "changed on disk; unsaved
edits kept" and returns. So Obsidian's save survived for about two seconds
and was then overwritten by Scoria's autosave, silently.

`TextBuffer` now keeps a fingerprint of the bytes it last knew on disk, set
when a file is loaded and when a save writes one. `flush_save` re-reads the
file first and refuses when it is anything else, keeping the buffer's edits
and saying so. That is the guard `VaultState::write_block_id` already had
for the other note it writes; the save path simply never got one.

Verified in the running app: with `--stress` editing and autosaving a note,
writing the file from a shell and waiting through ten seconds of further
autosaves leaves the shell's bytes on disk. The harness holds the property
over every note of the corpus and a real vault.

**Unprobed:** what Obsidian itself does when it finds a note changed
underneath. Scoria refuses and says so, which loses nothing either way;
merging or writing a conflict copy would be inventing behavior.

### Templates, 2026-10-18

`insert-template` opens a chooser over the template folder's notes — by
basename, sorted, with Obsidian's own `Type name of a template...` — and
writes the chosen one at the cursor with its placeholders filled in.
`insert-current-date` and `insert-current-time` write the same `{{date}}`
and `{{time}}` without a template around them.

What a placeholder does was observed rather than guessed, and the literal
half is the surprising one: `{{DATE}}` expands and `{{ date }}` does not,
`{{date:}}` falls back to the setting, an empty setting falls back to
Obsidian's own default, and nothing is exempt from expansion — not fenced
code, inline code, math or wikilinks. `{{title}}` is the target note's
basename, never its first heading and never a frontmatter `title`. The
whole template the probe expanded is a test in `scoria-templates`, byte
for byte, and so is the moment token table behind the date formats.

`templates.json` holds `folder`, `dateFormat` and `timeFormat`, exists only
once a setting is written, and keeps a cleared field as the empty string
rather than dropping the key; the bytes Obsidian wrote are a round-trip
test in `scoria-vault`. A format token Scoria cannot render is refused with
a message rather than written wrong, which matters more for daily notes,
where the format is a path.

The one new dependency is `chrono`, for the local civil date — it was
already in the tree through gpui, so the lockfile gains an edge and no
crate. `scoria-templates` itself stays clock-free: the instant is passed
in, which is why every test is a fixed date.

### Block references, 2026-10-18

`[[Note#^` lists the target note's blocks, and `[[#^` the blocks of the note
being edited. The query after the `^` matches a block's text or its id,
either way and whatever the case, so `^ara` finds "A paragraph." and
`^BLOCKONE` finds the block with that id. A row shows the block's text with
the `^id` taken off and the id beside it, and accepting one writes the path
exactly as it was typed with no display text — the heading rule — or
`[](Alpha.md#^id)` under `useMarkdownLinks`, with the cursor between the
brackets.

What Obsidian does was observed in the phase 3 probe (see
[[Specification#Observed block reference behavior, Obsidian 1.14.4]]):
the kinds it offers and their labels, how the caret query filters, the
six-lowercase-hex id (180 generated in a row were 180 distinct values), and
the byte-for-byte placement of a written id for a paragraph and a heading.

Every block is offered, and accepting one whose block has no id writes the
id into the *target* note — a write into a file the user never opened,
which is the shape of change the Writer gate exists to catch. The second
probe settled the placement for every kind, and there are only two shapes:
a block whose text ends a line takes ` ^id` inline, and a block that spans
lines takes `^id` on a line of its own with a blank line either side. The
id is six lowercase hex characters that the note does not already use.

The write goes through `VaultState::write_block_id`, which re-reads the
file and refuses unless the bytes are the ones the insertion was planned
against; the watcher then re-indexes it, the same path a save takes. A
block in the note being edited is the load-bearing exception: its id is
folded into the editor's own edit, so one undo takes back the whole accept
and the next save cannot write the id straight back out.

Two things are Scoria's own. Obsidian writes LF newlines into a CRLF note
and leaves it mixed, as it does for properties; Scoria writes the note's
own ending. And a block an id cannot be written onto is refused rather than
written to — `blocks::plan_id` applies the insertion and re-indexes it
before offering it, which the real vault proved necessary: a note whose
code fence is never closed runs to the end of the file, so an id written
after it lands *inside* the fence, indexes as nothing, and would leave a
dangling link in a file that had changed for it.

### Autocompletion, 2026-10-18

Typing `[[`, `![[` or `#` opens a popup over the editor. The rows are the
vault's files, their aliases, a note's headings and the vault's tags;
Enter, Tab and Shift+Enter accept one three different ways.

What Obsidian does here was observed rather than guessed. Its four
`app.workspace.editorSuggest.suggests` instances are drivable from a
throwaway plugin (see [[obsidian-behavior-probes]] in the session notes and
[[#File operations, 2026-10-17]] for the method): `onTrigger` was called for
37 shapes of line, `getSuggestions` for what each offers, and the popup's
own `scope` key handlers for what every accept key writes, across both link
styles, all three `newLinkFormat` values and a source note in a subfolder.
Three runs; the results are written up in
[[Specification#Observed autocompletion behavior, Obsidian 1.14.4]] and
encoded row for row in `scoria-suggest/tests/obsidian_rows.rs`.

What the probes settled that guessing would have got wrong:

- **Tab is not Enter.** Enter finishes the link and leaves the cursor after
  the `]]`; Tab leaves it *inside*, so a `#heading` or `|alias` can follow
  what was just accepted. Shift+Enter ignores the selected row and links the
  text as typed. On a tag, Enter writes a trailing space and Tab does not.
- **A heading pick keeps the path as typed** and never takes display text:
  `[[Sub/Gamma#` stays `Sub/Gamma` where `shortest` would have written
  `Gamma`. Every other pick is reformatted to the vault's `newLinkFormat`.
- **Display text follows the path, not the name.** `|Alpha` is added exactly
  when the path part carries a `/`, and only for notes, so `[[Sub/Alpha|Alpha]]`
  but `[[../pic.png]]`.
- **An empty `[[` is ordered by modification time**, newest first — not by
  recency of opening, which is what the quick switcher uses. The list is also
  files and aliases only: the switcher offers unresolved link targets, this
  does not.
- Nothing suppresses the trigger: it fires inside a code span, a fenced
  block, a `%%comment%%` and frontmatter alike. That is why the trigger is a
  scan back along one line rather than a parse.

The code is a new crate, `scoria-suggest`, free of gpui like `scoria-text`:
`trigger` (what the line asks for), `suggestions` (what the vault offers)
and `insert` (the bytes accepting one writes, reusing
`scoria_cache::links::link_path` so there is one link formatter). The GPUI
side is `scoria/src/suggest.rs`, a list anchored under the query, and about
sixty lines in the editor that hand the popup the keys it owns while it is
open. `VaultFile` grew an `mtime` for the ordering above; the metadata was
already being read for `size`.

The Writer gate's harness covers the new write path: accepting a suggestion
at five places in every corpus note replaces the query and nothing else, and
undoes back to the file's bytes — over the real vault too.

Ranking is Scoria's own fuzzy matcher (the one behind the quick switcher), so
the order within a query can differ from Obsidian's; what each row *writes*
is what matches.

**Not done:** block references. `[[Note#^` offers nothing rather than
offering a row it cannot write, because accepting a block with no id of its
own means writing a six-character id into the *target* note — inline on a
paragraph, on its own line after a heading. That is a write into a second
file and wants its own change. `Ctrl+P`/`Ctrl+N`, which Obsidian's popup also
binds to the selection, are left to Scoria's own bindings.

### Settings sliders and text fields, 2026-10-18

The two sliders write — font size (`baseFontSize`, 10 to 30) and indent
visual width (`tabSize`, 2 to 8) — and so do the two text fields Obsidian
offers as free text: the folder for new notes and the attachment folder
path. Each is the same shape as a dropdown's `Typed`: a key and the one
accessor pair its display is read through and its write goes through, with
a test that walks every one of them for both properties.

The ranges are the ones Obsidian's own controls offer, read off its
rendered tabs in the phase 3 probe. Obsidian neither clamps nor rewrites a
file holding something outside them — 99 sat in `appearance.json` through a
whole session — so the range bounds only what Scoria's control can set, and
a file that already holds something else keeps it.

One behavior is worth the test it got: clearing the attachment folder field
writes the **placeholder**, `Attachments`, not an empty string, while
clearing the new-note folder writes `""`. Both were observed.

The slider is a cell per step rather than a dragged thumb. The ranges are
21 and 7 values wide, so a click lands on a value without measuring the
track, and dragging can come later. The text field is the inline-field
pattern the properties row and the table cell already use, with one
`TextInput` owned by the view rather than by a row: the rows are rebuilt
from the vault on every render, so a row cannot own anything.

**Left read-only, deliberately:** the three font families and spellcheck
languages (Obsidian offers a font picker and a 58-entry select, not free
text, so a text field would be inventing a control), excluded files (a
dialog), accent colour (a colour input), themes (nothing scans
`.obsidian/themes`), and the vault name, vault folder, config folder and
language rows, which are not settings of the vault at all.

### Settings dropdowns, 2026-10-18

Seven dropdowns write: the base colour scheme, the default view for new
tabs, the default editing mode, properties in document, where new notes go,
the new link format and what happens to a deleted file. Clicking one shows
its options and picking one writes the key.

A dropdown is a `Typed`: the key, the option list, and the one pair of
accessors the control's label is read through and a pick is written
through. That is the same guarantee the toggles' `Flag` gives — a row
cannot show one key and write another — and it let the seven hand-written
label matches go, since the table now owns both directions. Two tests walk
every dropdown: one asserts a pick writes its own key and nothing else,
the other writes each option, reloads the vault and asserts the control
reads that option back.

The values came from the phase 3 probe, which also settled the question
this work was waiting on: **a setting at its default is written, not
removed**, for every kind of value. So `Vault::write_config` needed no way
of removing a key, which is what the research had flagged as the one answer
that could have forced a change there.

`livePreview` is the odd one: a two-option dropdown over a boolean key, so
it reads and writes `true` and `false` as the strings its options name
rather than getting a mechanism of its own.

The options are drawn with `deferred`, the way the file explorer's context
menu is. Without it the rows below paint over the open menu, because a
later sibling wins — this version of gpui has no `z_index`.

**Unprobed:** the option labels are Scoria's existing ones, read off
Obsidian's settings tab when the read-only modal was built, not re-observed
in the phase 3 run — that run drove the config keys rather than the
controls, so it settled what is written and not what the tab reads.

### Settings writing, 2026-10-18

Every toggle in the Settings modal writes. A click clones the config the
control reads, flips its one field and emits it; `Workspace::change_setting`
writes the file through `Vault::write_config` — which merges into the file's
own JSON, so only that key moves — stores it in the `VaultState` and pushes
what the running app can change into the open views. The banner now says
which controls write; dropdowns, text fields and sliders are still read-only.

What a toggle writes is a `Flag`: the key Obsidian writes, what the key
means when it is absent, and the accessors for it. The control's state is
read through the same flag that a click writes, so the two cannot drift
apart, and a test walks every flag of every file to check that toggling
writes that key, flips it, and touches nothing else. The one control
Obsidian words backwards ("Use [[Wikilinks]]" is `useMarkdownLinks`
negated) carries an `invert` bit rather than its own code path.

The config a toggle changes has to be mutable while the vault is open, so
`app`, `appearance`, `core_plugins`, `community_plugins` and `switcher` moved
behind locks in `VaultState`, as `property_types` already was, and are read
through accessors.

Applied on the spot, from `Workspace::apply_app_config`: readable line
length, smart lists, indent with tabs or spaces, properties in document and
strict line breaks (the editor rebuilds its widgets), plus show-all-file-types
in Files. The rest (inline title, folding, line numbers, RTL, spellcheck,
auto-pairing, Vim mode, native menus, the ribbon, tab title bars) is written
for Obsidian to honor; Scoria does not implement those yet.

Which is which is now on the row. Every item carries an `Honored`: nothing
on a setting Scoria follows as you click it, "on restart" for the theme and
the fonts (the `Theme` global is built once from `appearance.json` at
startup), and "not in Scoria yet" for everything written only for Obsidian
to read — the whole Core plugins tab included, since Scoria's own Files,
Search and Graph do not turn off with the plugins that own them in Obsidian.
The vault is shared, so writing a setting Scoria ignores is worth doing;
letting a click look like it changed something here is not. A test walks
every tab and asserts that exactly seven toggles go untagged, so
implementing one of the tagged settings means dropping its tag in the same
change.

Two rules came out of the shapes of the files themselves rather than a probe:
a vault with no `core-plugins.json` gets a whole map of every plugin at its
default, because a one-key file would read as "everything else off", and the
legacy array shape keeps its shape.

The question this note used to leave open — whether Obsidian removes a key
when a setting goes back to its default — was settled by the phase 3 probe:
it does not. Every default-valued write kept its key with the explicit
value, so what Scoria already writes is what Obsidian writes, and no way of
removing a config key is needed. See
[[Specification#Observed settings write behavior, Obsidian 1.14.4]].

### Round-trip harness, 2026-10-18

The Writer gate — the vault round-trips byte-identical after a week of mixed
use — now has a harness:
`crates/scoria-text/tests/writer_roundtrip.rs`, over the 1000-note corpus and
both `.obsidian` sets in the repository. Four properties, one per shape of
writing:

- opening a note and saving it changes no bytes;
- every editing command undoes back to the file's bytes (a scripted session
  of typing, Enter, Tab, Shift+Tab, Backspace, Delete, Ctrl+Backspace,
  paste, typing over a selection and cutting a line, at five places in every
  note, wound all the way back);
- an edit is local: typing changes the bytes at the cursor and nothing else,
  and a property write stays inside its block;
- a config file read and written back is unchanged.

Invariants are checked after every step, not just at the end: the line index
is the one the text implies, every cursor sits on a character boundary, and
what a save would write reads back as the text in hand. Setting
`SCORIA_ROUNDTRIP_VAULT` to a vault's path runs the same round trips over it
(nothing is written — the edits happen in a buffer in memory), which is how
the gate's real vault is checked without a test depending on one.

To make the editor testable the text model moved out of the GPUI view into
`crates/scoria-text`: `TextBuffer` (the text, its line index, the selections,
the undo history and one method per editing command), `FileText`, the
`lists`, `find` and edit-plan modules, all free of gpui.
`crates/scoria/src/editor.rs` keeps the shaping, scrolling, decorations, find
panel and properties table and holds a `TextBuffer`; its actions are now
`buf.<command>()` followed by `after_edit`. Nothing changed in behavior —
the suite and a 400-step stress run on a 20k-line note are the evidence.

Writing the harness found three bugs on the spot:

- **A stray `\r\n` rewrote a whole file.** `FileText` took any `\r\n` as
  "this file uses CRLF", so a note from a real vault with one such line
  among 4430 Unix ones would have had every line ending rewritten by the
  first save. The ending is now the dominant one, and a file whose endings
  disagree is kept verbatim and written back unchanged until it is edited.
- **`core-plugins.json` and `hotkeys.json` were sorted maps.** Obsidian
  writes both in its own order, so the first save would have reordered every
  line. Both are `IndexMap` now, like `types.json`.
- **A struct cannot reproduce a config file.** Serializing `GraphConfig`
  gave Obsidian's `graph.json` back with its keys in declaration order, `1.0`
  where the file said `1`, `0.51871324` where it said `0.518713248970312`
  (an `f32` field) and no `colorGroups` at all (skipped when empty).
  `Vault::write_config` now merges the new value into the file's own JSON:
  a key whose value did not change keeps its bytes and its place, a changed
  one is replaced where it stands, a new one is appended, and a key the type
  does not serialize is left alone.

Not covered here, by design: link rewriting on rename
(`scoria-cache/tests/rename_corpus.rs`) and the properties planner
(`scoria-cache/tests/properties_corpus.rs`) have their own corpus ratchets;
this harness drives the writer's path into them rather than their internals.

**Running it over your own vault.** `jig roundtrip <vault>` reads the
vault in place and writes nothing to it; `jig roundtrip-copy <vault>`
copies it to a temporary folder first and runs over the copy, which is the
one to use on a vault you care about. Either way, a failure names the file
and the bytes; open an issue with the smallest file that still fails
(issue #4). Since 2026-12-11 the harness also walks `docs/scoria-demo` and
a fixture vault of the shapes no repository vault has — a byte order mark
with each ending, CRLF, mixed endings, no final newline, hand-written YAML,
links and embeds to missing files — and holds every `.obsidian` file the
app writes, `command-palette.json` included, to its bytes in eight layouts
Obsidian never writes. That run found four writers moving bytes: a config
write that changed nothing still reformatted a file not in Obsidian's own
layout (every file, every non-Obsidian layout; `hotkeys.json` and
`types.json` even in Obsidian's, by reordering keys); `hotkeys.json` and
`graph.json`'s colors dropped keys inside a binding or a color on the next
whole write; and setting a property dropped the comment after its value.
All four are fixed, each with a test.

### Properties, 2026-10-18

The frontmatter block is now a typed, editable properties table in Live
Preview and a read-only one in the reading view.
`scoria-formats::properties` is the model: it scans the YAML into ordered
entries with byte spans, reads each value with `serde_yaml`, infers types,
serializes values the way Obsidian writes them, and plans edits as byte
ranges. `scoria-cache::note_properties` is the one place that joins it to
`extract_frontmatter`. `scoria::properties` turns entries into display rows
and holds the field-editing rules as pure functions; `scoria::reading::view`
draws the rows (read-only, or editable when Live Preview passes a
`PropertiesHost`) and `scoria::editor` owns the open field, routes keys into
it and applies a commit.

The rules came from Obsidian 1.14.4 directly, with the same throwaway-plugin
method as the file operations: `scoria-probe` in a scratch vault drove
`processFrontMatter` through about forty scenarios, dumped
`registeredTypeWidgets` and the inferred and assigned type of every value
shape, ran the three property commands, and read every file back byte for
byte. What it showed is listed in [[Specification#Observed properties behavior, Obsidian 1.14.4]] and encoded in the tests. The headline:

- Obsidian rewrites the **whole** block on any property write. A
  `processFrontMatter` call that mutates nothing still deletes YAML comments,
  turns `tags: [one, two]` into a block sequence and drops blank lines. A
  block already in that canonical form round-trips byte-identical.
- So Scoria writes Obsidian's canonical form, but only for the entries whose
  value actually changes. `plan` compares *values*, not rendered text, which
  is what keeps a flow sequence and its quoting when the value is unchanged;
  everything else in the block keeps its bytes.

`crates/scoria-cache/tests/properties_corpus.rs` is the ratchet over the
1005 corpus notes that have frontmatter: rewriting every value with itself
plans no edit, every entry span really covers its key and stays inside the
block, a real edit leaves the bytes before and after the entry identical,
clearing leaves exactly the body (plus a BOM where there is one), and adding
a property appends one line and reorders nothing. Writing the ratchet found
two bugs on the spot: bare dates were being quoted on rewrite, and an
unchanged flow list was being reflowed.

The UI: a foldable "Properties" heading, then a row per property with its
type glyph, key and value. Lists, tags and aliases draw as pills; a
wikilink value draws as the link (its alias, or the target without a
subpath) and follows on click; a tag item is clickable whether or not it is
written with `#`; a checkbox draws a box; an empty value shows a
placeholder; a value that does not fit its type is marked and kept as
written. In Live Preview a click on a key or value opens a field — the
editor routes typing, the arrows, Home, End, Backspace and Delete into it,
Enter commits, Tab commits a key and moves to its value, Escape abandons —
and a commit is one undo step through `apply_edits`. The row icon opens the
type menu, the `×` removes the property, `+ Add property` opens an unnamed
row that writes nothing until it is named. The three commands
(`markdown:add-metadata-property`, `markdown:clear-metadata-properties`,
`editor:toggle-fold-properties`) are runnable, and `propertiesInDocument`
picks the table, nothing or the raw YAML.

Choosing a type writes `.obsidian/types.json`, the first config file Scoria
writes: `Vault::write_config` serializes with two-space indentation and no
trailing newline, as Obsidian does, and `PropertyTypes` keeps insertion order
(an `IndexMap`) and its unknown keys so the file does not churn.

Two parser corrections fell out of the probe. YAML's `...` does not close a
properties block in Obsidian, and no longer does in `extract_frontmatter`.
Obsidian also does not recognise frontmatter after a byte order mark and
prepends a second block when a property is added; Scoria keeps reading
through the BOM and edits the block in place, which is a deliberate
divergence from a case where Obsidian loses the original block. Obsidian
likewise leaves mixed line endings when it writes into a CRLF block; Scoria
writes the file's own ending.

Not yet: editing properties in the reading view (Obsidian allows it there
too), drag-to-reorder, a calendar picker for `date` and `datetime`, value
autocompletion from other notes, and the Properties pane for the current
file (`properties:open-local`). The vault-wide pane (`properties:open`)
landed with the All properties tab, see [[#Tags, All properties and Outline panes, 2026-10-22]].

### File operations, 2026-10-17

New note (Ctrl+N, `file-explorer:new-file`, the Files menu, a click on a
link nobody has created, Enter in the switcher), new folder, rename (F2,
`workspace:edit-file-title`), move (`file-explorer:move-file`, a fuzzy
folder picker), make a copy, and delete (`app:delete-file`) exist, each
through a small prompt modal (`crates/scoria/src/prompt.rs`) or the
explorer's right-click menu. `scoria-vault::ops` does the disk work and
updates the file and folder lists (the vault now tracks folders, so empty
ones show in Files); `scoria-cache::links` plans the link rewrites;
`VaultState` in `workspace.rs` runs both and brings the index up to date
before the watcher's events arrive (they then find nothing to change).

The rules were taken from Obsidian 1.14.4 directly: a throwaway plugin in a
scratch vault (`scoria-probe`, kept in the session's scratch space, not the
repository) renamed files through `fileManager.renameFile` under every
`newLinkFormat`, resolved links through `getFirstLinkpathDest`, created and
trashed files, and dumped the resulting notes. What it showed, now encoded
in the two modules' tests:

- Every link that resolved to the renamed file is regenerated with the
  vault's `newLinkFormat` whatever form it had (`[[a]]`, `[[A.md]]`,
  `[[Sub/A]]`, `[A](./A.md)`, `[A](/A.md)` all become `[[A2]]` or
  `[A2](A2.md)`); a link whose written path already matches is left byte
  for byte, so moving a note with a unique name changes nothing. Shortest
  format falls back to the full path when the basename is ambiguous.
- The style survives: wikilink or markdown, embed or link, angle-bracketed
  destination or not. Markdown destinations keep `.md` and encode only
  spaces (`Ä%20(b)%20100%.md`). The subpath is kept; the alias is kept
  verbatim, except that an alias equal to the old basename and different
  from the written path follows the new basename (`[[Sub/S|S]]` becomes
  `[[S2|S2]]`, `[[S|S]]` becomes `[[S2|S]]`). A markdown link's text follows
  the new basename when it was the old one, or the new link path when it was
  the old destination without `.md`.
- Code spans and fenced code are untouched; reference-style links and their
  definitions are not updated; `[[#Heading]]` self links are not touched.
- Links inside a moved note are regenerated only when they would stop
  resolving (`[B](../B.md)` after the note moved into a subfolder).
- Frontmatter links update. Obsidian re-serializes the whole YAML block when
  it does (`aliases: [Bee]` became a block list); Scoria replaces the link
  text in place instead, keeping the file's bytes.
- `newFileLocation`: a new note is `Untitled.md`, `Untitled 1.md`, ... at
  the root, in the open note's folder, or in `newFileFolderPath` (falling
  back to the root when that folder is missing); a `folder/Name` link
  creates the folders. Creating over an existing path fails with "File
  already exists.", renaming onto one with "Destination file already
  exists!"; a case-only rename succeeds.
- `trashOption` defaults to `system` (freedesktop trash on Linux, with a
  `.trashinfo` record; the Trash on macOS through `NSFileManager`'s
  `trashItemAtURL`; the Recycle Bin on Windows through the shell's
  `IFileOperation`, silently, and stopped before anything the bin cannot
  hold is deleted for good; the vault's `.trash` is the fallback where the
  system has no trash for the item, a path past Windows' `MAX_PATH` included);
  `local` moves a file flat into `.trash/` and a folder with its contents,
  numbering collisions ` 2`, ` 3`. `promptDelete` defaults to on.
- `alwaysUpdateLinks` defaults to on; off asks first ("Update links?" with a
  "Don't update" button), as Obsidian's dialog does.

The same probe corrected link resolution: with duplicate basenames Obsidian
picks a file at the vault root first, then one in the source's own folder,
then the shortest path, then path order (`[[Zed]]` from `Long/Way/Down/C.md`
is `Zed.md`, not the sibling `Long/Way/Down/Zed.md`; `[[X]]` there is the
sibling `Long/Way/Down/X.md` over `Mid/X.md`). `./` and `../` paths resolve
relative to the source only, `/path` from the root only. The spec's
"same folder first" rule was wrong and is fixed in [[Specification]].

`crates/scoria-cache/tests/rename_corpus.rs` renames every note of the
1000-note corpus, moves its folders under every format and renames its
attachments, and checks that every resolved link still resolves to the same
file, no link appears or disappears, and nothing outside the links changes.
Not yet: drag and drop in Files, inline title editing, attachment
pasting. (The system trash on Windows and macOS came later:
`crates/scoria-vault/src/system_trash.rs`.)

### Reader gate, 2026-10-16

Checked against a real 10-note vault (project notes with wikilinks and
aliases, tables in nine of them, fenced ASCII diagrams, inline code, ordered
and bulleted lists, two `.canvas` files) by opening every note and the lower
sections of the long ones. Every block rendered with its content; backlinks,
outgoing links and unlinked mentions matched the text. Two fidelity bugs
found and fixed on the way: table columns were all equal, which broke long
identifiers mid-word (columns now follow HTML's automatic table layout, see
below), and fenced code wider than the note wrapped instead of scrolling.

Still not rendered, none of it present in that vault: MathJax (math shows as
its source), HTML tags (shown as text), remote images, Canvas and Bases
files (Parity phase), and the local graph beyond depth one.

### Command palette and Settings, 2026-10-16

`scoria-commands` now carries the command names (`data/names.txt`) and
default hotkeys as Obsidian 1.14.4 registers them, captured from the running
app with a throwaway plugin that dumped `app.commands` and the settings
tabs; the ids gained the nineteen 1.14.4 additions. `CommandRegistry`
keeps registration order, applies `hotkeys.json` (an entry replaces the
defaults, an empty list unbinds) and turns a binding into a label
(`Ctrl + Shift + F`) or a GPUI keystroke. At startup the workspace binds a
`RunCommand { id }` action for every command it can run, so the shell has
no hard-coded shortcuts left; `Workspace::run_command` dispatches by id.

The palette (`crates/scoria/src/palette.rs`) shows only runnable commands,
the way Obsidian hides commands whose check callback fails: palette,
switcher, search, graph and local graph, reading view toggle, back and
forward, settings, sidebar toggles, Files, reveal, Backlinks, Outgoing
links, Outline and Tags. Everything else stays visible in the Hotkeys tab.

Settings (`crates/scoria/src/settings.rs`) is a modal with Obsidian's
navigation and setting rows (name, description, control). Controls are
drawn in their current state from `app.json`, `appearance.json`,
`core-plugins.json`, `community-plugins.json` and the plugin manifests,
`switcher.json` and `command-palette.json`; the Hotkeys tab filters all,
assigned, unassigned and assigned-by-me over the registry and marks custom
bindings. A banner says the view is read-only; writing settings waits for
the writer milestone because Obsidian rewrites the whole file on every
change. Not shown: settings whose `app.json` key is unobserved (default file
to open, delete attachments, Mermaid, quick font size, zoom, frame style,
URI callbacks), the Keychain tab, and options of other core plugins.

### Reading view, 2026-10-16

`crates/scoria/src/reading/model.rs` turns the parser tree into an owned
render tree (styled runs with clickable ranges, resolved embeds, footnotes in
reference order, frontmatter as properties); `view.rs` draws it with a lazily
measured `list`, one item per top-level block, so a 50k-line note lays out
only what is on screen. Clicks on wikilinks, markdown links, tags and footnote
references go back to the workspace, which resolves them with the vault
cache: `[[Note#Heading]]` and `[[Note#^id]]` scroll to the target block.

Rendered: headings, paragraphs with soft breaks, emphasis, strong, strike,
highlight, inline code, inline math (raw), tags, images (`![[pic.png|200x100]]`
sizes), embedded notes, sections and blocks to a depth of four, lists with
numbers and task checkboxes, block quotes, callouts with fold state and
Obsidian's type colors, tables with column alignment, code blocks with a
language label, display math (raw), raw HTML (as text), footnotes.

Tables lay their columns out the way an HTML table's automatic layout does:
each column wants its widest cell and needs at least its longest word (both
measured with the real font), the table is as wide as the sum when that
fits the note, and otherwise the slack between minimum and wish is shared
in proportion. The view records its painted width for this and re-lays out
when it changes. Code blocks never wrap; long lines scroll sideways.

Not yet: Live Preview, MathJax, HTML rendering, remote images, checkbox
toggling, heading folding, copy buttons, PDF export.

### Graph view, 2026-10-16

`crates/scoria/src/graph/layout.rs` is the force simulation: Barnes-Hut
repulsion over a quadtree, springs along links at `linkDistance`, a weak
pull to the center, simulated annealing that stops when cool; drags reheat
it. `view.rs` builds nodes and edges from the cache on the background
executor (notes, optional attachments, unresolved targets and tags, orphans
on or off, the `search` filter and `colorGroups` from `graph.json` evaluated
with the search grammar), steps the layout in the background, and paints
through a canvas: one stroked path for the edges, circles for nodes, labels
once zoomed past a threshold that grows with node count. The local graph
keeps the current note and its depth-1 neighbors; opening another note
re-centers it. The view auto-fits until the user zooms or pans.

Not yet: depth beyond one and the local-graph side pane, arrows, the
timelapse animation, screenshot export, writing display changes back to
`graph.json`.

### File watching and mentions, 2026-10-16

`notify` watches the vault root; the workspace drains the event channel every
300 ms, so a burst of writes becomes one batch. `Vault::refresh_path` turns
each path into added, modified or removed files (walking a moved-in folder,
dropping everything under a removed one, ignoring dot-folders), then
`VaultState::apply` re-reads and re-indexes the notes among them under write
locks and calls `MetadataCache::reresolve` when files appeared or vanished,
because links elsewhere may now resolve. Unlinked mentions use one regex
alternation over every note name and alias (`mentions::Finder`), skipping
matches inside wikilinks, markdown links, inline code and fenced code.

### Bookmarks, 2026-10-20

The Bookmarks core plugin, from the same probe run as the tab groups
([[Specification#Observed bookmarks behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
`scoria-formats::bookmarks` reads `bookmarks.json` keeping every item as the
JSON object it was — so an item Scoria never touched is written back key for
key, unknown keys included — and lays out the items Scoria makes in
Obsidian's order (`type`, `ctime`, then `path`/`subpath`, `query`, `title`
and `options`, or `items` then `title` for a group). The vault writes the
file whole, two-space indented, no trailing newline, as observed; the
observed file is a round-trip test.

The pane is a third tab of the left dock, shown while `core-plugins.json`
leaves the plugin on: the header's first three buttons ("Bookmark the
active tab...", "New group", "Collapse all" — the search filter is not
built), one row per item with a glyph per kind, groups folding, the open
note's row marked, a right-click "Remove". A file row opens the note at its
heading or block, a search row fills the Search pane, a graph row opens the
graph, a folder row shows the folder in Files, a url row opens the browser.
`workspace.json`'s left dock restores to it when its `currentTab` is the
`bookmarks` leaf.

The commands: `bookmarks:open`; `bookmark-current-view` (the note, or the
graph with the whole option document of `graph.json`; a note already
bookmarked opens "Edit bookmark" whose Remove takes it out);
`bookmark-current-heading` and `bookmark-current-section` (the block id
written into the buffer as one edit when the block has none, exactly as the
link suggester writes one); `bookmark-current-search`;
`bookmark-all-tabs` (a group of every tab in every group, each member
stamped with one time, the title defaulting to the moment in Obsidian's
`MMMM D, YYYY h:mm A`); and `unbookmark-current-view`, which removes the
plain file item added last, groups included, as Obsidian's lookup by path
does. Each goes through the same prompt as a rename, "Add bookmark", with
the default name as the Title field's placeholder; the Files menu gained
"Bookmark..." for files and folders.

Checked over the control socket in the scratch vault: each command's file
after Enter matched the probe's bytes shape for shape, `bookmark-current-section`
wrote ` ^caceeb` onto the paragraph and the autosave saved it, the pane
listed the items with the open note marked, and clicking the block row
opened A at the block.

### Canvas view, 2026-10-21

Until now a `.canvas` opened as a placeholder line. `crates/scoria/src/canvas/view.rs`
is the element that draws it, over the gpui-free model in `scoria-canvas`
(viewport math, hit testing, snapping, the `Scene` with its selection and
whole-snapshot undo) and the writer in `scoria-formats::canvas`. It is one
`canvas()` element: prepaint lays out each visible card's content with
`layout_as_root` at the card's screen size (the content comes from
`canvas/cards.rs`), paint draws the dot grid anchored to canvas space, the
groups with a wash and their label, the edges as cubic Béziers with filled
arrow heads and a pill for a label, the card frames with the content clipped
inside the border, the selection outline and the eight handles, the
connector dots of the hovered card and the marquee, and then registers the
mouse listeners. The keyboard goes through a `CanvasView` key context beneath
the workspace's, so Ctrl+Z undoes a card move instead of reaching the
editor's command. The zoom buttons are gpui divs in the corner, with
Lucide's `plus`, `minus`, `rotate-ccw` and `maximize`; the colour palette is
a row of swatches floating above the selection.

The drag arithmetic is worth a note. A move keeps the canvas delta it has
applied so far and on every event moves the selection by `pointer - press -
applied`, then snaps the pressed card to the grid and carries the rest with
it, so the cards sit on the grid while they move and never drift; Alt holds
the snap off. A resize computes the whole target rectangle from the press,
snaps the moving sides only, and asks the model for the delta that gets it
there. `begin` on the press and `commit` on the release make the drag one
undo step, and a press that never travels three pixels commits nothing. A
connector drag wins over the mid-side handle it overlaps, since on a hovered
card the dot is what is drawn there.

Persistence is the workspace's, the way the editor's is: the view emits
`Edited`, the same two-second `save_task` runs, and `flush_save` now flushes
the canvas before the editor through `write_path` and `write_no_follow`,
refusing when the file is not the bytes the view read or last wrote. That
same comparison tells the watcher's event for the view's own save from a
change by someone else, which goes through `Scene::reload`. An empty file is
an empty canvas, since `canvas:new-file` writes zero bytes and the first
edit writes `{"nodes":[...],"edges":[]}`; a file that does not parse shows
its error and is never written. Each tab group has a `canvas` entity beside
its editor and reading view, `MainView::Canvas` paints it in every mode but
the graph's, and the tab records the view's `viewState` as it changes so the
leaf is written as Obsidian's — `type: canvas`, `lucide-layout-dashboard`,
the title without the extension — whether or not the tab is live on quit.
`canvas:new-file` creates `Untitled.canvas` empty in the vault root and opens
it in a new tab unless the active one is empty.

Checked on the desktop over the control socket, in a scratch copy of this
vault with a showcase canvas of every node type, the six presets and a hex,
labelled edges both ways and two groups, aiming by the `canvas.origin`,
`size` and `viewport` the state dump now carries rather than by guessed
pixels: the wheel panned and the keys zoomed; a drag of a card landed
snapped at `(520, 40)` and two seconds later the file came back in
Obsidian's bytes with only that node's `x` and `y` changed (and the writer's
fixed edge key order, as Obsidian's own edited save does); Ctrl+Z put it
back and the save followed; a double click made a card and Delete took it; a
handle resize went `300` to `400` wide; a swatch set `color` and undo
cleared it; the marquee selected what it crossed, Shift-click toggled,
Ctrl+A took everything, Shift+2 framed the selection; a broken file showed
its error; an empty one opened and its first card was written exactly as
`new.out.canvas`; `canvas:new-file` made a zero-byte `Untitled.canvas` in a
new tab; a move written to the file by hand reloaded the view; and the leaf
in `workspace.json` after quit carried the `viewState`. What is not there:
typing into a card (`editing` is the hook, set by a double click), menus,
dropping an edge on empty space to make a card, and every `OBSERVE`
constant's real value, which the probe owes.

### Canvas view, measured, 2026-10-21

The probe ran the same day, after the user's own Obsidian was closed
([[Specification#Observed canvas view behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
Two things about running it are worth keeping. The harness's first Obsidian
hung with its debugging port gone after a settings step timed out, and
nothing but a kill and a relaunch brought it back; and with the window only
1024 px wide, every input event has to be aimed after centring the view on
its target, or it lands in a sidebar — the first pass right-clicked the
ribbon and opened the graph in the canvas's leaf. The fixture lives on in
the results folder, the scripts beside the harness.

What the measurements changed: the constants in `scoria-canvas` (zoom -4 to
1, threshold -1.7, the 7 unit edge inset, the [70, 150] control reach, the
10.4 by 13 arrow), the edge geometry (a stub on an arrowless end, the arrow's
tip on the card), the √scale counter-scaling of labels and strokes, the
card's 0.7 border and 0.07 tint alphas, the group label pill, the dot grid's
doubling rule, the controls' move to the top right in Obsidian's four groups,
the card menu at the bottom, a group body that is background, a double click
that centres the card on the pointer, and the arrow keys as nudges.

What landed with them: typing into a card. `sync_editor` runs at the start
of every render and makes an `Editor` entity match the `editing` field, so
a double click, Enter, the menu's *Edit* and an edge dropped on empty space
all just set the field. The editor is laid out in the card's frame in place
of the card's content, with the vault for its embeds and autocompletion;
every `Edited` event copies its text into the node and marks the scene
dirty without closing the undo step, so the autosave writes while the
session stays one step; Escape or a click elsewhere commits it, and a card
left empty is removed, as Obsidian's is. The socket's `type` reaches it
(`focus.name` is `canvas-editor`). Then the floating menu with Obsidian's
items per selection (the swatches under *Set color*), the right-click
menus, the card menu's three buttons (the note and media pickers reuse the
chooser, with a `ChooserPurpose` so the workspace knows what a pick means
and a `pending_canvas_pick` because the subscription has no window),
`canvas:jump-to-group` through the same chooser, `canvas:convert-to-file`
(the note named after the card's first line), clipboard, duplicate and
group keys, task checkboxes inside text cards, and the status bar's word
count hidden for a canvas tab.

Checked over the socket on the probe's own fixture: a double click made a
card at `(1075, 620)` for a pointer at `(1200, 650)` and opened it, typed
text appeared in the state dump, Escape wrote the node with `"text":"Hello
card"` two seconds later and Ctrl+Z took the text back in one step;
`canvas:jump-to-group` listed the three groups and framed *Colored group*;
`canvas:convert-to-file` on *Yellow 3* wrote `Yellow 3.md` and the card came
back as `"type":"file"` with its colour kept; the card menu's note button
opened the chooser over the notes and *Plan* became a second `Plan.md`
card. The screenshots against Obsidian's rendering of the same fixture
match in layout, colours, labels and edges; the differences are listed in
the Specification's divergences paragraph.

### Dragging tabs, 2026-10-21

A tab header can be picked up and dropped: on another tab (in front of it),
on a strip's open space (at its end), or on a group's content, where the
outer band of each side makes a new group on that side and the middle joins
the strip. The zones light up as the pointer crosses them, the ghost is the
tab's title, and a drag let go anywhere else changes nothing. The split a
side drop makes goes through the same `place_beside` as "Split right" and
"Split down" — a sibling when the enclosing split runs that way, a wrapping
split otherwise, the `dimension` halved or handed to the wrapper — only now
the new group can go in front as well as behind, so `Layout::insert_beside`
took an `after` flag. The tab itself moves between the groups' stashed tab
lists with every group stashed first; a group whose active tab left shows
the next one, which means making it live for a moment since views only load
through the live fields; the target then goes live with the dropped tab
active, and a group left empty closes through `close_group`. gpui ends a
drag on the mouse up and redraws, so the next frame clears the zones when
no drag is under way, whatever ended it.

The geometry is a guess: the band is 30 percent of the group's shorter
side, the nearer edge wins in a corner, and Obsidian's own has not been
probed (the Specification says so). Checked on the desktop over the control
socket in a scratch vault of three notes, driving `mouse` `down`, `move`
with `button: "left"` and `up` from a script: a third tab dragged to the
right edge made a second column and became active; the left group's only
tab dragged to the bottom edge of the right one closed the left group and
wrapped the right in a horizontal split with the new group below; that tab
dropped on the upper strip joined it at the end and the split kept its one
child; a drop on the first tab moved it in front; and a drag released over
the sidebar left everything as it was with no zone still lit. Mid-drag
screenshots show the lit half and the ghost. Two unit tests cover inserting
in front and the zone geometry.

### Tab groups, 2026-10-20

The main area was one strip of tabs over one editor and one reading view;
`workspace.json`'s `main` was flattened into it on read and left alone on
write when it held more than one group. It is now a tree. `Layout` is the
tree Obsidian's `main` records — a root `split` over `tabs` groups and nested
splits — and every `TabGroup` owns an editor and a reading view of its own, so
two groups show two notes at once. The active group's tabs and note stay in
the workspace's live fields, exactly as the active tab's always did, and
switching groups stashes them and loads the other's without reloading a
file: the group's views already show its note. A mouse down anywhere in a
group makes it active before the view handles the click, so an edit always
lands in the live editor and the autosave, the explorer highlight, the graph
centre and the right dock all follow.

What was built, each from the probe run of the same day
([[Specification#Observed tab group behavior, Obsidian 1.14.4 (installer build 1.13.7)]]):
`workspace:split-vertical` and `split-horizontal` (a sibling when the
enclosing split runs that way, a wrapping split otherwise, the new group a
copy of the active leaf and active); `editor:focus-left/right/top/bottom`
(the sibling on that side, and inside it the most recently used group);
`workspace:close-tab-group`, `close-others-tab-group` (the group's other
tabs, as Obsidian's), and a group's last tab closing the group with focus
going to the most recently used group left; `editor:open-link-in-new-split`;
a draggable divider between every pair of children that writes Obsidian's
`dimension` percentages on both, halved by a split and rescaled to a hundred
by a close; and `main` read as a tree and written back as one, each node
over the keys it was read with, so a nested layout Obsidian wrote comes back
to it byte for byte. The socket's `state` gained a `groups` object (active
id, the tree, every group's tabs and dimension), and its `mouse` `move`
takes a `button` so a divider can be dragged from a script.

Two limits worth knowing. There is one graph view: the group that shows it
is the active one when that is in graph mode, else the first that is, and a
second group asking for the graph says so in its place. And a leaf type
Scoria has no view for is still dropped on read, as before.

Checked on the desktop over the control socket in a scratch vault: split
right, open B, split down, click back into the left group, focus-right
landing on the bottom-right group, close-tab-group taking the group away,
quit writing the nested `main` with `active` on the right leaf, and a
relaunch bringing all three groups back with C in reading view. `cargo test
-p scoria` has four new tests for reading `main`, splitting, removing,
neighbours and the `dimension` slot.

### Search and quick switcher, 2026-10-16

`crates/scoria-search` implements the query grammar once: implicit AND,
uppercase `OR`, parentheses, `-` negation, quoted phrases with `\"`,
`/regex/flags`, the `file:` `path:` `content:` `tag:` `line:` `block:`
`section:` `task:` `task-todo:` `task-done:` `match-case:` `ignore-case:`
operators, and `[prop]`, `[prop:value]`, `[prop:null]`, `[prop:true]`,
`[prop:>n]` properties. `Query::explain` prints the tree with the labels
Obsidian's "Explain search terms" shows, which the tests check. Matching is
regex-based (case-insensitive unless `match-case:`) and returns byte ranges
for highlighting; scoped operators evaluate per line, block, section or task.
The Search tab runs the compiled query over the indexed note texts on the
background executor with rayon and lists results per file. The fuzzy scorer
(`fuzzy_match`) rewards word starts, consecutive runs and short candidates;
the switcher ranks file names, aliases and paths with it. The text field is a
single-line `TextInput` painted through a canvas element with GPUI's input
handler, so IME works.

> [!note] Fonts
> The pinned gpui does not pick weights out of a variable font, so with Noto
> Sans (one `NotoSans.ttf` for every weight) nothing renders bold. Since
> 2026-10-20 the app bundles Inter's static faces and registers them at
> startup, so the default text and interface font is Inter on every machine;
> `appearance.json` fonts override it. Never bundle `InterVariable.ttf`.

## Ecosystem (phase 5)

The native plugin SDK. The design study is [[Plugin SDK]].

### Plugin runtime spike, 2026-11-16

Milestone step 2 (commands with a check callback, calling `vault.read`,
`vault.modify` and `notice`) built on both candidate runtimes in
`plugin-spike` (now in scoria-extras), outside the workspace: WIT components on wasmtime 49 at
five compiler tiers, and extism 1.41, against a baseline host with no runtime.
The numbers and what they settle are in [[Plugin SDK#Spike, 2026-11-16]]: WIT
over extism, Cranelift with parallel compilation, wasmtime 48 (the
long-term-support release that builds with rustc 1.95) behind a `plugins`
cargo feature. Cranelift adds about 13.7 MB to a stripped binary and a check
callback costs 0.4 µs. Linux and Windows measured; macOS still to be taken.
Re-run in scoria-extras with `nix-shell plugin-spike/shell.nix --run 'plugin-spike/run.sh all'`.

### The shared plugin folder beside Obsidian, 2026-12-23

The probes [[Plugin SDK#Open questions]] had waited on, run against Obsidian 1.15.1 with
`tools/obsidian-probe/shared-plugin-folder.mjs`: seven runs on throwaway vaults, each under a
data directory of its own in a private headless sway, the record in
`tools/obsidian-probe/results/2026-12-23-shared-plugin-folder.json`. Obsidian lists a Scoria
plugin as an installed plugin whose toggle fails, raises its trust modal for a vault that holds
one, keeps `scoria.wasm` and `data.json` through an update but replaces `manifest.json` whole,
and deletes the whole folder on Uninstall. Restricted mode is not in the vault: it is the local
storage key `enable-plugin-<vault id>` in Obsidian's data directory. The table, what it means
for the design and what was not run are in [[Plugin SDK#Beside Obsidian, probed 2026-12-23]];
the facts Scoria's formats rest on are in [[Specification#Scoria plugins (experimental)]].
The first run downloaded Obsidian 1.16.2 into its data directory; the recorded runs start from
an `obsidian.json` with `updateDisabled`, which kept them on 1.15.1.

### Settings tabs as data, 2026-12-24

The first thing after the milestone ([[Plugin SDK#Built so far]]): a plugin describes its
settings tab and Settings draws it. What the app reads, writes and draws is in
[[Specification#Scoria plugins (experimental)]], under "Settings tabs".

- **The world.** `crates/scoria-plugin/wit/plugin.wit` gains an interface `settings`, the
  first a plugin exports rather than imports: its records and variants (`setting`, `control`,
  `value` and the components) and the two functions, `display` and `change`. `world plugin` is
  not touched; `world plugin-settings { include plugin; export settings; }` stands before it,
  with the interface, so a branch that appends to the file (the events branch does) merges
  without a conflict there. A guest with a tab generates its bindings for `plugin-settings` and
  implements `exports::scoria::plugin::settings::Guest` beside the world's own `Guest`.
- **The export is optional.** It was first a required export of `plugin`, which stopped every
  component built for 0.8.1 or 0.8.2 loading, and was reworked the same day. The host still
  binds `plugin` (`bindgen!`), and binds `plugin-settings` a second time in a private module
  (`tab`) with every interface the two share mapped onto the first binding (`with:`), which
  leaves that module holding the generated `settings` types and its `GuestIndices` and `Guest`.
  `load_one` asks the compiled component whether it exports `scoria:plugin/settings@0.1.0`
  (`Component::get_export_index`, nothing instantiated), resolves the two functions
  (`GuestIndices::new`) and keeps the result on the plugin; `instantiate` loads the typed
  functions of each new instance from it, a restart included. `Runtime::has_setting_tab` answers
  from that. No hand-written `ComponentType` mirrors the WIT: the types are the generated ones,
  and an export of the right name with the wrong shape fails the load with the reason. The
  manifest has no key for a tab; why is in [[Plugin SDK#Built so far]].
- **The old component.** `tests/guest-0.8.wasm` is `tests/guest.wasm` as tags `v0.8.1` and
  `v0.8.2` have it (the same blob), copied and never rebuilt: `just plugin-guest` does not write
  it. A guest rebuilt without its tab would pass for as long as it still compiled against
  `plugin`, which is exactly what a change to `plugin` would be made to keep true; the shipped
  bytes fail when `plugin` stops being what 0.8 had. The other way round was checked by hand:
  0.8.2's host and its 29 host tests pass against today's `guest.wasm`, export and all. The
  guest's tab is behind a cargo feature, `settings`, on by default; without it the guest is one
  of `plugin` alone.
- **Driven.** A debug build in a private headless sway over the control socket, on a scratch
  vault. With the sample plugin built from tag `v0.8.2`'s source and world, installed under
  another id and enabled alone: no notice at load, its three commands listed, *Count words* and
  *Count words in the vault* run (`data.json` written), and `--settings` with its id opens
  Community plugins, since it has no tab. With today's sample enabled: `--settings
  example-plugin` opens its tab under the Community plugins heading with its seven rows. (The
  two cannot be enabled together: both claim the `chart` fence, and the second is refused for
  that, after it has loaded.)
- **The host.** `Runtime::setting_tabs` and `setting_tab` call `display` under a command's
  twenty ticks, with a `Call` in the `Display` phase (reads answered, `data.save` and
  `vault.modify` refused), check the rows (`checked_settings`) and keep them on the plugin.
  `Runtime::change_setting` looks the row up in what was kept (`checked_value`), calls `change`
  in the `Change` phase and commits `data.json` through the same `commit` a command's changes
  go through, then forgets the kept rows, so the next change is checked against a tab displayed
  after this one. A trap or a missed deadline in either restarts the plugin, as for a command.
- **The app.** `crates/scoria/src/plugin_tab.rs` holds the rows in shapes of the app's own, so
  `settings.rs` is built the same with the `plugins` feature off. `Tab::Community(&'static str)`
  carries the plugin's id: `Tab` is `Copy` and compared every frame, so the id is interned
  (`plugin_tab::interned`: ids of a plugin's shape only, each once, at most 256). A plugin row is
  an `Item` like any other with a `PluginCell` on it, drawn by `render_plugin_control` from the
  same faces (`toggle_face`, `dropdown_face`, `text_face`, cut out of `render_control` for it).
  A control emits `SettingsEvent::PluginSetting`; the workspace calls the runtime, reports the
  plugin's notices or its error, asks that plugin for its tab again and hands it back
  (`SettingsView::set_plugin_tab`). The open dropdown and the open text field reuse the view's
  `menu` and `editing` under one sentinel key each (`PLUGIN_MENU`, `PLUGIN_FIELD`), so every rule
  about a click with a popover up or a field open covers a plugin's controls unchanged.
- **Tests.** The guest (`tests/guest`) has a tab with one row of each kind, a row that is there
  only while a toggle is on, and buttons that fail, trap and spin; `tests/host.rs` covers the
  rows, a change saved and read back by a plugin loaded afresh, the byte rules, each refusal, a
  failed change writing nothing, `display` being read-only, a plugin without `pluginData`, a
  component with no tab (the 0.8 guest: loaded, its commands, `data.json` and code blocks run,
  no tab before or after a restart), a tab with no rows and one that never answers. `settings.rs` tests the rows as `Item`s, the two
  rows that are the host's own, the gear, and `Tab::parse`.
- **The tests' compiled guest.** `tests/host.rs` now compiles the guest once per run and loads
  it from a cache in every test that uses the `loaded` helper. The guest grew from 57 KB to 77 KB
  and the tests from 29 to 37, each compiling it on all cores at once, and a check, which has two
  ticks (5 to 10 ms), began missing its limit in the tests beside them: 12 runs in 30 failed on
  a machine that was also building, against 1 in 30 before. With the cache 2 runs in 20 failed,
  on the same machine under a heavier load (a load average over 250), each in one of the two
  tests that time a check; alone or on one thread they did not fail in 30. (What was behind
  that, and what was done, is the next entry.)
  The guest also keeps its slider's value in tenths, as an integer,
  because parsing and printing a float alone took the component to 111 KB.

### The host tests and the clock, 2026-12-24

`a_check_that_never_answers_hides_its_command_only` and
`a_command_that_traps_leaves_the_others_running` failed now and then on a busy machine, and so,
it turned out, could every test in `crates/scoria-plugin/tests/host.rs`.

- **The cause.** A budget is a number of epochs, and `EpochTicker` counts them off by the wall
  clock, one every 5 ms, whether or not the thread inside the guest was given a processor in
  that time. A check has two (5 to 10 ms) and everything else twenty (95 to 100 ms). The guest
  needs microseconds; on a machine with more to run than cores the thread calling it can wait
  longer than that for its turn, and the call that comes back is `Trap::Interrupt`. Nothing
  about the two named tests is special except that each makes a two-tick check straight after
  a restart, the coldest call there is. Compile time is not counted (the deadline is set after
  `load_one` has compiled), and the ticks do not bunch (`recv_timeout` never returns early, so
  they are at least 5 ms apart).
- **Measured.** 512 busy loops (`stress-ng --cpu 512`) on the 128 cores, load average 590 to
  890, the test binary run 300 times, four at once. Before: **153 runs of 300 failed**, in
  twelve different tests; the two named ones 29 and 7 times, and the commonest was
  `a_large_note_is_within_the_budget` (99), a word count of 2 MiB that takes 17 ms of processor
  and was given less than that in 100 ms. Every failure was a call that should have returned
  being stopped: "the command ran past its time limit", a check answering false, and at load
  `wasm trap: interrupt`. The two named tests run alone, 300 times under the same load:
  **none of them failed** before either; what starved them in the whole file was mostly the
  file's other tests, three dozen threads in one process. After: **0 of 300** for the whole file, **0 of 300** for the two alone,
  and 0 of 700 more runs of the whole file.
- **The tests turn the clock themselves.** `Runtime::load_by_hand` (hidden from the docs, for
  tests) loads without a ticker, so the epoch stands still and a call that should return cannot
  run out of time however long it waits. Around a call that should not return, the helper
  `ticking` advances the epoch from a second thread (`Runtime::epoch_hand`, `EpochHand::tick`)
  as fast as it will go until the call is back: the guest really is inside its loop when the
  deadline passes, and is stopped by the same `Trap::Interrupt` on the same path. Nothing a
  test asserted was taken out except one wall-clock bound, that a code block's kept answer
  comes back within 50 ms; with no tick coming, a second run of that block would never come
  back at all. While the epoch ticks every budget is spent at once, so the call inside
  `ticking` must enter the guest for nothing that is meant to return: the settings test
  displays the tab before it clicks the button that spins, where `change_setting` would have
  displayed it itself.
- **What the clock does is tested where a busy machine cannot spoil it.**
  `the_ticker_counts_a_budget_by_the_clock` starts the real ticker (`Runtime::start_ticker`) on
  a plugin loaded by hand and runs only calls that never return: they are stopped whenever the
  ticks do come, and no sooner than 95 ms for a command and 5 ms for a check, which is asserted.
  `a_large_note_is_within_the_budget` now measures the thread's processor time
  (`/proc/thread-self/schedstat` on Linux, the wall clock elsewhere) against 95 ms: the cost
  of the command, which is what the budget has to cover, not the wait.
- **A real fault, found by turning the clock fast: a restart can fail, and did so silently.**
  `Loaded::restart` instantiates the component again under a command's twenty ticks, and
  instantiating runs the component's start-up code. When that missed its ticks (seen in 3 of the
  900 runs made under that load before the change, and in each of the four tests that stop a guest, the first time they were run with a clock turned by hand) the error
  was dropped and the plugin kept the instance that had trapped, so its next call failed with
  `wasm trap: cannot enter component instance` and only that failure started it again. Now a
  restart that fails leaves the plugin marked stopped with the reason, and every way into the
  guest (`can_run`, `run`, `process`, a tab's `display`, `change_setting`) first starts a
  stopped plugin (`Loaded::started`): the next call works if the plugin can be started, and
  says "the plugin could not be started again: ..." if it cannot. A code block's answer of that
  kind is not kept. This is the only change to what the app does; no budget changed.
- **Still true in the app, and not changed here.** The budgets are wall-clock, so on a machine
  busy enough a healthy plugin's check can answer false (its command drops out of the palette
  for that keystroke, or `run` says "plugin command is unavailable"), a command or a tab can be
  reported as past its time limit, the plugin is then restarted and loses what it held in
  memory, a plugin can fail to load with `wasm trap: interrupt`, and a code block's "ran past
  its time limit" is kept for that block until the plugins are loaded again. It takes a
  machine several times oversubscribed, but a developer's while it builds is one. The remedy
  proposed is to count the thread's processor time: keep the ticker, and when a deadline
  passes (`Store::epoch_deadline_callback` in place of `epoch_deadline_trap`) stop the guest
  only if the thread has had its budget of processor since the call began, else give it
  another tick. That needs a thread clock on three systems (`clock_gettime` with
  `CLOCK_THREAD_CPUTIME_ID` on Linux and macOS, `GetThreadTimes` on Windows, which is coarse)
  and a ceiling in wall time besides, since a host call that waits on a slow disk uses no
  processor; it is a change to what a budget means, so it is left for a decision
  ([[Plugin SDK#Open questions]], Budgets).

### Vault and metadata events, 2026-12-24

The first thing after the milestone: a plugin hears of changes to the vault, under Obsidian's
names. The rules are [[Specification#Scoria plugins (experimental)]], the reasons
[[Plugin SDK#Built so far]]; this is where the code is and how it was checked.

**The host** (`crates/scoria-plugin`). `wit/plugin.wit` gains the `events` interface (the
`event` variant, `renamed`, `handle`) and the world `plugin-events`; `plugin` is untouched.
`Permissions::events` is the manifest's list, checked in `load_one`. `instantiate` now goes
through `PluginPre::instance_pre` to keep the `Instance`, and `event_handler` looks the export
up on it by name and types it with `get_typed_func`; a restart after a trap looks it up again.
`Runtime::queue_events` filters by subscription and puts each event in a plugin's `Inbox` once;
`pending_events` names the plugins with any; `deliver_events(plugin, context)` takes one batch
(`Loaded::next_batch`, which applies the active-note rule and leaves out the echo of the
handler's own writes), calls the handler as `run` calls a command, commits as `run` commits, and
remembers what was written. `Event` and `Renamed` derive wasmtime's `ComponentType` and `Lower`
by hand: keep their cases in the WIT's order.

**The app** (`crates/scoria/src/workspace.rs`). `Changes` gains `renamed` (set by
`VaultState::rename`) and `same` (set by `absorb` for a note read back as the index held it).
`plugin_events(&Changes)` is the whole translation. `after_changes` calls
`queue_plugin_events`; `deliver_plugin_events` runs a round on the background executor and
`finish_plugin_events` applies it in the main window and starts the next. `PluginEvents::wanted`
is read once when the plugins load, so with no listener a change costs one branch.

**The test guest** is built twice by `just plugin-guest`: `tests/guest.wasm` with its `events`
feature, a component of `plugin-events`, and `tests/guest-plain.wasm` without, a component of
`plugin` alone, which is what proves a component with no handler still loads. Its handler does
what a test asks by the file an event names (`Spin.md`, `Crash.md`, `Fail.md`, `Loop.md`,
`Meta.md`).

**Tests.** `crates/scoria-plugin/tests/host.rs` gains fourteen, each in a `tempfile::tempdir()`
vault: the order of a batch and a host call from the handler; the manifest's list as the
filter, and no list as no queue; the plain component loading, and refused once it lists events;
unknown, repeated and ungranted lists; the active-note grant; repeats as one event and 3,000
events as three calls; the 65,536 limit; the handler's own write not coming back (twice
reported, then somebody else's change arriving), the same through an editor; an error changing
nothing; a trap losing its batch and the plugin going on; the time limit; three strikes; and
the count kept in `data.json`. `workspace::tests::changes_become_obsidians_events_for_plugins`
checks the translation on a real rename with link rewrites, the watcher's report of it (no
events), and a write, a new note, an attachment and a deletion from outside.

**Driven.** A debug build in a private headless sway (pixman, its own `XDG_RUNTIME_DIR` and
`SCORIA_CONFIG_DIR`) over the control socket, on a scratch vault of two notes with the sample
plugin and the test guest (every event, `readVault` and `writeVault`) enabled; the test guest's
notice is the batch it was given, read back from `state.status`.

- On load each handler got `resolved`, and the sample wrote `{"notes": 2}`.
- A note written from outside: `create C.md, changed C.md, resolve C.md, resolved`, and the
  sample's count went to 3. Deleted from outside: `delete C.md, deleted C.md, resolved`.
- Typed into `A.md` in its editor: two seconds later, after "A.md saved", `modify A.md,
  changed A.md, resolve A.md, resolved`, the same four a write from outside gives.
- `Loop.md` written from outside: the guest appended its line once and was not called again.
  Then typed into in its editor: after the save the guest's line arrived as an edit in the
  editor, that edit was saved two seconds later, and the guest was not called for it. The first
  run of this showed a lone `resolved` delivered after each of the guest's own writes, which a
  handler that writes on `resolved` would have looped on; `next_batch` now drops it.
- `B.md` renamed with *Rename file* and its link updated: one batch, `rename B.md ->
  Renamed.md, modify A.md, changed Renamed.md, changed A.md, resolve Renamed.md, resolve A.md,
  resolved`, and nothing when the watcher reported the same files a moment later.
- 3,000 notes written into a new folder from outside: the guest got them in seven or eight
  calls of at most 1,024 events over about a second, and the sample's count read 3,003. The
  first run told the folder's first files as `modify` with no `create`: a file in a new folder
  reaches `absorb` twice, added by the folder's walk and modified by its own path, and the last
  one won. An arrival now stays an arrival, which also means links to such a note are resolved
  in that batch (`reresolve` used to be skipped for it). While the burst was absorbed a `state`
  round trip over the socket took 7.4 ms at the median and 134 to 345 ms at worst over three
  runs, against 5.9 ms and 105 ms with no plugin enabled; a debug build on a machine other
  builds were loading, so the worst cases are not attributed.

Not checked: a release build's timings, Windows and macOS, a vault of 20,000 notes, two plugins
writing in answer to each other, and a handler's edit refused because its note was typed into
(the rule is in `finish_plugin_events`; nothing drives a keystroke into the 100 ms a handler
may run).

**Review, 2026-12-24.** A second reading of the change, with the app driven the same way, found
three things and fixed them.

- *A handler was shown an open note as it was before the change it was told of.*
  `after_changes` queued the events and started the delivery before it let the editors take the
  change in, and a delivery copies the open notes when it starts. Driven: `Loop.md` open in
  source mode and written as `two` by another program; the guest was told `modify Loop.md`, read
  `one` (the editor's text), and its edit was refused as stale, so nothing was appended where the
  same write to a note that was not open got its line. The own-write check read the same stale
  copy, so within 60 s of a handler's edit to an open note it would also have taken another
  program's write to that note for the handler's own. `queue_plugin_events` now defers the
  delivery to the end of the update (`cx.defer`); driven again, the editor held `two` and the
  guest's line, saved once, and the guest was not called for it. No test holds this: nothing in
  the crate drives a `Workspace` without a window.
- *A plugin that lists `resolved` alone and writes on it was called by each of its writes.* The
  echo was known by the `modify`, `changed` and `resolve` before the `resolved`, which were never
  queued for a plugin that does not list them. `queue_events` now queues them for a file the
  plugin's handler wrote, and `next_batch` drops them after the check
  (`a_handler_that_writes_on_resolved_alone_is_not_called_by_its_own_write`; the test guest
  appends to `Stamp.md` on `resolved` when the vault has one).
- *A palette opened during a delivery listed no plugin command.* `Workspace::can_run` took the
  runtime with `try_lock` and, when a handler held it, went on to answer as for a command of
  Scoria's own, which is no. It was written when everything ran on the UI thread and the lock
  could only be busy from inside itself. It waits now (`SharedPlugins::can_run`,
  `a_plugin_commands_check_waits_for_a_handler_rather_than_hide_the_command`).

Two tests were added for what was only held by hand. 
`the_hosts_events_are_the_worlds_in_its_order_and_under_its_name` reads `wit/plugin.wit` and holds `EVENT_NAMES`, the order of `Event`'s
cases and the export's name with its version against it: before, a case moved in the WIT with
`guest.wasm` not rebuilt passed every test. 
`a_note_in_a_new_folder_is_one_arrival_and_its_links_are_resolved` holds the change to `absorb` with no plugin in it.

*The latency.* The UI thread never waits for the runtime in this path: `state` does not take
the lock, and the three places the window touches the events (`queue_plugin_events`,
`deliver_plugin_events`, `finish_plugin_events`) measured 0 to 2 ms each in a release build with
timers in them. What a delivery costs the window is drawing: every round ends in
`finish_plugin_events` with a notice in the status bar and `cx.notify()`, so the whole workspace
is laid out and painted once a round. One 3,000-note burst was 16 to 23 calls of
`Workspace::render` with the test guest enabled against 2 to 5 without, 1.3 to 1.7 s of
`render` against 0.1 to 0.2 s (release, software rendering in the headless sway, the machine
heavily loaded by other builds, so the absolute numbers are high; three bursts each way). On the
same machine once idle the debug build answered `state` in 1.4 ms at the median and 74 to 215 ms
at worst over six bursts with the guest enabled. A plugin that posts no notice still pays the
`cx.notify()` of each round; skipping it when a round changed nothing on screen is the obvious
saving and is not made here.

*Seen and not explained.* Twice, with the machine at a load average of 150 to 900, the debug
build stopped answering the socket during the second or third burst, every thread asleep and
its CPU time standing still; it could not be attached to (ptrace is restricted to ancestors
here, and gdb started as the parent died of an internal error on `thread apply all bt`). Six
bursts on the machine once idle, four with the app pinned to two cores that eight busy loops also
wanted, and eight pinned to one core with sixty did not bring it back, and it was not tried with
no plugin enabled, so it is not known to be the events' doing.
`cargo test --workspace` under the same load failed 7 runs of 30 in `scoria-plugin`'s
`tests/host.rs`, always in tests that were there before events (`a_large_note_is_within_the_budget`
five times, `a_command_that_traps_leaves_the_others_running`,
`a_check_that_never_answers_hides_its_command_only`): the budgets are wall-clock ticks, and a
thread kept off the CPU for 10 or 100 ms runs out of them. The same is true of a handler in
the app, where three such deliveries in a row switch it off: pinned to the one starved core the
app reported "the event handler ran past its time limit" for the test guest, whose handler only
posts a notice.

**After the review, 2026-12-24.** The five things the review left, in the order they mattered.

*The hang.* It is not the plugins', and it is older than they are: three locks of the index
taken in two orders, with a change being taken in between. It was caught the way it was first
seen, a debug build kept from the review on the scratch vault with `Loop.md` open and the test
guest enabled, 3,000-note bursts with `state` asked over the socket, while
`stress-ng --cpu 500` loaded all 128 cores (load average 500 to 590): the second burst never
came back. The app was started as the child of a shell that turns itself into `eu-stack` when a
file appears (ptrace is restricted to ancestors here), and that gave every thread's stack.
Three threads are not idle:

- a background worker in `VaultState::absorb` (from `apply`, from `files_changed`), inside
  `RwLock::write` of the texts: it holds the cache for writing, taken on the line before;
- a background worker in `mention_sections` (from `compute_mentions`, the unlinked mentions
  of the open note, started again after each batch of changes), inside `RwLock::read` of the
  cache: it holds the texts for reading, taken on the line before;
- the main thread in `VaultState::texts`, from `search::describe`, from `Workspace::describe`,
  from the control socket's `state`: the standard library's lock keeps a new reader behind a
  writer that is waiting, so it waits behind `absorb`, and with it the window.

Each of the two workers holds what the other wants; no handler, no runtime lock and no
`can_run` is in it (the review's change of `can_run` from `try_lock` to a wait is not the
cause, and neither is the delivery: nothing holds the runtime while it waits for the window).
The two acquisitions are a line apart in both functions, which is why it takes a machine where
a thread is kept off the CPU between two lines; and the same waiting-writer rule makes a wider
door, which the test goes through: the window holds the cache while it draws, `absorb` queues
behind it, the mentions take the texts and then wait behind `absorb` for the cache, the window
lets go, and `absorb` has the cache and waits for the texts for good. A probe that recorded,
per thread, which index lock was held when another was asked for found the orders in one driven
session: `absorb` cache then texts; the mentions texts then cache; the graph's build cache,
files, texts; the switcher and `set_state` files then cache; `refresh_panes` cache then texts.
Turned into a check that panics in tests it found eight more places in the test suite alone
(`rename`, `rename_preview`, `merge_files`, `extract_links`, `merge_link_counts`, the search,
the bases' rows, which read the file list twice), so putting the readers in one order was not
the fix: there are too many, and the next one written would be the next hang.

The fix is in the locks (`IndexLock`, `VaultState::index_mut`), in two rules that make every
order safe. The three are `parking_lot` locks read with `read_recursive`, which does not wait
behind a writer that is itself still waiting; and the one writer that takes two of them, the
cache and the texts together, never holds one while it waits for the other: it tries the
second, and if that is busy gives the first back and waits for the busy one instead. So a
thread that holds one of these locks can always finish: a reader is only ever stopped by a
writer that has everything it needs, and a writer waits holding nothing. What a writer pays is
waiting for as long as reads overlap, which the window's reads, each a few lines long, do not.
The runtime's lock joins this without a rule of its own: a handler's host calls read the index
under it, and reads now always end, so the window's wait in `can_run` (and in a command, and
in `rebuild_commands`) is one handler's time limit and its disk writes at most, with nothing
in that time waiting for the window. `a_change_taken_in_between_two_readers_stops_neither`
holds it without a plugin: a reader holds one lock, a change arrives and waits, readers in the
mentions', the graph's and the switcher's orders start behind it, the first reader lets go,
and all of them and the change must come back; once for each of the three locks held first.
On the code before the fix it stops at the first ("a reader never came back (cache held)",
after its 20 s). Driven again under the same load: the review's build with no plugin enabled stopped in its
third burst, the main thread in the same `texts` from `describe` (the run's own deadline cut
the dump short, so the two workers are not in it), which with the two functions being as they
are on `main` says the hang is older than this branch; and the fixed build, test guest enabled,
went through twenty bursts. Before the load was whole-machine the review's build had gone
through forty bursts pinned to two cores that ten busy loops also wanted: a starved core is not
enough, the threads have to be taken off the CPU independently of each other.

*A round of events outlived its runtime.* `SharedPlugins` now keeps the count of runtimes
beside the runtime, changed only in `replace` with the lock held, and
`SharedPlugins::deliver(generation, waiting, context)` is the whole background round: each time
it takes the lock it reads the count first and stops if another runtime is there, before it
queues an event, calls a handler or lets one write. `PluginEvents::generation` is gone, the
window asks the same count. `a_round_of_events_stops_when_it_finds_another_runtime_loaded`
loads the test guest (`modify`, `writeVault`) and tells it `Loop.md` changed, which makes it
append a line: with the plugins loaded again before the round, and loaded again while the
round waits for the lock, nothing is written and nothing is queued for the new runtime; for the
runtime that is loaded the line is written; and a closed vault is another runtime too.

*Coalescing lost the last state.* `Inbox::queued`, the set of everything waiting, is now
`Inbox::latest`, the last event waiting in each history of each file (`Strand`: the file, its
record, its links; the vault's one `resolved`) with the number it was queued under, so taking
an older equal event out of the queue does not forget the newer one. An event is skipped only
when it equals that last one; a `rename` is never skipped and clears both its names. The bound
is as it was. `the_last_event_waiting_about_a_file_is_what_last_happened_to_it`: `create`,
`delete`, `create` of one note with its `changed`, `deleted`, `changed`, and repeats of the
last, arrive as those six; a `changed` between two `modify` leaves one `modify`; a file moved
there, back and there again is three moves; and 40,000 turns of `create`, `delete` of one file
stop at 65,536 waiting.

*The window was drawn once a round.* `finish_plugin_events` no longer ends in `cx.notify()`:
`report` and an editor's edit ask for the draw themselves. Measured with an instrumented
release build (a line per `Workspace::render` and per round, and a switch to put the old
`notify` back) in the private headless sway, three 3,000-note bursts into a fresh vault each
way, the machine at a load average of 17 to 40. The plugin is the sample, built for that
binary and listening for all eight events, which is nine rounds a burst and a notice only in
the one where its count moved:

| | renders per burst | time in `render` |
|---|---|---|
| no plugin | 4, 4, 2 | 73, 195, 181 ms |
| the sample, a draw every round (before) | 14, 11, 13 | 337, 621, 1,321 ms |
| the sample, a draw when something is shown (after) | 5, 4, 3 | 124, 231, 276 ms |

The test guest posts a notice from every call, so each of its rounds still draws: that is the
notice being shown, not the round. A plugin that lists one event and is not called at all
(`delete`, during a burst of creations) makes one or two rounds a burst, too few to measure.

*Lost events are said.* The world's `event` gains a ninth case, `rescan`, after `resolved`;
`Event::Rescan` in the host, in the same place (the order test now holds the eight a manifest
may list and the ninth after them against the WIT, and has the built guest take all nine).
`Inbox::rescan` is set when an event is dropped at the limit and when a call traps or runs out
of time, and `next_batch` puts `Event::Rescan` first in the next batch, alone if nothing else
may be handed over; `pending_events` counts a plugin that is owed one, so the round after a
trap delivers it. It is not in `EVENT_NAMES`, so a manifest that lists it is refused like any
unknown name. `a_handler_is_told_to_look_again_after_events_were_lost`, and the tests of the
limit, the trap and the time limit now read it in the guest's notice. `guest.wasm` is rebuilt
(`guest-plain.wasm` came out byte for byte the same); the sample treats `rescan` as it treats
`resolved`, since it counts the vault on every call.

Left: the budgets are still wall-clock ticks, which is another branch's work; two plugins
answering each other's writes are still not bounded; a `readActiveNote` plugin is still told
the active note's old path in a `rename`; a `resolved` owed to somebody else's change is still
dropped when everything else in its batch is the plugin's own echo; and `resolved` keeps the
place of the first one waiting, so a batch built from several changes may not end in it. The
probe that found the lock orders is not in the tree: as a check in debug builds it fails
twenty-two tests on orders that the two rules above make harmless.

### Settings tabs and events together, 2026-12-24

The two sections above were written on two branches, each from `main`, and say "the first thing
after the milestone" each for its own. This is their merge: the settings branch with the events
branch merged into it, so that whoever merges the second of the two has it done. The reasons
are in [[Plugin SDK#Built so far]], "The two together"; the rules in
[[Specification#Scoria plugins (experimental)]], "A tab and events together".

**The conflicts** were thirteen files, all of them both branches adding at the same place: the
host's `instantiate`, `Loaded` and `restart` (it now returns a `Started` with both lookups, the
tab's and the handler's), its constants and imports; the test guest and its build; the host
tests; `load_native_plugins` in the workspace, which ends by handing the tabs to Settings and
then starting a delivery; the sample; and the notes. `git rerere` replayed a trial merge made
against an older events branch for four of them.

**By hand, where no conflict asked:**

- `world plugin-events-settings` at the end of `wit/plugin.wit`.
- `Runtime::deliver_events` starts a stopped plugin before it calls the handler
  (`Loaded::started`) and takes the handler of the instance that is then running: the one it
  held was the old instance's and cannot be called in the new store. A plugin that cannot
  be started has lost the batch (`Loaded::strike`, which the trap's path now shares): a strike
  and `rescan` owed. Without that the workspace's "more events wait" kept asking for a round
  that could deliver nothing.
- The events branch's host tests on the settings branch's clock. They loaded with
  `Runtime::load`, whose ticker the other tests no longer have; they use `load` now. The
  handler that never returns is inside `ticking`, or it never ends. The flood's "three calls,
  each within a command's limit" had been a five-second wall-clock bound over all three, which
  says nothing with no tick to stop a call: each call's processor time is now held under 95 ms,
  as the large note's is. The two tests of `SharedPlugins` in the app loaded with the ticker
  too, and load by hand now.
- The sample keeps one struct, `Options`, with the handler's `notes` in it; the events branch's
  `Data` struct, which wrote two keys and would have dropped the settings, is gone.
- The test guest is built four ways, not two: `events` and `settings` are separate cargo
  features, and `just plugin-guest` writes `guest.wasm` (both, the new world),
  `guest-events.wasm`, `guest-settings.wasm` and `guest-plain.wasm` (neither).
  `guest-plain.wasm` is the events branch's file, byte for byte: its source did not change, and
  a rebuild gives the same size and other bytes, as its builds always have. `guest-0.8.wasm` is
  untouched. The guest's handler used to write `{"events":N}` over `data.json`, which is where
  its tab keeps its settings; it now sets that key in the object that is there, and the tab
  keeps the key when it writes.
- `Runtime::fail_restarts` (hidden, for tests) makes a plugin's restarts fail. A restart fails
  in earnest when start-up misses its ticks, which a test can make likely with `ticking` and
  cannot make certain.

**Tests added.** Host, in `tests/host.rs`:
`a_plugin_with_both_exports_has_its_tab_and_hears_its_events` (a change queues nothing and
calls no handler; the count and the settings in one `data.json`; events waiting through a
`display`, a `change` and a change that traps; the tab after a handler's trap),
`a_component_may_have_one_of_the_two_exports_or_neither` (the four builds and the 0.8 guest,
each with and without events listed),
`a_plugin_that_will_not_start_loses_its_batches_and_then_its_events` (strikes, `rescan`, the
other ways in, the three that end it, commands and tab back afterwards) and
`the_world_with_both_exports_is_in_the_wit`; a unit test of `Permissions::grants` with both.
App: `a_settings_tab_is_asked_of_the_runtime_that_is_loaded` (a round of the old generation
dropped, a change checked against the new runtime's rows, the watcher's report of `data.json`
no event, the vault closed).

**Checked.** `cargo test --workspace`, `cargo fmt --all`, `cargo clippy --workspace
--all-targets`, `cargo build --locked -p scoria` and `cargo check -p scoria
--no-default-features`: clean; 61 host tests and 11 unit tests in `scoria-plugin`, 900 in the
app. The host's test file and the app's four plugin tests 100 times each under
`stress-ng --cpu 256` on 128 cores with other builds beside it (load average 450 to 700): no
failure in either.

**Driven.** The debug build in a private headless sway over the control socket, on a scratch
vault of two notes with today's sample and the test guest enabled (every event, `readVault`,
`writeVault`, `pluginData`).

- At load each handler got `resolved`; the sample wrote its options at their defaults with
  `"notes": 2`, the guest `{"events":1}`.
- A note written from outside: `create C.md, changed C.md, resolve C.md, resolved`, the
  sample's count 3 and the guest's 5. Deleted: `delete C.md, deleted C.md, resolved`, 2 and 8.
- Settings opened: both plugins under the Community plugins heading. On the sample's tab,
  *Show reading time* clicked: `"readingTime": true` in `data.json` with `"notes": 2` still
  beside it, the *Reading speed* slider listed, and the guest's count still 8, so nobody was
  called for the save.
- With Settings still up, a note written from outside: the four events, the guest's count 12,
  the sample's `"notes": 3` and its `"readingTime": true` kept.
- Started again with `--settings example-plugin`: the tab with the toggle on.
- The sample built from tag `v0.8.2`'s source and world, under another id, enabled alone: no
  notice at load, three commands, *Count words* and *Count words in the vault* run
  (`{"lastTotal": 6}` written), `--settings` with its id opens Community plugins, and a note
  written from outside calls nothing.

**Not checked, not built.** A control other than a toggle in the running app since the merge;
Settings in its own window; a handler's trap with Settings open, in the app; Windows and
macOS. A tab is not asked again when the plugin's handler saves `data.json` while Settings is
up. The budgets are still the wall clock's in the app ([[Plugin SDK#Open questions]], Budgets
in whose time), and the versioning question has changed shape ([[Plugin SDK#Open questions]],
Versioning): three worlds for two additions is the last step that way.

### Claimed fences in Live Preview, 2026-12-24

Milestone step 3's last gap: a fence a plugin's code-block processor claims
was rendered in the reading view and in exports and left as source lines in
Live Preview. It is now one of Live Preview's block widgets
([[Specification#Scoria plugins (experimental)]]).

- `reading::build_widgets` asks `fence_widget` for each top-level fence and
  each fence in a list item: the builder's own `processed` first, then
  whether the fence is Mermaid. A fence that comes back `RBlock::Processed`
  or `RBlock::ProcessorError` is a widget over the fence's lines. Nothing
  else is new in the model: it is the block the reading view builds, from the
  runtime's cache of answers, so a note open in both views calls the plugin
  once per block.
- In the editor such a widget gets the *Edit this block* button the Mermaid
  widget has. Folding while no selection touches the lines, the source coming
  back when one does, the measured height and the scroll corrections are what
  every widget already had.
- The call is made where the widgets are built, in `request_parse`'s task on
  the background executor. One parse runs at a time, so a processor that
  takes its whole budget (twenty 5 ms ticks) holds back that parse's
  highlights and widgets by as much and the typed text by nothing. While the
  caret is inside a claimed fence each parse still calls the plugin with the
  block as it then reads, so the widget is ready when the caret leaves; the
  512 kept answers fill with those intermediate blocks and are dropped
  together when full.
- `Builder::processed` now takes the fence's content as written and puts
  `\n` endings on it itself, since both callers need that.
- **Probed afterwards in Obsidian 1.15.1** with a throwaway community plugin
  (`tools/obsidian-probe/plugin-fences-live.mjs`, its `main.js` written into
  the scratch vault and switched on through the trust modal's "Trust author
  and enable plugins"; [[Specification#Observed plugin code blocks in Live Preview, Obsidian 1.15.1]]).
  A plugin's block is Mermaid's widget, as assumed: the same classes, the
  same button at the same place, source lines whenever the caret is on any
  of the fence's lines, never a widget in Source mode. Mermaid's widget was
  checked beside it and the two agree in every row. Three things the first
  build had from the other widgets were wrong, for Mermaid too, and are
  fixed: a click on the widget leaves the caret alone (it had put the caret
  in the block) and a link in it is followed, so both blocks now keep their
  clicks as an embed does; the button selects the fence's content, head at
  its start, rather than putting the caret on the opening fence; and a fence
  in a list item is a widget (only one under a quote stays lines), so
  `nested_widgets` now takes fences in lists and is told when it is under a
  quote. A callout draws the fence inside its own widget, which Scoria
  already did.
- Two differences are kept. A throwing processor in Obsidian leaves the
  source as a plain code block in Live Preview and an empty
  `block-language-*` div in the reading view, and raises "Encountered an
  error while rendering code block."; Scoria draws its message over the
  source in both and raises no notice, which is the plugin host's error
  report. And Obsidian calls nothing while the caret is inside the block and
  once when it leaves, where Scoria calls the plugin at each parse (above);
  matching it would take a reparse on caret movement.
- Tests: `live_preview_makes_a_claimed_fence_a_widget` and
  `live_preview_renders_a_fence_in_a_list_item_and_not_in_a_quote` in
  `reading::model`. The editor's fold, its click and the button's selection
  have no test of their own: the editor has no harness for painted widgets.
- Seen once in the app: a debug build in a headless sway, the test guest
  (`crates/scoria-plugin/tests/guest.wasm`) enabled in a scratch vault and
  the caret moved over the control socket's `set_selection`. With the caret
  outside, the `test-list` fence was its list and the `test-fail` fence its
  message over its source, each with the button; with the caret inside the
  first, its four source lines; after typing a letter there and leaving, the
  list with the letter in it. The button and a click on the widget were not
  pressed.
- **Run in the app after the probe's fixes**: a debug build in a private
  headless sway, the test guest enabled in a scratch vault whose note holds a
  `test-list` fence (its lines `[[Target]]` and `https://example.com` become
  links in the list the guest returns), a Mermaid fence, both again in list
  items, a `test-list` fence in a quote, a callout, a math block and an embed.
  Driven over the control socket, the widgets found through the state dump's
  new `widgets` (above, [[#Control socket and MCP server, 2026-10-19]]), and
  every click sent as `mouse` down, a frame, then up: gpui's `InteractiveText`
  registers its mouse-up listener only in the frame painted after the press,
  so `click`, which sends both in one go, never follows a link in rendered
  text (a second `click` then followed the first one's link). For the plugin
  block and the Mermaid diagram, top level and in a list item: a click off a
  link left caret and widget as they were; the button selected the content,
  head at its start; the caret on each of the fence's lines brought its source
  back; the quote's fence stayed lines. The internal link opened `Target.md`
  in the same tab, the external one left note and caret alone and reached the
  URL opener (an `xdg-open` stand-in on the app's `PATH`, so nothing left the
  sandbox). Clicks on the callout, the math block, the embed and a plain line
  put the caret where a build of `main` puts it.
- Two things were wrong and are fixed. **Ctrl+click on a link in a widget
  opened it in the same tab**: the editor's link handler for its widgets never
  looked at the modifiers. It now opens a new tab on Mod+click as the reading
  view's does, for an embed's links as well as a plugin block's. **A fence in
  a list item stood beside its indent**, the widget moved right by it, where
  Obsidian keeps the indent as a line of its own above the widget. Now a
  rendered fence with anything before its backticks gets that line (a bullet
  on it when the fence follows the marker) and the widget below it takes the
  column's width; a click on that line opens the source, as a caret on any of
  the fence's lines does. The widget's left edge at the column's is the
  CodeMirror layout (a block widget is no `cm-line`, so no list indent), not a
  measurement: the probe recorded lines and classes, no boxes.

### Menu rows and suggest modals, 2026-12-24

The third item after the milestone, "suggest and menus": a plugin adds rows
to the file menu and the editor's menu (Obsidian's `file-menu` and
`editor-menu`), and a command, a row or a choice opens a suggest modal
(`FuzzySuggestModal`) that Scoria draws in its chooser. The rules are in
[[Specification#Scoria plugins (experimental)]], the reasons in
[[Plugin SDK#Built so far]].

- **WIT.** Two interfaces of their own, each optional and looked up in the
  component as `settings` is: `menus` (exported: `items(target)` and
  `click(target, id)`, a `target` being `file(path, folder)` or
  `editor(path, selection, from, to)`, a row a `menu-item` of `id`, `title`,
  `icon`, `section`, `disabled`, `checked`), and the pair `suggest` (imported:
  `open(modal)`) and `suggest-handler` (exported: `choose(modal, item)`). The
  linker offers `suggest` to every component; one that does not import it is
  linked as before. Two worlds, `plugin-menus` and `plugin-suggest`, one per
  addition and no combinations: see the decision below.
- **Host.** `Runtime::menu_items(target, context)` asks every plugin that
  exports `menus` and may read the target, in plugin-id order, each under a
  check's two ticks, in a new read-only phase (`vault.modify`, `data.save`
  and `suggest.open` refused, notices dropped); the answer is checked (at
  most 16 rows, ids as a tab's, one-line titles of 128 bytes, icon and
  section names of lowercase letters, digits and `-`), and kept per plugin
  for `Runtime::click`, which refuses a row of another menu, a row not
  answered, a disabled row, and a second click on the same menu. A trap or
  missed budget is a strike; three menus in a row and the plugin is asked
  about no more until reloaded (its commands go on). A click and a choice run
  through one new `Loaded::command_call`, a command's run in all but name.
  `suggest.open` is answered in the command phase only, so the event handler,
  which used to run as `Phase::Command`, now has `Phase::Events` (the same
  rights, no modal). A modal is checked (an id as a row's, items of 1 to 1,024
  bytes of one line, ids unique, at most 10,000) and kept as `Outcome::suggest`,
  and the host remembers the open modal's id and item ids for `Runtime::choose`;
  `Runtime::close_suggest` forgets it.
- **App.** `file_menu::Menu` has `plugin_rows`, and `Menu::items()` merges
  them with the target's rows (`with_plugin_rows`): a row naming a section the
  menu draws goes at that section's end, every other row after the menu's
  own rows in a section per name. `Pick::Plugin(ix)` names the row; the
  render closures capture the rows, since the menu is closed before a pick
  is handled. The workspace asks as it opens each of its file menus (`Row`,
  `Search`, `View`/`Note`, `Tab`, `Linked`) and the editor's, the latter
  with the editor's note and its selection after the right click placed the
  caret; the Files view emits `MenuOpened` and is handed its rows back
  (`set_plugin_rows`), and a click comes back as `ExplorerEvent::PluginRow`.
  `plugin_menu_target` is the one mapping from a menu to what a plugin is
  told. The Bookmarks pane's menu is its own and asks nobody yet. A row's
  icon is drawn only if the app bundles it (`assets::bundled_icon`, which
  also takes Obsidian's `lucide-` prefix). The chooser has a
  `PluginSuggest` purpose: the items' texts are its rows, a pick names the
  item id, Escape forgets the modal. Commands, rows and choices now share
  `finish_plugin_call` and `plugin_context`.
- **Decision taken ahead of the maintainer: no world per combination.** The
  [[Plugin SDK#Open questions]] entry on versioning asked what a guest names
  before a third addition is written; this is the third and fourth. Taken:
  candidate (c), one world per addition in the package, and a plugin that
  wants more than one writes its own world (candidate (a)). The test guest
  and the sample do so, inline in `wit_bindgen::generate!` with `path`
  pointing at the package, which needs `generate_all` for the macro to bind
  another package's interfaces; no `deps` folder is needed for a Rust guest.
  `plugin-events-settings` stays, since 0.8.x plugins may name it. Easy to
  reverse before a release: the host never names a world.
- **Test guest.** A third feature, `menus` (with the other two), builds
  `guest.wasm` with all four additions in a world the guest writes itself;
  `guest-events`, `guest-settings` and `guest-plain` are as before, with the
  three new commands (`pick-note`, `suggest-twice`, `suggest-bad`) listed and
  answered "unknown" where there is no modal. `guest-0.8.wasm` is untouched.
- **Sample.** A *Count words* row in a note's file menu, a *Count words in
  selection* row in the editor's menu over a selection, and *Count words in a
  note...*, which lists the vault's notes in a suggest modal. Built with the
  README's commands and loaded in a throwaway host test: its rows, its click,
  the modal and the choice answered as written. The manifest asks for
  nothing new.
- **Not built.** Rows in the Bookmarks pane's menu and in the Files view's
  empty space; submenus (`setSubmenu`), `setWarning`, a row's own
  `setIsLabel`; `editor-menu` over a link also raising `file-menu` (unprobed
  in Obsidian); `SuggestModal.getSuggestions(query)` called per keystroke,
  `renderSuggestion`, `setInstructions`, `onClose`, and `selectSuggestion`'s
  modifier keys; `registerEditorSuggest`, which is a trigger while typing and
  a different shape (a keystroke's budget, the editor's popup), left for its
  own item.
- **Unprobed in Obsidian.** Where a plugin's row lands among the menu's own
  (Scoria puts its own first), the order plugins' rows come in (Scoria: by
  plugin id, Obsidian presumably by load order), which selection
  `editor-menu`'s `editor.getSelection()` returns after a right click outside
  one (Scoria: what survived the click), and whether `file-menu` fires for the
  vault root, the Files view's empty space or a link in the editor.
- Tests: in `crates/scoria-plugin/tests/host.rs`, from
  `a_plugin_adds_rows_to_a_file_menu_and_is_told_which_was_clicked` to
  `the_menus_and_suggest_worlds_are_in_the_wit` (nine); unit tests of the row
  and modal checks and of the phases in `src/lib.rs`; in the app,
  `plugin_rows_go_into_their_section_or_after_the_menu` (`file_menu`),
  `a_menu_is_a_file_a_folder_or_the_editor_to_a_plugin` (`workspace`) and
  `a_bundled_icon_is_found_by_its_name` (`assets`). The menu drawn with the
  rows, the click through gpui and the chooser were not run in the app.
- **After an independent review** (a second agent reading the diff, nothing
  serious found), five small fixes: the Files view's menu and the workspace's
  keep what they were opened on apart (`explorer_plugin_menu` beside
  `plugin_menu`), so a click in one is never told the other's target; a
  click whose menu is gone (the plugins loaded again) says so instead of
  doing nothing; an editor with no file asks nobody; a restart forgets the
  menu answer and the open modal, so a click or choice is never handed to an
  instance that did not see them (tested in
  `a_click_is_checked_against_the_rows_of_that_menu`); and `close_modal`
  forgets a plugin's modal as Escape does.
- **Second review, and run in the app.** An adversarial review of the diff,
  then the debug build in private headless sways (pixman, scale 1), driven
  over the control socket with every click sent as `mouse` down and up a
  frame apart, screenshots by grim. Scratch vaults: the sample built with its
  README's commands and enabled; the test guest (`guest.wasm`, `readVault`,
  then `writeVault` and `events: ["modify"]`); `guest-events.wasm` alone; and
  the same notes with no plugin.
  - *Seen working.* The sample's *Count words* row, with its `sigma` icon, at
    the end of the Files view's action section; clicked, the notice
    `Beta.md: 5 words`. The same row in the backlinks row's menu (clicked:
    `Beta.md`, the row's file, not the open `Alpha.md`), the tab's, the view
    header's and a reading-view link's (clicked: `Alpha.md`, the link's
    target). With `two three` selected, *Count words in selection* at the end
    of the editor menu's selection section (also from `editor:context-menu`),
    clicked: `Selection: 2 words`; a right click outside the selection moved
    the caret and the row was not offered. The test guest's rows: an unbundled
    icon drawn as none, *Disabled* greyed with its check and a click on it
    doing nothing, rows naming `danger` after Delete, a section of their own
    after the menu; its *Upper-case two three* row in the editor menu made
    `one TWO THREE four five` as an edit (dirty, Ctrl+Z restored it); its
    *Pick a note* row in the Files view's menu opened the modal with the
    query focused. *Count words in a note...* opened the chooser with the
    placeholder and the three notes; `gam` and Enter gave
    `Notes/Gamma.md: 1 words`; `zzz` showed `No notes match.` and Enter
    closed it with nothing told; Escape closed it with nothing told. A menu
    row whose plugin spins: 12 to 15 ms to open (5 without), the time-limit
    notice three times, the third saying it adds no more rows, then the menu
    as fast as with no plugin.
  - *Defect found and fixed: a menu waited for an event handler of a plugin
    that adds no rows.* `Workspace::plugin_rows` locked the runtime to ask
    `wants_menus()` whenever any plugin was enabled, and an event handler
    holds that lock on a background thread for up to its time limit (and a
    restart after a trap). With only `guest-events.wasm` enabled and its
    handler spinning on `Spin.md` every 400 ms, right clicks on a file took
    up to 132 ms to show the menu (p90 64 ms); `main` never touched the lock
    there. The workspace now keeps `plugin_menus`, whether a plugin loaded
    exports `menus`, read as the runtime is loaded, and opens every menu
    without the lock or the editor's selection being copied out when none
    does: the same run then took at most 9 ms. Tested where it can be, in
    the host: `wants_menus()` is false for a component without the export
    and after the three strikes.
  - *Measured.* Asking the sample for its rows costs 1.4 µs in a release
    build (6 to 8 µs in debug); a right click to a menu in the state dump
    took a 3 to 7 ms median over 30 to 40 clicks with the sample and without
    any plugin alike: the frame, not the plugin. With a plugin that has both
    rows and a handler, the wait that remains is by design (the palette's
    checks have it too): up to 73 ms seen behind a spinning handler. Worst
    case by the code: the handler under way (100 ms, plus a restart's 100 ms
    after a trap; `std::sync::Mutex` is not fair, so a delivery round of
    several plugins can keep it longer), then per plugin with rows two ticks
    (5 to 10 ms) plus a restart after a trap or miss, for three menus, plus
    any single host call (`vault.files()`, a 2 MiB read), which a time limit
    cannot interrupt.
  - *Not changed, for the maintainer.* A plugin whose rows are refused by the
    check is reported at every menu and never switched off (by design: no
    strike). An empty `empty-state-text` draws an empty line where Obsidian's
    default is presumably "No results found." (not probed). Lifting a guest's
    list into the host copies every string, so a hand-written component could
    answer many entries that alias one large string; that is true of
    `commands` and `display` already and was not tried here.

### What a plugin may hand the host, 2026-12-24

The two suspicions the second review of
[[#Menu rows and suggest modals, 2026-12-24]] left open, settled. The limits
are in [[Specification#Scoria plugins (experimental)]].

- **Host memory: real, up to four times the guest's limit.** wasmtime 48.0.11
  does cap what it lifts: `Store::set_hostcall_fuel`, one allowance per
  crossing (an export's answer, or one host call's arguments), taken for each
  string's bytes and each list's elements as they are copied. Its default is
  128 MiB, the host never set it, and a guest has 32 MiB. Measured with a
  guest of 24 MiB written by hand (`tests/lift/lift.wat`: lists whose entries
  all point at one 1 MiB string), as the most the calling thread had
  allocated during the call, in MiB:

  | crossing | asked for | before | after |
  | --- | --- | --- | --- |
  | `commands`, 64 names | 64 | 65 | 32, not loaded |
  | `code-blocks`, 64 languages | 64 | 64 | 31, not loaded |
  | `menus.items`, 100 rows | 100 | 101 | 32, trap |
  | `settings.display`, 64 rows | 64 | 65 | 32, trap |
  | `suggest.open`, 64 items | 64 | 65 | 32, trap |
  | `suggest.open`, 200 items | 200 | 128, trap | 32, trap |
  | `vault.modify`, path and text | 40 | 41 | 21, trap |
  | `data.save` | 20 | 21 | 21, refused |
  | `notice` | 20 | 21 | 21, dropped |

  The memory was given back when the call returned. A single string cannot
  outgrow the guest, so `data.save` and `notice` never could. An event
  handler has no list to answer with, but reaches the same imports. The copy
  is also time no epoch interrupts, on the window's thread for a menu: 100
  rows took 60 ms in a release build, and take 18 ms now, the restart
  included.
- **The bound** is that fuel, set to `MAX_MEMORY` (32 MiB, the same constant
  as the memory's limit) on every store, a restarted one's too. It is
  a trap, so everything a trap already does follows: the notice, the restart,
  a strike for a menu or a handler. The one number was preferred to a smaller
  one per export: the largest answer the limits allow, 10,000 suggestions of
  2 KiB, is 20 MiB, and a call under the bound but over a limit is still told
  which limit. wasmtime's error has no public type, so `stopped` knows it by
  its words; the tests fail if a new wasmtime changes them, and the user
  would then read wasmtime's. A guest whose strings are UTF-16 or Latin-1 is
  counted by its own bytes, which can be half as many as the host's.
- **An error's message was unbounded, and a code block's was kept.** The
  `string` of a `result<_, string>` had no limit of Scoria's: a 20 MiB one
  went to a notice whole, and `Runtime::process` keeps up to 512 answers, so
  ten such blocks held 201 MiB. It is cut to 4,096 bytes, a notice's limit
  (`message`), for `run`, `click`, `choose`, `change`, `handle` and
  `process`. A name refused by a check (a row's id, icon or section, a
  setting's id, a fence language) is quoted by its first 64 characters rather
  than whole (`quoted`).
- **Rows that fail the check are a strike.** They count with traps and
  missed budgets toward the three, a good answer between them starting the
  count again, and the third notice says the plugin adds no more menu rows
  until it is loaded again. This reverses "no strike: the plugin answered":
  what the count is for is a plugin that fails every menu, and the user
  cannot tell the two apart. The plugin is not started again for it, since
  its instance is sound.
- **The same in events and settings.** A settings tab that fails its check
  shows the reason in the tab, when Settings opens and after a change; it
  posts no notice, so nothing nags and nothing is counted. An event handler
  has no answer to check. One that returns an error of its own is reported at
  every delivery and is no strike, as before: the message is the plugin's to
  the user. For the maintainer, since it can nag as the rows did.
- **Not changed, seen on the way.** wasmtime applies the 32 MiB to each
  linear memory, and a store may have 16, so by its documentation a component
  of several modules may have 512 MiB; that wants a limiter of the host's own
  that adds them up. The changes a call stages (`vault.modify`, 2 MiB a file)
  have no total, only the time limit and the number of files the vault has.
  The code blocks kept (512) may hold 2 MiB of Markdown each. None was tried.
- Tests: `crates/scoria-plugin/tests/lift.rs` (four, with an allocator that
  counts), `rows_that_cannot_be_drawn_three_menus_in_a_row_end_it` in
  `tests/host.rs`, `what_a_plugin_said_is_cut_before_it_is_repeated` in
  `src/lib.rs`. With the fuel, the strike and the cut taken out again, each
  failed but `what_is_under_the_bound_is_refused_by_its_own_limit`, which
  says what must not change. `lift.wasm` is built by `jig plugin-guest`, which
  left the other guests byte for byte as they were. Not run in the app.

### What a plugin may hold in all, 2026-12-25

The four gaps [[#What a plugin may hand the host, 2026-12-24]] saw on the way
and left, each made to happen before it was closed. All four were real. The
limits are in [[Specification#Scoria plugins (experimental)]], their constants
together at the top of `crates/scoria-plugin/src/lib.rs`.

- **Memory was per memory.** The test guest with twelve modules added, each
  with a memory of 31 MiB, loaded: 372 MiB. wasmtime's `StoreLimits` holds
  each memory and each table to a limit, and only their number in all.
  `Limits`, a `ResourceLimiter` of the host's own, adds up what it grants:
  `MAX_MEMORY`, 32 MiB, is now for the plugin, tables included at a pointer
  an entry (sixteen of 10,000 were 1.2 MiB more). The number of memories,
  tables and instances (16) and a table's entries (10,000) are as they were.
  Growth past a memory's own maximum is refused by the limiter, before it is
  counted; wasmtime's `memory_grow_failed` is not used to give anything back,
  since it is also called for growth the limiter was never asked about, which
  a guest could use to be credited what it holds. While a plugin is started
  again after a trap its old instance is still there, so for that moment the
  two may have 64 MiB between them.
- **Staged changes had no total.** A guest changing 40 files to 2 MiB each in
  one command had all 80 MiB written. `MAX_STAGED` is 64 MiB of what the host
  holds for the changes: the new texts, and the texts of the files they
  replace, kept to be compared before the write (now shared with the call's
  record of what it read, no longer a second copy). So one call may rewrite
  32 MiB of notes, more than fits its 100 ms with the reading of them.
  Refusing the one change was not enough: a plugin that ignores the answer
  and returns `ok` would leave the vault half changed. The call fails whole
  (`answered`), its `data.json` and its modal too. `data.save` keeps one
  text of at most 2 MiB, the last, and needs no total.
- **Code blocks were kept by number alone.** 40 answers of 2 MiB held 81 MiB.
  `Blocks` keeps 512 and `MAX_PROCESSED_BYTES`, 32 MiB, sources, paths and
  answers together, and drops those longest unused, where at 512 the whole
  cache was emptied. Dropping one draws nothing: the plugin is asked only
  while a note's model is built, which its text, its settings or its opening
  brings about and an answer does not. A note of more than fits therefore
  costs a call for each block that did not fit at each build, and no loop. A
  block over 2 MiB is refused before the cache is looked at, and its source
  is no longer kept.
- **A handler's own errors were reported at every delivery.** The menus' rule
  fits by half. Three with no success between them and the third says that
  they are not shown again until the plugin is loaded again; but the plugin
  goes on hearing its events, where a menu's rows stop being asked for. A
  menu that fails has nothing to offer, while a handler that answers with an
  error was given its events and may be stopped by something passing: it is
  refused `vault.modify` of a note in reading view, and three saves with such
  a note open would have ended it for the session. The silence is not lifted
  by a success, or a handler that fails three times in four would nag still.
  An error no longer starts the count of traps again either: a handler that
  trapped and failed by turns would have been neither switched off nor quiet.
- **Not changed, seen on the way.** The files a call *reads* are kept until it
  returns, to tell a write over a file that has since changed, and have no
  total but its time limit. A handler that returns `ok` while the host cannot
  make its change (a read-only file) has that said at every delivery: each
  names a file that was not written, so none is hidden.
- Tests: `a_plugins_memories_have_one_limit_together` and
  `a_handler_that_keeps_failing_is_said_so_three_times` in `tests/host.rs`,
  `a_call_that_changes_too_much_in_all_changes_nothing` and
  `the_code_blocks_kept_are_bounded_in_bytes` in `tests/lift.rs`, each of
  which failed before, and three in `src/lib.rs` for the arithmetic.
  `lift.wat` learnt to change many files and to answer with many bytes; the
  other guests are untouched. The example plugin was built and its commands,
  fence, handler and tab run through the host over 300 notes of 20 KB, with
  the clock's ticks. Not run in the app.

### Workspace events, 2026-12-25

Obsidian's `workspace.on('file-open')` and `workspace.on('active-leaf-change')`, which
[[Plugin SDK]] had under "Events beyond the eight". Asked first
(`tools/obsidian-probe/workspace-events.mjs`, 1.15.1,
[[Specification#Observed workspace events, Obsidian 1.15.1]]), which corrected three
guesses: the leaf's event comes before the file's, it fires for a file opened in the
same tab, and a rename fires neither.

- **A second, optional interface**, `scoria:plugin/workspace-events@0.1.0`, with its own
  variant (`file-open`, `active-leaf-change`, `rescan`) and its own `handle`, in the
  world `plugin-workspace-events`. The `event` variant has shipped and a variant is
  closed, so two more cases would have failed every component with a handler, as
  `rescan` did. `apiVersion` stays 1, and
  `components_built_before_workspace_events_load_and_hear_theirs` loads the older
  guests, 0.8's included, and delivers their events while workspace events wait.
- **Listed in `scoria.events`** beside the eight (`WORKSPACE_EVENT_NAMES`); the host asks
  for the export only of a plugin that lists one of the two names. No capability is
  added: `readVault` hears all, `readActiveNote` the events naming the note active as
  they are delivered and those naming no file.
- **The same queue, budget and strikes** as the vault's events. Both kinds wait in the
  plugin's one queue in the order things happened, and a call takes a run of one kind
  for that kind's handler.
- **The app** compares the active leaf (group, tab, view type, file) with the one last
  told at each paint and queues the difference, so one gesture is one change. A tab has
  a session number, so another tab on the same file is another leaf; the told leaf
  follows a renamed file. A plugin is told the active leaf when it loads.
- **Not told**, where Obsidian tells: a sidebar pane's `active-leaf-change`, the second
  one after a file opened in a new tab, and a split's first.
- **A review** found no capability leak and two faults, fixed with tests. After the queue
  overflowed, older workspace events were still delivered behind the `rescan`, leaving a
  handler with a leaf no longer active as the latest word: a dropped workspace event
  now discards the waiting ones. And the watcher cloned the active tab and its layout at
  every paint: it compares borrowed values and allocates only on a change.

**Driven** in the debug build over the control socket in a private headless sway, on a
scratch vault with `tests/guest-workspace.wasm`, which says every batch in a notice: a
note at launch, another in the same tab, a canvas, a new tab and a note in it, previous
and next tab, a split and its close, the graph, closing down to an empty tab, a new
note, the open note renamed (the vault's `rename` and nothing else) and deleted, each in
the order and shape the probe recorded. The sample counts a note's words as it becomes
the active one, with *Count when a note opens* on. **Not driven:** popout windows, a real
mouse on the tab strip.

### Links a plugin answers, and a plugin whose folder is gone, 2026-12-25

**`obsidian://` links**, Obsidian's `registerObsidianProtocolHandler`, on top of
[[#Workspace events, 2026-12-25]] and looked up the same way. The limits and the words
are in [[Specification#Scoria plugins (experimental)]], "Links".

- **The manifest** lists the actions in `scoria.protocolHandlers`: at most 16, of
  lower-case ASCII letters, digits, `-` and `_`. An action of Obsidian's own stops the
  plugin loading. The interface is `scoria:plugin/protocol-handler@0.1.0`, in the world
  `plugin-protocol-handler`, with `handle(action, params)` taking a list of pairs
  where Obsidian hands an object. `apiVersion` and `world plugin` are unchanged.
- **A link is not the person's gesture**: a web page can open one. The parameters are
  bounded before the plugin sees them (64 of them, 64 KiB in all) and a link past a bound
  is refused whole. The person is asked before a link runs a plugin, in the open-link
  question's modal ("Run a plugin from this link?"), with the plugin, what its manifest
  grants, the action and every parameter shown, the keyboard starting on Cancel.
  Obsidian asks nothing. "Do not ask again for ... while this vault is open" is kept in
  memory only. One question at a time, and a link naming another vault is refused. The
  call is a command's: its budget, its strikes, the manifest's grants.
- **Two plugins, one action**: the first in the enabled list's order has it and the later
  one is not loaded, with a notice naming both.
- **A security review** found three faults, fixed with tests. Keys typed on into the
  question ran the plugin unseen: the question takes nothing but Cancel for its first
  second (`HOLD`), and each early key or click starts the second again. "Do not ask
  again" let a loop of links run the plugin without bound: the leave covers five links
  in any ten seconds (`UNASKED_LINKS`, `UNASKED_WINDOW`), and the next is asked about.
  And `obsidian://open?file=%aé` panicked the app, in the decoder that was there before
  and now feeds the parameters too.
- **The probe came after** (`tools/obsidian-probe/protocol-handlers.mjs`, 1.15.1): a second
  registration of one action throws and the first keeps it, registering `open` throws,
  with the first plugin off the second never takes the action over, and no question is
  asked. Scoria differs in the last two: a refused plugin takes the action once the
  owner is turned off.

**A plugin whose folder is gone.** Obsidian's Uninstall deletes the folder and leaves
Scoria's enabled list naming it. That was an error notice at every open and every toggle,
and no row in Settings to drop the id by. Such an id, one with no
`plugins/<id>/manifest.json`, is *missing* now (`Runtime::missing`): said once, the
saying remembered per machine outside the vault, and listed in Settings → Community
plugins under "Missing plugins" with its toggle on. Turning it off writes the enabled
list without it; Obsidian's `community-plugins.json` is not touched.

**Driven** in the debug build in a private headless sway: a link on the command line
raises the question at launch, one from a second `scoria` run is handed over and asked;
Run plugin gives the sample's count (`obsidian://example-count?path=<note>`), Cancel and
Escape run nothing; the bounds, another vault, an unknown action and hidden characters.
The missing plugin before and after, across two opens, and the toggle's write. **For the
maintainer**, under [[Plugin SDK#Open questions]]: asking at every link with a leave
that lasts the session, the reviewer's two numbers, the list of reserved actions, and
that a blind Enter or Space still cancels the question unseen.

## Spike gates

The [[Specification]] sets three gates before any reader or writer work starts.

| Gate | Target | Status |
| --- | --- | --- |
| Editor prototype | 50k-line note with wikilink and heading decorations | passed, see below |
| Parser conformance | 1000-note HTML diff corpus at 99 percent | passed: 1007/1009 notes against Obsidian 1.13.7, plus CommonMark 652/652 |
| Index performance | 20k-file vault indexed cold in under 2 s | measured, see below |

### Source editor, 2026-10-16

`crates/scoria/src/editor.rs` is a plain-text Markdown editor over one `String`
with a line index. A custom GPUI element shapes and paints only the visible
lines; decorations come from `scoria_markdown::highlight`, recomputed on a
background thread after each edit (one parse in flight, one queued) and
swapped in when ready, so typing never waits for the parser. Input goes
through GPUI's input handler scoped to the cursor line, so IME composition
works; everything else is an action.

Grown from the spike prototype the same day: soft wrap at the view width
(capped at the readable line length and centered, like Obsidian), a
selection (shift with every movement key, drag, double-click word,
triple-click line, Ctrl+A), word movement and deletion, undo and redo with
CodeMirror's grouping (consecutive typing or deleting within half a second
is one step), clipboard copy, cut and paste (the whole line when nothing is
selected), and the note's text font with the monospace font for code. The
scroll position is a line plus a pixel offset into it rather than an
absolute pixel, so wrapped-row heights are only measured near the viewport
and a 50k-line note never needs a full layout pass; Page Up and Down,
revealing the cursor and clamping at the end all walk rows from that anchor.

Saving: the buffer holds `\n`; the file's BOM and `\r\n` endings are
remembered at load and put back on write, so a save changes nothing but the
edited bytes (verified with `--stress` on a BOM-and-CRLF note in a scratch
vault). Edits save two seconds after the first unsaved keystroke, on Ctrl+S
(`editor:save-file`), when another note opens, when the view switches to
reading mode (which then rebuilds from the saved text), and when the window
closes. The watcher's reload of the open note is skipped when the file is
what the editor last wrote, keeps the cursor when the note changed
underneath an unedited buffer, and leaves unsaved edits alone otherwise.

```
cargo run --release -p scoria -- docs/scoria --synthetic 50000          # open a generated 50k-line note
cargo run --release -p scoria -- docs/scoria --synthetic 50000 --stress  # 600 self-driven edits, then a report
```

Stress run on the reference machine with soft wrap on, 50,001 lines (4.3 MB,
244k decorated spans; the synthetic note is far denser in syntax than a real
one):

| Measure | Result |
| --- | --- |
| Frames painted during 600 edit, selection, undo and navigation steps in 7 s | 607 |
| Shaping the visible lines, per frame | 0.17 ms mean, 1.95 ms max |
| Full reparse plus decoration pass (background) | 222 ms mean |
| Edit to refreshed decorations | 244 ms |

The frame path is the gate: scrolling and typing stay far under a frame
budget regardless of note size. Decoration latency scales with note length
because the whole note is reparsed; a real 50k-line note of ordinary prose is
about half this size, and incremental reparse of the edited block is the
planned follow-up. Not yet: auto-pair of brackets and markdown markers, and
Ctrl+click page previews.

### Find and replace, 2026-10-16

Ctrl+F (`editor:open-search`) opens Obsidian's search panel at the top
right of the editor, switching to editing first; Ctrl+H
(`editor:open-search-replace`) adds the replace row, which a toggle on the
panel also shows. The query starts as the selection when it sits on one
line. Matching is case-insensitive and literal (`crates/scoria/src/find.rs`,
capped at 20k matches); every match is tinted, the selected one more so,
and the panel counts them. Typing selects the first match from the cursor
on, Enter and the arrows step forward and back with wrap-around, Enter in
the replace field or the Replace button replaces the selected match and
steps on, Replace all does every match in one undo step, Escape closes.
Matches refresh after every edit. `--find q` opens a note with the panel
up, for screenshots.

### Smart lists and the scrollbar, 2026-10-16

Enter with `smartIndentList` continues what the line started: its quote
markers, its bullet or the next number, and an empty checkbox after a task;
the rest of a split item moves to the new line and the ordered items that
follow renumber in the same undo step. Enter on an empty item clears it, or
outdents it when nested. Shift+Enter is a plain newline. Tab indents a list
item (or every selected line) by one step, a tab or `tabSize` spaces per
`useTab`, and Shift+Tab removes one. `crates/scoria/src/lists.rs` holds the
prefix parser and the rules as pure functions with tests.

The vertical scrollbar is line-based like the scroll position: the thumb
sits at the first visible line's share of the lines the view can start at
(the last of them is found by walking one screenful back from the end) and
is as tall as the share of lines that last screenful holds, so it never
needs the height of every line. Both shares are fixed for a note and a
view, which keeps the thumb the same size as it moves; the lines on screen
at one scroll position vary with wrapping and widgets and would make it
breathe. The part of the first line scrolled off the top moves the thumb
between lines. Dragging it or clicking the track scrolls to that line.

### The tab drop bar, 2026-10-22

Obsidian shows where a dragged tab will land with an accent bar between the two
tabs nearest the pointer, and the bar slides to each new boundary rather than
jumping. Scoria used to wash the tab under the pointer instead. The strip now
listens to the drag's moves: each tab records its bounds on every move, and the
strip picks the boundary nearest the pointer among the tabs' left edges and the
last tab's right edge (the end). The bar is 3 px of accent, 25 px tall astride
that boundary, painted deferred after the dividers and feet. A change of
boundary starts a 120 ms ease-out slide from wherever the bar was drawn, which
`render` keeps alive with `request_animation_frame` until it settles. A drop on
the strip or on a tab lands at the bar's boundary; dropping on a group's content
keeps the zone rules. The bar's width, height and timing are Scoria's own
guesses at Obsidian's, not probed values. The drag ghost used to be drawn where
the tab sat under the pointer, which put it up and left of the cursor over the
strip and hid the bar as it slid left; its top left corner now sits at the
cursor's bottom right (8 px past the hotspot, where the grabbing hand's own
corner falls in a 24 px Breeze cursor) like Obsidian's, clear of the strip, and the cursor is the
grabbing hand for the drag: the ghost's view paints last and asks for the
window cursor without a hitbox, which gpui lets win over the tab's pointer.

### Backlinks pane, 2026-10-22

The Backlinks and Outgoing links panes were flat per-occurrence lists: forty rows all
labelled "Development", each with a `line: text` detail and nothing marking the link.
They now have Obsidian's shape, built in `crates/scoria/src/backlinks.rs` with no gpui
in it: a `Section` ("Linked mentions", "Unlinked mentions", "Links") holds one
collapsible `Group` per file with its count, and a group holds its `Match`es, each
carrying its context and the matched text's byte range inside it, so the pane can paint
the link or the mentioned name with the search highlight. The context is the match's
line trimmed, with the range moved to fit; "Show more context" adds the non-blank line
either side. Unlinked mentions are deduplicated per `(path, range)` (the old list
carried every duplicate the regex produced and printed the 200-row cap as the count),
grouped by file, and keep the mention's own range for the Link button, which writes
`[[Name]]` — `[[Name|text]]` when the text is an alias or another case, a markdown link
under `useMarkdownLinks` — through the editor's buffer when the note is the open one and
straight to disk otherwise, after checking the file is still the bytes the mention was
found in. A Links row carries the link as written and a click goes through
`follow_link`, so the subpath, the alias and the "create the note" case all come for
free; the Links section is flat, as Obsidian's is.

The Backlinks header is Obsidian's four `nav-action-button`s — Collapse results
(`list`), Show more context (`move-vertical`), Change sort order (the Files view's six
orders, in a menu with a check) and Show search filter (an in-pane field that keeps
groups whose name matches whole and other groups' matching lines) — and the leaf's
seven keys (`collapseAll`, `extraContext`, `sortOrder`, `showSearch`, `searchQuery`,
`backlinkCollapsed`, `unlinkedCollapsed`) plus the outgoing leaf's two are read from
`workspace.json` at restore and written back in place, through a `leaf_state` /
`set_leaf_state` pair that the Files leaf now uses too. Matches wrap, so the list is a
scrolling column rather than a uniform list; every row and card is `flex_shrink_0`,
because a flex column's children otherwise shrink to fit the viewport and a card of 21
matches showed two.

Seen working over the control socket on a scratch copy of this vault with
Specification open: 43 linked mentions in five groups, Development's 21 in one card;
more context, collapse results, the sort menu and the filter each change
`backlinks_options` in the state dump and the list on screen; the Link button on an
unlinked mention in the backlog note rewrote `Specification.md` to `[[Specification]].md`
in that file alone, the status bar reported the change, and the row moved from
Unlinked (14 to 13) to Linked (10 to 11). The dump's `backlinks` and `outgoing` are now
flattened `section` / `file` / `match` rows with `collapsed`, `ranges` and `mention`.

### Outgoing links pane, 2026-10-22

Probed first this time: `tools/obsidian-probe/outgoing-links.mjs` drove Obsidian through
the pane on a five-note vault, and the findings are
[[Specification#Observed outgoing links pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]].
What that settled that the earlier guess had wrong: the Links section lists one row per
target and subpath (ten links written, seven rows; `[[Beta]]`, `[Beta](Beta.md)` and
`![[Beta]]` are one row) and never shows an alias; each row wears a glyph for what it
points at (`link`, a heading glyph, `layout-list`, `file-plus` with "Not created yet")
and, under its label, the note a heading or block belongs to or the folder a note sits
in; the section headers have no fold triangle at all, the count is faint, and a folded
header is faint throughout; a match card has the note's background and no border; and
the Outgoing pane's unlinked mentions are one card for the note itself with a "Link this
file" chip naming the mentioned note under each match, where the Backlinks pane has a
Link button that only appears under the pointer.

Built: `backlinks::outgoing_links` dedups by resolved target plus subpath and gives each
`Group` a `subtext` and an `icon`; `unlinked_outgoing` is one group in text order whose
matches carry their `target`; `render_sections` draws the section rows, Links rows and
cards to the measured sizes (25 px rows with an 8 px radius, 24 px gutter, 11 px faint
subtext, cards at 4 px radius with 8 px 20 px 8 px 12 px matches, the accent at 33% under
the pointer), the chip in the Outgoing pane and the hover-only Link button in the
Backlinks pane, and "No backlinks found." for an empty Linked mentions. Two Lucide icons
joined the assets, `heading` standing in for Obsidian's own heading glyph. The dump's
file rows gained `subtext` and `icon`, match rows `target`.

Seen working over the control socket on a copy of the probe's vault: the seven rows in
Obsidian's order with their glyphs and subtexts; the chip under `Gamma` wrote the same
bytes Obsidian wrote and the list went from six mentions to five; the `Missing` row
created an empty `Missing.md` and opened it; the `Heading` row opened Beta. Still open:
the row context menu (no file menu exists anywhere in the app yet) and the per-match
"Show more context" chevrons.

### Tags, All properties and Outline panes, 2026-10-22

Probed first again: `tools/obsidian-probe/dock-panes.mjs` drove Obsidian through the three panes
on an eight-note vault (raw run in `tools/obsidian-probe/results/2026-10-22-dock-panes.json`), and
the findings are the three sections
[[Specification#Observed tags pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]],
[[Specification#Observed all properties pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]]
and [[Specification#Observed outline pane behavior, Obsidian 1.14.4 (installer build 1.13.7)]].
What that settled that the old panes had wrong: the three share one row — `tree-item-self`, 276 by
25 at a 27 px pitch, 13 px muted text with the count a 12 px faint flair, an 8 px radius, the text
indented 17 px per depth with a fold triangle 20 px before it and a hairline guide per level — and
one header, four, two and three `nav-action-button`s centred 2 px apart with a tooltip each and a
30 px search box that pushes the rows down 38 px. The tags pane shows no `#`, counts occurrences
rather than notes and gives a parent its descendants' occurrences too (`project` 6 = `#Project` 1 +
`alpha` 3 + `beta` 2), spells a tag as its first indexed occurrence (`#Project` folds into Alpha's
`project`), nests `a/b` under `a` unless "Show nested tags" is off, when every tag is one flat row
with its `project/` prefix, and sorts by name or frequency with ties A to Z at every level; its
leaf keeps `sortOrder`, `useHierarchy`, `showSearch` and `searchQuery`, and Escape in its box is not
its own (the editor takes the keyboard, the rows stay filtered). The All properties pane wears a
Lucide icon per widget (`text`, `list`, `binary`, `check-square`, `calendar`, `clock`, `tags`,
`forward`, `file-question` for a nested map), keeps `sortOrder`, `showSearch` and `searchQuery`,
and Escape there does hide the box and clear the query. The Outline nests structurally — a heading
under the nearest preceding heading of a smaller level, whatever the numbers — wraps long headings
rather than cutting them, marks the heading whose section holds the cursor (or, in reading mode,
the line at the top of the view) with the hover wash, scrolls that row into view only while
"Auto-scroll to current section" is on, folds per heading with "Collapse all" swapping to "Expand
all", filters to the matching rows and their ancestors with the match highlighted, says "No
headings found." for a note without any, keeps `file`, `followCursor`, `showSearch` and
`searchQuery`, and a click puts the cursor on the heading's line at column 0, centred.

Built: `crates/scoria/src/panes.rs`, gpui-free with unit tests, holds the models — `PaneSort` with
Obsidian's four stored values and menu labels, `tag_tree` / `sort_tags` / `tag_rows` (inclusive
counts, the first-file spelling, hierarchy or flat, folds, the filter), `property_rows` with
`property_icon`, and `outline_depths` / `heading_at` / `outline_rows` (structural nesting, folds,
the cursor mark, the filter with its ranges). The workspace draws all three through one
`tree_row`, one `pane_header`, one `render_pane_filter` (with the round clear button) and one
`render_pane_sort_menu`; each pane has its own `TextInput` filter and its own state struct, read
from and written to `workspace.json` in place through `leaf_state` / `set_leaf_state` (a `null`
now removes a key, which is how the outline's `file` goes away for an empty tab). The Outline's
mark follows the editor and the reading view through `cx.observe` on both and recomputes at draw
time, so a mode or note switch cannot leave it stale; the editor gained `reveal_offset_centered`
for the row click. Seven Lucide icons joined the assets: `folder-tree`, `text`, `binary`,
`square-check` (Lucide's current name for Obsidian's `check-square`), `clock`, `forward` and
`file-question`; the sort button reuses `arrow-up-narrow-wide`, which is what Lucide renamed
`sort-asc` to. The dump's `tags`, `properties` and `outline` rows gained depth, fold, parent, icon,
mark and highlight fields (the old `name`, `count`, `level`, `text` and `offset` keys stay), and
each pane has an `_options` sibling with its sort, hierarchy, follow-cursor, search and query.

Seen working over the control socket on a copy of the probe's vault: the tags in Obsidian's
frequency order with the same counts and spelling (`common` 9, `project` 6 with `alpha` 3 and
`beta` 2 holding `deep` 1, `Lambda`, `topic`, `a`, `Kappa`, `meta`, `single`), the nested toggle
flattening them, a triangle folding `project` from 11 rows to 8, the sort menu, `proj` keeping the
four `project` rows and Escape leaving them filtered, a row click searching `tag:#project` with
four results; the fourteen property rows in Obsidian's order with their icons, `boo` keeping the two
`book.` keys, Escape clearing it, a row click searching `["Status"]`; the 35 outline rows at
Obsidian's depths, the mark moving with the cursor and with the reading view's scroll, the pane
scrolling to `Extra 24` once auto-scroll was on, "Collapse all" leaving the three top-level rows
and no mark, `second` keeping seven rows with their ranges, a row click landing the cursor at
column 0 of line 79 with the line centred, "No headings found." for `NoHeadings.md`; and the
probe's own `workspace.json` (flat, `frequencyReverse`, `com`; `alphabeticalReverse`, `st`;
`followCursor` on) coming back exactly as Obsidian's restart had shown it, then written back with
the same keys. Not replicated: the tags pane's "Expand all" quirk (Obsidian's first click did
nothing and its label never changes; Scoria's label never changes either but its first click folds
everything), the search highlight's exact styling (the spec has no computed values for
`suggestion-highlight`, so the accent colour stands in), and anything the spec lists as unprobed —
whether the tag filter matches the whole path (Scoria matches the whole path, case-insensitively),
the row context menus, keyboard navigation, dragging a row. Kept on purpose: the Outline still
rebuilds from the buffer as you type, where Obsidian waits for the file to reach disk, because
stale offsets would land the row click in the wrong place. The screenshots came out of the
desktop's active window, which was the user's browser for most of the run, so the sizes and
colours above were checked once against the first capture of the tags pane and otherwise through
`scoria_state`.

**After the verifier.** An independent agent compared the running app with the findings and
found five things the build had missed; all landed the same day. A vault Obsidian never laid out
got no dock in `workspace.json` at all, so every pane setting was lost on quit: `layout_json`
now writes Obsidian's default docks (`default_dock_json`, the fresh file's own shape: one split
of one tab group per side, the five right leaves and three left ones with their default state,
`main` first) when the file has none, and the states go into them. The Outline's follow-cursor
scroll put the marked row flush with the bottom edge, under the status bar; `scroll_outline_to`
stops it 32 px short, the pane's own bottom padding, and takes the first row back to the very
top. "Collapse all" folded every level; it folds the top level and leaves the deeper folds alone.
A tag row's search listed its files with no match lines and "0 results": a `tag:` hit now
highlights where the tag is written (`#tag`, `#tag/sub`, the name on the frontmatter's tags
line), and a property row's search found nothing because the parser kept the quotes in
`["Status"]`; a property hit now highlights its key's line too. The three panes' sort menus open
at the pointer, top-right corner at the click, as measured; the filter boxes gained the
magnifier and the 30 px inset; and the Backlinks and Outgoing links leaves start with Unlinked
mentions folded, Obsidian's default. Still as the verifier left them: Escape in the Tags filter
keeps the typed text where Obsidian drops it, the fold triangles are Lucide chevrons rather than
Obsidian's `right-triangle`, and the search leaf's own `query` is not restored at launch.

### Search pane, 2026-10-22

The Search pane was a field, a count line and a uniform list of one-line rows with a text
triangle per file. It now has Obsidian's shape, measured off a CDP run that captured the
pane itself (`tools/obsidian-probe/search-shots.mjs`, written up under
[[Specification#Observed search pane behavior, Obsidian 1.14.4]]): the `search-row` with
the magnifier, the Match case decorator and the clear button inside the field and the
Search settings button after it; the Explain search terms block; the three toggles; the
results bar with the count (its menu: Copy search results, Bookmark...) and the sort
control; and the list — a 25 px title row per file with the chevron, the name and the
match count, over a card of its matches, each padded 8/20/8/12, wrapping, the matched
text on the yellow wash with its weight unchanged, the accent wash and the two "Show
more context" chevrons under the pointer. Matches wrap, so the uniform list became
gpui's `list` with a `ListState`: a new result set resets it to the top (a splice of the
whole range left it at the end), and a fold or a change of context splices so the scroll
position holds.

The leaf's six keys — `query`, `matchingCase`, `explainSearch`, `collapseAll`,
`extraContext`, `sortOrder` — are read from the left dock's `search` leaf at restore and
written back in place, so a query survives a restart as Obsidian's does. Match case
wraps the parsed query in `Query::CaseSensitive`; the sort control re-sorts the list it
has without running the query again, the name orders through `natural_cmp` and the time
orders by the time alone with a stable sort, which is what kept Obsidian's tie groups in
their previous order; Show more context and a match's chevrons go through
`scoria_search::context_window`, whole trimmed lines around the match that stop at a
blank line, like the Backlinks pane's. Explain now quotes the term (`Matches text:
"needle"`), which the live DOM shows and the earlier label dump had not.

Keyboard: Down and Up move the focus ring (Obsidian's `has-focus`) over file rows and
match rows alike, Enter opens the focused row at its match, Left folds and Right unfolds
the file, Escape drops the ring and then returns the keyboard to the main view. gpui
dispatches a matched action before any key listener sees the key, so the pane takes the
field's own Left and Right actions in the capture phase rather than listening for keys.

"Copy search results" is a modal of its own (`crates/scoria/src/copy_results.rs`): the
preview, Show path, Link style and List prefix, Copy results (which writes the clipboard,
shows "Results copied to your clipboard." and leaves the modal open) and Done. Its text
comes from `search::copy_text`, pinned by a test to the 24 lines the spec recorded and to
the exact bytes the probe read off the clipboard. The modal's two selects are menus and
its preview is read-only, where Obsidian's are a native `<select>` and a textarea.

### Live Preview, 2026-10-16

Live Preview is the same editor and buffer with a per-line display
transform (`crates/scoria/src/preview.rs`): from the line's highlight spans
it hides markers or substitutes glyphs, and returns the display text with a
piece map between source and display offsets. Every construct the cursor
or selection touches keeps its source, so a line's markers appear as the
cursor enters them and go when it leaves, per construct rather than per
line, as in Obsidian. The editor shapes the display text and maps clicks,
the cursor, the selection and IME bounds through the pieces; Source mode is
the identity transform.

Rendered today: heading markers hidden and the line scaled (Obsidian's h1
to h6 sizes at a tighter line height, so rows now have per-line heights
and all scroll math walks those), bold, italic, strikethrough, highlight and
inline code markers, wikilinks shown as their alias or target, markdown
links and images as their text, autolink brackets, footnote brackets,
comments and block ids hidden, bullets as dots, task markers as checkboxes
(click toggles them without moving the cursor), quote markers as a left bar
per level, callout type blocks folded into the title, thematic breaks as a
rule, and code blocks and frontmatter on a band. Clicking a rendered link
follows it (Ctrl+click in both editing modes). Tables, embeds, images and
math showed their source with decorations until the widgets below.

`crates/scoria-markdown::highlight` gained a `QuoteMarker` span per `>` so
the transform knows where each level's marker sits. The 300-step stress run
on a 530-line note in Live Preview shaped in 0.07 ms per frame; the 50k-line
Source mode gate is unchanged at 0.17 ms.

### Regex search, multiple cursors and block widgets, 2026-10-17

The find panel gained Obsidian's two toggles, `Aa` (match case) and `.*`
(regex), both off by default; `crates/scoria/src/find.rs` now compiles the
query with the `regex` crate (a literal query is escaped), skips empty
matches and treats a pattern that does not parse as no results. A regex
replacement expands `$&`, `$1` to `$9` and `$$`. Find all (the button, or
Alt+Enter in the query) turns every match into a selection, closes the panel
and focuses the editor.

The editor keeps extra selections beside the primary one (`extra`, sorted and
disjoint); `cursors()` and `set_cursors()` move between that and a plain
list, merging selections that overlap. Typing, Backspace, Delete, word
deletion, Enter (a plain newline when there are several cursors), Tab, cut,
copy and paste go through `edit_all`, one replacement per selection in one
undo step; the history records the selections either side, so undo restores
all cursors, and a typing step joins the previous group when it starts
exactly where that one ended. Movement runs the same per-cursor target
function for every selection; `add_cursor` (the `editor:add-cursor-above`
and `below` commands) puts one a row above the topmost or below the
bottommost, Alt+click adds or removes one, Escape and a plain click
collapse to the primary. The status bar counts cursors. IME composition
still addresses the primary cursor only; the others are shifted past its
edit.

Tab and Shift+Tab with smart lists on now renumber: `lists::renumber_block`
walks the list block around the changed lines and gives every ordered item
from the first changed line down its previous sibling's number plus one,
or 1 when it has none (so an indented item starts a nested list at 1 and
the items it left behind close the gap). The edits are planned in pre-edit
coordinates (`indent_plan`) so the indentation and the new numbers are one
undo step.

Live Preview renders tables, math blocks and embed-only paragraphs as
widgets. The background parse also builds them (`reading::model::build_widgets`,
with the vault as embed source, so embedded notes and images resolve), and
the editor folds a widget's lines into one entry whose height is the
rendered element's; `height_of` returns that height for the first line and
zero for the rest, so the scroll math is unchanged. The widget element
comes from the reading view's `Renderer`, which no longer depends on the
`ReadingView` entity but takes link and fold handlers, and is laid out as a
child element inside the editor's custom element (the editor entity is
leased for the frame so the app is at hand). Any selection touching the
block unfolds it: arrowing into a table or math block shows its source, as
does clicking one (at the clicked row); an embed widget keeps its clicks so
links inside work. Inline math drops its dollars like other inline markers.
Math is shown as its TeX source, centered and in the accent color, as in the
reading view; there is no formula renderer yet. `--find-all q` opens a note
with every match selected, for screenshots.

### Parser, 2026-10-16

`scoria-markdown` now parses CommonMark, GFM tables, strikethrough, task lists,
footnotes and bare URLs, and Obsidian's wikilinks, embeds, tags, block ids,
callouts, highlights, comments and math into one tree with byte spans. All 652
examples of the CommonMark 0.31.2 spec render byte-identical HTML
(`tests/commonmark.rs`, a ratchet that must not go down).

The Obsidian side of the gate is `tests/corpus.rs`: `tests/corpus/vault` is a
vault of 1000 generated notes (`scoria-bench generate --notes 1000`) and nine
hand-written edge-case notes, and `tests/corpus/expected` holds the HTML
Obsidian 1.13.7 produced for each through the `scoria-corpus` plugin that
ships inside the vault. Both sides are reduced to a canonical token stream
(no copy buttons, icons, MathJax output or `dir` attributes) before
comparison. 1007 of 1009 notes match; the two left are pathological
delimiter runs and a wikilink inside markdown link text. The observed
behaviors are listed in [[Specification]].

To regenerate the expected HTML after changing the corpus: set the corpus
vault as the open vault in `~/.config/obsidian/obsidian.json` (or open it from
Obsidian's vault switcher), create an empty `.scoria-autorun` file in the vault,
start Obsidian, and trust the plugin when asked the first time. The plugin
writes `../expected`, then closes its window.

### Index benchmark, 2026-10-15

Synthetic vault from `scoria-bench generate`: 20,000 notes, 2,000 attachments, 35 MB of Markdown.
Page cache was warm; cold numbers need the cache dropped first.

| Threads | Scan | Read | Index | Resolve | Total |
| --- | --- | --- | --- | --- | --- |
| 128 | 78 ms | 46 ms | 24 ms | 32 ms | 180 ms |
| 1 | 77 ms | 144 ms | 369 ms | 137 ms | 726 ms |

Folder scanning is the largest fixed cost and the stage to watch as the indexer grows.

### Index benchmark, 2026-10-16

Same vault, with the cache built from the full parser tree instead of a line
scanner. Warm page cache.

| Threads | Scan | Read | Index | Resolve | Total |
| --- | --- | --- | --- | --- | --- |
| 128 | 75 ms | 19 ms | 11 ms | 34 ms | 139 ms |
| 1 | 76 ms | 116 ms | 563 ms | 140 ms | 895 ms |

The full parser costs about 200 ms more than the old line scanner on one
thread (35 MB in 563 ms, roughly 60 MB/s) and is invisible with the thread
pool. The gate still passes cold with margin; the parser is not the bottleneck.
