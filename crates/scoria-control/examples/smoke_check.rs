//! Drives a built `scoria` over the control socket through the ways an edit
//! can be lost, and fails when one is. The app crate has no gpui test
//! harness, so what a key press or another program's write does to the
//! files is checked here, in the running app, after every build in CI.
//!
//! ```text
//! cargo run -p scoria-control --example smoke_check -- target/debug/scoria \
//!     [--timeout <secs>] [--only <check>]
//! ```
//!
//! Six starts of the app (five on Windows), each on a throwaway vault with a configuration
//! folder of its own (`SCORIA_CONFIG_DIR`), so nothing of the machine's is
//! read or written:
//!
//! - `quit-note`: a note opened in a new tab and typed into, and Ctrl+Q
//!   (Cmd+Q on macOS) pressed at once through `keys`. After the exit the
//!   note holds the typing and `workspace.json` names the tab.
//! - `outside-change`: a note typed into and then written by another
//!   program (`write_file`). On another line the two are merged under
//!   Obsidian's notice and the autosave writes both; on the same line the
//!   edits are kept under a notice and the file keeps the other program's
//!   bytes. Then the note's folder is made read-only, so that the copy a
//!   quit writes of such edits cannot be written: Ctrl+Q is refused and
//!   the app stays. With the folder writable again "Save a copy"
//!   (`notice_action`) writes them and `quit` goes through.
//! - `quit-canvas`: a card of a canvas nudged and Ctrl+Q pressed at once.
//!   After the exit the canvas holds the card where it was moved to.
//! - `term-note` (Unix): as `quit-note`, but the app is sent SIGTERM, as a
//!   logout, a shutdown and `kill` send it, instead of the key. It exits
//!   with success, and the note and the layout are written all the same.
//! - `config-outside`: `app.json`, `bookmarks.json` and `hotkeys.json`
//!   rewritten by this process while the app runs. A setting toggled and a
//!   bookmark added in the app straight afterwards leave what was written
//!   from outside, byte for byte around their own change, and a hotkey
//!   written from outside is the command's hotkey without a restart.
//! - `pane-reload`: two panes, a note in the left one and another in the
//!   right. The right one's note renamed with `alwaysUpdateLinks` on, which
//!   rewrites a link in the left one's file: the left pane's editor takes
//!   the new text without being clicked, and typing into it afterwards is
//!   saved with the new link and no notice. Then another program appends a
//!   line to the same file, and the left pane takes that too.
//!
//! Nothing here sleeps for a fixed time: every wait asks `state` or reads
//! the file until what is expected is there, and fails with what was there
//! instead when it does not come. `tools/ci/launch-check.sh` is how CI
//! calls it, after `launch_check`.

use scoria_control::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, Instant};

/// The quit key as `keys` takes it: gpui resolves `secondary` to Cmd on
/// macOS and to Ctrl on Windows and Linux, which is how the app binds it
/// (`mod-q` in `crates/scoria/src/main.rs`).
const QUIT_KEY: &str = "secondary-q";

/// The same for the canvas's Select all.
const SELECT_ALL_KEY: &str = "secondary-a";

/// The same for the end of the note.
const END_KEY: &str = "secondary-end";

/// How long one thing may take to show up: a notice, an autosave (two
/// seconds after the first unsaved change), a merge (a second after the
/// other program's write), an exit. Generous, because a CI runner draws in
/// software and its file watcher can lag; a pass never waits this long.
const STEP: Duration = Duration::from_secs(30);

type Check = fn(&Run) -> Result<(), String>;

const CHECKS: &[(&str, Check)] = &[
    ("quit-note", quit_saves_a_note),
    ("outside-change", outside_change),
    ("quit-canvas", quit_saves_a_canvas),
    #[cfg(unix)]
    ("term-note", sigterm_saves_a_note),
    ("config-outside", config_changed_outside),
    ("pane-reload", other_pane_reloads),
];

/// What every check is given.
struct Run {
    binary: PathBuf,
    timeout: Duration,
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    const USAGE: &str = "usage: smoke_check <scoria binary> [--timeout <secs>] [--only <check>]";
    let Some(binary) = args.next().map(PathBuf::from) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut run = Run {
        binary,
        timeout: Duration::from_secs(120),
    };
    let mut only = None;
    while let Some(arg) = args.next() {
        let value = args.next().and_then(|v| v.to_str().map(str::to_string));
        match (arg.to_str(), value) {
            (Some("--timeout"), Some(secs)) => match secs.parse() {
                Ok(secs) => run.timeout = Duration::from_secs(secs),
                Err(_) => {
                    eprintln!("smoke_check: --timeout takes whole seconds, not {secs:?}");
                    return ExitCode::from(2);
                }
            },
            (Some("--only"), Some(name)) if CHECKS.iter().any(|(n, _)| *n == name) => {
                only = Some(name)
            }
            _ => {
                let names: Vec<&str> = CHECKS.iter().map(|(n, _)| *n).collect();
                eprintln!(
                    "smoke_check: bad argument {arg:?}\n{USAGE}\nchecks: {}",
                    names.join(", ")
                );
                return ExitCode::from(2);
            }
        }
    }

    let started = Instant::now();
    let mut failed = 0;
    for (name, check) in CHECKS {
        if only.as_deref().is_some_and(|only| only != *name) {
            continue;
        }
        let began = Instant::now();
        match check(&run) {
            Ok(()) => println!(
                "smoke_check: ok {name} in {:.1} s",
                began.elapsed().as_secs_f32()
            ),
            Err(e) => {
                failed += 1;
                eprintln!("smoke_check: FAILED {name}: {e}");
            }
        }
    }
    if failed > 0 {
        eprintln!("smoke_check: {failed} check(s) failed");
        return ExitCode::FAILURE;
    }
    println!(
        "smoke_check: all passed in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    ExitCode::SUCCESS
}

// ---- the checks -------------------------------------------------------------------------------

/// Ctrl+Q straight after typing: the autosave has not run, so only the quit
/// can have written the note, and only the quit the layout with the new tab.
fn quit_saves_a_note(run: &Run) -> Result<(), String> {
    const TYPED: &str = "typed just before the quit ";
    let mut app = App::start(
        run,
        "note",
        &[
            ("Welcome.md", "# Welcome\n\nStarted by CI.\n"),
            ("Quit.md", "first line\nsecond line\n"),
        ],
    )?;
    app.open("Welcome.md")?;
    app.call("command", json!({"id": "workspace:new-tab"}))?;
    app.open("Quit.md")?;
    app.type_text(TYPED)?;
    app.press_quit()?;
    app.wait_exit()?;
    app.expect_note_and_layout("Ctrl+Q", "Quit.md", TYPED)
}

/// SIGTERM straight after typing: no key asks the app to quit, and it has
/// to save as if one had. The autosave has not run and the layout's own
/// write (a second after the tab opened) may not have either.
#[cfg(unix)]
fn sigterm_saves_a_note(run: &Run) -> Result<(), String> {
    const TYPED: &str = "typed just before the signal ";
    let mut app = App::start(
        run,
        "term",
        &[
            ("Welcome.md", "# Welcome\n\nStarted by CI.\n"),
            ("Term.md", "first line\nsecond line\n"),
        ],
    )?;
    app.open("Welcome.md")?;
    app.call("command", json!({"id": "workspace:new-tab"}))?;
    app.open("Term.md")?;
    app.type_text(TYPED)?;
    let sent = Command::new("kill")
        .args(["-TERM", &app.child.id().to_string()])
        .status();
    match sent {
        Ok(status) if status.success() => {}
        other => return Err(format!("could not send SIGTERM to the app: {other:?}")),
    }
    // Ended by the signal itself, the status is not a success.
    app.wait_exit()?;
    app.expect_note_and_layout("SIGTERM", "Term.md", TYPED)
}

/// Another program writes the note while it has unsaved typing.
fn outside_change(run: &Run) -> Result<(), String> {
    const NOTE: &str = "notes/Shared.md";
    const START: &str = "alpha\nbravo\ncharlie\ndelta\necho\n";
    let mut app = App::start(run, "outside", &[(NOTE, START)])?;
    app.open(NOTE)?;

    // -- Another line: merged. The caret is at the start of the note, so the
    // typing is on the first line and the other program's change on the last.
    app.type_text("LOCAL ")?;
    app.call(
        "write_file",
        json!({"path": NOTE, "text": "alpha\nbravo\ncharlie\ndelta\necho OUTSIDE\n"}),
    )?;
    app.wait_notice(
        "has been modified externally, merging changes automatically",
        "the merge notice, after another program changed another line of a note with unsaved \
         typing",
    )?;
    let merged = "LOCAL alpha\nbravo\ncharlie\ndelta\necho OUTSIDE\n";
    app.wait_file(
        NOTE,
        merged,
        "the autosave to write both the typing and the other program's line",
    )?;
    app.wait_state(
        "the merged note to count as saved (`file.dirty` false, nothing in `kept`)",
        |state| state["file"]["dirty"] == json!(false) && state["kept"] == json!([]),
    )?;

    // -- The same line: a conflict. The edits stay on screen, in no file.
    app.type_text("MINE ")?;
    let theirs = "THEIRS alpha\nbravo\ncharlie\ndelta\necho OUTSIDE\n";
    app.call("write_file", json!({"path": NOTE, "text": theirs}))?;
    app.wait_state(
        "`kept` to list the note as changed, with both buttons, after another program changed \
         the line being typed in",
        |state| {
            state["kept"]
                == json!([{"path": NOTE, "kind": "note", "why": "changed", "actions": ["copy", "disk"]}])
        },
    )?;
    app.wait_notice(
        "was changed by another program. Your edits to it are not saved.",
        "the conflict notice",
    )?;
    app.expect_file(NOTE, theirs, "a conflict leaves the other program's bytes")?;

    // -- Quitting with such edits writes a copy beside the file. Where that
    // cannot be written either, the quit is refused.
    let folder = app.vault.join("notes");
    let mut lock = ReadOnly::new(&folder);
    if lock.enforced() {
        let reply = app.call("keys", json!({"keys": [QUIT_KEY]}))?;
        if reply["handled"] != json!([true]) {
            return Err(format!("nothing took {QUIT_KEY}: {reply}"));
        }
        app.wait_notice(
            "are in no file. Do that again to lose them.",
            "the refusal, after Ctrl+Q with edits that neither the file nor a copy can take",
        )?;
        // The refusal was drawn by a process that is still there, and it
        // still answers.
        if let Some(status) = app.exited()? {
            return Err(format!(
                "Ctrl+Q was to be refused (unsaved edits, a read-only folder), but the app \
                 exited with {status}; {NOTE} holds {:?}",
                app.read(NOTE)
            ));
        }
        app.call("ping", json!({}))?;
        app.expect_file(NOTE, theirs, "a refused quit writes nothing over the file")?;
    } else {
        // Root writes into a folder without the write bit, and a Windows
        // folder's read-only attribute does not stop a new file in it:
        // without a folder that refuses there is no refusal to see.
        println!(
            "smoke_check: SKIPPED the refused quit: {} takes new files though made read-only",
            folder.display()
        );
    }
    lock.release();

    // -- "Save a copy", now that the folder takes one.
    let reply = app.call("notice_action", json!({"action": "copy", "path": NOTE}))?;
    let copy = "notes/Shared 1.md";
    if reply["copy"] != json!(copy) {
        return Err(format!(
            "\"Save a copy\" was to write {copy:?}, but answered {reply}"
        ));
    }
    app.expect_file(
        copy,
        "LOCAL MINE alpha\nbravo\ncharlie\ndelta\necho OUTSIDE\n",
        "\"Save a copy\" writes the edits that were on screen",
    )?;
    app.call("quit", json!({}))
        .map_err(|e| format!("with the edits in a copy the quit was to go through: {e}"))?;
    app.wait_exit()?;
    app.expect_file(NOTE, theirs, "the file is the other program's to the end")
}

/// Ctrl+Q straight after moving a card.
fn quit_saves_a_canvas(run: &Run) -> Result<(), String> {
    const BOARD: &str = "{\"nodes\":[{\"id\":\"c1\",\"type\":\"text\",\"text\":\"A card\",\
        \"x\":0,\"y\":0,\"width\":250,\"height\":60}],\"edges\":[]}";
    let mut app = App::start(run, "canvas", &[("Board.canvas", BOARD)])?;
    app.open("Board.canvas")?;
    app.call("focus", json!({"set": "canvas"}))?;
    let reply = app.call("keys", json!({"keys": [SELECT_ALL_KEY, "right"]}))?;
    if reply["handled"] != json!([true, true]) {
        return Err(format!(
            "the canvas did not take Select all and Right: {reply}"
        ));
    }
    let state = app.call("state", json!({}))?;
    if state["canvas"]["dirty"] != json!(true) {
        return Err(format!(
            "nudging the card was to leave the canvas unsaved, `canvas` says {}",
            state["canvas"]
        ));
    }
    app.press_quit()?;
    app.wait_exit()?;

    let text = app.read("Board.canvas")?;
    let x = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|canvas| canvas["nodes"][0]["x"].as_f64());
    match x {
        Some(x) if x > 0.0 => Ok(()),
        _ => Err(format!(
            "Ctrl+Q lost the canvas edit: expected the card nudged right of x = 0, \
             Board.canvas holds {text}"
        )),
    }
}

/// Another program (this process) rewrites config files under the running
/// app, which then changes them itself.
fn config_changed_outside(run: &Run) -> Result<(), String> {
    const APP: &str = ".obsidian/app.json";
    const BOOKMARKS: &str = ".obsidian/bookmarks.json";
    let files = [("Alpha.md", "Alpha\n"), ("Beta.md", "Beta\n")];
    let mut app = App::start(run, "config", &files)?;
    app.open("Alpha.md")?;

    // -- app.json. Line numbers are turned on in the app, so that it holds
    // a value the other program then changes.
    app.call("command", json!({"id": "editor:toggle-line-numbers"}))?;
    app.wait_file(
        APP,
        "{\n  \"showLineNumber\": true\n}",
        "Line numbers, turned on by its command, to be written",
    )?;
    // In a layout of its own: a key the app holds turned off, one it holds
    // no value for, one it does not model.
    app.write(
        APP,
        "{\n\t\"showLineNumber\": false,\n\t\"vimMode\": true,\n\t\"futureKey\": {\"b\": 1, \"a\": 2}\n}\n",
    )?;
    app.call(
        "command",
        json!({"id": "editor:toggle-readable-line-length"}),
    )?;
    app.wait_file(
        APP,
        "{\n  \"showLineNumber\": false,\n  \"vimMode\": true,\n  \"futureKey\": {\n    \"b\": 1,\n    \
         \"a\": 2\n  },\n  \"readableLineLength\": false\n}",
        "another program's app.json to keep its keys and their order when a setting is toggled \
         in the app straight after it was written",
    )?;

    // -- bookmarks.json: a bookmark from outside, then one made in the app.
    app.write(
        BOOKMARKS,
        "{\"items\": [{\"type\": \"file\", \"ctime\": 1798221700000, \"path\": \"Beta.md\", \
         \"futureField\": 1}], \"futureKey\": 1}",
    )?;
    app.call("command", json!({"id": "bookmarks:bookmark-current-view"}))?;
    app.wait_state("the prompt for the bookmark's title", |state| {
        state["modal"]["kind"].as_str().is_some_and(|k| k != "none")
    })?;
    app.call("keys", json!({"keys": ["enter"]}))?;
    let until = app.step_end();
    loop {
        let text = app.read(BOOKMARKS)?;
        let file: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let paths: Vec<&str> = file["items"]
            .as_array()
            .map(|items| items.iter().filter_map(|i| i["path"].as_str()).collect())
            .unwrap_or_default();
        if paths == ["Beta.md", "Alpha.md"]
            && file["items"][0]["futureField"] == json!(1)
            && file["futureKey"] == json!(1)
        {
            break;
        }
        if Instant::now() >= until {
            return Err(format!(
                "a bookmark another program added was to stay, with its unknown keys, beside the \
                 one added in the app: expected Beta.md then Alpha.md in {BOOKMARKS}, its bytes \
                 are {text:?}"
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    // -- hotkeys.json: read again when it changes.
    app.write(
        ".obsidian/hotkeys.json",
        "{\"editor:toggle-bold\": [{\"modifiers\": [\"Mod\", \"Shift\"], \"key\": \"B\"}]}",
    )?;
    let until = app.step_end();
    loop {
        let commands = app.call("list_commands", json!({}))?;
        let hotkeys = commands
            .as_array()
            .and_then(|all| all.iter().find(|c| c["id"] == "editor:toggle-bold"))
            .map(|c| c["hotkeys"].clone())
            .unwrap_or(Value::Null);
        if hotkeys.to_string().contains("shift-b") {
            break;
        }
        if Instant::now() >= until {
            return Err(format!(
                "a hotkey another program wrote into hotkeys.json was to be the command's \
                 without a restart: `list_commands` gives Toggle bold {hotkeys}"
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    // -- The app wrote app.json, bookmarks.json and the layout through a
    // temporary file each, renamed over the file: none of them is left.
    let folder = app.vault.join(".obsidian");
    let left: Vec<String> = std::fs::read_dir(&folder)
        .map_err(|e| format!("cannot list {}: {e}", folder.display()))?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".scoria-tmp"))
        .collect();
    if !left.is_empty() {
        return Err(format!(
            "a config write was to leave no temporary file behind: {left:?} in .obsidian"
        ));
    }
    Ok(())
}

/// A note shown in the pane that is not active, whose file changes: by a
/// rename's link rewrite made in the other pane, then by another program.
fn other_pane_reloads(run: &Run) -> Result<(), String> {
    const ALPHA: &str = "Alpha.md";
    let files = [
        (ALPHA, "Alpha body\n\nLink to [[Beta]].\n"),
        ("Beta.md", "Beta body\n"),
        (".obsidian/app.json", "{\"alwaysUpdateLinks\": true}"),
    ];
    let mut app = App::start(run, "panes", &files)?;
    app.open(ALPHA)?;
    app.call("command", json!({"id": "workspace:split-vertical"}))?;
    app.open("Beta.md")?;

    // -- Beta renamed to Delta in the right pane: Alpha's link is rewritten
    // on disk, and the left pane's editor follows without a click.
    app.call("keys", json!({"keys": ["f2"]}))?;
    app.wait_state("the rename prompt, after F2", |state| {
        state["modal"]["kind"].as_str().is_some_and(|k| k != "none")
    })?;
    app.type_text_anywhere("Delta")?;
    app.call("keys", json!({"keys": ["enter"]}))?;
    let renamed = "Alpha body\n\nLink to [[Delta]].\n";
    app.wait_file(ALPHA, renamed, "the rename to rewrite the link in Alpha.md")?;
    app.wait_group_text(
        ALPHA,
        renamed,
        "the left pane's editor to hold the rewritten link while the right pane is active",
    )?;

    // -- Typed into there at the end of the note, right under the rewritten
    // line, it saves over the rewritten file with nothing kept and no word
    // of another program. A pane still holding the old line met a conflict
    // there, and its save was refused under "changed by another program".
    app.call("command", json!({"id": "editor:focus-left"}))?;
    app.wait_state("the left pane to be the active one", |state| {
        state["file"]["path"] == json!(ALPHA)
    })?;
    // The keyboard comes back from the rename's field a frame later.
    app.call("wait_idle", json!({"frames": 2, "timeout_ms": 30_000}))?;
    app.call("focus", json!({"set": "editor"}))?;
    let reply = app.call("keys", json!({"keys": [END_KEY]}))?;
    if reply["handled"] != json!([true]) {
        return Err(format!("nothing took {END_KEY}: {reply}"));
    }
    app.type_text("Y")?;
    let typed = "Alpha body\n\nLink to [[Delta]].\nY";
    app.wait_file(
        ALPHA,
        typed,
        "the autosave to write the typing under the rewritten link",
    )?;
    let state = app.wait_state("the note to count as saved, nothing kept", |state| {
        state["file"]["dirty"] == json!(false) && state["kept"] == json!([])
    })?;
    let notices = state["notices"].to_string();
    if notices.contains("another program") || notices.contains("modified externally") {
        return Err(format!(
            "Scoria's own link rewrite was taken for another program's: `notices` is {}",
            state["notices"]
        ));
    }

    // -- Another program appends a line while the right pane is active.
    app.call("command", json!({"id": "editor:focus-right"}))?;
    app.wait_state("the right pane to be the active one", |state| {
        state["file"]["path"] == json!("Delta.md")
    })?;
    let appended = "Alpha body\n\nLink to [[Delta]].\nY\nA line from another program\n";
    app.write(ALPHA, appended)?;
    app.wait_group_text(
        ALPHA,
        appended,
        "the left pane's editor to take another program's line while the right pane is active",
    )?;
    app.expect_file(
        ALPHA,
        appended,
        "nothing is written over the other program's line",
    )
}

// ---- a running app ----------------------------------------------------------------------------

/// One start of the app on a vault of its own. Dropping it stops the app if
/// it is still up and removes what was made.
struct App {
    child: Child,
    client: Client,
    /// Everything of this start: the vault, the socket, the configuration.
    home: PathBuf,
    vault: PathBuf,
    /// When this start as a whole has taken too long.
    deadline: Instant,
}

impl App {
    /// Starts the app on a new vault holding `files`, and waits for the
    /// vault to be loaded.
    fn start(run: &Run, name: &str, files: &[(&str, &str)]) -> Result<App, String> {
        // Short names: a Unix socket's path has to fit in about a hundred
        // bytes, and macOS's temporary folder is already half of that.
        let home = std::env::temp_dir().join(format!("scoria-smoke-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let (vault, socket) = (home.join("vault"), home.join("s.sock"));
        for (path, text) in files {
            let file = vault.join(path);
            let folder = file.parent().unwrap_or(&vault);
            std::fs::create_dir_all(folder)
                .and_then(|()| std::fs::write(&file, text))
                .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        }
        let mut child = Command::new(&run.binary)
            .arg(&vault)
            .arg("--control")
            .arg(&socket)
            // The list of vaults, the fold records and the copies written at
            // a quit go here, not into the configuration of whoever runs this.
            .env("SCORIA_CONFIG_DIR", home.join("config"))
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", run.binary.display()))?;
        let deadline = Instant::now() + run.timeout;
        let client = match connect(&mut child, &socket, deadline) {
            Ok(client) => client,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&home);
                return Err(e);
            }
        };
        let mut app = App {
            child,
            client,
            home,
            vault,
            deadline,
        };
        let loaded = app.call("wait_loaded", json!({"timeout_ms": 60_000}))?;
        if loaded["loaded"] != json!(true) {
            return Err(format!("the vault never finished loading: {loaded}"));
        }
        Ok(app)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("out of time before `{method}`"));
        }
        self.client
            .call_timeout(method, params, left.min(Duration::from_secs(90)))
            .map_err(|e| format!("`{method}`: {e}"))
    }

    /// Opens the file at `path` in the active tab and waits for it to be
    /// drawn, so that what follows meets the view and not its loading.
    fn open(&mut self, path: &str) -> Result<(), String> {
        let reply = self.call("open_path", json!({"path": path}))?;
        let idle = self.call("wait_idle", json!({"frames": 2, "timeout_ms": 30_000}))?;
        let state = self.call("state", json!({"rows": 5}))?;
        if state["file"]["path"] != json!(path) {
            return Err(format!(
                "{path} was to be the open file, `file.path` is {} (open_path answered {reply}, \
                 wait_idle {idle})",
                state["file"]["path"]
            ));
        }
        Ok(())
    }

    /// Types into the note that is open.
    fn type_text(&mut self, text: &str) -> Result<(), String> {
        let reply = self.call("type", json!({"text": text}))?;
        if reply["target"] != json!("editor") {
            let focus = self.call("focus", json!({}));
            return Err(format!(
                "{text:?} was to be typed into the editor, but went to {} (focus: {focus:?})",
                reply["target"]
            ));
        }
        Ok(())
    }

    /// Types into whatever has the keyboard: a modal's field.
    fn type_text_anywhere(&mut self, text: &str) -> Result<(), String> {
        self.call("type", json!({"text": text})).map(|_| ())
    }

    /// Waits for the editor of the group showing `path` (active or not) to
    /// hold `expected`, with nothing unsaved.
    fn wait_group_text(&mut self, path: &str, expected: &str, what: &str) -> Result<(), String> {
        let until = self.step_end();
        loop {
            let state = self.call("state", json!({"text": true}))?;
            let editor = state["groups"]["items"]
                .as_array()
                .and_then(|groups| groups.iter().find(|g| g["editor"]["path"] == json!(path)))
                .map(|g| g["editor"].clone())
                .unwrap_or(Value::Null);
            if editor["text"] == json!(expected) && editor["dirty"] == json!(false) {
                return Ok(());
            }
            if Instant::now() >= until {
                return Err(format!(
                    "expected {what}: after {} s the editor on {path} is {editor}, `notices` is {}",
                    STEP.as_secs(),
                    state["notices"]
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Presses the quit key. The app may be gone before it has answered, so
    /// only an answer that says the key was not taken is an error; whether
    /// it quit is for [`App::wait_exit`] to say.
    fn press_quit(&mut self) -> Result<(), String> {
        match self.call("keys", json!({"keys": [QUIT_KEY]})) {
            Ok(reply) if reply["handled"] != json!([true]) => {
                Err(format!("nothing took {QUIT_KEY}: {reply}"))
            }
            _ => Ok(()),
        }
    }

    /// The exit status once the app has gone, `None` while it runs.
    fn exited(&mut self) -> Result<Option<std::process::ExitStatus>, String> {
        self.child
            .try_wait()
            .map_err(|e| format!("cannot ask after the app: {e}"))
    }

    /// Waits for the app to exit, which has to be with success.
    fn wait_exit(&mut self) -> Result<(), String> {
        let until = self.step_end();
        loop {
            match self.exited()? {
                Some(status) if status.success() => return Ok(()),
                Some(status) => return Err(format!("the app quit, but exited with {status}")),
                None if Instant::now() >= until => {
                    return Err("the app was asked to quit, but is still running".into())
                }
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    /// When a wait that starts now gives up.
    fn step_end(&self) -> Instant {
        self.deadline.min(Instant::now() + STEP)
    }

    /// Asks `state` until `met` says yes. `what` is what was waited for,
    /// for the error.
    fn wait_state(&mut self, what: &str, met: impl Fn(&Value) -> bool) -> Result<Value, String> {
        let until = self.step_end();
        loop {
            let state = match self.call("state", json!({})) {
                Ok(state) => state,
                // An app that went away says more than a closed socket does.
                Err(e) => {
                    std::thread::sleep(Duration::from_millis(200));
                    return Err(match self.exited() {
                        Ok(Some(status)) => {
                            format!("expected {what}, but the app exited with {status} ({e})")
                        }
                        _ => format!("expected {what}, but {e}"),
                    });
                }
            };
            if met(&state) {
                return Ok(state);
            }
            if Instant::now() >= until {
                return Err(format!(
                    "expected {what}; after {} s `notices` is {}, `kept` is {}, `file` is {}",
                    STEP.as_secs(),
                    state["notices"],
                    state["kept"],
                    state["file"]
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Waits for a notice whose text has `part` in it.
    fn wait_notice(&mut self, part: &str, what: &str) -> Result<(), String> {
        let shown = |state: &Value| {
            let notices = state["notices"].as_array();
            notices.is_some_and(|all| {
                all.iter()
                    .any(|n| n.as_str().is_some_and(|text| text.contains(part)))
            })
        };
        self.wait_state(&format!("{what} (a notice with {part:?} in it)"), shown)
            .map(|_| ())
    }

    /// After the app has gone by way of `how`: the note at `path` holds
    /// `typed`, and `workspace.json` names the tab it was opened in. Both
    /// are looked at, so that a failure says whether the note, the layout
    /// or both went unwritten.
    fn expect_note_and_layout(&self, how: &str, path: &str, typed: &str) -> Result<(), String> {
        let mut lost = Vec::new();
        let note = self.read(path)?;
        if !note.contains(typed) {
            lost.push(format!(
                "{how} lost the typing: expected {path} to hold {typed:?}, its bytes are {note:?}"
            ));
        }
        match self.read(".obsidian/workspace.json") {
            Ok(layout) if layout.contains(&format!("\"{path}\"")) => {}
            Ok(layout) => lost.push(format!(
                "{how} did not write the layout: expected workspace.json to name the tab on \
                 \"{path}\" opened just before it, its bytes are {layout}"
            )),
            Err(e) => lost.push(format!(
                "{how} wrote no layout, which was to name the tab on \"{path}\": {e}"
            )),
        }
        if lost.is_empty() {
            Ok(())
        } else {
            Err(lost.join("; and "))
        }
    }

    /// The file at vault path `path`, read from the disk by this process.
    fn read(&self, path: &str) -> Result<String, String> {
        let bytes = std::fs::read(self.vault.join(path))
            .map_err(|e| format!("cannot read {path} in the vault: {e}"))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Writes the file at vault path `path` from this process: another
    /// program's write, as far as the app can tell.
    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        std::fs::write(self.vault.join(path), text)
            .map_err(|e| format!("cannot write {path} in the vault: {e}"))
    }

    /// Fails unless the file holds exactly `expected` now.
    fn expect_file(&self, path: &str, expected: &str, why: &str) -> Result<(), String> {
        let found = self.read(path)?;
        if found != expected {
            return Err(format!(
                "{why}: expected {path} to hold {expected:?}, its bytes are {found:?}"
            ));
        }
        Ok(())
    }

    /// Waits for the file to hold exactly `expected`.
    fn wait_file(&self, path: &str, expected: &str, what: &str) -> Result<(), String> {
        let until = self.step_end();
        loop {
            let found = self.read(path)?;
            if found == expected {
                return Ok(());
            }
            if Instant::now() >= until {
                return Err(format!(
                    "expected {what}: {path} was to hold {expected:?}, after {} s its bytes are \
                     {found:?}",
                    STEP.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// Connects once the app has bound its socket, noticing an app that exited
/// (crashed) on the way rather than waiting out the whole timeout for it.
fn connect(child: &mut Child, socket: &Path, deadline: Instant) -> Result<Client, String> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the app exited before its control socket came up: {status}"
            ));
        }
        match Client::connect(socket, Duration::from_millis(100)) {
            Ok(client) => return Ok(client),
            Err(e) if Instant::now() >= deadline => {
                return Err(format!(
                    "no control socket at {} in time: {e}",
                    socket.display()
                ))
            }
            Err(_) => {}
        }
    }
}

// ---- a folder that takes no new file ----------------------------------------------------------

/// A folder made read-only, and writable again when this is released or
/// dropped (or the vault could not be removed after a failure).
struct ReadOnly<'a> {
    folder: &'a Path,
    held: bool,
}

impl<'a> ReadOnly<'a> {
    fn new(folder: &'a Path) -> Self {
        set_read_only(folder, true);
        ReadOnly { folder, held: true }
    }

    /// Whether the folder now refuses a new file, tried rather than assumed:
    /// it does not for root on Unix, nor where the permissions could not be
    /// changed.
    fn enforced(&self) -> bool {
        let probe = self.folder.join("smoke-probe.tmp");
        match std::fs::write(&probe, b"") {
            Ok(()) => {
                let _ = std::fs::remove_file(&probe);
                false
            }
            Err(_) => true,
        }
    }

    fn release(&mut self) {
        if std::mem::take(&mut self.held) {
            set_read_only(self.folder, false);
        }
    }
}

impl Drop for ReadOnly<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

/// Unix: the folder's write bit, which is what creating a file in it asks.
#[cfg(unix)]
fn set_read_only(folder: &Path, on: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if on { 0o555 } else { 0o755 };
    let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode));
}

/// Windows: a folder's read-only attribute is only a hint to Explorer and
/// stops nothing, so the right to add a file or a folder is denied to
/// everyone (S-1-1-0) in the folder's access list instead, and that entry
/// taken out again. Files already in the folder stay writable, as on Unix.
#[cfg(windows)]
fn set_read_only(folder: &Path, on: bool) {
    let mut icacls = Command::new("icacls");
    icacls.arg(folder);
    if on {
        icacls.args(["/deny", "*S-1-1-0:(WD,AD)"]);
    } else {
        icacls.args(["/remove:d", "*S-1-1-0"]);
    }
    let _ = icacls.stdout(std::process::Stdio::null()).status();
}
