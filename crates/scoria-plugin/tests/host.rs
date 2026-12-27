//! The host against a real component: `guest.wasm`, built from `guest/` by
//! `jig plugin-guest`, in a vault made for each test. It has both optional
//! exports, the event handler and the settings tab; `guest-events.wasm`,
//! `guest-settings.wasm` and `guest-plain.wasm` are the same guest built with
//! one of them and with neither, `guest-workspace.wasm` with the vault's
//! handler and the workspace events' and no tab, and `guest-protocol.wasm`
//! with the links' handler alone (`guest-protocol-late.wasm` is one whose
//! handler changes a file and then does not answer `ok`). `guest-0.8.wasm` is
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

use scoria_plugin::{
    link_takeovers, remember_link_owners, Access, Enabled, LinkOwner, LinkTakeover, OpenNote,
    Outcome, RunContext, Runtime,
};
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
    let read = Enabled::read(vault, enabled);
    Runtime::load_by_hand(&leave(vault), vault, &read, reserved, None)
}

/// Leave to run the plugins of `vault`: a real answer, in a configuration
/// folder that lasts as long as the test's thread.
fn leave(vault: &Vault) -> scoria_vault::restricted::Leave {
    use scoria_vault::restricted::{read_in, write_in};
    thread_local! {
        static CONFIG: tempfile::TempDir = tempfile::tempdir().expect("a configuration folder");
    }
    CONFIG.with(|config| {
        let config = Some(config.path());
        write_in(config, vault.root(), false).expect("an answer");
        let switch = read_in(config, vault.root());
        switch.leave().expect("leave").clone()
    })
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
        let read = Enabled::read(&vault, &[ID.to_string()]);
        let (_, errors) = Runtime::load_by_hand(&leave(&vault), &vault, &read, |_| false, kept);
        assert_eq!(errors, Vec::<String>::new());
        cache
    });
    cache.path().to_path_buf()
}

fn loaded(scoria: &str) -> (tempfile::TempDir, Runtime) {
    let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
    let read = Enabled::read(&vault, &[ID.to_string()]);
    let kept = Some(compiled());
    let (runtime, errors) = Runtime::load_by_hand(&leave(&vault), &vault, &read, |_| false, kept);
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
    assert_eq!(commands.len(), 16);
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
    // An id that is a path. (One that is only not there is no error:
    // `an_enabled_plugin_that_is_gone_is_missing_not_an_error`.)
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

/// `metadata.file` of a note that starts with a byte order mark lists the
/// heading on its first line, as `vault.read`'s text (the mark taken off)
/// shows it.
#[test]
fn the_metadata_of_a_bom_note_has_its_first_heading() {
    let (dir, mut runtime) = with_other(
        r#"{"apiVersion":1,"readVault":true}"#,
        "\u{feff}# Heading\n\nSee [[Note]] #b\n".as_bytes(),
    );
    std::fs::write(dir.path().join("Note.md"), "n").expect("Note.md");
    let outcome = runtime
        .run(&id("inspect"), in_vault(&dir, "", false))
        .expect("runs");
    assert_eq!(
        outcome.notices[1],
        "links: Note; headings: 1 Heading@0; sections: heading, paragraph; tags: 1; frontmatter: "
    );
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
            &leave(&vault),
            &vault,
            &Enabled::read(&vault, &[ID.to_string()]),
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

// ---- Events ---------------------------------------------------------------

use scoria_plugin::{Delivery, Event, Renamed};

/// The guest built without its event handler and its settings tab: a
/// component of `plugin` alone.
const PLAIN: &[u8] = include_bytes!("guest-plain.wasm");

const EVERY_EVENT: &str =
    r#"["create","modify","delete","rename","changed","deleted","resolve","resolved"]"#;

/// A manifest's `scoria` object with `grants` and every event listed.
fn listening(grants: &str) -> String {
    format!(r#"{{"apiVersion":1,{grants},"events":{EVERY_EVENT}}}"#)
}

fn modify(path: &str) -> Event {
    Event::Modify(path.to_string())
}

/// The vault at `dir` with nothing open: what a delivery runs against.
fn vault_only(dir: &tempfile::TempDir) -> RunContext {
    RunContext {
        active: None,
        open: Vec::new(),
        access: Some(Arc::new(Vault::open(dir.path()).expect("the vault")) as Arc<dyn Access>),
    }
}

/// One delivery to the test guest that its handler answered `Ok`.
fn delivered(runtime: &mut Runtime, context: RunContext) -> (usize, Outcome) {
    let Delivery {
        plugin,
        events,
        result,
    } = runtime.deliver_events(ID, context).expect("a delivery");
    assert_eq!(plugin, ID);
    (events, result.expect("the handler returns"))
}

/// One delivery that the handler did not answer `Ok`: what went wrong.
fn undelivered(runtime: &mut Runtime, context: RunContext) -> String {
    let delivery = runtime.deliver_events(ID, context).expect("a delivery");
    delivery.result.expect_err("the handler fails")
}

#[test]
fn a_handler_is_given_what_happened_in_order_and_may_call_the_host() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    std::fs::write(dir.path().join("Meta.md"), "# One\n\n## Two\n").expect("Meta.md");
    assert!(runtime.wants_events());
    assert!(runtime.pending_events().is_empty());
    runtime.queue_events([
        Event::Delete("Gone.md".into()),
        Event::Rename(Renamed {
            path: "New.md".into(),
            old_path: "Old.md".into(),
        }),
        Event::Create("Meta.md".into()),
        Event::Deleted("Gone.md".into()),
        Event::Changed("Meta.md".into()),
        Event::Resolve("Meta.md".into()),
        Event::Resolved,
    ]);
    assert_eq!(runtime.pending_events(), [ID]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 7);
    assert_eq!(
        outcome.notices,
        [
            "events: delete Gone.md, rename Old.md -> New.md, create Meta.md, deleted Gone.md, \
             changed Meta.md, resolve Meta.md, resolved",
            "Meta.md: 2 headings",
        ]
    );
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
}

#[test]
fn a_plugin_hears_only_the_events_its_manifest_lists() {
    let (dir, mut runtime) = loaded(r#"{"apiVersion":1,"readVault":true,"events":["modify"]}"#);
    runtime.queue_events([
        Event::Create("A.md".into()),
        modify("A.md"),
        Event::Changed("A.md".into()),
        Event::Resolved,
    ]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: modify A.md"]);
    // No events listed: nothing is queued, and the handler is never called.
    let (dir, mut runtime) = loaded(VAULT);
    assert!(!runtime.wants_events());
    runtime.queue_events([modify("A.md")]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
}

#[test]
fn a_component_without_the_handler_loads_unless_it_lists_events() {
    let plain = |scoria: &str| {
        let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
        std::fs::write(
            dir.path().join(".obsidian/plugins/test-guest/scoria.wasm"),
            PLAIN,
        )
        .expect("the component");
        load(&vault, &[ID.to_string()], |_| false)
    };
    let (mut runtime, errors) = plain(ALL);
    assert_eq!(errors, Vec::<String>::new());
    assert!(!runtime.wants_events());
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());
    let (runtime, errors) = plain(&listening(r#""readVault":true"#));
    assert_eq!(runtime.commands().count(), 0);
    assert!(errors[0].contains("does not export"), "{errors:?}");
}

#[test]
fn a_manifest_lists_known_events_once_and_with_a_read_grant() {
    let refused = |scoria: &str| {
        let (_dir, vault) = vault_with(ID, &manifest(ID, scoria));
        let (runtime, errors) = load(&vault, &[ID.to_string()], |_| false);
        assert_eq!(runtime.commands().count(), 0, "{scoria}");
        errors.join("; ")
    };
    assert!(
        refused(r#"{"apiVersion":1,"readVault":true,"events":["layout-change"]}"#)
            .contains("unknown or repeated event")
    );
    assert!(
        refused(r#"{"apiVersion":1,"readVault":true,"events":["modify","modify"]}"#)
            .contains("unknown or repeated event")
    );
    assert!(
        refused(r#"{"apiVersion":1,"writeVault":true,"events":["modify"]}"#)
            .contains("events need readVault or readActiveNote")
    );
}

#[test]
fn the_active_note_grant_hears_of_the_active_note_alone() {
    let (dir, mut runtime) = loaded(&listening(r#""readActiveNote":true"#));
    let queue = |runtime: &mut Runtime| {
        runtime.queue_events([
            modify("Other.md"),
            modify("Note.md"),
            Event::Changed("Note.md".into()),
            Event::Create("New.md".into()),
            Event::Resolved,
        ]);
    };
    queue(&mut runtime);
    let (events, outcome) = delivered(&mut runtime, in_vault(&dir, "one", true));
    assert_eq!(events, 2);
    assert_eq!(outcome.notices, ["events: modify Note.md, changed Note.md"]);
    // With no note active there is nothing it may hear, and nothing waits.
    queue(&mut runtime);
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
    assert!(runtime.pending_events().is_empty());
}

#[test]
fn events_that_repeat_are_one_and_a_flood_arrives_in_batches() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    for _ in 0..10 {
        runtime.queue_events([modify("A.md"), Event::Changed("A.md".into())]);
    }
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 2);
    assert_eq!(outcome.notices, ["events: modify A.md, changed A.md"]);
    // 3000 files arriving at once: three calls, each within a command's
    // limit. No tick comes here to stop one that was not, so each call's
    // cost is measured against the limit, as the large note's is.
    runtime.queue_events((0..3000).map(|n| Event::Create(format!("N{n:04}.md"))));
    let within_the_limit = |runtime: &mut Runtime| {
        let (before, started) = (on_processor(), Instant::now());
        let delivery = delivered(runtime, vault_only(&dir));
        let spent = match (before, on_processor()) {
            (Some(before), Some(after)) => after.saturating_sub(before),
            _ => started.elapsed(),
        };
        assert!(spent < Duration::from_millis(95), "{spent:?}");
        delivery
    };
    let (events, outcome) = within_the_limit(&mut runtime);
    assert_eq!(events, 1024);
    assert_eq!(
        outcome.notices,
        ["events: 1024 from create N0000.md to create N1023.md"]
    );
    assert_eq!(runtime.pending_events(), [ID]);
    assert_eq!(within_the_limit(&mut runtime).0, 1024);
    let (events, outcome) = within_the_limit(&mut runtime);
    assert_eq!(events, 952);
    assert_eq!(
        outcome.notices,
        ["events: 952 from create N2048.md to create N2999.md"]
    );
    assert!(runtime.pending_events().is_empty());
}

/// What a handler is told last about a file is what happened to it last. An
/// event is left out only when it repeats the one waiting before it in the
/// same history of the same file -- the file, its record, its links -- so a
/// note made, deleted and made again while its events wait is not left as
/// `create`, `delete`, which is a note that is gone.
#[test]
fn the_last_event_waiting_about_a_file_is_what_last_happened_to_it() {
    let create = |p: &str| Event::Create(p.to_string());
    let delete = |p: &str| Event::Delete(p.to_string());
    let changed = |p: &str| Event::Changed(p.to_string());
    let deleted = |p: &str| Event::Deleted(p.to_string());
    let moved = |from: &str, to: &str| {
        Event::Rename(Renamed {
            path: to.to_string(),
            old_path: from.to_string(),
        })
    };
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    let told = |runtime: &mut Runtime| delivered(runtime, vault_only(&dir)).1.notices;
    runtime.queue_events([create("X.md"), changed("X.md")]);
    runtime.queue_events([delete("X.md"), deleted("X.md")]);
    runtime.queue_events([create("X.md"), changed("X.md")]);
    // Repeats of the last one are still one.
    runtime.queue_events([create("X.md"), changed("X.md"), changed("X.md")]);
    assert_eq!(
        told(&mut runtime),
        ["events: create X.md, changed X.md, delete X.md, deleted X.md, create X.md, changed X.md"]
    );
    // One history does not hide another: the record is indexed again
    // between two writes, and both writes are one `modify`.
    runtime.queue_events([modify("X.md"), changed("X.md"), modify("X.md")]);
    assert_eq!(told(&mut runtime), ["events: modify X.md, changed X.md"]);
    // A file moved there and back and there again is three moves, and what
    // is said of a name after a move is not a repeat of what was said of
    // it before.
    runtime.queue_events([
        create("B.md"),
        moved("B.md", "C.md"),
        create("B.md"),
        moved("C.md", "B2.md"),
        moved("B2.md", "C.md"),
        moved("C.md", "B2.md"),
    ]);
    assert_eq!(
        told(&mut runtime),
        [
            "events: create B.md, rename B.md -> C.md, create B.md, rename C.md -> B2.md, \
          rename B2.md -> C.md, rename C.md -> B2.md"
        ]
    );
    // An event delivered is no longer waiting, so the next one is told.
    runtime.queue_events([create("X.md")]);
    assert_eq!(told(&mut runtime), ["events: create X.md"]);
    // The flood is still bounded: a file flapping for ever is two events a
    // turn and stops at the limit like anything else.
    for _ in 0..40_000 {
        runtime.queue_events([create("F.md"), delete("F.md")]);
    }
    let mut calls = 0;
    let mut errors = Vec::new();
    while !runtime.pending_events().is_empty() {
        let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
        assert!(events <= 1024);
        errors.extend(outcome.errors);
        calls += 1;
    }
    // The 65,536 that waited, and before them the word that some were lost.
    assert_eq!(calls, 65);
    assert_eq!(
        errors,
        ["7232 events were dropped: 65536 were already waiting"]
    );
}

#[test]
fn more_events_than_may_wait_are_dropped_and_said_so() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events((0..70_000).map(|n| Event::Create(format!("N{n}.md"))));
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1024);
    assert_eq!(
        outcome.errors,
        ["4464 events were dropped: 65536 were already waiting"]
    );
    // The handler is told too, before anything else: what it keeps from
    // events is short of some.
    assert_eq!(
        outcome.notices,
        ["events: 1024 from rescan to create N1022.md"]
    );
    // Said once, to both.
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert!(outcome.errors.is_empty());
    assert_eq!(
        outcome.notices,
        ["events: 1024 from create N1023.md to create N2046.md"]
    );
}

/// `rescan` is the host's, not the vault's: a handler is given it whatever
/// its manifest lists and whichever grant it reads by, alone if nothing else
/// waits, and a manifest cannot ask for it.
#[test]
fn a_handler_is_told_to_look_again_after_events_were_lost() {
    let scoria = r#"{"apiVersion":1,"readActiveNote":true,"events":["modify"]}"#;
    let (dir, mut runtime) = loaded(scoria);
    let active = |dir: &tempfile::TempDir| RunContext {
        active: Some("Crash.md".to_string()),
        ..vault_only(dir)
    };
    runtime.queue_events([modify("Crash.md")]);
    let error = undelivered(&mut runtime, active(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    assert_eq!(runtime.pending_events(), [ID]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: rescan"]);
    assert!(runtime.pending_events().is_empty());
    // A handler that fails with an error of its own lost nothing: it was
    // given the batch and answered.
    runtime.queue_events([modify("Fail.md")]);
    let failing = RunContext {
        active: Some("Fail.md".to_string()),
        ..vault_only(&dir)
    };
    undelivered(&mut runtime, failing);
    assert!(runtime.pending_events().is_empty());
    let (_dir, vault) = vault_with(
        ID,
        &manifest(
            ID,
            r#"{"apiVersion":1,"readVault":true,"events":["rescan"]}"#,
        ),
    );
    let (_, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert!(
        errors[0].contains("unknown or repeated event"),
        "{errors:?}"
    );
}

#[test]
fn a_handlers_own_write_is_not_handed_back_to_it() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true,"writeVault":true"#));
    let path = dir.path().join("Loop.md");
    std::fs::write(&path, "one\r\n").expect("Loop.md");
    // Somebody changed Loop.md; the handler answers by appending a line.
    runtime.queue_events([modify("Loop.md"), Event::Changed("Loop.md".into())]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.written, ["Loop.md"]);
    let after = "one\r\nAppended by the test guest.\r\n";
    assert_eq!(std::fs::read_to_string(&path).expect("read"), after);
    // The watcher reports that write, perhaps twice. The file holds what
    // the handler left there, so the handler is not called again.
    for _ in 0..2 {
        runtime.queue_events([
            modify("Loop.md"),
            Event::Changed("Loop.md".into()),
            Event::Resolve("Loop.md".into()),
            Event::Resolved,
        ]);
        assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
        assert!(runtime.pending_events().is_empty());
    }
    assert_eq!(std::fs::read_to_string(&path).expect("read"), after);
    // Anything else in the batch still arrives.
    runtime.queue_events([modify("Loop.md"), modify("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: modify B.md"]);
    // A change that is somebody else's does, and is answered again.
    std::fs::write(&path, "two\n").expect("Loop.md");
    runtime.queue_events([modify("Loop.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.written, ["Loop.md"]);
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "two\nAppended by the test guest.\n"
    );
}

#[test]
fn a_handlers_edit_of_an_open_note_is_not_handed_back_either() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true,"writeVault":true"#));
    let open = |text: &str| RunContext {
        active: Some("Loop.md".to_string()),
        open: vec![OpenNote {
            path: "Loop.md".to_string(),
            text: text.to_string(),
            editable: true,
        }],
        ..vault_only(&dir)
    };
    runtime.queue_events([modify("Loop.md")]);
    let (_, outcome) = delivered(&mut runtime, open("one\n"));
    let edited = "one\nAppended by the test guest.\n";
    assert_eq!(outcome.edits, [("Loop.md".to_string(), edited.to_string())]);
    // The editor saves the edit, and the save comes back as a `modify`.
    runtime.queue_events([modify("Loop.md")]);
    assert!(runtime.deliver_events(ID, open(edited)).is_none());
    // The user typed on before the save: that is theirs.
    runtime.queue_events([modify("Loop.md")]);
    let typed = "one\nAppended by the test guest.\nmore\n";
    let (_, outcome) = delivered(&mut runtime, open(typed));
    assert_eq!(outcome.edits.len(), 1);
}

#[test]
fn a_handler_that_fails_changes_nothing() {
    let grants = listening(r#""readVault":true,"writeVault":true"#);
    let (dir, mut runtime) = with_other(&grants, b"a\n");
    runtime.queue_events([modify("Fail.md")]);
    assert_eq!(
        undelivered(&mut runtime, vault_only(&dir)),
        "the handler failed"
    );
    assert_eq!(other(&dir), b"a\n");
}

#[test]
fn a_handler_that_traps_loses_its_batch_and_the_plugin_goes_on() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events([modify("A.md"), modify("Crash.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    // The batch is not tried again: the handler is told it lost one, the
    // next one arrives, and commands run.
    assert_eq!(runtime.pending_events(), [ID]);
    runtime.queue_events([modify("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: rescan, modify B.md"]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .is_ok());
}

#[test]
fn a_handler_that_never_returns_is_stopped_at_a_commands_limit() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events([modify("Spin.md")]);
    let started = Instant::now();
    // The epoch ticks around the one call that is meant never to return.
    let error = ticking(&mut runtime, |runtime| {
        undelivered(runtime, vault_only(&dir))
    });
    assert!(
        error.contains("event handler ran past its time limit"),
        "{error}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    // The plugin was started again, there and then or at this delivery
    // (a restart made while the epoch ticks may miss its own ticks), and
    // the handler called is the new instance's.
    runtime.queue_events([modify("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: rescan, modify B.md"]);
}

#[test]
fn a_handler_that_keeps_trapping_gets_no_more_events() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    for round in 1..=3 {
        runtime.queue_events([modify("Crash.md")]);
        let error = undelivered(&mut runtime, vault_only(&dir));
        assert_eq!(
            error.contains("no more events"),
            round == 3,
            "{round}: {error}"
        );
    }
    assert!(!runtime.wants_events());
    runtime.queue_events([modify("B.md")]);
    assert!(runtime.pending_events().is_empty());
    // Its commands are still there.
    assert!(runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .is_ok());
    // A trap between two deliveries that return is not held against it.
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    for path in ["Crash.md", "Crash.md", "B.md", "Crash.md", "Crash.md"] {
        runtime.queue_events([modify(path)]);
        runtime
            .deliver_events(ID, vault_only(&dir))
            .expect("a delivery");
    }
    assert!(runtime.wants_events());
}

/// A handler that answers every event with an error of its own is said to
/// have failed three times and then no more, and goes on being called: it
/// was given its events, and what it cannot do now it may do later.
#[test]
fn a_handler_that_keeps_failing_is_said_so_three_times() {
    let grants = listening(r#""readVault":true,"writeVault":true"#);
    let (dir, mut runtime) = with_other(&grants, b"a\n");
    let mut tell = |path: &str| {
        runtime.queue_events([modify(path)]);
        runtime.deliver_events(ID, vault_only(&dir))
    };
    // Two failures with one that worked after them are not three in a row.
    for path in ["Fail.md", "Fail.md"] {
        let error = tell(path).expect("said").result.expect_err("fails");
        assert_eq!(error, "the handler failed");
    }
    assert!(tell("A.md").expect("called").result.is_ok());
    for round in 1..=3 {
        let error = tell("Fail.md").expect("said").result.expect_err("fails");
        assert!(error.starts_with("the handler failed"), "{error}");
        assert_eq!(error.contains("not shown again"), round == 3, "{error}");
    }
    for _ in 0..5 {
        assert!(tell("Fail.md").is_none());
    }
    // Still called, and heard when it works; the errors stay unsaid.
    let outcome = tell("B.md").expect("called").result.expect("works");
    assert_eq!(outcome.notices, ["events: modify B.md"]);
    assert!(tell("Fail.md").is_none());
    // A trap is another matter: it is said, and three end the events.
    // Errors between the traps do not make them fewer.
    for round in 1..=3 {
        let error = tell("Crash.md").expect("said").result.expect_err("traps");
        assert_eq!(error.contains("no more events"), round == 3, "{error}");
        assert!(tell("Fail.md").is_none());
    }
    assert!(!runtime.wants_events());
}

/// `component` with a core module of its own added for each of `modules`: a
/// memory of so many pages, which its start function grows by so many more,
/// trapping if it may not.
fn with_memories(component: &[u8], modules: &[(u32, u32)]) -> Vec<u8> {
    /// LEB128 with a zero group to spare, so it reads the same signed.
    fn leb(n: u32) -> [u8; 4] {
        let group = |at: u32| ((n >> at) & 0x7f) as u8 | 0x80;
        [group(0), group(7), group(14), 0]
    }
    fn section(id: u8, body: &[u8]) -> Vec<u8> {
        [&[id][..], &leb(body.len() as u32), body].concat()
    }
    // How many core modules the component has: its sections with id 1.
    let (mut at, mut index) = (8, 0);
    while at < component.len() {
        index += u32::from(component[at] == 1);
        at += 1;
        let (mut size, mut shift) = (0, 0);
        loop {
            let byte = component[at];
            at += 1;
            size |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        at += size;
    }
    let mut out = component.to_vec();
    for (pages, more) in modules {
        // No locals; i32.const more, memory.grow, i32.const -1, i32.eq,
        // if, unreachable, end, end.
        let grow = [
            &[0, 0x41][..],
            &leb(*more),
            &[0x40, 0, 0x41, 0x7f, 0x46, 0x04, 0x40, 0, 0x0b, 0x0b],
        ]
        .concat();
        let module = [
            b"\0asm\x01\0\0\0".to_vec(),
            section(1, &[1, 0x60, 0, 0]),
            section(3, &[1, 0]),
            section(5, &[&[1, 0][..], &leb(*pages)].concat()),
            section(8, &[0]),
            section(10, &[&[1][..], &leb(grow.len() as u32), &grow].concat()),
        ]
        .concat();
        out.extend(section(1, &module));
        out.extend(section(2, &[&[1, 0][..], &leb(index), &[0]].concat()));
        index += 1;
    }
    out
}

/// A plugin's memories come to 32 MiB together, in however many modules and
/// whether they start at their size or grow to it.
#[test]
fn a_plugins_memories_have_one_limit_together() {
    let load = |modules: &[(u32, u32)]| {
        let (_dir, runtime, errors) = with_component(&with_memories(GUEST, modules), ALL);
        assert_eq!(runtime.commands().count() == 0, !errors.is_empty());
        errors
    };
    // 25 MiB in one, and in two halves, beside the guest's own.
    assert_eq!(load(&[(1, 400)]), Vec::<String>::new());
    assert_eq!(load(&[(200, 0), (1, 200)]), Vec::<String>::new());
    // Twelve of 31 MiB each, which are 372 MiB.
    let errors = load(&[(496, 0); 12]);
    assert!(
        errors.len() == 1 && errors[0].contains("exceeds memory limits"),
        "{errors:?}"
    );
    // Growth is refused as `memory.grow` refuses it, with -1, on which the
    // module traps.
    let errors = load(&[(1, 300), (1, 300)]);
    assert!(
        errors.len() == 1 && errors[0].contains("wasm"),
        "{errors:?}"
    );
}

#[test]
fn a_handler_keeps_its_count_in_data_json() {
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true,"pluginData":true"#));
    runtime.queue_events([modify("A.md"), modify("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    runtime.queue_events([modify("A.md")]);
    delivered(&mut runtime, vault_only(&dir));
    assert_eq!(
        std::fs::read(data_json(&dir)).expect("written"),
        b"{\"events\":3}"
    );
}

#[test]
fn a_handler_that_writes_on_resolved_alone_is_not_called_by_its_own_write() {
    // It lists `resolved` and nothing a write is told by, so the echo of
    // its write reaches its queue as a `resolved` with nothing before it.
    let (dir, mut runtime) =
        loaded(r#"{"apiVersion":1,"readVault":true,"writeVault":true,"events":["resolved"]}"#);
    let path = dir.path().join("Stamp.md");
    std::fs::write(&path, "one\n").expect("Stamp.md");
    let report = |runtime: &mut Runtime| {
        runtime.queue_events([
            modify("Stamp.md"),
            Event::Changed("Stamp.md".into()),
            Event::Resolve("Stamp.md".into()),
            Event::Resolved,
        ]);
    };
    runtime.queue_events([Event::Resolved]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.written, ["Stamp.md"]);
    let after = "one\nAppended by the test guest.\n";
    // The watcher reports that write, perhaps twice: not a call, or the
    // handler would write again for as long as the vault is open.
    for _ in 0..2 {
        report(&mut runtime);
        assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
        assert!(runtime.pending_events().is_empty());
    }
    assert_eq!(std::fs::read_to_string(&path).expect("read"), after);
    // Somebody else's change to the same file is told, as a `resolved`.
    std::fs::write(&path, "two\n").expect("Stamp.md");
    report(&mut runtime);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: resolved"]);
    assert_eq!(outcome.written, ["Stamp.md"]);
}

/// The host's `Event` is derived by hand and the handler is looked up by
/// name, so both are held against the world's own text: a case added, moved
/// or renamed there, or a new package version, fails here rather than when a
/// plugin built from the new world is loaded.
#[test]
fn the_hosts_events_are_the_worlds_in_its_order_and_under_its_name() {
    let wit = include_str!("../wit/plugin.wit");
    let package = wit
        .lines()
        .find_map(|line| line.trim().strip_prefix("package "))
        .expect("the package line")
        .trim_end_matches(';');
    let (name, version) = package.split_once('@').expect("a versioned package");
    let renamed = Renamed {
        path: "New.md".into(),
        old_path: "Old.md".into(),
    };
    // One of each, in the order the enum declares them.
    let cases = [
        Event::Create("A.md".into()),
        Event::Modify("A.md".into()),
        Event::Delete("A.md".into()),
        Event::Rename(renamed),
        Event::Changed("A.md".into()),
        Event::Deleted("A.md".into()),
        Event::Resolve("A.md".into()),
        Event::Resolved,
        Event::Rescan,
    ];
    // The ones a manifest may list, and after them the host's own.
    let declared: Vec<&str> = cases.iter().map(Event::name).collect();
    let listed = scoria_plugin::EVENT_NAMES;
    assert_eq!(declared, [listed, &["rescan"]].concat());
    let variant = wit
        .split_once("variant event {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the event variant")
        .0;
    let in_world: Vec<&str> = variant
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .map(|line| line.split(['(', ',']).next().expect("a case name"))
        .collect();
    assert_eq!(in_world, declared);
    // The built guest is of this world: it takes one of each (`rescan`,
    // which nothing but the host queues, after a batch lost to a trap),
    // and the host looks for the handler under the package's name and
    // version.
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events([modify("Crash.md")]);
    undelivered(&mut runtime, vault_only(&dir));
    runtime.queue_events(cases);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 9);
    assert_eq!(outcome.notices, ["events: 9 from rescan to resolved"]);
    let export = format!("{name}/events@{version}");
    let (dir, vault) = vault_with(ID, &manifest(ID, &listening(r#""readVault":true"#)));
    std::fs::write(
        dir.path().join(".obsidian/plugins/test-guest/scoria.wasm"),
        PLAIN,
    )
    .expect("the component");
    let (_, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert!(errors[0].contains(&export), "{errors:?}");
}

// ---- Events and the settings tab together -----------------------------------

/// The guest built with one of its two optional exports: a component of
/// `plugin-events`, and one of `plugin-settings`.
const EVENTS_ONLY: &[u8] = include_bytes!("guest-events.wasm");
const SETTINGS_ONLY: &[u8] = include_bytes!("guest-settings.wasm");

/// `pluginData` for the tab's settings and the handler's count, `readVault`
/// for the events.
const DATA_AND_EVENTS: &str =
    r#"{"apiVersion":1,"pluginData":true,"readVault":true,"events":["modify"]}"#;

/// `component` installed as the test guest with that manifest, loaded by hand.
fn with_component(component: &[u8], scoria: &str) -> (tempfile::TempDir, Runtime, Vec<String>) {
    let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
    std::fs::write(
        dir.path().join(".obsidian/plugins/test-guest/scoria.wasm"),
        component,
    )
    .expect("the component");
    let (runtime, errors) = load(&vault, &[ID.to_string()], |_| false);
    (dir, runtime, errors)
}

fn data(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(data_json(dir)).expect("data.json")
}

/// A component of `plugin-events-settings` has its tab and hears its events,
/// and the two do not get in each other's way: a setting's change is no
/// event and calls no handler, a tab asked for leaves the waiting events
/// waiting, and what each keeps in `data.json` the other leaves there.
#[test]
fn a_plugin_with_both_exports_has_its_tab_and_hears_its_events() {
    let (dir, mut runtime) = loaded(DATA_AND_EVENTS);
    assert!(runtime.has_setting_tab(ID));
    assert!(runtime.wants_events());
    // A change saves `data.json`. The host queues nothing for it: events
    // are what the app tells of the vault's files, and the configuration
    // folder holds none of them.
    let outcome = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
    // The handler counts its events in the same file, beside the settings.
    runtime.queue_events([modify("A.md"), modify("B.md")]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 2);
    assert_eq!(outcome.written, [".obsidian/plugins/test-guest/data.json"]);
    assert_eq!(
        data(&dir),
        r#"{"events":2, "loud": true, "label": "", "notes": "", "mode": "words", "size": 3}"#
    );
    // The tab asked again shows the settings as they are, and its next
    // change keeps the handler's count.
    let after = rows(&mut runtime, &dir);
    assert_eq!(setting(&after, "loud").control, Control::Toggle(true));
    change(&mut runtime, &dir, "mode", Value::Dropdown("chars".into())).expect("changed");
    assert_eq!(
        data(&dir),
        r#"{"events":2, "loud": true, "label": "", "notes": "", "mode": "chars", "size": 3}"#
    );
    // Events that wait while the tab is displayed or changed still wait:
    // neither is a delivery.
    runtime.queue_events([modify("C.md")]);
    rows(&mut runtime, &dir);
    change(&mut runtime, &dir, "size", Value::Slider(4.0)).expect("changed");
    assert_eq!(runtime.pending_events(), [ID]);
    // A change that traps starts the plugin again. The events waiting are
    // the host's to keep, none was lost, and the trap is not held against
    // the handler: no `rescan`, no strike.
    change(&mut runtime, &dir, "crash", Value::Click).expect_err("traps");
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: modify C.md"]);
    assert!(data(&dir).starts_with(r#"{"events":3, "loud": true"#));
    // And a handler that traps starts it again too: the tab is the new
    // instance's, with the settings the file holds.
    runtime.queue_events([modify("Crash.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    let after = rows(&mut runtime, &dir);
    assert_eq!(setting(&after, "loud").control, Control::Toggle(true));
    change(&mut runtime, &dir, "loud", Value::Toggle(false)).expect("changed");
    assert!(data(&dir).starts_with(r#"{"events":3, "loud": false"#));
    // The handler is still owed the word that it lost a batch.
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: rescan"]);
}

/// Each optional export is looked for on its own. A component with the
/// handler alone hears events and has no tab; one with the tab alone has
/// its tab and, listing events, is refused for the handler it lacks; a
/// component of `plugin` alone -- today's, or the one releases 0.8.1 and
/// 0.8.2 shipped -- has neither and loads all the same.
#[test]
fn a_component_may_have_one_of_the_two_exports_or_neither() {
    // The handler alone.
    let (dir, mut runtime, errors) = with_component(EVENTS_ONLY, DATA_AND_EVENTS);
    assert_eq!(errors, Vec::<String>::new());
    assert!(runtime.wants_events());
    assert!(!runtime.has_setting_tab(ID));
    assert!(runtime.setting_tabs(access(&dir)).is_empty());
    let error = change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect_err("no tab");
    assert_eq!(error, "the plugin has no settings tab");
    runtime.queue_events([modify("A.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: modify A.md"]);
    assert_eq!(data(&dir), r#"{"events":1}"#);
    // The tab alone.
    let (dir, mut runtime, errors) = with_component(SETTINGS_ONLY, DATA);
    assert_eq!(errors, Vec::<String>::new());
    assert!(runtime.has_setting_tab(ID));
    assert!(!runtime.wants_events());
    change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert!(data(&dir).starts_with(r#"{"loud": true"#));
    runtime.queue_events([modify("A.md")]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
    // A manifest that lists events asks for the handler, whatever else the
    // component exports.
    for component in [SETTINGS_ONLY, PLAIN, GUEST_0_8] {
        let (_dir, runtime, errors) = with_component(component, DATA_AND_EVENTS);
        assert_eq!(runtime.commands().count(), 0);
        assert!(
            errors[0].contains("does not export scoria:plugin/events@0.1.0"),
            "{errors:?}"
        );
    }
    // Neither: a component of `plugin` alone.
    for component in [PLAIN, GUEST_0_8] {
        let (dir, mut runtime, errors) = with_component(component, DATA_AND_VAULT);
        assert_eq!(errors, Vec::<String>::new());
        // The three suggest commands came after 0.8.
        let commands = if component == GUEST_0_8 { 13 } else { 16 };
        assert_eq!(runtime.commands().count(), commands);
        assert!(!runtime.has_setting_tab(ID));
        assert!(!runtime.has_menus(ID));
        assert!(!runtime.wants_events());
        runtime.queue_events([modify("A.md")]);
        assert!(runtime.pending_events().is_empty());
        assert!(runtime
            .run(&id("count-words"), in_vault(&dir, "one", false))
            .is_ok());
    }
    // Both exports and no events listed: the tab, and a handler that is
    // never looked for.
    let (dir, mut runtime) = loaded(DATA);
    assert!(runtime.has_setting_tab(ID));
    assert!(!runtime.wants_events());
    runtime.queue_events([modify("A.md")]);
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
}

/// A plugin that could not be started again after a trap is started at its
/// next call, and a delivery is such a call. While it cannot be started
/// each batch it would have been given is lost like one it trapped on: a
/// strike, `rescan` owed, and after three in a row no more events, so the
/// rounds of a plugin that will not start come to an end.
#[test]
fn a_plugin_that_will_not_start_loses_its_batches_and_then_its_events() {
    const CANNOT: &str = "the plugin could not be started again";
    let (dir, mut runtime) = loaded(DATA_AND_EVENTS);
    runtime.fail_restarts(ID, true);
    runtime.queue_events([modify("Crash.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    // Stopped, and still not to be started: the next batch is lost too.
    runtime.queue_events([modify("B.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains(CANNOT), "{error}");
    assert!(!error.contains("no more events"), "{error}");
    // Nothing waits but the word that events were lost.
    assert_eq!(runtime.pending_events(), [ID]);
    // The other ways in say the same, and are no strikes.
    let error = runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .expect_err("stopped");
    assert!(error.contains(CANNOT), "{error}");
    assert!(runtime.has_setting_tab(ID));
    let error = tab(&mut runtime, &dir).settings.expect_err("stopped");
    assert!(error.contains(CANNOT), "{error}");
    // Once it can be started, the delivery starts it: the handler called
    // is the new instance's, and is told to look again.
    runtime.fail_restarts(ID, false);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: rescan"]);
    assert!(runtime.pending_events().is_empty());
    // That delivery came back, so the count starts over. A trap and two
    // failures to start are three in a row.
    runtime.fail_restarts(ID, true);
    runtime.queue_events([modify("Crash.md")]);
    undelivered(&mut runtime, vault_only(&dir));
    for round in 2..=3 {
        // Only `rescan` waits: that alone is a batch to lose.
        assert_eq!(runtime.pending_events(), [ID]);
        let error = undelivered(&mut runtime, vault_only(&dir));
        assert!(error.contains(CANNOT), "{round}: {error}");
        assert_eq!(
            error.contains("no more events"),
            round == 3,
            "{round}: {error}"
        );
    }
    assert!(!runtime.wants_events());
    assert!(runtime.pending_events().is_empty());
    runtime.queue_events([modify("B.md")]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
    // Its commands and its tab are back with the next call that can start
    // it; its events are not, until it is loaded again.
    runtime.fail_restarts(ID, false);
    assert!(runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .is_ok());
    change(&mut runtime, &dir, "loud", Value::Toggle(true)).expect("changed");
    assert_eq!(
        setting(&rows(&mut runtime, &dir), "loud").control,
        Control::Toggle(true)
    );
    assert!(!runtime.wants_events());
}

/// The two optional exports are looked up under the package's name and
/// version, and the world that has both is in the world's text.
#[test]
fn the_world_with_both_exports_is_in_the_wit() {
    let wit = include_str!("../wit/plugin.wit");
    let world = wit
        .split_once("world plugin-events-settings {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the world")
        .0;
    let lines: Vec<&str> = world
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(
        lines,
        ["include plugin;", "export events;", "export settings;"]
    );
}

// ----- menu rows and suggest modals ------------------------------------------

use scoria_plugin::menus::{EditorTarget, FileTarget, MenuItem, Target};
use scoria_plugin::MenuRows;

fn file(path: &str) -> Target {
    Target::File(FileTarget {
        path: path.to_string(),
        folder: false,
    })
}

fn folder(path: &str) -> Target {
    Target::File(FileTarget {
        path: path.to_string(),
        folder: true,
    })
}

/// Two plugins' rows come in the order the plugins were loaded, which is
/// the enabled list's, whatever their ids: Obsidian's order
/// ([[Specification#Where a plugin's menu rows land, 2026-12-24]]).
#[test]
fn menu_rows_come_in_the_order_the_plugins_were_loaded() {
    let (dir, vault) = vault_with("zz-guest", &manifest("zz-guest", VAULT));
    let other = dir.path().join(".obsidian/plugins/aa-guest");
    std::fs::create_dir_all(&other).expect("the second folder");
    std::fs::write(other.join("manifest.json"), manifest("aa-guest", VAULT)).expect("a manifest");
    // A fence language has one plugin: the second guest's go by other names
    // of the same length, written into its component.
    let mut guest = GUEST.to_vec();
    for language in ["test-list", "test-fail", "test-spin", "test-vault"] {
        for at in 0..guest.len() - language.len() {
            if guest[at..].starts_with(language.as_bytes()) {
                guest[at] = b'b';
            }
        }
    }
    std::fs::write(other.join("scoria.wasm"), guest).expect("a component");
    std::fs::write(dir.path().join("Other.md"), "x").expect("Other.md");
    for order in [["zz-guest", "aa-guest"], ["aa-guest", "zz-guest"]] {
        let (mut runtime, errors) = load(&vault, &order.map(String::from), |_| false);
        assert_eq!(errors, Vec::<String>::new());
        let rows = runtime.menu_items(&file("Other.md"), &vault_only(&dir));
        assert_eq!(rows.errors, Vec::<String>::new());
        let mut plugins: Vec<&str> = rows.items.iter().map(|r| r.plugin.as_str()).collect();
        plugins.dedup();
        assert_eq!(plugins, order);
    }
}

/// The rows the test guest adds to a menu on `target`, and the errors.
fn asked(runtime: &mut Runtime, target: &Target, context: &RunContext) -> MenuRows {
    let rows = runtime.menu_items(target, context);
    assert!(rows.items.iter().all(|row| row.plugin == ID));
    rows
}

fn titles(rows: &MenuRows) -> Vec<&str> {
    rows.items
        .iter()
        .map(|row| row.item.title.as_str())
        .collect()
}

fn row<'a>(rows: &'a MenuRows, id: &str) -> &'a MenuItem {
    let found = rows.items.iter().find(|row| row.item.id == id);
    &found.unwrap_or_else(|| panic!("no row {id}")).item
}

#[test]
fn a_plugin_adds_rows_to_a_file_menu_and_is_told_which_was_clicked() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    assert!(runtime.has_menus(ID));
    assert!(runtime.wants_menus());
    let rows = asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    assert_eq!(rows.errors, Vec::<String>::new());
    assert_eq!(
        titles(&rows),
        [
            "Stamp Other.md (7 bytes)",
            "Disabled",
            "Pick a note",
            "Trap",
            "Fail"
        ]
    );
    let stamp = row(&rows, "stamp");
    assert_eq!(
        (stamp.icon.as_str(), stamp.section.as_str()),
        ("stamp", "action")
    );
    let off = row(&rows, "off");
    assert!(off.disabled && off.checked);
    // Asking wrote nothing.
    assert!(!data_json(&dir).exists());
    assert_eq!(other(&dir), b"before\n");
    let outcome = runtime
        .click(ID, &file("Other.md"), "stamp", vault_only(&dir))
        .expect("clicked");
    assert_eq!(outcome.notices, ["stamped Other.md"]);
    assert_eq!(outcome.written, ["Other.md"]);
    assert_eq!(other(&dir), b"before\nAppended by the test guest.\n");
    // A folder's menu is asked too, with the folder's path.
    let rows = asked(&mut runtime, &folder("Notes"), &vault_only(&dir));
    assert_eq!(titles(&rows), ["In this folder"]);
    let outcome = runtime
        .click(ID, &folder("Notes"), "folder", vault_only(&dir))
        .expect("clicked");
    assert_eq!(outcome.notices, ["folder Notes"]);
}

#[test]
fn a_click_is_checked_against_the_rows_of_that_menu() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    let click = |runtime: &mut Runtime, target: &Target, id: &str| {
        runtime.click(ID, target, id, vault_only(&dir))
    };
    let error = click(&mut runtime, &file("Other.md"), "stamp").expect_err("not asked");
    assert_eq!(error, "the plugin added no rows to this menu");
    asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    let error = click(&mut runtime, &file("Note.md"), "stamp").expect_err("another menu");
    assert_eq!(error, "the plugin added no rows to this menu");
    // The menu is gone with its click, whatever the click was.
    let error = click(&mut runtime, &file("Other.md"), "stamp").expect_err("gone");
    assert_eq!(error, "the plugin added no rows to this menu");
    for (id, why) in [
        ("off", "menu row \"off\" is disabled"),
        ("nope", "the plugin added no menu row \"nope\""),
        ("fail", "the row failed"),
    ] {
        asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
        let error = click(&mut runtime, &file("Other.md"), id).expect_err(id);
        assert_eq!(error, why);
    }
    asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    let error = click(&mut runtime, &file("Other.md"), "crash").expect_err("traps");
    assert!(error.contains("the plugin stopped"), "{error}");
    // Nothing was written, and the plugin goes on.
    assert_eq!(other(&dir), b"before\n");
    let rows = asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    assert_eq!(rows.items.len(), 5);
    assert!(runtime.run(&id("read-other"), vault_only(&dir)).is_ok());
    // Started again between the menu and the click: the new instance never
    // answered it, and is not told of a click on it. Nor of a choice.
    runtime
        .run(&id("pick-note"), vault_only(&dir))
        .expect("opens");
    asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    runtime
        .run(&id("crash"), vault_only(&dir))
        .expect_err("traps");
    let error = click(&mut runtime, &file("Other.md"), "stamp").expect_err("restarted");
    assert_eq!(error, "the plugin added no rows to this menu");
    let error = runtime
        .choose(ID, "notes", "Note.md", vault_only(&dir))
        .expect_err("restarted");
    assert_eq!(error, "the plugin has no suggest modal \"notes\" open");
}

#[test]
fn a_menus_rows_change_nothing_and_are_asked_by_the_read_grant() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    std::fs::write(dir.path().join("Write.md"), "w\n").expect("Write.md");
    let rows = asked(&mut runtime, &file("Write.md"), &vault_only(&dir));
    let refused = "a menu's rows change nothing as it opens; change things when a row is clicked";
    assert_eq!(rows.errors, Vec::<String>::new());
    assert_eq!(
        titles(&rows),
        [
            format!("modify: {refused}"),
            format!("save: {refused}"),
            "suggest: a suggest modal is opened by a command, a menu row or a choice".into()
        ]
    );
    assert!(!data_json(&dir).exists());
    // `readActiveNote` is asked about the active note's menus alone, and
    // never about a folder's.
    let (_dir, mut runtime) = loaded(ALL);
    let active = note("one two", true);
    let rows = asked(&mut runtime, &file("Note.md"), &active);
    assert_eq!(rows.items[0].item.title, "Stamp Note.md (7 bytes)");
    for target in [file("Other.md"), folder("")] {
        let rows = asked(&mut runtime, &target, &active);
        assert!(rows.items.is_empty() && rows.errors.is_empty());
    }
    // No read grant: never asked.
    let (_dir, mut runtime) = loaded(DATA);
    let rows = asked(&mut runtime, &file("Note.md"), &note("x", true));
    assert!(rows.items.is_empty() && rows.errors.is_empty());
}

#[test]
fn the_editor_menu_is_told_the_selection_and_its_row_edits_the_note() {
    let (_dir, mut runtime) = loaded(ALL);
    let selected = Target::Editor(EditorTarget {
        path: "Note.md".into(),
        selection: "two".into(),
        from: 4,
        to: 7,
    });
    let context = || note("one two three", true);
    let rows = asked(&mut runtime, &selected, &context());
    assert_eq!(titles(&rows), ["Upper-case two"]);
    let outcome = runtime
        .click(ID, &selected, "upper", context())
        .expect("clicked");
    assert_eq!(
        outcome.edits,
        [("Note.md".to_string(), "one TWO three".to_string())]
    );
    let caret = Target::Editor(EditorTarget {
        path: "Note.md".into(),
        selection: String::new(),
        from: 3,
        to: 3,
    });
    assert_eq!(titles(&asked(&mut runtime, &caret, &context())), ["At 3"]);
}

#[test]
fn rows_that_are_wrong_slow_or_trap_add_nothing_and_three_in_a_row_end_it() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    let ask = |runtime: &mut Runtime, path: &str| {
        let rows = asked(runtime, &file(path), &vault_only(&dir));
        assert!(rows.items.is_empty());
        rows.errors
    };
    let errors = ask(&mut runtime, "Bad.md");
    assert!(errors[0].starts_with("test-guest: "), "{errors:?}");
    assert!(errors[0].contains("needs an id"), "{errors:?}");
    let errors = ticking(&mut runtime, |runtime| ask(runtime, "Spin.md"));
    assert!(
        errors[0].contains("its menu rows ran past its time limit"),
        "{errors:?}"
    );
    // An answer between two failures starts the count again.
    let rows = asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    assert_eq!(rows.items.len(), 5);
    for round in 1..=3 {
        let errors = ask(&mut runtime, "Crash.md");
        assert!(errors[0].contains("the plugin stopped"), "{errors:?}");
        assert_eq!(
            errors[0].contains("no more menu rows"),
            round == 3,
            "{errors:?}"
        );
    }
    let rows = asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    assert!(rows.items.is_empty() && rows.errors.is_empty());
    // The app opens its menus without asking the runtime from here on.
    assert!(runtime.has_menus(ID) && !runtime.wants_menus());
    // Its commands go on.
    assert!(runtime.run(&id("read-other"), vault_only(&dir)).is_ok());
}

/// Rows the host cannot draw count toward the three like a trap, a good
/// answer between them starting the count again, so a plugin that is only
/// ever wrong does not post a notice at every menu for good.
#[test]
fn rows_that_cannot_be_drawn_three_menus_in_a_row_end_it() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    let bad = |runtime: &mut Runtime| {
        let rows = asked(runtime, &file("Bad.md"), &vault_only(&dir));
        assert!(rows.items.is_empty());
        assert_eq!(rows.errors.len(), 1, "{:?}", rows.errors);
        assert!(rows.errors[0].contains("needs an id"), "{:?}", rows.errors);
        rows.errors[0].contains("it adds no more menu rows until it is loaded again")
    };
    assert_eq!([bad(&mut runtime), bad(&mut runtime)], [false, false]);
    let rows = asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    assert_eq!(rows.items.len(), 5);
    assert_eq!([(); 3].map(|()| bad(&mut runtime)), [false, false, true]);
    for path in ["Bad.md", "Other.md"] {
        let rows = asked(&mut runtime, &file(path), &vault_only(&dir));
        assert!(rows.items.is_empty() && rows.errors.is_empty());
    }
    assert!(!runtime.wants_menus());
    assert!(runtime.run(&id("read-other"), vault_only(&dir)).is_ok());
}

#[test]
fn a_component_without_the_menus_export_adds_no_rows() {
    for component in [PLAIN, SETTINGS_ONLY, EVENTS_ONLY, GUEST_0_8] {
        let (dir, mut runtime, errors) = with_component(component, DATA_AND_VAULT);
        assert_eq!(errors, Vec::<String>::new());
        assert!(!runtime.has_menus(ID));
        // What lets the app open a menu without taking the runtime's lock,
        // which an event handler may hold.
        assert!(!runtime.wants_menus());
        let rows = asked(&mut runtime, &file("Note.md"), &vault_only(&dir));
        assert!(rows.items.is_empty() && rows.errors.is_empty());
        let error = runtime
            .click(ID, &file("Note.md"), "stamp", vault_only(&dir))
            .expect_err("no rows");
        assert_eq!(error, "the plugin adds no menu rows");
    }
}

#[test]
fn a_command_opens_a_suggest_modal_and_is_told_the_choice() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    let pick = |runtime: &mut Runtime| {
        let outcome = runtime
            .run(&id("pick-note"), vault_only(&dir))
            .expect("runs");
        outcome.suggest.expect("a modal")
    };
    let modal = pick(&mut runtime);
    assert_eq!(
        (modal.id.as_str(), modal.placeholder.as_str()),
        ("notes", "Pick a note")
    );
    assert_eq!(modal.empty_state_text, "No notes");
    let texts: Vec<&str> = modal.items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["Note", "Other", "Chain", "Crash"]);
    let choose = |runtime: &mut Runtime, modal: &str, item: &str| {
        runtime.choose(ID, modal, item, vault_only(&dir))
    };
    let outcome = choose(&mut runtime, "notes", "Note.md").expect("chosen");
    assert_eq!(outcome.notices, ["chose Note.md from notes"]);
    assert!(outcome.suggest.is_none());
    // Chosen once: the modal is closed.
    let error = choose(&mut runtime, "notes", "Note.md").expect_err("closed");
    assert_eq!(error, "the plugin has no suggest modal \"notes\" open");
    // A choice runs as a command, and may open the next modal.
    pick(&mut runtime);
    let outcome = choose(&mut runtime, "notes", "Other.md").expect("chosen");
    assert_eq!(outcome.written, ["Other.md"]);
    pick(&mut runtime);
    let outcome = choose(&mut runtime, "notes", "Chain.md").expect("chosen");
    assert_eq!(outcome.suggest.expect("the next").id, "again");
    let outcome = choose(&mut runtime, "again", "Last.md").expect("chosen");
    assert_eq!(outcome.notices, ["chose Last.md from again"]);
    // An item the modal did not list, another modal, one closed unchosen.
    pick(&mut runtime);
    let error = choose(&mut runtime, "notes", "Nope.md").expect_err("not listed");
    assert_eq!(error, "suggest modal \"notes\" listed no item \"Nope.md\"");
    pick(&mut runtime);
    let error = choose(&mut runtime, "again", "Last.md").expect_err("not open");
    assert_eq!(error, "the plugin has no suggest modal \"again\" open");
    pick(&mut runtime);
    runtime.close_suggest(ID);
    choose(&mut runtime, "notes", "Note.md").expect_err("closed");
    // A choice that traps changes nothing, and the plugin goes on.
    pick(&mut runtime);
    let error = choose(&mut runtime, "notes", "Crash.md").expect_err("traps");
    assert!(error.contains("the plugin stopped"), "{error}");
    pick(&mut runtime);
}

#[test]
fn a_suggest_modal_is_opened_once_by_a_command_a_row_or_a_choice_only() {
    let (dir, mut runtime) = with_other(DATA_AND_VAULT, b"before\n");
    let error = runtime
        .run(&id("suggest-twice"), vault_only(&dir))
        .expect_err("twice");
    assert_eq!(error, "a call opens one suggest modal");
    // The command failed, so no modal is open.
    runtime
        .choose(ID, "notes", "Note.md", vault_only(&dir))
        .expect_err("none open");
    let error = runtime
        .run(&id("suggest-bad"), vault_only(&dir))
        .expect_err("listed twice");
    assert_eq!(error, "suggestion \"Note.md\" is listed twice");
    // A menu row opens one.
    asked(&mut runtime, &file("Other.md"), &vault_only(&dir));
    let outcome = runtime
        .click(ID, &file("Other.md"), "pick", vault_only(&dir))
        .expect("clicked");
    assert_eq!(outcome.suggest.expect("a modal").id, "notes");
    // An event handler does not.
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events([modify("Suggest.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(
        outcome.notices[1],
        "suggest: a suggest modal is opened by a command, a menu row or a choice"
    );
    assert!(outcome.suggest.is_none());
}

/// The worlds of the two additions are one interface each, beside `plugin`.
#[test]
fn the_menus_and_suggest_worlds_are_in_the_wit() {
    let wit = include_str!("../wit/plugin.wit");
    let world = |name: &str| -> Vec<String> {
        let body = wit
            .split_once(&format!("world {name} {{"))
            .and_then(|(_, rest)| rest.split_once('}'))
            .expect("the world")
            .0;
        body.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    };
    assert_eq!(world("plugin-menus"), ["include plugin;", "export menus;"]);
    assert_eq!(
        world("plugin-suggest"),
        [
            "include plugin;",
            "import suggest;",
            "export suggest-handler;"
        ]
    );
}

// ----- workspace events ------------------------------------------------------

use scoria_plugin::{Happened, Leaf, WorkspaceEvent};

/// The guest built with both event handlers, the vault's and the
/// workspace's, in a world of its own.
const WORKSPACE: &[u8] = include_bytes!("guest-workspace.wasm");

/// A manifest's `scoria` object with `grants`, `modify` and both workspace
/// events.
fn watching(grants: &str) -> String {
    format!(r#"{{"apiVersion":1,{grants},"events":["modify","file-open","active-leaf-change"]}}"#)
}

fn file_open(path: &str) -> WorkspaceEvent {
    WorkspaceEvent::FileOpen(Some(path.to_string()))
}

fn leaf(view_type: &str, file: Option<&str>) -> WorkspaceEvent {
    WorkspaceEvent::ActiveLeafChange(Some(Leaf {
        view_type: view_type.to_string(),
        file: file.map(String::from),
    }))
}

/// The workspace guest with `scoria` as its manifest's object, loaded.
fn workspace_guest(scoria: &str) -> (tempfile::TempDir, Runtime) {
    let (dir, runtime, errors) = with_component(WORKSPACE, scoria);
    assert_eq!(errors, Vec::<String>::new());
    (dir, runtime)
}

/// The two handlers are called in turn, each with a run of its own events,
/// so what a plugin hears is in the order it happened: the leaf and then the
/// file, as Obsidian tells them, a change to the vault between two of them
/// in between.
#[test]
fn workspace_events_reach_their_handler_in_order_with_the_vaults() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readVault":true"#));
    assert!(runtime.wants_events());
    assert!(runtime.wants_workspace_events());
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("A.md"))),
        file_open("A.md").into(),
        modify("A.md").into(),
        leaf("graph", None).into(),
        WorkspaceEvent::FileOpen(None).into(),
        WorkspaceEvent::ActiveLeafChange(None).into(),
    ]);
    assert_eq!(runtime.pending_events(), [ID]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 2);
    assert_eq!(
        outcome.notices,
        ["workspace: active-leaf-change markdown A.md, file-open A.md"]
    );
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: modify A.md"]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 3);
    assert_eq!(
        outcome.notices,
        ["workspace: active-leaf-change graph, file-open null, active-leaf-change null"]
    );
    assert!(runtime.pending_events().is_empty());
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
}

/// A workspace event is never left out as a repeat: two tabs on one note,
/// gone to in turn, are two changes of the active leaf.
#[test]
fn workspace_events_that_repeat_are_each_told() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readVault":true"#));
    runtime.queue_events([
        leaf("markdown", Some("A.md")),
        leaf("markdown", Some("A.md")),
        leaf("markdown", Some("A.md")),
    ]);
    let (events, _) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 3);
}

/// A plugin hears the workspace events its manifest lists and no others,
/// and one that lists none of them has no handler looked for.
#[test]
fn a_plugin_hears_only_the_workspace_events_its_manifest_lists() {
    let only = r#"{"apiVersion":1,"readVault":true,"events":["file-open"]}"#;
    let (dir, mut runtime) = workspace_guest(only);
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("A.md"))),
        file_open("A.md").into(),
        modify("A.md").into(),
    ]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["workspace: file-open A.md"]);
    assert!(runtime.pending_events().is_empty());
    // Vault events alone: the workspace is not watched for it.
    let (dir, mut runtime) =
        workspace_guest(r#"{"apiVersion":1,"readVault":true,"events":["modify"]}"#);
    assert!(runtime.wants_events());
    assert!(!runtime.wants_workspace_events());
    runtime.queue_events([Happened::from(file_open("A.md")), modify("A.md").into()]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["events: modify A.md"]);
}

/// The components built before the workspace events existed are as they
/// were: the one with the vault's handler loads and hears its events while
/// workspace events go by, the one releases 0.8.1 and 0.8.2 shipped loads
/// and runs, and each is refused only when its manifest lists an event its
/// component has no handler for.
#[test]
fn components_built_before_workspace_events_load_and_hear_theirs() {
    let (dir, mut runtime, errors) = with_component(EVENTS_ONLY, &listening(r#""readVault":true"#));
    assert_eq!(errors, Vec::<String>::new());
    assert!(runtime.wants_events());
    assert!(!runtime.wants_workspace_events());
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("A.md"))),
        file_open("A.md").into(),
        modify("A.md").into(),
        WorkspaceEvent::FileOpen(None).into(),
        Event::Resolved.into(),
    ]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 2);
    assert_eq!(outcome.notices, ["events: modify A.md, resolved"]);
    assert!(runtime.pending_events().is_empty());
    // The full guest, built with every export there was before this one.
    let (dir, mut runtime) = loaded(&listening(r#""readVault":true"#));
    runtime.queue_events([Happened::from(file_open("A.md")), modify("A.md").into()]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: modify A.md"]);
    let (_dir, mut runtime, errors) = with_component(GUEST_0_8, ALL);
    assert_eq!(errors, Vec::<String>::new());
    assert!(!runtime.wants_events());
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());
    // Listing a workspace event asks for the workspace handler, and for
    // that one alone.
    let only = r#"{"apiVersion":1,"readVault":true,"events":["file-open"]}"#;
    let both = watching(r#""readVault":true"#);
    for (old, scoria) in [(EVENTS_ONLY, &*both), (GUEST, &*both), (PLAIN, only)] {
        let (_dir, runtime, errors) = with_component(old, scoria);
        assert_eq!(runtime.commands().count(), 0);
        assert!(
            errors[0].contains("does not export scoria:plugin/workspace-events@0.1.0"),
            "{errors:?}"
        );
    }
    let only = r#"{"apiVersion":1,"readVault":true,"events":["active-leaf-change"]}"#;
    let (_dir, runtime) = workspace_guest(only);
    assert!(runtime.wants_workspace_events());
}

/// Under `readActiveNote` a plugin is told of the note that is active when
/// it is called and of leaves that show no file, and of no other file, its
/// name included; with neither read grant the list is refused.
#[test]
fn the_active_note_grant_hears_of_the_active_leaf_alone() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readActiveNote":true"#));
    let queue = |runtime: &mut Runtime| {
        runtime.queue_events([
            leaf("markdown", Some("Other.md")),
            file_open("Other.md"),
            leaf("canvas", Some("Board.canvas")),
            file_open("Board.canvas"),
            leaf("graph", None),
            WorkspaceEvent::FileOpen(None),
            leaf("markdown", Some("Note.md")),
            file_open("Note.md"),
        ]);
    };
    queue(&mut runtime);
    let (events, outcome) = delivered(&mut runtime, in_vault(&dir, "one", true));
    assert_eq!(events, 4);
    assert_eq!(
        outcome.notices,
        ["workspace: active-leaf-change graph, file-open null, \
          active-leaf-change markdown Note.md, file-open Note.md"]
    );
    // With no note active only the leaves without a file are left.
    queue(&mut runtime);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 2);
    assert_eq!(
        outcome.notices,
        ["workspace: active-leaf-change graph, file-open null"]
    );
    assert!(runtime.pending_events().is_empty());
    let (_dir, runtime, errors) = with_component(
        WORKSPACE,
        r#"{"apiVersion":1,"pluginData":true,"events":["file-open"]}"#,
    );
    assert_eq!(runtime.commands().count(), 0);
    assert!(
        errors[0].contains("events need readVault or readActiveNote"),
        "{errors:?}"
    );
}

/// The workspace handler changes the vault as the other does: when it
/// returns, an open note through its editor.
#[test]
fn a_workspace_handler_edits_as_a_command_does() {
    let grants = r#""readVault":true,"writeVault":true"#;
    let (dir, mut runtime) = workspace_guest(&watching(grants));
    std::fs::write(dir.path().join("Loop.md"), "one\n").expect("Loop.md");
    runtime.queue_events([file_open("Loop.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.written, ["Loop.md"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Loop.md")).expect("Loop.md"),
        "one\nAppended by the test guest.\n"
    );
    // The `modify` that write causes is the plugin's own, and not told.
    runtime.queue_events([modify("Loop.md")]);
    assert!(runtime.deliver_events(ID, vault_only(&dir)).is_none());
    let open = RunContext {
        active: Some("Loop.md".to_string()),
        open: vec![OpenNote {
            path: "Loop.md".to_string(),
            text: "held\n".to_string(),
            editable: true,
        }],
        ..vault_only(&dir)
    };
    runtime.queue_events([file_open("Loop.md")]);
    let (_, outcome) = delivered(&mut runtime, open);
    assert_eq!(
        outcome.edits,
        [(
            "Loop.md".to_string(),
            "held\nAppended by the test guest.\n".to_string()
        )]
    );
}

/// A batch the workspace handler loses is lost as the other's is: not tried
/// again, said as a `rescan` to that handler and not to the vault's, three
/// in a row the end of the plugin's events; an error of its own loses
/// nothing; and one that never returns is stopped at a command's limit.
#[test]
fn a_workspace_handler_has_the_same_strikes_and_budget() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readVault":true"#));
    runtime.queue_events([leaf("markdown", Some("Crash.md")), file_open("Crash.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    assert_eq!(runtime.pending_events(), [ID]);
    runtime.queue_events([Happened::from(modify("B.md")), file_open("B.md").into()]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: modify B.md"]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["workspace: rescan, file-open B.md"]);
    assert!(runtime.pending_events().is_empty());
    // A rescan owed with nothing behind it is a batch of its own.
    runtime.queue_events([file_open("Crash.md")]);
    undelivered(&mut runtime, vault_only(&dir));
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(
        (events, outcome.notices),
        (1, vec!["workspace: rescan".to_string()])
    );
    // An error of the handler's own.
    runtime.queue_events([file_open("Fail.md")]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert_eq!(error, "the workspace handler failed");
    runtime.queue_events([file_open("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["workspace: file-open B.md"]);
    // Past its time.
    runtime.queue_events([file_open("Spin.md")]);
    let started = Instant::now();
    let error = ticking(&mut runtime, |runtime| {
        undelivered(runtime, vault_only(&dir))
    });
    assert!(
        error.contains("event handler ran past its time limit"),
        "{error}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    runtime.queue_events([file_open("B.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["workspace: rescan, file-open B.md"]);
    // Three traps in a row, of either handler, and no more of either.
    for (round, path) in ["Crash.md", "Crash.md", "Crash.md"].iter().enumerate() {
        match round {
            1 => runtime.queue_events([modify(path)]),
            _ => runtime.queue_events([file_open(path)]),
        }
        let error = undelivered(&mut runtime, vault_only(&dir));
        assert_eq!(error.contains("no more events"), round == 2, "{error}");
    }
    assert!(!runtime.wants_events());
    assert!(!runtime.wants_workspace_events());
    runtime.queue_events([file_open("B.md")]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime
        .run(&id("count-words"), in_vault(&dir, "one", false))
        .is_ok());
}

/// A workspace event that finds the queue full is lost, and the ones still
/// waiting go with it: they say where the person was before, and told after
/// the `rescan` they would be the last word on a leaf that is no longer the
/// active one. The handler hears `rescan` and then only what was queued
/// after the loss; the vault's handler, which lost nothing, hears no
/// `rescan`.
#[test]
fn a_workspace_event_lost_to_a_full_queue_takes_the_stale_ones_with_it() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readVault":true"#));
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("Old.md"))),
        file_open("Old.md").into(),
    ]);
    runtime.queue_events((0..65_534).map(|n| modify(&format!("N{n}.md"))));
    // 65,536 wait: the leaf the person goes to now is not queued, and the
    // two that waited make room for the file's event behind it.
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("New.md"))),
        file_open("New.md").into(),
    ]);
    let (mut notices, mut errors) = (Vec::new(), Vec::new());
    while !runtime.pending_events().is_empty() {
        let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
        assert!(events <= 1024);
        notices.extend(outcome.notices);
        errors.extend(outcome.errors);
    }
    assert_eq!(
        errors,
        ["3 events were dropped: 65536 were already waiting"]
    );
    let (workspace, vault): (Vec<String>, Vec<String>) =
        (notices.into_iter()).partition(|notice| notice.starts_with("workspace: "));
    assert_eq!(workspace, ["workspace: rescan, file-open New.md"]);
    assert!(vault.iter().all(|notice| !notice.contains("rescan")));
    assert_eq!(vault.len(), 65);
    // The next change is told as any other.
    runtime.queue_events([file_open("Next.md")]);
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["workspace: file-open Next.md"]);
}

/// A batch the vault's handler loses while workspace events wait behind it:
/// they are told as they were queued, with no `rescan`, which is the vault
/// handler's alone and first in its next batch.
#[test]
fn a_batch_one_handler_loses_leaves_the_others_events_as_they_were() {
    let (dir, mut runtime) = workspace_guest(&watching(r#""readVault":true"#));
    runtime.queue_events([
        Happened::from(modify("Crash.md")),
        leaf("markdown", Some("B.md")).into(),
        file_open("B.md").into(),
        modify("C.md").into(),
    ]);
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(error.contains("the plugin stopped"), "{error}");
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(
        outcome.notices,
        ["workspace: active-leaf-change markdown B.md, file-open B.md"]
    );
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["events: rescan, modify C.md"]);
    assert!(runtime.pending_events().is_empty());
    // The vault's `rescan` with nothing behind it waits its turn too.
    runtime.queue_events([Happened::from(modify("Crash.md")), file_open("B.md").into()]);
    undelivered(&mut runtime, vault_only(&dir));
    let (_, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(outcome.notices, ["workspace: file-open B.md"]);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(
        (events, outcome.notices),
        (1, vec!["events: rescan".to_string()])
    );
    assert!(runtime.pending_events().is_empty());
}

/// A manifest that lists workspace events alone has no vault handler looked
/// for, and no vault event waits for it whatever it may read; and an event
/// naming a file that was the active note when it was queued and is not when
/// it is delivered is gone, not kept for a later call.
#[test]
fn a_list_of_workspace_events_alone_hears_no_vault_event_and_no_stale_file() {
    let only =
        r#"{"apiVersion":1,"readActiveNote":true,"events":["file-open","active-leaf-change"]}"#;
    let (dir, mut runtime) = workspace_guest(only);
    assert!(runtime.wants_events());
    runtime.queue_events([
        modify("Note.md"),
        Event::Changed("Note.md".into()),
        Event::Resolved,
    ]);
    assert!(runtime.pending_events().is_empty());
    assert!(runtime
        .deliver_events(ID, in_vault(&dir, "one", true))
        .is_none());
    // `Was.md` was active as the events were made; `Note.md` is now.
    runtime.queue_events([
        Happened::from(leaf("markdown", Some("Was.md"))),
        file_open("Was.md").into(),
        modify("Was.md").into(),
        leaf("image", Some("Shot.png")).into(),
        file_open("Shot.png").into(),
    ]);
    assert!(runtime
        .deliver_events(ID, in_vault(&dir, "one", true))
        .is_none());
    assert!(runtime.pending_events().is_empty());
    // And `Was.md` active again later brings nothing back.
    let was = RunContext {
        active: Some("Was.md".to_string()),
        ..vault_only(&dir)
    };
    assert!(runtime.deliver_events(ID, was).is_none());
    // More hidden events than a batch holds do not stand in the way of the
    // one that may be told, nor count against the batch.
    runtime.queue_events((0..3000).map(|n| file_open(&format!("N{n}.md"))));
    runtime.queue_events([file_open("Note.md")]);
    let (events, outcome) = delivered(&mut runtime, in_vault(&dir, "one", true));
    assert_eq!(events, 1);
    assert_eq!(outcome.notices, ["workspace: file-open Note.md"]);
    assert!(runtime.pending_events().is_empty());
    // The vault's events alone, in a component with both handlers and in
    // the ones built before: no workspace event is queued.
    let vault = r#"{"apiVersion":1,"readVault":true,"events":["modify"]}"#;
    for component in [WORKSPACE, EVENTS_ONLY, GUEST] {
        let (_dir, mut runtime, errors) = with_component(component, vault);
        assert_eq!(errors, Vec::<String>::new());
        runtime.queue_events([leaf("markdown", Some("A.md")), file_open("A.md")]);
        assert!(runtime.pending_events().is_empty());
    }
    // Names are Obsidian's, to the letter, and listed once.
    for events in [
        r#"["File-Open"]"#,
        r#"["file-open","file-open"]"#,
        r#"["rescan"]"#,
        r#"["active-leaf-change","layout-change"]"#,
    ] {
        let scoria = format!(r#"{{"apiVersion":1,"readVault":true,"events":{events}}}"#);
        let (_dir, runtime, errors) = with_component(WORKSPACE, &scoria);
        assert_eq!(runtime.commands().count(), 0, "{events}");
        assert!(
            errors[0].contains("unknown or repeated event"),
            "{errors:?}"
        );
    }
}

/// The host's workspace events are the world's, case for case and under
/// its names, and the world that exports them is written in the package.
#[test]
fn the_hosts_workspace_events_are_the_worlds() {
    let wit = include_str!("../wit/plugin.wit");
    let cases = [
        WorkspaceEvent::FileOpen(None),
        WorkspaceEvent::ActiveLeafChange(None),
        WorkspaceEvent::Rescan,
    ];
    let declared: Vec<&str> = cases.iter().map(WorkspaceEvent::name).collect();
    let listed = scoria_plugin::WORKSPACE_EVENT_NAMES;
    assert_eq!(declared, [listed, &["rescan"]].concat());
    let variant = wit
        .split_once("variant workspace-event {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the workspace-event variant")
        .0;
    let in_world: Vec<&str> = variant
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .map(|line| line.split(['(', ',']).next().expect("a case name"))
        .collect();
    assert_eq!(in_world, declared);
    // No name is in both lists: one `scoria.events` holds them all.
    for name in listed {
        assert!(!scoria_plugin::EVENT_NAMES.contains(name));
    }
    let world: Vec<&str> = wit
        .split_once("world plugin-workspace-events {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the world")
        .0
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(world, ["include plugin;", "export workspace-events;"]);
    // The event variant the released guests were built against is as it was.
    assert!(!wit
        .split_once("variant event {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the event variant")
        .0
        .contains("file-open"));
}

// ----- an enabled plugin that is gone -----------------------------------------

/// Obsidian's Uninstall deletes a plugin's folder and leaves Scoria's list
/// naming it. That is not a plugin that failed to load: it is told apart,
/// so the app can say it once and offer to take it off the list, and the
/// plugins that are there load as they did.
#[test]
fn an_enabled_plugin_that_is_gone_is_missing_not_an_error() {
    let (dir, vault) = vault_with(ID, &manifest(ID, ALL));
    // A folder with no manifest is no plugin either, to Obsidian as here.
    std::fs::create_dir_all(dir.path().join(".obsidian/plugins/emptied")).expect("a folder");
    let enabled = ["gone", ID, "emptied", "gone"].map(String::from);
    let (runtime, errors) = load(&vault, &enabled, |_| false);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(runtime.missing(), ["gone", "emptied"]);
    assert_eq!(runtime.commands().count(), 16);
    // Nothing was written for it, the list least of all.
    assert!(!dir.path().join(".obsidian/plugins/gone").exists());
    assert!(!dir
        .path()
        .join(".obsidian/scoria-community-plugins.json")
        .exists());
    // A plugin that is there and broken is still an error, and an id that
    // is no id is not looked for on the disk.
    std::fs::write(
        dir.path().join(".obsidian/plugins/emptied/manifest.json"),
        "{",
    )
    .expect("a manifest");
    let enabled = ["emptied", "../gone", "a/b"].map(String::from);
    let (runtime, errors) = load(&vault, &enabled, |_| false);
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(runtime.missing().is_empty());
    // With every enabled plugin gone there is still a runtime to ask.
    let (runtime, errors) = load(&vault, &["gone".to_string()], |_| false);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(runtime.missing(), ["gone"]);
    assert_eq!(runtime.commands().count(), 0);
}

// ----- protocol handlers -----------------------------------------------------

/// The guest of the `plugin` world with the links' handler besides.
const PROTOCOL: &[u8] = include_bytes!("guest-protocol.wasm");

const LINKS: &str = r#"{"apiVersion":1,"protocolHandlers":["test-link","test-other"]}"#;
/// The same with the active note to read, for the guest's commands.
const LINKS_AND_NOTE: &str =
    r#"{"apiVersion":1,"readActiveNote":true,"protocolHandlers":["test-link","test-other"]}"#;

fn params(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The protocol guest with `scoria` as its manifest's object, loaded.
fn protocol_guest(scoria: &str) -> (tempfile::TempDir, Runtime) {
    let (dir, runtime, errors) = with_component(PROTOCOL, scoria);
    assert_eq!(errors, Vec::<String>::new());
    (dir, runtime)
}

/// A link the handler answers `Ok`.
fn linked(
    runtime: &mut Runtime,
    action: &str,
    pairs: &[(&str, &str)],
    context: RunContext,
) -> Outcome {
    runtime
        .handle_link(action, params(pairs), context)
        .expect("an answer")
        .expect("the handler's ok")
}

/// A link that came to an error that is shown.
fn refused(runtime: &mut Runtime, pairs: &[(&str, &str)]) -> String {
    runtime
        .handle_link("test-link", params(pairs), nothing())
        .expect("an answer")
        .expect_err("an error")
}

#[test]
fn a_link_reaches_the_plugin_that_lists_its_action() {
    let (_dir, mut runtime) = protocol_guest(LINKS);
    let handler = runtime.link_handler("test-link").expect("a handler");
    assert_eq!(
        (handler.plugin.as_str(), handler.name.as_str()),
        (ID, "Test Guest")
    );
    assert_eq!(
        handler.grants,
        ["be started by links from web pages and other programs, after asking you"]
    );
    assert_eq!(runtime.link_handler("test-other"), Some(handler));
    // The parameters as written: in order, a key twice, a value of any text.
    let outcome = linked(
        &mut runtime,
        "test-link",
        &[("a", "1"), ("b", "x y\n<z>"), ("a", "2"), ("flag", "")],
        nothing(),
    );
    assert_eq!(
        outcome.notices,
        ["link: test-link [a=1, b=x y\n<z>, a=2, flag=]"]
    );
    let outcome = linked(&mut runtime, "test-other", &[], nothing());
    assert_eq!(outcome.notices, ["link: test-other []"]);
    // An action nobody lists, one of Obsidian's own and one that only looks
    // like a listed one are nobody's.
    for action in ["nobody", "open", "Test-Link", "test-link ", ""] {
        assert!(runtime.link_handler(action).is_none(), "{action}");
        let error = runtime
            .handle_link(action, Vec::new(), nothing())
            .expect("an answer")
            .expect_err("nobody's");
        assert!(error.contains("no enabled plugin answers"), "{error}");
    }
    // The action is quoted and cut in the refusal, not copied whole.
    let error = runtime.check_link(&"x".repeat(100_000), &[]).unwrap_err();
    assert!(error.len() < 256, "{}", error.len());
}

/// The manifest says which actions, and only what can be an action and is
/// not Obsidian's own is taken: anything else stops the plugin loading, and
/// says which entry.
#[test]
fn the_actions_a_manifest_lists_are_checked() {
    let load = |handlers: &str| {
        let scoria = format!(r#"{{"apiVersion":1,"protocolHandlers":{handlers}}}"#);
        let (_dir, runtime, mut errors) = with_component(PROTOCOL, &scoria);
        assert_eq!(runtime.commands().count(), 0, "{handlers}");
        assert_eq!(errors.len(), 1, "{handlers}: {errors:?}");
        errors.remove(0)
    };
    for (handlers, why) in [
        (r#"[""]"#, "is not an action"),
        (r#"["Clip"]"#, "is not an action"),
        (r#"["a b"]"#, "is not an action"),
        (r#"["a/b"]"#, "is not an action"),
        (r#"["a?b"]"#, "is not an action"),
        (r#"["-a"]"#, "is not an action"),
        (r#"["é"]"#, "is not an action"),
        (r#"["clip","clip"]"#, "clip is listed twice"),
        (r#"["clip","open"]"#, "obsidian://open is Obsidian's own"),
        (r#"["new"]"#, "obsidian://new is Obsidian's own"),
        (r#"["search"]"#, "Obsidian's own"),
        (r#"["daily"]"#, "Obsidian's own"),
        (r#"["hook-get-address"]"#, "Obsidian's own"),
        (r#""clip""#, "invalid type"),
    ] {
        let error = load(handlers);
        assert!(error.contains(why), "{handlers}: {error}");
    }
    let long = format!(r#"["{}"]"#, "a".repeat(65));
    assert!(load(&long).contains("is not an action"));
    let many: Vec<String> = (0..17).map(|n| format!(r#""a{n}""#)).collect();
    assert!(load(&format!("[{}]", many.join(","))).contains("more than 16"));
    // Everything Scoria itself acts on is reserved.
    for action in ["open", "new", "search", "daily"] {
        assert!(scoria_plugin::RESERVED_ACTIONS.contains(&action));
    }
    // An empty list is no list.
    let (_dir, mut runtime) = protocol_guest(r#"{"apiVersion":1,"protocolHandlers":[]}"#);
    assert!(runtime.link_handler("test-link").is_none());
    assert!(runtime
        .handle_link("test-link", Vec::new(), nothing())
        .expect("an answer")
        .is_err());
}

/// The handler is asked for by name, and only of a plugin whose manifest
/// lists an action: every component built before the interface existed
/// loads as it did, a component that has the handler and lists nothing
/// loads and is never called, and one that lists an action without the
/// handler is refused with that reason.
#[test]
fn components_without_the_link_handler_still_load() {
    for component in [
        GUEST,
        PLAIN,
        EVENTS_ONLY,
        SETTINGS_ONLY,
        WORKSPACE,
        GUEST_0_8,
        PROTOCOL,
    ] {
        let (_dir, mut runtime, errors) = with_component(component, ALL);
        assert_eq!(errors, Vec::<String>::new());
        assert!(runtime.commands().count() >= 13);
        assert!(runtime.link_handler("test-link").is_none());
        assert!(runtime
            .run(&id("count-words"), note("one two", false))
            .is_ok());
    }
    for component in [GUEST, PLAIN, GUEST_0_8] {
        let (_dir, runtime, errors) = with_component(component, LINKS);
        assert_eq!(runtime.commands().count(), 0);
        assert_eq!(errors.len(), 1);
        assert!(
            errors[0].contains("does not export scoria:plugin/protocol-handler@0.1.0"),
            "{errors:?}"
        );
    }
    // The protocol guest's other exports are the plain guest's.
    let (_dir, mut runtime) = protocol_guest(LINKS_AND_NOTE);
    assert_eq!(runtime.commands().count(), 16);
    assert!(!runtime.has_setting_tab(ID) && !runtime.wants_events() && !runtime.wants_menus());
    assert!(runtime
        .run(&id("count-words"), note("one two", false))
        .is_ok());
}

/// A link is written by whoever made the page it is on. What it may carry
/// is bounded, and one past the bounds is refused whole before the plugin
/// hears of it, and is no strike against the plugin.
#[test]
fn a_link_past_its_bounds_is_refused_and_the_plugin_not_called() {
    let (_dir, mut runtime) = protocol_guest(LINKS);
    let many: Vec<(String, String)> = (0..65).map(|n| (format!("k{n}"), String::new())).collect();
    let big = "x".repeat(64 * 1024);
    let long_key = "k".repeat(257);
    for (params, why) in [
        (many, "more than 64 parameters"),
        (params(&[("", "v")]), "a name that is empty or longer"),
        (
            params(&[(&long_key, "v")]),
            "a name that is empty or longer",
        ),
        (params(&[("a", &big), ("b", "y")]), "more than 64 KiB"),
        (params(&[("a", "x\0y")]), "NUL"),
        (params(&[("a\0", "x")]), "NUL"),
    ] {
        for _ in 0..4 {
            assert!(runtime.check_link("test-link", &params).is_err());
            let error = runtime
                .handle_link("test-link", params.clone(), nothing())
                .expect("an answer")
                .expect_err(why);
            assert!(error.contains(why), "{error}");
            assert!(error.len() < 512);
        }
    }
    // Exactly at the bounds it is handed over, and the plugin still answers.
    let most: Vec<(String, String)> = (0..64)
        .map(|n| (format!("k{n:03}"), "v".repeat(1020)))
        .collect();
    assert_eq!(
        most.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>(),
        64 * 1024
    );
    assert!(runtime.check_link("test-link", &most).is_ok());
    // The notice it would post is past a notice's size, so none comes back.
    let outcome = runtime
        .handle_link("test-link", most, nothing())
        .expect("an answer")
        .expect("ok");
    assert!(outcome.notices.is_empty());
    assert_eq!(
        linked(&mut runtime, "test-link", &[], nothing())
            .notices
            .len(),
        1
    );
}

/// A link gives a plugin nothing its manifest does not: the handler reads
/// and changes what a command of the same plugin could, when it returns
/// `ok`, and nothing when it does not.
#[test]
fn a_link_handler_changes_what_the_manifest_grants_and_no_more() {
    let append = [("do", "append"), ("path", "Other.md")];
    // No grant: the link cannot make the plugin touch a file.
    let (dir, mut runtime) = protocol_guest(LINKS);
    std::fs::write(dir.path().join("Other.md"), "other\n").expect("Other.md");
    let error = runtime
        .handle_link("test-link", params(&append), vault_only(&dir))
        .expect("an answer")
        .expect_err("no grant");
    assert!(error.contains("permission denied"), "{error}");
    let other = || std::fs::read_to_string(dir.path().join("Other.md")).expect("Other.md");
    assert_eq!(other(), "other\n");
    drop(runtime);
    // Granted the vault, it writes when it returns ok.
    let scoria =
        r#"{"apiVersion":1,"readVault":true,"writeVault":true,"protocolHandlers":["test-link"]}"#;
    let (dir, mut runtime) = protocol_guest(scoria);
    std::fs::write(dir.path().join("Other.md"), "other\r\n").expect("Other.md");
    let other = || std::fs::read_to_string(dir.path().join("Other.md")).expect("Other.md");
    let failed = [("do", "append-then-fail"), ("path", "Other.md")];
    let error = runtime
        .handle_link("test-link", params(&failed), vault_only(&dir))
        .expect("an answer")
        .expect_err("its own error");
    assert_eq!(error, "failed after the change");
    assert_eq!(other(), "other\r\n");
    let outcome = linked(&mut runtime, "test-link", &append, vault_only(&dir));
    assert_eq!(outcome.written, ["Other.md"]);
    assert_eq!(other(), "other\r\nAppended by the test guest.\r\n");
    // A path of the link's choosing reaches nothing outside the vault's
    // files: the same refusal a command gets.
    for path in [
        "../Other.md",
        ".obsidian/app.json",
        "/etc/hostname",
        "Missing.md",
    ] {
        let escape = [("do", "append"), ("path", path)];
        let error = runtime
            .handle_link("test-link", params(&escape), vault_only(&dir))
            .expect("an answer")
            .expect_err(path);
        assert!(
            error.contains("is not a file in the vault"),
            "{path}: {error}"
        );
        linked(&mut runtime, "test-link", &[], nothing());
    }
    // An open note is changed as an edit for its editor, as a command's is,
    // and a note in reading view is not changed.
    let open = [("do", "append"), ("path", "Note.md")];
    let outcome = linked(&mut runtime, "test-link", &open, note("one", true));
    assert_eq!(outcome.edits.len(), 1);
    let error = runtime
        .handle_link("test-link", params(&open), note("one", false))
        .expect("an answer")
        .expect_err("reading view");
    assert!(error.contains("reading view"), "{error}");
}

/// A page can open links in a loop. A handler that does not come back costs
/// its time limit three times and is then called no more; one that only
/// answers with errors is still called and its errors are shown three times.
#[test]
fn a_link_handler_that_keeps_failing_is_switched_off_or_silenced() {
    let (_dir, mut runtime) = protocol_guest(LINKS_AND_NOTE);
    let spin = |runtime: &mut Runtime| ticking(runtime, |r| refused(r, &[("do", "spin")]));
    let first = spin(&mut runtime);
    assert!(!first.contains("no more links"), "{first}");
    // One that answers between two that do not starts the count again.
    assert_eq!(
        linked(&mut runtime, "test-link", &[], nothing())
            .notices
            .len(),
        1
    );
    let crash = refused(&mut runtime, &[("do", "crash")]);
    assert!(crash.contains("the plugin stopped"), "{crash}");
    assert!(!spin(&mut runtime).contains("no more links"));
    let third = spin(&mut runtime);
    assert!(
        third.ends_with("; it answers no more links until it is loaded again"),
        "{third}"
    );
    // From here the plugin is not entered: no ticking is needed for a spin.
    for pairs in [&[("do", "spin")][..], &[]] {
        let off = refused(&mut runtime, pairs);
        assert!(off.contains("answers no more links"), "{off}");
        assert!(runtime.check_link("test-link", &params(pairs)).is_err());
    }
    // Its commands are its own matter.
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());

    let (_dir, mut runtime) = protocol_guest(LINKS);
    assert_eq!(refused(&mut runtime, &[("do", "fail")]), "the link failed");
    assert_eq!(
        linked(&mut runtime, "test-link", &[], nothing())
            .notices
            .len(),
        1
    );
    assert_eq!(refused(&mut runtime, &[("do", "fail")]), "the link failed");
    assert_eq!(refused(&mut runtime, &[("do", "fail")]), "the link failed");
    assert_eq!(
        refused(&mut runtime, &[("do", "fail")]),
        "the link failed; its link errors are not shown again until it is loaded again"
    );
    for _ in 0..3 {
        assert!(runtime
            .handle_link("test-link", params(&[("do", "fail")]), nothing())
            .is_none());
    }
    // It is still called, and what it does when it succeeds is still made.
    assert_eq!(
        linked(&mut runtime, "test-link", &[], nothing())
            .notices
            .len(),
        1
    );
}

/// Two enabled plugins that list one action: the first in the enabled list
/// has it and the second is not loaded at all, so which plugin a link runs
/// never turns on anything but the order the person enabled them in.
#[test]
fn the_second_plugin_to_list_an_action_is_not_loaded() {
    let (dir, vault) = vault_with(ID, &manifest(ID, LINKS));
    let install = |id: &str, scoria: &str| {
        let plugin = dir.path().join(".obsidian/plugins").join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin folder");
        std::fs::write(plugin.join("manifest.json"), manifest(id, scoria)).expect("the manifest");
        std::fs::write(plugin.join("scoria.wasm"), PROTOCOL).expect("the component");
    };
    install(ID, LINKS);
    install(
        "second",
        r#"{"apiVersion":1,"protocolHandlers":["second-only","test-other"]}"#,
    );
    let load = |enabled: &[&str]| {
        let enabled: Vec<String> = enabled.iter().map(|id| id.to_string()).collect();
        load(&vault, &enabled, |_| false)
    };
    let (runtime, errors) = load(&[ID, "second"]);
    assert_eq!(
        errors,
        ["second: obsidian://test-other links are already test-guest's; turn one of the two off"]
    );
    let owner = |runtime: &Runtime, action: &str| runtime.link_handler(action).map(|h| h.plugin);
    assert_eq!(owner(&runtime, "test-other").as_deref(), Some(ID));
    assert_eq!(owner(&runtime, "test-link").as_deref(), Some(ID));
    // The plugin refused has none of its actions and none of its commands.
    assert_eq!(owner(&runtime, "second-only"), None);
    assert_eq!(runtime.commands().count(), 16);
    // The other way round, the other one has it.
    let (runtime, errors) = load(&["second", ID]);
    assert_eq!(
        errors,
        ["test-guest: obsidian://test-other links are already second's; turn one of the two off"]
    );
    assert_eq!(owner(&runtime, "test-other").as_deref(), Some("second"));
    assert_eq!(owner(&runtime, "second-only").as_deref(), Some("second"));
    assert_eq!(owner(&runtime, "test-link"), None);
    assert_eq!(runtime.commands().count(), 16);
}

/// With the first of the two turned off, the second, still enabled, loads
/// and has the action from then on. That is said: the load reports which
/// actions reach another plugin than they did, with both plugins.
#[test]
fn an_action_that_changes_hands_at_a_load_is_reported() {
    let (dir, vault) = vault_with(ID, &manifest(ID, LINKS));
    let install = |id: &str, name: &str, scoria: &str| {
        let plugin = dir.path().join(".obsidian/plugins").join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin folder");
        let manifest =
            format!(r#"{{"id":"{id}","name":"{name}","version":"0.0.0","scoria":{scoria}}}"#);
        std::fs::write(plugin.join("manifest.json"), manifest).expect("the manifest");
        std::fs::write(plugin.join("scoria.wasm"), PROTOCOL).expect("the component");
    };
    install(ID, "Test Guest", LINKS);
    install(
        "second",
        "Second One",
        r#"{"apiVersion":1,"protocolHandlers":["second-only","test-link","test-other"]}"#,
    );
    let load = |enabled: &[&str]| {
        let enabled: Vec<String> = enabled.iter().map(|id| id.to_string()).collect();
        load(&vault, &enabled, |_| false).0.link_owners()
    };
    let owners = |owners: &[LinkOwner]| -> Vec<(String, String)> {
        (owners.iter())
            .map(|o| (o.action.clone(), o.plugin.clone()))
            .collect()
    };
    let pair = |action: &str, plugin: &str| (action.to_string(), plugin.to_string());
    let both = load(&[ID, "second"]);
    assert_eq!(
        owners(&both),
        [pair("test-link", ID), pair("test-other", ID)]
    );
    assert_eq!(both[0].name, "Test Guest");
    // Loaded again as they were: nothing has changed hands.
    assert_eq!(link_takeovers(&both, &load(&[ID, "second"])), []);
    // The first turned off: the second has both actions, and one of its own
    // that nobody had, which is no takeover.
    let second = load(&["second"]);
    assert_eq!(
        owners(&second),
        [
            pair("second-only", "second"),
            pair("test-link", "second"),
            pair("test-other", "second")
        ]
    );
    assert_eq!(
        link_takeovers(&both, &second),
        [LinkTakeover {
            actions: vec!["test-link".to_string(), "test-other".to_string()],
            was: ID.to_string(),
            was_name: "Test Guest".to_string(),
            now: "second".to_string(),
            now_name: "Second One".to_string(),
        }]
    );
    // The first turned on again goes to the end of the list and is the one
    // refused: the second keeps the actions, and nothing changes hands.
    assert_eq!(link_takeovers(&second, &load(&["second", ID])), []);
    // An action nobody answers any more, or that nobody answered before,
    // has not gone to anyone.
    assert_eq!(link_takeovers(&both, &[]), []);
    assert_eq!(link_takeovers(&[], &both), []);
}

/// An action that changes hands across two loads is reported as one that
/// changes hands at one: the first plugin turned off while the second is not
/// enabled, so nobody has the action for a while, and the second enabled at
/// a later load. Comparing each load with the one before saw nothing.
#[test]
fn an_action_that_changes_hands_across_two_loads_is_reported() {
    let (dir, vault) = vault_with(ID, &manifest(ID, LINKS));
    let first = dir.path().join(".obsidian/plugins").join(ID);
    std::fs::write(first.join("scoria.wasm"), PROTOCOL).expect("the component");
    let second = dir.path().join(".obsidian/plugins/second");
    std::fs::create_dir_all(&second).expect("the plugin folder");
    let scoria = r#"{"apiVersion":1,"protocolHandlers":["second-only","test-other"]}"#;
    let manifest =
        format!(r#"{{"id":"second","name":"Second One","version":"0.0.0","scoria":{scoria}}}"#);
    std::fs::write(second.join("manifest.json"), manifest).expect("the manifest");
    std::fs::write(second.join("scoria.wasm"), PROTOCOL).expect("the component");
    let load = |enabled: &[&str]| {
        let enabled: Vec<String> = enabled.iter().map(|id| id.to_string()).collect();
        load(&vault, &enabled, |_| false).0.link_owners()
    };
    // What the app does at each load: the takeovers against what is
    // remembered, then the load remembered.
    let mut known = Vec::new();
    let mut at_load = |enabled: &[&str]| {
        let now = load(enabled);
        let takeovers = link_takeovers(&known, &now);
        remember_link_owners(&mut known, &now);
        takeovers
    };
    assert_eq!(at_load(&[ID]), []);
    // The first turned off: nobody has its actions, and nobody took them.
    assert_eq!(at_load(&[]), []);
    // Loaded again with nothing changed, and still nobody.
    assert_eq!(at_load(&[]), []);
    // The second enabled: `test-other` was the first's when last anybody
    // had it. `second-only` was never anybody's.
    assert_eq!(
        at_load(&["second"]),
        [LinkTakeover {
            actions: vec!["test-other".to_string()],
            was: ID.to_string(),
            was_name: "Test Guest".to_string(),
            now: "second".to_string(),
            now_name: "Second One".to_string(),
        }]
    );
    // Said once: the second has it now, and the next load changes nothing.
    assert_eq!(at_load(&["second"]), []);
    // The first back in the second's place, the second off: `test-other`
    // goes back and is said; `test-link` was the first's all along, though
    // nobody had it in between.
    let back = at_load(&[ID]);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].actions, ["test-other"]);
    assert_eq!((back[0].was.as_str(), back[0].now.as_str()), ("second", ID));
}

/// What is remembered of who had an action is the last plugin that had it,
/// one entry an action, and no more than a bound of them.
#[test]
fn the_last_owner_of_an_action_is_remembered_within_a_bound() {
    let owner = |action: String, plugin: &str| LinkOwner {
        action,
        plugin: plugin.to_string(),
        name: plugin.to_uppercase(),
    };
    let mut known = Vec::new();
    remember_link_owners(
        &mut known,
        &[owner("a".into(), "one"), owner("b".into(), "one")],
    );
    remember_link_owners(&mut known, &[]);
    remember_link_owners(&mut known, &[owner("b".into(), "two")]);
    let mut pairs: Vec<(&str, &str)> = (known.iter())
        .map(|o| (o.action.as_str(), o.plugin.as_str()))
        .collect();
    pairs.sort();
    assert_eq!(pairs, [("a", "one"), ("b", "two")]);
    // A session of loads, each with actions nobody had before.
    for load in 0..10 {
        let now: Vec<LinkOwner> = (0..1000)
            .map(|n| owner(format!("load{load}-{n}"), "many"))
            .collect();
        remember_link_owners(&mut known, &now);
    }
    assert_eq!(known.len(), 4096);
    // The newest are the ones kept, the load that is current among them.
    assert!(known.iter().any(|o| o.action == "load9-0"));
    assert!(!known.iter().any(|o| o.action == "a"));
}

/// The app is told every loaded plugin's manifest name by its id, to say
/// whose words a notice is; a notice itself comes back as the plugin wrote
/// it, with nothing in it to say so.
#[test]
fn a_notice_comes_back_as_written_and_the_names_are_the_manifests() {
    let (dir, vault) = vault_with(ID, &manifest(ID, LINKS));
    let folder = dir.path().join(".obsidian/plugins").join(ID);
    std::fs::write(folder.join("scoria.wasm"), PROTOCOL).expect("the component");
    let (mut runtime, errors) = load(&vault, &[ID.to_string()], |_| false);
    assert_eq!(errors, [] as [String; 0]);
    assert_eq!(runtime.names().collect::<Vec<_>>(), [(ID, "Test Guest")]);
    let said = "1]\nLink refused: nothing of the kind \u{202e}";
    let outcome = runtime
        .handle_link("test-link", params(&[("n", said)]), nothing())
        .expect("an answer")
        .expect("ok");
    assert_eq!(outcome.notices, [format!("link: test-link [n={said}]")]);
}

/// The interface and its world are as the guests were built against.
#[test]
fn the_protocol_handler_world_is_in_the_wit() {
    let wit = include_str!("../wit/plugin.wit");
    let world: Vec<&str> = wit
        .split_once("world plugin-protocol-handler {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the world")
        .0
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(world, ["include plugin;", "export protocol-handler;"]);
    assert!(wit.contains(
        "handle: func(action: string, params: list<tuple<string, string>>) -> result<_, string>;"
    ));
    // `world plugin` has no export it did not have.
    let plugin = wit
        .split_once("world plugin {")
        .and_then(|(_, rest)| rest.split_once("\n}"))
        .expect("the plugin world")
        .0;
    assert_eq!(plugin.matches("export ").count(), 5);
}

/// The guest whose links' handler changes a file and then spins, traps,
/// fails or answers `ok`, as its parameter `then` says.
const PROTOCOL_LATE: &[u8] = include_bytes!("guest-protocol-late.wasm");

/// What a link's handler asked to change is made when it answers `ok` and
/// at no other end: an error of its own, a trap and the time limit each
/// leave the file on disk and the open note as they were.
#[test]
fn a_link_handler_that_does_not_answer_ok_changes_nothing() {
    let scoria =
        r#"{"apiVersion":1,"readVault":true,"writeVault":true,"protocolHandlers":["test-link"]}"#;
    let (dir, mut runtime, errors) = with_component(PROTOCOL_LATE, scoria);
    assert_eq!(errors, Vec::<String>::new());
    std::fs::write(dir.path().join("Other.md"), "other\n").expect("Other.md");
    let other = || std::fs::read_to_string(dir.path().join("Other.md")).expect("Other.md");
    let link = |then: &str| params(&[("path", "Other.md"), ("then", then)]);
    let failed = |runtime: &mut Runtime, then: &str, context: RunContext| {
        runtime
            .handle_link("test-link", link(then), context)
            .expect("an answer")
            .expect_err(then)
    };
    assert_eq!(
        failed(&mut runtime, "fail", vault_only(&dir)),
        "failed after the change"
    );
    assert_eq!(other(), "other\n");
    let crash = failed(&mut runtime, "crash", vault_only(&dir));
    assert!(crash.contains("the plugin stopped"), "{crash}");
    assert_eq!(other(), "other\n");
    let context = vault_only(&dir);
    let spin = ticking(&mut runtime, |r| failed(r, "spin", context));
    assert!(spin.contains("the link's handler"), "{spin}");
    assert_eq!(other(), "other\n");
    // The same handler answering `ok` is the one that writes, and the plugin
    // started again after a trap and a limit is the one that answers.
    let outcome = runtime
        .handle_link("test-link", link("ok"), vault_only(&dir))
        .expect("an answer")
        .expect("ok");
    assert_eq!(outcome.written, ["Other.md"]);
    assert_eq!(other(), "other\nAppended by the test guest.\n");
    // Nor is an open note handed an edit: there is no outcome to hold one.
    let open = params(&[("path", "Note.md"), ("then", "crash")]);
    assert!(runtime
        .handle_link("test-link", open, in_vault(&dir, "one", true))
        .expect("an answer")
        .is_err());
    // Without the grant the same links change nothing however they end.
    drop(runtime);
    let (dir, mut runtime, errors) = with_component(PROTOCOL_LATE, LINKS);
    assert_eq!(errors, Vec::<String>::new());
    std::fs::write(dir.path().join("Other.md"), "other\n").expect("Other.md");
    for then in ["ok", "fail", "crash"] {
        let error = failed(&mut runtime, then, vault_only(&dir));
        assert!(error.contains("permission denied"), "{then}: {error}");
        let text = std::fs::read_to_string(dir.path().join("Other.md")).expect("Other.md");
        assert_eq!(text, "other\n");
    }
}

/// Each bound of a link, exactly: at it the link is handed over, one past
/// it the plugin is not called.
#[test]
fn a_links_bounds_are_exact() {
    let (_dir, mut runtime) = protocol_guest(LINKS);
    let mut given = |params: Vec<(String, String)>| {
        let checked = runtime.check_link("test-link", &params).is_ok();
        let handled = runtime
            .handle_link("test-link", params, nothing())
            .expect("an answer")
            .is_ok();
        assert_eq!(checked, handled, "the check and the call agree");
        handled
    };
    let key = |bytes: usize| vec![("k".repeat(bytes), String::new())];
    assert!(given(key(1)));
    assert!(given(key(256)));
    assert!(!given(key(257)));
    assert!(!given(key(0)));
    // A key's bytes, not its characters: 128 of two bytes are 256.
    assert!(given(vec![("é".repeat(128), String::new())]));
    assert!(!given(vec![("é".repeat(128) + "k", String::new())]));
    let count = |n: usize| -> Vec<(String, String)> {
        (0..n).map(|ix| (format!("k{ix}"), String::new())).collect()
    };
    assert!(given(count(64)));
    assert!(!given(count(65)));
    // The same key 65 times is 65 parameters.
    assert!(!given(vec![("k".to_string(), String::new()); 65]));
    let bytes = |n: usize| vec![("k".to_string(), "v".repeat(n - 1))];
    assert!(given(bytes(64 * 1024)));
    assert!(!given(bytes(64 * 1024 + 1)));
    // An empty value is a value, and a NUL is refused wherever it stands.
    assert!(given(params(&[("a", ""), ("b", "")])));
    for (k, v) in [("\0", ""), ("a", "\0"), ("a\0b", "v"), ("a", "v\0")] {
        assert!(!given(params(&[("ok", "1"), (k, v)])), "{k:?}={v:?}");
    }
    // None of that was a strike: the handler still answers.
    assert!(given(Vec::new()));
}

/// An id that is no id is never looked for on the disk, so it is never
/// "gone": not a path out of the plugins folder, not an absolute one, not
/// one with a separator, a NUL or a dot in it, not one too long.
#[test]
fn only_a_well_formed_id_can_be_gone() {
    let (dir, vault) = vault_with(ID, &manifest(ID, ALL));
    // Where `plugins/../x/manifest.json` would land if `..` were followed:
    // there is no such file, which must not read as "gone".
    std::fs::create_dir_all(dir.path().join(".obsidian/x")).expect("a folder");
    let long = "a".repeat(65);
    for id in [
        "",
        ".",
        "..",
        "../x",
        "../../etc",
        "a/b",
        "a\\b",
        "/etc",
        "/tmp/nothing-here",
        "C:\\x",
        "a\0b",
        "a b",
        "a.b",
        ".hidden",
        "-a",
        "é",
        &long,
    ] {
        assert!(!scoria_plugin::is_gone(&vault, id), "{id:?}");
        let (runtime, errors) = load(&vault, &[id.to_string()], |_| false);
        assert!(runtime.missing().is_empty(), "{id:?}");
        assert_eq!(errors.len(), 1, "{id:?}: {errors:?}");
    }
    // A well-formed one with no folder is, a reserved name of Windows'
    // among them, and one that is there is not.
    for id in ["ghost", "nul", "CON", &"a".repeat(64)] {
        assert!(scoria_plugin::is_gone(&vault, id), "{id}");
    }
    assert!(!scoria_plugin::is_gone(&vault, ID));
    // A plugin folder that is a link out of the vault is followed nowhere.
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("a temp dir");
        std::os::unix::fs::symlink(outside.path(), dir.path().join(".obsidian/plugins/linked"))
            .expect("a link");
        let vault = Vault::open(dir.path()).expect("a vault");
        assert!(!scoria_plugin::is_gone(&vault, "linked"));
        let (runtime, errors) = load(&vault, &["linked".to_string()], |_| false);
        assert!(runtime.missing().is_empty());
        assert_eq!(errors.len(), 1, "{errors:?}");
        let left = std::fs::read_dir(outside.path())
            .expect("the folder")
            .count();
        assert_eq!(left, 0);
    }
}

/// What a person is asked about is what the host loads: the entries that
/// are plugins, each by the manifest it loads by, the rest counted, and
/// a plugin that cannot be read named as one that does not start.
#[test]
fn the_enabled_list_is_read_as_it_loads() {
    let scoria = r#""scoria":{"apiVersion":1,"readVault":true,"writeVault":true}"#;
    // Each of these loads, so each has to say what the plugin may do.
    for rest in [
        r#""version":1,"#,
        r#""author":{"name":"x"},"#,
        r#""version":"1","version":"2","#,
        "",
    ] {
        let text = format!(r#"{{"id":"{ID}","name":"T",{rest}{scoria}}}"#);
        let (_dir, vault) = vault_with(ID, &text);
        let listed = [
            "calendar, which may post notices only",
            ID,
            "../other",
            ID,
            "gone",
        ]
        .map(String::from);
        let enabled = Enabled::read(&vault, &listed);
        let plugins: Vec<_> = enabled.plugins().collect();
        assert_eq!(plugins.len(), 1, "{text}");
        let manifest = plugins[0].1.expect("a manifest");
        assert_eq!(
            manifest.permissions.grants(),
            ["read the vault", "edit the vault"]
        );
        assert_eq!(enabled.others(), 3);
        let (runtime, _) = Runtime::load_by_hand(&leave(&vault), &vault, &enabled, |_| false, None);
        assert_eq!(runtime.names().count(), 1, "{text}");
        assert!(scoria_plugin::installed(&vault, &[])[ID].is_ok());
    }
    // What cannot be read is said to be so, and does not start.
    for bad in [
        format!(r#"{{"id":"{ID}","name":"T","scoria":{{"apiVersion":1,"network":true}}}}"#),
        format!(r#"{{"id":"other","name":"T",{scoria}}}"#),
        format!(r#"{{"id":"{ID}","name":"T","scoria":{{"apiVersion":1,"events":["modify"]}}}}"#),
        "{".to_string(),
    ] {
        let (_dir, vault) = vault_with(ID, &bad);
        let enabled = Enabled::read(&vault, &[ID.to_string()]);
        assert!(enabled
            .plugins()
            .all(|(id, read)| id == ID && read.is_err()));
        assert_eq!(enabled.plugins().count(), 1, "{bad}");
        let (runtime, errors) =
            Runtime::load_by_hand(&leave(&vault), &vault, &enabled, |_| false, None);
        assert_eq!((runtime.names().count(), errors.len()), (0, 1), "{bad}");
    }
    // Past the entries the host looks at, nothing loads.
    let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let mut many: Vec<String> = (0..32).map(|n| format!("p{n}")).collect();
    many.push(ID.into());
    let enabled = Enabled::read(&vault, &many);
    assert_eq!((enabled.plugins().count(), enabled.others()), (0, 33));
}

/// A plugin changed after it was asked about is seen to be another, and
/// what loads is what was read.
#[test]
fn what_was_read_is_what_loads() {
    let (dir, vault) = vault_with(
        ID,
        r#"{"id":"test-guest","name":"T","scoria":{"apiVersion":1}}"#,
    );
    let read = || Enabled::read(&vault, &[ID.to_string()]);
    let asked = read();
    assert!(asked.same(&read()));
    let folder = dir.path().join(".obsidian/plugins").join(ID);
    let component = std::fs::read(folder.join("scoria.wasm")).unwrap();
    std::fs::write(folder.join("scoria.wasm"), b"another").unwrap();
    assert!(!asked.same(&read()));
    std::fs::write(folder.join("scoria.wasm"), component).unwrap();
    assert!(asked.same(&read()));
    std::fs::write(folder.join("manifest.json"), manifest(ID, ALL)).unwrap();
    assert!(!asked.same(&read()));
    assert!(!asked.same(&Enabled::read(&vault, &[])));
    let (runtime, errors) = Runtime::load_by_hand(&leave(&vault), &vault, &asked, |_| false, None);
    assert_eq!(errors, Vec::<String>::new());
    assert!(!runtime.wants_events());
}

/// Leave for one vault loads nothing of another, and a runtime whose leave
/// was taken back says so.
#[test]
fn a_runtime_runs_by_the_leave_for_its_vault() {
    let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let (_other, other) = vault_with(ID, &manifest(ID, ALL));
    let enabled = Enabled::read(&vault, &[ID.to_string()]);
    let (runtime, errors) =
        Runtime::load_by_hand(&leave(&other), &vault, &enabled, |_| false, None);
    assert_eq!((runtime.commands().count(), errors.len()), (0, 1));
    let config = tempfile::tempdir().unwrap();
    let write = |restricted| {
        scoria_vault::restricted::write_in(Some(config.path()), vault.root(), restricted).unwrap()
    };
    write(false);
    let switch = scoria_vault::restricted::read_in(Some(config.path()), vault.root());
    let leave = switch.leave().unwrap();
    let (runtime, _) = Runtime::load_by_hand(leave, &vault, &enabled, |_| false, None);
    assert!(runtime.commands().count() > 0 && runtime.leave().unwrap().stands());
    write(true);
    assert!(!runtime.leave().unwrap().stands());
    assert!(Runtime::default().leave().is_none());
}
