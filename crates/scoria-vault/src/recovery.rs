//! File recovery's snapshots, kept by Scoria itself.
//!
//! Obsidian keeps them in its own IndexedDB (`<vault id>-backup`, store
//! `backups`, one `{path, ts, data}` record per snapshot), which nothing
//! outside Obsidian can read, so Scoria keeps its own: the same records, one
//! JSON object per line, in `file-recovery/<vault id>.jsonl` under Scoria's
//! configuration folder ([`crate::registry::config_dir`]) — **never in the
//! vault**, which must not gain a file Obsidian did not write. Obsidian never
//! sees Scoria's snapshots and Scoria never sees Obsidian's
//! ([[Specification#Observed File recovery, Obsidian 1.15.0 (installer build 1.13.7)]]).
//!
//! A snapshot is taken of a file's whole text when the last one of that file
//! is older than `intervalMinutes` (or there is none), and one identical to
//! the file's last snapshot is not taken again. Snapshots older than
//! `keepDays` are dropped by [`SnapshotStore::prune`].
//!
//! The store holds no text in memory: an index of every line's path, time
//! and place in the file is read once, and only the snapshots of the file
//! the modal shows are read whole. The file may change under it — another
//! Scoria on the same vault appends to it, prunes or clears it — so every
//! question first reads what was added since, or the whole file again when
//! it was replaced. A line cut short (a crash mid-append) is skipped, and
//! the next append starts a line of its own rather than joining it.

use scoria_text::merge::{line_steps, LineStep};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One snapshot: the vault path, the time in Unix milliseconds and the
/// file's whole text, Obsidian's record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub path: String,
    pub ts: i64,
    pub data: String,
}

/// A line of the file read for the index: a [`Snapshot`] whose text is
/// checked to be a string and then dropped.
#[derive(Deserialize)]
struct Head<'a> {
    #[serde(borrow)]
    path: std::borrow::Cow<'a, str>,
    ts: i64,
    #[serde(rename = "data")]
    _data: AnyText,
}

/// A JSON string, not kept.
struct AnyText;

impl<'de> Deserialize<'de> for AnyText {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = AnyText;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a string")
            }
            fn visit_str<E>(self, _: &str) -> Result<AnyText, E> {
                Ok(AnyText)
            }
        }
        d.deserialize_str(V)
    }
}

/// Where one snapshot's line is in the file.
#[derive(Debug, Clone)]
struct Entry {
    path: Arc<str>,
    ts: i64,
    /// The line's first byte, and its length with the newline.
    offset: u64,
    len: u64,
}

/// A path's last snapshot: its time, its entry, and the hash of its text
/// once that has been read.
#[derive(Debug, Clone, Copy)]
struct Last {
    ts: i64,
    entry: usize,
    hash: Option<u64>,
}

/// How many bytes at the end of what was read the index keeps a hash of:
/// enough to tell a file that was replaced from one that only grew, without
/// reading a long last line again before every question.
const PRINT: u64 = 4096;

/// What the store knows of its file: every snapshot's path, time and place,
/// and how far the file has been read.
#[derive(Debug, Default)]
struct Index {
    /// In the file's order.
    entries: Vec<Entry>,
    last: HashMap<Arc<str>, Last>,
    /// The bytes read: the file up to and including its last newline.
    len: u64,
    /// A hash of the last [`PRINT`] bytes read and of [`Index::len`]: the
    /// same bytes in the same place say the file is the one read, grown at
    /// most.
    print: u64,
    /// The file's device and inode, where there are such things: a pruning
    /// store writes a new file over the old one.
    id: Option<(u64, u64)>,
    /// A whole record at the very end with no newline after it (written by
    /// something that does not end its lines, or by a crash just before
    /// the newline): shown, but not counted as read, so the line it becomes
    /// is read again.
    open: Option<Entry>,
}

impl Index {
    fn push(&mut self, path: &str, ts: i64, offset: u64, len: u64) {
        let path = self.intern(path);
        let entry = self.entries.len();
        self.entries.push(Entry {
            path: path.clone(),
            ts,
            offset,
            len,
        });
        let last = self.last.entry(path).or_insert(Last {
            ts: i64::MIN,
            entry,
            hash: None,
        });
        if ts >= last.ts {
            *last = Last {
                ts,
                entry,
                hash: None,
            };
        }
    }

    fn intern(&self, path: &str) -> Arc<str> {
        match self.last.get_key_value(path) {
            Some((key, _)) => key.clone(),
            None => Arc::from(path),
        }
    }

    /// Whether `f` still holds, at the same place, the end of what was read.
    fn print_matches(&self, f: &mut File) -> std::io::Result<bool> {
        if self.len == 0 {
            return Ok(true);
        }
        Ok(print(f, self.len).ok() == Some(self.print))
    }

    /// Reads the lines of `f` past [`Index::len`]. A last line with no
    /// newline yet is not counted as read; a line that is not a snapshot is
    /// passed over.
    fn scan(&mut self, f: &mut File) -> std::io::Result<()> {
        self.open = None;
        f.seek(SeekFrom::Start(self.len))?;
        let mut reader = std::io::BufReader::with_capacity(1 << 18, &mut *f);
        let mut line = Vec::new();
        let start = self.len;
        loop {
            line.clear();
            reader.read_until(b'\n', &mut line)?;
            let offset = self.len;
            let len = line.len() as u64;
            let head = serde_json::from_slice::<Head>(&line).ok();
            if line.last() != Some(&b'\n') {
                if let Some(head) = head {
                    self.open = Some(Entry {
                        path: self.intern(&head.path),
                        ts: head.ts,
                        offset,
                        len,
                    });
                }
                break;
            }
            match head {
                Some(head) => self.push(&head.path, head.ts, offset, len),
                None => self.salvage(&line, offset),
            }
            self.len = offset + len;
        }
        drop(reader);
        if self.len != start {
            self.print = print(f, self.len)?;
        }
        Ok(())
    }

    /// The records of a line that is not one record: where an older Scoria
    /// appended a snapshot straight onto a line a crash had cut after a
    /// whole record (`{…}{…}`), each is indexed in its place, up to the
    /// first that does not parse.
    fn salvage(&mut self, line: &[u8], offset: u64) {
        let mut records = serde_json::Deserializer::from_slice(line).into_iter::<Head>();
        let mut start = 0;
        while let Some(Ok(head)) = records.next() {
            let end = records.byte_offset();
            let skipped = line[start..end]
                .iter()
                .take_while(|b| b.is_ascii_whitespace())
                .count();
            let at = start + skipped;
            self.push(&head.path, head.ts, offset + at as u64, (end - at) as u64);
            start = end;
        }
    }

    /// `path`'s entries, the open one included.
    fn of<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Entry> + 'a {
        self.entries
            .iter()
            .chain(self.open.iter())
            .filter(move |e| &*e.path == path)
    }
}

/// Where a test may change the file under a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Point {
    /// [`SnapshotStore::of`], between reading the index and the lines.
    Read,
    /// [`SnapshotStore::prune`], between reading the index and the copy.
    Copy,
    /// [`SnapshotStore::prune`], between the copy and the rename.
    Rename,
}

#[cfg(test)]
#[derive(Default)]
struct Hook(Option<Box<dyn FnMut(Point) + Send>>);

#[cfg(test)]
impl std::fmt::Debug for Hook {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Hook")
    }
}

/// The snapshots of one vault.
#[derive(Debug, Default)]
pub struct SnapshotStore {
    /// The `.jsonl` file, or `None` for a store kept in memory only (no
    /// configuration folder, or a test).
    file: Option<PathBuf>,
    /// Every snapshot, for a store in memory only.
    memory: Vec<Snapshot>,
    /// The file's index, read the first time it is needed.
    index: Option<Index>,
    #[cfg(test)]
    hook: Hook,
}

impl SnapshotStore {
    /// The store for the vault at `root`, under Scoria's configuration
    /// folder; in memory when there is none.
    pub fn for_vault(root: &Path) -> SnapshotStore {
        SnapshotStore::in_config(crate::registry::config_dir(), root)
    }

    /// The store for the vault at `root` under the configuration folder
    /// `config`.
    pub fn in_config(config: Option<PathBuf>, root: &Path) -> SnapshotStore {
        SnapshotStore::at(config.map(|dir| {
            dir.join("file-recovery")
                .join(format!("{}.jsonl", vault_id(root)))
        }))
    }

    /// A store in `file`, or in memory with `None`. Nothing is read yet.
    pub fn at(file: Option<PathBuf>) -> SnapshotStore {
        SnapshotStore {
            file,
            ..SnapshotStore::default()
        }
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    #[cfg(test)]
    fn poke(&mut self, point: Point) {
        if let Some(hook) = &mut self.hook.0 {
            hook(point);
        }
    }

    #[cfg(not(test))]
    fn poke(&mut self, _: Point) {}

    /// Every snapshot, oldest first, read whole from the file. A line that
    /// does not parse is skipped.
    pub fn all(&self) -> Vec<Snapshot> {
        let Some(file) = &self.file else {
            return self.memory.clone();
        };
        let Ok(bytes) = std::fs::read(file) else {
            return Vec::new();
        };
        bytes
            .split(|&b| b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect()
    }

    /// Brings the index up to the file: reads it whole the first time, and
    /// again when it was replaced or cut (another store pruned or cleared
    /// it); otherwise only the lines added since, by this store or another.
    fn sync(&mut self) -> std::io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut f = match File::open(file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.index = Some(Index::default());
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let meta = f.metadata()?;
        let id = file_id(&meta);
        let same = match &self.index {
            Some(index) => {
                index.id == id && meta.len() >= index.len && index.print_matches(&mut f)?
            }
            None => false,
        };
        if !same {
            self.index = Some(Index {
                id,
                ..Index::default()
            });
        }
        let index = self.index.as_mut().expect("just set");
        if meta.len() > index.len {
            index.scan(&mut f)?;
        } else {
            index.open = None;
        }
        Ok(())
    }

    /// `path`'s snapshots, newest first.
    pub fn of(&mut self, path: &str) -> Vec<Snapshot> {
        let Some(file) = self.file.clone() else {
            let mut out: Vec<Snapshot> = self
                .memory
                .iter()
                .filter(|s| s.path == path)
                .cloned()
                .collect();
            out.sort_by_key(|s| std::cmp::Reverse(s.ts));
            return out;
        };
        let mut out = Vec::new();
        for attempt in 0..2 {
            let _ = self.sync();
            self.poke(Point::Read);
            let Some(index) = &self.index else {
                return Vec::new();
            };
            let entries: Vec<&Entry> = index.of(path).collect();
            let whole;
            (out, whole) = read_entries(&file, &entries);
            if whole {
                break;
            }
            // A line was not where the index had it: the file changed
            // between the two reads. Read it again, once.
            if attempt == 0 {
                self.index = None;
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.ts));
        out
    }

    /// The paths that have snapshots, sorted.
    pub fn paths(&mut self) -> Vec<String> {
        let mut out: Vec<String> = match &self.file {
            None => self.memory.iter().map(|s| s.path.clone()).collect(),
            Some(_) => {
                let _ = self.sync();
                self.index
                    .iter()
                    .flat_map(|index| {
                        let open = index.open.iter().map(|e| &e.path);
                        index.last.keys().chain(open).map(|p| p.to_string())
                    })
                    .collect()
            }
        };
        out.sort();
        out.dedup();
        out
    }

    /// The time and the text's hash of `path`'s last snapshot, the text read
    /// only when `now` is past the interval and the hash is asked for.
    fn last_of(&mut self, path: &str, now: i64, interval_ms: i64) -> Option<(i64, Option<u64>)> {
        let Some(file) = &self.file else {
            let last = self
                .memory
                .iter()
                .filter(|s| s.path == path)
                .reduce(|a, b| if b.ts >= a.ts { b } else { a })?;
            return Some((last.ts, Some(hash(&last.data))));
        };
        let index = self.index.as_mut()?;
        let hash_of = |e: &Entry| read_entries(file, &[e]).0.first().map(|s| hash(&s.data));
        // The open record, when it is the last: its hash is not kept, as
        // the line it becomes is read again.
        let last_ts = index.last.get(path).map_or(i64::MIN, |l| l.ts);
        if let Some(open) = index
            .open
            .as_ref()
            .filter(|e| &*e.path == path && e.ts >= last_ts)
        {
            if now - open.ts < interval_ms {
                return Some((open.ts, None));
            }
            return Some((open.ts, hash_of(open)));
        }
        let last = index.last.get_mut(path)?;
        if now - last.ts < interval_ms {
            return Some((last.ts, None));
        }
        if last.hash.is_none() {
            last.hash = hash_of(&index.entries[last.entry]);
        }
        Some((last.ts, last.hash))
    }

    /// Takes a snapshot of `path` holding `text` at `now` (Unix ms) when it
    /// is due: none yet, or the last one at least `interval_ms` old and of
    /// a different text. Returns whether one was taken.
    pub fn snapshot(
        &mut self,
        path: &str,
        text: &str,
        now: i64,
        interval_ms: i64,
    ) -> std::io::Result<bool> {
        let _ = self.sync();
        if let Some((ts, last_hash)) = self.last_of(path, now, interval_ms) {
            if now - ts < interval_ms || last_hash == Some(hash(text)) {
                return Ok(false);
            }
        }
        let record = Snapshot {
            path: path.to_string(),
            ts: now,
            data: text.to_string(),
        };
        match &self.file {
            Some(file) => {
                let mut line = serde_json::to_string(&record).map_err(std::io::Error::other)?;
                line.push('\n');
                // Without the lock when another store keeps it too long:
                // appends do not cut one another, and a prune looks again
                // before its rename.
                let _lock = lock(file, APPEND_PATIENCE);
                append(file, line.as_bytes())?;
                // The new line is indexed by the next question, with
                // whatever another store appended around it.
            }
            None => self.memory.push(record),
        }
        Ok(true)
    }

    /// Drops every snapshot older than `keep_ms` before `now`. The file is
    /// rewritten only when something goes: the lines kept are copied as
    /// they are, and so is anything appended since the index was read.
    ///
    /// Another Scoria's store takes the same lock for its appends, prunes
    /// and clears, so none of them lands while the copy is made. An older
    /// Scoria takes none, so the file is looked at once more just before
    /// the rename: when it is no longer the file copied, at the length
    /// copied, nothing is renamed and nothing is pruned.
    pub fn prune(&mut self, now: i64, keep_ms: i64) -> std::io::Result<usize> {
        let Some(file) = self.file.clone() else {
            let before = self.memory.len();
            self.memory.retain(|s| now - s.ts <= keep_ms);
            return Ok(before - self.memory.len());
        };
        let held = match lock(&file, PRUNE_PATIENCE) {
            Lock::Busy => return Ok(0),
            lock => lock,
        };
        self.sync()?;
        let Some(index) = self.index.take() else {
            return Ok(0);
        };
        let dropped = index
            .entries
            .iter()
            .filter(|e| now - e.ts > keep_ms)
            .count();
        if dropped == 0 {
            self.index = Some(index);
            return Ok(0);
        }
        self.poke(Point::Copy);
        let mut src = File::open(&file)?;
        let src_meta = src.metadata()?;
        if file_id(&src_meta) != index.id
            || src_meta.len() < index.len
            || !index.print_matches(&mut src)?
        {
            // Replaced since the index was read.
            return Ok(0);
        }
        // Only under the lock, when no other prune that takes it can be
        // writing one.
        if matches!(held, Lock::Held(_)) {
            sweep_temps(&file);
        }
        let (tmp, out) = temp_beside(&file)?;
        let copied = copy_kept(&index, now, keep_ms, &mut src, out);
        let (fresh, rest, out) = match copied {
            Ok(copied) => copied,
            Err(e) => {
                std::fs::remove_file(&tmp).ok();
                return Err(e);
            }
        };
        self.poke(Point::Rename);
        let copied_to = index.len + rest;
        let still = std::fs::metadata(&file)
            .is_ok_and(|m| file_id(&m) == file_id(&src_meta) && m.len() == copied_to)
            && File::open(&file)
                .and_then(|mut f| print(&mut f, copied_to))
                .ok()
                == print(&mut src, copied_to).ok();
        if !still {
            drop(out);
            std::fs::remove_file(&tmp).ok();
            return Ok(0);
        }
        if fresh.len + rest == 0 {
            drop(out);
            std::fs::remove_file(&tmp).ok();
            remove(&file)?;
            self.index = Some(Index::default());
            return Ok(dropped);
        }
        drop(out);
        if let Err(e) = crate::rename_over(&tmp, &file) {
            std::fs::remove_file(&tmp).ok();
            return Err(e);
        }
        self.index = Some(fresh);
        Ok(dropped)
    }

    /// "Clear history": every snapshot gone.
    pub fn clear(&mut self) -> std::io::Result<()> {
        self.index = None;
        self.memory.clear();
        match &self.file {
            Some(file) => match lock(file, CLEAR_PATIENCE) {
                Lock::Busy => Err(std::io::Error::other(
                    "another Scoria is changing the local history; try again",
                )),
                _lock => remove(file),
            },
            None => Ok(()),
        }
    }
}

/// The lines of `index` no older than `keep_ms` before `now` copied from
/// `src` into `out`, and then whatever `src` holds past what was read; the
/// new file's index (which ends with the kept lines), the length of what
/// followed, and `out`, its bytes waited for.
fn copy_kept(
    index: &Index,
    now: i64,
    keep_ms: i64,
    src: &mut File,
    out: File,
) -> std::io::Result<(Index, u64, File)> {
    let mut out = std::io::BufWriter::new(out);
    let mut fresh = Index::default();
    let mut line = Vec::new();
    for e in index.entries.iter().filter(|e| now - e.ts <= keep_ms) {
        line.resize(e.len as usize, 0);
        src.seek(SeekFrom::Start(e.offset))?;
        src.read_exact(&mut line)?;
        // A record salvaged from inside a line becomes a line of its own.
        if line.last() != Some(&b'\n') {
            line.push(b'\n');
        }
        out.write_all(&line)?;
        let len = line.len() as u64;
        fresh.push(&e.path, e.ts, fresh.len, len);
        fresh.len += len;
    }
    src.seek(SeekFrom::Start(index.len))?;
    let rest = std::io::copy(src, &mut out)?;
    let mut out = out.into_inner().map_err(|e| e.into_error())?;
    out.sync_all()?;
    fresh.id = file_id(&out.metadata()?);
    if fresh.len > 0 {
        fresh.print = print(&mut out, fresh.len)?;
    }
    Ok((fresh, rest, out))
}

/// How long a store waits for the lock another store holds, by what it
/// would do with it. Never without end: a holder stopped half way (a
/// debugger, a frozen machine) or a configuration folder on a share that
/// stopped answering must not park the store's thread, and with it the
/// window's questions.
const APPEND_PATIENCE: std::time::Duration = patience(2_000);
const PRUNE_PATIENCE: std::time::Duration = patience(2_000);
const CLEAR_PATIENCE: std::time::Duration = patience(5_000);

/// `ms`, or a quarter of it in tests.
const fn patience(ms: u64) -> std::time::Duration {
    std::time::Duration::from_millis(if cfg!(test) { ms / 4 } else { ms })
}

/// The lock of [`lock`].
enum Lock {
    /// Held until dropped.
    Held(#[allow(dead_code)] File),
    /// The file system has no locks (or the lock file cannot be made): the
    /// store goes on without.
    Unsupported,
    /// Another store kept it past the patience given.
    Busy,
}

/// The lock a store holds while it appends, prunes or clears: an advisory
/// lock on `<file>.lock`, which is never removed, asked for again and again
/// for at most `patience`.
fn lock(file: &Path, patience: std::time::Duration) -> Lock {
    if let Some(dir) = file.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return Lock::Unsupported;
        }
    }
    let mut name = file.as_os_str().to_os_string();
    name.push(".lock");
    let Ok(lock) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(name)
    else {
        return Lock::Unsupported;
    };
    let until = std::time::Instant::now() + patience;
    loop {
        match lock.try_lock() {
            Ok(()) => return Lock::Held(lock),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Lock::Busy,
            Err(std::fs::TryLockError::Error(_)) => return Lock::Unsupported,
        }
    }
}

/// A new temporary file beside `file`, named as the config files' are
/// (`.<file>.<pid>-<n>.scoria-tmp`, [`crate::write_config_file`]), so two
/// prunes never write into one.
fn temp_beside(file: &Path) -> std::io::Result<(PathBuf, File)> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    for _ in 0..8 {
        let n = crate::CONFIG_TEMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = dir.join(format!(
            ".{}.{}-{n}{}",
            name.to_string_lossy(),
            std::process::id(),
            crate::CONFIG_TEMP_SUFFIX
        ));
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(f) => return Ok((temp, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Removes the temporary files a prune of `file` left when its process
/// ended half way. Called with the lock held, when no other prune that
/// takes it can be writing one.
fn sweep_temps(file: &Path) {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return;
    };
    let prefix = format!(".{}.", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let other = entry.file_name();
        let other = other.to_string_lossy();
        if other.starts_with(&prefix) && crate::config_temp_pid(&other).is_some() {
            std::fs::remove_file(entry.path()).ok();
        }
    }
}

/// A hash of the [`PRINT`] bytes of `f` that end at `len`, and of `len`.
fn print(f: &mut File, len: u64) -> std::io::Result<u64> {
    use std::hash::{Hash, Hasher};
    let start = len.saturating_sub(PRINT);
    let mut bytes = vec![0; (len - start) as usize];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut bytes)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    len.hash(&mut h);
    bytes.hash(&mut h);
    Ok(h.finish())
}

/// `entries`' snapshots, read from `file` one line each; and whether every
/// line held the snapshot the index said it did.
fn read_entries(file: &Path, entries: &[&Entry]) -> (Vec<Snapshot>, bool) {
    if entries.is_empty() {
        return (Vec::new(), true);
    }
    let Ok(mut f) = File::open(file) else {
        return (Vec::new(), false);
    };
    let mut out = Vec::with_capacity(entries.len());
    let mut line = Vec::new();
    for e in entries {
        line.resize(e.len as usize, 0);
        let read = f
            .seek(SeekFrom::Start(e.offset))
            .and_then(|_| f.read_exact(&mut line));
        match read
            .ok()
            .and_then(|_| serde_json::from_slice::<Snapshot>(&line).ok())
        {
            Some(s) if s.path == *e.path && s.ts == e.ts => out.push(s),
            _ => return (out, false),
        }
    }
    (out, true)
}

/// Appends `line` to `file`, after a newline when the file does not end in
/// one (a crash cut its last line short), so the two do not run together.
fn append(file: &Path, line: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(file)?;
    let len = f.metadata()?.len();
    let mut out = Vec::with_capacity(line.len() + 1);
    if len > 0 {
        let mut last = [0u8];
        f.seek(SeekFrom::Start(len - 1))?;
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            out.push(b'\n');
        }
    }
    out.extend_from_slice(line);
    f.write_all(&out)
}

fn remove(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn file_id(meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn file_id(_: &std::fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// Sixteen hex digits for a vault folder, as the fold records name theirs.
pub fn vault_id(root: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    root.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// One line of a snapshot compared with the file now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    /// In the snapshot, not in the file.
    Removed(String),
    /// In the file, not in the snapshot.
    Added(String),
}

/// The lines of `old` against `new`, by their longest common subsequence;
/// "Show changes". Past 4,000 lines a side the two are shown whole, one
/// removed and one added, rather than taking quadratic time.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let Some(steps) = line_steps(&a, &b) else {
        let mut out: Vec<DiffLine> = a.iter().map(|l| DiffLine::Removed(l.to_string())).collect();
        out.extend(b.iter().map(|l| DiffLine::Added(l.to_string())));
        return out;
    };
    steps
        .into_iter()
        .map(|step| match step {
            LineStep::Same(i, _) => DiffLine::Same(a[i].to_string()),
            LineStep::Removed(i) => DiffLine::Removed(a[i].to_string()),
            LineStep::Added(j) => DiffLine::Added(b[j].to_string()),
        })
        .collect()
}

/// A row of "Show changes" once the unchanged lines are folded: a line of
/// [`diff_lines`], or a run of unchanged lines drawn as one "N lines folded"
/// row, from index `start` of the diff, `count` lines long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffRow {
    Line(DiffLine),
    Folded { start: usize, count: usize },
}

/// Unchanged lines kept beside a change.
pub const DIFF_CONTEXT: usize = 3;
/// The shortest run of unchanged lines folded at the start or the end of
/// the file, where it touches one change.
const EDGE_FOLD_MIN: usize = 6;
/// The shortest run of unchanged lines folded between two changes.
const MIDDLE_FOLD_MIN: usize = 11;

/// The text of a fold row. No fold is shorter than three lines, so the
/// singular never comes up.
pub fn fold_label(count: usize) -> String {
    format!("{count} lines folded")
}

/// Folds the runs of unchanged lines in `lines` the way Obsidian 1.15.1's
/// Show changes does (`recovery-diff.mjs`,
/// [[Specification#File recovery's Show changes folds]]): three unchanged
/// lines are kept on each side of a change, and the rest of a run is one
/// fold row. A run at the start or the end of the file is folded from six
/// lines on (`3 lines folded` and three kept), one between two changes from
/// eleven (`5 lines folded` and three kept on each side); shorter runs are
/// shown whole. A diff with no change folds nothing. A fold whose `start`
/// is in `unfolded` was clicked open and is shown whole.
pub fn fold_unchanged(lines: &[DiffLine], unfolded: &HashSet<usize>) -> Vec<DiffRow> {
    let any_change = lines.iter().any(|l| !matches!(l, DiffLine::Same(_)));
    let mut rows = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        if !matches!(lines[i], DiffLine::Same(_)) {
            rows.push(DiffRow::Line(lines[i].clone()));
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && matches!(lines[i], DiffLine::Same(_)) {
            i += 1;
        }
        let end = i;
        let n = end - start;
        let (before, after) = (start > 0, end < lines.len());
        // Lines kept at the run's top (after a change) and bottom (before one).
        let (top, bottom, min) = match (before, after) {
            (true, true) => (DIFF_CONTEXT, DIFF_CONTEXT, MIDDLE_FOLD_MIN),
            (false, true) => (0, DIFF_CONTEXT, EDGE_FOLD_MIN),
            (true, false) => (DIFF_CONTEXT, 0, EDGE_FOLD_MIN),
            (false, false) => (0, 0, usize::MAX),
        };
        let fold_start = start + top;
        if !any_change || n < min || unfolded.contains(&fold_start) {
            rows.extend(lines[start..end].iter().cloned().map(DiffRow::Line));
            continue;
        }
        rows.extend(lines[start..fold_start].iter().cloned().map(DiffRow::Line));
        rows.push(DiffRow::Folded {
            start: fold_start,
            count: n - top - bottom,
        });
        rows.extend(lines[end - bottom..end].iter().cloned().map(DiffRow::Line));
    }
    rows
}

/// How long ago `then` was at `now` (both Unix ms), in the words of
/// moment.js's `fromNow` as its documentation tables them: "a few seconds
/// ago", "a minute ago", "5 minutes ago", "an hour ago", "a day ago", …
/// The restore notice ends with it.
pub fn time_ago(then: i64, now: i64) -> String {
    let s = ((now - then).max(0) as f64) / 1000.0;
    let m = s / 60.0;
    let h = m / 60.0;
    let d = h / 24.0;
    let round = |x: f64| x.round() as i64;
    if s < 45.0 {
        "a few seconds ago".into()
    } else if s < 90.0 {
        "a minute ago".into()
    } else if m < 45.0 {
        format!("{} minutes ago", round(m))
    } else if m < 90.0 {
        "an hour ago".into()
    } else if h < 22.0 {
        format!("{} hours ago", round(h))
    } else if h < 36.0 {
        "a day ago".into()
    } else if d < 26.0 {
        format!("{} days ago", round(d))
    } else if d < 45.0 {
        "a month ago".into()
    } else if d < 320.0 {
        format!("{} months ago", round(d / 30.4))
    } else if d < 548.0 {
        "a year ago".into()
    } else {
        format!("{} years ago", round(d / 365.25))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    #[test]
    fn a_snapshot_is_taken_once_per_interval_and_not_twice_the_same() {
        let mut store = SnapshotStore::at(None);
        assert!(store.snapshot("Note.md", "one", 0, 5 * MIN).unwrap());
        // Within the interval: none, as Obsidian took none for two
        // modifies and typing within five minutes.
        assert!(!store.snapshot("Note.md", "two", 4 * MIN, 5 * MIN).unwrap());
        // Another file is its own clock.
        assert!(store.snapshot("Other.md", "x", 4 * MIN, 5 * MIN).unwrap());
        assert!(store.snapshot("Note.md", "two", 5 * MIN, 5 * MIN).unwrap());
        // The same text again is not a new snapshot.
        assert!(!store.snapshot("Note.md", "two", 20 * MIN, 5 * MIN).unwrap());
        let of: Vec<_> = store.of("Note.md").into_iter().map(|s| s.data).collect();
        assert_eq!(of, ["two", "one"]);
        assert_eq!(store.paths(), ["Note.md", "Other.md"]);
    }

    #[test]
    fn the_file_holds_obsidians_records_and_survives_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("deep/v.jsonl");
        let mut store = SnapshotStore::at(Some(file.clone()));
        store.snapshot("A.md", "a\n", 1000, 0).unwrap();
        store.snapshot("B.md", "b \"q\"", 2000, 0).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\"path\":\"A.md\",\"ts\":1000,\"data\":\"a\\n\"}\n{\"path\":\"B.md\",\"ts\":2000,\"data\":\"b \\\"q\\\"\"}\n"
        );
        let mut again = SnapshotStore::at(Some(file.clone()));
        // The reopened store knows A.md's last text.
        assert!(!again.snapshot("A.md", "a\n", 9000, 0).unwrap());
        assert_eq!(again.of("B.md")[0].data, "b \"q\"");
    }

    #[test]
    fn prune_drops_what_is_older_than_keep_days_and_clear_drops_all() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let mut store = SnapshotStore::at(Some(file.clone()));
        let day = 24 * 60 * MIN;
        store.snapshot("A.md", "old", 0, 0).unwrap();
        store.snapshot("A.md", "new", 6 * day, 0).unwrap();
        assert_eq!(store.prune(8 * day, 7 * day).unwrap(), 1);
        assert_eq!(store.all().len(), 1);
        assert_eq!(store.prune(8 * day, 7 * day).unwrap(), 0);
        store.clear().unwrap();
        assert!(!file.exists());
        assert!(store.all().is_empty());
        // A cleared store snapshots afresh.
        assert!(store.snapshot("A.md", "new", 9 * day, 7 * day).unwrap());
    }

    /// The lines the 0.8 release reads: each a whole `Snapshot`, a line
    /// that is not one skipped.
    fn old_reader(file: &Path) -> Vec<Snapshot> {
        std::fs::read_to_string(file)
            .unwrap()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn line(path: &str, ts: i64, data: &str) -> String {
        let s = Snapshot {
            path: path.into(),
            ts,
            data: data.into(),
        };
        format!("{}\n", serde_json::to_string(&s).unwrap())
    }

    /// A store the 0.8 release wrote, with a line it could not parse in it,
    /// is read as it was; what this one appends the 0.8 release reads.
    #[test]
    fn a_store_written_by_the_old_release_is_read_and_stays_readable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let old = [
            line("A.md", 1000, "a1\n"),
            "not json\n".to_string(),
            line("B.md", 1500, "b \"q\"\n\ttab"),
            line("A.md", 2000, "a2 ünï\n"),
        ]
        .concat();
        std::fs::write(&file, &old).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.paths(), ["A.md", "B.md"]);
        let of: Vec<_> = store.of("A.md").into_iter().map(|s| s.data).collect();
        assert_eq!(of, ["a2 ünï\n", "a1\n"]);
        // A.md's last text is known, so the same text is not taken again.
        assert!(!store.snapshot("A.md", "a2 ünï\n", 9000, 0).unwrap());
        assert!(store.snapshot("A.md", "a3", 9000, 0).unwrap());
        assert_eq!(store.of("A.md")[0].data, "a3");
        // The old lines are untouched and the new one is the old format.
        let bytes = std::fs::read_to_string(&file).unwrap();
        assert!(bytes.starts_with(&old));
        assert_eq!(old_reader(&file), store.all());
        assert_eq!(old_reader(&file).len(), 4);
    }

    /// A crash mid-append leaves a last line cut short: it is skipped, and
    /// the next snapshot is a line of its own, which both releases read.
    #[test]
    fn a_line_cut_short_is_skipped_and_the_next_append_starts_afresh() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let whole = line("A.md", 1000, "a1");
        let cut = &line("B.md", 2000, "b1")[..15];
        std::fs::write(&file, format!("{whole}{cut}")).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.paths(), ["A.md"]);
        assert!(store.snapshot("B.md", "b2", 3000, 0).unwrap());
        assert_eq!(store.paths(), ["A.md", "B.md"]);
        assert_eq!(store.of("B.md")[0].data, "b2");
        let read = old_reader(&file);
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].data, "b2");
        // Pruning keeps both and drops nothing that parsed.
        assert_eq!(store.prune(3000, 10_000).unwrap(), 0);
        assert_eq!(store.prune(3000, 1_500).unwrap(), 1);
        assert_eq!(
            old_reader(&file),
            [Snapshot {
                path: "B.md".into(),
                ts: 3000,
                data: "b2".into()
            }]
        );
    }

    /// Two stores on one file, as two running Scorias on one vault: each
    /// sees what the other appends, a prune by one loses none of the
    /// other's snapshots, and a clear by one empties the other.
    #[test]
    fn a_second_store_on_the_same_file_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let mut one = SnapshotStore::at(Some(file.clone()));
        let mut two = SnapshotStore::at(Some(file.clone()));
        assert!(one.snapshot("A.md", "a1", 1000, 0).unwrap());
        assert!(one.snapshot("B.md", "b1", 1000, 0).unwrap());
        assert_eq!(two.paths(), ["A.md", "B.md"]);
        assert!(two.snapshot("C.md", "c1", 5000, 0).unwrap());
        assert!(two.snapshot("A.md", "a2", 5000, 0).unwrap());
        // One has its index; it reads the lines two added.
        assert_eq!(one.paths(), ["A.md", "B.md", "C.md"]);
        let of: Vec<_> = one.of("A.md").into_iter().map(|s| s.data).collect();
        assert_eq!(of, ["a2", "a1"]);
        // Two's text is A.md's last: one does not take it again.
        assert!(!one.snapshot("A.md", "a2", 9000, 0).unwrap());
        // Two prunes (a new file under the same name); one notices.
        assert_eq!(two.prune(6000, 2000).unwrap(), 2);
        assert_eq!(one.paths(), ["A.md", "C.md"]);
        assert_eq!(one.of("A.md").len(), 1);
        assert!(one.snapshot("B.md", "b2", 7000, 0).unwrap());
        assert_eq!(two.of("B.md")[0].data, "b2");
        // Lines appended after a store's index was read survive its prune.
        let mut three = SnapshotStore::at(Some(file.clone()));
        assert_eq!(three.paths().len(), 3);
        one.snapshot("D.md", "d1", 8000, 0).unwrap();
        assert_eq!(three.prune(8000, 2500).unwrap(), 2);
        assert_eq!(
            old_reader(&file)
                .iter()
                .map(|s| s.path.as_str())
                .collect::<Vec<_>>(),
            ["B.md", "D.md"]
        );
        assert_eq!(one.paths(), ["B.md", "D.md"]);
        assert_eq!(two.of("D.md")[0].data, "d1");
        two.clear().unwrap();
        assert!(one.paths().is_empty());
        assert!(one.snapshot("D.md", "d1", 9000, 0).unwrap());
    }

    /// A store kept by this release is read by the 0.8 release's reader,
    /// pruned or not, and one it rewrote is read back here.
    #[test]
    fn a_pruned_store_is_the_old_format_both_ways() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let mut store = SnapshotStore::at(Some(file.clone()));
        for i in 0..20 {
            store
                .snapshot(
                    &format!("N{}.md", i % 3),
                    &format!("text {i}\n\"x\""),
                    i * 100,
                    0,
                )
                .unwrap();
        }
        assert_eq!(store.prune(2000, 1000).unwrap(), 10);
        assert_eq!(old_reader(&file), store.all());
        assert_eq!(store.all().len(), 10);
        // The old release rewrites it its own way (as its prune did).
        let text: String = old_reader(&file)
            .iter()
            .filter(|s| s.ts >= 1500)
            .map(|s| format!("{}\n", serde_json::to_string(s).unwrap()))
            .collect();
        std::fs::write(&file, text).unwrap();
        let of: Vec<_> = store.of("N1.md").into_iter().map(|s| s.ts).collect();
        assert_eq!(of, [1900, 1600]);
        assert_eq!(store.prune(10_000, 1).unwrap(), 5);
        assert!(!file.exists());
        assert!(store.paths().is_empty());
    }

    /// Runs `change` once, at `point`, the first time the store gets there.
    fn at_point(store: &mut SnapshotStore, point: Point, change: impl FnOnce() + Send + 'static) {
        let mut change = Some(change);
        store.hook = Hook(Some(Box::new(move |p| {
            if p == point {
                if let Some(change) = change.take() {
                    change();
                }
            }
        })));
    }

    /// `text` put in place of `file` as a pruning store does: a new file
    /// renamed over it.
    fn replace(file: &Path, text: &str) {
        let tmp = file.with_extension("other");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, file).unwrap();
    }

    /// An older Scoria (which takes no lock) appends while the prune copies:
    /// its line is copied too, and the prune still drops what it should.
    #[test]
    fn a_prune_keeps_a_line_appended_after_its_index_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        std::fs::write(
            &file,
            [line("A.md", 0, "a"), line("B.md", 1000, "b")].concat(),
        )
        .unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        let other = file.clone();
        at_point(&mut store, Point::Copy, move || {
            append(&other, line("C.md", 1500, "c").as_bytes()).unwrap();
        });
        assert_eq!(store.prune(2000, 1500).unwrap(), 1);
        let paths: Vec<_> = old_reader(&file).into_iter().map(|s| s.path).collect();
        assert_eq!(paths, ["B.md", "C.md"]);
        assert_eq!(store.paths(), ["B.md", "C.md"]);
    }

    /// The file was replaced between the index and the copy (an older
    /// Scoria pruned or cleared it and wrote more): the prune copies
    /// nothing from offsets that are no longer the lines it read, and
    /// leaves the new file as it is.
    #[test]
    fn a_prune_leaves_a_file_replaced_before_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        std::fs::write(
            &file,
            [line("A.md", 0, "a"), line("B.md", 1000, "b")].concat(),
        )
        .unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        let newer: String = (0..6)
            .map(|i| line("New.md", 1900 + i, "new text"))
            .collect();
        let (other, text) = (file.clone(), newer.clone());
        at_point(&mut store, Point::Copy, move || replace(&other, &text));
        assert_eq!(store.prune(2000, 1500).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
        assert_eq!(store.paths(), ["New.md"]);
    }

    /// The file changed while the copy was made, by a store that takes no
    /// lock: cleared and written again, or appended to. Nothing is renamed
    /// over it and nothing it holds is lost.
    #[test]
    fn a_prune_renames_nothing_over_a_file_changed_during_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let old = [line("A.md", 0, "a"), line("B.md", 1000, "b")].concat();
        std::fs::write(&file, &old).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        let other = file.clone();
        at_point(&mut store, Point::Rename, move || {
            std::fs::remove_file(&other).unwrap();
            append(&other, line("New.md", 1900, "n").as_bytes()).unwrap();
        });
        assert_eq!(store.prune(2000, 1500).unwrap(), 0);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            line("New.md", 1900, "n")
        );
        assert_eq!(store.paths(), ["New.md"]);

        std::fs::write(&file, &old).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        let other = file.clone();
        at_point(&mut store, Point::Rename, move || {
            append(&other, line("C.md", 1900, "c").as_bytes()).unwrap();
        });
        assert_eq!(store.prune(2000, 1500).unwrap(), 0);
        assert_eq!(old_reader(&file).len(), 3);
        // Asked again, it prunes.
        assert_eq!(store.prune(2000, 1500).unwrap(), 1);
        let paths: Vec<_> = old_reader(&file).into_iter().map(|s| s.path).collect();
        assert_eq!(paths, ["B.md", "C.md"]);
    }

    /// The file changed between the index and the reading of a file's
    /// lines: each line is checked against the index, and the index is read
    /// again rather than a wrong snapshot shown.
    #[test]
    fn lines_moved_under_the_index_are_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let (a, b) = (line("A.md", 1000, "aaaa"), line("B.md", 2000, "bbbb"));
        assert_eq!(a.len(), b.len());
        std::fs::write(&file, format!("{a}{b}")).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.paths(), ["A.md", "B.md"]);
        let other = file.clone();
        let swapped = format!("{b}{a}");
        at_point(&mut store, Point::Read, move || {
            std::fs::write(&other, swapped).unwrap();
        });
        let of: Vec<_> = store.of("A.md").into_iter().map(|s| s.data).collect();
        assert_eq!(of, ["aaaa"]);
        assert_eq!(store.of("B.md")[0].data, "bbbb");
    }

    /// A whole record with no newline after it is shown, and the next
    /// append keeps it.
    #[test]
    fn a_last_record_with_no_newline_is_shown() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let b = line("B.md", 2000, "b1");
        std::fs::write(
            &file,
            format!("{}{}", line("A.md", 1000, "a1"), b.trim_end()),
        )
        .unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.paths(), ["A.md", "B.md"]);
        assert_eq!(store.of("B.md")[0].data, "b1");
        // It is B.md's last text: not taken again.
        assert!(!store.snapshot("B.md", "b1", 9000, 0).unwrap());
        assert!(store.snapshot("C.md", "c1", 9000, 0).unwrap());
        assert_eq!(store.paths(), ["A.md", "B.md", "C.md"]);
        assert_eq!(store.of("B.md").len(), 1);
        assert_eq!(old_reader(&file).len(), 3);
    }

    /// The lock, held as another Scoria's store holds it while it prunes.
    fn held(file: &Path) -> File {
        match lock(file, std::time::Duration::ZERO) {
            Lock::Held(f) => f,
            _ => panic!("no lock in a temporary folder"),
        }
    }

    /// While another store holds the lock for a moment (a prune of another
    /// Scoria), an append waits for it.
    #[test]
    fn an_append_waits_for_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let lock = held(&file);
        let other = file.clone();
        let writer = std::thread::spawn(move || {
            SnapshotStore::at(Some(other))
                .snapshot("A.md", "a", 1000, 0)
                .unwrap()
        });
        std::thread::sleep(APPEND_PATIENCE / 5);
        assert!(!file.exists());
        drop(lock);
        assert!(writer.join().unwrap());
        assert_eq!(old_reader(&file).len(), 1);
    }

    /// A lock kept past the patience (a holder stopped half way, a share
    /// that stopped answering) parks nothing: an append goes on without it,
    /// a prune is left for another time, a clear says it could not.
    #[test]
    fn a_lock_kept_too_long_parks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        std::fs::write(
            &file,
            [line("A.md", 0, "a"), line("B.md", 1000, "b")].concat(),
        )
        .unwrap();
        let lock = held(&file);
        let mut store = SnapshotStore::at(Some(file.clone()));

        let started = std::time::Instant::now();
        assert!(store.snapshot("C.md", "c", 2000, 0).unwrap());
        assert!(started.elapsed() >= APPEND_PATIENCE);
        assert_eq!(old_reader(&file).len(), 3);

        let started = std::time::Instant::now();
        assert_eq!(store.prune(2000, 1500).unwrap(), 0);
        assert!(started.elapsed() >= PRUNE_PATIENCE);
        assert_eq!(old_reader(&file).len(), 3);

        let started = std::time::Instant::now();
        assert!(store.clear().is_err());
        assert!(started.elapsed() >= CLEAR_PATIENCE);
        assert_eq!(old_reader(&file).len(), 3);

        drop(lock);
        assert_eq!(store.prune(2000, 1500).unwrap(), 1);
        store.clear().unwrap();
        assert!(!file.exists());
    }

    /// An older Scoria appended a snapshot straight onto a line a crash had
    /// cut after a whole record: both records are shown, and a prune makes
    /// each a line of its own.
    #[test]
    fn two_records_on_one_line_are_both_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let (a, b, c) = (
            line("A.md", 0, "a"),
            line("B.md", 1000, "b"),
            line("C.md", 1500, "c"),
        );
        let d = b.trim_end().replace("B.md", "D.md");
        std::fs::write(&file, format!("{a}{d}{b}{c}")).unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.paths(), ["A.md", "B.md", "C.md", "D.md"]);
        assert_eq!(store.of("D.md")[0].data, "b");
        assert_eq!(store.of("B.md")[0].data, "b");
        // The old release reads neither of the two.
        assert_eq!(old_reader(&file).len(), 2);
        assert_eq!(store.prune(2000, 1500).unwrap(), 1);
        let paths: Vec<_> = old_reader(&file).into_iter().map(|s| s.path).collect();
        assert_eq!(paths, ["D.md", "B.md", "C.md"]);
        assert_eq!(store.paths(), ["B.md", "C.md", "D.md"]);
    }

    /// Two prunes never share a temporary file, and one left by a prune
    /// that died is swept by the next.
    #[test]
    fn a_prune_takes_a_temporary_file_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("v.jsonl");
        let (one, _f1) = temp_beside(&file).unwrap();
        let (two, _f2) = temp_beside(&file).unwrap();
        assert_ne!(one, two);
        let unrelated = dir.path().join(".w.jsonl.1-1.scoria-tmp");
        std::fs::write(&unrelated, "").unwrap();
        std::fs::write(
            &file,
            [line("A.md", 0, "a"), line("B.md", 1000, "b")].concat(),
        )
        .unwrap();
        let mut store = SnapshotStore::at(Some(file.clone()));
        assert_eq!(store.prune(2000, 1500).unwrap(), 1);
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".scoria-tmp"))
            .collect();
        assert_eq!(left, [".w.jsonl.1-1.scoria-tmp"]);
    }

    #[test]
    fn the_store_is_outside_the_vault() {
        let vault = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        let store = SnapshotStore::in_config(Some(config.path().to_path_buf()), vault.path());
        let file = store.file().unwrap();
        assert!(file.starts_with(config.path().join("file-recovery")));
        assert!(!file.starts_with(vault.path()));
    }

    #[test]
    fn diff_lines_marks_what_changed() {
        assert_eq!(
            diff_lines("a\nb\nc\n", "a\nc\nd\n"),
            vec![
                DiffLine::Same("a".into()),
                DiffLine::Removed("b".into()),
                DiffLine::Same("c".into()),
                DiffLine::Added("d".into()),
            ]
        );
    }

    /// `L1`..`Ln`, one a line, the file's text with its final newline.
    fn numbered(n: usize, changed: &[usize]) -> String {
        (1..=n)
            .map(|i| {
                if changed.contains(&i) {
                    format!("L{i} changed\n")
                } else {
                    format!("L{i}\n")
                }
            })
            .collect()
    }

    /// The rows as `recovery-diff.mjs` wrote Obsidian's down: ` ` before an
    /// unchanged line, `-` a removed one, `+` an added one, and a fold row's
    /// text in brackets.
    fn drawn(old: &str, new: &str, unfolded: &HashSet<usize>) -> String {
        fold_unchanged(&diff_lines(old, new), unfolded)
            .iter()
            .map(|row| match row {
                DiffRow::Line(DiffLine::Same(l)) => format!(" {l}"),
                DiffRow::Line(DiffLine::Removed(l)) => format!("-{l}"),
                DiffRow::Line(DiffLine::Added(l)) => format!("+{l}"),
                DiffRow::Folded { count, .. } => format!("~[{}]", fold_label(*count)),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Every expected string is the row list Obsidian 1.15.1 drew for the
    /// same two texts (`tools/obsidian-probe/recovery-diff.mjs`, D37 of the
    /// Parity gate's day 3), for the cases whose changes are whole lines.
    #[test]
    fn show_changes_folds_unchanged_lines_as_obsidian_does() {
        let none = HashSet::new();
        let case =
            |n: usize, changed: &[usize]| drawn(&numbered(n, &[]), &numbered(n, changed), &none);
        assert_eq!(
            case(30, &[15]),
            "~[11 lines folded]  L12  L13  L14 -L15 +L15 changed  L16  L17  L18 ~[12 lines folded]"
        );
        assert_eq!(
            case(30, &[1]),
            "-L1 +L1 changed  L2  L3  L4 ~[26 lines folded]"
        );
        assert_eq!(
            case(30, &[30]),
            "~[26 lines folded]  L27  L28  L29 -L30 +L30 changed"
        );
        // The start and the end: a run of five is shown, one of six folds
        // three.
        assert_eq!(
            case(12, &[6]),
            " L1  L2  L3  L4  L5 -L6 +L6 changed  L7  L8  L9 ~[3 lines folded]"
        );
        assert_eq!(
            case(12, &[7]),
            "~[3 lines folded]  L4  L5  L6 -L7 +L7 changed  L8  L9  L10  L11  L12"
        );
        assert_eq!(
            case(12, &[2]),
            " L1 -L2 +L2 changed  L3  L4  L5 ~[7 lines folded]"
        );
        assert_eq!(case(3, &[2]), " L1 -L2 +L2 changed  L3");
        // Between two changes: ten lines are shown, eleven fold five.
        assert_eq!(
            case(40, &[8, 19]),
            "~[4 lines folded]  L5  L6  L7 -L8 +L8 changed  L9  L10  L11  L12  L13  L14  L15  L16  L17  L18 -L19 +L19 changed  L20  L21  L22 ~[18 lines folded]"
        );
        assert_eq!(
            case(40, &[8, 20]),
            "~[4 lines folded]  L5  L6  L7 -L8 +L8 changed  L9  L10  L11 ~[5 lines folded]  L17  L18  L19 -L20 +L20 changed  L21  L22  L23 ~[17 lines folded]"
        );
        assert_eq!(
            case(30, &[8, 13]),
            "~[4 lines folded]  L5  L6  L7 -L8 +L8 changed  L9  L10  L11  L12 -L13 +L13 changed  L14  L15  L16 ~[14 lines folded]"
        );
        // Nothing changed: nothing is folded.
        assert!(!drawn(&numbered(20, &[]), &numbered(20, &[]), &none).contains('~'));
    }

    /// A click opens one fold and leaves the others, as Obsidian's did.
    #[test]
    fn an_unfolded_run_is_shown_whole() {
        let lines = diff_lines(&numbered(30, &[]), &numbered(30, &[15]));
        let rows = fold_unchanged(&lines, &HashSet::new());
        assert_eq!(
            rows[0],
            DiffRow::Folded {
                start: 0,
                count: 11
            }
        );
        let open: HashSet<usize> = [0].into();
        let rows = fold_unchanged(&lines, &open);
        assert_eq!(rows[0], DiffRow::Line(DiffLine::Same("L1".into())));
        assert_eq!(rows.len(), 14 + 2 + 3 + 1);
        assert!(matches!(
            rows.last(),
            Some(DiffRow::Folded { count: 12, .. })
        ));
        let both: HashSet<usize> = [0, 19].into();
        assert_eq!(fold_unchanged(&lines, &both).len(), 31);
    }

    #[test]
    fn time_ago_reads_like_moment() {
        assert_eq!(time_ago(0, 3_000), "a few seconds ago");
        assert_eq!(time_ago(0, 60_000), "a minute ago");
        assert_eq!(time_ago(0, 10 * MIN), "10 minutes ago");
        assert_eq!(time_ago(0, 60 * MIN), "an hour ago");
        assert_eq!(time_ago(0, 5 * 60 * MIN), "5 hours ago");
        assert_eq!(time_ago(0, 24 * 60 * MIN), "a day ago");
        assert_eq!(time_ago(0, 3 * 24 * 60 * MIN), "3 days ago");
    }
}
