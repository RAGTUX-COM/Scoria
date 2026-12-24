# Scoria task runner. `just` lists the recipes; `just <recipe>` runs one.
#
# On NixOS run the gpui recipes (check, build, run, ...) inside `nix-shell`,
# which supplies the X11, Wayland and Vulkan libraries: `nix-shell --run 'just run <vault>'`.

# The recipes below name the binaries through this, so it is always set.
export CARGO_TARGET_DIR := env("CARGO_TARGET_DIR", justfile_directory() / "target")

docs_vault := justfile_directory() / "docs/scoria"

# List the recipes
default:
    @just --list --unsorted

# ---- Tests ---------------------------------------------------------------

# All tests in the workspace, the gpui app included
test:
    cargo test --workspace

# The library tests only: every crate but the gpui app (fast, no Metal or Vulkan)
test-lib:
    cargo test --workspace --exclude scoria

# The Writer gate: round-trip the test corpus and a real vault through the text model
roundtrip vault:
    SCORIA_ROUNDTRIP_VAULT="{{vault}}" cargo test -p scoria-text --test writer_roundtrip

# The same over a throwaway copy of the vault, so your own is only ever read by `cp`
roundtrip-copy vault:
    #!/usr/bin/env bash
    set -euo pipefail
    [ -d "{{vault}}" ] || { echo "roundtrip-copy: no folder at {{vault}}" >&2; exit 1; }
    copy="$(mktemp -d)"
    trap 'rm -rf -- "$copy"' EXIT
    cp -a -- "{{vault}}/." "$copy/"
    echo "round-tripping a copy of {{vault}} in $copy"
    SCORIA_ROUNDTRIP_VAULT="$copy" cargo test -p scoria-text --test writer_roundtrip

# Read with a default: just evaluates every variable on every run, so a required
# env() here would break all the other recipes when the gate vault is not set.
gate_vault := env("SCORIA_GATE_VAULT", "")

# The Writer gate's daily check: the harness, then what moved in both vaults
gate-check:
    @[ -n "{{gate_vault}}" ] || { echo "gate-check: set SCORIA_GATE_VAULT to the gate vault" >&2; exit 1; }
    just roundtrip "{{gate_vault}}"
    bash tools/writer-gate/gate.sh check

# The Writer gate's baseline snapshot of the deciding vault (run after a day's check)
gate-baseline:
    bash tools/writer-gate/gate.sh baseline

# What the Writer gate run has snapshotted so far, and whether it can run at all
gate-status:
    bash tools/writer-gate/gate.sh status

# ---- Build ---------------------------------------------------------------

# Type-check the app crate (pulls gpui; slow the first time)
check:
    cargo check -p scoria

# Release build of every binary: scoria, scoria-mcp, scoria-llm-mcp, scoria-bench
build:
    cargo build --release --workspace
    @echo "binaries in $CARGO_TARGET_DIR/release"

# Release build of the MCP server alone, for the entry in .mcp.json
mcp:
    cargo build --release -p scoria-mcp
    @echo "$CARGO_TARGET_DIR/release/scoria-mcp"

# Release build of the local-model MCP server, the other entry in .mcp.json
llm-mcp:
    cargo build --release -p scoria-llm-mcp
    @echo "$CARGO_TARGET_DIR/release/scoria-llm-mcp"

# Candidate OFM probes for one AREA (see probe-areas): generate, render, triage
probe AREA ROUNDS="3":
    tools/probe-gen/probe_gen.py generate --area {{AREA}} --rounds {{ROUNDS}}
    tools/probe-gen/probe_gen.py render
    tools/probe-gen/probe_gen.py triage

# The syntax areas `probe` can generate for
probe-areas:
    tools/probe-gen/probe_gen.py areas

# Remove the build output
clean:
    cargo clean

# ---- Packaging -----------------------------------------------------------

# Re-cut the app icons and the favicon (docs/img/marks/favicon.svg) from the logo master (docs/img/marks/clast-orange.svg)
icons:
    nix-shell -p imagemagick --run tools/app-icons/cut.py

# Re-cut every mark in docs/img/marks from Anya's sheet (docs/img/marks/Scoria_draft3.pdf)
marks:
    nix-shell -p inkscape --run tools/marks/cut.py
    nix-shell -p 'python3.withPackages (ps: [ ps.shapely ])' --run tools/marks/small.py

# Rebuild the components the plugin host's tests load from crates/scoria-plugin/tests/guest: guest.wasm, guest-events.wasm, guest-settings.wasm and guest-plain.wasm (never guest-0.8.wasm)
plugin-guest:
    nix-shell -p lld wasm-tools --run 'bash crates/scoria-plugin/tests/guest/build.sh'

# Wrap a release build in Scoria.app, the only place macOS looks for an icon (run on a Mac)
macos-app:
    cargo build --release -p scoria
    tools/macos-app/bundle.sh "$CARGO_TARGET_DIR/release/scoria" "$CARGO_TARGET_DIR/release"

# Put a menu entry and a task bar icon for the release build in ~/.local/share (Linux)
desktop-install:
    cargo build --release -p scoria
    tools/linux-desktop/install.sh --binary "$CARGO_TARGET_DIR/release/scoria"

# Take the menu entry and the icons back out again
desktop-uninstall:
    tools/linux-desktop/install.sh --uninstall

# ---- Run -----------------------------------------------------------------

# Open a vault (release: the editor reparses on every edit). Extra args go to the app.
run vault *args:
    cargo run --release -p scoria -- "{{vault}}" {{args}}

# Open a vault with the desktop's own title bar instead of the hidden frame
run-native vault *args:
    cargo run --release -p scoria -- "{{vault}}" --frame native {{args}}

# Open a vault at a note, optionally at a heading: `just note <vault> "Name#Heading"`
note vault note *args:
    cargo run --release -p scoria -- "{{vault}}" --note "{{note}}" {{args}}

# Open the autocompletion popup in a note's source view for a screenshot, e.g. `just popup <vault> Welcome '[[al'`
popup vault note typed *args:
    cargo run --release -p scoria -- "{{vault}}" --note "{{note}}" --source --type "{{typed}}" {{args}}

# Dogfood: open the docs/scoria vault, the spec and design notes
docs *args:
    cargo run --release -p scoria -- "{{docs_vault}}" {{args}}

# Editor spike: self-driven edits over a synthetic 50k-note vault, prints timings
stress vault:
    cargo run --release -p scoria -- "{{vault}}" --synthetic 50000 --stress

# ---- Benchmarks ----------------------------------------------------------

# Generate a synthetic 20k-note vault into a directory
generate dir:
    cargo run --release -p scoria-bench -- generate "{{dir}}"

# Time scan, read, index and resolve over a vault and check the 2 s gate
index vault:
    cargo run --release -p scoria-bench -- index "{{vault}}"

# ---- Lint ----------------------------------------------------------------

# Format the workspace
fmt:
    cargo fmt --all

# Lint the workspace, tests included
clippy:
    cargo clippy --workspace --all-targets

# Clippy as CI runs it: the current stable toolchain (CI installs it fresh, so its clippy is
# often newer than the machine's rustc and has lints this one does not) with warnings as errors.
# The toolchain lives in SCORIA_RUSTUP_HOME (default ~/.cache/scoria-rustup) and is updated
# to the newest stable on each run; rustup itself comes from nixpkgs when it is not on PATH.
# The build goes to its own target directory, since another toolchain rebuilds everything.
# Run it inside `nix-shell`: the app's build scripts need the libraries shell.nix supplies.
clippy-ci:
    #!/usr/bin/env bash
    set -euo pipefail
    export RUSTUP_HOME="${SCORIA_RUSTUP_HOME:-$HOME/.cache/scoria-rustup}"
    rustup="$(command -v rustup || echo "$(nix-build '<nixpkgs>' -A rustup --no-out-link)/bin/rustup")"
    "$rustup" toolchain install stable --profile minimal -c clippy -c rustfmt --no-self-update
    # The toolchain's own bin goes first on PATH: `rustup run` relies on rustup's proxies being
    # on PATH, and on NixOS the system's cargo and cargo-clippy are found before them, which
    # silently lints with the old clippy.
    bin="$(dirname "$("$rustup" which --toolchain stable cargo)")"
    export PATH="$bin:$PATH"
    want="$("$bin/cargo-clippy" --version)"
    have="$(cargo clippy --version)"
    if [ "$want" != "$have" ]; then echo "clippy-ci: found $have, wanted $want" >&2; exit 1; fi
    echo "clippy-ci: $have"
    # One target directory per clippy version: a directory another version checked can hold
    # results cargo takes as fresh, and then a crate goes unlinted by the new one.
    version="$(echo "$have" | awk '{print $2}')"
    CARGO_TARGET_DIR="$CARGO_TARGET_DIR/clippy-$version" RUSTFLAGS="-D warnings" \
        cargo clippy --workspace --all-targets

# The CI lint job, step for step: formatting, the library tests, clippy without the app
ci:
    cargo fmt --all -- --check
    cargo test --workspace --exclude scoria
    cargo clippy --workspace --exclude scoria --all-targets

