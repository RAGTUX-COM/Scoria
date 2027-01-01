//! `workspace.json` written off the main thread, one write at a time and
//! in the order the layouts were described.
//!
//! The main thread describes the layout (it has to ask the views) and hands
//! it over ([`LayoutDisk::queue`]); a thread of gpui's background executor
//! writes it ([`LayoutDisk::write_queued`]): the file read and compared,
//! an unparseable one set aside, the temporary file written and synced, the
//! rename ([`scoria_vault::Vault::write_workspace_json`]). Measured with 50
//! tabs over four groups (a 26 kB file, release build, 2026-12-26), that
//! write held the main thread 17 ms (median; 8 to 32) on ext4 on NVMe and
//! 270 ms on a FUSE mount that answers each write call 20 ms late,
//! against about 1 ms to describe the layout.
//!
//! Every write of one file holds that file's lock for the whole of it, for
//! the life of the process ([`file_turn`]: a vault left and opened again,
//! or the app reloaded, writes under the same lock), and every layout has a
//! number from one counter for the whole process. So two writes never
//! overlap, and a layout is never written after a newer one was: a write
//! that finds a newer number in the file's turn writes nothing. A layout
//! handed over while another is being written waits, and is replaced by a
//! newer one handed over before its turn. A write the main thread must see
//! done before it goes on, a quit's or a termination's
//! ([`LayoutDisk::write_now`]), waits for the one under way, drops whatever
//! is waiting (older than its own), and is the last word. The main thread
//! waits for it [`LAYOUT_WAIT`] at most, the write under way included, so
//! that a disk that never answers (a mount gone away) cannot hold a
//! termination without end.
//!
//! Layouts are compared as the config writer compares them
//! ([`same_layout`], which is [`scoria_vault::layouts_equal`]), so the
//! window and the file agree on what a change is: the key order of
//! `left-ribbon.hiddenItems` counts (moving a ribbon button only reorders
//! it, and the file must get that), and the order of any other map does
//! not (Obsidian orders some keys otherwise than Scoria describes them, and
//! that difference is no change of anybody's).

use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// How long the main thread waits for a write it must see done: as long as
/// `main.rs` waits for a write after a termination signal before it ends
/// the process (`WRITE_PATIENCE`), which it no longer does once the main
/// thread has taken the signal.
pub(super) const LAYOUT_WAIT: Duration = Duration::from_secs(60);

/// What [`LayoutDisk::write_now`] answers when the write did not finish in
/// time.
pub(super) const LAYOUT_BUSY: &str =
    "the disk did not answer within 60 seconds, so the app went on without waiting; \
     if it answers while Scoria still runs, this layout is written then, unless a newer one was";

/// What it answers when the thread making the write ended without an answer.
const LAYOUT_LOST: &str = "the write ended without an answer";

/// Numbers every layout handed to a write, in every window and vault, from 1.
static NUMBERS: AtomicU64 = AtomicU64::new(0);

fn next_number() -> u64 {
    NUMBERS.fetch_add(1, Ordering::SeqCst) + 1
}

/// One file's turn: held for the whole of every write of it, with the
/// number of the last layout written to it.
type Turn = Arc<Mutex<u64>>;

/// The turn of the file at `path`, the same for the life of the process.
fn file_turn(path: &Path) -> Turn {
    static TURNS: LazyLock<Mutex<HashMap<PathBuf, Turn>>> = LazyLock::new(Default::default);
    TURNS.lock().entry(path.to_path_buf()).or_default().clone()
}

/// Whether `a` and `b` are the same layout, as the file is to hold it:
/// [`scoria_vault::layouts_equal`], the comparison the write itself makes,
/// so a layout the window takes for a change is one the file takes too.
pub(super) fn same_layout(a: &Value, b: &Value) -> bool {
    scoria_vault::layouts_equal(a, b)
}

/// The writes of one window's `workspace.json`, for as long as one vault
/// is open in it. Cloned, it is the same.
#[derive(Clone)]
pub(super) struct LayoutDisk(Arc<Shared>);

struct Shared {
    turn: Turn,
    /// The newest layout handed over that no write has taken yet.
    queued: Mutex<Option<(u64, Value)>>,
    /// The last layout a write of this `LayoutDisk` put in the file.
    written: Mutex<Option<Value>>,
}

/// A write's answer: the name an unparseable file was set aside under, or
/// why the file was not written.
pub(super) type LayoutResult = Result<Option<String>, String>;

/// One write made off the main thread.
pub(super) struct Written {
    pub number: u64,
    pub layout: Value,
    pub result: LayoutResult,
}

/// [`LayoutDisk::write_now`]'s answer: the layout's number, and `None` when
/// the file held it already and nothing was written.
#[derive(Debug, PartialEq)]
pub(super) struct Now {
    pub number: u64,
    pub result: Option<LayoutResult>,
}

/// `write` of `layout`, a panic inside it made an error like any other:
/// the answer still comes, and the lock is given back.
fn guarded(write: impl FnOnce(&Value) -> LayoutResult, layout: &Value) -> LayoutResult {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write(layout))).unwrap_or_else(
        |panic| {
            let what = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            Err(format!("the write failed inside Scoria: {what}"))
        },
    )
}

impl LayoutDisk {
    /// The writes of the file at `path` (a vault's `workspace.json`).
    pub fn for_file(path: &Path) -> LayoutDisk {
        LayoutDisk(Arc::new(Shared {
            turn: file_turn(path),
            queued: Mutex::new(None),
            written: Mutex::new(None),
        }))
    }

    /// Hands `layout` over to be written, in place of any older one still
    /// waiting: its number.
    pub fn queue(&self, layout: Value) -> u64 {
        let number = next_number();
        *self.0.queued.lock() = Some((number, layout));
        number
    }

    /// Whether a layout waits to be written.
    pub fn has_queued(&self) -> bool {
        self.0.queued.lock().is_some()
    }

    pub fn same(&self, other: &LayoutDisk) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Off the main thread: once no other write of the file is under way,
    /// writes the newest layout handed over with `write`. `None` when there
    /// was none left to write (a newer write took it, or the main thread's
    /// own), or when a newer layout is in the file already.
    pub fn write_queued(&self, write: impl FnOnce(&Value) -> LayoutResult) -> Option<Written> {
        let mut last = self.0.turn.lock();
        let (number, layout) = self.0.queued.lock().take()?;
        if number <= *last {
            return None;
        }
        let result = guarded(write, &layout);
        if result.is_ok() {
            *last = number;
            *self.0.written.lock() = Some(layout.clone());
        }
        Some(Written {
            number,
            layout,
            result,
        })
    }

    /// For the main thread, which waits for it: `layout` written with
    /// `write` unless the file holds it already, after the write under way
    /// (if any) and in place of anything still waiting. `known` is the
    /// layout the window knows the file to hold, when no write of this
    /// `LayoutDisk` has landed yet.
    ///
    /// The write is made by a thread of its own, which the caller waits for
    /// `wait` at most, the write under way included: past that the answer
    /// is [`LAYOUT_BUSY`] and the caller goes on. The thread keeps its turn
    /// on the file, and writes its layout when the disk answers unless a
    /// newer one is in the file by then, so it can never land over a newer
    /// one, from this `LayoutDisk` or a later one on the same file.
    pub fn write_now(
        &self,
        layout: &Value,
        known: Option<&Value>,
        wait: Duration,
        write: impl FnOnce(&Value) -> LayoutResult + Send + 'static,
    ) -> Result<Now, String> {
        let number = next_number();
        let shared = self.0.clone();
        let (layout, known) = (layout.clone(), known.cloned());
        self.wait_for(wait, move || Now {
            number,
            result: shared.write_numbered(number, layout, known, write),
        })
    }

    /// For the main thread, before this `LayoutDisk` is dropped: the write
    /// under way and the layout still waiting are written, and waited for
    /// `wait` at most, as [`Self::write_now`] is.
    pub fn settle(
        &self,
        wait: Duration,
        write: impl FnOnce(&Value) -> LayoutResult + Send + 'static,
    ) -> Result<Option<Written>, String> {
        let disk = self.clone();
        self.wait_for(wait, move || disk.write_queued(write))
    }

    /// `work` on a thread of its own, its answer waited for `wait` at most.
    fn wait_for<T: Send + 'static>(
        &self,
        wait: Duration,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("workspace.json".into())
            .spawn(move || {
                answer.send(work()).ok();
            })
            .map_err(|err| err.to_string())?;
        answered.recv_timeout(wait).map_err(|err| match err {
            std::sync::mpsc::RecvTimeoutError::Timeout => LAYOUT_BUSY.to_string(),
            std::sync::mpsc::RecvTimeoutError::Disconnected => LAYOUT_LOST.to_string(),
        })
    }
}

impl Shared {
    /// [`LayoutDisk::write_now`]'s write, numbered `number` when it was
    /// asked for.
    fn write_numbered(
        &self,
        number: u64,
        layout: Value,
        known: Option<Value>,
        write: impl FnOnce(&Value) -> LayoutResult,
    ) -> Option<LayoutResult> {
        let mut last = self.turn.lock();
        {
            // Older than this one: it is what goes to the file now. One
            // handed over later (the caller went on without this write) is
            // left to be written after it.
            let mut queued = self.queued.lock();
            if queued.as_ref().is_some_and(|(n, _)| *n < number) {
                *queued = None;
            }
        }
        // A newer layout is in the file: this one was given up on, and the
        // app went on and wrote another.
        if number <= *last {
            return None;
        }
        let holds = self.written.lock().clone().or(known);
        if holds.is_some_and(|holds| same_layout(&holds, &layout)) {
            return None;
        }
        let result = guarded(write, &layout);
        if result.is_ok() {
            *last = number;
            *self.written.lock() = Some(layout);
        }
        Some(result)
    }
}

/// What a window knows of its `workspace.json`, to decide whether a layout
/// it describes is to be written, and what a write's answer changes. No
/// gpui in it, so the decisions are tested here.
#[derive(Default)]
pub(super) struct LayoutBook {
    /// The layout the window was given, read from the file (or a saved
    /// workspace's, or the one a reload kept).
    read: Option<Value>,
    /// The layout as described here that the file holds.
    holds: Option<Value>,
    /// The number of the last layout an answer or the main thread's own
    /// write put in the file: an answer for an older one changes nothing.
    holds_number: u64,
    /// The newest layout handed to a write off the main thread, until its
    /// answer is back.
    sent: Option<(u64, Value)>,
}

impl LayoutBook {
    /// The window was given `read`: a vault's layout restored, a saved
    /// workspace loaded. An answer still to come for a layout handed over
    /// before is no longer the newest.
    pub fn loaded(&mut self, read: Option<Value>) {
        self.read = read;
        self.holds = None;
        self.sent = None;
    }

    /// Whether the window has yet to describe a layout the file holds.
    pub fn needs_baseline(&self) -> bool {
        self.holds.is_none()
    }

    /// Whether the file holds `fresh`, as far as the window knows (a write
    /// under way not counted). Until the window has described a layout the
    /// file holds, `fresh` is compared with the layout it was given without
    /// regard to key order, and when equal is taken as what the file holds.
    pub fn file_holds(&mut self, fresh: &Value) -> bool {
        match &self.holds {
            Some(holds) => same_layout(holds, fresh),
            None if self
                .read
                .as_ref()
                .is_some_and(|read| same_layout(read, fresh)) =>
            {
                self.holds = Some(fresh.clone());
                true
            }
            None => false,
        }
    }

    /// Whether `fresh` is to be handed to a write: it is neither what the
    /// file holds nor what a write under way is writing.
    pub fn wants_write(&mut self, fresh: &Value) -> bool {
        if let Some((_, sent)) = &self.sent {
            if same_layout(sent, fresh) {
                return false;
            }
        }
        !self.file_holds(fresh)
    }

    /// `layout` was handed over as `number`.
    pub fn handed(&mut self, number: u64, layout: Value) {
        self.sent = Some((number, layout));
    }

    /// A write off the main thread answered for layout `number`, `ok` when
    /// it is in the file. True when that was the newest layout handed over,
    /// whose answer is the one to say and to take as the window's layout.
    /// Only a layout newer than the one the file was last known to hold
    /// changes what it holds: an older one's answer that comes late is past.
    pub fn answered(&mut self, number: u64, layout: Value, ok: bool) -> bool {
        let newest = self.sent.as_ref().is_some_and(|(n, _)| *n == number);
        if newest {
            self.sent = None;
        }
        if ok {
            self.landed(number, layout);
        }
        newest
    }

    /// The main thread's own write of `layout` as `number` is done: written,
    /// or found in the file already.
    pub fn written_now(&mut self, number: u64, layout: Value) {
        self.sent = None;
        self.landed(number, layout);
    }

    fn landed(&mut self, number: u64, layout: Value) {
        if number > self.holds_number {
            self.holds_number = number;
            self.holds = Some(layout);
        }
    }

    /// The main thread's own write failed or was given up on: a write off
    /// the main thread is not waited for any more.
    pub fn not_written_now(&mut self) {
        self.sent = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::mpsc;

    type Log = Arc<Mutex<Vec<Value>>>;

    /// A `LayoutDisk` on a file of its own, for one test.
    fn disk() -> (tempfile::TempDir, LayoutDisk) {
        let dir = tempfile::tempdir().unwrap();
        let disk = LayoutDisk::for_file(&dir.path().join("workspace.json"));
        (dir, disk)
    }

    /// A write that records what it was given.
    fn record(log: &Log) -> impl Fn(&Value) -> LayoutResult + Send + Sync + Clone + 'static {
        let log = log.clone();
        move |layout| {
            log.lock().push(layout.clone());
            Ok(None)
        }
    }

    fn result(now: Result<Now, String>) -> Result<Option<LayoutResult>, String> {
        now.map(|now| now.result)
    }

    /// A write of `layout`'s turn started off the main thread and held inside
    /// the write until the answer is sent on the returned channel.
    fn held_write(
        disk: &LayoutDisk,
        write: impl Fn(&Value) -> LayoutResult + Send + 'static,
    ) -> (std::thread::JoinHandle<Option<Written>>, mpsc::Sender<()>) {
        let (started_tx, started) = mpsc::channel();
        let (go, go_rx) = mpsc::channel::<()>();
        let disk = disk.clone();
        let thread = std::thread::spawn(move || {
            disk.write_queued(|layout| {
                started_tx.send(()).unwrap();
                go_rx.recv().ok();
                write(layout)
            })
        });
        started.recv().unwrap();
        (thread, go)
    }

    #[test]
    fn a_slow_older_write_never_lands_after_a_newer_one() {
        let (_dir, disk) = disk();
        let log = Log::default();
        let one = disk.queue(json!({"n": 1}));
        let (slow, go) = held_write(&disk, record(&log));
        // Three more are handed over while it is under way, and a second
        // writer is already waiting for its turn.
        disk.queue(json!({"n": 2}));
        let waiting = {
            let (disk, record) = (disk.clone(), record(&log));
            std::thread::spawn(move || disk.write_queued(record))
        };
        disk.queue(json!({"n": 3}));
        let four = disk.queue(json!({"n": 4}));
        go.send(()).unwrap();
        let first = slow.join().unwrap().unwrap();
        assert_eq!((first.number, first.layout), (one, json!({"n": 1})));
        let second = waiting.join().unwrap().unwrap();
        // Coalesced to the newest: 2 and 3 are never written.
        assert_eq!((second.number, second.layout), (four, json!({"n": 4})));
        assert_eq!(*log.lock(), [json!({"n": 1}), json!({"n": 4})]);
        // Nothing is left to write.
        assert!(!disk.has_queued());
        assert!(disk.write_queued(|_| panic!("nothing to write")).is_none());
    }

    #[test]
    fn a_quit_during_a_write_waits_for_it_and_has_the_last_word() {
        let (_dir, disk) = disk();
        let log = Log::default();
        disk.queue(json!({"n": 1}));
        let (slow, go) = held_write(&disk, record(&log));
        // Handed over, its write not yet begun, when the quit comes.
        disk.queue(json!({"n": 2}));
        let quit = {
            let (disk, record) = (disk.clone(), record(&log));
            std::thread::spawn(move || {
                result(disk.write_now(&json!({"n": 3}), None, LAYOUT_WAIT, record))
            })
        };
        // The quit does not write while the other write is under way.
        std::thread::sleep(Duration::from_millis(50));
        assert!(!quit.is_finished());
        assert!(log.lock().is_empty());
        go.send(()).unwrap();
        slow.join().unwrap().unwrap();
        assert_eq!(quit.join().unwrap(), Ok(Some(Ok(None))));
        // The layout the quit wrote is the file's last; the one waiting
        // was older and is never written, not even by a writer that comes
        // after the quit.
        assert!(disk.write_queued(|_| panic!("dropped")).is_none());
        assert_eq!(*log.lock(), [json!({"n": 1}), json!({"n": 3})]);
    }

    #[test]
    fn a_quit_writes_nothing_the_file_holds_already() {
        let (_dir, disk) = disk();
        let never = |_: &Value| -> LayoutResult { panic!("nothing changed") };
        // As the window knows the file, and never written since.
        let read = json!({"n": 1});
        assert_eq!(
            result(disk.write_now(&read, Some(&read), LAYOUT_WAIT, never)),
            Ok(None)
        );
        // Written off the main thread since: that is what the file holds,
        // whatever the window last knew.
        disk.queue(json!({"n": 2}));
        disk.write_queued(|_| Ok(None)).unwrap();
        assert_eq!(
            result(disk.write_now(&json!({"n": 2}), Some(&read), LAYOUT_WAIT, never)),
            Ok(None)
        );
        // A write that failed put nothing in the file: the quit writes.
        disk.queue(json!({"n": 3}));
        let failed = disk.write_queued(|_| Err("read-only".into())).unwrap();
        assert_eq!(failed.result, Err("read-only".to_string()));
        let log = Log::default();
        let answer = disk.write_now(&json!({"n": 3}), Some(&read), LAYOUT_WAIT, record(&log));
        assert_eq!(result(answer), Ok(Some(Ok(None))));
        assert_eq!(*log.lock(), [json!({"n": 3})]);
    }

    #[test]
    fn a_reorder_only_layout_is_written() {
        // A ribbon button moved: only the order of `hiddenItems` changes.
        let (_dir, disk) = disk();
        let log = Log::default();
        let a: Value =
            serde_json::from_str(r#"{"left-ribbon":{"hiddenItems":{"a":false,"b":false}}}"#)
                .unwrap();
        let b: Value =
            serde_json::from_str(r#"{"left-ribbon":{"hiddenItems":{"b":false,"a":false}}}"#)
                .unwrap();
        assert_eq!(a, b, "serde_json's own equality passes over the order");
        assert!(!same_layout(&a, &b));
        assert_eq!(
            result(disk.write_now(&a, None, LAYOUT_WAIT, record(&log))),
            Ok(Some(Ok(None)))
        );
        assert_eq!(
            result(disk.write_now(&b, None, LAYOUT_WAIT, record(&log))),
            Ok(Some(Ok(None))),
            "a ribbon drag (key order only) must reach the file"
        );
        // And off the main thread, from the window's own bookkeeping.
        let mut book = LayoutBook::default();
        book.written_now(1, a.clone());
        assert!(!book.wants_write(&a));
        assert!(book.wants_write(&b));
        assert_eq!(*log.lock(), [a, b]);
    }

    #[test]
    fn a_layout_as_read_is_compared_without_regard_to_order_once() {
        // Obsidian wrote the top-level keys in another order than Scoria
        // describes them: no change of anybody's, nothing to write.
        let read: Value = serde_json::from_str(r#"{"main":{"x":1},"left":{"y":2}}"#).unwrap();
        let described: Value = serde_json::from_str(r#"{"left":{"y":2},"main":{"x":1}}"#).unwrap();
        let mut book = LayoutBook::default();
        book.loaded(Some(read));
        assert!(book.needs_baseline());
        assert!(!book.wants_write(&described));
        assert!(!book.needs_baseline());
        // From then on the description is the baseline. The order of a map
        // that is not data is still no change; the ribbon's is.
        let reordered: Value = serde_json::from_str(r#"{"main":{"x":1},"left":{"y":2}}"#).unwrap();
        assert!(!book.wants_write(&reordered));
        assert!(!book.wants_write(&described));
        let ribbon = |order: &str| -> Value {
            serde_json::from_str(&format!(
                r#"{{"left":{{"y":2}},"main":{{"x":1}},"left-ribbon":{{"hiddenItems":{order}}}}}"#
            ))
            .unwrap()
        };
        let mut book = LayoutBook::default();
        book.loaded(Some(ribbon(r#"{"a":false,"b":false}"#)));
        assert!(!book.wants_write(&ribbon(r#"{"a":false,"b":false}"#)));
        assert!(book.wants_write(&ribbon(r#"{"b":false,"a":false}"#)));
    }

    #[test]
    fn a_late_answer_never_moves_the_baseline_back() {
        let one = json!({"n": 1});
        let two = json!({"n": 2});
        let mut book = LayoutBook::default();
        book.loaded(None);
        assert!(book.wants_write(&one));
        book.handed(10, one.clone());
        // Unchanged while it is under way: not handed over twice.
        assert!(!book.wants_write(&one));
        // A newer change, handed over before the first answer is back.
        book.handed(11, two.clone());
        // The older answer comes: not the newest, and the file does hold it
        // now; the newer one is still under way.
        assert!(!book.answered(10, one.clone(), true));
        assert!(!book.wants_write(&two));
        // The newer one fails: the window is told, and writes it again.
        assert!(book.answered(11, two.clone(), false));
        assert!(book.wants_write(&two));
        // The user went back to the first layout, which the file holds.
        assert!(!book.wants_write(&one));
        // The quit writes 2 as 12; an answer for 10 that comes after it
        // (a write the quit waited for, answered late) changes nothing.
        book.written_now(12, two.clone());
        assert!(!book.answered(10, one.clone(), true));
        assert!(!book.wants_write(&two));
        assert!(book.wants_write(&one));
    }

    #[test]
    fn a_saved_workspace_loaded_is_not_undone_by_a_late_answer() {
        let mut book = LayoutBook::default();
        book.loaded(Some(json!({"n": 0})));
        book.handed(20, json!({"n": 1}));
        // A saved workspace is loaded while 1 is being written.
        book.loaded(Some(json!({"n": 5})));
        // 1's answer, failed, is no longer the newest: the window keeps 5
        // and says nothing of 1, and 5 as loaded is what it compares with.
        assert!(!book.answered(20, json!({"n": 1}), false));
        assert!(!book.wants_write(&json!({"n": 5})));

        // The same, 1 written: the file holds 1, so 5 is written next.
        let mut book = LayoutBook::default();
        book.loaded(Some(json!({"n": 0})));
        book.handed(30, json!({"n": 1}));
        book.loaded(Some(json!({"n": 5})));
        assert!(!book.answered(30, json!({"n": 1}), true));
        assert!(book.wants_write(&json!({"n": 5})));
        assert!(!book.wants_write(&json!({"n": 1})));
    }

    #[test]
    fn a_given_up_write_lands_after_no_newer_one_of_the_next_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        let file = Log::default();
        let old = LayoutDisk::for_file(&path);
        let (go, wait) = mpsc::channel::<()>();
        let (inside_tx, inside) = mpsc::channel::<()>();
        let f = file.clone();
        let answer = old.write_now(
            &json!({"n": 1}),
            None,
            Duration::from_millis(50),
            move |l| {
                inside_tx.send(()).unwrap();
                wait.recv().ok();
                f.lock().push(l.clone());
                Ok(None)
            },
        );
        assert_eq!(answer, Err(LAYOUT_BUSY.to_string()));
        inside.recv().unwrap();
        // The vault opened again, or the app reloaded: a new LayoutDisk on
        // the same file. Its write waits for the one under way, then lands.
        let new = LayoutDisk::for_file(&path);
        new.queue(json!({"n": 2}));
        let writer = {
            let (new, record) = (new.clone(), record(&file));
            std::thread::spawn(move || new.write_queued(record))
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!writer.is_finished());
        go.send(()).unwrap();
        writer.join().unwrap().unwrap();
        assert_eq!(*file.lock(), [json!({"n": 1}), json!({"n": 2})]);
    }

    #[test]
    fn a_given_up_write_finds_a_newer_one_in_the_file_and_writes_nothing() {
        // Deterministic: the number a given-up quit took (2), its turn
        // coming after a newer layout's write (3) landed.
        let (dir, disk) = disk();
        let log = Log::default();
        let two = next_number();
        disk.queue(json!({"n": 3}));
        disk.write_queued(record(&log)).unwrap();
        let late = disk
            .0
            .write_numbered(two, json!({"n": 2}), None, |_| panic!("written over 3"));
        assert_eq!(late, None);
        assert_eq!(*log.lock(), [json!({"n": 3})]);
        // So for another LayoutDisk on the file, numbered before.
        let other = LayoutDisk::for_file(&dir.path().join("workspace.json"));
        let earlier = next_number();
        disk.queue(json!({"n": 4}));
        disk.write_queued(record(&log)).unwrap();
        assert_eq!(
            other
                .0
                .write_numbered(earlier, json!({"n": 0}), None, |_| panic!("over 4")),
            None
        );
    }

    #[test]
    fn a_quit_gives_up_on_a_disk_that_does_not_answer() {
        let (_dir, disk) = disk();
        let log = Log::default();
        let soon = Duration::from_millis(50);
        // A write under way that does not come back.
        disk.queue(json!({"n": 1}));
        let (hung, go) = held_write(&disk, record(&log));
        let answer = disk.write_now(&json!({"n": 2}), None, soon, record(&log));
        assert_eq!(answer, Err(LAYOUT_BUSY.to_string()));
        // The quit's own write, which does not come back either.
        go.send(()).unwrap();
        hung.join().unwrap().unwrap();
        let (stuck, stuck_rx) = mpsc::channel::<()>();
        let (inside_tx, inside) = mpsc::channel::<()>();
        let quit_log = log.clone();
        let answer = disk.write_now(&json!({"n": 3}), None, soon, move |layout| {
            inside_tx.send(()).unwrap();
            stuck_rx.recv().ok();
            quit_log.lock().push(layout.clone());
            Ok(None)
        });
        assert_eq!(answer, Err(LAYOUT_BUSY.to_string()));
        inside.recv().unwrap();
        // The app went on and handed over a newer layout: when the disk
        // answers, the stuck write lands first and the newer one after it.
        disk.queue(json!({"n": 4}));
        stuck.send(()).unwrap();
        let later = disk.write_queued(record(&log)).unwrap();
        assert_eq!(later.layout, json!({"n": 4}));
        // The first write given up on (2) went in before 3 when it had its
        // turn first, and not at all after it: 3 was newer.
        let written = log.lock().clone();
        let tail = [json!({"n": 3}), json!({"n": 4})];
        assert!(
            written == [json!({"n": 1}), tail[0].clone(), tail[1].clone()]
                || written
                    == [
                        json!({"n": 1}),
                        json!({"n": 2}),
                        tail[0].clone(),
                        tail[1].clone()
                    ],
            "{written:?}"
        );
    }

    #[test]
    fn a_panic_in_a_write_is_an_answer_and_gives_the_turn_back() {
        let (_dir, disk) = disk();
        disk.queue(json!({"n": 1}));
        let written = disk.write_queued(|_| panic!("boom")).unwrap();
        assert_eq!(
            written.result,
            Err("the write failed inside Scoria: boom".to_string())
        );
        let answer = disk.write_now(&json!({"n": 2}), None, LAYOUT_WAIT, |_| {
            panic!("{}", String::from("bang"))
        });
        assert_eq!(
            result(answer),
            Ok(Some(
                Err("the write failed inside Scoria: bang".to_string())
            ))
        );
        // The turn was given back both times.
        let log = Log::default();
        disk.queue(json!({"n": 3}));
        assert!(disk.write_queued(record(&log)).unwrap().result.is_ok());
        // A thread that ends without an answer is told apart from a disk
        // that does not answer.
        let lost = disk.wait_for::<()>(LAYOUT_WAIT, || std::panic::resume_unwind(Box::new("gone")));
        assert_eq!(lost, Err(LAYOUT_LOST.to_string()));
    }

    #[test]
    fn settling_writes_what_waits_after_the_write_under_way() {
        let (_dir, disk) = disk();
        let log = Log::default();
        disk.queue(json!({"n": 1}));
        let (slow, go) = held_write(&disk, record(&log));
        disk.queue(json!({"n": 2}));
        let settle = {
            let (disk, record) = (disk.clone(), record(&log));
            std::thread::spawn(move || disk.settle(LAYOUT_WAIT, record))
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!settle.is_finished());
        go.send(()).unwrap();
        slow.join().unwrap().unwrap();
        let settled = settle.join().unwrap().unwrap().unwrap();
        assert_eq!(settled.layout, json!({"n": 2}));
        assert_eq!(*log.lock(), [json!({"n": 1}), json!({"n": 2})]);
        // Nothing waiting: nothing written, at once.
        assert!(disk
            .settle(LAYOUT_WAIT, |_| panic!("nothing"))
            .unwrap()
            .is_none());
    }

    /// The real write, from many threads at once, on a vault folder.
    #[test]
    fn the_vaults_layout_write_from_many_threads_leaves_the_newest_whole() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".obsidian");
        std::fs::create_dir_all(&config).unwrap();
        // A file that does not parse is set aside once, by the first write.
        std::fs::write(config.join("workspace.json"), "{cut").unwrap();
        let vault = Arc::new(scoria_vault::Vault::open(dir.path()).unwrap());
        let disk = LayoutDisk::for_file(&config.join("workspace.json"));
        let write = {
            let vault = vault.clone();
            move |layout: &Value| {
                vault
                    .write_workspace_json(layout)
                    .map_err(|e| e.to_string())
            }
        };
        let layout = |n: usize| json!({"main": {"n": n, "pad": "x".repeat(50_000)}});
        let writers: Vec<_> = (1..=20)
            .map(|n| {
                disk.queue(layout(n));
                let (disk, write) = (disk.clone(), write.clone());
                std::thread::spawn(move || disk.write_queued(write))
            })
            .collect();
        let quit = disk
            .write_now(&layout(21), None, LAYOUT_WAIT, write)
            .unwrap();
        let asides: Vec<String> = writers
            .into_iter()
            .filter_map(|w| w.join().unwrap())
            .map(|w| w.result)
            .chain(quit.result)
            .filter_map(|result| result.unwrap())
            .collect();
        assert_eq!(asides, [scoria_vault::UNREADABLE_LAYOUT]);
        assert_eq!(
            std::fs::read(config.join(scoria_vault::UNREADABLE_LAYOUT)).unwrap(),
            b"{cut"
        );
        let on_disk: Value =
            serde_json::from_slice(&std::fs::read(config.join("workspace.json")).unwrap()).unwrap();
        assert_eq!(on_disk, layout(21));
        let left: Vec<_> = std::fs::read_dir(&config)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".scoria-tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
