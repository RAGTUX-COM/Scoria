//! A vault is a plain folder. This crate opens one, enumerates its files, and
//! reads `.obsidian` configuration without ever owning data outside the folder.

pub mod attachments;
mod config_merge;
pub mod git_consent;
pub mod ops;
pub mod recovery;
pub mod registry;
pub mod restricted;
#[cfg(any(target_os = "macos", windows))]
mod system_trash;
pub mod unique;

pub use ops::{OpError, TrashOption};
pub use registry::{VaultEntry, VaultRegistry};
use scoria_cache::LinkResolver;
use scoria_formats::bookmarks::Bookmarks;
use scoria_formats::config::{
    AppConfig, AppearanceConfig, BacklinkConfig, CanvasConfig, CommandPaletteConfig,
    CommunityPlugins, CorePlugins, DailyNotesConfig, FileRecoveryConfig, GraphConfig, Hotkeys,
    NoteComposerConfig, PagePreviewConfig, PluginManifest, PropertyTypes, SwitcherConfig,
    TemplatesConfig, ThemeManifest, WebviewerConfig, ZkPrefixerConfig, DEFAULT_CONFIG_DIR,
};
use scoria_formats::workspaces::Workspaces;
use scoria_formats::FileKind;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("vault path is not a directory: {0}")]
    NotADirectory(PathBuf),
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{0} is not a path inside the vault")]
    OutsideVault(String),
    #[error("{0} is a symbolic link; the vault folder is the only place Scoria writes")]
    Symlink(PathBuf),
    /// A config file on disk that nothing can parse. Writing it would
    /// replace every key it holds with the handful Scoria models, so the
    /// write is refused and the bytes are left alone.
    #[error("{0} is not valid JSON; Scoria will not overwrite it")]
    Unparseable(PathBuf),
}

/// One file in the vault. `path` is vault-relative with `/` separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultFile {
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    /// Milliseconds since the Unix epoch, like Obsidian's `TFile.stat.mtime`:
    /// the link suggester orders an empty query by it, newest first. Zero
    /// when the filesystem does not say.
    pub mtime: u64,
    /// Creation time in the same units, like `TFile.stat.ctime`: the Files
    /// view's two "Created time" orders sort by it. The modification time
    /// stands in on a filesystem that keeps no birth time.
    pub ctime: u64,
}

/// A file's modification and creation times in milliseconds since the Unix
/// epoch, from what its metadata's `modified()` and `created()` answered: the
/// scan reads walkdir's `Metadata` and a refresh `std::fs`'s, and the two
/// types share no trait. A modification time the filesystem does not say is
/// zero, and the modification time stands in for a birth time it does not
/// record.
fn times_ms(
    modified: std::io::Result<std::time::SystemTime>,
    created: std::io::Result<std::time::SystemTime>,
) -> (u64, u64) {
    let epoch_ms = |time: std::io::Result<std::time::SystemTime>| {
        time.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
    };
    let mtime = epoch_ms(modified).unwrap_or(0);
    (mtime, epoch_ms(created).unwrap_or(mtime))
}

/// What [`Vault::refresh_path`] found; paths are vault-relative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileChange {
    Added(String),
    Modified(String),
    Removed(String),
}

impl FileChange {
    pub fn path(&self) -> &str {
        match self {
            FileChange::Added(p) | FileChange::Modified(p) | FileChange::Removed(p) => p,
        }
    }
}

/// Writes a file whole without following a symbolic link in its place: on
/// Unix the file is opened with `O_NOFOLLOW`, so a link swapped in between
/// the path check and the write still cannot redirect it. Elsewhere a link
/// needs privileges to make and the path check alone stands.
///
/// The bytes are handed to the system and not waited for: this is behind
/// writes of many files at once (a rename's links), which a wait each would
/// make slow. What must not be lost goes through [`write_no_follow_synced`].
pub fn write_no_follow(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(path, bytes, None)
}

/// [`write_no_follow`], and the bytes are in the file when it answers
/// (`fdatasync`): a disk that is full only once the blocks are allotted, or
/// a network share that says so only as the file is closed, fails here and
/// not unseen afterwards. For a person's own edits, one file at a save. It
/// costs 3 to 9 ms on a local disk where the plain write takes 0.2
/// ([[Development#Unsaved canvas and base edits, 2026-12-24]], "Saves that fail").
pub fn write_no_follow_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(path, bytes, Some(&|file| file.sync_data()))
}

/// Writes a file that must be new: it is made only if nothing has the name
/// at the moment of the open (`O_CREAT | O_EXCL`, which no link at the name
/// gets through either, broken or not), and otherwise the answer is
/// [`std::io::ErrorKind::AlreadyExists`] and nothing is touched. A check that
/// the name is free followed by [`write_no_follow`] would empty a file
/// another program (a sync tool) put there in between. A write that fails
/// half way (a full disk) takes the file away again. Not waited for, like
/// [`write_no_follow`].
pub fn write_new_no_follow(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _writing = Writing::start();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    let written = file.write_all(bytes);
    if written.is_err() {
        drop(file);
        std::fs::remove_file(path).ok();
    }
    written
}

/// Renames `from` to `to` only if nothing is at `to` at the moment of the
/// rename, where the system can say so in one call: `renameat2` with
/// `RENAME_NOREPLACE` on Linux, `renamex_np` with `RENAME_EXCL` on macOS.
/// Something there is [`std::io::ErrorKind::AlreadyExists`], and nothing
/// moves. Where the call is missing or refused as unknown (a Linux kernel
/// before 3.15, a file system that does not take the flag), and on Windows
/// and the rest, this is [`std::fs::rename`], which replaces: the caller's
/// own check that `to` is free is all there is then.
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| {
            std::ffi::CString::new(p.as_os_str().as_bytes())
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
        };
        let (old, new) = (c(from)?, c(to)?);
        // On Linux the system call and not glibc's wrapper, which an older
        // glibc lacks: a kernel without it answers ENOSYS.
        #[cfg(target_os = "linux")]
        let answer = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                old.as_ptr(),
                libc::AT_FDCWD,
                new.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        #[cfg(target_os = "macos")]
        let answer = unsafe { libc::renamex_np(old.as_ptr(), new.as_ptr(), libc::RENAME_EXCL) };
        if answer == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        // ENOTSUP is EOPNOTSUPP on Linux and its own number on macOS.
        let unknown = [libc::ENOSYS, libc::EINVAL, libc::EOPNOTSUPP, libc::ENOTSUP];
        if !err.raw_os_error().is_some_and(|n| unknown.contains(&n)) {
            return Err(err);
        }
    }
    std::fs::rename(from, to)
}

/// Whether a failed sync says only that this kind of file has none (a pipe,
/// some network and FUSE mounts): the write itself went through. Taken for
/// a failure, such a mount would refuse every save and put the old bytes
/// back each time, so the answers known to mean "no such call here" are
/// asked by number too where the standard library gives them no kind:
/// `ENOTTY` (macOS's `F_FULLFSYNC` on a file system without it), and on
/// Windows `ERROR_INVALID_FUNCTION` and `ERROR_NOT_SUPPORTED`, which
/// `FlushFileBuffers` answers on some redirectors.
fn no_sync_here(err: &std::io::Error) -> bool {
    use std::io::ErrorKind::{InvalidInput, Unsupported};
    #[cfg(unix)]
    let by_number: &[i32] = &[libc::ENOTTY];
    #[cfg(windows)]
    let by_number: &[i32] = &[1, 50];
    #[cfg(not(any(unix, windows)))]
    let by_number: &[i32] = &[];
    matches!(err.kind(), InvalidInput | Unsupported)
        || err.raw_os_error().is_some_and(|n| by_number.contains(&n))
}

/// How many [`write_whole`]s are between emptying a file and its last byte.
static WRITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether a file of the vault is being written at this moment, on any
/// thread: the process must not be ended now by anything that can wait, or
/// the file is left cut short.
pub fn write_in_flight() -> bool {
    WRITING.load(std::sync::atomic::Ordering::SeqCst) > 0
}

/// One write under way, counted until it is dropped.
struct Writing;

impl Writing {
    fn start() -> Writing {
        WRITING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Writing
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// How [`write_whole`] waits for the bytes, when it does: the file's own
/// `sync_data`, or a test's stand-in that fails.
type Sync<'a> = &'a dyn Fn(&std::fs::File) -> std::io::Result<()>;

fn write_whole(path: &Path, bytes: &[u8], sync: Option<Sync>) -> std::io::Result<()> {
    use std::io::Write;
    let _writing = Writing::start();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    // Opening it empties it. When the new bytes do not fit then (a full
    // disk), what is left is half of them, which is worse than no save: the
    // old ones, whose room was just given back, go in again.
    let there = std::fs::symlink_metadata(path);
    let new = there.is_err();
    let old = there
        .is_ok_and(|m| m.is_file())
        .then(|| std::fs::read(path));
    let mut file = options.open(path)?;
    let synced = |file: &std::fs::File| match sync.map_or(Ok(()), |sync| sync(file)) {
        Err(err) if !no_sync_here(&err) => Err(err),
        _ => Ok(()),
    };
    let written = file.write_all(bytes);
    // A sync that fails is a write that failed: the old bytes go back too.
    let written = written.and_then(|()| synced(&file));
    if written.is_err() {
        use std::io::Seek;
        if let Some(Ok(old)) = old {
            file.set_len(0).ok();
            file.rewind().ok();
            file.write_all(&old).ok();
            if sync.is_some() {
                file.sync_data().ok();
            }
        } else if new {
            std::fs::remove_file(path).ok();
        }
    }
    written
}

/// What the name of a config file's temporary file ends in
/// ([`write_config_file`]): no config file, snippet or theme has it, and
/// the name starts with a dot.
pub(crate) const CONFIG_TEMP_SUFFIX: &str = ".scoria-tmp";

/// Counts the temporary files of this process, so two writes of one file
/// at once take two names.
pub(crate) static CONFIG_TEMPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The process id in `name` when it is a temporary file of
/// [`write_config_file`], Scoria's own: `.<file>.<pid>-<n>.scoria-tmp`,
/// both numbers in digits. Nothing else is ever removed as one, so a file
/// somebody named `.notes.scoria-tmp` stays.
pub(crate) fn config_temp_pid(name: &str) -> Option<u32> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (file, numbers) = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(CONFIG_TEMP_SUFFIX))
        .and_then(|name| name.rsplit_once('.'))?;
    let (pid, n) = numbers.split_once('-')?;
    if file.is_empty() || !digits(pid) || !digits(n) {
        return None;
    }
    // A number too long for a process id is still Scoria's name.
    Some(pid.parse().unwrap_or(u32::MAX))
}

/// What [`write_by_rename`] answers when its own temporary file was gone
/// at the rename: somebody removed it (another Scoria's sweep of stale
/// temporary files), which is no reason to write in place.
#[derive(Debug)]
struct TempGone;

impl std::fmt::Display for TempGone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the temporary file was removed before the rename")
    }
}

impl std::error::Error for TempGone {}

fn is_temp_gone(err: &std::io::Error) -> bool {
    err.get_ref().is_some_and(|inner| inner.is::<TempGone>())
}

/// Writes a config file so that a reader, or whatever is left after the
/// process is killed half way, is the old file or the new one and never a
/// cut one: the bytes go to a temporary file in the same folder, are waited
/// for (`fdatasync`), and the file is renamed over `path`; the folder is
/// then synced where the platform has that (not for `workspace.json`,
/// [`Vault::write_workspace_json`]). Obsidian writes these files in
/// place ([[Specification#Observed a config file changed by another program, Obsidian 1.15.1]]);
/// this is a deliberate difference. Notes, canvases, bases and attachments
/// are not written this way: their inode is theirs to keep.
///
/// The new file takes the old one's permission bits, its group (and its
/// owner where the process may give files away), and on Linux its extended
/// attributes, an access control list among them. Where a rename cannot
/// be what the write is, the file is written in place as before
/// ([`write_no_follow`]) and that write's answer is the answer: a folder
/// that takes no new file, a file with a second hard link, or an owner,
/// group or attribute the new file cannot be given
/// (a rename would part them), anything that is not a regular file (a
/// symbolic link is refused as before, a pipe is written into), a rename
/// the system refuses. A file that cannot be opened for writing is refused
/// with the error the write in place gave: a rename asks the folder and
/// not the file, and a read-only config file stays one.
///
/// The first write of a process that is made in place although the file is
/// a regular one says so once on standard error, with the reason: nothing
/// is wrong with such a write, but it is no longer one a kill cannot cut.
///
/// [`write_in_flight`] holds from before the temporary file is made until
/// the rename is done.
pub fn write_config_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_config_file_with(path, bytes, &|file| file.sync_data(), None, true).map(|_| ())
}

/// [`write_config_file`] for a file whose bytes were read as `was` (`None`
/// inside for no file; `None` outside asks nothing) and the new ones made
/// from them: when the file is no
/// longer those bytes at the moment of the rename, because another program
/// wrote it while the temporary file was being written and waited for,
/// nothing is written and the answer is `false`, for the caller to read
/// the file and make its bytes again. Without this the rename would put
/// bytes made from the older file over the newer one, in a window as long
/// as the sync (10 ms on some disks) where the write in place had one of
/// microseconds.
///
/// `sync_folder` is whether the folder is synced after the rename. Without
/// it a power cut may bring the old file back, whole and never a cut one,
/// since the new file's bytes were waited for before the rename: right for
/// the layout, which is written a second after every change on the main
/// thread and loses at most that change, and half the wait (5 ms of 10 on
/// ext4).
fn write_config_file_if_still(
    path: &Path,
    bytes: &[u8],
    was: Option<Option<&[u8]>>,
    sync_folder: bool,
) -> std::io::Result<bool> {
    write_config_file_with(path, bytes, &|file| file.sync_data(), was, sync_folder)
}

#[cfg(test)]
thread_local! {
    /// How many times this thread synced a folder after a rename: what a
    /// test asks, since the sync leaves nothing behind to look at.
    static FOLDER_SYNCS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Says once per process that a config file was written in place, and why.
fn say_written_in_place(path: &Path, why: &dyn std::fmt::Display) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        eprintln!(
            "scoria: {} is written in place, not through a temporary file and a rename: {why} (said once)",
            path.display()
        );
    });
}

fn write_config_file_with(
    path: &Path,
    bytes: &[u8],
    sync: Sync,
    still: Option<Option<&[u8]>>,
    sync_folder: bool,
) -> std::io::Result<bool> {
    let in_place = |why: &dyn std::fmt::Display| {
        say_written_in_place(path, why);
        write_whole(path, bytes, None).map(|()| true)
    };
    let _writing = Writing::start();
    let old = match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return write_whole(path, bytes, None).map(|()| true),
        Ok(meta) => Some(meta),
        Err(_) => None,
    };
    if let Some(_old) = &old {
        // The file's own say, which a rename would not ask for.
        let mut options = std::fs::OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            options.custom_flags(libc::O_NOFOLLOW);
            if _old.nlink() > 1 {
                return in_place(&"the file has a second hard link");
            }
        }
        options.open(path)?;
    }
    // The write in place is for a folder or a file that cannot take the
    // rename. A temporary file that vanished before its rename says nothing
    // of either: it is made again once, and the second time the error is
    // the answer.
    let mut tries = 0;
    loop {
        match write_by_rename(path, bytes, old.as_ref(), sync, still, sync_folder) {
            Ok(written) => return Ok(written),
            Err(err) if is_temp_gone(&err) && tries == 0 => tries += 1,
            Err(err) if is_temp_gone(&err) => {
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, TempGone));
            }
            Err(err) => return in_place(&err),
        }
    }
}

/// The temporary file and the rename of [`write_config_file`]. On any
/// error the temporary file is gone again and `path` is as it was; so it
/// is, with `false` for an answer, when `path` no longer holds the bytes
/// `still` names.
fn write_by_rename(
    path: &Path,
    bytes: &[u8],
    old: Option<&std::fs::Metadata>,
    sync: Sync,
    still: Option<Option<&[u8]>>,
    sync_folder: bool,
) -> std::io::Result<bool> {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    let mut made = None;
    for _ in 0..8 {
        let n = CONFIG_TEMPS.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(
            ".{}.{}-{n}{CONFIG_TEMP_SUFFIX}",
            name.to_string_lossy(),
            std::process::id()
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        match options.open(&temp) {
            Ok(file) => {
                made = Some((temp, file));
                break;
            }
            // One an earlier process of this id left behind.
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }
    let Some((temp, mut file)) = made else {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    };
    let fill = |file: &mut std::fs::File| -> std::io::Result<()> {
        #[cfg(unix)]
        if let Some(old) = old {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let new = file.metadata()?;
            // The old file's group, which a folder with the set-group-id
            // bit or a file somebody gave to a shared group has apart from
            // the one new files get; its owner only root can give. Refused,
            // the write is the one in place, which keeps both. Before the
            // permission bits: a change of owner drops set-id bits.
            if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
                std::os::unix::fs::fchown(
                    &*file,
                    (new.uid() != old.uid()).then_some(old.uid()),
                    (new.gid() != old.gid()).then_some(old.gid()),
                )?;
            }
            #[cfg(target_os = "linux")]
            copy_extended_attributes(path, file)?;
            let mode = old.mode() & 0o7777;
            if file.metadata()?.mode() & 0o7777 != mode {
                file.set_permissions(std::fs::Permissions::from_mode(mode))?;
            }
        }
        #[cfg(not(unix))]
        let _ = old;
        file.write_all(bytes)?;
        match sync(file) {
            Err(err) if !no_sync_here(&err) => Err(err),
            _ => Ok(()),
        }
    };
    let written = fill(&mut file);
    drop(file);
    // Asked last, with only the rename to come.
    let changed = || still.is_some_and(|was| std::fs::read(path).ok().as_deref() != was);
    let done = written.and_then(|()| {
        if changed() {
            return Ok(false);
        }
        rename_over(&temp, path).map(|()| true).map_err(|err| {
            let gone = err.kind() == std::io::ErrorKind::NotFound
                && std::fs::symlink_metadata(&temp).is_err()
                && std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
            if gone {
                std::io::Error::new(std::io::ErrorKind::NotFound, TempGone)
            } else {
                err
            }
        })
    });
    if !matches!(done, Ok(true)) {
        std::fs::remove_file(&temp).ok();
        return done;
    }
    // The rename itself is in the folder: without this a power cut may
    // bring the old file back, whole. Not on Windows, where a folder
    // cannot be opened to be flushed, and not where the caller can do
    // without (the layout).
    #[cfg(unix)]
    if sync_folder {
        if let Ok(dir) = std::fs::File::open(dir) {
            dir.sync_all().ok();
        }
        #[cfg(test)]
        FOLDER_SYNCS.with(|n| n.set(n.get() + 1));
    }
    #[cfg(not(unix))]
    let _ = sync_folder;
    Ok(true)
}

/// Gives `new` the extended attributes of the file at `path`: an access
/// control list (`system.posix_acl_access`), a security label, and the
/// `user.` ones other programs keep on a file, all of which a new file
/// lacks and the write in place kept. One the new file already has with the
/// same value (a label or a list it took from the folder) is left, and one
/// it has that the old file has not is taken off it. An
/// error, of one that cannot be set as of anything else, makes the write
/// the one in place. A file system without them has none to give.
#[cfg(target_os = "linux")]
fn copy_extended_attributes(path: &Path, new: &std::fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let last = std::io::Error::last_os_error;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let fd = new.as_raw_fd();
    let mut names = vec![0u8; 1024];
    let len = loop {
        // SAFETY: `c_path` is a NUL-terminated string and `names` a buffer
        // of the length given; the call writes no more than that.
        let n =
            unsafe { libc::llistxattr(c_path.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
        match usize::try_from(n) {
            Ok(n) => break n,
            Err(_) => match last().raw_os_error() {
                Some(libc::ERANGE) => names.resize(names.len() * 4, 0),
                Some(libc::ENOTSUP | libc::ENOSYS) => return Ok(()),
                _ => return Err(last()),
            },
        }
    };
    let mut value = vec![0u8; 4096];
    let mut held = vec![0u8; 4096];
    for name in names[..len].split_inclusive(|b| *b == 0) {
        let name = name.as_ptr().cast::<libc::c_char>();
        let size = loop {
            // SAFETY: `name` points at a NUL-terminated name inside `names`,
            // and `value` is a buffer of the length given.
            let n = unsafe {
                libc::lgetxattr(
                    c_path.as_ptr(),
                    name,
                    value.as_mut_ptr().cast(),
                    value.len(),
                )
            };
            match usize::try_from(n) {
                Ok(n) => break n,
                Err(_) if last().raw_os_error() == Some(libc::ERANGE) => {
                    value.resize(value.len() * 4, 0);
                }
                Err(_) => return Err(last()),
            }
        };
        held.resize(held.len().max(size), 0);
        // SAFETY: as above, on the new file's descriptor.
        let has = unsafe { libc::fgetxattr(fd, name, held.as_mut_ptr().cast(), held.len()) };
        if usize::try_from(has).is_ok_and(|has| held[..has] == value[..size]) {
            continue;
        }
        // SAFETY: as above; `value` holds `size` bytes read just now.
        if unsafe { libc::fsetxattr(fd, name, value.as_ptr().cast(), size, 0) } != 0 {
            return Err(last());
        }
    }
    // And none the old file has not: in a folder with a default access
    // control list a new file is given one, which would let in whoever the
    // old file kept out.
    let mut theirs = vec![0u8; 4096];
    // SAFETY: `theirs` is a buffer of the length given.
    let n = unsafe { libc::flistxattr(fd, theirs.as_mut_ptr().cast(), theirs.len()) };
    let n = usize::try_from(n).map_err(|_| last())?;
    for name in theirs[..n].split_inclusive(|b| *b == 0) {
        let kept = names[..len]
            .split_inclusive(|b| *b == 0)
            .any(|old| old == name);
        // SAFETY: `name` is a NUL-terminated name inside `theirs`.
        if !kept && unsafe { libc::fremovexattr(fd, name.as_ptr().cast()) } != 0 {
            return Err(last());
        }
    }
    Ok(())
}

/// `temp` renamed over `path`, which may exist.
#[cfg(not(windows))]
pub(crate) fn rename_over(temp: &Path, path: &Path) -> std::io::Result<()> {
    std::fs::rename(temp, path)
}

/// `temp` renamed over `path`, which may exist (`std::fs::rename` replaces
/// on Windows too). Another program that has `path` open without sharing
/// its deletion (a virus scanner, a sync tool, an editor) makes the rename
/// fail for as long as it does, so it is tried again for a moment, 50 ms
/// in all; after that the caller writes in place, which such a program
/// usually allows.
#[cfg(windows)]
pub(crate) fn rename_over(temp: &Path, path: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(temp, path) {
            // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
            Err(err) if tries < 5 && matches!(err.raw_os_error(), Some(5 | 32 | 33)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// The name, in the config folder, of the copy [`Vault::write_workspace_json`]
/// keeps of a `workspace.json` that did not parse. A later one that differs
/// goes beside it as `workspace.json.unreadable.2` and on, up to
/// [`UNREADABLE_LAYOUTS`] copies.
pub const UNREADABLE_LAYOUT: &str = "workspace.json.unreadable";

/// How many copies of an unparseable `workspace.json` are kept: the first
/// stays for good, and past this many the last name is written over.
pub const UNREADABLE_LAYOUTS: usize = 5;

/// The name of the `n`th copy, counted from 1.
fn unreadable_layout_name(n: usize) -> String {
    if n <= 1 {
        UNREADABLE_LAYOUT.to_string()
    } else {
        format!("{UNREADABLE_LAYOUT}.{n}")
    }
}

#[derive(Debug)]
pub struct Vault {
    root: PathBuf,
    config_dir: String,
    files: Vec<VaultFile>,
    /// Every folder, vault-relative and sorted, empty ones included (the
    /// Files view shows them; the file list alone would not).
    folders: Vec<String>,
    /// The files and folders that came into the vault after it was opened
    /// (made, moved or renamed there, by Scoria or from outside), each with
    /// the turn it arrived on, counted up from 1: what puts it first in
    /// [`Vault::file_order`].
    arrived: HashMap<String, u64>,
    arrivals: u64,
    /// Each config file as Scoria last read or wrote it: what a write is
    /// compared with to tell whether another program changed the file.
    seen: Mutex<HashMap<String, SeenConfig>>,
}

/// One config file as Scoria last read or wrote it.
#[derive(Debug, Clone, Default, PartialEq)]
struct SeenConfig {
    /// The file's bytes then; `None` when there was no file.
    bytes: Option<Vec<u8>>,
    /// The value Scoria held then, as its type serializes it: what the
    /// next write's value is compared with to find what that write
    /// changes. `None` when nothing was read (no file, an empty one).
    held: Option<serde_json::Value>,
    /// The file holds changes of another program that `held` does not:
    /// a write merged around them and nothing has read the file since.
    behind: bool,
}

impl Vault {
    /// Opens a vault with the default `.obsidian` config directory.
    pub fn open(root: impl AsRef<Path>) -> Result<Vault, VaultError> {
        Vault::open_with_config_dir(root, DEFAULT_CONFIG_DIR)
    }

    pub fn open_with_config_dir(
        root: impl AsRef<Path>,
        config_dir: &str,
    ) -> Result<Vault, VaultError> {
        let root = root.as_ref().to_path_buf();
        if !root.is_dir() {
            return Err(VaultError::NotADirectory(root));
        }
        let mut vault = Vault {
            root,
            config_dir: config_dir.to_string(),
            files: Vec::new(),
            folders: Vec::new(),
            arrived: HashMap::new(),
            arrivals: 0,
            seen: Mutex::new(HashMap::new()),
        };
        vault.rescan()?;
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn config_dir(&self) -> &str {
        &self.config_dir
    }

    pub fn files(&self) -> &[VaultFile] {
        &self.files
    }

    /// Every folder in the vault (dot-folders excluded), sorted by path.
    pub fn folders(&self) -> &[String] {
        &self.folders
    }

    fn add_folder(&mut self, rel: &str) {
        if let Err(ix) = self.folders.binary_search_by(|f| f.as_str().cmp(rel)) {
            self.folders.insert(ix, rel.to_string());
            self.arrive(rel);
        }
    }

    /// Records `rel` as the newest arrival.
    fn arrive(&mut self, rel: &str) {
        self.arrivals += 1;
        self.arrived.insert(rel.to_string(), self.arrivals);
    }

    /// The arrival turns of `rel` and of everything under it, keyed by
    /// the path below `rel` (`""` for `rel` itself).
    fn arrivals_under(&self, rel: &str) -> HashMap<String, u64> {
        let prefix = format!("{rel}/");
        self.arrived
            .iter()
            .filter_map(|(path, turn)| {
                let below = if path == rel {
                    ""
                } else {
                    path.strip_prefix(&prefix)?
                };
                Some((below.to_string(), *turn))
            })
            .collect()
    }

    /// After `from` was renamed to `to`: what came along keeps the turn it
    /// had (none for what the vault was opened with), so a folder's files
    /// keep their order, and `to` itself is the newest arrival -- Obsidian
    /// moves the renamed item and only it.
    fn carry_arrivals(&mut self, to: &str, before: &HashMap<String, u64>) {
        let prefix = format!("{to}/");
        let moved: Vec<String> = self
            .arrived
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect();
        for path in moved {
            match before.get(&path[prefix.len()..]) {
                Some(turn) => {
                    self.arrived.insert(path, *turn);
                }
                None => {
                    self.arrived.remove(&path);
                }
            }
        }
        self.arrive(to);
    }

    /// Every file in the order Obsidian's `vault.getFiles()` gives them,
    /// which is the order its file pickers list them in with no query (the
    /// template file picker of Note composer, Unique note creator and Daily
    /// notes): the folder tree walked depth first from the root, each
    /// folder's children newest arrival first, then the ones the vault was
    /// opened with in descending byte order of their names, files and
    /// folders mixed. A file made, moved or renamed since therefore heads
    /// its own folder, not the list, and a renamed folder heads its parent
    /// with its files in the order they had. Observed on Obsidian 1.15.0,
    /// 2026-11-16 (`tools/obsidian-probe/new-folder-picker-order.mjs`).
    pub fn file_order(&self) -> Vec<&VaultFile> {
        enum Child<'a> {
            Folder(&'a str),
            File(usize),
        }
        /// A folder's child, with its arrival turn and its name.
        type Entry<'a> = (Option<u64>, &'a str, Child<'a>);
        let mut children: HashMap<&str, Vec<Entry>> = HashMap::new();
        let split = |path: &str| match path.rsplit_once('/') {
            Some((parent, name)) => (parent.len(), name.len()),
            None => (0, path.len()),
        };
        for folder in &self.folders {
            let (parent, name) = split(folder);
            children.entry(&folder[..parent]).or_default().push((
                self.arrived.get(folder.as_str()).copied(),
                &folder[folder.len() - name..],
                Child::Folder(folder),
            ));
        }
        for (ix, file) in self.files.iter().enumerate() {
            let (parent, name) = split(&file.path);
            children.entry(&file.path[..parent]).or_default().push((
                self.arrived.get(file.path.as_str()).copied(),
                &file.path[file.path.len() - name..],
                Child::File(ix),
            ));
        }
        for list in children.values_mut() {
            // Newest arrival first; the rest by name, descending.
            list.sort_by(|a, b| match (a.0, b.0) {
                (Some(x), Some(y)) => y.cmp(&x),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => b.1.cmp(a.1),
            });
        }
        let mut out = Vec::with_capacity(self.files.len());
        // Depth first, children in list order: push a folder's children in
        // reverse so the first comes off the stack first, and emit a file
        // as it comes off.
        let mut pending: Vec<&Child> = Vec::new();
        if let Some(root) = children.get("") {
            pending.extend(root.iter().rev().map(|c| &c.2));
        }
        while let Some(child) = pending.pop() {
            match child {
                Child::File(ix) => out.push(&self.files[*ix]),
                Child::Folder(path) => {
                    if let Some(list) = children.get(path) {
                        pending.extend(list.iter().rev().map(|c| &c.2));
                    }
                }
            }
        }
        out
    }

    /// Registers every folder above `rel` (a file or folder path).
    fn add_ancestors(&mut self, rel: &str) {
        let mut end = 0;
        while let Some(i) = rel[end..].find('/') {
            end += i;
            self.add_folder(&rel[..end]);
            end += 1;
        }
    }

    pub fn markdown_files(&self) -> impl Iterator<Item = &VaultFile> {
        self.files.iter().filter(|f| f.kind == FileKind::Markdown)
    }

    /// The note Random note's *Open random note* lands on for a given
    /// `roll`: one of the vault's Markdown files, `roll` reduced modulo
    /// their count, so a uniform roll is a uniform pick. `None` in a vault
    /// with no note. The candidates are the Markdown files and nothing else
    /// -- "Opens a random markdown file", Obsidian's own plugin list --
    /// which keeps canvases, bases, PDFs and images out. The active note is
    /// in the draw: in a vault of two notes, 20 runs from one of them kept
    /// it open 13 times (Obsidian 1.15.0, 2026-11-09, run `random2`).
    pub fn random_note(&self, roll: u64) -> Option<&VaultFile> {
        let count = self.markdown_files().count() as u64;
        if count == 0 {
            return None;
        }
        self.markdown_files().nth((roll % count) as usize)
    }

    /// Absolute path for a vault-relative path.
    pub fn absolute(&self, rel: &str) -> PathBuf {
        self.root
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    /// The absolute path a write to `rel` may go to. The vault folder is the
    /// only place Scoria writes, so this refuses what would reach outside
    /// it: a `..` or an absolute path, and a symbolic link anywhere along
    /// the way — a link inside the vault pointing at `~/.ssh` must not turn
    /// a note save into a write there. Every write in the workspace goes
    /// through here (and [`write_no_follow`]), reads do not.
    pub fn write_path(&self, rel: &str) -> Result<PathBuf, VaultError> {
        self.checked_path(rel, false)
    }

    /// Like [`Vault::write_path`] for an entry that is moved or removed as a
    /// whole: the entry itself may be a link, since renaming or deleting a
    /// link touches the link and never what it points at; its ancestors
    /// may not.
    pub fn entry_path(&self, rel: &str) -> Result<PathBuf, VaultError> {
        self.checked_path(rel, true)
    }

    fn checked_path(&self, rel: &str, leaf_may_link: bool) -> Result<PathBuf, VaultError> {
        Self::checked_path_under(&self.root, rel, leaf_may_link)
    }

    /// [`Vault::write_path`] of the vault at `root`, for a write made with
    /// no `Vault` at hand ([`Vault::write_copy_under`]).
    pub(crate) fn checked_path_under(
        root: &Path,
        rel: &str,
        leaf_may_link: bool,
    ) -> Result<PathBuf, VaultError> {
        let mut absolute = root.to_path_buf();
        let mut parts = Vec::new();
        for component in Path::new(rel).components() {
            match component {
                std::path::Component::Normal(part) => parts.push(part.to_os_string()),
                std::path::Component::CurDir => {}
                _ => return Err(VaultError::OutsideVault(rel.to_string())),
            }
        }
        if parts.is_empty() {
            return Err(VaultError::OutsideVault(rel.to_string()));
        }
        let last = parts.len() - 1;
        for (ix, part) in parts.into_iter().enumerate() {
            absolute.push(part);
            if ix == last && leaf_may_link {
                break;
            }
            match std::fs::symlink_metadata(&absolute) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(VaultError::Symlink(absolute));
                }
                // What does not exist yet is created below the vault.
                _ => {}
            }
        }
        Ok(absolute)
    }

    /// Writes `bytes` to a vault-relative path, through [`Vault::write_path`]
    /// and without following a link at the file itself.
    pub fn write_bytes(&self, rel: &str, bytes: &[u8]) -> Result<(), VaultError> {
        let path = self.write_path(rel)?;
        write_no_follow(&path, bytes).map_err(|source| VaultError::Io { path, source })
    }

    /// Re-enumerates the folder. Skips the config directory, `.trash`, and any
    /// dot-prefixed directory; keeps dot-files out of the file list as Obsidian does.
    pub fn rescan(&mut self) -> Result<(), VaultError> {
        let mut files = Vec::new();
        let mut folders = Vec::new();
        let walker = walkdir::WalkDir::new(&self.root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.depth() > 0 && name.starts_with('.'))
            });
        for entry in walker {
            let entry = entry.map_err(|e| VaultError::Io {
                path: e.path().map(Path::to_path_buf).unwrap_or_default(),
                source: e
                    .into_io_error()
                    .unwrap_or_else(|| std::io::Error::other("walk")),
            })?;
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .expect("entry under root")
                .to_string_lossy()
                .replace('\\', "/");
            if entry.file_type().is_dir() {
                if entry.depth() > 0 {
                    folders.push(rel);
                }
                continue;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let (size, mtime, ctime) = entry
                .metadata()
                .map(|m| {
                    let (mtime, ctime) = times_ms(m.modified(), m.created());
                    (m.len(), mtime, ctime)
                })
                .unwrap_or((0, 0, 0));
            files.push(VaultFile {
                kind: FileKind::from_path(&rel),
                path: rel,
                size,
                mtime,
                ctime,
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        folders.sort();
        self.files = files;
        self.folders = folders;
        Ok(())
    }

    /// Re-checks one path after a filesystem event and updates the file
    /// list: a file that exists is added or refreshed, a folder that exists
    /// is walked, and anything missing is removed together with everything
    /// under it. Paths inside dot-folders (the config directory, `.trash`)
    /// are ignored.
    pub fn refresh_path(&mut self, path: &Path) -> Vec<FileChange> {
        let Ok(rel_path) = path.strip_prefix(&self.root) else {
            return Vec::new();
        };
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        if rel.is_empty() {
            return Vec::new();
        }
        if rel.split('/').any(|part| part.starts_with('.')) {
            return Vec::new();
        }
        let mut changes = Vec::new();
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                self.add_ancestors(&rel);
                let (mtime, ctime) = times_ms(meta.modified(), meta.created());
                let file = VaultFile {
                    kind: FileKind::from_path(&rel),
                    path: rel.clone(),
                    size: meta.len(),
                    mtime,
                    ctime,
                };
                match self.files.binary_search_by(|f| f.path.cmp(&rel)) {
                    Ok(ix) => {
                        self.files[ix] = file;
                        changes.push(FileChange::Modified(rel));
                    }
                    Err(ix) => {
                        self.files.insert(ix, file);
                        self.arrive(&rel);
                        changes.push(FileChange::Added(rel));
                    }
                }
            }
            Ok(meta) if meta.is_dir() => {
                self.add_ancestors(&rel);
                self.add_folder(&rel);
                let prefix = format!("{rel}/");
                let before: Vec<String> = self
                    .files
                    .iter()
                    .filter(|f| f.path.starts_with(&prefix))
                    .map(|f| f.path.clone())
                    .collect();
                let mut seen = Vec::new();
                for entry in walkdir::WalkDir::new(path)
                    .follow_links(false)
                    .into_iter()
                    .filter_entry(|e| {
                        !(e.depth() > 0 && e.file_name().to_string_lossy().starts_with('.'))
                    })
                    .flatten()
                {
                    if entry.file_type().is_file() {
                        seen.push(entry.path().to_path_buf());
                    } else if entry.file_type().is_dir() && entry.depth() > 0 {
                        let sub = entry
                            .path()
                            .strip_prefix(&self.root)
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                            .unwrap_or_default();
                        self.add_folder(&sub);
                    }
                }
                // In path order, so files that arrive together are numbered
                // the same way on every filesystem.
                seen.sort();
                for file in seen {
                    changes.extend(self.refresh_path(&file));
                }
                for old in before {
                    if !self.root.join(&old).is_file() {
                        changes.extend(self.refresh_path(&self.root.join(&old)));
                    }
                }
            }
            _ => {
                let prefix = format!("{rel}/");
                let removed: Vec<String> = self
                    .files
                    .iter()
                    .filter(|f| f.path == rel || f.path.starts_with(&prefix))
                    .map(|f| f.path.clone())
                    .collect();
                self.files
                    .retain(|f| !(f.path == rel || f.path.starts_with(&prefix)));
                self.folders
                    .retain(|f| !(*f == rel || f.starts_with(&prefix)));
                self.arrived
                    .retain(|f, _| !(*f == rel || f.starts_with(&prefix)));
                changes.extend(removed.into_iter().map(FileChange::Removed));
            }
        }
        changes
    }

    /// Builds a link resolver over every file currently known.
    pub fn link_resolver(&self) -> LinkResolver {
        LinkResolver::new(self.files.iter().map(|f| f.path.as_str()))
    }

    /// Reads `<config_dir>/<name>` as JSON. A missing file is `Ok(None)`;
    /// Obsidian treats every config file as optional.
    ///
    /// What was read is remembered as the file Scoria has seen
    /// ([`Vault::config_changed_outside`]), so whoever reads a config file
    /// here is taken to hold what it read: a write is merged around
    /// whatever another program changed after this. A file that cannot be
    /// parsed leaves what was remembered as it was, the caller having
    /// nothing new of it.
    pub fn read_config<T: DeserializeOwned + serde::Serialize>(
        &self,
        name: &str,
    ) -> Result<Option<T>, VaultError> {
        let path = self.root.join(&self.config_dir).join(name);
        let raw = match std::fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.see(name, SeenConfig::default());
                return Ok(None);
            }
            Err(source) => return Err(VaultError::Io { path, source }),
        };
        let text = std::str::from_utf8(&raw).map_err(|e| VaultError::Io {
            path: path.clone(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        })?;
        // A byte order mark is not JSON. Windows editors leave one, and a
        // file carrying one is otherwise perfectly readable.
        let body = text.strip_prefix('\u{feff}').unwrap_or(text);
        // A zero-byte file (one a crash or a tool left behind) says nothing,
        // so it is read as the missing file it amounts to.
        if body.trim().is_empty() {
            self.see(
                name,
                SeenConfig {
                    bytes: Some(raw),
                    ..SeenConfig::default()
                },
            );
            return Ok(None);
        }
        let value: T = match serde_json::from_str(body) {
            Ok(value) => value,
            Err(source) => {
                // Remembered only when nothing was: a file that was read
                // before and is broken now is still compared with what was
                // read then, which is what the caller still holds.
                let bytes = Some(raw);
                (self.seen.lock().unwrap_or_else(|e| e.into_inner()))
                    .entry(name.to_string())
                    .or_insert(SeenConfig {
                        bytes,
                        ..SeenConfig::default()
                    });
                return Err(VaultError::Json { path, source });
            }
        };
        self.see(
            name,
            SeenConfig {
                held: serde_json::to_value(&value).ok(),
                bytes: Some(raw),
                behind: false,
            },
        );
        Ok(Some(value))
    }

    /// [`Vault::read_config`] for a caller that takes `default` when there
    /// is no file (or an empty one), which is then what it holds: a file
    /// another program makes afterwards is merged with a write against
    /// that, so only what the write changes from the defaults goes over
    /// what the file says.
    pub fn config_or<T: DeserializeOwned + serde::Serialize>(
        &self,
        name: &str,
        default: impl FnOnce() -> T,
    ) -> Result<T, VaultError> {
        if let Some(value) = self.read_config(name)? {
            return Ok(value);
        }
        let value = default();
        if let Some(seen) = (self.seen.lock().unwrap_or_else(|e| e.into_inner())).get_mut(name) {
            seen.held = serde_json::to_value(&value).ok();
        }
        Ok(value)
    }

    fn see(&self, name: &str, seen: SeenConfig) {
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.to_string(), seen);
    }

    fn seen(&self, name: &str) -> Option<SeenConfig> {
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
    }

    /// Whether `<config_dir>/<name>` is no longer the bytes Scoria last
    /// read from it or wrote to it: another program wrote, made or removed
    /// it. `false` for a file never read or written here. This is how the
    /// file watcher tells another program's write from the echo of one of
    /// Scoria's own.
    pub fn config_changed_outside(&self, name: &str) -> bool {
        let Some(seen) = self.seen(name) else {
            return false;
        };
        let path = self.root.join(&self.config_dir).join(name);
        seen.bytes != std::fs::read(path).ok()
    }

    /// Whether the last write of `<config_dir>/<name>` found another
    /// program's changes in the file and kept them, and nothing has read
    /// the file since: the value in hand is then not what the file says,
    /// and is to be read again.
    pub fn config_behind(&self, name: &str) -> bool {
        self.seen(name).is_some_and(|seen| seen.behind)
    }

    /// Writes one `.obsidian` config file, changing only what `value`
    /// changed.
    ///
    /// Obsidian writes these with two-space indentation and no trailing
    /// newline (observed in `types.json`), and every config type here keeps
    /// the keys it does not model in `extra`, so a file Obsidian wrote comes
    /// back with its unknown keys intact. That is not enough on its own for
    /// the Writer gate: a struct serializes its fields in declaration
    /// order, floats as `1.0` where Obsidian wrote `1`, and an `f32` field
    /// cannot reproduce the digits of `0.518713248970312`. So the new value
    /// is merged into the file's own JSON ([`merge_config`]) and every key
    /// it did not change keeps the bytes it had. A value that changes
    /// nothing writes nothing, so a file in a layout of its own keeps it.
    pub fn write_config<T: serde::Serialize>(
        &self,
        name: &str,
        value: &T,
    ) -> Result<(), VaultError> {
        self.write_config_with(name, value, true, false)
    }

    /// Writes one `.obsidian` config file whole, so that a key `value` no
    /// longer has leaves the file too. For a file that *is* a map of
    /// entries — `hotkeys.json`, where dropping a command's entry is what
    /// restores its defaults — the merge in [`Vault::write_config`] would
    /// keep every entry ever written. The value keeps the file's own entry
    /// order the way the type reads it, and the byte order mark stays. A
    /// value equal to the file's own writes nothing.
    pub fn replace_config<T: serde::Serialize>(
        &self,
        name: &str,
        value: &T,
    ) -> Result<(), VaultError> {
        self.write_config_with(name, value, false, false)
    }

    /// `anew` writes the value whatever the file holds, parseable or not,
    /// as though there were no file ([`Vault::write_workspace_json`]).
    fn write_config_with<T: serde::Serialize>(
        &self,
        name: &str,
        value: &T,
        merge: bool,
        anew: bool,
    ) -> Result<(), VaultError> {
        // Another program that writes the file while this write waits for
        // its temporary file is met by reading the file and merging again
        // ([`write_config_file_if_still`]); the third time the write goes
        // ahead as it did before there was a wait.
        for hold in [true, true, false] {
            if self.write_config_once(name, value, merge, anew, hold)? {
                break;
            }
        }
        Ok(())
    }

    /// One go of [`Vault::write_config_with`]: `false` when `hold` is set
    /// and the file changed between being read and being replaced, in
    /// which case nothing was written.
    fn write_config_once<T: serde::Serialize>(
        &self,
        name: &str,
        value: &T,
        merge: bool,
        anew: bool,
        hold: bool,
    ) -> Result<bool, VaultError> {
        let path = self.write_path(&format!("{}/{name}", self.config_dir))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&dir).map_err(|source| VaultError::Io {
            path: dir.clone(),
            source,
        })?;
        let fresh = serde_json::to_value(value).map_err(|source| VaultError::Json {
            path: path.clone(),
            source,
        })?;
        let raw = std::fs::read(&path).ok().filter(|_| !anew);
        // The file is not what Scoria last read or wrote: another program
        // (Obsidian on the same vault, a sync) changed it, and the value in
        // hand was made from the file as it was before. Only what this
        // write changes goes into the file as it is now
        // ([`config_merge::three_way`]). Likewise while the value in hand
        // is still behind a file an earlier write merged into.
        let seen = self.seen(name);
        let outside = seen.as_ref().is_some_and(|s| s.behind || s.bytes != raw);
        // A byte order mark is not JSON, so the file has to be parsed
        // without it — and put back with it, since it is the user's byte
        // and not ours to drop.
        let (bom, merged) = match raw.as_deref().map(std::str::from_utf8) {
            Some(Ok(text)) => {
                let bom = text.starts_with('\u{feff}');
                let body = text.strip_prefix('\u{feff}').unwrap_or(text);
                // An empty file has nothing in it a write could lose: it
                // read as missing, and it is written as a new one.
                if body.trim().is_empty() {
                    (bom, fresh.clone())
                } else {
                    match serde_json::from_str::<serde_json::Value>(body) {
                        // A value that says what the file already says is not a
                        // change, and the file is not Scoria's to rewrite: one
                        // indented with tabs or four spaces, ending in a
                        // newline, with CRLF endings, a number spelled `2.50` or
                        // an escaped `\/` would otherwise be reformatted by a
                        // write that changed nothing. Objects compare without
                        // regard to key order; nothing Scoria writes reorders
                        // a map on purpose but the ones in [`ORDERED_MAPS`],
                        // whose order is what the write changes.
                        Ok(old) => {
                            let new = if outside {
                                // With nothing held (there was no file when
                                // Scoria looked), every key of the value is
                                // this write's, and lists are joined.
                                let base = seen
                                    .and_then(|s| s.held)
                                    .unwrap_or_else(|| config_merge::empty_like(&fresh));
                                config_merge::three_way(&base, old.clone(), &fresh, merge)
                            } else if merge {
                                merge_config(old.clone(), fresh.clone())
                            } else {
                                fresh.clone()
                            };
                            let same = if name == "workspace.json" {
                                layouts_equal(&new, &old)
                            } else {
                                new == old
                            };
                            if same {
                                self.see(
                                    name,
                                    SeenConfig {
                                        bytes: raw,
                                        held: Some(fresh),
                                        behind: outside,
                                    },
                                );
                                return Ok(true);
                            }
                            (bom, new)
                        }
                        // A file nobody can parse is a file nobody may
                        // overwrite. Reading it gave defaults, so writing it
                        // would put those defaults on disk in place of
                        // everything the user had -- the one thing the vault
                        // being the source of truth forbids. The bytes stay as
                        // they are and the caller is told which file it was.
                        Err(_) => return Err(VaultError::Unparseable(path)),
                    }
                }
            }
            // Not text at all (UTF-16 out of a Windows editor, a file cut
            // inside a character): as little to be parsed, and as little
            // to be written over with what the failed read left in hand.
            Some(Err(_)) => return Err(VaultError::Unparseable(path)),
            None => (false, fresh.clone()),
        };
        let text = serde_json::to_string_pretty(&merged).map_err(|source| VaultError::Json {
            path: path.clone(),
            source,
        })?;
        let text = if bom { format!("\u{feff}{text}") } else { text };
        // The layout goes without the folder's sync: it is written on the
        // main thread a second after every change, and the worst a power
        // cut then does is bring back the layout of a second before.
        let still = (hold && !anew).then_some(raw.as_deref());
        let written =
            write_config_file_if_still(&path, text.as_bytes(), still, name != "workspace.json")
                .map_err(|source| VaultError::Io { path, source })?;
        if !written {
            return Ok(false);
        }
        self.see(
            name,
            SeenConfig {
                bytes: Some(text.into_bytes()),
                held: Some(fresh),
                behind: outside,
            },
        );
        Ok(true)
    }

    pub fn app_config(&self) -> Result<AppConfig, VaultError> {
        self.config_or("app.json", Default::default)
    }

    /// The Bookmarks plugin's `bookmarks.json`; empty when there is none.
    pub fn bookmarks(&self) -> Result<Bookmarks, VaultError> {
        self.config_or("bookmarks.json", Default::default)
    }

    /// Writes `bookmarks.json` whole, as Obsidian does: items are added,
    /// removed and reordered, so a merge would keep what was taken out.
    pub fn write_bookmarks(&self, bookmarks: &Bookmarks) -> Result<(), VaultError> {
        self.replace_config("bookmarks.json", bookmarks)
    }

    /// The Workspaces plugin's `workspaces.json`: `None` until the first
    /// layout is saved, which is when Obsidian creates it.
    pub fn workspaces(&self) -> Result<Option<Workspaces>, VaultError> {
        self.read_config("workspaces.json")
    }

    /// Writes `workspaces.json` whole: a deleted layout has to leave the
    /// file, which a merge would keep.
    pub fn write_workspaces(&self, workspaces: &Workspaces) -> Result<(), VaultError> {
        self.replace_config("workspaces.json", workspaces)
    }

    pub fn appearance_config(&self) -> Result<AppearanceConfig, VaultError> {
        self.config_or("appearance.json", Default::default)
    }

    pub fn hotkeys(&self) -> Result<Hotkeys, VaultError> {
        self.config_or("hotkeys.json", Default::default)
    }

    pub fn core_plugins(&self) -> Result<Option<CorePlugins>, VaultError> {
        self.read_config("core-plugins.json")
    }

    pub fn community_plugins(&self) -> Result<CommunityPlugins, VaultError> {
        self.config_or("community-plugins.json", Default::default)
    }

    pub fn property_types(&self) -> Result<PropertyTypes, VaultError> {
        self.config_or("types.json", Default::default)
    }

    pub fn graph_config(&self) -> Result<GraphConfig, VaultError> {
        self.config_or("graph.json", Default::default)
    }

    pub fn command_palette_config(&self) -> Result<CommandPaletteConfig, VaultError> {
        self.config_or("command-palette.json", Default::default)
    }

    /// Writes `command-palette.json` after a pin was added, removed or
    /// moved in Settings. The last pin removed takes the `pinned` key out
    /// of the file, as Obsidian does, which the merge in
    /// [`Vault::write_config`] would keep; the file's other keys stay where
    /// they are ([`CommandPaletteConfig::file_value`]). Pins equal to the
    /// file's own write nothing.
    pub fn write_command_palette(&self, config: &CommandPaletteConfig) -> Result<(), VaultError> {
        let on_disk: Option<serde_json::Value> = self.read_config("command-palette.json")?;
        // No file and nothing to put in one: Obsidian makes it at the
        // first pin.
        if on_disk.is_none() && config.pinned.is_empty() && config.extra.is_empty() {
            return Ok(());
        }
        self.replace_config("command-palette.json", &config.file_value(on_disk.as_ref()))
    }

    /// The quick switcher's options. A missing file is Obsidian's own
    /// starting set, not an empty one: see [`SwitcherConfig::defaults`].
    pub fn switcher_config(&self) -> Result<SwitcherConfig, VaultError> {
        self.config_or("switcher.json", SwitcherConfig::defaults)
    }

    /// The Templates plugin's settings. Neither this file nor
    /// `daily-notes.json` exists until a setting is written, so a missing
    /// one is the default rather than an error.
    pub fn templates_config(&self) -> Result<TemplatesConfig, VaultError> {
        self.config_or("templates.json", Default::default)
    }

    pub fn daily_notes_config(&self) -> Result<DailyNotesConfig, VaultError> {
        self.config_or("daily-notes.json", Default::default)
    }

    /// The Backlinks plugin's settings; like every other core plugin's
    /// file, it appears only once one of its controls writes.
    pub fn backlink_config(&self) -> Result<BacklinkConfig, VaultError> {
        self.config_or("backlink.json", Default::default)
    }

    pub fn canvas_config(&self) -> Result<CanvasConfig, VaultError> {
        self.config_or("canvas.json", Default::default)
    }

    pub fn page_preview_config(&self) -> Result<PagePreviewConfig, VaultError> {
        self.config_or("page-preview.json", Default::default)
    }

    pub fn note_composer_config(&self) -> Result<NoteComposerConfig, VaultError> {
        self.config_or("note-composer.json", Default::default)
    }

    pub fn zk_prefixer_config(&self) -> Result<ZkPrefixerConfig, VaultError> {
        self.config_or("zk-prefixer.json", Default::default)
    }

    pub fn file_recovery_config(&self) -> Result<FileRecoveryConfig, VaultError> {
        self.config_or("file-recovery.json", Default::default)
    }

    pub fn webviewer_config(&self) -> Result<WebviewerConfig, VaultError> {
        self.config_or("webviewer.json", Default::default)
    }

    /// Manifests of the community plugins installed under `plugins/`, sorted
    /// by folder name; folders without a readable manifest are skipped.
    pub fn plugin_manifests(&self) -> Vec<PluginManifest> {
        let dir = self.root.join(&self.config_dir).join("plugins");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found: Vec<(String, PluginManifest)> = entries
            .flatten()
            .filter_map(|e| {
                let folder = e.file_name().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(e.path().join("manifest.json")).ok()?;
                let mut manifest: PluginManifest = serde_json::from_str(&text).ok()?;
                if manifest.id.is_empty() {
                    manifest.id = folder.clone();
                }
                Some((folder, manifest))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.into_iter().map(|(_, m)| m).collect()
    }

    /// The CSS themes installed under `themes/`, by the one name that is
    /// the folder, the manifest's `name` and what `cssTheme` holds.
    ///
    /// Obsidian lists a folder only when it holds a readable
    /// `manifest.json` whose `name` equals the folder's own name: a folder
    /// whose manifest names something else and a folder with no manifest
    /// are both dropped, so neither can be picked and neither loads
    /// (probed 2026-11-02, `appearance-tab.mjs` step s17). Sorted, which
    /// is the order the Themes dropdown lists them in.
    pub fn css_themes(&self) -> Vec<String> {
        let dir = self.root.join(&self.config_dir).join("themes");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let folder = e.file_name().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(e.path().join("manifest.json")).ok()?;
                let manifest: ThemeManifest = serde_json::from_str(&text).ok()?;
                (manifest.name == folder).then_some(folder)
            })
            .collect();
        found.sort();
        found
    }

    /// The CSS snippets under `snippets/`, by the stem `enabledCssSnippets`
    /// holds (`wider.css` is `wider`). Sorted, which is both the order the
    /// CSS snippets page lists them in and the order they cascade in.
    pub fn css_snippets(&self) -> Vec<String> {
        let dir = self.root.join(&self.config_dir).join("snippets");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if !path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("css"))
                {
                    return None;
                }
                Some(path.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        found.sort();
        found
    }

    /// The raw workspace layout; typed modelling comes with the workspace milestone.
    pub fn workspace_json(&self) -> Result<Option<serde_json::Value>, VaultError> {
        self.read_config("workspace.json")
    }

    /// Writes `workspace.json` whole from the layout in hand, whatever the
    /// file says now, as Obsidian 1.15.1 does: the file is one window's
    /// state, nobody edits it by hand, and two layouts merged key by key
    /// would be neither. So this is the one config write that does not
    /// start from the file: another program's layout written since is
    /// replaced, and so is a file that does not parse (one a write cut
    /// short leaves), which every other config write refuses to touch.
    ///
    /// Nothing is discarded unseen, though: the bytes of a file that does
    /// not parse, or that did not when it was last read here, are first
    /// copied beside it ([`Vault::unreadable_layout_name`]: under
    /// [`UNREADABLE_LAYOUT`], or the next free numbered name when a
    /// different copy has that one), and the copy's name is returned for
    /// the caller to say. When the copy cannot be made the file is left
    /// alone and the error returned. A layout equal to the file's writes
    /// nothing.
    ///
    /// The file is then replaced by a rename like every config file
    /// ([`write_config_file`]), not emptied first: until the new layout is
    /// whole on disk the old bytes are what is there.
    pub fn write_workspace_json(
        &self,
        layout: &serde_json::Value,
    ) -> Result<Option<String>, VaultError> {
        const NAME: &str = "workspace.json";
        let path = self.write_path(&format!("{}/{NAME}", self.config_dir))?;
        // `Some(false)` for a file that parses, `None` for one with
        // nothing in it.
        let broken = |raw: &[u8]| {
            let Ok(text) = std::str::from_utf8(raw) else {
                return Some(true);
            };
            let body = text.strip_prefix('\u{feff}').unwrap_or(text);
            (!body.trim().is_empty())
                .then(|| serde_json::from_str::<serde_json::Value>(body).is_err())
        };
        // The last read here found a file that did not parse, so nothing of
        // it is in `layout`. Whatever is there now is set aside like it,
        // even when it parses: a writer caught half way at that read has
        // finished since, and its layout would otherwise go unseen under
        // the one a start without it made.
        let unread = self.seen(NAME).is_some_and(|seen| {
            seen.held.is_none() && seen.bytes.as_deref().and_then(broken) == Some(true)
        });
        let unreadable = std::fs::read(&path)
            .ok()
            .filter(|raw| broken(raw).is_some_and(|broken| broken || unread));
        let mut aside = None;
        if let Some(raw) = unreadable {
            let (name, kept) = self.unreadable_layout_slot(&raw)?;
            if !kept {
                let copy = self.write_path(&format!("{}/{name}", self.config_dir))?;
                write_config_file(&copy, &raw)
                    .map_err(|source| VaultError::Io { path: copy, source })?;
            }
            aside = Some(name);
        }
        // Not compared with what was last seen: see above.
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(NAME);
        // What was set aside is written over whole, whatever it says.
        self.write_config_with(NAME, layout, false, aside.is_some())?;
        Ok(aside)
    }

    /// The name, in the config folder, that a `workspace.json` which does
    /// not parse is copied to by the next layout write, for a notice made
    /// before that write: the name of [`Vault::write_workspace_json`]'s
    /// answer, as long as nothing changes the folder in between.
    pub fn unreadable_layout_name(&self) -> String {
        let path = self.root.join(&self.config_dir).join("workspace.json");
        std::fs::read(path)
            .ok()
            .and_then(|raw| self.unreadable_layout_slot(&raw).ok())
            .map_or_else(|| UNREADABLE_LAYOUT.to_string(), |(name, _)| name)
    }

    /// Where the copy of an unparseable layout `raw` goes, and whether it
    /// is there already. An earlier copy is never replaced by a different
    /// one: the copy with these bytes if there is one (so the same broken
    /// file met twice is kept once), else the first free name of
    /// `workspace.json.unreadable`, `.unreadable.2` … up to
    /// [`UNREADABLE_LAYOUTS`]; with all of them taken the last is the one
    /// that goes, and the earliest ones stay.
    fn unreadable_layout_slot(&self, raw: &[u8]) -> Result<(String, bool), VaultError> {
        let (mut free, mut last) = (None, None);
        for n in 1..=UNREADABLE_LAYOUTS {
            let name = unreadable_layout_name(n);
            let path = self.root.join(&self.config_dir).join(&name);
            match std::fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    free.get_or_insert(name);
                }
                // A copy: a folder or a symbolic link somebody put under
                // the name is neither read (a link may lead anywhere) nor
                // written over, and the next name is as good.
                Ok(meta) if meta.is_file() => {
                    if std::fs::read(&path).is_ok_and(|held| held == raw) {
                        return Ok((name, true));
                    }
                    last = Some(name);
                }
                _ => {}
            }
        }
        // With no name free the last copy is the one that goes; with every
        // name taken by something that is no copy, the first name's refusal
        // is the answer.
        let name = free.or(last).unwrap_or_else(|| unreadable_layout_name(1));
        Ok((name, false))
    }

    /// Removes the temporary files a killed Scoria left in the config
    /// folder and in each plugin's folder ([`write_config_file`]): only
    /// regular files under Scoria's own temporary name, and none of this
    /// process's. One that another running Scoria is writing this moment
    /// may go too; that write then makes its temporary file again
    /// ([`write_config_file`]). Returns how many were removed.
    pub fn remove_stale_config_temps(&self) -> usize {
        // Not through a link: what is behind one is not Scoria's folder.
        let Ok(config) = self.write_path(&self.config_dir) else {
            return 0;
        };
        let sweep = |dir: &Path| {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return 0;
            };
            // Not this process's own: a write of it may be under way (a
            // vault opened again, the app reloaded, while a layout is
            // written), and a temporary file of a write cut short by this
            // process's end is never left by a running one.
            let own = std::process::id();
            entries
                .flatten()
                .filter(|e| {
                    config_temp_pid(&e.file_name().to_string_lossy()).is_some_and(|p| p != own)
                })
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .filter(|e| std::fs::remove_file(e.path()).is_ok())
                .count()
        };
        let mut removed = sweep(&config);
        let plugins = self
            .write_path(&format!("{}/plugins", self.config_dir))
            .and_then(|dir| std::fs::read_dir(dir).map_err(|_| VaultError::NotADirectory(config)));
        if let Ok(plugins) = plugins {
            for plugin in plugins.flatten() {
                if plugin.file_type().is_ok_and(|t| t.is_dir()) {
                    removed += sweep(&plugin.path());
                }
            }
        }
        removed
    }
}

/// The maps of `workspace.json` whose key order is data, by path: a write
/// that only reorders one of them is a change. `left-ribbon.hiddenItems` is
/// the ribbon's order, which a drag on Settings' Ribbon menu configuration
/// page rewrites (`2026-12-26-graph-screenshot-ribbon-drag.json`, `s03`).
const ORDERED_MAPS: &[&[&str]] = &[&["left-ribbon", "hiddenItems"]];

/// Whether every map of [`ORDERED_MAPS`] lists its keys in the same order in
/// `a` and `b`.
fn same_order(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    ORDERED_MAPS.iter().all(|path| {
        let keys = |v: &serde_json::Value| {
            path.iter()
                .try_fold(v, |v, k| v.get(k))
                .and_then(serde_json::Value::as_object)
                .map(|m| m.keys().cloned().collect::<Vec<_>>())
        };
        keys(a) == keys(b)
    })
}

/// Whether two `workspace.json` layouts say the same thing: `==`, which
/// compares objects without regard to key order, and the same key order in
/// the maps where order is data ([`ORDERED_MAPS`]: the ribbon's
/// `left-ribbon.hiddenItems`). Whatever skips a layout write because nothing
/// changed should ask this rather than `==`, or a ribbon drag, which only
/// reorders, never reaches the file.
pub fn layouts_equal(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    a == b && same_order(a, b)
}

/// Merges `fresh` (a config value as its type serializes it) into `old` (the
/// file as it is on disk), so that writing a value nothing changed rewrites
/// nothing.
///
/// `serde_json` is built with `preserve_order`, so `old` carries the file's
/// key order and every number exactly as it was written. A key `fresh`
/// agrees with keeps the old node and its position; a key it changed takes
/// the new value in the old key's place; a key only `fresh` has is appended.
/// A key only `old` has stays: either the type does not model it, or it
/// skips serializing it when empty, and neither is a reason to drop what
/// Obsidian wrote.
fn merge_config(old: serde_json::Value, fresh: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match (old, fresh) {
        (Value::Object(mut merged), Value::Object(fields)) => {
            for (key, value) in fields {
                match merged.get(&key) {
                    Some(prev) if same_config_value(prev, &value) => {}
                    Some(prev) if prev.is_object() && value.is_object() => {
                        // In place: `Map::remove` would move the key to the
                        // end of the file.
                        if let Some(slot) = merged.get_mut(&key) {
                            let prev = std::mem::replace(slot, Value::Null);
                            *slot = merge_config(prev, value);
                        }
                    }
                    _ => {
                        merged.insert(key, value);
                    }
                }
            }
            Value::Object(merged)
        }
        // Not both objects (`community-plugins.json` is an array): there
        // is nothing to merge into, so the typed value is the file.
        (_, fresh) => fresh,
    }
}

/// Whether a config value means what the file already says.
///
/// Numbers compare at `f32`, the narrowest a config field uses: it makes
/// Obsidian's `1` equal to serde's `1.0`, and a `centerStrength` read into an
/// `f32` and written back equal to the `f64` digits the file carries. The
/// comparison only decides whether to keep the file's bytes, so a value that
/// differs beyond `f32` is written out rather than lost.
fn same_config_value(old: &serde_json::Value, new: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (old, new) {
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => a == b || a as f32 == b as f32,
            _ => a == b,
        },
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_config_value(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|other| same_config_value(v, other)))
        }
        _ => old == new,
    }
}

/// The bytes of a plain file, at most `most` of them: for a file nobody has
/// vouched for. What it is is asked of the file that was opened, and its
/// length is counted as it is read, since what the system says of it need
/// not be so: a link into `/proc` leads to files that report no length and
/// have no end. A pipe is not waited on.
pub fn read_at_most(file: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let open = options.open(file)?;
    if !open.metadata()?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let mut bytes = Vec::new();
    open.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(std::io::Error::other("too long"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample_vault() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        fs::create_dir_all(r.join(".obsidian/plugins/x")).unwrap();
        fs::create_dir_all(r.join(".trash")).unwrap();
        fs::create_dir_all(r.join("Projects")).unwrap();
        fs::write(r.join("Note.md"), "# Note\n[[Plan]]").unwrap();
        fs::write(r.join("Projects/Plan.md"), "plan").unwrap();
        fs::write(r.join("Board.canvas"), "{}").unwrap();
        fs::write(r.join("pic.PNG"), "").unwrap();
        fs::write(r.join(".hidden.md"), "").unwrap();
        fs::write(r.join(".trash/old.md"), "").unwrap();
        fs::write(r.join(".obsidian/app.json"), r#"{"vimMode":true}"#).unwrap();
        fs::write(
            r.join(".obsidian/plugins/x/manifest.json"),
            r#"{"id":"x","name":"X","version":"1.2.3","author":"me","description":"d"}"#,
        )
        .unwrap();
        fs::create_dir_all(r.join(".obsidian/plugins/broken")).unwrap();
        fs::write(
            r.join(".obsidian/command-palette.json"),
            r#"{"pinned":["switcher:open"]}"#,
        )
        .unwrap();
        fs::write(
            r.join(".obsidian/core-plugins.json"),
            r#"{"file-explorer":true,"graph":true,"canvas":false}"#,
        )
        .unwrap();
        fs::write(
            r.join(".obsidian/community-plugins.json"),
            r#"["dataview"]"#,
        )
        .unwrap();
        dir
    }

    /// A save that does not fit leaves the file as it was, not cut short: a
    /// merge would take the missing end for another program's change. The
    /// disk is made full by a limit on the size of a file, in a process of
    /// its own.
    #[cfg(unix)]
    #[test]
    fn a_write_that_fails_halfway_leaves_the_old_bytes() {
        const NAME: &str = "tests::a_write_that_fails_halfway_leaves_the_old_bytes";
        let Ok(dir) = std::env::var("SCORIA_TEST_FULL_DISK") else {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("Note.md"), "old\n".repeat(1000)).unwrap();
            #[allow(clippy::disallowed_methods)] // this test, once more
            let run = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env("SCORIA_TEST_FULL_DISK", dir.path())
                .output()
                .unwrap();
            assert!(run.status.success(), "{run:?}");
            let left = std::fs::read_to_string(dir.path().join("Note.md")).unwrap();
            assert_eq!(left, "old\n".repeat(1000));
            assert!(!dir.path().join("New.md").exists());
            return;
        };
        let limit = libc::rlimit {
            rlim_cur: 4096,
            rlim_max: 4096,
        };
        // SAFETY: both only change this process, which runs this test alone.
        unsafe {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
        }
        let new = "mine\n".repeat(1000);
        for name in ["Note.md", "New.md"] {
            assert!(write_no_follow(&Path::new(&dir).join(name), new.as_bytes()).is_err());
            // The synced write is the same write: it fails and restores too.
            let synced = write_no_follow_synced(&Path::new(&dir).join(name), new.as_bytes());
            assert!(synced.is_err());
        }
    }

    /// The synced write leaves the same bytes as the plain one, over a file
    /// and where there was none, and follows no link either. A file that
    /// cannot be synced at all is not a failed write.
    #[test]
    fn a_synced_write_writes_the_same_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Note.md");
        write_no_follow_synced(&path, b"first, and longer\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first, and longer\n");
        write_no_follow_synced(&path, b"second\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second\n");
        #[cfg(unix)]
        {
            let link = dir.path().join("Link.md");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(write_no_follow_synced(&link, b"through\n").is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"second\n");
        }
        let kind = |k| std::io::Error::from(k);
        assert!(no_sync_here(&kind(std::io::ErrorKind::InvalidInput)));
        assert!(no_sync_here(&kind(std::io::ErrorKind::Unsupported)));
        assert!(!no_sync_here(&kind(std::io::ErrorKind::StorageFull)));
        assert!(!no_sync_here(&kind(std::io::ErrorKind::Other)));
        #[cfg(unix)]
        {
            let number = std::io::Error::from_raw_os_error;
            assert!(no_sync_here(&number(libc::ENOTTY)));
            assert!(no_sync_here(&number(libc::EINVAL)));
            assert!(!no_sync_here(&number(libc::EIO)));
            assert!(!no_sync_here(&number(libc::ENOSPC)));
            assert!(!no_sync_here(&number(libc::EDQUOT)));
        }
    }

    /// A sync that fails after every byte was written (a share that says no
    /// only then, a disk whose blocks could not be allotted) is a save that
    /// failed: the error is answered, the old bytes are whole in the file
    /// again, and a file that was not there before is not left behind. A
    /// sync the file system does not have fails nothing.
    #[test]
    fn a_sync_that_fails_puts_the_old_bytes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Note.md");
        let old = "theirs, and longer than what comes\r\n".repeat(300);
        std::fs::write(&path, &old).unwrap();
        let fails: Sync = &|_| Err(std::io::Error::from_raw_os_error(5));
        let err = write_whole(&path, b"mine\n", Some(fails)).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(5));
        assert_eq!(std::fs::read(&path).unwrap(), old.as_bytes());
        // Longer than the old bytes too: nothing of the new ones is left
        // after the old ones' end.
        let long = "mine\n".repeat(5000);
        assert!(write_whole(&path, long.as_bytes(), Some(fails)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), old.as_bytes());
        let new = dir.path().join("New.md");
        assert!(write_whole(&new, b"mine\n", Some(fails)).is_err());
        assert!(!new.exists());
        // The sync is asked once per write, and only after the bytes.
        let asked = std::cell::Cell::new(0);
        let counts: Sync = &|file| {
            asked.set(asked.get() + 1);
            assert_eq!(file.metadata().unwrap().len(), 5);
            // Until the write answers it is one nothing may cut short.
            assert!(write_in_flight());
            Ok(())
        };
        write_whole(&path, b"mine\n", Some(counts)).unwrap();
        assert_eq!(
            (asked.get(), std::fs::read(&path).unwrap()),
            (1, b"mine\n".to_vec())
        );
        let none: Sync = &|_| Err(std::io::ErrorKind::Unsupported.into());
        write_whole(&path, b"unsynced\n", Some(none)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"unsynced\n");
    }

    #[test]
    fn scans_files_and_skips_dot_entries() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let paths: Vec<&str> = vault.files().iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec!["Board.canvas", "Note.md", "Projects/Plan.md", "pic.PNG"]
        );
        assert_eq!(vault.markdown_files().count(), 2);
        assert_eq!(vault.files()[3].kind, FileKind::Image);
        assert_eq!(vault.folders(), ["Projects"], "dot-folders are not listed");
    }

    /// The pinned commands are written as Obsidian 1.15.1 writes them
    /// (`2026-12-25-command-palette-pins.json`): the first pin makes the
    /// file, a file laid out some other way is left alone until a pin
    /// changes, its other keys keep their places and its byte order mark,
    /// and the last pin removed takes the `pinned` key with it.
    #[test]
    fn command_palette_pins_are_written_as_obsidian_writes_them() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/command-palette.json");
        let mut config = vault.command_palette_config().unwrap();
        // Nothing pinned and no file: none is made.
        vault.write_command_palette(&config).unwrap();
        assert!(!path.exists());
        config.pin("editor:toggle-bold");
        vault.write_command_palette(&config).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"pinned\": [\n    \"editor:toggle-bold\"\n  ]\n}"
        );
        config.unpin("editor:toggle-bold");
        vault.write_command_palette(&config).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
        // A file in a layout of its own, behind a byte order mark.
        let own = "\u{feff}{\"zzz\":1,\"pinned\":[\"editor:toggle-bold\"],\"aaa\":{\"b\":2}}\n";
        fs::write(&path, own).unwrap();
        let mut config = vault.command_palette_config().unwrap();
        vault.write_command_palette(&config).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), own, "nothing changed");
        config.pin("editor:toggle-italics");
        vault.write_command_palette(&config).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{feff}{\n  \"zzz\": 1,\n  \"pinned\": [\n    \"editor:toggle-bold\",\n    \"editor:toggle-italics\"\n  ],\n  \"aaa\": {\n    \"b\": 2\n  }\n}"
        );
        config.pinned.clear();
        vault.write_command_palette(&config).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{feff}{\n  \"zzz\": 1,\n  \"aaa\": {\n    \"b\": 2\n  }\n}"
        );
        // A file nobody can parse is not overwritten.
        fs::write(&path, "{not json").unwrap();
        config.pin("switcher:open");
        assert!(vault.write_command_palette(&config).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{not json");
    }

    #[test]
    fn a_random_note_is_a_markdown_file_and_every_one_can_come_up() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        // Board.canvas and pic.PNG sit before and after the notes in the
        // file list; no roll lands on either, and both notes come up.
        let picks: std::collections::BTreeSet<&str> = (0..8)
            .map(|roll| vault.random_note(roll).unwrap().path.as_str())
            .collect();
        assert_eq!(
            picks.into_iter().collect::<Vec<_>>(),
            ["Note.md", "Projects/Plan.md"]
        );
        assert_eq!(
            vault.random_note(u64::MAX).unwrap().kind,
            FileKind::Markdown
        );

        let empty = tempfile::tempdir().unwrap();
        fs::write(empty.path().join("Board.canvas"), "{}").unwrap();
        let vault = Vault::open(empty.path()).unwrap();
        assert!(vault.random_note(3).is_none(), "a canvas is not a note");
    }

    #[test]
    fn reads_config_and_resolves_links() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(vault.app_config().unwrap().vim_mode, Some(true));
        assert!(vault.core_plugins().unwrap().unwrap().is_enabled("graph"));
        assert_eq!(vault.community_plugins().unwrap(), vec!["dataview"]);
        assert!(vault.hotkeys().unwrap().is_empty());
        assert!(vault.workspace_json().unwrap().is_none());
        assert_eq!(
            vault.command_palette_config().unwrap().pinned,
            vec!["switcher:open"]
        );
        // No `switcher.json`: Obsidian's starting set, attachments shown.
        assert_eq!(vault.switcher_config().unwrap(), SwitcherConfig::defaults());
        let manifests = vault.plugin_manifests();
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].name, "X");
        assert_eq!(manifests[0].version, "1.2.3");
        let r = vault.link_resolver();
        assert_eq!(r.resolve("plan", "Note.md"), Some("Projects/Plan.md"));
    }

    /// `workspaces.json` is absent until a save makes it; a delete takes
    /// the layout out of the file, and the bytes are Obsidian's shape.
    #[test]
    fn workspaces_json_is_made_by_the_first_save_and_written_whole() {
        use scoria_formats::workspaces::WorkspaceLayout;
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert!(vault.workspaces().unwrap().is_none());
        let mut file = Workspaces::default();
        let layout = serde_json::json!({"main": {}, "active": "a", "lastOpenFiles": []});
        file.save(
            "One",
            WorkspaceLayout::from_workspace(&layout, "2026-11-09T20:05:44-06:00"),
        );
        file.save(
            "Two",
            WorkspaceLayout::from_workspace(&layout, "2026-11-09T20:05:55-06:00"),
        );
        vault.write_workspaces(&file).unwrap();
        file.delete("Two");
        vault.write_workspaces(&file).unwrap();
        let path = dir.path().join(".obsidian/workspaces.json");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"workspaces\": {\n    \"One\": {\n      \"main\": {},\n      \"active\": \"a\",\n      \"mtime\": \"2026-11-09T20:05:44-06:00\"\n    }\n  },\n  \"active\": \"Two\"\n}"
        );
        assert_eq!(vault.workspaces().unwrap(), Some(file));
    }

    /// The probe's own fixture and steps (Obsidian 1.15.0, 2026-11-16,
    /// `new-folder-picker-order.mjs` s01 and s02), with `getFiles()` as
    /// Obsidian listed it after each.
    #[test]
    fn file_order_is_obsidians_get_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "m.md",
            "B/y.md",
            "a.md",
            "Z.md",
            "B/c.md",
            "Templates/T.md",
            "Untitled.md",
            "Templates/Deep/N.md",
            "x.png",
            "Proj/Plan.md",
            "k.md",
        ] {
            fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            fs::write(root.join(rel), "x").unwrap();
        }
        fs::create_dir_all(root.join("Empty")).unwrap();
        let mut vault = Vault::open(root).unwrap();
        let order =
            |v: &Vault| -> Vec<String> { v.file_order().iter().map(|f| f.path.clone()).collect() };
        assert_eq!(
            order(&vault),
            [
                "x.png",
                "m.md",
                "k.md",
                "a.md",
                "Z.md",
                "Untitled.md",
                "Templates/T.md",
                "Templates/Deep/N.md",
                "Proj/Plan.md",
                "B/y.md",
                "B/c.md",
            ]
        );
        for rel in ["Zeta new.md", "Aaa new.md", "B/Mid new.md"] {
            vault.create_note(rel, "x").unwrap();
        }
        // A file made since heads its own folder, not the list.
        assert_eq!(
            order(&vault),
            [
                "Aaa new.md",
                "Zeta new.md",
                "x.png",
                "m.md",
                "k.md",
                "a.md",
                "Z.md",
                "Untitled.md",
                "Templates/T.md",
                "Templates/Deep/N.md",
                "Proj/Plan.md",
                "B/Mid new.md",
                "B/y.md",
                "B/c.md",
            ]
        );
        // A modified file stays where it was.
        fs::write(root.join("a.md"), "changed").unwrap();
        vault.refresh_path(&root.join("a.md"));
        vault.rename("m.md", "m renamed.md").unwrap();
        assert_eq!(
            order(&vault)[..4],
            ["m renamed.md", "Aaa new.md", "Zeta new.md", "x.png"]
        );
        // A renamed folder heads its parent, its files in the order they had.
        vault.rename("B", "B moved").unwrap();
        assert_eq!(
            order(&vault),
            [
                "B moved/Mid new.md",
                "B moved/y.md",
                "B moved/c.md",
                "m renamed.md",
                "Aaa new.md",
                "Zeta new.md",
                "x.png",
                "k.md",
                "a.md",
                "Z.md",
                "Untitled.md",
                "Templates/T.md",
                "Templates/Deep/N.md",
                "Proj/Plan.md",
            ]
        );
        // One written from outside, seen by the watcher, goes first too.
        fs::write(root.join("Outside.md"), "x").unwrap();
        vault.refresh_path(&root.join("Outside.md"));
        assert_eq!(order(&vault)[..2], ["Outside.md", "B moved/Mid new.md"]);
        // A deleted file is forgotten: made again, it arrives anew.
        fs::remove_file(root.join("Aaa new.md")).unwrap();
        vault.refresh_path(&root.join("Aaa new.md"));
        assert!(!order(&vault).iter().any(|p| p == "Aaa new.md"));
    }

    /// The scan reads a file's size and times through walkdir's `Metadata`
    /// and a refresh through `std::fs`'s; a file neither touched must come
    /// out of both the same, or every refresh would reorder the lists that
    /// sort by time.
    #[test]
    fn a_scan_and_a_refresh_read_the_same_size_and_times() {
        let dir = sample_vault();
        let mut vault = Vault::open(dir.path()).unwrap();
        let scanned = vault.files().to_vec();
        assert!(!scanned.is_empty());
        assert!(scanned.iter().all(|f| f.mtime > 0 && f.ctime > 0));
        for file in &scanned {
            vault.refresh_path(&dir.path().join(&file.path));
        }
        assert_eq!(vault.files(), scanned);
    }

    #[test]
    fn refresh_path_tracks_files_folders_and_removals() {
        let dir = sample_vault();
        let mut vault = Vault::open(dir.path()).unwrap();
        let r = dir.path();
        fs::write(r.join("Projects/New.md"), "x").unwrap();
        assert_eq!(
            vault.refresh_path(&r.join("Projects/New.md")),
            vec![FileChange::Added("Projects/New.md".into())]
        );
        assert_eq!(
            vault.refresh_path(&r.join("Projects/New.md")),
            vec![FileChange::Modified("Projects/New.md".into())]
        );
        fs::create_dir_all(r.join("Moved/in")).unwrap();
        fs::write(r.join("Moved/in/a.md"), "a").unwrap();
        fs::write(r.join("Moved/.hidden.md"), "a").unwrap();
        assert_eq!(
            vault.refresh_path(&r.join("Moved")),
            vec![FileChange::Added("Moved/in/a.md".into())]
        );
        fs::remove_dir_all(r.join("Projects")).unwrap();
        let mut removed = vault.refresh_path(&r.join("Projects"));
        removed.sort_by(|a, b| a.path().cmp(b.path()));
        assert_eq!(
            removed,
            vec![
                FileChange::Removed("Projects/New.md".into()),
                FileChange::Removed("Projects/Plan.md".into())
            ]
        );
        assert!(vault.refresh_path(&r.join(".obsidian/app.json")).is_empty());
        assert!(vault.refresh_path(&r.join(".trash/x.md")).is_empty());
        assert!(vault.refresh_path(Path::new("/elsewhere/x.md")).is_empty());
        let paths: Vec<&str> = vault.files().iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec!["Board.canvas", "Moved/in/a.md", "Note.md", "pic.PNG"]
        );
        assert_eq!(vault.folders(), ["Moved", "Moved/in"]);
        fs::create_dir_all(r.join("Empty")).unwrap();
        assert!(vault.refresh_path(&r.join("Empty")).is_empty());
        assert_eq!(vault.folders(), ["Empty", "Moved", "Moved/in"]);
    }

    /// Obsidian's `graph.json`, as it writes it: `collapse-*` keys among the
    /// others, integers without a decimal point, and more digits of
    /// `centerStrength` than an `f32` field can hold.
    const GRAPH_JSON: &str = r#"{
  "collapse-filter": true,
  "search": "",
  "showTags": false,
  "colorGroups": [],
  "showArrow": false,
  "textFadeMultiplier": 0,
  "nodeSizeMultiplier": 1,
  "centerStrength": 0.518713248970312,
  "linkDistance": 250,
  "close": true
}"#;

    /// `templates.json` as Obsidian wrote it in the phase 3 probe: keys in
    /// the order they were first set, two-space indented, no trailing
    /// newline.
    const TEMPLATES_JSON: &str = r#"{
  "folder": "TProbeB",
  "dateFormat": "YYYY-MM-DD",
  "timeFormat": "HH:mm"
}"#;

    /// `daily-notes.json`, the same way.
    const DAILY_NOTES_JSON: &str = r#"{
  "format": "YYYY-MM-DD",
  "folder": "Journal"
}"#;

    #[test]
    fn the_plugin_configs_read_and_write_back_byte_identical() {
        let dir = sample_vault();
        fs::write(dir.path().join(".obsidian/templates.json"), TEMPLATES_JSON).unwrap();
        fs::write(
            dir.path().join(".obsidian/daily-notes.json"),
            DAILY_NOTES_JSON,
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();

        let templates = vault.templates_config().unwrap();
        assert_eq!(templates.folder.as_deref(), Some("TProbeB"));
        assert_eq!(templates.date_format.as_deref(), Some("YYYY-MM-DD"));
        assert_eq!(templates.time_format.as_deref(), Some("HH:mm"));
        vault.write_config("templates.json", &templates).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(".obsidian/templates.json")).unwrap(),
            TEMPLATES_JSON
        );

        let daily = vault.daily_notes_config().unwrap();
        assert_eq!(daily.format.as_deref(), Some("YYYY-MM-DD"));
        assert_eq!(daily.folder.as_deref(), Some("Journal"));
        assert_eq!(daily.template, None);
        vault.write_config("daily-notes.json", &daily).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(".obsidian/daily-notes.json")).unwrap(),
            DAILY_NOTES_JSON
        );
    }

    #[test]
    fn a_plugin_config_that_was_never_written_is_the_default() {
        // Neither file exists until a setting is changed, and a vault
        // without one is not an error.
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(
            vault.templates_config().unwrap(),
            TemplatesConfig::default()
        );
        assert_eq!(
            vault.daily_notes_config().unwrap(),
            DailyNotesConfig::default()
        );
    }

    #[test]
    fn a_cleared_templates_field_keeps_its_key() {
        // Obsidian writes the empty string rather than dropping the key.
        let dir = sample_vault();
        let cleared = r#"{
  "folder": "TProbeB",
  "dateFormat": "",
  "timeFormat": ""
}"#;
        fs::write(dir.path().join(".obsidian/templates.json"), cleared).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let templates = vault.templates_config().unwrap();
        assert_eq!(templates.date_format.as_deref(), Some(""));
        vault.write_config("templates.json", &templates).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(".obsidian/templates.json")).unwrap(),
            cleared
        );
    }

    #[test]
    fn writing_a_config_value_nothing_changed_rewrites_nothing() {
        let dir = sample_vault();
        fs::write(dir.path().join(".obsidian/graph.json"), GRAPH_JSON).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let graph = vault.graph_config().unwrap();
        vault.write_config("graph.json", &graph).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(".obsidian/graph.json")).unwrap(),
            GRAPH_JSON,
            "a value read and written back changed the file"
        );
    }

    /// Found by the Writer gate's harness: a file not in Obsidian's own
    /// layout (four spaces, a final newline, CRLF, `2.50`, `\/`) was
    /// reformatted by a write that changed nothing, through both writers.
    #[test]
    fn a_write_that_changes_nothing_leaves_a_file_in_its_own_layout() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/hotkeys.json");
        let text = "{\r\n    \"editor:toggle-bold\": [{\"key\": \"B\", \"modifiers\": [\"Mod\"]}],\r\n    \"zoom\": 2.50,\r\n    \"url\": \"a\\/b\"\r\n}\r\n";
        fs::write(&path, text).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let hotkeys: serde_json::Value = vault.read_config("hotkeys.json").unwrap().unwrap();
        vault.write_config("hotkeys.json", &hotkeys).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "merged");
        vault.replace_config("hotkeys.json", &hotkeys).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "replaced");
        // A real change is written, in Obsidian's layout.
        let mut changed = hotkeys.clone();
        changed["zoom"] = serde_json::json!(3);
        vault.write_config("hotkeys.json", &changed).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("\n  \"zoom\": 3,\n"));
    }

    #[test]
    fn writing_a_changed_setting_leaves_the_other_keys_alone() {
        let dir = sample_vault();
        fs::write(dir.path().join(".obsidian/graph.json"), GRAPH_JSON).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut graph = vault.graph_config().unwrap();
        graph.show_tags = Some(true);
        vault.write_config("graph.json", &graph).unwrap();
        let after = fs::read_to_string(dir.path().join(".obsidian/graph.json")).unwrap();
        assert_eq!(
            after,
            GRAPH_JSON.replace("\"showTags\": false", "\"showTags\": true"),
            "changing one setting rewrote more than its line"
        );
    }

    #[test]
    fn a_key_the_model_does_not_write_is_kept() {
        let dir = sample_vault();
        // `colorGroups` is skipped when empty, and `theme` is a key no
        // graph config models at all. Both have to survive a write.
        fs::write(
            dir.path().join(".obsidian/graph.json"),
            "{\n  \"colorGroups\": [],\n  \"theme\": \"moonstone\",\n  \"scale\": 1\n}",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let graph = vault.graph_config().unwrap();
        vault.write_config("graph.json", &graph).unwrap();
        let after = fs::read_to_string(dir.path().join(".obsidian/graph.json")).unwrap();
        assert!(after.contains("\"colorGroups\": []"), "{after}");
        assert!(after.contains("\"theme\": \"moonstone\""), "{after}");
    }

    #[test]
    fn a_nested_object_keeps_its_place_and_its_other_keys() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/types.json");
        fs::write(
            &path,
            "{\n  \"first\": 1,\n  \"types\": {\n    \"due\": \"date\",\n    \"owner\": \"text\"\n  },\n  \"last\": 2\n}",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut types = vault.property_types().unwrap();
        types.types.insert("due".into(), "datetime".into());
        vault.write_config("types.json", &types).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"first\": 1,\n  \"types\": {\n    \"due\": \"datetime\",\n    \"owner\": \"text\"\n  },\n  \"last\": 2\n}",
            "merging into a nested object moved keys"
        );
    }

    #[test]
    fn a_file_that_is_not_an_object_is_replaced() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/community-plugins.json");
        fs::write(&path, "[\n  \"old\"\n]").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let plugins: CommunityPlugins = vec!["new".to_string()];
        vault
            .write_config("community-plugins.json", &plugins)
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[\n  \"new\"\n]");
    }

    /// A config file with a byte order mark is still JSON once the mark is
    /// off. Parsing it with the mark fails, which used to mean the file was
    /// replaced wholesale and every key Scoria does not model was lost.
    #[test]
    fn a_config_file_with_a_byte_order_mark_keeps_its_keys_and_its_mark() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/app.json");
        let original =
            "\u{feff}{\n  \"trashOption\": \"local\",\n  \"somethingScoriaDoesNotModel\": 7\n}";
        fs::write(&path, original).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut app = vault.app_config().unwrap();
        assert_eq!(
            app.trash_option.as_deref(),
            Some("local"),
            "the mark stopped the file being read"
        );
        app.vim_mode = Some(true);
        vault.write_config("app.json", &app).unwrap();

        let written = fs::read_to_string(&path).unwrap();
        assert!(
            written.starts_with('\u{feff}'),
            "the user's byte order mark was dropped: {written:?}"
        );
        assert!(
            written.contains("\"somethingScoriaDoesNotModel\": 7"),
            "a key Scoria does not model was lost: {written}"
        );
        assert!(written.contains("\"vimMode\": true"), "{written}");
        assert!(written.contains("\"trashOption\": \"local\""), "{written}");
    }

    /// The Excluded files page's writes, against the bytes Obsidian 1.15.1
    /// wrote for the same edits (2026-11-16, `excluded-files.mjs` step s08):
    /// a rule appended, a duplicate kept, the last one deleted leaving
    /// `null`, and the key Scoria does not model where it was.
    #[test]
    fn excluded_files_edits_write_the_bytes_obsidian_wrote() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/app.json");
        fs::write(
            &path,
            "{\n  \"userIgnoreFilters\": [\n    \"Archive/\"\n  ],\n  \"probeUnknownKey\": {\n    \"kept\": true\n  }\n}",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut app = vault.app_config().unwrap();
        let mut rules = app.ignore_filters().to_vec();
        rules.push("Drafts/".into());
        app.set_ignore_filters(rules.clone());
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"userIgnoreFilters\": [\n    \"Archive/\",\n    \"Drafts/\"\n  ],\n  \"probeUnknownKey\": {\n    \"kept\": true\n  }\n}"
        );
        rules.push("/\\.png$/".into());
        rules.push("Drafts/".into());
        app.set_ignore_filters(rules);
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"userIgnoreFilters\": [\n    \"Archive/\",\n    \"Drafts/\",\n    \"/\\\\.png$/\",\n    \"Drafts/\"\n  ],\n  \"probeUnknownKey\": {\n    \"kept\": true\n  }\n}"
        );
        app.set_ignore_filters(Vec::new());
        vault.write_config("app.json", &app).unwrap();
        let cleared = "{\n  \"userIgnoreFilters\": null,\n  \"probeUnknownKey\": {\n    \"kept\": true\n  }\n}";
        assert_eq!(fs::read_to_string(&path).unwrap(), cleared);
        // Read back, the `null` stays put when another setting is written.
        let mut app = vault.app_config().unwrap();
        assert!(app.ignore_filters().is_empty());
        app.vim_mode = Some(true);
        vault.write_config("app.json", &app).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"userIgnoreFilters\": null"), "{written}");
    }

    /// A config file nothing can parse is a file nothing may overwrite:
    /// reading it gave defaults, so writing it would put those defaults on
    /// disk in place of everything the user had. Both the merging write
    /// and the whole-file one refuse, and the bytes stay exactly as they
    /// were.
    /// The scout's reproduction: `bookmarks.json` did not exist when the
    /// vault was opened, another program wrote it with one bookmark, and a
    /// bookmark was then added here from the (empty) list in hand.
    #[test]
    fn a_bookmark_another_program_added_survives_one_added_here() {
        use scoria_formats::bookmarks::{Bookmark, Bookmarks};
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/bookmarks.json");
        let mut held = vault.bookmarks().unwrap();
        std::fs::write(
            &path,
            r#"{"items": [{"type": "file", "ctime": 1798221700000, "path": "Beta.md", "futureField": 1}], "futureKey": 1}"#,
        )
        .unwrap();
        assert!(vault.config_changed_outside("bookmarks.json"));
        held.items
            .push(Bookmark::file("Alpha.md", None, None, 1798221700149));
        vault.write_bookmarks(&held).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{
  "items": [
    {
      "type": "file",
      "ctime": 1798221700000,
      "path": "Beta.md",
      "futureField": 1
    },
    {
      "type": "file",
      "ctime": 1798221700149,
      "path": "Alpha.md"
    }
  ],
  "futureKey": 1
}"#
        );
        // The list in hand is behind the file until it is read again.
        assert!(vault.config_behind("bookmarks.json"));
        assert!(!vault.config_changed_outside("bookmarks.json"));
        let held: Bookmarks = vault.bookmarks().unwrap();
        assert_eq!(held.items.len(), 2);
        assert!(!vault.config_behind("bookmarks.json"));

        // A bookmark removed there and another removed here: both go, and
        // the one neither touched stays.
        let gamma = Bookmark::file("Gamma.md", None, None, 1798221700200);
        let mut held = held;
        held.items.push(gamma);
        vault.write_bookmarks(&held).unwrap();
        let three = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, three.replace("Beta.md", "Moved.md")).unwrap();
        held.items.retain(|b| b.path() != Some("Alpha.md"));
        vault.write_bookmarks(&held).unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(
            after.contains("Moved.md") && after.contains("Gamma.md"),
            "{after}"
        );
        assert!(
            !after.contains("Alpha.md") && !after.contains("Beta.md"),
            "{after}"
        );
        assert!(after.contains("\"futureKey\": 1"), "{after}");
    }

    /// The scout's second reproduction: `app.json` rewritten by another
    /// program between two settings changed here.
    #[test]
    fn a_setting_another_program_changed_is_not_taken_back() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/app.json");
        let mut app = vault.app_config().unwrap();
        app.show_line_number = Some(true);
        vault.write_config("app.json", &app).unwrap();
        assert!(!vault.config_changed_outside("app.json"));
        // Tabs, a trailing newline, a key Scoria holds turned off, one it
        // holds added, one it does not model.
        std::fs::write(
            &path,
            "{\n\t\"showLineNumber\": false,\n\t\"vimMode\": true,\n\t\"tabSize\": 8,\n\t\"futureKey\": {\"b\": 1, \"a\": 2}\n}\n",
        )
        .unwrap();
        assert!(vault.config_changed_outside("app.json"));
        app.readable_line_length = Some(false);
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{
  "showLineNumber": false,
  "vimMode": true,
  "tabSize": 8,
  "futureKey": {
    "b": 1,
    "a": 2
  },
  "readableLineLength": false
}"#
        );
        // Written again from the same value in hand, still behind the
        // file: the other program's keys are not taken back now either.
        assert!(vault.config_behind("app.json"));
        app.readable_line_length = Some(true);
        vault.write_config("app.json", &app).unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("\"showLineNumber\": false"), "{after}");
        assert!(after.contains("\"readableLineLength\": true"), "{after}");
        // Read again, the value in hand is the file, and a write that
        // changes nothing leaves the bytes alone.
        let app = vault.app_config().unwrap();
        assert_eq!(app.show_line_number, Some(false));
        assert!(!vault.config_behind("app.json"));
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
    }

    /// A file another program changed to say what this write says anyway
    /// is left byte for byte, in its own layout.
    #[test]
    fn a_change_the_other_program_already_made_writes_nothing() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/app.json");
        let mut app = vault.app_config().unwrap();
        let theirs = "{\"readableLineLength\":false,   \"x\": 1}\n";
        std::fs::write(&path, theirs).unwrap();
        app.readable_line_length = Some(false);
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    /// `hotkeys.json` is written whole: an entry removed here leaves the
    /// file, and one another program added meanwhile stays.
    #[test]
    fn a_whole_write_keeps_an_entry_another_program_added() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/hotkeys.json");
        std::fs::write(
            &path,
            r#"{"editor:toggle-bold":[{"modifiers":["Mod","Shift"],"key":"B"}],"app:reload":[]}"#,
        )
        .unwrap();
        let mut held: serde_json::Map<String, serde_json::Value> =
            vault.read_config("hotkeys.json").unwrap().unwrap();
        std::fs::write(
            &path,
            r#"{"editor:toggle-bold":[{"modifiers":["Mod","Shift"],"key":"B"}],"app:reload":[],"future:command":[]}"#,
        )
        .unwrap();
        held.shift_remove("app:reload");
        vault.replace_config("hotkeys.json", &held).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{
  "editor:toggle-bold": [
    {
      "modifiers": [
        "Mod",
        "Shift"
      ],
      "key": "B"
    }
  ],
  "future:command": []
}"#
        );
    }

    /// There was no `switcher.json`, so the options in hand are Obsidian's
    /// starting set; another program then writes the file with one of them
    /// turned off, and another is turned on here.
    #[test]
    fn a_file_made_outside_is_merged_against_the_defaults_in_hand() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/switcher.json");
        let mut held = vault.switcher_config().unwrap();
        assert_eq!(held.show_attachments, Some(true));
        std::fs::write(
            &path,
            r#"{"showExistingOnly": false, "showAttachments": false, "showAllFileTypes": false, "futureKey": 1}"#,
        )
        .unwrap();
        held.show_existing_only = Some(true);
        vault.write_config("switcher.json", &held).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"showExistingOnly\": true,\n  \"showAttachments\": false,\n  \"showAllFileTypes\": false,\n  \"futureKey\": 1\n}"
        );
    }

    /// A file another program left unparseable is refused like any other,
    /// and a file it removed is written as a new one.
    #[test]
    fn a_file_broken_or_removed_outside_is_refused_or_made_again() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/app.json");
        let mut app = vault.app_config().unwrap();
        std::fs::write(&path, "{\"showLineNumber\": tr").unwrap();
        app.readable_line_length = Some(false);
        assert!(matches!(
            vault.write_config("app.json", &app),
            Err(VaultError::Unparseable(_))
        ));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"showLineNumber\": tr"
        );
        std::fs::remove_file(&path).unwrap();
        vault.write_config("app.json", &app).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"readableLineLength\": false"));
    }

    #[test]
    fn the_layout_is_written_whole_and_an_unparseable_one_is_kept_beside_it() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/workspace.json");
        let copy = dir.path().join(".obsidian").join(UNREADABLE_LAYOUT);
        let layout = serde_json::json!({"main": {"id": "a"}, "active": "a"});
        // No file: made, nothing set aside.
        assert_eq!(vault.write_workspace_json(&layout).unwrap(), None);
        let written = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            written,
            "{\n  \"main\": {\n    \"id\": \"a\"\n  },\n  \"active\": \"a\"\n}"
        );
        // Another program's layout, read by nobody here: replaced whole,
        // not merged into, and nothing set aside.
        assert!(vault.workspace_json().unwrap().is_some());
        std::fs::write(
            &path,
            r#"{"main":{"id":"b","extra":1},"active":"b","theirs":true}"#,
        )
        .unwrap();
        assert_eq!(vault.write_workspace_json(&layout).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), written);
        assert!(!copy.exists());
        // The same layout again: nothing written.
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(vault.write_workspace_json(&layout).unwrap(), None);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            before
        );
        // A file cut short: its bytes are kept beside it, then it is written.
        let cut = &written[..20];
        std::fs::write(&path, cut).unwrap();
        assert_eq!(
            vault.write_workspace_json(&layout).unwrap().as_deref(),
            Some(UNREADABLE_LAYOUT)
        );
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), cut);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), written);
        // The layout is written again a second after every change to it:
        // the copy is made once, and none of those writes touches it.
        for id in ["b", "c", "d"] {
            let next = serde_json::json!({"main": {"id": id}, "active": id});
            assert_eq!(vault.write_workspace_json(&next).unwrap(), None);
            assert_eq!(vault.write_workspace_json(&next).unwrap(), None);
        }
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), cut);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"d\""));
    }

    /// A layout that was half written when the vault was opened and whole
    /// by the time this window's is saved: it was never read, so it is set
    /// aside like the half the start found, not written over unseen.
    #[test]
    fn a_layout_that_did_not_parse_when_read_is_set_aside_though_it_parses_now() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/workspace.json");
        let copy = dir.path().join(".obsidian").join(UNREADABLE_LAYOUT);
        let theirs = r#"{"main":{"id":"theirs","type":"split"},"active":"theirs"}"#;
        std::fs::write(&path, &theirs[..25]).unwrap();
        assert!(vault.workspace_json().is_err());
        std::fs::write(&path, theirs).unwrap();
        let layout = serde_json::json!({"main": {"id": "a"}, "active": "a"});
        assert_eq!(
            vault.write_workspace_json(&layout).unwrap().as_deref(),
            Some(UNREADABLE_LAYOUT)
        );
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), theirs);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"a\""));
        // Read or written since, another program's layout is replaced
        // whole and the copy stays as it is.
        std::fs::write(&path, r#"{"main":{"id":"later"}}"#).unwrap();
        assert_eq!(vault.write_workspace_json(&layout).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), theirs);
    }

    /// A config file that is not UTF-8 read as an error and left defaults
    /// in hand; a write of those must not replace it.
    #[test]
    fn a_config_file_that_is_not_text_is_refused_rather_than_replaced() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let path = dir.path().join(".obsidian/app.json");
        // `{"vimMode":true}` as UTF-16 with its byte order mark.
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(
            "{\"vimMode\":true}"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        std::fs::write(&path, &utf16).unwrap();
        assert!(vault.app_config().is_err());
        let app = AppConfig {
            show_line_number: Some(true),
            ..AppConfig::default()
        };
        for whole in [false, true] {
            let written = if whole {
                vault.replace_config("app.json", &app)
            } else {
                vault.write_config("app.json", &app)
            };
            assert!(matches!(written, Err(VaultError::Unparseable(_))));
            assert_eq!(std::fs::read(&path).unwrap(), utf16);
        }
    }

    #[test]
    fn unparsable_json_is_refused_rather_than_replaced() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/types.json");
        let broken = "{\n  \"types\": { \"due\": \"date\", },\n}";
        fs::write(&path, broken).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut types = PropertyTypes::default();
        types.types.insert("owner".into(), "text".into());

        let err = vault.write_config("types.json", &types).unwrap_err();
        assert!(matches!(err, VaultError::Unparseable(_)), "{err:?}");
        assert!(err.to_string().contains("types.json"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), broken, "bytes changed");

        let err = vault.replace_config("types.json", &types).unwrap_err();
        assert!(matches!(err, VaultError::Unparseable(_)), "{err:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), broken, "bytes changed");
    }

    /// A zero-byte config file is not an unparseable one: there is nothing
    /// in it to keep. It reads as missing, and a setting written to it is
    /// written as to a new file, where refusing would leave the setting
    /// unwritable for good. A mark on its own stays the file's.
    #[test]
    fn an_empty_config_file_reads_as_missing_and_takes_a_write() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/types.json");
        let vault = Vault::open(dir.path()).unwrap();
        let mut types = PropertyTypes::default();
        types.types.insert("owner".into(), "text".into());
        for (empty, mark) in [("", ""), ("\n", ""), ("\u{feff}", "\u{feff}")] {
            fs::write(&path, empty).unwrap();
            let read: Option<PropertyTypes> = vault.read_config("types.json").unwrap();
            assert!(read.is_none(), "{empty:?} read as {read:?}");
            vault.write_config("types.json", &types).unwrap();
            let written = fs::read_to_string(&path).unwrap();
            assert!(written.starts_with(&format!("{mark}{{")), "{written:?}");
            assert!(written.contains("\"owner\": \"text\""), "{written}");
        }
    }

    /// A key taken out of `types.json` (a property set back to Automatic,
    /// renamed or deleted everywhere) has to leave the file, which a merging
    /// write cannot do: it keeps every key the file had. The whole-file
    /// write drops it and still carries a key the type does not know.
    #[test]
    fn a_type_taken_out_of_types_json_leaves_the_file() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/types.json");
        fs::write(
            &path,
            "{\n  \"types\": {\n    \"count\": \"number\",\n    \"due\": \"date\"\n  },\n  \"later\": 1\n}",
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut types: PropertyTypes =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        types.types.shift_remove("count");

        vault.write_config("types.json", &types).unwrap();
        assert!(
            fs::read_to_string(&path).unwrap().contains("count"),
            "a merge keeps it"
        );

        vault.replace_config("types.json", &types).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert!(!written.contains("count"), "{written}");
        assert!(written.contains("\"due\": \"date\""), "{written}");
        assert!(written.contains("\"later\": 1"), "{written}");
    }

    /// A file that is valid JSON but not the shape the type expects is a
    /// different case: nothing is lost by writing it, because the merge
    /// keeps every key it did not change.
    #[test]
    fn json_of_the_wrong_shape_is_still_merged_into() {
        let dir = sample_vault();
        let path = dir.path().join(".obsidian/types.json");
        fs::write(&path, "{\"types\": 7, \"future\": \"kept\"}").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut types = PropertyTypes::default();
        types.types.insert("due".into(), "date".into());
        vault.write_config("types.json", &types).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"due\": \"date\""), "{written}");
        assert!(written.contains("\"future\": \"kept\""), "{written}");
    }

    #[test]
    fn rejects_non_directories() {
        let dir = sample_vault();
        assert!(matches!(
            Vault::open(dir.path().join("Note.md")),
            Err(VaultError::NotADirectory(_))
        ));
    }

    #[test]
    fn a_write_path_stays_inside_the_vault_and_off_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        fs::create_dir_all(r.join("Sub")).unwrap();
        fs::write(r.join("Sub/a.md"), "a").unwrap();
        let vault = Vault::open(r).unwrap();
        assert_eq!(
            vault.write_path("Sub/a.md").unwrap(),
            r.join("Sub").join("a.md")
        );
        assert_eq!(
            vault.write_path("New/b.md").unwrap(),
            r.join("New").join("b.md")
        );
        assert!(matches!(
            vault.write_path("../x.md"),
            Err(VaultError::OutsideVault(_))
        ));
        assert!(matches!(
            vault.write_path("Sub/../../x.md"),
            Err(VaultError::OutsideVault(_))
        ));
        assert!(matches!(
            vault.write_path("/etc/passwd"),
            Err(VaultError::OutsideVault(_))
        ));
        assert!(matches!(
            vault.write_path(""),
            Err(VaultError::OutsideVault(_))
        ));
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("secret"), "s").unwrap();
            std::os::unix::fs::symlink(outside.path(), r.join("Link")).unwrap();
            std::os::unix::fs::symlink(outside.path().join("secret"), r.join("note.md")).unwrap();
            // A linked folder on the way, and a linked file at the end.
            assert!(matches!(
                vault.write_path("Link/x.md"),
                Err(VaultError::Symlink(_))
            ));
            assert!(matches!(
                vault.write_path("note.md"),
                Err(VaultError::Symlink(_))
            ));
            assert!(vault.write_bytes("note.md", b"x").is_err());
            // Nothing outside changed, and the link itself is still a link.
            assert_eq!(
                fs::read_to_string(outside.path().join("secret")).unwrap(),
                "s"
            );
            assert!(fs::symlink_metadata(r.join("note.md"))
                .unwrap()
                .file_type()
                .is_symlink());
            // A link may be moved or removed as an entry, not written through.
            assert!(vault.entry_path("note.md").is_ok());
            assert!(matches!(
                vault.entry_path("Link/x.md"),
                Err(VaultError::Symlink(_))
            ));
            // The open itself refuses a link that appears after the check.
            assert!(write_no_follow(&r.join("note.md"), b"x").is_err());
        }
        vault.write_bytes("Sub/a.md", b"b").unwrap();
        assert_eq!(fs::read_to_string(r.join("Sub/a.md")).unwrap(), "b");
    }

    /// The names in `dir` that are a config write's temporary file.
    fn temps_in(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| config_temp_pid(name).is_some())
            .collect()
    }

    /// Whether this process is stopped by permission bits at all (root is
    /// not, and neither is a Windows folder's read-only flag).
    #[cfg(unix)]
    fn permissions_bind(dir: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let probe = dir.join("probe-dir");
        fs::create_dir(&probe).unwrap();
        fs::set_permissions(&probe, fs::Permissions::from_mode(0o555)).unwrap();
        let bound = fs::write(probe.join("x"), "").is_err();
        fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&probe).unwrap();
        bound
    }

    #[test]
    fn a_config_file_is_replaced_by_a_rename_and_no_temporary_file_stays() {
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("app.json");
        #[cfg(unix)]
        let before = {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            fs::metadata(&path).unwrap().ino()
        };
        // Held open across the write: a reader that had the old file keeps
        // reading the old file, whole.
        let reader = fs::File::open(&path).unwrap();
        // Counted as a write under way from the temporary file on.
        let seen_writing = std::cell::Cell::new(false);
        write_config_file_with(
            &path,
            b"{\"vimMode\":false}",
            &|file| {
                seen_writing.set(write_in_flight() && !temps_in(&config).is_empty());
                file.sync_data()
            },
            None,
            true,
        )
        .unwrap();
        assert!(seen_writing.get());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"vimMode\":false}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
        #[cfg(unix)]
        {
            use std::io::Read;
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let after = fs::metadata(&path).unwrap();
            assert_ne!(after.ino(), before);
            assert_eq!(after.permissions().mode() & 0o7777, 0o600);
            let mut old = String::new();
            (&reader).read_to_string(&mut old).unwrap();
            assert_eq!(old, r#"{"vimMode":true}"#);
        }
        drop(reader);
        // A file that is not there yet is made the same way.
        let new = config.join("new.json");
        write_config_file(&new, b"{}").unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "{}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
        // And through the vault's own write, whose bytes are as before.
        let vault = Vault::open(dir.path()).unwrap();
        let mut app = vault.app_config().unwrap();
        app.readable_line_length = Some(false);
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"vimMode\": false,\n  \"readableLineLength\": false\n}"
        );
        assert_eq!(temps_in(&config), Vec::<String>::new());
    }

    /// Where the rename cannot be the write, the write is the one in place
    /// it always was, and says nothing when it works.
    #[cfg(unix)]
    #[test]
    fn a_config_write_that_cannot_rename_is_made_in_place() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("app.json");
        let ino = |p: &Path| fs::metadata(p).unwrap().ino();
        let before = ino(&path);
        // A second name for the file: a rename would leave it the old bytes.
        let twin = dir.path().join("twin.json");
        fs::hard_link(&path, &twin).unwrap();
        write_config_file(&path, b"{\"a\":1}").unwrap();
        assert_eq!(ino(&path), before);
        assert_eq!(fs::read_to_string(&twin).unwrap(), "{\"a\":1}");
        fs::remove_file(&twin).unwrap();
        // The sync fails (a share that refuses it): in place.
        write_config_file_with(
            &path,
            b"{\"a\":2}",
            &|_| Err(std::io::Error::other("no")),
            None,
            true,
        )
        .unwrap();
        assert_eq!(ino(&path), before);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
        // A pipe is written into, not replaced by a file.
        let pipe = config.join("pipe.json");
        let c = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let reader = std::thread::spawn({
            let pipe = pipe.clone();
            move || fs::read_to_string(pipe).unwrap()
        });
        write_config_file(&pipe, b"piped").unwrap();
        assert_eq!(reader.join().unwrap(), "piped");
        assert!(!fs::symlink_metadata(&pipe).unwrap().is_file());
        // A symbolic link is refused as it was, inside the vault or not,
        // and what it points at is not written.
        let link = config.join("link.json");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(write_config_file(&link, b"x").is_err());
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        fs::remove_file(&link).unwrap();
        if !permissions_bind(dir.path()) {
            return;
        }
        // A folder that takes no new file, the file itself writable.
        fs::set_permissions(&config, fs::Permissions::from_mode(0o555)).unwrap();
        let written = write_config_file(&path, b"{\"a\":3}");
        fs::set_permissions(&config, fs::Permissions::from_mode(0o755)).unwrap();
        written.unwrap();
        assert_eq!(ino(&path), before);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":3}");
        // A read-only file stays one, though its folder would take the
        // rename: refused, bytes and inode as they were.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_config_file(&path, b"{\"a\":4}").is_err());
        assert_eq!(ino(&path), before);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":3}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
    }

    /// Another program holding the file open without sharing its deletion:
    /// the rename is refused, and the write goes in place.
    #[cfg(windows)]
    #[test]
    fn a_config_file_another_program_holds_open_is_still_written() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("app.json");
        // FILE_SHARE_READ | FILE_SHARE_WRITE, no FILE_SHARE_DELETE.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&path)
            .unwrap();
        write_config_file(&path, b"{\"a\":1}").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":1}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
        drop(held);
        // And one opened the ordinary way does not stop the rename.
        let held = fs::File::open(&path).unwrap();
        write_config_file(&path, b"{\"a\":2}").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        assert_eq!(temps_in(&config), Vec::<String>::new());
        drop(held);
    }

    #[test]
    fn stale_temporary_files_are_removed_and_nothing_else() {
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let stale = [
            config.join(".workspace.json.4242-7.scoria-tmp"),
            config.join("plugins/x/.data.json.4242-8.scoria-tmp"),
        ];
        let kept = [
            config.join(".hidden.json"),
            config.join("app.json.scoria-tmp"),
            config.join("workspace.json.unreadable"),
            config.join("snippets.scoria-tmp"),
            dir.path().join(".Note.md.1-1.scoria-tmp"),
            // Dot files that end the same way and are not of Scoria's
            // making: no process id and count in digits.
            config.join("plugins/x/.notes.scoria-tmp"),
            config.join(".app.json.scoria-tmp"),
            config.join(".app.json.12-.scoria-tmp"),
            config.join(".app.json.x-1.scoria-tmp"),
            config.join("..1-1.scoria-tmp"),
            // This process's own: a write of it may be under way.
            config.join(format!(
                ".workspace.json.{}-3.scoria-tmp",
                std::process::id()
            )),
        ];
        for file in stale.iter().chain(&kept) {
            fs::write(file, "x").unwrap();
        }
        // A folder under the name is not a file of Scoria's.
        fs::create_dir(config.join(".dir.1-1.scoria-tmp")).unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        // Opening removes nothing: a tool that only reads may open a vault.
        assert!(stale.iter().all(|file| file.exists()));
        assert_eq!(vault.remove_stale_config_temps(), 2);
        assert!(stale.iter().all(|file| !file.exists()));
        assert!(kept.iter().all(|file| file.exists()));
        assert!(config.join(".dir.1-1.scoria-tmp").is_dir());
        assert_eq!(vault.remove_stale_config_temps(), 0);
        // A temporary file is no file of the vault and no config file.
        assert!(vault.files().iter().all(|f| !f.path.contains("scoria-tmp")));
    }

    #[test]
    fn a_temporary_file_removed_before_its_rename_is_made_again_never_written_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        fs::write(&path, "{\"old\":1}").unwrap();
        let inode = |p: &Path| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                fs::metadata(p).unwrap().ino()
            }
            #[cfg(not(unix))]
            {
                let _ = p;
                0
            }
        };
        let before = inode(&path);
        // Another Scoria's sweep removes the temporary file while it is
        // being synced: the first time only, then twice in a row.
        let sweep = |times: usize| {
            let left = std::cell::Cell::new(times);
            let folder = dir.path().to_path_buf();
            move |_: &std::fs::File| {
                if left.get() > 0 {
                    left.set(left.get() - 1);
                    for temp in temps_in(&folder) {
                        fs::remove_file(folder.join(temp)).unwrap();
                    }
                }
                Ok(())
            }
        };
        let once = sweep(1);
        assert!(write_config_file_with(&path, b"{\"new\":2}", &once, None, false).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"new\":2}");
        // Renamed over, not written into.
        #[cfg(unix)]
        assert_ne!(inode(&path), before);
        let _ = before;
        let always = sweep(2);
        let err =
            write_config_file_with(&path, b"{\"newer\":3}", &always, None, false).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert!(is_temp_gone(&err), "{err}");
        // The file is as it was, whole: no write in place.
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"new\":2}");
        assert_eq!(temps_in(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn an_unreadable_layout_never_replaces_an_earlier_different_copy() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let config = dir.path().join(".obsidian");
        let path = config.join("workspace.json");
        let layout = serde_json::json!({"main": {"id": "a"}});
        let aside = |junk: &str| {
            fs::write(&path, junk).unwrap();
            let said = vault.unreadable_layout_name();
            let name = vault.write_workspace_json(&layout).unwrap().unwrap();
            // The notice at the start names the file the write then makes.
            assert_eq!(said, name);
            assert!(fs::read_to_string(&path).unwrap().contains("\"a\""));
            name
        };
        assert_eq!(aside("{one"), "workspace.json.unreadable");
        assert_eq!(aside("{two"), "workspace.json.unreadable.2");
        // The same broken bytes again are the copy already kept.
        assert_eq!(aside("{one"), "workspace.json.unreadable");
        assert_eq!(aside("{three"), "workspace.json.unreadable.3");
        assert_eq!(aside("{four"), "workspace.json.unreadable.4");
        assert_eq!(aside("{five"), "workspace.json.unreadable.5");
        // Past the bound the newest goes and the earliest stay.
        assert_eq!(aside("{six"), "workspace.json.unreadable.5");
        let held = |name: &str| fs::read_to_string(config.join(name)).unwrap();
        assert_eq!(held("workspace.json.unreadable"), "{one");
        assert_eq!(held("workspace.json.unreadable.2"), "{two");
        assert_eq!(held("workspace.json.unreadable.4"), "{four");
        assert_eq!(held("workspace.json.unreadable.5"), "{six");
        assert!(!config.join("workspace.json.unreadable.6").exists());
        // A name freed by hand is taken again.
        fs::remove_file(config.join("workspace.json.unreadable.2")).unwrap();
        assert_eq!(aside("{seven"), "workspace.json.unreadable.2");
        assert_eq!(temps_in(&config), Vec::<String>::new());
    }

    /// A folder or a symbolic link under a copy's name is no copy: it is
    /// neither read nor written, and the layout is saved all the same.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_layout_goes_past_a_name_that_is_no_file() {
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let config = dir.path().join(".obsidian");
        let path = config.join("workspace.json");
        let outside = dir.path().join("outside.txt");
        fs::write(&outside, "{one").unwrap();
        fs::create_dir(config.join("workspace.json.unreadable")).unwrap();
        std::os::unix::fs::symlink(&outside, config.join("workspace.json.unreadable.2")).unwrap();
        let layout = serde_json::json!({"main": {"id": "a"}});
        fs::write(&path, "{one").unwrap();
        assert_eq!(
            vault.unreadable_layout_name(),
            "workspace.json.unreadable.3"
        );
        assert_eq!(
            vault.write_workspace_json(&layout).unwrap().as_deref(),
            Some("workspace.json.unreadable.3")
        );
        assert_eq!(
            fs::read_to_string(config.join("workspace.json.unreadable.3")).unwrap(),
            "{one"
        );
        assert!(fs::read_to_string(&path).unwrap().contains("\"a\""));
        assert!(config.join("workspace.json.unreadable").is_dir());
        assert!(
            fs::symlink_metadata(config.join("workspace.json.unreadable.2"))
                .unwrap()
                .is_symlink()
        );
        // All five names taken, the last two by files: the last file goes.
        fs::write(config.join("workspace.json.unreadable.4"), "{four").unwrap();
        fs::create_dir(config.join("workspace.json.unreadable.5")).unwrap();
        fs::write(&path, "{six").unwrap();
        assert_eq!(
            vault.write_workspace_json(&layout).unwrap().as_deref(),
            Some("workspace.json.unreadable.4")
        );
        assert_eq!(
            fs::read_to_string(config.join("workspace.json.unreadable.3")).unwrap(),
            "{one"
        );
        assert_eq!(fs::read_to_string(&outside).unwrap(), "{one");
    }

    /// Another program writes the file while the temporary file is waited
    /// for: the rename is not made over it, and the caller is told.
    #[test]
    fn a_config_file_changed_during_the_write_is_not_renamed_over() {
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("app.json");
        let was = fs::read(&path).unwrap();
        let theirs = b"{\"vimMode\":true,\"theirs\":1}";
        let outside = |_: &fs::File| fs::write(&path, theirs);
        let written =
            write_config_file_with(&path, b"{\"ours\":1}", &outside, Some(Some(&was)), true)
                .unwrap();
        assert!(!written);
        assert_eq!(fs::read(&path).unwrap(), theirs);
        assert_eq!(temps_in(&config), Vec::<String>::new());
        // Unchanged, it is written; and so is a file that was not there
        // and still is not.
        let quiet = |file: &fs::File| file.sync_data();
        assert!(write_config_file_with(&path, b"{}", &quiet, Some(Some(theirs)), true).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        let new = config.join("new.json");
        assert!(write_config_file_with(&new, b"{}", &quiet, Some(None), true).unwrap());
        // One that appeared meanwhile is not written over.
        let other = config.join("other.json");
        let appears = |_: &fs::File| fs::write(&other, "{\"theirs\":2}");
        assert!(!write_config_file_with(&other, b"{}", &appears, Some(None), true).unwrap());
        assert_eq!(fs::read_to_string(&other).unwrap(), "{\"theirs\":2}");
        // Through the vault: the change another program made in that
        // moment is merged around, not lost. (The moment itself cannot be
        // made here; the file changed just before is the same merge.)
        let vault = Vault::open(dir.path()).unwrap();
        fs::write(&path, "{\"vimMode\":true}").unwrap();
        let mut app = vault.app_config().unwrap();
        fs::write(&path, "{\"vimMode\":true,\"theirs\":1}").unwrap();
        app.readable_line_length = Some(false);
        vault.write_config("app.json", &app).unwrap();
        let after: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["theirs"], 1);
        assert_eq!(after["readableLineLength"], false);
    }

    /// The new file has the old one's group and, on Linux, its extended
    /// attributes; the write in place kept both.
    #[cfg(unix)]
    #[test]
    fn a_renamed_config_file_keeps_its_group_and_extended_attributes() {
        use std::os::unix::fs::MetadataExt;
        let dir = sample_vault();
        let config = dir.path().join(".obsidian");
        let path = config.join("app.json");
        let before = fs::metadata(&path).unwrap();
        // A group of this process other than the one new files get, when
        // it has one.
        let mut groups = [0 as libc::gid_t; 64];
        let n = unsafe { libc::getgroups(64, groups.as_mut_ptr()) };
        let other = groups[..usize::try_from(n).unwrap_or(0)]
            .iter()
            .copied()
            .find(|gid| *gid != before.gid())
            .filter(|gid| std::os::unix::fs::chown(&path, None, Some(*gid)).is_ok());
        #[cfg(target_os = "linux")]
        let labelled = {
            let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
            let set = unsafe {
                libc::setxattr(
                    c.as_ptr(),
                    c"user.scoria.test".as_ptr(),
                    b"kept".as_ptr().cast(),
                    4,
                    0,
                )
            };
            (set == 0).then_some(c)
        };
        write_config_file(&path, b"{\"a\":1}").unwrap();
        let after = fs::metadata(&path).unwrap();
        assert_ne!(after.ino(), before.ino(), "written by rename");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":1}");
        if let Some(gid) = other {
            assert_eq!(after.gid(), gid);
        }
        #[cfg(target_os = "linux")]
        if let Some(c) = labelled {
            let mut value = [0u8; 16];
            let n = unsafe {
                libc::getxattr(
                    c.as_ptr(),
                    c"user.scoria.test".as_ptr(),
                    value.as_mut_ptr().cast(),
                    16,
                )
            };
            assert_eq!(&value[..usize::try_from(n).unwrap()], b"kept");
        }
        assert_eq!(temps_in(&config), Vec::<String>::new());
    }

    /// Every config file's rename is followed by a sync of the folder but
    /// the layout's, which is written too often to wait for it.
    #[cfg(unix)]
    #[test]
    fn the_folder_is_synced_after_every_config_write_but_the_layouts() {
        use std::os::unix::fs::MetadataExt;
        let dir = sample_vault();
        let vault = Vault::open(dir.path()).unwrap();
        let config = dir.path().join(".obsidian");
        let syncs = || FOLDER_SYNCS.with(std::cell::Cell::get);
        let ino = |name: &str| fs::metadata(config.join(name)).unwrap().ino();
        let mut app = vault.app_config().unwrap();
        app.readable_line_length = Some(false);
        let (before, was) = (syncs(), ino("app.json"));
        vault.write_config("app.json", &app).unwrap();
        assert_eq!(syncs(), before + 1);
        assert_ne!(ino("app.json"), was, "written by rename");
        vault
            .replace_config("hotkeys.json", &serde_json::json!({"a": []}))
            .unwrap();
        assert_eq!(syncs(), before + 2);
        // The layout: renamed all the same, the file's own bytes waited for
        // (a_config_file_is_replaced_by_a_rename…), the folder not.
        let layout = serde_json::json!({"main": {"id": "a"}});
        vault.write_workspace_json(&layout).unwrap();
        let was = ino("workspace.json");
        let layout = serde_json::json!({"main": {"id": "b"}});
        vault.write_workspace_json(&layout).unwrap();
        assert_ne!(ino("workspace.json"), was, "written by rename");
        assert_eq!(syncs(), before + 2);
        // The copy of a layout that did not parse is kept for good, and
        // is synced like any other file.
        fs::write(config.join("workspace.json"), "{cut").unwrap();
        vault.write_workspace_json(&layout).unwrap();
        assert_eq!(syncs(), before + 3);
        assert_eq!(temps_in(&config), Vec::<String>::new());
    }

    /// What one config write costs, for the layout's on the main thread:
    /// `SCORIA_WRITE_COST_DIR=<folder> cargo test -p scoria-vault
    /// config_write_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn config_write_cost() {
        let Some(dir) = std::env::var_os("SCORIA_WRITE_COST_DIR") else {
            return;
        };
        let dir = tempfile::tempdir_in(dir).unwrap();
        let path = dir.path().join("workspace.json");
        let bytes = vec![b'x'; 6000];
        let time = |write: &dyn Fn()| {
            let mut took: Vec<f64> = (0..200)
                .map(|_| {
                    let at = std::time::Instant::now();
                    write();
                    at.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            took.sort_by(f64::total_cmp);
            (took[100], took[190], took[199])
        };
        let in_place = time(&|| write_no_follow(&path, &bytes).unwrap());
        let synced = time(&|| write_no_follow_synced(&path, &bytes).unwrap());
        let renamed = time(&|| write_config_file(&path, &bytes).unwrap());
        let unsynced = time(&|| {
            write_config_file_with(&path, &bytes, &|_| Ok(()), None, true).unwrap();
        });
        let layout = time(&|| {
            write_config_file_with(&path, &bytes, &|file| file.sync_data(), None, false).unwrap();
        });
        println!("ms (median, 95th, worst) in {}", dir.path().display());
        println!("in place, no sync      {in_place:.3?}");
        println!("in place, fdatasync    {synced:.3?}");
        println!("rename, both syncs     {renamed:.3?}");
        println!("rename, folder sync    {unsynced:.3?}");
        println!("rename, file sync      {layout:.3?}  (workspace.json)");
    }

    /// A layout that only reorders the ribbon's `hiddenItems` is a change,
    /// one that only reorders any other map is not, and a changed value is.
    #[test]
    fn layouts_equal_minds_the_ribbon_order_alone() {
        let a = serde_json::json!({
            "main": { "id": "m", "type": "split" },
            "left-ribbon": { "hiddenItems": { "switcher:Open quick switcher": false, "graph:Open graph view": false } }
        });
        let reordered_ribbon = serde_json::json!({
            "main": { "id": "m", "type": "split" },
            "left-ribbon": { "hiddenItems": { "graph:Open graph view": false, "switcher:Open quick switcher": false } }
        });
        let reordered_elsewhere = serde_json::json!({
            "left-ribbon": { "hiddenItems": { "switcher:Open quick switcher": false, "graph:Open graph view": false } },
            "main": { "type": "split", "id": "m" }
        });
        let changed = serde_json::json!({
            "main": { "id": "m", "type": "split" },
            "left-ribbon": { "hiddenItems": { "switcher:Open quick switcher": true, "graph:Open graph view": false } }
        });
        assert_eq!(a, reordered_ribbon, "== alone does not see the reorder");
        assert!(!layouts_equal(&a, &reordered_ribbon));
        assert!(layouts_equal(&a, &reordered_elsewhere));
        assert!(!layouts_equal(&a, &changed));
        assert!(layouts_equal(&a, &a.clone()));
        let bare = serde_json::json!({ "main": {} });
        assert!(layouts_equal(&bare, &bare.clone()));
    }

    #[test]
    fn a_file_is_read_up_to_a_length_and_no_further() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        std::fs::write(&file, "12345").unwrap();
        assert_eq!(read_at_most(&file, 5).unwrap(), b"12345");
        assert!(read_at_most(&file, 4).is_err());
        assert!(read_at_most(dir.path(), 5).is_err());
        #[cfg(unix)]
        {
            let pipe = dir.path().join("pipe");
            let c = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
            assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
            assert!(read_at_most(&pipe, 5).is_err());
        }
        // Says it is empty, and never ends.
        #[cfg(target_os = "linux")]
        {
            let endless = Path::new("/proc/self/pagemap");
            assert_eq!(std::fs::metadata(endless).unwrap().len(), 0);
            assert!(read_at_most(endless, 1 << 16).is_err());
        }
    }
}
