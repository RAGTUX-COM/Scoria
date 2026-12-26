//! File operations on the vault folder: new notes and folders, rename and
//! move, and deletion to the trash. Each operation changes the disk first and
//! then the file list, so the result is what a filesystem event would have
//! produced; link rewriting lives in `scoria-cache` and is driven by the app.
//!
//! Behaviors observed in Obsidian 1.14.4: a new note is `Untitled.md`, then
//! `Untitled 1.md`, `Untitled 2.md`; a new folder `Untitled`, `Untitled 1`
//! (files and folders count separately); creating over an existing path
//! fails with "File already exists."; renaming onto an existing path fails
//! with "Destination file already exists!" while a case-only rename of the
//! same file succeeds; a note created from a link goes to `newFileLocation`
//! (`root`, `current`, or the `newFileFolderPath` folder, falling back to
//! the root when that folder does not exist), with subfolders created for a
//! `folder/Name` link; a file trashed locally lands flat in `.trash/`, a
//! folder with its contents, and a name already there gets ` 2`, ` 3`, ...
//! A new attachment goes where `attachmentFolderPath` says: a leading `./`
//! is relative to the note's own folder, anything else is vault-absolute,
//! and `/` and `""` both mean the root ([`attachment_path`], observed on
//! 1.14.5). "Make a copy" puts the copy beside the original as `Name 1.md`
//! for a file and `Name 1` for a folder, the next free number either way
//! ([`Vault::duplicate`]).

#[cfg(any(target_os = "macos", windows))]
use crate::system_trash::system_trash;
use crate::{FileChange, Vault};
use scoria_formats::validate_file_name;
use std::path::{Path, PathBuf};

/// `trashOption` in `app.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrashOption {
    /// The operating system's trash (Obsidian's default).
    #[default]
    System,
    /// The vault's own `.trash` folder.
    Local,
    /// Delete permanently.
    None,
}

impl TrashOption {
    pub fn from_config(value: Option<&str>) -> TrashOption {
        match value {
            Some("local") => TrashOption::Local,
            Some("none") => TrashOption::None,
            _ => TrashOption::System,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error("File already exists.")]
    Exists,
    #[error("Destination file already exists!")]
    DestinationExists,
    #[error("{0}")]
    InvalidName(&'static str),
    #[error("{0} does not exist")]
    NotFound(String),
    #[error("{action} {path}: {source}")]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A path the vault refuses to write: outside the folder, or through a
    /// symbolic link.
    #[error("{0}")]
    Refused(#[from] crate::VaultError),
}

impl OpError {
    /// The sentence a dialog shows. Everything but an I/O failure already
    /// reads as one; an I/O failure's `Display` carries the absolute path
    /// and the errno, which belong in a log and not in a box the user
    /// typed a file name into.
    pub fn user_message(&self) -> String {
        match self {
            OpError::Io {
                action,
                path,
                source,
            } => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("that file");
                format!("Could not {action} {name}: {}.", why(source))
            }
            other => other.to_string(),
        }
    }
}

/// Why an I/O call failed, in words, with no errno in them.
fn why(err: &std::io::Error) -> &'static str {
    match err.kind() {
        std::io::ErrorKind::PermissionDenied => "permission was denied",
        std::io::ErrorKind::NotFound => "it is no longer there",
        std::io::ErrorKind::AlreadyExists => "something is already there",
        std::io::ErrorKind::InvalidInput => "the name is not valid",
        _ => "the file system refused",
    }
}

fn io<'p>(action: &'static str, path: &'p Path) -> impl FnOnce(std::io::Error) -> OpError + 'p {
    move |source| OpError::Io {
        action,
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
type Race = Option<Box<dyn FnMut(&Path)>>;

#[cfg(test)]
thread_local! {
    /// What a test does between a name's check and the call that makes or
    /// moves it: another program taking the name in that moment.
    static RACE: std::cell::RefCell<Race> = const { std::cell::RefCell::new(None) };
}

/// The moment after a name was found free and before the call that takes
/// it, with the absolute path about to be taken. Nothing outside tests.
fn race_point(_path: &Path) {
    #[cfg(test)]
    RACE.with(|race| {
        if let Some(race) = race.borrow_mut().as_mut() {
            race(_path)
        }
    });
}

/// How many times a new file or copy moves on to the next free name after
/// finding its name taken at the moment of the write: a bound, in case the
/// check and the write ever disagree for good.
const TAKEN_TRIES: usize = 64;

/// Whether `to` names the same entry as `from` in another case, which a
/// case-insensitive file system has: renaming `a.md` to `A.md` there is not
/// a move onto something else.
///
/// The entries themselves are compared, never what they point at: on a
/// case-sensitive file system a link `a.md` to the note `A.md` resolves to
/// the same file, and taking the two for one entry would put the link over
/// the note. On Unix the two names have to give the same device and inode
/// without following a link; elsewhere neither may be a link, and the two
/// must resolve to the same path.
fn same_entry(from: &str, to: &str, from_abs: &Path, to_abs: &Path) -> bool {
    if !from.eq_ignore_ascii_case(to) {
        return false;
    }
    let (Ok(a), Ok(b)) = (
        std::fs::symlink_metadata(from_abs),
        std::fs::symlink_metadata(to_abs),
    ) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        !a.file_type().is_symlink()
            && !b.file_type().is_symlink()
            && std::fs::canonicalize(from_abs).ok() == std::fs::canonicalize(to_abs).ok()
    }
}

/// The folder part of a vault path (`""` at the root).
pub fn folder_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..i],
        None => "",
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// The folder a new attachment goes into: what `attachmentFolderPath` names
/// for a note at `note`, as a vault-relative path (`""` at the root).
///
/// A leading `./` is relative to the note's own folder, anything else is a
/// vault-absolute path, and `/` and `""` both mean the vault root — observed
/// of `fileManager.getAvailablePathForAttachment` for a root note and one in
/// `Sub/` (Obsidian 1.14.5, the 2026-10-25 `ui-rules` probe; see
/// `Specification#The attachment-location dropdown`). A folder that does not
/// exist is not a fallback: a paste creates the whole chain, which the same
/// probe saw for `att/deep/new`.
///
/// One observed case is deliberately left out, because it needs the file
/// list rather than the two strings: a setting naming an existing **file**
/// resolves to the vault root.
pub fn attachment_folder(setting: Option<&str>, note: &str) -> String {
    let setting = setting.unwrap_or("");
    match setting.strip_prefix("./") {
        Some(under) => {
            let under = under.trim_matches('/');
            let folder = folder_of(note);
            if under.is_empty() {
                folder.to_string()
            } else {
                join(folder, under)
            }
        }
        None => setting.trim_matches('/').to_string(),
    }
}

/// The path the attachment `name` lands at, for a note at `note` under
/// `attachmentFolderPath`.
pub fn attachment_path(setting: Option<&str>, note: &str, name: &str) -> String {
    join(&attachment_folder(setting, note), name)
}

/// Checks every segment of a new path the way Obsidian's rename does.
fn validate_path(path: &str) -> Result<(), OpError> {
    if path.is_empty() {
        return Err(OpError::InvalidName("File name cannot be empty."));
    }
    for segment in path.split('/') {
        validate_file_name(segment).map_err(OpError::InvalidName)?;
    }
    Ok(())
}

impl Vault {
    /// Whether anything exists at this vault path on disk.
    pub fn exists(&self, rel: &str) -> bool {
        !rel.is_empty() && self.absolute(rel).exists()
    }

    /// The first free name among `stem`, `stem 1`, `stem 2`, ... in `folder`,
    /// with `.ext` appended when `ext` is not empty (Obsidian's
    /// `getAvailablePath`).
    pub fn available_path(&self, folder: &str, stem: &str, ext: &str) -> String {
        self.numbered_path(folder, stem, ext, 1)
    }

    fn numbered_path(&self, folder: &str, stem: &str, ext: &str, first: usize) -> String {
        self.numbered_path_where(folder, stem, ext, first, |rel| self.exists(rel))
    }

    /// [`Vault::numbered_path`] with `taken` saying which names are not free.
    fn numbered_path_where(
        &self,
        folder: &str,
        stem: &str,
        ext: &str,
        first: usize,
        taken: impl Fn(&str) -> bool,
    ) -> String {
        let with_ext = |name: &str| {
            if ext.is_empty() {
                join(folder, name)
            } else {
                join(folder, &format!("{name}.{ext}"))
            }
        };
        let plain = with_ext(stem);
        if !taken(&plain) {
            return plain;
        }
        let mut n = first;
        loop {
            let candidate = with_ext(&format!("{stem} {n}"));
            if !taken(&candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    /// The folder a new note goes into: `newFileLocation` is `root`,
    /// `current` (the open note's folder) or `folder` (`newFileFolderPath`,
    /// falling back to the root when that folder is missing).
    pub fn new_note_folder(
        &self,
        location: Option<&str>,
        folder_path: Option<&str>,
        current: Option<&str>,
    ) -> String {
        match location {
            Some("current") => current.map(folder_of).unwrap_or("").to_string(),
            Some("folder") => {
                let folder = folder_path
                    .unwrap_or("")
                    .trim_matches('/')
                    .replace('\\', "/");
                if !folder.is_empty() && self.absolute(&folder).is_dir() {
                    folder
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        }
    }

    /// The path a note created for the link text `name` (without `.md`) gets:
    /// a name with a folder in it is taken from the vault root, anything
    /// else goes into the new-note folder.
    pub fn new_note_path(&self, name: &str, new_note_folder: &str) -> String {
        let name = name.trim().trim_matches('/');
        let name = name.strip_suffix(".md").unwrap_or(name);
        if name.contains('/') {
            format!("{name}.md")
        } else {
            join(new_note_folder, &format!("{name}.md"))
        }
    }

    /// Creates a markdown note (and its folders) with `text`. Fails when the
    /// path exists, also when something takes it between the check and the
    /// write: the file is made new ([`crate::write_new_no_follow`]) and never
    /// opened over one that is there.
    pub fn create_note(&mut self, path: &str, text: &str) -> Result<Vec<FileChange>, OpError> {
        validate_path(path)?;
        if self.exists(path) {
            return Err(OpError::Exists);
        }
        let abs = self.write_path(path)?;
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(io("create folder", parent))?;
        }
        race_point(&abs);
        match crate::write_new_no_follow(&abs, text.as_bytes()) {
            Ok(()) => Ok(self.refresh_path(&abs)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Err(OpError::Exists),
            Err(err) => Err(io("create", &abs)(err)),
        }
    }

    /// Creates an empty folder (and its parents).
    pub fn create_folder(&mut self, path: &str) -> Result<(), OpError> {
        validate_path(path)?;
        if self.exists(path) {
            return Err(OpError::Exists);
        }
        let abs = self.write_path(path)?;
        std::fs::create_dir_all(&abs).map_err(io("create folder", &abs))?;
        self.refresh_path(&abs);
        Ok(())
    }

    /// Copies a file or folder next to itself and returns the copy's vault
    /// path with the changes the index needs. The copy takes the first free
    /// name [`Vault::available_path`] gives the original's: `Name 1.ext`,
    /// `Name 2.ext`, ... for a file (the number goes before the extension)
    /// and `Name 1`, `Name 2`, ... for a folder, whose name is never split
    /// on a dot.
    ///
    /// A folder copy takes every file and folder under it, the ones whose
    /// names start with a dot included, and copies the bytes verbatim; no
    /// link in a note is rewritten (Obsidian 1.15.1,
    /// [[Specification#Copying a folder, 2026-12-24]]). A symbolic link
    /// becomes a copy of what it points at, as there, but only inside the
    /// vault and never into a folder being copied: the others are left out
    /// and named in [`Copied::left_out`]. The copy is a sibling of the
    /// original, so it can never land inside the folder it is copying, and
    /// nothing that is already there is written over.
    ///
    /// A folder copy that fails half way keeps what it had written, which is
    /// then in the changes, and says why in [`Copied::stopped`].
    pub fn duplicate(&mut self, path: &str) -> Result<Copied, OpError> {
        let path = path.trim_matches('/');
        // Not `entry_path`: a link would be copied as what it points at,
        // which may be outside the vault.
        let from_abs = self.write_path(path)?;
        let meta = std::fs::metadata(&from_abs).map_err(|_| OpError::NotFound(path.to_string()))?;
        let (folder, name) = match path.rsplit_once('/') {
            Some((d, n)) => (d, n),
            None => ("", path),
        };
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !meta.is_dir() => (s, e),
            _ => (name, ""),
        };
        // The copy (a file, or a folder's top) is made only if nothing has
        // the name; one that another program takes after the check moves
        // the copy on to the next free number.
        let mut tries = 0;
        let (target, to_abs) = loop {
            let target = self.available_path(folder, stem, ext);
            let to_abs = self.write_path(&target)?;
            race_point(&to_abs);
            let made = if meta.is_dir() {
                std::fs::create_dir(&to_abs).map_err(io("create folder", &to_abs))
            } else {
                copy_new(&from_abs, &to_abs).map_err(|err| {
                    if err.kind() != std::io::ErrorKind::AlreadyExists {
                        self.refresh_path(&to_abs);
                    }
                    io("copy", &from_abs)(err)
                })
            };
            match made {
                Ok(()) => break (target, to_abs),
                Err(OpError::Io { source, .. })
                    if source.kind() == std::io::ErrorKind::AlreadyExists
                        && tries < TAKEN_TRIES =>
                {
                    tries += 1;
                }
                Err(err) => return Err(err),
            }
        };
        let mut left_out = Vec::new();
        let stopped = if meta.is_dir() {
            FolderCopy::new(&self.root, &to_abs)
                .and_then(|mut copy| {
                    let copied = copy.fill(&from_abs, &to_abs, "");
                    left_out = copy.left_out;
                    copied
                })
                .err()
        } else {
            None
        };
        // Whatever landed before a failure is on disk, and the list has to
        // say so either way.
        let changes = self.refresh_path(&to_abs);
        Ok(Copied {
            path: target,
            changes,
            left_out,
            stopped,
        })
    }

    /// Writes `bytes` as a new attachment `stem.ext` in `folder`, creating
    /// the folder chain, under the first free name [`Vault::available_path`]
    /// gives (`pic one.png`, then `pic one 1.png`): what Obsidian 1.15.0's
    /// Insert attachment and Download attachments both did with a name
    /// already taken. Returns the path written and the index's changes.
    pub fn add_attachment(
        &mut self,
        folder: &str,
        stem: &str,
        ext: &str,
        bytes: &[u8],
    ) -> Result<(String, Vec<FileChange>), OpError> {
        let folder = folder.trim_matches('/');
        // Made new, never opened over a file: one another program puts at
        // the free name after the check moves this one on to the next.
        let mut tries = 0;
        let (target, abs) = loop {
            let target = self.available_path(folder, stem, ext);
            validate_path(&target)?;
            let abs = self.write_path(&target)?;
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent).map_err(io("create folder", parent))?;
            }
            race_point(&abs);
            match crate::write_new_no_follow(&abs, bytes) {
                Ok(()) => break (target, abs),
                Err(err)
                    if err.kind() == std::io::ErrorKind::AlreadyExists && tries < TAKEN_TRIES =>
                {
                    tries += 1;
                }
                Err(err) => return Err(io("write", &abs)(err)),
            }
        };
        let mut changes = Vec::new();
        // A folder the attachment brought with it is indexed too.
        let mut at = String::new();
        for part in folder.split('/').filter(|p| !p.is_empty()) {
            at = join(&at, part);
            if !self.folders().iter().any(|f| f == &at) {
                let folder_abs = self.absolute(&at);
                changes.extend(self.refresh_path(&folder_abs));
            }
        }
        changes.extend(self.refresh_path(&abs));
        Ok((target, changes))
    }

    /// Writes `text` as a new file beside the one at `path`, under the first
    /// free numbered name a copy of it takes ([`Vault::duplicate`]): `Name
    /// 1.ext`, `Name 2.ext`, ... Never under `path` itself, also when that
    /// is free: another program deleted the file then, and the copy must
    /// not look like it coming back. The file is made only if nothing has
    /// the name, so one that takes it in the same moment is left alone and
    /// the next number is tried. Returns the copy's vault path.
    pub fn write_copy(&self, path: &str, text: &str) -> Result<String, OpError> {
        Self::write_copy_under(self.root(), path, text)
    }

    /// [`Vault::write_copy`] in the vault at `root`, which is all it needs
    /// of the vault: nothing here is read from a `Vault`, so a panic hook
    /// can write a copy while the app's own is out of reach.
    pub fn write_copy_under(root: &Path, path: &str, text: &str) -> Result<String, OpError> {
        let path = path.trim_matches('/');
        let absolute = |rel: &str| root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        // A vault that is gone (a drive taken out) must not be made again.
        if !root.is_dir() {
            return Err(OpError::NotFound(root.display().to_string()));
        }
        let folder = folder_of(path);
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
            _ => (name, String::new()),
        };
        for n in 1.. {
            let target = join(folder, &format!("{stem} {n}{ext}"));
            // A link whose target is gone has the name too.
            let taken = std::fs::symlink_metadata(absolute(&target)).is_ok();
            if taken || absolute(&target).exists() {
                continue;
            }
            validate_path(&target)?;
            let abs = Vault::checked_path_under(root, &target, false)?;
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent).map_err(io("create folder", parent))?;
            }
            // Made new, which follows no link and opens no file already there.
            let made = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&abs);
            let mut file = match made {
                Ok(file) => file,
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(io("create", &abs)(err)),
            };
            use std::io::Write;
            if let Err(err) = file
                .write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
            {
                // Half a copy (a full disk) is worse than none: the edits
                // are still held where they were.
                drop(file);
                std::fs::remove_file(&abs).ok();
                return Err(io("write", &abs)(err));
            }
            return Ok(target);
        }
        unreachable!("some number is free")
    }

    /// Files under `path` when it is a folder, or `path` itself when it is a
    /// file in the list.
    fn files_under(&self, path: &str) -> Vec<String> {
        let prefix = format!("{path}/");
        self.files()
            .iter()
            .filter(|f| f.path == path || f.path.starts_with(&prefix))
            .map(|f| f.path.clone())
            .collect()
    }

    /// The files `rename(from, to)` would move, as `(old path, new path)`,
    /// without touching anything.
    pub fn rename_plan(&self, from: &str, to: &str) -> Vec<(String, String)> {
        let from = from.trim_matches('/');
        let to = to.trim_matches('/');
        self.files_under(from)
            .into_iter()
            .map(|old| {
                let new = if old == from {
                    to.to_string()
                } else {
                    format!("{to}{}", &old[from.len()..])
                };
                (old, new)
            })
            .collect()
    }

    /// Whether [`Vault::rename`] would go through, without doing it: the
    /// name, the source, a destination already taken, and a folder moved
    /// into itself. A caller that has somewhere better to put the refusal
    /// than a failed rename asks this first -- the file tree's inline
    /// rename, which keeps its field open on a name the filesystem would
    /// not take.
    pub fn check_rename(&self, from: &str, to: &str) -> Result<(), OpError> {
        let from = from.trim_matches('/');
        let to = to.trim_matches('/');
        validate_path(to)?;
        let from_abs = self.entry_path(from)?;
        if !from_abs.exists() {
            return Err(OpError::NotFound(from.to_string()));
        }
        if from == to {
            return Ok(());
        }
        let to_abs = self.entry_path(to)?;
        // A case-only rename of the same entry is allowed; anything else
        // already at the destination is not.
        if to_abs.exists() && !same_entry(from, to, &from_abs, &to_abs) {
            return Err(OpError::DestinationExists);
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(OpError::InvalidName("Cannot move a folder into itself."));
        }
        Ok(())
    }

    /// Renames or moves a file or folder. Returns every file that moved as
    /// `(old path, new path)`, so links can be rewritten.
    ///
    /// Something another program puts at the destination after the check
    /// is not replaced: the rename fails as if it had been there before
    /// ([`crate::rename_no_replace`]; on Linux and macOS, where the system
    /// can refuse in the same call, and elsewhere the check alone stands). A
    /// case-only rename of the same entry, and a broken link at the
    /// destination, are renamed as before.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<Vec<(String, String)>, OpError> {
        let from = from.trim_matches('/');
        let to = to.trim_matches('/');
        self.check_rename(from, to)?;
        if from == to {
            return Ok(Vec::new());
        }
        let from_abs = self.entry_path(from)?;
        let to_abs = self.entry_path(to)?;
        if let Some(parent) = to_abs.parent() {
            std::fs::create_dir_all(parent).map_err(io("create folder", parent))?;
        }
        let moved = self.rename_plan(from, to);
        race_point(&to_abs);
        // The destination is free, or `from` itself in another case, or a
        // link that points at nothing: the check passes those, and the
        // last two the rename has to go over. Anything else found here
        // arrived after the check, and the rename refuses it.
        let broken_link = std::fs::symlink_metadata(&to_abs)
            .is_ok_and(|m| m.file_type().is_symlink())
            && std::fs::metadata(&to_abs).is_err();
        let over = broken_link || same_entry(from, to, &from_abs, &to_abs);
        let renamed = if over {
            std::fs::rename(&from_abs, &to_abs)
        } else {
            crate::rename_no_replace(&from_abs, &to_abs)
        };
        renamed.map_err(|err| match err.kind() {
            std::io::ErrorKind::AlreadyExists => OpError::DestinationExists,
            _ => io("rename", &from_abs)(err),
        })?;
        let before = self.arrivals_under(from);
        self.refresh_path(&from_abs);
        self.refresh_path(&to_abs);
        self.carry_arrivals(to, &before);
        Ok(moved)
    }

    /// Deletes a file or folder per `option`. Returns the vault paths of the
    /// files that are gone.
    pub fn trash(&mut self, path: &str, option: TrashOption) -> Result<Vec<String>, OpError> {
        let path = path.trim_matches('/');
        let abs = self.entry_path(path)?;
        if !abs.exists() {
            return Err(OpError::NotFound(path.to_string()));
        }
        let removed = self.files_under(path);
        match option {
            TrashOption::None => {
                if abs.is_dir() {
                    std::fs::remove_dir_all(&abs).map_err(io("delete", &abs))?;
                } else {
                    std::fs::remove_file(&abs).map_err(io("delete", &abs))?;
                }
            }
            TrashOption::Local => self.trash_locally(path)?,
            TrashOption::System => {
                if let Err(err) = system_trash(&abs) {
                    // No system trash for this item (a volume without one,
                    // a path the Windows shell cannot hold, no home directory
                    // to keep it in): the vault's own trash is the fallback.
                    if err.kind() == std::io::ErrorKind::Unsupported {
                        self.trash_locally(path)?;
                    } else {
                        return Err(OpError::Io {
                            action: "move to the system trash",
                            path: abs,
                            source: err,
                        });
                    }
                }
            }
        }
        self.refresh_path(&abs);
        Ok(removed)
    }

    fn trash_locally(&self, path: &str) -> Result<(), OpError> {
        let abs = self.entry_path(path)?;
        let trash = self.write_path(".trash")?;
        std::fs::create_dir_all(&trash).map_err(io("create folder", &trash))?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && abs.is_file() => (s, e),
            _ => (name, ""),
        };
        // Nothing in `.trash` is ever gone over: a name anything has, a link
        // to nothing included, is taken, and what another program puts at
        // the free name after the check is not replaced either; the next
        // number is tried ([`crate::rename_no_replace`]).
        let taken = |rel: &str| std::fs::symlink_metadata(self.absolute(rel)).is_ok();
        let mut tries = 0;
        loop {
            let target = self.numbered_path_where(".trash", stem, ext, 2, taken);
            let target_abs = self.entry_path(&target)?;
            race_point(&target_abs);
            let moved = crate::rename_no_replace(&abs, &target_abs);
            match moved {
                Err(err)
                    if err.kind() == std::io::ErrorKind::AlreadyExists && tries < TAKEN_TRIES =>
                {
                    tries += 1;
                }
                moved => return moved.map_err(io("move to .trash", &abs)),
            }
        }
    }
}

/// Copies the bytes and permissions of the file `from` to `to`, which must
/// not exist: whatever is there, a link included, makes it fail.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut read = std::fs::OpenOptions::new();
    read.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        read.custom_flags(libc::O_NOFOLLOW);
    }
    let mut source = read.open(from)?;
    let mut copy = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::io::copy(&mut source, &mut copy)?;
    copy.set_permissions(source.metadata()?.permissions())
}

/// What [`Vault::duplicate`] made.
#[derive(Debug)]
pub struct Copied {
    /// The copy's vault path.
    pub path: String,
    /// The changes the index needs.
    pub changes: Vec<FileChange>,
    /// What of a folder is not in its copy, in the order it was met.
    pub left_out: Vec<LeftOut>,
    /// Why a folder's copy ended before its end; what it had written by
    /// then is there.
    pub stopped: Option<OpError>,
}

/// An entry a folder's copy goes without: its path in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: String,
    pub why: WhyLeftOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyLeftOut {
    /// A link to something outside the vault.
    OutsideVault,
    /// A link that points at nothing.
    Broken,
    /// A link to a folder that holds the link, or the folder being copied.
    Cycle,
    /// Neither a file nor a folder: a pipe, a socket, a device.
    Special,
}

impl WhyLeftOut {
    fn words(self) -> &'static str {
        match self {
            WhyLeftOut::OutsideVault => "a link out of the vault",
            WhyLeftOut::Broken => "a broken link",
            WhyLeftOut::Cycle => "a link back to a folder around it",
            WhyLeftOut::Special => "not a file or folder",
        }
    }
}

impl Copied {
    /// What the user has to be told of a copy that is not whole, or `None`
    /// for one that is: why it stopped, and what it goes without, the first
    /// three by name and the rest counted.
    pub fn shortfall(&self) -> Option<String> {
        const NAMED: usize = 3;
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        let mut out = String::new();
        if let Some(err) = &self.stopped {
            out = format!(
                "\u{201c}{name}\u{201d} is incomplete: the copy stopped. {}",
                err.user_message()
            );
        }
        if !self.left_out.is_empty() {
            let mut parts: Vec<String> = self
                .left_out
                .iter()
                .take(NAMED)
                .map(|l| format!("{} ({})", l.path, l.why.words()))
                .collect();
            if self.left_out.len() > NAMED {
                parts.push(format!("{} more", self.left_out.len() - NAMED));
            }
            let last = parts.pop().unwrap_or_default();
            let list = match parts.is_empty() {
                true => last,
                false => format!("{} and {last}", parts.join(", ")),
            };
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("Not copied to \u{201c}{name}\u{201d}: {list}."));
        }
        (!out.is_empty()).then_some(out)
    }
}

/// A folder's copy as it is made. (The trash's `copy_tree` below is the
/// other thing: it takes everything, because a trashed folder must come back
/// whole.)
struct FolderCopy {
    /// The vault and the copy with every link in their paths resolved, to
    /// hold a link's target against.
    vault: PathBuf,
    copy: PathBuf,
    /// The folders being copied, outermost first, resolved the same way.
    open: Vec<PathBuf>,
    left_out: Vec<LeftOut>,
}

impl FolderCopy {
    /// `to`, the copy, is there already, and empty.
    fn new(vault: &Path, to: &Path) -> Result<FolderCopy, OpError> {
        let real = |path: &Path| path.canonicalize().map_err(io("read", path));
        Ok(FolderCopy {
            vault: real(vault)?,
            copy: real(to)?,
            open: Vec::new(),
            left_out: Vec::new(),
        })
    }

    /// Copies what is in the folder `from` into the empty folder `to`, by
    /// name. `rel` is where `from` stands in the folder being copied, `""`
    /// or ending in `/`.
    fn fill(&mut self, from: &Path, to: &Path, rel: &str) -> Result<(), OpError> {
        self.open
            .push(from.canonicalize().map_err(io("read", from))?);
        let mut entries = std::fs::read_dir(from)
            .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
            .map_err(io("read", from))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let mut source = entry.path();
            let mut kind = entry.file_type().map_err(io("read", &source))?;
            let dest = to.join(entry.file_name());
            let path = format!("{rel}{}", entry.file_name().to_string_lossy());
            if kind.is_symlink() {
                match self.behind(&source) {
                    Ok((real, behind)) => (source, kind) = (real, behind),
                    Err(why) => {
                        self.left_out.push(LeftOut { path, why });
                        continue;
                    }
                }
            }
            if kind.is_dir() {
                std::fs::create_dir(&dest).map_err(io("create folder", &dest))?;
                self.fill(&source, &dest, &format!("{path}/"))?;
            } else if kind.is_file() {
                copy_new(&source, &dest).map_err(io("copy", &source))?;
            } else {
                let why = WhyLeftOut::Special;
                self.left_out.push(LeftOut { path, why });
            }
        }
        self.open.pop();
        Ok(())
    }

    /// The file or folder the link `link` ends at, with no link left in its
    /// path, when it is one to copy in the link's place.
    fn behind(&self, link: &Path) -> Result<(PathBuf, std::fs::FileType), WhyLeftOut> {
        let real = link.canonicalize().map_err(|_| WhyLeftOut::Broken)?;
        // The copy was not there when the link was made: it pointed at
        // nothing.
        if real.starts_with(&self.copy) {
            return Err(WhyLeftOut::Broken);
        }
        if !real.starts_with(&self.vault) {
            return Err(WhyLeftOut::OutsideVault);
        }
        // A folder around one that is being copied leads back into it, and
        // one around the copy into what is being written; the copy stands
        // beside the outermost, so the first test covers both.
        if self.open.iter().any(|open| open.starts_with(&real)) {
            return Err(WhyLeftOut::Cycle);
        }
        let meta = std::fs::symlink_metadata(&real).map_err(|_| WhyLeftOut::Broken)?;
        Ok((real, meta.file_type()))
    }
}

/// Moves `abs` to the freedesktop.org trash (`$XDG_DATA_HOME/Trash`), writing
/// the `.trashinfo` record the file manager needs to restore it.
#[cfg(all(unix, not(target_os = "macos")))]
fn system_trash(abs: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| Error::new(ErrorKind::Unsupported, "no home directory"))?;
    let trash = data_home.join("Trash");
    let files = trash.join("files");
    let info = trash.join("info");
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let name = abs
        .file_name()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "no file name"))?
        .to_string_lossy()
        .into_owned();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && abs.is_file() => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    let mut candidate = name.clone();
    let mut n = 2;
    while files.join(&candidate).exists() || info.join(format!("{candidate}.trashinfo")).exists() {
        candidate = format!("{stem} {n}{ext}");
        n += 1;
    }
    let record = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        url_encode_path(&abs.to_string_lossy()),
        utc_timestamp()
    );
    std::fs::write(info.join(format!("{candidate}.trashinfo")), record)?;
    let dest = files.join(&candidate);
    match std::fs::rename(abs, &dest) {
        Ok(()) => Ok(()),
        Err(err) if err.raw_os_error() == Some(libc_exdev()) => {
            copy_tree(abs, &dest)?;
            if abs.is_dir() {
                std::fs::remove_dir_all(abs)
            } else {
                std::fs::remove_file(abs)
            }
        }
        Err(err) => {
            let _ = std::fs::remove_file(info.join(format!("{candidate}.trashinfo")));
            Err(err)
        }
    }
}

/// macOS and Windows have theirs in `system_trash.rs`; what is left has none.
#[cfg(not(any(unix, windows)))]
fn system_trash(_abs: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "system trash is not implemented on this platform",
    ))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn libc_exdev() -> i32 {
    18
}

#[cfg(all(unix, not(target_os = "macos")))]
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Percent-encodes a path for a `.trashinfo` record, keeping `/` and the
/// unreserved characters.
#[cfg(all(unix, not(target_os = "macos")))]
fn url_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `YYYY-MM-DDThh:mm:ss` for now, in UTC.
#[cfg(all(unix, not(target_os = "macos")))]
fn utc_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        fs::create_dir_all(r.join("Sub/Deep")).unwrap();
        fs::create_dir_all(r.join("Inbox")).unwrap();
        fs::write(r.join("A.md"), "a").unwrap();
        fs::write(r.join("Untitled.md"), "").unwrap();
        fs::write(r.join("Sub/S.md"), "s").unwrap();
        fs::write(r.join("Sub/Deep/D.md"), "d").unwrap();
        fs::write(r.join("Sub/pic.png"), "p").unwrap();
        let vault = Vault::open(r).unwrap();
        (dir, vault)
    }

    fn paths(v: &Vault) -> Vec<&str> {
        v.files().iter().map(|f| f.path.as_str()).collect()
    }

    /// Another program puts `bytes` at the first name taken after its
    /// check, once: the race a sync tool can win.
    fn race_once(make: impl FnOnce(&Path) + 'static) {
        let mut make = Some(make);
        RACE.with(|race| {
            *race.borrow_mut() = Some(Box::new(move |path: &Path| {
                if let Some(make) = make.take() {
                    make(path)
                }
            }))
        });
    }

    fn file_appears(bytes: &'static str) {
        race_once(move |path| fs::write(path, bytes).unwrap());
    }

    #[test]
    fn a_new_note_never_empties_a_file_that_appears_after_the_check() {
        let (dir, mut v) = vault();
        file_appears("theirs");
        assert!(matches!(
            v.create_note("New.md", "mine"),
            Err(OpError::Exists)
        ));
        assert_eq!(
            fs::read_to_string(dir.path().join("New.md")).unwrap(),
            "theirs"
        );
        // Nothing in the way: made as before.
        v.create_note("Other.md", "mine").unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("Other.md")).unwrap(),
            "mine"
        );
        assert!(paths(&v).contains(&"Other.md"));
    }

    #[test]
    fn an_attachment_moves_on_when_its_name_is_taken_after_the_check() {
        let (dir, mut v) = vault();
        file_appears("theirs");
        let (path, changes) = v.add_attachment("att", "pic", "png", b"mine").unwrap();
        assert_eq!(path, "att/pic 1.png");
        assert_eq!(
            fs::read_to_string(dir.path().join("att/pic.png")).unwrap(),
            "theirs"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("att/pic 1.png")).unwrap(),
            "mine"
        );
        assert!(changes.contains(&FileChange::Added("att/pic 1.png".into())));
    }

    #[test]
    fn a_copy_moves_on_when_its_name_is_taken_after_the_check() {
        let (dir, mut v) = vault();
        let r = dir.path();
        file_appears("theirs");
        let copied = v.duplicate("Sub/S.md").unwrap();
        assert_eq!(copied.path, "Sub/S 2.md");
        assert_eq!(fs::read_to_string(r.join("Sub/S 1.md")).unwrap(), "theirs");
        assert_eq!(fs::read_to_string(r.join("Sub/S 2.md")).unwrap(), "s");
        // A folder's copy: a folder that appears is not filled.
        race_once(|path| {
            fs::create_dir(path).unwrap();
            fs::write(path.join("theirs.md"), "t").unwrap();
        });
        let copied = v.duplicate("Sub/Deep").unwrap();
        assert_eq!(copied.path, "Sub/Deep 2");
        let names = |p: &str| {
            let mut names: Vec<_> = fs::read_dir(r.join(p))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names("Sub/Deep 1"), ["theirs.md"]);
        assert_eq!(names("Sub/Deep 2"), ["D.md"]);
    }

    /// Only Linux and macOS refuse in the rename itself (`RENAME_NOREPLACE`,
    /// `RENAME_EXCL`).
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_rename_never_replaces_what_appears_at_the_destination_after_the_check() {
        let (dir, mut v) = vault();
        let r = dir.path();
        file_appears("theirs");
        assert!(matches!(
            v.rename("A.md", "B.md"),
            Err(OpError::DestinationExists)
        ));
        assert_eq!(fs::read_to_string(r.join("A.md")).unwrap(), "a");
        assert_eq!(fs::read_to_string(r.join("B.md")).unwrap(), "theirs");
        // A move into another folder, and a folder, the same; an empty
        // folder at the destination is one a plain rename would replace.
        file_appears("theirs");
        assert!(matches!(
            v.rename("A.md", "Inbox/A.md"),
            Err(OpError::DestinationExists)
        ));
        race_once(|path| fs::create_dir(path).unwrap());
        assert!(matches!(
            v.rename("Sub/Deep", "Inbox/Deep"),
            Err(OpError::DestinationExists)
        ));
        assert!(r.join("Sub/Deep/D.md").is_file());
        assert!(paths(&v).contains(&"Sub/Deep/D.md"));
        // With nothing in the way, a rename and a folder move go through.
        v.rename("A.md", "C.md").unwrap();
        v.rename("Sub/Deep", "Elsewhere/Deep").unwrap();
        assert!(r.join("C.md").is_file() && r.join("Elsewhere/Deep/D.md").is_file());
    }

    /// The check passes a link that points at nothing, and the rename goes
    /// over it, as before.
    #[cfg(unix)]
    #[test]
    fn a_rename_still_goes_over_a_broken_link_at_the_destination() {
        let (dir, mut v) = vault();
        let r = dir.path();
        std::os::unix::fs::symlink(r.join("nowhere"), r.join("B.md")).unwrap();
        v.rename("A.md", "B.md").unwrap();
        assert_eq!(fs::read_to_string(r.join("B.md")).unwrap(), "a");
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_local_trash_moves_on_when_its_name_is_taken_after_the_check() {
        let (dir, mut v) = vault();
        let r = dir.path();
        file_appears("theirs");
        v.trash("A.md", TrashOption::Local).unwrap();
        assert_eq!(fs::read_to_string(r.join(".trash/A.md")).unwrap(), "theirs");
        assert_eq!(fs::read_to_string(r.join(".trash/A 2.md")).unwrap(), "a");
        assert!(!r.join("A.md").exists());
    }

    /// A case-sensitive file system: `a.md` a link to the note `A.md`
    /// resolves to the same file, but it is another entry, and renaming it
    /// to `A.md` would put the link over the note.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_is_never_renamed_over_the_note_it_points_at() {
        let (dir, mut v) = vault();
        let r = dir.path();
        std::os::unix::fs::symlink("A.md", r.join("a.md")).unwrap();
        assert!(matches!(
            v.check_rename("a.md", "A.md"),
            Err(OpError::DestinationExists)
        ));
        assert!(matches!(
            v.rename("a.md", "A.md"),
            Err(OpError::DestinationExists)
        ));
        assert!(!fs::symlink_metadata(r.join("A.md"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(r.join("A.md")).unwrap(), "a");
        assert!(fs::symlink_metadata(r.join("a.md"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    /// A link that appears at the destination after the check, one that
    /// points at a file, is not gone over as a broken one is.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_rename_never_replaces_a_link_that_appears_at_the_destination() {
        let (dir, mut v) = vault();
        let r = dir.path();
        let target = r.join("Sub/S.md");
        race_once(move |path| std::os::unix::fs::symlink(&target, path).unwrap());
        assert!(matches!(
            v.rename("A.md", "B.md"),
            Err(OpError::DestinationExists)
        ));
        assert_eq!(fs::read_to_string(r.join("A.md")).unwrap(), "a");
        assert!(fs::symlink_metadata(r.join("B.md"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    /// Nothing in `.trash` is gone over, a link to nothing included.
    #[cfg(unix)]
    #[test]
    fn a_local_trash_never_goes_over_a_broken_link_there() {
        let (dir, mut v) = vault();
        let r = dir.path();
        fs::create_dir(r.join(".trash")).unwrap();
        std::os::unix::fs::symlink(r.join("nowhere"), r.join(".trash/A.md")).unwrap();
        v.trash("A.md", TrashOption::Local).unwrap();
        assert!(fs::symlink_metadata(r.join(".trash/A.md"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(r.join(".trash/A 2.md")).unwrap(), "a");
    }

    #[test]
    fn a_new_file_is_made_only_where_nothing_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("n.md");
        crate::write_new_no_follow(&path, b"one").unwrap();
        let err = crate::write_new_no_follow(&path, b"two").unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"one");
        #[cfg(unix)]
        {
            // Nor through a link, also one to nothing.
            let link = dir.path().join("link.md");
            std::os::unix::fs::symlink(dir.path().join("target.md"), &link).unwrap();
            assert!(crate::write_new_no_follow(&link, b"x").is_err());
            assert!(!dir.path().join("target.md").exists());
        }
    }

    /// "New folder" in Obsidian 1.15.0 (2026-11-16,
    /// `new-folder-picker-order.mjs`): `Untitled`, then `Untitled 1`,
    /// `Untitled 2`, ... beside a note `Untitled.md` that does not take the
    /// name; in a folder from its menu, numbered there on their own.
    #[test]
    fn a_new_folder_is_untitled_then_numbered() {
        let (dir, mut v) = vault();
        let mut made = Vec::new();
        for parent in ["", "", "", "Sub", "Sub"] {
            let path = v.available_path(parent, "Untitled", "");
            v.create_folder(&path).unwrap();
            made.push(path);
        }
        assert_eq!(
            made,
            [
                "Untitled",
                "Untitled 1",
                "Untitled 2",
                "Sub/Untitled",
                "Sub/Untitled 1"
            ]
        );
        assert!(dir.path().join("Sub/Untitled 1").is_dir());
        assert!(v.folders().iter().any(|f| f == "Untitled 2"));
        assert!(matches!(v.create_folder("Untitled"), Err(OpError::Exists)));
    }

    /// Insert attachment and Download attachments in Obsidian 1.15.0: the
    /// folder chain is made, a taken name gets the next number before the
    /// extension, and the bytes are the source's.
    #[test]
    fn an_attachment_takes_the_next_free_name_in_a_new_folder() {
        let (dir, mut v) = vault();
        let (first, _) = v
            .add_attachment("Sub/att", "pic one", "png", b"one")
            .unwrap();
        assert_eq!(first, "Sub/att/pic one.png");
        let (second, changes) = v
            .add_attachment("Sub/att", "pic one", "png", b"two")
            .unwrap();
        assert_eq!(second, "Sub/att/pic one 1.png");
        assert_eq!(
            changes,
            vec![FileChange::Added("Sub/att/pic one 1.png".into())]
        );
        assert_eq!(
            fs::read(dir.path().join("Sub/att/pic one 1.png")).unwrap(),
            b"two"
        );
        assert!(v.folders().iter().any(|f| f == "Sub/att"));
        assert!(paths(&v).contains(&"Sub/att/pic one.png"));
        let (root, _) = v.add_attachment("", "pic", "png", b"p").unwrap();
        assert_eq!(root, "pic.png");
        assert!(v.add_attachment("", "bad:name", "png", b"p").is_err());
    }

    #[test]
    fn new_notes_and_folders_take_the_next_free_number() {
        let (_dir, mut v) = vault();
        assert_eq!(v.available_path("", "Untitled", "md"), "Untitled 1.md");
        v.create_note("Untitled 1.md", "").unwrap();
        assert_eq!(v.available_path("", "Untitled", "md"), "Untitled 2.md");
        assert_eq!(v.available_path("", "Untitled", ""), "Untitled");
        v.create_folder("Untitled").unwrap();
        assert_eq!(v.available_path("", "Untitled", ""), "Untitled 1");
        assert_eq!(v.available_path("Sub", "S", "md"), "Sub/S 1.md");
        assert!(matches!(v.create_note("A.md", "x"), Err(OpError::Exists)));
        assert!(matches!(v.create_folder("Sub"), Err(OpError::Exists)));
        assert!(matches!(
            v.create_note("bad:name.md", ""),
            Err(OpError::InvalidName(_))
        ));
        let changes = v.create_note("New/Nested/N.md", "n").unwrap();
        assert_eq!(changes, vec![FileChange::Added("New/Nested/N.md".into())]);
        assert!(paths(&v).contains(&"New/Nested/N.md"));
        assert!(v.folders().contains(&"Untitled".to_string()));
        assert!(v.folders().contains(&"New/Nested".to_string()));
    }

    /// A folder's copy is a sibling named by the same rule as a file's --
    /// `Sub 1`, then `Sub 2` -- holding its files and folders byte for byte,
    /// `Empty/.keep` among them as in Obsidian's own copy, with nothing of
    /// the original touched and nothing listed that the scanner skips.
    #[test]
    fn a_folder_copy_is_a_byte_identical_sibling() {
        let (dir, mut v) = vault();
        let r = dir.path();
        fs::create_dir_all(r.join("Sub/Empty")).unwrap();
        fs::write(r.join("Sub/Deep/D.md"), "# D\r\n[[S]] and ![[pic.png]]\r\n").unwrap();
        fs::write(
            r.join("Sub/pic.png"),
            [0x89u8, b'P', b'N', b'G', 0, 1, 2, 0xff],
        )
        .unwrap();
        fs::write(r.join("Sub/board.canvas"), "{\"nodes\":[]}").unwrap();
        fs::write(r.join("Sub/Empty/.keep"), "k").unwrap();
        fs::create_dir(r.join("Sub/.git")).unwrap();
        fs::write(r.join("Sub/.git/config"), "g").unwrap();
        fs::create_dir_all(r.join("Sub/Deep/.a/.b")).unwrap();
        fs::write(r.join("Sub/Deep/.a/.b/x"), "x").unwrap();
        v.rescan().unwrap();
        let originals = [
            "Sub/S.md",
            "Sub/Deep/D.md",
            "Sub/pic.png",
            "Sub/board.canvas",
        ];
        let before: Vec<Vec<u8>> = originals
            .iter()
            .map(|p| fs::read(r.join(p)).unwrap())
            .collect();

        let made = v.duplicate("Sub").unwrap();
        assert_eq!(made.shortfall(), None, "a whole copy has nothing to say");
        let (copy, changes) = (made.path, made.changes);
        assert_eq!(copy, "Sub 1");
        assert!(
            !copy.starts_with("Sub/"),
            "the copy is a sibling, never inside the original"
        );
        for (p, bytes) in originals.iter().zip(&before) {
            let copied = format!("Sub 1{}", &p["Sub".len()..]);
            assert_eq!(&fs::read(r.join(&copied)).unwrap(), bytes, "{copied}");
            assert_eq!(&fs::read(r.join(p)).unwrap(), bytes, "{p} was touched");
        }
        assert_eq!(fs::read(r.join("Sub 1/Empty/.keep")).unwrap(), b"k");
        assert_eq!(fs::read(r.join("Sub 1/.git/config")).unwrap(), b"g");
        assert_eq!(fs::read(r.join("Sub 1/Deep/.a/.b/x")).unwrap(), b"x");
        let mut added: Vec<&str> = changes
            .iter()
            .map(|c| {
                assert!(matches!(c, FileChange::Added(_)), "{c:?}");
                c.path()
            })
            .collect();
        added.sort();
        assert_eq!(
            added,
            [
                "Sub 1/Deep/D.md",
                "Sub 1/S.md",
                "Sub 1/board.canvas",
                "Sub 1/pic.png"
            ]
        );
        assert!(v.folders().contains(&"Sub 1/Deep".to_string()));
        assert!(v.folders().contains(&"Sub 1/Empty".to_string()));
        assert_eq!(
            fs::read_dir(r.join("Sub")).unwrap().count(),
            6,
            "the original holds what it held"
        );

        let second = v.duplicate("Sub").unwrap().path;
        assert_eq!(second, "Sub 2", "the next free number");
        assert!(r.join("Sub 2/Deep/D.md").is_file());
        let nested = v.duplicate("Sub/Deep").unwrap().path;
        assert_eq!(nested, "Sub/Deep 1", "a nested folder copies beside itself");
        assert!(r.join("Sub/Deep 1/D.md").is_file());
    }

    /// A copy never reads outside the vault and writes over nothing: a link
    /// out of it is left out and named, a link asked for by name is refused,
    /// and one standing where the copy would go stops it, its target
    /// untouched.
    #[cfg(unix)]
    #[test]
    fn a_copy_follows_no_link_out_of_the_vault_and_overwrites_nothing() {
        use std::os::unix::fs::symlink;
        let (dir, mut v) = vault();
        let r = dir.path();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        fs::write(&secret, "secret").unwrap();
        symlink(&secret, r.join("Sub/link.md")).unwrap();
        symlink(outside.path(), r.join("Sub/linked")).unwrap();
        let made = v.duplicate("Sub").unwrap();
        assert_eq!(
            made.shortfall().unwrap(),
            "Not copied to \u{201c}Sub 1\u{201d}: link.md (a link out of the vault) \
             and linked (a link out of the vault)."
        );
        assert!(r.join("Sub 1/S.md").is_file());
        assert!(fs::symlink_metadata(r.join("Sub 1/link.md")).is_err());
        assert!(fs::symlink_metadata(r.join("Sub 1/linked")).is_err());
        assert!(v.duplicate("Sub/link.md").is_err());

        // A link to nothing is no file to `available_path`, which offers
        // its name.
        let unborn = outside.path().join("unborn");
        symlink(&unborn, r.join("A 1.md")).unwrap();
        symlink(&unborn, r.join("Sub 2")).unwrap();
        assert!(v.duplicate("A.md").is_err());
        assert!(v.duplicate("Sub").is_err());
        assert!(!unborn.exists());
        assert!(copy_new(&r.join("A.md"), &r.join("Sub/S.md")).is_err());
        assert_eq!(fs::read(r.join("Sub/S.md")).unwrap(), b"s");
    }

    /// A link inside the vault becomes a copy of what it points at, as in
    /// Obsidian 1.15.1 (`folder-copy-hidden.mjs`, 2026-12-25); one that
    /// would lead back into the folder, into the copy or nowhere is left out.
    #[cfg(unix)]
    #[test]
    fn a_folder_copy_takes_what_an_inner_link_points_at_and_ends_at_a_cycle() {
        use std::os::unix::fs::symlink;
        let (dir, mut v) = vault();
        let r = dir.path();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("o.md"), "o").unwrap();
        fs::write(r.join("Inbox/I.md"), "i").unwrap();
        // Reached only through the link to its folder.
        symlink(outside.path(), r.join("Inbox/away")).unwrap();
        symlink("../Sub/Deep", r.join("Inbox/back")).unwrap();
        for (target, link) in [
            ("../A.md", "a-file.md"),
            ("../Inbox", "b-folder"),
            ("nowhere.md", "c-broken.md"),
            ("..", "Deep/d-parent"),
            (".", "e-self"),
            ("../..", "Deep/f-root"),
            ("../Sub 1", "g-the-copy"),
            ("h-loop", "h-loop"),
        ] {
            symlink(target, r.join("Sub").join(link)).unwrap();
        }
        let made = v.duplicate("Sub").unwrap();
        assert!(made.stopped.is_none());
        let left: Vec<(&str, WhyLeftOut)> = made
            .left_out
            .iter()
            .map(|l| (l.path.as_str(), l.why))
            .collect();
        assert_eq!(
            left,
            [
                ("Deep/d-parent", WhyLeftOut::Cycle),
                ("Deep/f-root", WhyLeftOut::Cycle),
                ("b-folder/away", WhyLeftOut::OutsideVault),
                ("b-folder/back/d-parent", WhyLeftOut::Cycle),
                ("b-folder/back/f-root", WhyLeftOut::Cycle),
                ("c-broken.md", WhyLeftOut::Broken),
                ("e-self", WhyLeftOut::Cycle),
                ("g-the-copy", WhyLeftOut::Broken),
                ("h-loop", WhyLeftOut::Broken),
            ]
        );
        assert!(
            made.shortfall().unwrap().ends_with(" and 6 more."),
            "{:?}",
            made.shortfall()
        );
        for (path, text) in [
            ("Sub 1/a-file.md", "a"),
            ("Sub 1/b-folder/I.md", "i"),
            ("Sub 1/b-folder/back/D.md", "d"),
        ] {
            assert_eq!(fs::read_to_string(r.join(path)).unwrap(), text, "{path}");
            assert!(paths(&v).contains(&path), "{path} is listed");
        }
        let links = walkdir::WalkDir::new(r.join("Sub 1"))
            .into_iter()
            .filter(|e| e.as_ref().unwrap().path_is_symlink())
            .count();
        assert_eq!(links, 0, "the copy holds no link of its own");
        assert_eq!(fs::read_link(r.join("Sub/e-self")).unwrap(), Path::new("."));
    }

    /// A pipe is no file to copy, and reading one would never end.
    #[cfg(unix)]
    #[test]
    fn a_pipe_in_a_folder_is_left_out_and_named() {
        let (dir, mut v) = vault();
        let pipe = dir.path().join("Sub/pipe");
        let c = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let made = v.duplicate("Sub").unwrap();
        assert_eq!(
            made.shortfall().unwrap(),
            "Not copied to \u{201c}Sub 1\u{201d}: pipe (not a file or folder)."
        );
    }

    /// A file that cannot be read stops the copy. What is there by then
    /// stays and is listed, and the message says the copy is not whole.
    #[cfg(unix)]
    #[test]
    fn a_folder_copy_that_stops_half_way_says_so_and_lists_what_it_wrote() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, mut v) = vault();
        let r = dir.path();
        let locked = r.join("Sub/T.md");
        fs::write(&locked, "t").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&locked).is_ok() {
            return; // run as root, who can read it
        }
        let made = v.duplicate("Sub").unwrap();
        assert_eq!(
            made.shortfall().unwrap(),
            "\u{201c}Sub 1\u{201d} is incomplete: the copy stopped. \
             Could not copy T.md: permission was denied."
        );
        let written = ["Sub 1/Deep/D.md", "Sub 1/S.md"];
        let added: Vec<&str> = made.changes.iter().map(|c| c.path()).collect();
        assert_eq!(added, written);
        assert!(written.iter().all(|p| paths(&v).contains(p)));
        assert!(!r.join("Sub 1/pic.png").exists());
        assert_eq!(fs::read(r.join("Sub/S.md")).unwrap(), b"s");
    }

    /// A file's copy puts the number before the extension; a folder's name
    /// is never split on a dot.
    /// Unsaved edits written beside their file: a numbered name, never the
    /// file's own, and nothing that is there is written over.
    #[test]
    fn a_copy_of_kept_edits_takes_a_free_numbered_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir_all(root.join("Sub")).unwrap();
        std::fs::write(root.join("Sub/N.md"), "disk\r\n").unwrap();
        std::fs::write(root.join("Sub/N 1.md"), "taken").unwrap();
        std::fs::create_dir(root.join("Sub/N 2.md")).unwrap();
        let v = Vault::open(&root).unwrap();
        assert_eq!(v.write_copy("Sub/N.md", "mine\r\n").unwrap(), "Sub/N 3.md");
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert_eq!(read("Sub/N 3.md"), "mine\r\n");
        assert_eq!(read("Sub/N.md"), "disk\r\n");
        assert_eq!(read("Sub/N 1.md"), "taken");
        // The file is gone, and its folder with it: still not its own name.
        assert_eq!(
            v.write_copy("Gone/C.canvas", "{}").unwrap(),
            "Gone/C 1.canvas"
        );
        assert!(!root.join("Gone/C.canvas").exists());
        // Outside the vault, and a vault that is not there: refused.
        assert!(v.write_copy("../N.md", "x").is_err());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(v.write_copy("Sub/N.md", "x").is_err());
        assert!(!root.exists());
    }

    /// A link with the copy's name leads out of the vault: not followed.
    #[cfg(unix)]
    #[test]
    fn a_copy_of_kept_edits_does_not_follow_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(dir.path().join("out.md"), root.join("N 1.md")).unwrap();
        let v = Vault::open(&root).unwrap();
        // Nor in the way: the name is taken, and the next number is free.
        assert_eq!(v.write_copy("N.md", "mine").unwrap(), "N 2.md");
        assert!(!dir.path().join("out.md").exists());
    }

    #[test]
    fn a_file_copy_numbers_the_stem() {
        let (dir, mut v) = vault();
        let r = dir.path();
        let Copied {
            path: copy,
            changes,
            ..
        } = v.duplicate("Sub/S.md").unwrap();
        assert_eq!(copy, "Sub/S 1.md");
        assert_eq!(changes, vec![FileChange::Added("Sub/S 1.md".into())]);
        assert_eq!(fs::read(r.join("Sub/S 1.md")).unwrap(), b"s");
        assert_eq!(v.duplicate("Sub/S.md").unwrap().path, "Sub/S 2.md");
        assert_eq!(v.duplicate("Sub/pic.png").unwrap().path, "Sub/pic 1.png");
        fs::create_dir(r.join("v1.0")).unwrap();
        assert_eq!(v.duplicate("v1.0").unwrap().path, "v1.0 1");
        assert!(matches!(
            v.duplicate("Missing.md"),
            Err(OpError::NotFound(p)) if p == "Missing.md"
        ));
    }

    #[test]
    fn new_note_location_follows_the_setting() {
        let (_dir, v) = vault();
        assert_eq!(v.new_note_folder(None, None, Some("Sub/S.md")), "");
        assert_eq!(
            v.new_note_folder(Some("current"), None, Some("Sub/S.md")),
            "Sub"
        );
        assert_eq!(v.new_note_folder(Some("current"), None, None), "");
        assert_eq!(
            v.new_note_folder(Some("folder"), Some("Inbox"), None),
            "Inbox"
        );
        assert_eq!(v.new_note_folder(Some("folder"), Some("/"), None), "");
        assert_eq!(
            v.new_note_folder(Some("folder"), Some("Missing/Folder"), None),
            "",
            "a missing folder falls back to the root"
        );
        assert_eq!(v.new_note_path("Missing", "Inbox"), "Inbox/Missing.md");
        assert_eq!(
            v.new_note_path("Deep/Also Missing", "Inbox"),
            "Deep/Also Missing.md"
        );
        assert_eq!(v.new_note_path("Note.md", ""), "Note.md");
    }

    /// Every row of the spec's resolution table, asked of a note at the
    /// root and of `Sub/Nested.md`, which is how the probe asked Obsidian.
    #[test]
    fn an_attachment_lands_where_the_setting_says() {
        let table = [
            ("", "photo.png", "photo.png"),
            ("/", "photo.png", "photo.png"),
            ("./", "photo.png", "Sub/photo.png"),
            (
                "./Attachments",
                "Attachments/photo.png",
                "Sub/Attachments/photo.png",
            ),
            (
                "Attachments",
                "Attachments/photo.png",
                "Attachments/photo.png",
            ),
            (
                "att/deep/new",
                "att/deep/new/photo.png",
                "att/deep/new/photo.png",
            ),
        ];
        for (setting, from_root, from_subfolder) in table {
            assert_eq!(
                attachment_path(Some(setting), "Target.md", "photo.png"),
                from_root,
                "{setting:?} from a root note"
            );
            assert_eq!(
                attachment_path(Some(setting), "Sub/Nested.md", "photo.png"),
                from_subfolder,
                "{setting:?} from Sub/Nested.md"
            );
        }
    }

    /// The key is absent until something sets it, and then it is the root,
    /// as `""` is. The folder on its own is what a caller creating the
    /// chain needs.
    #[test]
    fn an_absent_attachment_folder_is_the_vault_root() {
        assert_eq!(
            attachment_path(None, "Sub/Nested.md", "photo.png"),
            "photo.png"
        );
        assert_eq!(attachment_folder(None, "Sub/Nested.md"), "");
        assert_eq!(
            attachment_folder(Some("./"), "Sub/Deep/Note.md"),
            "Sub/Deep"
        );
        assert_eq!(
            attachment_folder(Some("./Attachments/"), "Sub/Nested.md"),
            "Sub/Attachments"
        );
        assert_eq!(
            attachment_folder(Some("/Attachments/"), "Note.md"),
            "Attachments"
        );
    }

    #[test]
    fn rename_moves_files_and_folders_and_reports_every_file() {
        let (dir, mut v) = vault();
        assert_eq!(
            v.rename("A.md", "Renamed A.md").unwrap(),
            vec![("A.md".to_string(), "Renamed A.md".to_string())]
        );
        assert!(dir.path().join("Renamed A.md").is_file());
        assert!(!paths(&v).contains(&"A.md"));
        assert!(paths(&v).contains(&"Renamed A.md"));
        let moved = v.rename("Sub", "Other/Sub2").unwrap();
        assert_eq!(
            moved,
            vec![
                (
                    "Sub/Deep/D.md".to_string(),
                    "Other/Sub2/Deep/D.md".to_string()
                ),
                ("Sub/S.md".to_string(), "Other/Sub2/S.md".to_string()),
                ("Sub/pic.png".to_string(), "Other/Sub2/pic.png".to_string()),
            ]
        );
        assert_eq!(
            paths(&v),
            vec![
                "Other/Sub2/Deep/D.md",
                "Other/Sub2/S.md",
                "Other/Sub2/pic.png",
                "Renamed A.md",
                "Untitled.md"
            ]
        );
        assert_eq!(
            v.folders(),
            ["Inbox", "Other", "Other/Sub2", "Other/Sub2/Deep"]
        );
        assert!(matches!(
            v.rename("Untitled.md", "Renamed A.md"),
            Err(OpError::DestinationExists)
        ));
        assert!(matches!(
            v.rename("Other", "Other/Sub2/X"),
            Err(OpError::InvalidName(_))
        ));
        assert!(matches!(
            v.rename("Nope.md", "X.md"),
            Err(OpError::NotFound(_))
        ));
        // A case-only rename keeps the same file.
        v.rename("Renamed A.md", "renamed a.md").unwrap();
        assert!(paths(&v).contains(&"renamed a.md"));
        assert!(v.rename("renamed a.md", "renamed a.md").unwrap().is_empty());
    }

    /// The file tree's inline rename asks before it closes its field, so
    /// `check_rename` has to give the same answer `rename` would and
    /// change nothing while it does: a refused name leaves the field open
    /// over a vault that still looks exactly as it did.
    #[test]
    fn check_rename_answers_for_rename_without_touching_anything() {
        let (_dir, mut v) = vault();
        let before = paths(&v).join("|");
        assert!(matches!(
            v.check_rename("A.md", "Untitled.md"),
            Err(OpError::DestinationExists)
        ));
        assert!(matches!(
            v.check_rename("A.md", ""),
            Err(OpError::InvalidName(_))
        ));
        assert!(matches!(
            v.check_rename("Nope.md", "X.md"),
            Err(OpError::NotFound(_))
        ));
        assert!(matches!(
            v.check_rename("Inbox", "Inbox/Deeper"),
            Err(OpError::InvalidName(_))
        ));
        // The allowed ones: a free name, a case-only rename of the same
        // file, and a rename onto itself.
        assert!(v.check_rename("A.md", "Free.md").is_ok());
        assert!(v.check_rename("A.md", "a.md").is_ok());
        assert!(v.check_rename("A.md", "A.md").is_ok());
        assert_eq!(paths(&v).join("|"), before, "asking must not move a byte");
        // And what it allows, `rename` does.
        v.rename("A.md", "Free.md").unwrap();
        assert!(paths(&v).contains(&"Free.md"));
    }

    #[test]
    fn trash_goes_to_the_local_folder_with_numbered_collisions() {
        let (dir, mut v) = vault();
        fs::create_dir_all(dir.path().join(".trash")).unwrap();
        fs::write(dir.path().join(".trash/A.md"), "old").unwrap();
        assert_eq!(v.trash("A.md", TrashOption::Local).unwrap(), vec!["A.md"]);
        assert!(dir.path().join(".trash/A 2.md").is_file());
        v.create_note("A.md", "again").unwrap();
        v.trash("A.md", TrashOption::Local).unwrap();
        assert!(dir.path().join(".trash/A 3.md").is_file());
        let removed = v.trash("Sub", TrashOption::Local).unwrap();
        assert_eq!(removed, vec!["Sub/Deep/D.md", "Sub/S.md", "Sub/pic.png"]);
        assert!(dir.path().join(".trash/Sub/Deep/D.md").is_file());
        assert_eq!(paths(&v), vec!["Untitled.md"]);
        assert_eq!(v.folders(), ["Inbox"]);
        v.trash("Untitled.md", TrashOption::None).unwrap();
        assert!(paths(&v).is_empty());
        assert!(matches!(
            v.trash("Untitled.md", TrashOption::None),
            Err(OpError::NotFound(_))
        ));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn freedesktop_records_are_well_formed() {
        assert_eq!(
            url_encode_path("/home/me/My Vault/Ä.md"),
            "/home/me/My%20Vault/%C3%84.md"
        );
        let stamp = utc_timestamp();
        assert_eq!(stamp.len(), 19);
        assert_eq!(&stamp[10..11], "T");
        assert!(stamp.starts_with("20"));
    }

    /// The Windows shell stops at `MAX_PATH`: a deeper note is recycled where
    /// this Windows can and goes to the vault's `.trash` where it cannot, and
    /// is gone from its folder either way.
    #[cfg(windows)]
    #[test]
    fn a_note_past_max_path_is_still_trashed() {
        let (dir, mut v) = vault();
        let mut folder = String::from("Sub");
        for n in 0..8 {
            folder.push_str(&format!("/{n} ein ziemlich langer Ordnername mit Ümlauten"));
        }
        fs::create_dir_all(dir.path().join(&folder)).unwrap();
        let note = format!("{folder}/Tief ü.md");
        fs::write(dir.path().join(&note), "deep").unwrap();
        assert!(dir.path().join(&note).as_os_str().len() > 300);
        v.rescan().unwrap();
        assert_eq!(
            v.trash(&note, TrashOption::System).unwrap(),
            vec![note.clone()]
        );
        assert!(!dir.path().join(&note).exists());
        assert!(dir.path().join(&folder).is_dir());
    }
}

/// Where a daily note goes, and which one is next to it.
///
/// The format is a moment format and the folder is a setting; both were
/// observed from the running app, and so was the rule that matters most:
/// the configured folder has to exist already, while folders the *format*
/// implies (`YYYY/MM/YYYY-MM-DD`) are created. See
/// [[Specification#Observed daily notes behavior, Obsidian 1.14.4]].
pub mod daily {
    use super::{join, Vault};
    use scoria_formats::validate_file_name;
    use scoria_templates::{moment, Stamp};

    /// How far either way `step` looks for a neighbouring note, and how far
    /// back it recognises the open note's own date.
    const WINDOW: i64 = 400;

    /// Why a daily note could not be named or created.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum DailyError {
        /// The format holds tokens Scoria does not render, so the path it
        /// would write is not the path Obsidian would.
        Unsupported(Vec<String>),
        /// The rendered name is not a legal file name.
        BadName(String),
        /// The configured folder is not in the vault. Obsidian reports
        /// "Failed to create daily note. Folder “X” not found." and writes
        /// nothing.
        NoFolder(String),
    }

    impl std::fmt::Display for DailyError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                DailyError::Unsupported(tokens) => write!(
                    f,
                    "Scoria cannot render {} in a daily note format",
                    tokens.join(", ")
                ),
                DailyError::BadName(name) => {
                    write!(f, "A daily note cannot be named {name}")
                }
                DailyError::NoFolder(folder) => {
                    write!(
                        f,
                        "Failed to create daily note. Folder \u{201c}{folder}\u{201d} not found."
                    )
                }
            }
        }
    }

    /// The vault path of the daily note for `at`, without checking whether
    /// anything is there.
    pub fn path(format: &str, folder: &str, at: &Stamp) -> Result<String, DailyError> {
        let unsupported = moment::unsupported_tokens(format);
        if !unsupported.is_empty() {
            return Err(DailyError::Unsupported(unsupported));
        }
        let rendered = moment::format(format, at);
        // A format may name folders of its own, which are created; each
        // segment still has to be a legal name.
        for segment in rendered.split('/') {
            if validate_file_name(segment).is_err() {
                return Err(DailyError::BadName(rendered.clone()));
            }
        }
        Ok(join(folder.trim_matches('/'), &format!("{rendered}.md")))
    }

    impl Vault {
        /// The daily note for `at`, and whether it is already there.
        ///
        /// The configured folder must exist: Obsidian refuses rather than
        /// creating it, which is the one way this can fail that a user can
        /// do anything about.
        pub fn daily_note(
            &self,
            format: &str,
            folder: &str,
            at: &Stamp,
        ) -> Result<(String, bool), DailyError> {
            let folder = folder.trim_matches('/');
            if !folder.is_empty() && !self.exists(folder) {
                return Err(DailyError::NoFolder(folder.to_string()));
            }
            let path = path(format, folder, at)?;
            let exists = self.exists(&path);
            Ok((path, exists))
        }

        /// The day of the daily note at `path`, if it is one: the date in a
        /// window around `around` whose name renders to it.
        ///
        /// Rendering forward beats parsing backwards, which a moment format
        /// does not support — `DD-MM-YYYY` and `YYYY/MM/DD` would each need
        /// their own reader.
        pub fn daily_note_day(
            &self,
            format: &str,
            folder: &str,
            path: &str,
            around: &Stamp,
        ) -> Option<Stamp> {
            let base = around.days_from_epoch();
            (-WINDOW..=WINDOW).find_map(|delta| {
                let at = Stamp::from_unix((base + delta) * 86_400, 0);
                let rendered = self::path(format, folder.trim_matches('/'), &at).ok()?;
                (rendered == path).then_some(at)
            })
        }

        /// The nearest existing daily note before or after `from`.
        ///
        /// Obsidian steps over the days that have no note: from a note on
        /// the 10th with the 9th missing, "previous" is the 2nd.
        pub fn step_daily_note(
            &self,
            format: &str,
            folder: &str,
            from: &Stamp,
            forward: bool,
        ) -> Option<String> {
            let folder = folder.trim_matches('/');
            let base = from.days_from_epoch();
            (1..=WINDOW).find_map(|delta| {
                let day = if forward { base + delta } else { base - delta };
                let at = Stamp::from_unix(day * 86_400, 0);
                let candidate = path(format, folder, &at).ok()?;
                self.exists(&candidate).then_some(candidate)
            })
        }
    }
}

#[cfg(test)]
mod daily_tests {
    use super::daily::{self, DailyError};
    use crate::Vault;
    use scoria_templates::Stamp;
    use std::fs;

    fn at() -> Stamp {
        Stamp {
            year: 2026,
            month: 10,
            day: 18,
            hour: 9,
            minute: 7,
            second: 3,
        }
    }

    fn vault(folders: &[&str], notes: &[&str]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        for folder in folders {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        for note in notes {
            let path = dir.path().join(note);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "# note\n").unwrap();
        }
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    #[test]
    fn the_path_is_the_folder_and_the_rendered_format() {
        assert_eq!(
            daily::path("YYYY-MM-DD", "Journal", &at()).unwrap(),
            "Journal/2026-10-18.md"
        );
        assert_eq!(
            daily::path("YYYY-MM-DD", "", &at()).unwrap(),
            "2026-10-18.md"
        );
        // A format may name folders of its own.
        assert_eq!(
            daily::path("YYYY/MM/YYYY-MM-DD", "Journal", &at()).unwrap(),
            "Journal/2026/10/2026-10-18.md"
        );
        // A slash around the folder is not part of it.
        assert_eq!(
            daily::path("YYYY-MM-DD", "/Journal/", &at()).unwrap(),
            "Journal/2026-10-18.md"
        );
    }

    #[test]
    fn a_format_scoria_cannot_render_is_refused() {
        // Writing the wrong path would be a note in the wrong place, so a
        // token the formatter does not know stops the whole thing.
        let err = daily::path("GGGG-[W]ww", "Journal", &at()).unwrap_err();
        assert!(matches!(err, DailyError::Unsupported(_)), "{err:?}");
        assert!(err.to_string().contains("GGGG"));
        // A format rendering a forbidden character is refused too.
        let err = daily::path("YYYY:MM", "Journal", &at()).unwrap_err();
        assert!(matches!(err, DailyError::BadName(_)), "{err:?}");
    }

    #[test]
    fn the_configured_folder_has_to_exist_already() {
        let (_dir, vault) = vault(&["Journal"], &[]);
        assert_eq!(
            vault.daily_note("YYYY-MM-DD", "Journal", &at()).unwrap(),
            ("Journal/2026-10-18.md".to_string(), false)
        );
        // Obsidian writes nothing and says so; it does not create it.
        let err = vault
            .daily_note("YYYY-MM-DD", "MadeByProbe", &at())
            .unwrap_err();
        assert_eq!(err, DailyError::NoFolder("MadeByProbe".to_string()));
        assert_eq!(
            err.to_string(),
            "Failed to create daily note. Folder \u{201c}MadeByProbe\u{201d} not found."
        );
        // The root is always there.
        assert!(vault.daily_note("YYYY-MM-DD", "", &at()).is_ok());
    }

    #[test]
    fn an_existing_note_is_reported_rather_than_replaced() {
        let (_dir, vault) = vault(&["Journal"], &["Journal/2026-10-18.md"]);
        let (path, exists) = vault.daily_note("YYYY-MM-DD", "Journal", &at()).unwrap();
        assert_eq!((path.as_str(), exists), ("Journal/2026-10-18.md", true));
    }

    #[test]
    fn stepping_skips_the_days_that_have_no_note() {
        // The gappy set the probe used: from the 10th, previous is the 2nd
        // and next is the 20th.
        let (_dir, vault) = vault(
            &["Journal"],
            &[
                "Journal/2026-03-01.md",
                "Journal/2026-03-02.md",
                "Journal/2026-03-10.md",
                "Journal/2026-03-20.md",
            ],
        );
        let tenth = Stamp {
            year: 2026,
            month: 3,
            day: 10,
            hour: 0,
            minute: 0,
            second: 0,
        };
        assert_eq!(
            vault.step_daily_note("YYYY-MM-DD", "Journal", &tenth, false),
            Some("Journal/2026-03-02.md".to_string())
        );
        assert_eq!(
            vault.step_daily_note("YYYY-MM-DD", "Journal", &tenth, true),
            Some("Journal/2026-03-20.md".to_string())
        );
        // Nothing beyond the last one.
        let twentieth = Stamp { day: 20, ..tenth };
        assert_eq!(
            vault.step_daily_note("YYYY-MM-DD", "Journal", &twentieth, true),
            None
        );
    }

    #[test]
    fn a_note_s_own_day_is_found_by_rendering_rather_than_parsing() {
        let (_dir, vault) = vault(&["Journal"], &["Journal/18-10-2026.md"]);
        // A format that does not sort chronologically still resolves.
        let day = vault
            .daily_note_day("DD-MM-YYYY", "Journal", "Journal/18-10-2026.md", &at())
            .expect("the note's own day");
        assert_eq!((day.year, day.month, day.day), (2026, 10, 18));
        // A note that is not a daily note at all has no day.
        assert_eq!(
            vault.daily_note_day("DD-MM-YYYY", "Journal", "Journal/Meeting.md", &at()),
            None
        );
    }
}
