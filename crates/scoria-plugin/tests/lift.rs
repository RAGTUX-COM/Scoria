//! What the host allocates for a guest that hands it more than it holds:
//! `lift.wasm`, built from `lift/lift.wat` by `jig plugin-guest`, whose lists
//! point every entry at one string.

use scoria_plugin::menus::{FileTarget, Target};
use scoria_plugin::{Access, Enabled, Event, RunContext, Runtime};
use scoria_vault::Vault;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

const GUEST: &[u8] = include_bytes!("lift.wasm");
const ID: &str = "lift";
const MIB: usize = 1024 * 1024;

/// The system's allocator, counting what each thread holds and the most it
/// held. A guest's memory is mapped, not allocated, so it is not counted.
struct Counting;
thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}
fn count(bytes: isize) {
    let _ = HELD.try_with(|held| {
        held.set(held.get() + bytes);
        let _ = MOST.try_with(|most| most.set(most.get().max(held.get())));
    });
}
// SAFETY: every call is the system allocator's own, with its arguments.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(at, layout) }
    }
}
#[global_allocator]
static COUNTING: Counting = Counting;

/// What `call` came to, the most this thread held during it beyond what it
/// held before, and what it still holds after, in MiB.
fn measured<T>(call: impl FnOnce() -> T) -> (T, usize, usize) {
    let before = HELD.get();
    MOST.set(before);
    let value = call();
    let mib = |bytes: isize| (bytes.max(0) as usize).div_ceil(MIB);
    let (most, held) = (MOST.get() - before, HELD.get() - before);
    (value, mib(most), mib(held))
}

/// The guest installed in a vault with every grant, its `mode:0` made
/// `mode:<mode>`.
fn load(mode: u8) -> (tempfile::TempDir, Runtime, Vec<String>) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let plugin = dir.path().join(".obsidian/plugins").join(ID);
    std::fs::create_dir_all(&plugin).expect("the plugin folder");
    let manifest = r#"{"id":"lift","name":"Lift","scoria":{"apiVersion":1,"readVault":true,"writeVault":true,"pluginData":true,"events":["modify"]}}"#;
    std::fs::write(plugin.join("manifest.json"), manifest).expect("the manifest");
    let mut guest = GUEST.to_vec();
    let at = guest
        .windows(6)
        .position(|bytes| bytes == b"mode:0")
        .expect("the mode");
    guest[at + 5] = mode;
    std::fs::write(plugin.join("scoria.wasm"), guest).expect("the component");
    let vault = Vault::open(dir.path()).expect("a vault");
    let read = Enabled::read(&vault, &[ID.to_string()]);
    let (runtime, errors) = Runtime::load_by_hand(&leave(&vault), &vault, &read, |_| false, None);
    (dir, runtime, errors)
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

fn context(dir: &tempfile::TempDir) -> RunContext {
    let vault = Vault::open(dir.path()).expect("the vault");
    RunContext {
        access: Some(Arc::new(vault) as Arc<dyn Access>),
        ..RunContext::default()
    }
}

fn menu(path: &str) -> Target {
    Target::File(FileTarget {
        path: path.to_string(),
        folder: false,
    })
}

/// The error a crossing past the bound comes back as.
const TOO_MUCH: &str = "the plugin stopped: it handed over more than 32 MiB at once";
/// The most a refused crossing may have copied: the bound, and what the
/// call needs besides.
const BOUND: usize = 34;

/// More than the bound from a guest of 24 MiB is refused, in every list the
/// guest can hand over and in one call's arguments together, having copied
/// no more than the bound. wasmtime's own default lets each through.
#[test]
fn a_crossing_that_repeats_itself_is_stopped_at_the_memory_limit() {
    let stopped = |what: &str, error: &str, most: usize| {
        assert!(error.contains(TOO_MUCH), "{what}: {error}");
        assert!(most <= BOUND, "{what}: {most} MiB");
    };
    // `commands` and `code-blocks`: the plugin is not loaded.
    for mode in *b"12" {
        let ((_dir, runtime, errors), most, _) = measured(|| load(mode));
        assert_eq!(runtime.commands().count(), 0);
        stopped("loading", &errors[0], most);
    }
    let (dir, mut runtime, errors) = load(b'0');
    assert_eq!(errors, Vec::<String>::new());
    // The arguments of a host call.
    for command in ["lift:s-064", "lift:m-020"] {
        let context = context(&dir);
        let (result, most, _) = measured(|| runtime.run(command, context));
        stopped(command, &result.expect_err("stopped"), most);
    }
    // `menus.items`.
    let asking = context(&dir);
    let (rows, most, _) = measured(|| runtime.menu_items(&menu("b-64"), &asking));
    stopped("a menu", &rows.errors[0], most);
    // `settings.display`.
    runtime.run("lift:t-064", context(&dir)).expect("runs");
    let (tab, most, _) = measured(|| runtime.setting_tab(ID, None));
    let settings = tab.expect("a tab").settings;
    stopped("a tab", &settings.expect_err("stopped"), most);
    // Each was a trap like any other: the plugin was started again.
    assert!(runtime.run("lift:t-008", context(&dir)).is_ok());
}

/// Under the bound the host's own limits answer as before, and the guest is
/// told or its row named rather than the plugin stopped.
#[test]
fn what_is_under_the_bound_is_refused_by_its_own_limit() {
    let (dir, mut runtime, _) = load(b'0');
    // Refused to the guest, which goes on and returns `ok`.
    for command in ["lift:s-008", "lift:d-020", "lift:n-020"] {
        let outcome = runtime.run(command, context(&dir)).expect("runs");
        assert!(outcome.suggest.is_none() && outcome.notices.is_empty());
        assert!(outcome.written.is_empty() && outcome.errors.is_empty());
    }
    let rows = runtime.menu_items(&menu("b-8"), &context(&dir));
    let error = &rows.errors[0];
    assert!(error.contains("a title is one line"), "{error}");
    runtime.run("lift:t-008", context(&dir)).expect("runs");
    let tab = runtime.setting_tab(ID, None).expect("a tab");
    let error = tab.settings.expect_err("refused");
    assert!(error.contains("too long"), "{error}");
}

/// Past the bound three times in a row, a menu's rows and an event handler
/// are given up on as after any trap.
#[test]
fn handing_over_too_much_is_a_strike() {
    let (dir, mut runtime, _) = load(b'0');
    for round in 1..=3 {
        let rows = runtime.menu_items(&menu("b-64"), &context(&dir));
        assert!(rows.errors[0].contains(TOO_MUCH), "{:?}", rows.errors);
        assert_eq!(rows.errors[0].contains("no more menu rows"), round == 3);
        runtime.queue_events([Event::Modify("s-64".into())]);
        let delivery = runtime.deliver_events(ID, context(&dir)).expect("called");
        let error = delivery.result.expect_err("stopped");
        assert!(error.contains(TOO_MUCH), "{error}");
        assert_eq!(error.contains("no more events"), round == 3);
    }
    assert!(!runtime.wants_menus() && !runtime.wants_events());
}

/// The message of an error is a string of any length: it is cut to a
/// notice's, and what a failed code block leaves in the cache is that.
#[test]
fn a_long_error_message_is_cut_and_not_kept() {
    let (dir, mut runtime, _) = load(b'0');
    let short = |error: String| assert!(error.len() < 4200, "{} bytes", error.len());
    let result = runtime.run("lift:e-020", context(&dir));
    short(result.expect_err("an error"));
    runtime.queue_events([Event::Modify("e-20".into())]);
    let delivery = runtime.deliver_events(ID, context(&dir)).expect("called");
    short(delivery.result.expect_err("an error"));
    let (_, _, held) = measured(|| {
        for note in 0..10 {
            let block = runtime.process("row", "e-20", &format!("{note}.md"));
            short(block.expect("claimed").expect_err("an error"));
        }
    });
    assert!(held <= 1, "{held} MiB");
}

/// The files `w-N` changes, `x`, `xx` and so on.
const FILES: usize = 40;

/// What a call changes comes to a total at most. A call past it changes
/// nothing, one that ignored the refusal and answered `ok` included, and
/// the plugin goes on.
#[test]
fn a_call_that_changes_too_much_in_all_changes_nothing() {
    let (dir, mut runtime, _) = load(b'0');
    let file = |n: usize| dir.path().join("x".repeat(n));
    for n in 1..=FILES {
        std::fs::write(file(n), "old\n").expect("a file");
    }
    let changed = || {
        (1..=FILES)
            .filter(|n| std::fs::read(file(*n)).expect("a file") != b"old\n")
            .count()
    };
    let (result, most, held) = measured(|| runtime.run("lift:w-040", context(&dir)));
    assert_eq!(changed(), 0);
    let error = result.expect_err("refused");
    assert!(error.contains("at most 64 MiB"), "{error}");
    assert!(most <= 70 && held <= 1, "{most} MiB, {held} MiB kept");
    // The same in an event handler.
    runtime.queue_events([Event::Modify("w-40".into())]);
    let delivery = runtime.deliver_events(ID, context(&dir)).expect("called");
    let error = delivery.result.expect_err("refused");
    assert!(error.contains("at most 64 MiB"), "{error}");
    assert_eq!(changed(), 0);
    // Under the total every change is made.
    let outcome = runtime.run("lift:w-010", context(&dir)).expect("runs");
    assert_eq!((outcome.written.len(), changed()), (10, 10));
}

/// The code blocks kept come to a number of bytes at most. A page of more
/// is answered in full each time it is built, and leaves no more behind.
#[test]
fn the_code_blocks_kept_are_bounded_in_bytes() {
    let (_dir, mut runtime, _) = load(b'0');
    let (_, _, held) = measured(|| {
        for _ in 0..2 {
            for note in 0..40 {
                let block = runtime.process("row", "o-2", &format!("{note}.md"));
                let markdown = block.expect("claimed").expect("answers");
                assert_eq!(markdown.len(), 2 * MIB);
            }
        }
    });
    assert!(held <= 33, "{held} MiB");
}
