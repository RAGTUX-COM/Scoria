//! Whether Git may run in a vault on this machine.
//!
//! Git runs programs that a repository's own files name: hooks, filters, the
//! command that connects to a server, a file system monitor. A vault that
//! came from someone else with its `.git` folder brings that configuration
//! along, and with it the setting that has Scoria run Git on a timer. So
//! nothing in the vault may say that Git runs there: the answer is the
//! person's at this machine, and is kept in Scoria's configuration folder, a
//! file for each vault, `git-allowed/<id>.json`:
//!
//! ```json
//! {"path": "/home/me/notes", "folder": {"inode": 12, "created": "17…"},
//!  "opened_as": ["/home/me/link"], "allowed": true}
//! ```
//!
//! **No file is no**, and so is everything that is not exactly a yes for
//! exactly this folder. The folder is known by its canonical path, links
//! resolved, *and* by what the file system says it is ([`Identity`]): a
//! vault moved, renamed or copied has no answer where it now is, and nor has
//! another folder put at a path that was answered for. Withdrawing the
//! answer removes the file, and works for a folder that is gone.
//!
//! Only [`FOLDER`] and the word `allowed` are about Git: the rest is what
//! any answer about a vault that the vault may not give needs.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};

/// The folder under the configuration folder.
pub const FOLDER: &str = "git-allowed";

/// A record longer than this is none.
const MOST: u64 = 1 << 20;

/// Whether Git may run in a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Allowed here, for this very folder.
    Yes,
    /// Nobody has allowed it, or the record of it cannot be understood.
    No,
    /// It cannot be allowed, for this reason.
    Cannot(String),
}

/// The folder a question is about, as it was when the question was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    folder: PathBuf,
    identity: Identity,
}

impl Asked {
    /// The folder at `root`, links resolved.
    pub fn about(root: &Path) -> Result<Asked, String> {
        let failed = |e: io::Error| format!("{}: {e}", root.display());
        let folder = std::fs::canonicalize(root).map_err(failed)?;
        let identity = Identity::of(&folder).map_err(failed)?;
        Ok(Asked { folder, identity })
    }

    /// The folder's canonical path: what a question shows, what the record
    /// is for and where Git runs.
    pub fn folder(&self) -> PathBuf {
        plain(&self.folder)
    }
}

/// What the file system says a folder is, beside its path. The number of
/// the file system itself is left out where there is a creation time: Linux
/// and macOS hand those numbers out anew at each mount, so an answer would
/// not outlive a restart. A creation time does not come along with a copy or
/// out of an archive, and tells apart two folders that had one inode in turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Identity {
    inode: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<u64>,
    /// Nanoseconds since 1970 (on Windows, its own count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<String>,
}

impl Identity {
    #[cfg(unix)]
    fn of(folder: &Path) -> io::Result<Identity> {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(folder)?;
        if !meta.is_dir() {
            return Err(io::Error::other("not a folder"));
        }
        let created = (meta.created().ok())
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| since.as_nanos())
            // What a file system that keeps none may answer.
            .filter(|nanos| *nanos != 0)
            .map(|nanos| nanos.to_string());
        Ok(Identity {
            inode: meta.ino(),
            device: created.is_none().then(|| meta.dev()),
            created,
        })
    }

    #[cfg(windows)]
    fn of(folder: &Path) -> io::Result<Identity> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        };
        // Without that flag a folder does not open.
        let open = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(folder)?;
        let meta = open.metadata()?;
        if !meta.is_dir() {
            return Err(io::Error::other("not a folder"));
        }
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is `open`'s, which outlives the call, and
        // `info` is a structure of the type the call fills in.
        unsafe { GetFileInformationByHandle(HANDLE(open.as_raw_handle()), &mut info) }
            .map_err(io::Error::other)?;
        Ok(Identity {
            inode: u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
            device: Some(u64::from(info.dwVolumeSerialNumber)),
            created: Some(meta.creation_time().to_string()),
        })
    }
}

/// A record, as the file has it. A key named twice is no record.
#[derive(Debug, Serialize, Deserialize)]
struct Record {
    path: String,
    folder: Identity,
    /// The paths the vault was opened by when it was answered for, where
    /// they are not `path`: what a list of vaults may know it as once the
    /// folder, and with it the way from the one to the other, is gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    opened_as: Vec<String>,
    allowed: bool,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// The answer for the vault at `root`, from Scoria's configuration folder.
pub fn read(root: &Path) -> Answer {
    read_in(crate::registry::config_dir().as_deref(), root)
}

/// Lets Git run in the folder that was asked about, opened as `root`.
pub fn allow(asked: &Asked, root: &Path) -> Result<(), String> {
    allow_in(crate::registry::config_dir().as_deref(), asked, root)
}

/// Takes the answer for the vault at `root` back.
pub fn withdraw(root: &Path) -> Result<(), String> {
    withdraw_in(crate::registry::config_dir().as_deref(), root)
}

/// [`read`], under the configuration folder `config`.
pub fn read_in(config: Option<&Path>, root: &Path) -> Answer {
    let place = Asked::about(root).and_then(|asked| Ok((record_file(config, &asked)?, asked)));
    let (file, asked) = match place {
        Ok(place) => place,
        Err(why) => return Answer::Cannot(why),
    };
    match read_record(&file) {
        Some(record)
            if record.allowed
                && record.path == asked.folder.to_string_lossy()
                && record.folder == asked.identity =>
        {
            Answer::Yes
        }
        _ => Answer::No,
    }
}

/// [`allow`], under the configuration folder `config`. The answer is about
/// the folder the question showed: with another at its path by now nothing
/// is written.
pub fn allow_in(config: Option<&Path>, asked: &Asked, root: &Path) -> Result<(), String> {
    let now = Asked::about(root)?;
    if now != *asked {
        return Err(format!(
            "{} is no longer the folder that was asked about",
            root.display()
        ));
    }
    let file = record_file(config, asked)?;
    let path = asked.folder.to_string_lossy().into_owned();
    let opened_as = std::path::absolute(root)
        .map(|p| p.to_string_lossy().into_owned())
        .ok()
        .filter(|p| *p != path);
    // Whatever was there, a damaged record included, was no answer for this
    // folder; the keys of a later Scoria stay with a readable one.
    let extra = read_record(&file).map(|r| r.extra).unwrap_or_default();
    let record = Record {
        path,
        folder: asked.identity.clone(),
        opened_as: opened_as.into_iter().collect(),
        allowed: true,
        extra,
    };
    let failed = |e: io::Error| format!("{}: {e}", file.display());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let bytes = serde_json::to_vec(&record).map_err(|e| failed(e.into()))?;
    crate::write_config_file(&file, &bytes).map_err(failed)?;
    match read_in(config, root) {
        Answer::Yes => Ok(()),
        _ => Err(format!("{} does not hold what was written", file.display())),
    }
}

/// [`withdraw`], under the configuration folder `config`. Every record that
/// may be this vault's goes, by the path it has now, the one it would have
/// if it were still there, and the ones it was opened by; the folder itself
/// need not exist.
pub fn withdraw_in(config: Option<&Path>, root: &Path) -> Result<(), String> {
    let Some(config) = config else {
        return Ok(());
    };
    let folder = config.join(FOLDER);
    let mut paths: Vec<PathBuf> = vec![root.to_path_buf()];
    paths.extend(std::path::absolute(root));
    paths.extend(std::fs::canonicalize(root));
    if let (Some(parent), Some(name)) = (root.parent(), root.file_name()) {
        paths.extend(std::fs::canonicalize(parent).map(|p| p.join(name)));
    }
    let mut failed = None;
    let mut remove = |file: &Path| match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            failed = Some(format!("{}: {e}", file.display()));
        }
        _ => {}
    };
    for path in &paths {
        remove(&folder.join(file_name(path)));
    }
    let names: Vec<_> = paths.iter().map(|p| p.to_string_lossy()).collect();
    match std::fs::read_dir(&folder) {
        Ok(entries) => {
            for file in entries.flatten().map(|entry| entry.path()) {
                let of_this = read_record(&file).is_some_and(|record| {
                    (names.iter())
                        .any(|n| record.path == *n || record.opened_as.iter().any(|o| o == n))
                });
                if of_this {
                    remove(&file);
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => failed = Some(format!("{}: {e}", folder.display())),
    }
    failed.map_or(Ok(()), Err)
}

fn file_name(folder: &Path) -> String {
    format!("{}.json", crate::recovery::vault_id(folder))
}

/// Where the answer about a folder is kept, or why none can be.
fn record_file(config: Option<&Path>, asked: &Asked) -> Result<PathBuf, String> {
    let config = config.ok_or("there is no configuration folder to keep the answer in")?;
    let failed = |e: io::Error| format!("{}: {e}", config.display());
    let folder = std::path::absolute(config).map_err(failed)?.join(FOLDER);
    if leads_through(&folder, &asked.folder).map_err(failed)? {
        // A vault made of somebody's whole home: whatever can write the
        // vault, a sync or an archive unpacked over it, could write the
        // answer.
        return Err(format!(
            "Scoria's configuration folder ({}) is inside this vault, where the vault's own files could give the answer",
            config.display()
        ));
    }
    Ok(folder.join(file_name(&asked.folder)))
}

fn read_record(file: &Path) -> Option<Record> {
    // Not through a link, which could lead into a vault.
    if !std::fs::symlink_metadata(file).ok()?.is_file() {
        return None;
    }
    serde_json::from_slice(&crate::read_at_most(file, MOST).ok()?).ok()
}

/// Whether anything in `vault` (canonical) has a say in where `path` leads:
/// the folder itself, one it is in, or one that holds a link on the way
/// there. A link in the vault that leads out of it counts, since the vault
/// could point it back.
fn leads_through(path: &Path, vault: &Path) -> io::Result<bool> {
    const LINKS: usize = 40;
    let parts = |path: &Path| -> Vec<OsString> {
        path.components()
            .map(|c| c.as_os_str().to_owned())
            .collect()
    };
    let mut left: VecDeque<OsString> = parts(path).into();
    let mut at = PathBuf::new();
    let mut folders = Vec::new();
    let mut links = 0;
    while let Some(part) = left.pop_front() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                at.pop();
                continue;
            }
            Some(Component::Normal(_)) => {}
            _ => {
                at.push(&part);
                continue;
            }
        }
        folders.push(at.clone());
        let next = at.join(&part);
        match std::fs::symlink_metadata(&next) {
            Ok(meta) if meta.is_symlink() => {
                links += 1;
                if links > LINKS {
                    return Err(io::Error::other("too many links"));
                }
                let target = std::fs::read_link(&next)?;
                if target.has_root() {
                    at = PathBuf::new();
                }
                for part in parts(&target).into_iter().rev() {
                    left.push_front(part);
                }
            }
            Ok(_) => at = next,
            Err(e) if e.kind() == io::ErrorKind::NotFound => at = next,
            Err(e) => return Err(e),
        }
    }
    folders.push(at);
    for folder in folders {
        match std::fs::canonicalize(&folder) {
            Ok(real) if real.starts_with(vault) => return Ok(true),
            // Not there yet: the one it will be made in was looked at.
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(false)
}

/// A canonical path as people and Git write it: without the `\\?\` that
/// Windows puts before one.
fn plain(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{share}"));
        }
        if let Some(drive) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(drive);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Machine {
        dir: tempfile::TempDir,
    }

    impl Machine {
        fn new() -> Machine {
            let dir = tempfile::tempdir().unwrap();
            for folder in ["A", "B"] {
                std::fs::create_dir(dir.path().join(folder)).unwrap();
            }
            Machine { dir }
        }
        fn at(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }
        fn read(&self, vault: &str) -> Answer {
            read_in(Some(&self.at("config")), &self.at(vault))
        }
        fn allow(&self, vault: &str) -> Result<(), String> {
            let asked = Asked::about(&self.at(vault))?;
            allow_in(Some(&self.at("config")), &asked, &self.at(vault))
        }
        fn withdraw(&self, vault: &str) {
            withdraw_in(Some(&self.at("config")), &self.at(vault)).unwrap();
        }
        fn records(&self) -> Vec<PathBuf> {
            std::fs::read_dir(self.at("config").join(FOLDER))
                .map(|all| all.map(|e| e.unwrap().path()).collect())
                .unwrap_or_default()
        }
        fn record(&self) -> PathBuf {
            let records = self.records();
            assert_eq!(records.len(), 1, "{records:?}");
            records[0].clone()
        }
    }

    #[test]
    fn a_vault_nobody_answered_for_is_a_no_and_reading_writes_nothing() {
        let m = Machine::new();
        assert_eq!(m.read("A"), Answer::No);
        assert!(!m.at("config").exists());
        assert!(matches!(read_in(None, &m.at("A")), Answer::Cannot(_)));
        assert!(allow_in(None, &Asked::about(&m.at("A")).unwrap(), &m.at("A")).is_err());
        assert!(matches!(m.read("gone"), Answer::Cannot(_)));
        m.withdraw("A");
    }

    #[test]
    fn a_yes_is_for_one_vault_until_it_is_withdrawn() {
        let m = Machine::new();
        m.allow("A").unwrap();
        assert_eq!(m.read("A"), Answer::Yes);
        assert_eq!(m.read("B"), Answer::No);
        assert_eq!(std::fs::read_dir(m.at("A")).unwrap().count(), 0);
        m.allow("B").unwrap();
        m.withdraw("A");
        assert_eq!(m.read("A"), Answer::No);
        assert_eq!(m.read("B"), Answer::Yes);
    }

    #[test]
    fn a_vault_moved_or_copied_and_another_at_its_path_have_no_answer() {
        let m = Machine::new();
        m.allow("A").unwrap();
        // The record inside the vault says nothing.
        std::fs::copy(m.record(), m.at("A/git-allowed.json")).unwrap();
        std::fs::rename(m.at("A"), m.at("Moved")).unwrap();
        assert_eq!(m.read("Moved"), Answer::No);
        // Under the name the new place's record would have, it is about
        // the old place.
        let there = Asked::about(&m.at("Moved")).unwrap();
        let file = record_file(Some(&m.at("config")), &there).unwrap();
        std::fs::copy(m.record(), &file).unwrap();
        assert_eq!(m.read("Moved"), Answer::No);
        std::fs::remove_file(file).unwrap();
        // Another folder at the path that was answered for.
        std::fs::create_dir(m.at("A")).unwrap();
        assert_eq!(m.read("A"), Answer::No);
        // It can be answered for in its own right, and the first one, back
        // at its place, then has no answer.
        m.allow("A").unwrap();
        assert_eq!(m.read("A"), Answer::Yes);
        std::fs::rename(m.at("A"), m.at("Other")).unwrap();
        std::fs::rename(m.at("Moved"), m.at("A")).unwrap();
        assert_eq!(m.read("A"), Answer::No);
    }

    #[test]
    fn an_answer_is_for_the_folder_that_was_shown() {
        let m = Machine::new();
        let asked = Asked::about(&m.at("A")).unwrap();
        std::fs::rename(m.at("A"), m.at("old")).unwrap();
        std::fs::rename(m.at("B"), m.at("A")).unwrap();
        assert!(allow_in(Some(&m.at("config")), &asked, &m.at("A")).is_err());
        assert_eq!(m.read("A"), Answer::No);
        assert!(m.records().is_empty());
    }

    #[test]
    fn a_vault_that_is_gone_can_be_withdrawn() {
        let m = Machine::new();
        m.allow("A").unwrap();
        std::fs::remove_dir(m.at("A")).unwrap();
        m.withdraw("A");
        assert!(m.records().is_empty());
        std::fs::create_dir(m.at("A")).unwrap();
        assert_eq!(m.read("A"), Answer::No);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_vault_is_that_vault_and_no_other() {
        use std::os::unix::fs::symlink;
        let m = Machine::new();
        symlink(m.at("A"), m.at("link")).unwrap();
        m.allow("link").unwrap();
        assert_eq!(m.read("A"), Answer::Yes);
        assert_eq!(m.read("link"), Answer::Yes);
        std::fs::remove_file(m.at("link")).unwrap();
        symlink(m.at("B"), m.at("link")).unwrap();
        assert_eq!(m.read("link"), Answer::No);
        // Known by the link alone, with link and folder both gone.
        std::fs::remove_file(m.at("link")).unwrap();
        std::fs::remove_dir(m.at("A")).unwrap();
        m.withdraw("link");
        assert!(m.records().is_empty());
    }

    #[test]
    fn a_record_that_is_no_answer_is_a_no_and_can_be_answered_again() {
        let m = Machine::new();
        m.allow("A").unwrap();
        let record = m.record();
        let good = std::fs::read_to_string(&record).unwrap();
        let cases = [
            String::new(),
            "[]".into(),
            "true".into(),
            good[..good.len() - 1].to_string(),
            good.replace("true", "\"true\""),
            good.replace("true", "1"),
            good.replace("true", "false"),
            good.replace("allowed", "allow"),
            good.replace("\"path\"", "\"paths\""),
            good.replace("inode", "node"),
            good.replace("\"allowed\":true", "\"allowed\":false,\"allowed\":true"),
        ];
        for bad in cases {
            assert_ne!(bad, good);
            std::fs::write(&record, &bad).unwrap();
            assert_eq!(m.read("A"), Answer::No, "{bad}");
            m.allow("A").unwrap();
            assert_eq!(m.read("A"), Answer::Yes, "{bad}");
        }
        std::fs::write(
            &record,
            good.replace('{', "{\"later\":[1],").replacen(
                "\"folder\":{\"later\":[1],",
                "\"folder\":{",
                1,
            ),
        )
        .unwrap();
        m.allow("A").unwrap();
        assert!(std::fs::read_to_string(&record)
            .unwrap()
            .contains("\"later\":[1]"));
        std::fs::remove_file(&record).unwrap();
        std::fs::create_dir(&record).unwrap();
        assert_eq!(m.read("A"), Answer::No);
        assert!(m.allow("A").is_err());
    }

    #[test]
    fn a_configuration_folder_inside_the_vault_allows_nothing() {
        let m = Machine::new();
        let inside = m.at("A/.config/scoria");
        let asked = Asked::about(&m.at("A")).unwrap();
        assert!(matches!(
            read_in(Some(&inside), &m.at("A")),
            Answer::Cannot(_)
        ));
        assert!(allow_in(Some(&inside), &asked, &m.at("A")).is_err());
        assert!(!inside.exists());
        // For a vault beside it, or inside it, it is as good as any other.
        let beside = Asked::about(&m.at("B")).unwrap();
        allow_in(Some(&inside), &beside, &m.at("B")).unwrap();
        assert_eq!(read_in(Some(&inside), &m.at("B")), Answer::Yes);
        std::fs::create_dir(inside.join("sandbox")).unwrap();
        assert_eq!(read_in(Some(&inside), &inside.join("sandbox")), Answer::No);
    }

    /// A way to the records that goes through the vault is the vault's to
    /// change, wherever it leads now.
    #[cfg(unix)]
    #[test]
    fn a_link_in_the_vault_on_the_way_to_the_records_allows_nothing() {
        use std::os::unix::fs::symlink;
        let m = Machine::new();
        std::fs::create_dir_all(m.at("elsewhere")).unwrap();
        // The records' own folder is a link out of the vault.
        std::fs::create_dir_all(m.at("A/config")).unwrap();
        symlink(m.at("elsewhere"), m.at("A/config").join(FOLDER)).unwrap();
        assert!(matches!(
            read_in(Some(&m.at("A/config")), &m.at("A")),
            Answer::Cannot(_)
        ));
        // So is one a link outside the vault leads to first.
        symlink(m.at("elsewhere"), m.at("A/hop")).unwrap();
        symlink("A/hop", m.at("outer")).unwrap();
        assert!(matches!(
            read_in(Some(&m.at("outer")), &m.at("A")),
            Answer::Cannot(_)
        ));
        assert_eq!(read_in(Some(&m.at("outer")), &m.at("B")), Answer::No);
        // A record that is itself a link is none.
        m.allow("B").unwrap();
        let record = m.record();
        std::fs::rename(&record, m.at("A/record")).unwrap();
        symlink(m.at("A/record"), &record).unwrap();
        assert_eq!(m.read("B"), Answer::No);
        // Links that go round are an error, not a yes.
        symlink(m.at("round"), m.at("round")).unwrap();
        assert!(matches!(
            read_in(Some(&m.at("round")), &m.at("A")),
            Answer::Cannot(_)
        ));
    }
}
