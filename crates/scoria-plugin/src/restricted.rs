//! Obsidian's Restricted mode, read so a vault that is restricted there
//! runs no plugin here.
//!
//! Obsidian does not keep the switch in the vault. It is the machine's:
//! a record in the local storage of Obsidian's own data folder, under
//! `enable-plugin-<vault id>`, the id being the vault's sixteen hex digits
//! in that folder's `obsidian.json`. The value `true` is Restricted mode
//! off; a vault Obsidian has opened and holds no such record for is
//! restricted, which is how every vault starts.
//!
//! That form is read off the files Obsidian left on one Linux machine
//! (2026-12-23), not probed: no run of `tools/obsidian-probe` has toggled
//! the switch and compared the folder before and after, so what turning
//! Restricted mode back on leaves behind (no record, or one that is not
//! `true`) is not on record. Both read as restricted here.
//!
//! Local storage is Chromium's: a LevelDB folder, `Local Storage/leveldb`,
//! whose keys are `_<origin>\0` followed by the key with a byte before it
//! naming its encoding, the values encoded the same way. Nothing in it or
//! beside it is opened for writing, locked or changed: the files are read
//! into memory and the database is opened there, so Obsidian may be
//! running, and a read that fails is reported rather than guessed at.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use scoria_vault::registry::VaultRegistry;

/// The origin Obsidian's window is served from, and so the one its local
/// storage is kept under.
const ORIGIN: &str = "app://obsidian.md";
/// The key's start; the vault's id follows.
const KEY: &str = "enable-plugin-";
/// More local storage than this is not read into memory. Obsidian's own
/// is a few tens of kilobytes.
const MAX_STORAGE: u64 = 64 * 1024 * 1024;

/// What Obsidian says of community plugins in one vault on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Restricted {
    /// Obsidian keeps no state for the vault: it is not installed here, or
    /// has never opened this folder. Scoria's own enabled list decides.
    #[default]
    Unknown,
    /// Restricted mode is off: community plugins were turned on.
    Off,
    /// Restricted mode is on.
    On,
    /// Obsidian knows the vault, and what it holds for it could not be
    /// read. Taken as restricted, with the reason to show.
    Unreadable(String),
}

impl Restricted {
    /// Whether no plugin may be loaded.
    pub fn blocks(&self) -> bool {
        matches!(self, Restricted::On | Restricted::Unreadable(_))
    }

    /// The sentence to show when plugins are held back, or none.
    pub fn message(&self) -> Option<String> {
        match self {
            Restricted::Unknown | Restricted::Off => None,
            Restricted::On => Some(
                "Restricted mode is on in Obsidian for this vault, so no plugin is loaded".into(),
            ),
            Restricted::Unreadable(why) => Some(format!(
                "Obsidian's Restricted mode could not be read ({why}), so no plugin is loaded"
            )),
        }
    }
}

/// The folders Obsidian may keep its data in on this machine:
/// `$SCORIA_OBSIDIAN_DIR` alone when it is set, otherwise the desktop's
/// per-user folder for an app named `obsidian` and, on Linux, the ones its
/// Flatpak and Snap packages use instead.
pub fn obsidian_dirs() -> Vec<PathBuf> {
    if let Some(dir) = std::env::var_os("SCORIA_OBSIDIAN_DIR") {
        return vec![PathBuf::from(dir)];
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs = Vec::new();
    if cfg!(target_os = "windows") {
        dirs.extend(
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("USERPROFILE")
                        .map(|p| PathBuf::from(p).join("AppData/Roaming"))
                })
                .map(|p| p.join("obsidian")),
        );
    } else if cfg!(target_os = "macos") {
        dirs.extend(home.map(|h| h.join("Library/Application Support/obsidian")));
    } else {
        dirs.extend(
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(".config")))
                .map(|p| p.join("obsidian")),
        );
        if let Some(home) = home {
            dirs.push(home.join(".var/app/md.obsidian.Obsidian/config/obsidian"));
            dirs.push(home.join("snap/obsidian/current/.config/obsidian"));
        }
    }
    dirs
}

/// Restricted mode for the vault at `root`, as the Obsidian data folders
/// in `dirs` hold it. A folder that restricts the vault outweighs one that
/// does not, and one that does not outweighs one that has never seen it.
pub fn read(root: &Path, dirs: &[PathBuf]) -> Restricted {
    let mut answer = Restricted::Unknown;
    for dir in dirs {
        match read_dir(root, dir) {
            Restricted::Unknown => {}
            Restricted::Off => answer = Restricted::Off,
            blocked => return blocked,
        }
    }
    answer
}

/// The same from one data folder.
fn read_dir(root: &Path, dir: &Path) -> Restricted {
    let list = dir.join("obsidian.json");
    if !list.is_file() {
        return Restricted::Unknown;
    }
    // Read only: the registry is never saved from here.
    let registry = match VaultRegistry::load(&list) {
        Ok(registry) => registry,
        Err(error) => return Restricted::Unreadable(error.to_string()),
    };
    let wanted = std::fs::canonicalize(root).ok();
    let ids: Vec<&str> = registry
        .vaults()
        .into_iter()
        .filter(|(id, entry)| {
            registry.find(root).is_some_and(|(found, _)| found == *id)
                || (wanted.is_some() && std::fs::canonicalize(&entry.path).ok() == wanted)
        })
        .map(|(id, _)| id)
        .collect();
    if ids.is_empty() {
        return Restricted::Unknown;
    }
    let storage = dir.join("Local Storage").join("leveldb");
    if !storage.is_dir() {
        // A vault on the list and no local storage at all: nothing was
        // ever turned on.
        return Restricted::On;
    }
    let keys: Vec<String> = ids.iter().map(|id| format!("{KEY}{id}")).collect();
    // Obsidian may be writing the folder; one more look settles a file
    // that went away between the listing and the read.
    let values = local_storage(&storage, &keys).or_else(|_| local_storage(&storage, &keys));
    match values {
        Ok(values) if values.iter().all(|v| v.as_deref() == Some("true")) => Restricted::Off,
        Ok(_) => Restricted::On,
        Err(error) => Restricted::Unreadable(error),
    }
}

/// The values of `keys` in the local storage at `folder`, each `None` when
/// there is no such record.
fn local_storage(folder: &Path, keys: &[String]) -> Result<Vec<Option<String>>, String> {
    let mut files = Vec::new();
    let mut total = 0u64;
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        // The lock is Obsidian's, and its text logs say nothing.
        if name == "LOCK" || name.to_string_lossy().starts_with("LOG") {
            continue;
        }
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() {
            continue;
        }
        total += meta.len();
        if total > MAX_STORAGE {
            return Err("its local storage is too large to read".into());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(entry.path())
            .and_then(|mut file| file.read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", name.to_string_lossy()))?;
        files.push((name, bytes));
    }
    let keys = keys.to_vec();
    // The reader is not ours and the bytes are another program's: a panic
    // on something it did not expect is one more way of not reading it.
    std::panic::catch_unwind(move || lookup(files, &keys))
        .unwrap_or_else(|_| Err("its local storage is not a LevelDB this build reads".into()))
}

/// Opens the copied files as a database held in memory and looks the keys
/// up. What opening one writes (a new log, a manifest) goes to memory too.
fn lookup(
    files: Vec<(std::ffi::OsString, Vec<u8>)>,
    keys: &[String],
) -> Result<Vec<Option<String>>, String> {
    let mut options = rusty_leveldb::in_memory();
    options.create_if_missing = false;
    let at = Path::new("local-storage");
    for (name, bytes) in files {
        options
            .env
            .open_writable_file(&at.join(name))
            .and_then(|mut file| Ok(file.write_all(&bytes)?))
            .map_err(|e| e.to_string())?;
    }
    let mut db = rusty_leveldb::DB::open(at, options).map_err(|e| e.to_string())?;
    Ok(keys
        .iter()
        .map(|key| db.get(&storage_key(key)).and_then(|v| storage_text(&v)))
        .collect())
}

/// A local storage key as Chromium files it: the origin between `_` and a
/// zero byte, then the key, one byte per character, after a 1 saying so.
/// (A key with a character past Latin-1 is UTF-16 after a 0; these have
/// none.)
fn storage_key(key: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(ORIGIN.len() + key.len() + 3);
    bytes.push(b'_');
    bytes.extend_from_slice(ORIGIN.as_bytes());
    bytes.push(0);
    bytes.push(1);
    bytes.extend_from_slice(key.as_bytes());
    bytes
}

/// A local storage value's text: Latin-1 after a 1, UTF-16 (little end
/// first) after a 0.
fn storage_text(value: &[u8]) -> Option<String> {
    match value.split_first()? {
        (1, rest) => Some(rest.iter().map(|&b| b as char).collect()),
        (0, rest) => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const ID: &str = "0123456789abcdef";

    /// Every file under `dir` with its bytes, to show nothing was touched.
    fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut seen = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(at) = stack.pop() {
            for entry in std::fs::read_dir(&at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    seen.insert(path.clone(), std::fs::read(&path).unwrap());
                }
            }
        }
        seen
    }

    /// An Obsidian data folder listing `vault` under [`ID`].
    fn data_dir(vault: &Path) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let list = serde_json::json!({
            "vaults": { ID: { "path": vault, "ts": 1765400000000i64, "open": true } },
            "updateDisabled": true,
        });
        // Not the spelling serde would give it back in.
        let text = serde_json::to_string_pretty(&list).unwrap() + "\n\n";
        std::fs::write(dir.path().join("obsidian.json"), text).unwrap();
        dir
    }

    /// Writes a local storage folder under `dir` holding `records`, as raw
    /// LevelDB keys and values, through the database's own writer. With
    /// `tables` the records are flushed out of the log into a table file,
    /// as they are after Obsidian has run a while.
    fn write_storage(dir: &Path, records: &[(Vec<u8>, Vec<u8>)], tables: bool) {
        let options = rusty_leveldb::in_memory();
        let env = options.env.clone();
        let at = Path::new("db");
        let mut db = rusty_leveldb::DB::open(at, options).unwrap();
        for (key, value) in records {
            db.put(key, value).unwrap();
        }
        db.flush().unwrap();
        if tables {
            db.compact_range(b"", b"\xff").unwrap();
        }
        let folder = dir.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&folder).unwrap();
        for name in env.children(at).unwrap() {
            let mut bytes = Vec::new();
            env.open_sequential_file(&at.join(&name))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            std::fs::write(folder.join(&name), bytes).unwrap();
        }
        // Chromium holds this one while it runs.
        std::fs::write(folder.join("LOCK"), b"").unwrap();
    }

    fn latin1(text: &str) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    fn record(key: &str, value: &str) -> (Vec<u8>, Vec<u8>) {
        (storage_key(key), latin1(value))
    }

    #[test]
    fn no_obsidian_folder_is_unknown() {
        let vault = tempfile::tempdir().unwrap();
        let nowhere = vault.path().join("no-such-folder");
        assert_eq!(read(vault.path(), &[nowhere]), Restricted::Unknown);
        assert_eq!(read(vault.path(), &[]), Restricted::Unknown);
        assert!(!Restricted::Unknown.blocks());
    }

    #[test]
    fn a_vault_obsidian_never_opened_is_unknown() {
        let vault = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let dir = data_dir(other.path());
        write_storage(dir.path(), &[record(&format!("{KEY}{ID}"), "true")], false);
        assert_eq!(
            read(vault.path(), &[dir.path().to_path_buf()]),
            Restricted::Unknown
        );
    }

    #[test]
    fn a_listed_vault_with_no_record_is_restricted() {
        let vault = tempfile::tempdir().unwrap();
        let dir = data_dir(vault.path());
        // No local storage at all.
        assert_eq!(
            read(vault.path(), &[dir.path().to_path_buf()]),
            Restricted::On
        );
        // Local storage with other vaults' records and other keys.
        write_storage(
            dir.path(),
            &[
                record(&format!("{KEY}fedcba9876543210"), "true"),
                record(&format!("{ID}-base-font-size"), "17"),
            ],
            false,
        );
        let mode = read(vault.path(), &[dir.path().to_path_buf()]);
        assert_eq!(mode, Restricted::On);
        assert!(mode.blocks());
        assert!(mode.message().unwrap().contains("Restricted mode is on"));
    }

    #[test]
    fn true_is_restricted_mode_off_from_the_log_and_from_a_table() {
        for tables in [false, true] {
            let vault = tempfile::tempdir().unwrap();
            let dir = data_dir(vault.path());
            write_storage(dir.path(), &[record(&format!("{KEY}{ID}"), "true")], tables);
            let mode = read(vault.path(), &[dir.path().to_path_buf()]);
            assert_eq!(mode, Restricted::Off, "tables: {tables}");
            assert!(!mode.blocks());
            assert_eq!(mode.message(), None);
        }
    }

    #[test]
    fn anything_but_true_is_restricted() {
        let key = format!("{KEY}{ID}");
        let utf16 = |text: &str| {
            let mut bytes = vec![0];
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        for (value, expected) in [
            (latin1("false"), Restricted::On),
            (latin1(""), Restricted::On),
            (latin1("TRUE"), Restricted::On),
            (vec![], Restricted::On),
            (vec![7, b't'], Restricted::On),
            (utf16("false"), Restricted::On),
            // The same text in local storage's other encoding.
            (utf16("true"), Restricted::Off),
        ] {
            let vault = tempfile::tempdir().unwrap();
            let dir = data_dir(vault.path());
            write_storage(dir.path(), &[(storage_key(&key), value.clone())], false);
            assert_eq!(
                read(vault.path(), &[dir.path().to_path_buf()]),
                expected,
                "{value:?}"
            );
        }
    }

    #[test]
    fn a_record_deleted_after_it_was_written_is_restricted() {
        let vault = tempfile::tempdir().unwrap();
        let dir = data_dir(vault.path());
        let key = storage_key(&format!("{KEY}{ID}"));
        let options = rusty_leveldb::in_memory();
        let env = options.env.clone();
        let at = Path::new("db");
        let mut db = rusty_leveldb::DB::open(at, options).unwrap();
        db.put(&key, &latin1("true")).unwrap();
        db.flush().unwrap();
        db.compact_range(b"", b"\xff").unwrap();
        db.delete(&key).unwrap();
        db.flush().unwrap();
        let folder = dir.path().join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&folder).unwrap();
        for name in env.children(at).unwrap() {
            let mut bytes = Vec::new();
            env.open_sequential_file(&at.join(&name))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            std::fs::write(folder.join(&name), bytes).unwrap();
        }
        assert_eq!(
            read(vault.path(), &[dir.path().to_path_buf()]),
            Restricted::On
        );
    }

    #[test]
    fn storage_that_cannot_be_read_blocks_and_says_why() {
        let vault = tempfile::tempdir().unwrap();
        let dir = data_dir(vault.path());
        let folder = dir.path().join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("CURRENT"), b"MANIFEST-000001\n").unwrap();
        std::fs::write(folder.join("MANIFEST-000001"), b"not a manifest").unwrap();
        let mode = read(vault.path(), &[dir.path().to_path_buf()]);
        assert!(matches!(mode, Restricted::Unreadable(_)), "{mode:?}");
        assert!(mode.blocks());
        assert!(mode.message().unwrap().contains("could not be read"));

        // A list that is not the document: the vault may be on it.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("obsidian.json"), b"{ not json").unwrap();
        let mode = read(vault.path(), &[dir.path().to_path_buf()]);
        assert!(matches!(mode, Restricted::Unreadable(_)), "{mode:?}");
    }

    #[test]
    fn a_folder_that_restricts_outweighs_one_that_does_not() {
        let vault = tempfile::tempdir().unwrap();
        let off = data_dir(vault.path());
        write_storage(off.path(), &[record(&format!("{KEY}{ID}"), "true")], false);
        let on = data_dir(vault.path());
        let unknown = tempfile::tempdir().unwrap();
        let dirs = |list: &[&Path]| list.iter().map(|p| p.to_path_buf()).collect::<Vec<_>>();
        assert_eq!(
            read(vault.path(), &dirs(&[unknown.path(), off.path()])),
            Restricted::Off
        );
        assert_eq!(
            read(vault.path(), &dirs(&[off.path(), unknown.path()])),
            Restricted::Off
        );
        assert_eq!(
            read(vault.path(), &dirs(&[off.path(), on.path()])),
            Restricted::On
        );
        assert_eq!(
            read(vault.path(), &dirs(&[on.path(), off.path()])),
            Restricted::On
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_vault_is_found_through_a_symlink() {
        let vault = tempfile::tempdir().unwrap();
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("vault");
        std::os::unix::fs::symlink(vault.path(), &link).unwrap();
        let dir = data_dir(vault.path());
        assert_eq!(read(&link, &[dir.path().to_path_buf()]), Restricted::On);
    }

    #[test]
    fn reading_changes_no_byte_of_obsidians_folder() {
        for tables in [false, true] {
            let vault = tempfile::tempdir().unwrap();
            let dir = data_dir(vault.path());
            write_storage(
                dir.path(),
                &[
                    record(&format!("{KEY}{ID}"), "true"),
                    record("pdfjs.history", "{}"),
                ],
                tables,
            );
            let before = snapshot(dir.path());
            assert!(before.len() >= 5, "{:?}", before.keys());
            assert_eq!(
                read(vault.path(), &[dir.path().to_path_buf()]),
                Restricted::Off
            );
            assert_eq!(snapshot(dir.path()), before);
        }
    }

    #[test]
    fn the_key_and_the_values_are_chromiums() {
        assert_eq!(
            storage_key("enable-plugin-0123456789abcdef"),
            b"_app://obsidian.md\x00\x01enable-plugin-0123456789abcdef"
        );
        assert_eq!(storage_text(b"\x01true").as_deref(), Some("true"));
        assert_eq!(
            storage_text(b"\x00t\x00r\x00u\x00e\x00").as_deref(),
            Some("true")
        );
        assert_eq!(storage_text(b""), None);
        assert_eq!(storage_text(b"\x02true"), None);
    }
}
