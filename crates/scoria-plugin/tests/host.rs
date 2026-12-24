//! The host against a real component: `guest.wasm`, built from `guest/` by
//! `just plugin-guest`, in a vault made for each test.

use scoria_plugin::{Access, OpenNote, Outcome, RunContext, Runtime};
use scoria_vault::Vault;
use std::sync::Arc;
use std::time::{Duration, Instant};

const GUEST: &[u8] = include_bytes!("guest.wasm");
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

fn loaded(scoria: &str) -> (tempfile::TempDir, Runtime) {
    let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
    let (runtime, errors) = Runtime::load(&vault, &[ID.to_string()], |_| false);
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
    let (runtime, errors) = Runtime::load(&vault, &[], |_| false);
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

#[test]
fn a_large_note_is_within_the_budget() {
    let (_dir, mut runtime) = loaded(ALL);
    // Just under the 2 MiB a note may be.
    let text = "word ".repeat(400_000);
    let outcome = runtime
        .run(&id("count-words"), note(&text, false))
        .expect("runs");
    assert_eq!(outcome.notices, ["Note.md: 400000 words"]);
}

#[test]
fn a_command_that_never_returns_is_stopped_and_the_plugin_goes_on() {
    let (_dir, mut runtime) = loaded(ALL);
    let started = Instant::now();
    let error = runtime
        .run(&id("spin"), note("one", true))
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
    assert!(!runtime.can_run(&id("slow-check"), Some("Note.md")));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(runtime.can_run(&id("count-words"), Some("Note.md")));
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());
}

#[test]
fn a_plugin_that_cannot_be_loaded_is_reported_and_skipped() {
    let load = |folder: &str, manifest: &str, enabled: &str| {
        let (_dir, vault) = vault_with(folder, manifest);
        let (runtime, errors) = Runtime::load(&vault, &[enabled.to_string()], |_| false);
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
    let (runtime, errors) = Runtime::load(&vault, &[ID.to_string()], |_| false);
    assert_eq!(runtime.commands().count(), 0);
    assert_eq!(errors.len(), 1);
}

#[test]
fn a_plugin_claiming_a_reserved_command_is_rejected_whole() {
    let (_dir, vault) = vault_with(ID, &manifest(ID, ALL));
    let (runtime, errors) = Runtime::load(&vault, &[ID.to_string()], |id| id == "test-guest:spin");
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
        let (mut runtime, errors) = Runtime::load_cached(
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
    let error = runtime
        .process("test-spin", "x", "N.md")
        .expect("claimed")
        .expect_err("stopped");
    assert!(error.contains("time limit"), "{error}");
    // The same block drawn again is not run again.
    let again = Instant::now();
    assert_eq!(runtime.process("test-spin", "x", "N.md"), Some(Err(error)));
    assert!(again.elapsed() < Duration::from_millis(50));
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
    let (runtime, errors) = Runtime::load(&vault, &enabled, |_| false);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("second: code-block language"),
        "{errors:?}"
    );
    assert!(runtime.contains_command("first:count-words"));
    assert!(!runtime.contains_command("second:count-words"));
}

// ---- Events ---------------------------------------------------------------

use scoria_plugin::{Delivery, Event, Renamed};

/// The guest built without its event handler: a component of `plugin` alone.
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
    let load = |scoria: &str| {
        let (dir, vault) = vault_with(ID, &manifest(ID, scoria));
        std::fs::write(
            dir.path().join(".obsidian/plugins/test-guest/scoria.wasm"),
            PLAIN,
        )
        .expect("the component");
        Runtime::load(&vault, &[ID.to_string()], |_| false)
    };
    let (mut runtime, errors) = load(ALL);
    assert_eq!(errors, Vec::<String>::new());
    assert!(!runtime.wants_events());
    assert!(runtime.run(&id("count-words"), note("one", false)).is_ok());
    let (runtime, errors) = load(&listening(r#""readVault":true"#));
    assert_eq!(runtime.commands().count(), 0);
    assert!(errors[0].contains("does not export"), "{errors:?}");
}

#[test]
fn a_manifest_lists_known_events_once_and_with_a_read_grant() {
    let refused = |scoria: &str| {
        let (_dir, vault) = vault_with(ID, &manifest(ID, scoria));
        let (runtime, errors) = Runtime::load(&vault, &[ID.to_string()], |_| false);
        assert_eq!(runtime.commands().count(), 0, "{scoria}");
        errors.join("; ")
    };
    assert!(
        refused(r#"{"apiVersion":1,"readVault":true,"events":["file-open"]}"#)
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
    // 3000 files arriving at once: three calls, each within a command's limit.
    runtime.queue_events((0..3000).map(|n| Event::Create(format!("N{n:04}.md"))));
    let started = Instant::now();
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 1024);
    assert_eq!(
        outcome.notices,
        ["events: 1024 from create N0000.md to create N1023.md"]
    );
    assert_eq!(runtime.pending_events(), [ID]);
    assert_eq!(delivered(&mut runtime, vault_only(&dir)).0, 1024);
    let (events, outcome) = delivered(&mut runtime, vault_only(&dir));
    assert_eq!(events, 952);
    assert_eq!(
        outcome.notices,
        ["events: 952 from create N2048.md to create N2999.md"]
    );
    assert!(runtime.pending_events().is_empty());
    assert!(started.elapsed() < Duration::from_secs(5));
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
    let (_, errors) = Runtime::load(&vault, &[ID.to_string()], |_| false);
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
    let error = undelivered(&mut runtime, vault_only(&dir));
    assert!(
        error.contains("event handler ran past its time limit"),
        "{error}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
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
    let (_, errors) = Runtime::load(&vault, &[ID.to_string()], |_| false);
    assert!(errors[0].contains(&export), "{errors:?}");
}
