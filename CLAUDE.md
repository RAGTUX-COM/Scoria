# Scoria

Native Rust/GPUI clone of Obsidian's desktop app, targeting byte-level vault compatibility.

## Ground rules

- The vault folder is the only source of truth. Never write a file Scoria did not change; preserve
  line endings, BOMs, and unknown JSON/YAML keys (`#[serde(flatten)] extra` everywhere).
- One Markdown parser (`scoria-markdown`) feeds the editor, reading view, cache, and link rewriting.
  Do not add a second tokenizer for any of those.
- Formats and behaviors are specified in `docs/scoria/Specification.md`. When the spec and Obsidian disagree, test
  against a real vault and fix the spec.
- Command ids, config keys, and file names must match Obsidian's exactly (`scoria-commands/data/commands.txt`,
  `scoria-formats/src/config.rs`). Add new ones only with the observed string.
- Clean room: implement from the spec and public docs. Do not paste code, CSS, or icons from
  Obsidian's bundle.

## Layout

```
crates/scoria           GPUI app (bin): workspace shell, Files view, reading view, source editor
crates/scoria-vault     folder scanning, .obsidian config
crates/scoria-git       the vault's Git commands and scheduled sync, through the installed git (no gpui)
crates/scoria-markdown  OFM primitives
crates/scoria-cache     CachedMetadata, LinkResolver
crates/scoria-formats   FileKind, config types, canvas, base
crates/scoria-commands  command registry, default hotkeys
crates/scoria-plugin    the plugin host: WIT components on wasmtime, manifests and capabilities, budgets (no gpui); tests/guest.wasm is built from tests/guest by `just plugin-guest`
crates/scoria-cli       the command line: flags and help, the file argument, the one-window-per-vault handover (no gpui)
crates/scoria-search    search query grammar and matcher, fuzzy search, Excluded files
crates/scoria-text      editor text model: buffer, selections, undo, edit plans, the Vim key bindings (no gpui)
crates/scoria-suggest   autocompletion: triggers, candidates, the link an accepted row writes (no gpui)
crates/scoria-composer  the Note composer: a merge's joint and frontmatter, an extraction's section and link, the template (no gpui)
crates/scoria-canvas    canvas model: viewport math, edge geometry, hit tests, selection, edits with undo (no gpui)
crates/scoria-bases     the Bases expression language: statements parsed into Obsidian's own tree (no gpui)
crates/scoria-pdf       PDF rendering on hayro: pages to RGBA, outline, title, page text, the #page= subpath (no gpui)
crates/scoria-math      TeX math typeset on RaTeX (KaTeX-compatible): a drawing list in em units plus the KaTeX fonts (no gpui)
crates/scoria-highlight code highlighting: Prism's tokenizer and grammars ported, and the --code-* each token paints from (no gpui)
crates/scoria-export    Export to PDF and Export as image: block layout and pagination, the PDF (krilla), the canvas PNG (tiny-skia) (no gpui)
crates/scoria-audio     the Audio recorder (cpal capture, AAC encoding on a worker, the .m4a writer) and the player (symphonia + opus-decoder, cpal out), a video file's header (no gpui)
crates/scoria-paste     what a paste or a drop writes: copied HTML as Markdown (html5ever), attachment names, a uri-list's paths (no gpui)
crates/scoria-spell     spellcheck: Hunspell dictionaries on spellbook (SCOWL en_US bundled, others from the system), the words scoria-markdown leaves to check, the custom dictionary (no gpui)
crates/scoria-templates template placeholders and the moment.js date formats they take (no gpui)
crates/scoria-mermaid   Mermaid diagrams laid out as Obsidian's Pele lays them out (limu), into a drawing list (no gpui)
crates/scoria-control   the control socket's wire types, method table and a blocking client (no gpui)
crates/scoria-mcp       an MCP server that launches Scoria and drives it over the control socket (bin)
crates/scoria-llm-mcp   an MCP server in front of a local model, for bulk text work (bin)
crates/scoria-bench     spike benchmarks: synthetic vault generator, index timer (bin)
docs/anya_scoria_gen    procedural scoria-logo generator (bin, zero deps, OUTSIDE the cargo workspace)
docs/scoria             Obsidian vault: spec and design notes (dogfooded by Scoria)
docs/scoria-demo        Obsidian vault: the geology field guide the README recordings are made on
tools/demo-vault        the typst source of the PDF that vault embeds
tools/prism-port        writes scoria-highlight's generated grammars and its Prism corpus from Prism 1.29 (node); change it and re-run, never hand-edit the output
examples/community-plugin  a plugin to start from: a Rust guest of the WIT world (OUTSIDE the cargo workspace)
tools/plugin-spike      phase 5's runtime spike: WIT components on wasmtime against extism, measured (OUTSIDE the cargo workspace)
tools/writer-gate       the Writer gate's baselines and diffs: `just gate-check`, `gate-baseline`, `gate-status` (the sheet and log are docs/scoria/Writer gate run.md)
tools/atspi-probe       the AT-SPI tree a screen reader is served: session.sh starts a private headless sway and D-Bus session, dump.py prints the tree inside it (nix; results/ holds the dumps)
docs/img                brand art; docs/img/marks holds Anya's marks, and marks/clast-orange.svg is the logo every other copy is cut from
docs/img/app            README screenshots and recordings, made by tools/readme-recording over the control socket
docs/releases.html      the release notes: scoria.cc's releases page, compiled into the app for "Show release notes"
```

## Commands

On NixOS run these inside `nix-shell` (`shell.nix` supplies gpui's X11, Wayland, and Vulkan libraries).
The `justfile` wraps every command below (`just` lists them) and exports `CARGO_TARGET_DIR`, which
defaults to the repo's `target/`. The repo sits on an SMB share that a Linux machine also builds in.
On the Mac, `build.build-dir` in `~/.cargo/config.toml` keeps intermediate artifacts on the local disk:
smbfs has no fcntl locks, which incremental compilation needs. If the share is ever mounted with the
quarantine flag again, binaries written there make Gatekeeper prompt; point `CARGO_TARGET_DIR` at a
local directory then.
gpui is pinned to an exact crates.io release from its own repository, zed-industries/gpui (see the
note in `Cargo.toml`). Bump the pin on its own, one release at a time, and run the app on a real GPU
before committing.

```
cargo test --workspace            # all library tests (fast)
SCORIA_ROUNDTRIP_VAULT=<vault> cargo test -p scoria-text --test writer_roundtrip   # Writer gate round trips, over a real vault too
cargo check -p scoria             # app, pulls gpui (slow first time)
cargo run --release -p scoria -- <vault> [--note "Name#Heading"]   # open a vault (release: the editor reparses on every edit)
cargo run --release -p scoria -- --help                            # every flag, written from scoria-cli's own table
cargo run --release -p scoria -- <vault>/Note.md --new-window      # a file argument; --new-window skips the handover a second run makes
cargo run --release -p scoria -- <vault> --frame native   # the desktop's title bar instead of the hidden frame (SCORIA_FRAME=native does the same)
cargo run --release -p scoria -- <vault> --synthetic 50000 --stress   # editor spike: self-driven edits, prints timings
cargo run --release -p scoria -- <vault> --note X --source --type '[[al' [--accept enter]  # open the autocompletion popup (and press its keys) for a screenshot
cargo run --release -p scoria-bench -- generate <dir>   # synthetic 20k-note vault
cargo run --release -p scoria-bench -- index <vault>    # time scan/read/index/resolve, check the 2 s gate
cargo fmt --all && cargo clippy --workspace --all-targets
just clippy-ci                            # clippy as CI runs it: current stable (newer than the local rustc), -D warnings

cd docs/anya_scoria_gen && cargo test     # the logo generator: standalone, not in the workspace
cd docs/anya_scoria_gen && cargo run --release -- --seed 7 --out rock.svg   # one scoria
cd docs/anya_scoria_gen && cargo run --release -- --count 500 --out ./batch # a sheet
```

## Conventions

- Vault-relative paths use `/` and keep original case; comparisons are case-insensitive.
- Positions are zero-based line/column plus byte offset, like Obsidian's `Pos`.
- Tests that need a vault build one in a `tempfile::tempdir()`; never depend on the developer's vault.
- `crates/scoria-markdown/tests/corpus` holds Obsidian's own rendering of a 1000-note vault; the
  corpus test and the CommonMark suite are ratchets. When Obsidian and the parser disagree, add a
  probe note to `tests/corpus/vault/edge`, re-render with the plugin in that vault, and match the
  observed behavior (list it in `docs/scoria/Specification.md`).
- `docs/scoria/` is an Obsidian vault: write notes with wikilinks and frontmatter, and keep
  `.obsidian/` committed except `workspace.json`.
- The marks are Anya's, and `docs/img/marks/` is the only place they are drawn: every file
  there is cut from her sheet `docs/img/marks/Scoria_draft3.pdf` by `just marks`
  (`tools/marks/cut.py`), never edited by hand. The one exception is
  `clast-small-orange.svg`, the logo for small sizes, which `tools/marks/small.py` (also run by
  `just marks`) derives from the master. The logo is `docs/img/marks/clast-orange.svg`,
  the master; the app's `crates/scoria/assets/logo.svg` is a byte-identical copy of it, and so
  are the site's (see scoria-site below). Change the sheet, re-cut
  the marks, re-copy; never edit a copy on its own. The marks are flat: filled paths only, no
  gradients and no strokes (the two `-shaded` studies excepted), and the outline (`#221f1f`)
  and the vesicles (`#231f20`) are near-black rather than black — which is why anything that
  puts a mark on a tile (the app icons, the favicon, the social card) uses paper, not the
  chrome's dark. The brand palette is the marks' own inks, listed in `docs/scoria/Scoria.md`.
- The app icons and the site's favicon are cuts of that master and of the small cut
  (`marks/clast-small-orange.svg`, drawn at 32 px and below), and `just icons`
  (`tools/app-icons/cut.py`) is the only thing that writes them:
  `crates/scoria/resources/windows/scoria.ico`, which `crates/scoria/build.rs` embeds as
  resource 1 of `scoria.exe`; `crates/scoria/resources/macos/scoria.icns`, which
  `tools/macos-app/bundle.sh` puts in `Scoria.app`; `crates/scoria/resources/linux/icons`, the
  hicolor theme `tools/linux-desktop/install.sh` installs beside `scoria.desktop`; and
  `docs/img/marks/favicon.svg`. Re-cut them when the master changes. The entry's
  `StartupWMClass` must stay equal to the `app_id` in `WindowOptions`, or the Linux task bar
  loses the icon.
- scoria.cc, the site and the manual, is its own repository, `scoria-site`
  (github.com/RAGTUX-COM/scoria-site), checked out beside this one. It holds copies of things
  mastered here, which its `jig media`, `jig marks`, `jig releases` and `jig social` (or `jig sync`)
  re-copy: the recordings in `docs/img/app`; the logo, the small logo, the favicon and the
  wordmark; `docs/img/social-preview.png`, cut to the 1200x630 JPEG link previews use; and
  `docs/releases.html`. Write a version's release notes in `docs/releases.html`, which the app
  compiles in, and run the site's `jig releases` afterwards; a change to the manual is a commit
  there, not here.
- `docs/anya_scoria_gen` generates scoria marks from Anya's `docs/img/anya_v0_base.svg`. It has
  its own empty `[workspace]` table so the root `cargo test --workspace` never builds it, and it
  has no dependencies on purpose: the PRNG, the Perlin noise, `sin`/`cos` and the SVG writer are
  all in-crate, because libm differs in the last ulp between platforms and the output is promised
  byte-identical. `docs/anya_scoria_gen/SPEC.md` is the authority - Part 1 is the drawing
  measured, Part 2 the algorithm, Part 3 what building it proved wrong. Change a visual constant
  only against a measurement, and record it there.
