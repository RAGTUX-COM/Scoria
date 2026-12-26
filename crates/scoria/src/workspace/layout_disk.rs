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
//! Every write of the file holds one lock for the whole of it, so two
//! writes never overlap, and a write is only ever of the newest layout
//! handed over: one handed over while another is being written waits, and
//! is replaced by a newer one handed over before its turn. A write the main
//! thread must see done before it goes on, a quit's or a termination's
//! ([`LayoutDisk::write_now`]), waits for the one under way, drops whatever
//! is waiting (older than its own), and is the last word. The main thread
//! waits for it [`LAYOUT_WAIT`] at most, the write under way included, so
//! that a disk that never answers (a mount gone away) cannot hold a
//! termination without end.

use parking_lot::Mutex;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How long the main thread waits for a write it must see done: as long as
/// `main.rs` waits for a write after a termination signal before it ends
/// the process (`WRITE_PATIENCE`), which it no longer does once the main
/// thread has taken the signal.
pub(super) const LAYOUT_WAIT: Duration = Duration::from_secs(60);

/// What [`LayoutDisk::write_now`] answers when the write did not finish in
/// time.
pub(super) const LAYOUT_BUSY: &str =
    "the disk did not answer within 60 seconds, and the app went on without the write";

/// The file's writes of one window and one vault. Cloned, it is the same.
#[derive(Default, Clone)]
pub(super) struct LayoutDisk(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// Numbers the layouts handed over, from 1.
    handed: AtomicU64,
    /// The newest layout handed over that no write has taken yet.
    queued: Mutex<Option<(u64, Value)>>,
    /// Held for the whole of every write of the file.
    disk: Mutex<Landed>,
}

/// The last layout a write put in the file, and its number.
#[derive(Default)]
struct Landed {
    number: u64,
    layout: Option<Value>,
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

impl LayoutDisk {
    /// Hands `layout` over to be written, in place of any older one still
    /// waiting: its number.
    pub fn queue(&self, layout: Value) -> u64 {
        let number = self.0.handed.fetch_add(1, Ordering::SeqCst) + 1;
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

    /// Off the main thread: once no other write is under way, writes the
    /// newest layout handed over with `write`. `None` when there was none
    /// left to write (a newer write took it, or the main thread's own).
    pub fn write_queued(&self, write: impl FnOnce(&Value) -> LayoutResult) -> Option<Written> {
        let mut disk = self.0.disk.lock();
        let (number, layout) = self.0.queued.lock().take()?;
        // Older than what is in the file already.
        if number <= disk.number {
            return None;
        }
        let result = write(&layout);
        if result.is_ok() {
            *disk = Landed {
                number,
                layout: Some(layout.clone()),
            };
        }
        Some(Written {
            number,
            layout,
            result,
        })
    }

    /// For the main thread, which waits for it: `layout` written with
    /// `write` unless the file holds it already, after the write under way
    /// (if any) and in place of anything still waiting. `known` is what the
    /// file was last known to hold when no write of this `LayoutDisk` has
    /// landed yet (what it was read as). `None` when nothing was written.
    ///
    /// The write is made by a thread of its own, which the caller waits for
    /// `wait` at most, the write under way included: past that the answer
    /// is [`LAYOUT_BUSY`] and the caller goes on. The thread still holds
    /// the file's lock, so nothing written later can be overtaken by it; it
    /// writes its layout when the disk answers, unless one handed over
    /// after it is in the file by then.
    pub fn write_now(
        &self,
        layout: &Value,
        known: Option<&Value>,
        wait: Duration,
        write: impl FnOnce(&Value) -> LayoutResult + Send + 'static,
    ) -> Result<Option<LayoutResult>, String> {
        let number = self.0.handed.fetch_add(1, Ordering::SeqCst) + 1;
        let shared = self.0.clone();
        let (layout, known) = (layout.clone(), known.cloned());
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("workspace.json".into())
            .spawn(move || {
                let written = shared.write_numbered(number, layout, known, write);
                answer.send(written).ok();
            })
            .map_err(|err| err.to_string())?;
        answered
            .recv_timeout(wait)
            .map_err(|_| LAYOUT_BUSY.to_string())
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
        let mut disk = self.disk.lock();
        {
            // Older than this one: it is what goes to the file now. One
            // handed over later (the caller went on without this write) is
            // left to be written after it.
            let mut queued = self.queued.lock();
            if queued.as_ref().is_some_and(|(n, _)| *n < number) {
                *queued = None;
            }
        }
        if number <= disk.number || disk.layout.as_ref().or(known.as_ref()) == Some(&layout) {
            return None;
        }
        let result = write(&layout);
        if result.is_ok() {
            *disk = Landed {
                number,
                layout: Some(layout),
            };
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::mpsc;

    type Log = Arc<Mutex<Vec<Value>>>;

    /// A write that records what it was given.
    fn record(log: &Log) -> impl Fn(&Value) -> LayoutResult + Send + Sync + Clone + 'static {
        let log = log.clone();
        move |layout| {
            log.lock().push(layout.clone());
            Ok(None)
        }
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
        let disk = LayoutDisk::default();
        let log = Log::default();
        disk.queue(json!({"n": 1}));
        let (slow, go) = held_write(&disk, record(&log));
        // Three more are handed over while it is under way, and a second
        // writer is already waiting for its turn.
        disk.queue(json!({"n": 2}));
        let waiting = {
            let (disk, record) = (disk.clone(), record(&log));
            std::thread::spawn(move || disk.write_queued(record))
        };
        disk.queue(json!({"n": 3}));
        disk.queue(json!({"n": 4}));
        go.send(()).unwrap();
        let first = slow.join().unwrap().unwrap();
        assert_eq!((first.number, first.layout), (1, json!({"n": 1})));
        let second = waiting.join().unwrap().unwrap();
        // Coalesced to the newest: 2 and 3 are never written.
        assert_eq!((second.number, second.layout), (4, json!({"n": 4})));
        assert_eq!(*log.lock(), [json!({"n": 1}), json!({"n": 4})]);
        // Nothing is left to write.
        assert!(!disk.has_queued());
        assert!(disk.write_queued(|_| panic!("nothing to write")).is_none());
    }

    #[test]
    fn a_quit_during_a_write_waits_for_it_and_has_the_last_word() {
        let disk = LayoutDisk::default();
        let log = Log::default();
        disk.queue(json!({"n": 1}));
        let (slow, go) = held_write(&disk, record(&log));
        // Handed over, its write not yet begun, when the quit comes.
        disk.queue(json!({"n": 2}));
        let quit = {
            let (disk, record) = (disk.clone(), record(&log));
            std::thread::spawn(move || disk.write_now(&json!({"n": 3}), None, LAYOUT_WAIT, record))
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
        let disk = LayoutDisk::default();
        let never = |_: &Value| -> LayoutResult { panic!("nothing changed") };
        // As read, and never written since.
        let read = json!({"n": 1});
        assert_eq!(
            disk.write_now(&read, Some(&read), LAYOUT_WAIT, never),
            Ok(None)
        );
        // Written off the main thread since: that is what the file holds,
        // whatever the window last read.
        disk.queue(json!({"n": 2}));
        disk.write_queued(|_| Ok(None)).unwrap();
        assert_eq!(
            disk.write_now(&json!({"n": 2}), Some(&read), LAYOUT_WAIT, never),
            Ok(None)
        );
        // A write that failed put nothing in the file: the quit writes.
        disk.queue(json!({"n": 3}));
        let failed = disk.write_queued(|_| Err("read-only".into())).unwrap();
        assert_eq!(failed.result, Err("read-only".to_string()));
        let log = Log::default();
        let answer = disk.write_now(&json!({"n": 3}), Some(&read), LAYOUT_WAIT, record(&log));
        assert_eq!(answer, Ok(Some(Ok(None))));
        assert_eq!(*log.lock(), [json!({"n": 3})]);
    }

    #[test]
    fn a_quit_gives_up_on_a_disk_that_does_not_answer() {
        let disk = LayoutDisk::default();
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

    /// The real write, from many threads at once, on a vault folder.
    #[test]
    fn the_vaults_layout_write_from_many_threads_leaves_the_newest_whole() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".obsidian");
        std::fs::create_dir_all(&config).unwrap();
        // A file that does not parse is set aside once, by the first write.
        std::fs::write(config.join("workspace.json"), "{cut").unwrap();
        let vault = Arc::new(scoria_vault::Vault::open(dir.path()).unwrap());
        let disk = LayoutDisk::default();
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
            .chain(quit)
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
