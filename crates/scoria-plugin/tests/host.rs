//! The host against a real component: `guest.wasm`, built from `guest/` by
//! `just plugin-guest`, in a vault made for each test. `guest-0.8.wasm` is
//! the same guest as releases 0.8.1 and 0.8.2 had it, byte for byte, and is
//! never rebuilt: a component built for the world as it was then.
//!
//! The runtimes here have no ticker (`Runtime::load_by_hand`). A budget is
//! counted in ticks of the wall clock, and on a machine with more to run
//! than cores a call that needs microseconds can be kept off the processor
//! for its whole budget, in whichever test is waiting when its ticks go by
//! (the counts are in the development log). So the epoch stands still while
//! a call that should return runs, and [`ticking`] turns it, as fast as it
//! will go, around a call that should not. What the clock itself does is
//! `the_ticker_counts_a_budget_by_the_clock`.

use scoria_plugin::{Access, OpenNote, Outcome, RunContext, Runtime};
use scoria_vault::Vault;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const GUEST: &[u8] = include_bytes!("guest.wasm");
const GUEST_0_8: &[u8] = include_bytes!("guest-0.8.wasm");
const ID: &str = "test-guest";

fn manifest(id: &str, scoria: &str) -> String {
    format!(r#"{{"id":"{id}","name":"Test Guest","version":"0.0.0","scoria":{scoria}}}"#)
}

const ALL: &str = r#"{"apiVersion":1,"readActiveNote":true,"writeActiveNote":true}"#;

/// A vault with the guest installed under `folder`, with that manifest.
fn vault_with(folder: &str, manifest: &str) -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let plugin = dir.path().join(".obsidian/plugins").join(folder);
    std::fs::create_dir_all(&plugin).expect("the plugin folder");
    std::fs::write(plugin.join("manifest.json"), manifest).expect("the manifest");
    std::fs::write(plugin.join("scoria.wasm"), GUEST).expect("the component");
    let vault = Vault::open(dir.path()).expect("a vault");
    (dir, vault)
}

/// Loads with no ticker and no cache of compiled code.
fn load(
    vault: &Vault,
    enabled: &[String],
    reserved: impl Fn(&str) -> bool,
) -> (Runtime, Vec<String>) {
    Runtime::load_by_hand(vault, enabled, reserved, None)
}

/// Runs `call`, which enters a guest that never returns, with the epoch
/// ticking for as long as the call takes, and standing still again after.
/// Every budget is spent at once while it ticks, so `call` must enter the
/// guest for nothing that is meant to return.
fn ticking<T>(runtime: &mut Runtime, call: impl FnOnce(&mut Runtime) -> T) -> T {
    /// Stops the ticks when the call is over, a panic in it included.
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let hand = runtime.epoch_hand().expect("an engine");
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                hand.tick();
                std::thread::yield_now();
            }
        });
        let _stop = Stop(&over);
        call(runtime)
    })
}

/// The guest's compiled code, kept for the whole run and made by the first
/// test to ask, rather than compiled on every core by every test at once;
/// the tests that call `load` still compile.
fn compiled() -> std::path::PathBuf {
    static CACHE: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        let cache = tempfile::tempdir().expect("a cache dir");
        let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
        let kept = Some(cache.path().to_path_buf());
        let (_, errors) = Runtime::load_by_hand(&vault, &[ID.to_string()], |_| false, kept);
        assert_eq!(errors, Vec::<String>::new());
        cache
    });
    cache.path().to_path_buf()
}

fn loaded(scoria: &str) -> (tempfile::TempDir, Runtime) {
    let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
    let (runtime, errors) =
        Runtime::load_by_hand(&vault, &[ID.to_string()], |_| false, Some(compiled()));
    assert_eq!(errors, Vec::<String>::new());
    (dir, runtime)
}

/// `Note.md` open in an editor and active, holding `text`.
fn note(text: &str, editable: bool) -> RunContext {
    RunContext {
        active: Some("Note.md".to_string()),
        open: vec![OpenNote {
            path: "Note.md".to_string(),
            text: text.to_string(),
            editable,
        }],
        access: None,
    }
}

/// No note open, no vault.
fn nothing() -> RunContext {
    RunContext::default()
}

/// `note` in the vault at `dir`, as the app hands it over.
fn in_vault(dir: &tempfile::TempDir, text: &str, editable: bool) -> RunContext {
    let vault = Vault::open(dir.path()).expect("the vault");
    RunContext {
        access: Some(Arc::new(vault) as Arc<dyn Access>),
        ..note(text, editable)
    }
}

fn id(command: &str) -> String {
    format!("{ID}:{command}")
}

#[test]
fn commands_are_listed_under_the_plugin_id_and_name() {
    let (_dir, runtime) = loaded(ALL);
    let commands: Vec<(&str, &str)> = runtime
        .commands()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(commands.len(), 13);
    assert_eq!(
        commands[0],
        ("test-guest:count-words", "Test Guest: Count words")
    );
    assert!(runtime.contains_command("test-guest:append-line"));
    assert!(!runtime.contains_command("test-guest:nothing"));
    assert!(!runtime.contains_command("other:count-words"));
}

#[test]
fn a_plugin_that_is_not_enabled_is_not_loaded() {
    let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let (runtime, errors) = load(&vault, &[], |_| false);
    assert!(errors.is_empty());
    assert_eq!(runtime.commands().count(), 0);
}

#[test]
fn the_check_decides_whether_a_command_can_run() {
    let (_dir, mut runtime) = loaded(ALL);
    assert!(runtime.can_run(&id("count-words"), Some("Note.md")));
    assert!(!runtime.can_run(&id("count-words"), Some("Board.canvas")));
    assert!(!runtime.can_run(&id("count-words"), None));
    // No check callback: always offered.
    assert!(runtime.can_run(&id("append-line"), None));
    assert!(runtime
        .run(&id("count-words"), nothing())
        .expect_err("the check refuses")
        .contains("unavailable"));
}

#[test]
fn a_command_reads_the_active_note_and_posts_a_notice() {
    let (_dir, mut runtime) = loaded(ALL);
    let outcome = runtime
        .run(&id("count-words"), note("one two three\n", false))
        .expect("runs");
    assert_eq!(outcome.notices, ["Note.md: 3 words"]);
    assert_eq!(outcome.edits, Vec::<(String, String)>::new());
}

#[test]
fn a_command_replaces_the_active_note_only_where_it_may() {
    let (_dir, mut runtime) = loaded(ALL);
    let outcome = runtime
        .run(&id("append-line"), note("one", true))
        .expect("runs");
    assert_eq!(
        outcome.edits,
        [(
            "Note.md".to_string(),
            "one\nAppended by the test guest.\n".to_string()
        )]
    );
    assert_eq!(outcome.notices, ["Appended"]);
    // Reading view: nothing to edit.
    assert!(runtime.run(&id("append-line"), note("one", false)).is_err());
    // Any other path is refused, whatever is in the vault.
    assert!(runtime
        .run(&id("read-other"), note("one", true))
        .expect_err("only the active note")
        .contains("only the active note"));
    // And the refusals left the plugin running.
    assert!(runtime.run(&id("append-line"), note("one", true)).is_ok());
}

#[test]
fn the_manifest_grants_reading_and_writing_separately() {
    let (_dir, mut read_only) = loaded(r#"{"apiVersion":1,"readActiveNote":true}"#);
    assert!(read_only
        .run(&id("count-words"), note("one two", true))
        .is_ok());
    assert!(read_only
        .run(&id("append-line"), note("one", true))
        .expect_err("no write permission")
        .contains("write permission denied"));
    let (_dir, mut nothing) = loaded(r#"{"apiVersion":1}"#);
    assert!(nothing
        .run(&id("count-words"), note("one two", true))
        .expect_err("no read permission")
        .contains("read permission denied"));
}

/// The processor time this thread has had, where the system tells (Linux).
fn on_processor() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let nanos = stat.split_whitespace().next()?.parse().ok()?;
    Some(Duration::from_nanos(nanos))
}

/// A command's twenty ticks of 5 ms are enough for the largest note, the
/// first tick being free to come at once. The time is the processor's, not
/// the wall's, where it can be had: what the command costs is the same on a
/// machine that left it waiting, and the ticker would have counted the wait.
#[test]
fn a_large_note_is_within_the_budget() {
    let (_dir, mut runtime) = loaded(ALL);
    // Just under the 2 MiB a note may be.
    let text = "word ".repeat(400_000);
    let (before, started) = (on_processor(), Instant::now());
    let outcome = runtime
        .run(&id("count-words"), note(&text, false))
        .expect("runs");
    let spent = match (before, on_processor()) {
        (Some(before), Some(after)) => after.saturating_sub(before),
        _ => started.elapsed(),
    };
    assert_eq!(outcome.notices, ["Note.md: 400000 words"]);
    assert!(spent < Duration::from_millis(95), "{spent:?}");
}

/// The clock itself, in the one way a loaded machine cannot spoil: a guest
/// that never returns is stopped whenever the ticks do come, and they cannot
/// come sooner than 5 ms apart. A command has twenty, of which the first may
/// come at once, and a check two.
#[test]
fn the_ticker_counts_a_budget_by_the_clock() {
    let (_dir, mut runtime) = loaded(ALL);
    runtime.start_ticker().expect("a ticker");
    let started = Instant::now();
    let error = runtime
        .run(&id("spin"), note("one", true))
        .expect_err("stopped");
    assert!(error.contains("time limit"), "{error}");
    assert!(started.elapsed() >= Duration::from_millis(95));
    // A plugin of its own, so that nothing but the check has to happen.
    let (_dir, mut runtime) = loaded(ALL);
    runtime.start_ticker().expect("a ticker");
    let started = Instant::now();
    assert!(!runtime.can_run(&id("slow-check"), Some("Note.md")));
    assert!(started.elapsed() >= Duration::from_millis(5));
}

#[test]
fn a_command_that_never_returns_is_stopped_and_the_plugin_goes_on() {
    let (_dir, mut runtime) = loaded(ALL);
    let started = Instant::now();
    let error = ticking(&mut runtime, |runtime| {
        runtime.run(&id("spin"), note("one", true))
    })
    .expect_err("stopped");
    assert!(error.contains("time limit"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(5));
    let outcome = runtime
        .run(&id("count-words"), note("one two", false))
        .expect("the plugin was started again");
    assert_eq!(outcome.notices, ["Note.md: 2 words"]);
}

#[test]
fn a_command_that_traps_leaves_the_others_running() {
    let (_dir, mut runtime) = loaded(ALL);
    let error = runtime
        .run(&id("crash"), note("one", true))
        .expect_err("trapped");
    assert!(error.contains("the plugin stopped"), "{error}");
    assert!(runtime.can_run(&id("count-words"), Some("Note.md")));
    assert!(
        runtime
            .run(&id("append-line"), note("one", true))
            .expect("the plugin was started again")
            .edits
            .len()
            == 1
    );
}

#[test]
fn a_check_that_never_answers_hides_its_command_only() {
    let (_dir, mut runtime) = loaded(ALL);
    let started = Instant::now();
    assert!(!ticking(&mut runtime, |runtime| {
        runtime.can_run(&id("slow-check"), Some("Note.md"))
    }));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(runtime.can_run(&id("count-words"), Some("Note.md")));
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());
}

#[test]
fn a_plugin_that_cannot_be_loaded_is_reported_and_skipped() {
    let load = |folder: &str, manifest: &str, enabled: &str| {
        let (_dir, vault) = vault_with(folder, manifest);
        let (runtime, errors) = load(&vault, &[enabled.to_string()], |_| false);
        assert_eq!(runtime.commands().count(), 0, "{errors:?}");
        errors
    };
    // The manifest names another plugin than its folder.
    assert_eq!(load(ID, &manifest("other", ALL), ID).len(), 1);
    // An API this host does not speak.
    assert_eq!(load(ID, &manifest(ID, r#"{"apiVersion":2}"#), ID).len(), 1);
    // A capability this host does not know is not granted by ignoring it.
    assert_eq!(
        load(ID, &manifest(ID, r#"{"apiVersion":1,"network":true}"#), ID).len(),
        1
    );
    // An Obsidian plugin: a manifest with no `scoria` object.
    assert_eq!(
        load(ID, r#"{"id":"test-guest","name":"Test Guest"}"#, ID).len(),
        1
    );
    // Enabled, and not there; and an id that is a path.
    assert_eq!(load(ID, &manifest(ID, ALL), "missing").len(), 1);
    assert_eq!(load(ID, &manifest(ID, ALL), "../test-guest").len(), 1);
}

#[test]
fn a_component_that_is_not_one_is_reported() {
    let (dir, vault) = vault_with(ID, &manifest(ID, ALL));
    std::fs::write(
        dir.path().join(".obsidian/plugins/test-guest/scoria.wasm"),
        b"not wasm",
    )
    .expect("the file");
    let (runtime, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert_eq!(runtime.commands().count(), 0);
    assert_eq!(errors.len(), 1);
}

#[test]
fn a_plugin_claiming_a_reserved_command_is_rejected_whole() {
    let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let (runtime, errors) = load(&vault, &[ID.to_string()], |id| id == "test-guest:spin");
    assert_eq!(runtime.commands().count(), 0);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("test-guest:spin"), "{errors:?}");
}

const VAULT: &str = r#"{"apiVersion":1,"readVault":true,"writeVault":true}"#;

/// A vault with the guest granted `scoria`, and `Other.md` holding `other`.
fn with_other(scoria: &str, other: &[u8]) -> (tempfile::TempDir, Runtime) {
    let (dir, runtime) = loaded(scoria);
    std::fs::write(dir.path().join("Other.md"), other).expect("Other.md");
    (dir, runtime)
}

fn other(dir: &tempfile::TempDir) -> Vec<u8> {
    std::fs::read(dir.path().join("Other.md")).expect("Other.md")
}

#[test]
fn the_vault_grant_reads_any_file_without_its_bom_or_crs() {
    let (dir, mut runtime) = with_other(
        r#"{"apiVersion":1,"readVault":true}"#,
        b"\xef\xbb\xbfa\r\nb\r\n",
    );
    let outcome = runtime
        .run(&id("read-other"), in_vault(&dir, "one", false))
        .expect("reads");
    assert_eq!(outcome.notices, ["Other.md: 4 bytes"]);
    // The active note alone is not the vault.
    let (dir, mut runtime) = with_other(ALL, b"a\n");
    assert!(runtime
        .run(&id("read-other"), in_vault(&dir, "one", false))
        .expect_err("active note only")
        .contains("only the active note"));
}

#[test]
fn a_vault_write_keeps_the_files_bom_and_line_endings() {
    let (dir, mut runtime) = with_other(VAULT, b"\xef\xbb\xbfa\r\nb\r\n");
    let outcome = runtime
        .run(&id("append-other"), in_vault(&dir, "one", false))
        .expect("writes");
    assert_eq!(outcome.written, ["Other.md"]);
    assert!(outcome.edits.is_empty() && outcome.errors.is_empty());
    // It read back its own change before the write.
    assert_eq!(outcome.notices, ["Other.md: 32 bytes"]);
    assert_eq!(
        other(&dir),
        b"\xef\xbb\xbfa\r\nb\r\nAppended by the test guest.\r\n"
    );
    // Mixed endings: the dominant one wins once the text changes, as a save does.
    let (dir, mut runtime) = with_other(VAULT, b"a\r\nb\nc\r\n");
    runtime
        .run(&id("append-other"), in_vault(&dir, "one", false))
        .expect("writes");
    assert_eq!(
        other(&dir),
        b"a\r\nb\r\nc\r\nAppended by the test guest.\r\n"
    );
}

#[test]
fn an_unchanged_file_is_not_written() {
    let (dir, mut runtime) = with_other(VAULT, b"a\r\nb\nc\r\n");
    // Read-only, so a write would come back as an error.
    let path = dir.path().join("Other.md");
    let mut permissions = std::fs::metadata(&path).expect("meta").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).expect("read-only");
    let outcome = runtime
        .run(&id("same-other"), in_vault(&dir, "one", false))
        .expect("runs");
    assert!(
        outcome.written.is_empty() && outcome.errors.is_empty(),
        "{outcome:?}"
    );
    assert_eq!(other(&dir), b"a\r\nb\nc\r\n");
}

#[test]
fn a_command_that_fails_writes_nothing() {
    let (dir, mut runtime) = with_other(VAULT, b"a\n");
    let error = runtime
        .run(&id("append-then-fail"), in_vault(&dir, "one", false))
        .expect_err("fails");
    assert_eq!(error, "failed after the change");
    assert_eq!(other(&dir), b"a\n");
}

#[test]
fn an_open_note_is_changed_through_its_editor() {
    let (dir, mut runtime) = with_other(VAULT, b"on disk\n");
    let mut context = in_vault(&dir, "one", false);
    context.open.push(OpenNote {
        path: "Other.md".to_string(),
        text: "in the editor".to_string(),
        editable: true,
    });
    let outcome: Outcome = runtime
        .run(&id("append-other"), context.clone())
        .expect("runs");
    assert_eq!(
        outcome.edits,
        [(
            "Other.md".to_string(),
            "in the editor\nAppended by the test guest.\n".to_string()
        )]
    );
    assert!(outcome.written.is_empty());
    assert_eq!(other(&dir), b"on disk\n");
    // In reading view it cannot be changed at all.
    context.open[1].editable = false;
    assert!(runtime
        .run(&id("append-other"), context)
        .expect_err("reading view")
        .contains("reading view"));
    assert_eq!(other(&dir), b"on disk\n");
}

#[test]
fn only_the_files_the_vault_lists_are_reachable() {
    let (dir, mut runtime) = loaded(r#"{"apiVersion":1,"readVault":true}"#);
    std::fs::write(dir.path().join(".obsidian/Secret.md"), "s").expect("a file");
    // `count-words` reads whatever path it is given as the active note.
    for path in [".obsidian/Secret.md", "../Secret.md", "Missing.md"] {
        let context = RunContext {
            active: Some(path.to_string()),
            ..in_vault(&dir, "", false)
        };
        let error = runtime
            .run(&id("count-words"), context)
            .expect_err("not a vault file");
        assert!(error.contains("not a file in the vault"), "{path}: {error}");
    }
}

#[test]
fn the_vault_grant_lists_files_and_reads_the_metadata_cache() {
    let (dir, mut runtime) = with_other(
        r#"{"apiVersion":1,"readVault":true}"#,
        b"---\ntags: [a]\n1: one\n---\n# Heading\n\nSee [[Note]] #b\n",
    );
    std::fs::write(dir.path().join("Note.md"), "n").expect("Note.md");
    let outcome = runtime
        .run(&id("inspect"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(
        outcome.notices,
        [
            "files: Note.md, Other.md",
            "links: Note; headings: 1 Heading@4; sections: yaml, heading, paragraph; tags: 1; \
             frontmatter: {\"tags\":[\"a\"],\"1\":\"one\"}",
            "Missing.md: false",
            "resolves: Some(\"Other.md\")",
        ]
    );
    // Without the grant, none of it.
    let (dir, mut runtime) = with_other(ALL, b"a\n");
    assert!(runtime
        .run(&id("inspect"), in_vault(&dir, "", false))
        .expect_err("no vault read")
        .contains("vault read permission denied"));
}

const DATA: &str = r#"{"apiVersion":1,"pluginData":true}"#;

fn data_json(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path().join(".obsidian/plugins/test-guest/data.json")
}

#[test]
fn data_json_is_made_saved_and_loaded_as_the_plugin_writes_it() {
    let (dir, mut runtime) = loaded(DATA);
    let outcome = runtime
        .run(&id("count-runs"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(outcome.notices, ["runs: 1; now {\n  \"runs\": 1\n}"]);
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    assert_eq!(
        std::fs::read(data_json(&dir)).expect("written"),
        b"{\n  \"runs\": 1\n}"
    );
    runtime
        .run(&id("count-runs"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(
        std::fs::read(data_json(&dir)).expect("written"),
        b"{\n  \"runs\": 2\n}"
    );
}

#[test]
fn data_json_saved_unchanged_is_not_written_and_keeps_its_bom() {
    let (dir, mut runtime) = loaded(DATA);
    let theirs = b"\xef\xbb\xbf{\"a\":1,  \"b\" : [ ]}";
    std::fs::write(data_json(&dir), theirs).expect("data.json");
    let path = data_json(&dir);
    let mut permissions = std::fs::metadata(&path).expect("meta").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).expect("read-only");
    let outcome = runtime
        .run(&id("save-loaded"), in_vault(&dir, "", false))
        .expect("runs");
    assert!(
        outcome.written.is_empty() && outcome.errors.is_empty(),
        "{outcome:?}"
    );
    assert_eq!(std::fs::read(&path).expect("kept"), theirs);
    // A change keeps the mark.
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).expect("writable");
    runtime
        .run(&id("count-runs"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(
        std::fs::read(&path).expect("written"),
        b"\xef\xbb\xbf{\n  \"runs\": 2\n}"
    );
}

#[test]
fn data_json_takes_json_only_and_only_with_the_grant() {
    let (dir, mut runtime) = loaded(DATA);
    assert!(runtime
        .run(&id("save-garbage"), in_vault(&dir, "", false))
        .expect_err("not JSON")
        .contains("not JSON"));
    assert!(!data_json(&dir).exists());
    let (dir, mut runtime) = loaded(VAULT);
    assert!(runtime
        .run(&id("count-runs"), in_vault(&dir, "", false))
        .expect_err("no grant")
        .contains("plugin data permission denied"));
    assert!(!data_json(&dir).exists());
}

fn cached(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    files
}

#[test]
fn compiled_code_is_kept_outside_the_vault_and_used_again() {
    let (dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let cache = tempfile::tempdir().expect("a cache dir");
    let load = || {
        let (mut runtime, errors) = Runtime::load_by_hand(
            &vault,
            &[ID.to_string()],
            |_| false,
            Some(cache.path().to_path_buf()),
        );
        assert_eq!(errors, Vec::<String>::new());
        let outcome = runtime
            .run(&id("count-words"), note("one two", false))
            .expect("runs");
        assert_eq!(outcome.notices, ["Note.md: 2 words"]);
    };
    load();
    let files = cached(cache.path());
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].extension().unwrap(), "cwasm");
    let kept = std::fs::read(&files[0]).expect("kept");
    load();
    assert_eq!(std::fs::read(&files[0]).expect("kept"), kept);
    // Damaged code is not run: the component is compiled again and kept anew.
    let mut damaged = kept.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 0xff;
    std::fs::write(&files[0], &damaged).expect("damage");
    load();
    assert_eq!(std::fs::read(&files[0]).expect("kept"), kept);
    // Nothing went into the vault.
    assert!(!dir
        .path()
        .join(".obsidian/plugins/test-guest/scoria.cwasm")
        .exists());
    assert_eq!(cached(cache.path()).len(), 1);
}

#[test]
fn a_fence_language_is_rendered_as_the_plugins_markdown() {
    let (_dir, mut runtime) = loaded(ALL);
    assert!(runtime.claims("test-list"));
    assert!(!runtime.claims("Test-list") && !runtime.claims("rust"));
    assert_eq!(
        runtime.languages().next(),
        Some(("test-fail", "test-guest"))
    );
    assert_eq!(
        runtime.process("test-list", "a\nb", "Notes/N.md"),
        Some(Ok("- a\n- b\n\nIn *Notes/N.md*\n".to_string()))
    );
    assert_eq!(runtime.process("rust", "fn main() {}", "N.md"), None);
}

#[test]
fn a_processor_error_is_the_plugins_message() {
    let (_dir, mut runtime) = loaded(ALL);
    assert_eq!(
        runtime.process("test-fail", "x", "N.md"),
        Some(Err("cannot draw \"x\"".to_string()))
    );
}

#[test]
fn a_processor_sees_no_vault_whatever_it_was_granted() {
    let (_dir, mut runtime) = loaded(VAULT);
    let answer = runtime
        .process("test-vault", "N.md", "N.md")
        .expect("claimed")
        .expect("answers");
    assert!(answer.starts_with("refused:"), "{answer}");
}

#[test]
fn a_processor_that_never_returns_is_stopped_once() {
    let (_dir, mut runtime) = loaded(ALL);
    let started = Instant::now();
    let error = ticking(&mut runtime, |runtime| {
        runtime.process("test-spin", "x", "N.md")
    })
    .expect("claimed")
    .expect_err("stopped");
    assert!(error.contains("time limit"), "{error}");
    // The same block drawn again is not run again: nothing ticks now, so a
    // second run would never come back.
    assert_eq!(runtime.process("test-spin", "x", "N.md"), Some(Err(error)));
    assert!(started.elapsed() < Duration::from_secs(5));
    // And the plugin goes on.
    assert!(runtime.process("test-list", "a", "N.md").unwrap().is_ok());
}

#[test]
fn a_language_is_claimed_once() {
    let dir = tempfile::tempdir().expect("a temp dir");
    for folder in ["first", "second"] {
        let plugin = dir.path().join(".obsidian/plugins").join(folder);
        std::fs::create_dir_all(&plugin).expect("the plugin folder");
        std::fs::write(plugin.join("manifest.json"), manifest(folder, ALL)).expect("manifest");
        std::fs::write(plugin.join("scoria.wasm"), GUEST).expect("the component");
    }
    let vault = Vault::open(dir.path()).expect("a vault");
    let enabled = ["first".to_string(), "second".to_string()];
    let (runtime, errors) = load(&vault, &enabled, |_| false);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("second: code-block language"),
        "{errors:?}"
    );
    assert!(runtime.contains_command("first:count-words"));
    assert!(!runtime.contains_command("second:count-words"));
}

// ----- the settings tab ------------------------------------------------------

use scoria_plugin::settings::{Control, Setting, Value};
use scoria_plugin::SettingTab;

const DATA_AND_VAULT: &str =
    r#"{"apiVersion":1,"pluginData":true,"readVault":true,"writeVault":true}"#;

fn access(dir: &tempfile::TempDir) -> Option<Arc<dyn Access>> {
    Some(Arc::new(Vault::open(dir.path()).expect("the vault")) as Arc<dyn Access>)
}

/// The guest's tab as it stands.
fn tab(runtime: &mut Runtime, dir: &tempfile::TempDir) -> SettingTab {
    runtime.setting_tab(ID, access(dir)).expect("a tab")
}

fn rows(runtime: &mut Runtime, dir: &tempfile::TempDir) -> Vec<Setting> {
    tab(runtime, dir).settings.expect("rows")
}

fn setting(rows: &[Setting], id: &str) -> Setting {
    let found = rows.iter().find(|s| s.id == id && !s.heading);
    found.unwrap_or_else(|| panic!("no setting {id}")).clone()
}

fn change(
    runtime: &mut Runtime,
    dir: &tempfile::TempDir,
    id: &str,
    value: Value,
) -> Result<Outcome, String> {
    runtime.change_setting(ID, id, value, access(dir))
}

#[test]
fn a_plugin_describes_its_settings_tab_as_rows() {
    let (dir, mut runtime) = loaded(DATA);
    let tabs = runtime.setting_tabs(access(&dir));
    assert_eq!(tabs.len(), 1);
    assert_eq!(
        (tabs[0].plugin.as_str(), tabs[0].name.as_str()),
        (ID, "Test Guest")
    );
    assert!(tabs[0].keeps_data);
    let rows = tabs[0].settings.clone().expect("rows");
    assert!(rows[0].heading && rows[0].name == "Test settings");
    let loud = setting(&rows, "loud");
    assert_eq!(
        (loud.name.as_str(), loud.desc.as_str()),
        ("Loud", "Shout the count.")
    );
    assert_eq!(loud.control, Control::Toggle(false));
    assert!(matches!(
        setting(&rows, "notes").control,
        Control::TextArea(_)
    ));
    let Control::Dropdown(mode) = setting(&rows, "mode").control else {
        panic!("a dropdown");
    };
    assert_eq!(mode.value, "words");
    assert_eq!(mode.options[1].display, "Characters");
    let Control::Slider(size) = setting(&rows, "size").control else {
        panic!("a slider");
    };
    assert_eq!(
        (size.min, size.max, size.step, size.value),
        (0.0, 10.0, 0.5, 3.0)
    );
    assert!(setting(&rows, "locked").disabled);
    let Control::Button(reset) = setting(&rows, "reset").control else {
        panic!("a button");
    };
    assert!(reset.warning && !reset.cta && reset.text == "Reset");
    // Asking for the tab wrote nothing.
    assert!(!data_json(&dir).exists());
}

#[test]
fn a_change_is_saved_to_data_json_and_the_tab_follows_it() {
    let (dir, mut runtime) = loaded(DATA);
    // The Label row is there only while Loud is on.
    assert!(!rows(&mut runtime, &dir).iter().any(|s| s.id == "label"));
    let outcome = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    let after = rows(&mut runtime, &dir);
    assert_eq!(setting(&after, "loud").control, Control::Toggle(true));
    assert!(after.iter().any(|s| s.id == "label"));
    change(&mut runtime, &dir, "label", Value::Text("a \"b\"".into())).expect("text");
    change(&mut runtime, &dir, "notes", Value::Text("one\ntwo".into())).expect("text area");
    change(&mut runtime, &dir, "mode", Value::Dropdown("chars".into())).expect("dropdown");
    change(&mut runtime, &dir, "size", Value::Slider(7.5)).expect("slider");
    assert_eq!(
        std::fs::read_to_string(data_json(&dir)).expect("written"),
        r#"{"loud": true, "label": "a \"b\"", "notes": "one\ntwo", "mode": "chars", "size": 7.5}"#
    );
    // A plugin started afresh reads the same values back from the file.
    let vault = Vault::open(dir.path()).expect("the vault");
    let (mut again, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert_eq!(errors, Vec::<String>::new());
    let after = rows(&mut again, &dir);
    let Control::Text(label) = setting(&after, "label").control else {
        panic!("a text field");
    };
    assert_eq!(
        (label.value.as_str(), label.placeholder.as_str()),
        ("a \"b\"", "Label")
    );
    let Control::TextArea(notes) = setting(&after, "notes").control else {
        panic!("a text area");
    };
    assert_eq!(notes.value, "one\ntwo");
    // A button is a change too, and may post a notice.
    let outcome = change(&mut again, &dir, "reset", Value::Click).expect("reset");
    assert_eq!(outcome.notices, ["Settings reset"]);
    assert_eq!(std::fs::read(data_json(&dir)).expect("written"), b"{}");
}

#[test]
fn a_change_that_leaves_the_bytes_alone_writes_nothing_and_a_bom_is_kept() {
    let (dir, mut runtime) = loaded(DATA);
    let path = data_json(&dir);
    let theirs = "\u{feff}{\"loud\": false, \"label\": \"\", \"notes\": \"\", \"mode\": \"words\", \"size\": 3}";
    std::fs::write(&path, theirs).expect("data.json");
    let mut permissions = std::fs::metadata(&path).expect("meta").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).expect("read-only");
    // Set to what it already is: the same bytes, so no write is tried.
    let outcome = change(&mut runtime, &dir, "mode", Value::Dropdown("words".into())).expect("ok");
    assert!(
        outcome.written.is_empty() && outcome.errors.is_empty(),
        "{outcome:?}"
    );
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).expect("writable");
    change(&mut runtime, &dir, "size", Value::Slider(4.0)).expect("changed");
    let written = std::fs::read_to_string(&path).expect("written");
    assert!(written.starts_with("\u{feff}{\"loud\": false"), "{written}");
    assert!(written.ends_with("\"size\": 4}"), "{written}");
}

#[test]
fn the_host_refuses_a_change_the_tab_could_not_have_made() {
    let (dir, mut runtime) = loaded(DATA);
    let refused = [
        ("nothing", Value::Toggle(true), "displays no setting"),
        ("label", Value::Text("x".into()), "displays no setting"),
        ("locked", Value::Toggle(true), "disabled"),
        (
            "loud",
            Value::Text("yes".into()),
            "not one the setting's control holds",
        ),
        (
            "mode",
            Value::Dropdown("lines".into()),
            "not one of the dropdown's options",
        ),
        ("size", Value::Slider(11.0), "outside the slider's limits"),
        (
            "size",
            Value::Slider(f64::NAN),
            "outside the slider's limits",
        ),
        ("notes", Value::Text("a\r\nb".into()), "LF text"),
        (
            "reset",
            Value::Toggle(true),
            "not one the setting's control holds",
        ),
    ];
    for (id, value, why) in refused {
        let error = change(&mut runtime, &dir, id, value).expect_err(id);
        assert!(error.contains(why), "{id}: {error}");
    }
    assert!(!data_json(&dir).exists());
    // A slider's value lands on one of its steps.
    change(&mut runtime, &dir, "size", Value::Slider(7.3)).expect("changed");
    let Control::Slider(size) = setting(&rows(&mut runtime, &dir), "size").control else {
        panic!("a slider");
    };
    assert_eq!(size.value, 7.5);
    // A one-line field takes no line break.
    change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    let error = change(&mut runtime, &dir, "label", Value::Text("a\nb".into())).expect_err("\\n");
    assert!(error.contains("one line"), "{error}");
}

#[test]
fn a_change_that_fails_traps_or_never_returns_saves_nothing() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"line\n");
    let error = change(&mut runtime, &dir, "fail", Value::Click).expect_err("fails");
    assert_eq!(error, "failed after the save");
    let error = change(&mut runtime, &dir, "crash", Value::Click).expect_err("traps");
    assert!(error.contains("the plugin stopped"), "{error}");
    // The tab is displayed again, as Settings does after a change, so the
    // click that never returns is the only thing run while the epoch ticks.
    rows(&mut runtime, &dir);
    let started = Instant::now();
    let error = ticking(&mut runtime, |runtime| {
        change(runtime, &dir, "spin", Value::Click)
    })
    .expect_err("spins");
    assert!(
        error.contains("the setting's change ran past its time limit"),
        "{error}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!data_json(&dir).exists());
    // The plugin was started again each time, and goes on.
    assert_eq!(
        setting(&rows(&mut runtime, &dir), "loud").control,
        Control::Toggle(false)
    );
    change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert!(data_json(&dir).exists());
    // A change reads the vault as granted, and leaves its files to commands.
    let error = change(&mut runtime, &dir, "touch", Value::Click).expect_err("refused");
    assert!(error.contains("change the vault from a command"), "{error}");
    assert_eq!(other(&dir), b"line\n");
}

#[test]
fn a_tab_changes_nothing_while_it_is_displayed() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"line\n");
    let rows = rows(&mut runtime, &dir);
    let said = &rows
        .iter()
        .find(|s| s.name == "While displayed")
        .expect("the row")
        .desc;
    assert_eq!(
        said,
        "save: a settings tab changes nothing while it is displayed; \
         modify: a settings tab changes nothing while it is displayed"
    );
    assert!(!data_json(&dir).exists());
    assert_eq!(other(&dir), b"line\n");
}

#[test]
fn without_plugin_data_a_setting_lasts_until_the_plugin_starts_again() {
    let (dir, mut runtime) = loaded(ALL);
    assert!(!tab(&mut runtime, &dir).keeps_data);
    let outcome = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert!(outcome.written.is_empty(), "{outcome:?}");
    assert!(!data_json(&dir).exists());
    assert_eq!(
        setting(&rows(&mut runtime, &dir), "loud").control,
        Control::Toggle(true)
    );
    // A trap starts the plugin again, and what it held in memory is gone.
    change(&mut runtime, &dir, "crash", Value::Click).expect_err("traps");
    assert_eq!(
        setting(&rows(&mut runtime, &dir), "loud").control,
        Control::Toggle(false)
    );
}

/// A component built before the world had a `settings` interface, and so
/// for `plugin` alone, loads as it did, runs its commands and its code
/// blocks, and has no settings tab: the host asks it for none.
#[test]
fn a_component_built_for_the_0_8_world_loads_and_has_no_settings_tab() {
    let (dir, vault) = vault_with(ID, &manifest(ID, DATA_AND_VAULT));
    let component = dir.path().join(".obsidian/plugins/test-guest/scoria.wasm");
    std::fs::write(component, GUEST_0_8).expect("the component");
    let (mut runtime, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(runtime.commands().count(), 13);
    let outcome = runtime
        .run(&id("count-words"), in_vault(&dir, "one two three", false))
        .expect("runs");
    assert_eq!(outcome.notices, ["Note.md: 3 words"]);
    let outcome = runtime
        .run(&id("count-runs"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    assert_eq!(
        runtime.process("test-list", "a", "N.md"),
        Some(Ok("- a\n\nIn *N.md*\n".to_string()))
    );
    // No tab, and nothing of it is asked of the plugin.
    assert!(!runtime.has_setting_tab(ID));
    assert_eq!(runtime.setting_tab(ID, access(&dir)), None);
    assert!(runtime.setting_tabs(access(&dir)).is_empty());
    let error = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect_err("no tab");
    assert_eq!(error, "the plugin has no settings tab");
    // A trap starts it again as what it was.
    runtime
        .run(&id("crash"), in_vault(&dir, "", false))
        .expect_err("traps");
    assert!(!runtime.has_setting_tab(ID));
    assert!(runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .is_ok());
    // The guest built today is the one with the export.
    let (_dir, runtime) = loaded(DATA);
    assert!(runtime.has_setting_tab(ID));
    assert!(!runtime.has_setting_tab("not-loaded"));
}

#[test]
fn a_tab_may_list_no_rows_and_one_that_spins_says_so() {
    let (dir, mut runtime) = loaded(DATA);
    // The tab is the export: one that lists nothing is still a tab.
    std::fs::write(data_json(&dir), r#"{"tab": "none"}"#).expect("data.json");
    assert_eq!(tab(&mut runtime, &dir).settings, Ok(Vec::new()));
    assert_eq!(runtime.setting_tabs(access(&dir)).len(), 1);
    assert_eq!(runtime.setting_tab("not-loaded", access(&dir)), None);
    let error = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect_err("no row");
    assert!(error.contains("displays no setting"), "{error}");
    std::fs::write(data_json(&dir), r#"{"tab": "spin"}"#).expect("data.json");
    let started = Instant::now();
    let tab = ticking(&mut runtime, |runtime| tab(runtime, &dir));
    assert_eq!(
        tab.settings,
        Err("the settings tab ran past its time limit".to_string())
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    // The plugin's commands are still there.
    assert!(runtime.can_run(&id("append-line"), None));
}
