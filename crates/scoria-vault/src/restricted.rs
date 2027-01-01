//! Restricted mode: whether a vault's community plugins may run on this
//! machine.
//!
//! A vault that came from someone else, or from another machine, can carry
//! plugins and the list that enables them. Nothing in the vault may say
//! that they run, so the answer is kept outside it, in Scoria's own
//! configuration folder, a file for each vault:
//! `restricted-mode/<id>.json`, holding
//! `{"path": "<the vault's folder>", "folder": "<which folder that is>",
//! "restricted": false}` once the person at this machine has turned
//! Restricted mode off there. **No file is
//! restricted**, and so is everything that is not exactly that answer for
//! exactly this folder ([`Switch`]). Obsidian's own switch, which lives in
//! its profile, is not read ([[Plugin SDK#Security model]]).
//!
//! The vault is known by the **canonical path of its folder**, links
//! resolved, and by nothing in it: one vault opened by two paths has one
//! answer, a link pointed at another folder does not take the answer along,
//! and a vault that is moved, renamed or copied has none where it now is.
//! `folder` is the file system's own word for the folder at that path
//! ([`identity`]), so that another folder put in its place later has no
//! answer either.
//!
//! A file each, written whole through a temporary file and a rename
//! ([`crate::write_config_file`]): two Scorias answering for two vaults
//! never write the same one.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The folder under the configuration folder.
pub const FOLDER: &str = "restricted-mode";

const PATH: &str = "path";
const FOLDER_ID: &str = "folder";
const RESTRICTED: &str = "restricted";

/// Whether Restricted mode is on for a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Turned off here, for this folder: its enabled plugins run, by
    /// this leave.
    Off(Leave),
    /// On because nobody has said otherwise.
    Unset,
    /// Turned back on here.
    On,
    /// On because the answer cannot be had, for this reason.
    Unknown(String),
}

impl Switch {
    /// Whether plugins may run. The one question asked before any of a
    /// plugin is compiled, and only one answer is yes.
    pub fn allows_plugins(&self) -> bool {
        self.leave().is_some()
    }

    /// The leave to run the vault's plugins, where there is one.
    pub fn leave(&self) -> Option<&Leave> {
        match self {
            Switch::Off(leave) => Some(leave),
            Switch::Unset | Switch::On | Switch::Unknown(_) => None,
        }
    }
}

/// Leave to run the plugins of one vault. It can only be had by reading the
/// answer that gives it ([`read`]), and what loads a plugin asks for one,
/// so there is no way to a running plugin past the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leave {
    config: PathBuf,
    /// The vault's folder, canonical.
    root: PathBuf,
    record: PathBuf,
    stamp: Option<Stamp>,
}

impl Leave {
    /// Whether it is leave for the vault at `root`.
    pub fn covers(&self, root: &Path) -> bool {
        std::fs::canonicalize(root).is_ok_and(|root| root == self.root)
    }

    /// Whether the record still gives it: another Scoria may have turned
    /// Restricted mode on since. One look at the file while it is as it
    /// was, so it can be asked before every call into a plugin.
    pub fn stands(&self) -> bool {
        (self.stamp.is_some() && Stamp::of(&self.record) == self.stamp)
            || read_in(Some(&self.config), &self.root).allows_plugins()
    }
}

/// What changes when a file is written again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp(std::time::SystemTime, u64, u64);

impl Stamp {
    fn of(file: &Path) -> Option<Stamp> {
        let meta = std::fs::metadata(file).ok()?;
        #[cfg(unix)]
        let number = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let number = 0;
        Some(Stamp(meta.modified().ok()?, meta.len(), number))
    }
}

/// The switch of the vault at `root`, from Scoria's configuration folder.
pub fn read(root: &Path) -> Switch {
    read_in(crate::registry::config_dir().as_deref(), root)
}

/// Turns Restricted mode on or off for the vault at `root`.
pub fn write(root: &Path, restricted: bool) -> Result<(), String> {
    write_in(crate::registry::config_dir().as_deref(), root, restricted)
}

/// Forgets the answer for the vault at `root`, which is restricted again.
pub fn forget(root: &Path) -> Result<(), String> {
    forget_in(crate::registry::config_dir().as_deref(), root)
}

/// The folder an answer for the vault at `root` is about, as the record
/// writes it: links resolved.
pub fn recorded_path(root: &Path) -> Result<String, String> {
    Place::of(crate::registry::config_dir().as_deref(), root).map(|place| place.root)
}

/// [`read`], under the configuration folder `config`.
pub fn read_in(config: Option<&Path>, root: &Path) -> Switch {
    match Place::of(config, root) {
        Ok(place) => place.read().0,
        Err(why) => Switch::Unknown(why),
    }
}

/// [`write`], under the configuration folder `config`. A file that is there
/// and is no answer is left as it is and is the error: what it was to say
/// is not known. The keys of a readable one that Scoria does not know stay.
pub fn write_in(config: Option<&Path>, root: &Path, restricted: bool) -> Result<(), String> {
    let place = Place::of(config, root)?;
    let mut map = match place.read() {
        (Switch::Unknown(why), _) => {
            return Err(format!(
                "{why} (with that file removed, it can be answered again)"
            ))
        }
        (Switch::Off(_), _) if !restricted => return Ok(()),
        (Switch::On, _) if restricted => return Ok(()),
        (_, map) => map,
    };
    map.insert(PATH.into(), place.root.clone().into());
    map.insert(FOLDER_ID.into(), place.identity.clone().into());
    map.insert(RESTRICTED.into(), restricted.into());
    let failed = |e: std::io::Error| format!("{}: {e}", place.file.display());
    if let Some(folder) = place.file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    crate::write_config_file(&place.file, Value::Object(map).to_string().as_bytes()).map_err(failed)
}

/// [`forget`], under the configuration folder `config`. The folder may be
/// gone: then it is the answer for the path it had. Where no answer could
/// be kept there is none to forget. An error says what may be left.
pub fn forget_in(config: Option<&Path>, root: &Path) -> Result<(), String> {
    let Some(config) = config else {
        return Ok(());
    };
    let root = std::path::absolute(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let remove = |path: &Path| {
        let file = record_of(config, path);
        match std::fs::remove_file(&file) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    };
    let as_spelled = remove(&root)?;
    // A link whose folder is away for now still says which folder that is.
    let leads_to =
        passed(&root).and_then(|on_the_way| resolved(on_the_way.last().unwrap_or(&root)));
    match leads_to {
        Ok(resolved) => remove(&resolved).map(|_| ()),
        // Where the path leads cannot be told, and there was an answer for
        // the path itself: that was the one.
        Err(_) if as_spelled => Ok(()),
        Err(e) => Err(format!("{}: {e}", root.display())),
    }
}

/// The file the answer for the vault at `vault` is in.
fn record_of(config: &Path, vault: &Path) -> PathBuf {
    config
        .join(FOLDER)
        .join(format!("{}.json", crate::recovery::vault_id(vault)))
}

/// Where a vault's answer is kept.
struct Place {
    config: PathBuf,
    file: PathBuf,
    vault: PathBuf,
    /// The vault's canonical path as the file has it. A name that is not
    /// Unicode loses what cannot be written; the file's own name, made from
    /// the path itself, still tells two such apart.
    root: String,
    /// Which folder is at that path now.
    identity: String,
}

impl Place {
    fn of(config: Option<&Path>, root: &Path) -> Result<Place, String> {
        let config = config.ok_or("there is no configuration folder to keep it in")?;
        let vault = std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
        if is_inside(&config.join(FOLDER), &vault)
            .map_err(|e| format!("{}: {e}", config.display()))?
        {
            // A vault made of somebody's whole home, or a configuration
            // folder named by a relative path: whatever can write the
            // vault, a sync or a plugin, could write the answer.
            return Err(format!(
                "Scoria's configuration folder ({}) is inside this vault, where the vault's own files could turn it off",
                config.display()
            ));
        }
        let identity = identity(&vault).map_err(|e| format!("{}: {e}", vault.display()))?;
        Ok(Place {
            config: config.to_path_buf(),
            file: record_of(config, &vault),
            root: vault.to_string_lossy().into_owned(),
            vault,
            identity,
        })
    }

    /// The answer, and the keys the file holds.
    fn read(&self) -> (Switch, Map<String, Value>) {
        let unknown = |why: String| {
            let why = format!("{} {why}", self.file.display());
            (Switch::Unknown(why), Map::new())
        };
        // Before the bytes: a write in between is then seen by the next look.
        let stamp = Stamp::of(&self.file);
        let bytes = match std::fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Switch::Unset, Map::new())
            }
            Err(e) => return unknown(format!("cannot be read: {e}")),
        };
        let Ok(Keys(map)) = serde_json::from_slice::<Keys>(&bytes) else {
            return unknown("cannot be understood".into());
        };
        if map.get(PATH).and_then(Value::as_str) != Some(self.root.as_str()) {
            return unknown("is about another folder".into());
        }
        let Some(Value::Bool(restricted)) = map.get(RESTRICTED) else {
            return unknown("cannot be understood".into());
        };
        // An answer about the folder that was here before this one: nobody
        // has answered for this one, and a new answer takes its place.
        if map.get(FOLDER_ID).and_then(Value::as_str) != Some(self.identity.as_str()) {
            return (Switch::Unset, map);
        }
        match restricted {
            true => (Switch::On, map),
            false => {
                let leave = Leave {
                    config: self.config.clone(),
                    root: self.vault.clone(),
                    record: self.file.clone(),
                    stamp,
                };
                (Switch::Off(leave), map)
            }
        }
    }
}

/// The keys of a record, none of them written twice: of two answers in one
/// file neither is one.
struct Keys(Map<String, Value>);

impl<'de> serde::Deserialize<'de> for Keys {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Keys, D::Error> {
        struct Once;
        impl<'de> serde::de::Visitor<'de> for Once {
            type Value = Keys;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut of: A) -> Result<Keys, A::Error> {
                let mut map = Map::new();
                while let Some((key, value)) = of.next_entry::<String, Value>()? {
                    if map.insert(key, value).is_some() {
                        return Err(serde::de::Error::custom("a key is there twice"));
                    }
                }
                Ok(Keys(map))
            }
        }
        from.deserialize_map(Once)
    }
}

/// Which folder is at `path`, told apart from another one put there later:
/// its number on its file system and when it was made. The number alone is
/// given to the next folder once this one is deleted, on some file systems
/// at once. The device is left out: Linux numbers those anew at a boot or a
/// mount. A file system that numbers its folders anew as well (some FUSE
/// ones) makes a new folder of the vault each time, which is restricted.
fn identity(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::metadata(path)?;
    #[cfg(unix)]
    let number = std::os::unix::fs::MetadataExt::ino(&meta);
    #[cfg(windows)]
    let number = numbers(path)?.1;
    #[cfg(not(any(unix, windows)))]
    let number = 0;
    let made = (meta.created().ok())
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or("-".to_string(), |at| at.as_nanos().to_string());
    Ok(format!("{number}:{made}"))
}

/// The device a folder is on and its number there, links followed: two
/// paths with the same are one folder, now.
#[cfg(unix)]
fn numbers(path: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}
#[cfg(windows)]
fn numbers(path: &Path) -> std::io::Result<(u64, u64)> {
    let handle = winapi_util::Handle::from_path_any(path)?;
    let about = winapi_util::file::information(&handle)?;
    Ok((about.volume_serial_number(), about.file_index()))
}
#[cfg(not(any(unix, windows)))]
fn numbers(_: &Path) -> std::io::Result<(u64, u64)> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// `path` with the links resolved in the part of it that exists. A `..`
/// after that part cannot be resolved and is an error.
fn resolved(path: &Path) -> std::io::Result<PathBuf> {
    let mut there = path;
    loop {
        match std::fs::canonicalize(there) {
            Ok(real) => {
                let rest = path.strip_prefix(there).unwrap_or(Path::new(""));
                return Ok(match rest.as_os_str().is_empty() {
                    true => real,
                    false => real.join(rest),
                });
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                there = match (there.parent(), there.file_name()) {
                    (Some(parent), Some(_)) => parent,
                    _ => return Err(e),
                }
            }
            Err(e) => return Err(e),
        }
    }
}

/// Every folder that is passed through on the way to `path`, one link
/// followed at a time: a link that leads to another link has the folder the
/// second one is in among them, which `canonicalize` does not tell of.
/// What does not exist yet is taken as it is spelled.
fn passed(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    use std::path::Component;
    let parts = |path: &Path| -> Vec<std::ffi::OsString> {
        (path.components().rev())
            .map(|part| part.as_os_str().to_owned())
            .collect()
    };
    let mut ahead = parts(path);
    let mut here = PathBuf::new();
    let mut found = Vec::new();
    let mut links = 0;
    while let Some(part) = ahead.pop() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                here.pop();
            }
            Some(Component::Normal(_)) => {
                let next = here.join(&part);
                let link = match std::fs::symlink_metadata(&next) {
                    Ok(meta) => meta.is_symlink(),
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                        ) =>
                    {
                        false
                    }
                    Err(e) => return Err(e),
                };
                if link {
                    links += 1;
                    if links > 40 {
                        return Err(std::io::Error::other("too many links"));
                    }
                    ahead.extend(parts(&std::fs::read_link(&next)?));
                    continue;
                }
                here = next;
            }
            Some(Component::CurDir) | None => continue,
            // A prefix or a root: `push` starts over from it.
            Some(Component::Prefix(_)) => {
                here.push(&part);
                continue;
            }
            Some(Component::RootDir) => here.push(&part),
        }
        found.push(here.clone());
    }
    Ok(found)
}

/// Whether what can write `vault` (canonical) could write what is in
/// `answers`, a folder in Scoria's configuration folder, or put something
/// else in its place: either folder is in the vault, as it is spelled, where
/// its links lead, or at any link on the way there. A folder on the way is
/// the vault by its path or by being the same folder, which another name for
/// it (a bind mount, a share of this machine, another case) does not hide.
pub(crate) fn is_inside(answers: &Path, vault: &Path) -> std::io::Result<bool> {
    let answers = std::path::absolute(answers)?;
    let vault_is = numbers(vault).ok();
    let is_vault =
        |folder: &Path| folder == vault || vault_is.is_some() && numbers(folder).ok() == vault_is;
    Ok(passed(&answers)?.iter().any(|folder| is_vault(folder))
        || [resolved(&answers)?, answers]
            .iter()
            .any(|path| path.ancestors().any(is_vault)))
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
        fn read(&self, vault: &str) -> Switch {
            read_in(Some(&self.at("config")), &self.at(vault))
        }
        /// Whether plugins run, by an answer that says so.
        fn off(&self, vault: &str) -> bool {
            self.read(vault).allows_plugins()
        }
        fn write(&self, vault: &str, restricted: bool) -> Result<(), String> {
            write_in(Some(&self.at("config")), &self.at(vault), restricted)
        }
        /// The one record there is.
        fn record(&self) -> PathBuf {
            let folder = std::fs::read_dir(self.at("config").join(FOLDER)).unwrap();
            let files: Vec<_> = folder.map(|e| e.unwrap().path()).collect();
            assert_eq!(files.len(), 1, "{files:?}");
            files[0].clone()
        }
    }

    #[test]
    fn a_vault_nobody_answered_for_is_restricted_and_reading_writes_nothing() {
        let m = Machine::new();
        assert_eq!(m.read("A"), Switch::Unset);
        assert!(!m.read("A").allows_plugins());
        assert!(!m.at("config").exists());
        // Nor is it off where there is nowhere to keep an answer, or no vault.
        assert!(!read_in(None, &m.at("A")).allows_plugins());
        assert!(write_in(None, &m.at("A"), false).is_err());
        assert!(matches!(m.read("gone"), Switch::Unknown(_)));
    }

    #[test]
    fn turning_it_off_is_for_one_vault_and_turning_it_on_again_is_kept() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        assert!(m.off("A"));
        assert_eq!(m.read("B"), Switch::Unset);
        m.write("A", true).unwrap();
        assert_eq!(m.read("A"), Switch::On);
        assert!(!m.read("A").allows_plugins());
        // Each vault has a file of its own, and nothing is in the vault.
        m.write("A", false).unwrap();
        let of_a = m.record();
        let before = std::fs::read(&of_a).unwrap();
        m.write("B", false).unwrap();
        m.write("B", true).unwrap();
        assert_eq!(std::fs::read(&of_a).unwrap(), before);
        assert_eq!(std::fs::read_dir(m.at("A")).unwrap().count(), 0);
        forget_in(Some(&m.at("config")), &m.at("A")).unwrap();
        assert_eq!(m.read("A"), Switch::Unset);
        forget_in(Some(&m.at("config")), &m.at("A")).unwrap();
    }

    #[test]
    fn a_vault_moved_renamed_or_copied_is_restricted_where_it_now_is() {
        let m = Machine::new();
        // An id or a record of its own inside the vault says nothing.
        std::fs::create_dir(m.at("A/.obsidian")).unwrap();
        m.write("A", false).unwrap();
        std::fs::copy(m.record(), m.at("A/.obsidian/restricted-mode.json")).unwrap();
        std::fs::rename(m.at("A"), m.at("Moved")).unwrap();
        assert_eq!(m.read("Moved"), Switch::Unset);
        // The record copied to the name the new place would have is about
        // the old place.
        let place = Place::of(Some(&m.at("config")), &m.at("Moved")).unwrap();
        std::fs::copy(m.record(), &place.file).unwrap();
        assert!(matches!(m.read("Moved"), Switch::Unknown(_)));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_vault_is_that_vault_and_no_other() {
        use std::os::unix::fs::symlink;
        let m = Machine::new();
        symlink(m.at("A"), m.at("link")).unwrap();
        m.write("link", false).unwrap();
        assert!(m.off("A"));
        assert!(m.off("link"));
        // The link pointed at another vault does not take the answer along.
        std::fs::remove_file(m.at("link")).unwrap();
        symlink(m.at("B"), m.at("link")).unwrap();
        assert_eq!(m.read("link"), Switch::Unset);
        assert!(m.off("A"));
        // Nor does a folder's own place, replaced by a link.
        std::fs::rename(m.at("A"), m.at("old")).unwrap();
        symlink(m.at("B"), m.at("A")).unwrap();
        assert_eq!(m.read("A"), Switch::Unset);
    }

    #[test]
    fn a_record_that_is_no_answer_is_restricted_and_left_as_it_is() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        let record = m.record();
        let good = std::fs::read_to_string(&record).unwrap();
        let other = good.replace("false", "\"false\"");
        let zero = good.replace("false", "0");
        let missing = good.replace("restricted", "restrict");
        let nowhere = good.replace("path", "paths");
        let cut = &good[..good.len() - 1];
        let twice = good.replace('{', "{\"restricted\":true,");
        for bad in [
            &twice, "", "[]", "true", "null", cut, &other, &zero, &missing, &nowhere,
        ] {
            std::fs::write(&record, bad).unwrap();
            let Switch::Unknown(why) = m.read("A") else {
                panic!("{bad:?} is no answer");
            };
            assert!(why.contains(&record.display().to_string()), "{why}");
            for restricted in [false, true] {
                assert!(m.write("A", restricted).unwrap_err().starts_with(&why));
            }
            assert_eq!(std::fs::read_to_string(&record).unwrap(), bad);
        }
        // What cannot be read at all: here, a folder of that name.
        std::fs::remove_file(&record).unwrap();
        std::fs::create_dir(&record).unwrap();
        assert!(matches!(m.read("A"), Switch::Unknown(_)));
        assert!(m.write("A", false).is_err());
    }

    #[test]
    fn a_key_of_a_later_scoria_stays_and_no_temporary_file_does() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        let record = m.record();
        let text = std::fs::read_to_string(&record).unwrap();
        std::fs::write(&record, text.replace('{', "{\"later\":[1],")).unwrap();
        m.write("A", true).unwrap();
        assert_eq!(m.read("A"), Switch::On);
        assert_eq!(m.record(), record);
        let text = std::fs::read_to_string(&record).unwrap();
        assert!(text.contains(r#""later":[1]"#), "{text}");
    }

    #[test]
    fn a_configuration_folder_inside_the_vault_turns_nothing_off() {
        let m = Machine::new();
        let inside = m.at("A/.config/scoria");
        assert!(matches!(
            read_in(Some(&inside), &m.at("A")),
            Switch::Unknown(_)
        ));
        assert!(write_in(Some(&inside), &m.at("A"), false).is_err());
        assert!(!inside.exists());
        // For a vault beside it, or one that is inside it, it is as good
        // as any other.
        write_in(Some(&inside), &m.at("B"), false).unwrap();
        assert!(read_in(Some(&inside), &m.at("B")).allows_plugins());
        std::fs::create_dir(inside.join("sandbox")).unwrap();
        assert_eq!(
            read_in(Some(&inside), &inside.join("sandbox")),
            Switch::Unset
        );
        // The answer that is there now is still none for the vault around.
        assert!(!read_in(Some(&inside), &m.at("A")).allows_plugins());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_a_configuration_folder_in_the_vault_hides_nothing() {
        use std::os::unix::fs::symlink;
        let m = Machine::new();
        let inside = m.at("A/.config/scoria");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir(m.at("elsewhere")).unwrap();
        // The answers' folder leads out of the vault, but the link to it is
        // in the vault, which can point it anywhere.
        symlink(m.at("elsewhere"), inside.join(FOLDER)).unwrap();
        assert!(write_in(Some(&inside), &m.at("A"), false).is_err());
        assert!(!read_in(Some(&inside), &m.at("A")).allows_plugins());
        // So is the configuration folder's own, by another name of the vault.
        symlink(m.at("A"), m.at("name")).unwrap();
        symlink(m.at("elsewhere"), m.at("A/out")).unwrap();
        for config in ["A/out", "name/out", "name/.config/scoria"] {
            assert!(
                write_in(Some(&m.at(config)), &m.at("A"), false).is_err(),
                "{config}"
            );
        }
        // And a link outside the vault that leads into it.
        symlink(&inside, m.at("config")).unwrap();
        assert!(m.write("A", false).is_err());
    }

    #[test]
    fn another_folder_at_the_same_path_has_no_answer() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        // Beside the old one, so that it cannot be given its number.
        std::fs::rename(m.at("A"), m.at("old")).unwrap();
        std::fs::create_dir(m.at("A")).unwrap();
        assert_eq!(m.read("A"), Switch::Unset);
        // Answered for, it takes the old answer's place.
        m.write("A", false).unwrap();
        assert!(m.off("A"));
        // Moved away and back, it is the folder it was.
        std::fs::rename(m.at("A"), m.at("away")).unwrap();
        std::fs::rename(m.at("away"), m.at("A")).unwrap();
        assert!(m.off("A"));
        // A record that does not say which folder it is about is none.
        let text = std::fs::read_to_string(m.record()).unwrap();
        std::fs::write(m.record(), text.replace("\"folder\"", "\"was\"")).unwrap();
        assert_eq!(m.read("A"), Switch::Unset);
    }

    #[test]
    fn a_vault_that_is_gone_can_be_forgotten() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        std::fs::remove_dir(m.at("A")).unwrap();
        forget_in(Some(&m.at("config")), &m.at("A")).unwrap();
        let left = std::fs::read_dir(m.at("config").join(FOLDER)).unwrap();
        assert_eq!(left.count(), 0);
        std::fs::create_dir(m.at("A")).unwrap();
        assert_eq!(m.read("A"), Switch::Unset);
    }

    /// Where the path of a vault cannot be followed any more, its answer is
    /// still the one for that path; where there is none, that is an error.
    #[cfg(unix)]
    #[test]
    fn a_vault_whose_path_leads_nowhere_can_be_forgotten() {
        let m = Machine::new();
        // By a link further up, as macOS has its temporary folders: the
        // answer is for the path with that link resolved.
        std::fs::create_dir(m.at("real")).unwrap();
        std::os::unix::fs::symlink(m.at("real"), m.at("up")).unwrap();
        let vault = m.at("up/p/v");
        std::fs::create_dir_all(&vault).unwrap();
        let config = m.at("config");
        write_in(Some(&config), &vault, false).unwrap();
        std::fs::remove_dir_all(m.at("up/p")).unwrap();
        std::fs::write(m.at("up/p"), "").unwrap();
        forget_in(Some(&config), &vault).unwrap();
        assert_eq!(std::fs::read_dir(config.join(FOLDER)).unwrap().count(), 0);
        std::os::unix::fs::symlink(m.at("loop"), m.at("loop")).unwrap();
        assert!(forget_in(Some(&config), &m.at("loop")).is_err());
    }

    /// A vault on a drive that is unplugged, opened by a link to it: the
    /// answer is found by where the link leads, so it is not there when the
    /// drive is back.
    #[cfg(unix)]
    #[test]
    fn a_vault_behind_a_link_to_nothing_for_now_is_forgotten() {
        let m = Machine::new();
        std::fs::create_dir_all(m.at("drive/v")).unwrap();
        std::os::unix::fs::symlink("drive/v", m.at("link")).unwrap();
        m.write("link", false).unwrap();
        assert!(m.off("drive/v"));
        std::fs::rename(m.at("drive"), m.at("unplugged")).unwrap();
        forget_in(Some(&m.at("config")), &m.at("link")).unwrap();
        std::fs::rename(m.at("unplugged"), m.at("drive")).unwrap();
        assert_eq!(m.read("link"), Switch::Unset);
    }

    /// `~/.config` a link into the vault, to a link there that leads out:
    /// neither end is in the vault, and the vault can turn it elsewhere.
    #[cfg(unix)]
    #[test]
    fn a_link_in_the_vault_halfway_to_the_answers_hides_nothing() {
        use std::os::unix::fs::symlink;
        let m = Machine::new();
        std::fs::create_dir(m.at("A/dot")).unwrap();
        std::fs::create_dir_all(m.at("out/scoria")).unwrap();
        symlink("../../out", m.at("A/dot/config")).unwrap();
        symlink(m.at("A/dot/config"), m.at("cfg")).unwrap();
        let config = m.at("cfg/scoria");
        assert!(write_in(Some(&config), &m.at("A"), false).is_err());
        assert!(matches!(
            read_in(Some(&config), &m.at("A")),
            Switch::Unknown(_)
        ));
        // The links are nothing to a vault they do not pass through.
        write_in(Some(&config), &m.at("B"), false).unwrap();
        assert!(read_in(Some(&config), &m.at("B")).allows_plugins());
        symlink(m.at("round"), m.at("round")).unwrap();
        assert!(matches!(
            read_in(Some(&m.at("round")), &m.at("A")),
            Switch::Unknown(_)
        ));
    }

    #[test]
    fn a_leave_is_for_one_vault_and_ends_with_the_answer() {
        let m = Machine::new();
        m.write("A", false).unwrap();
        let switch = m.read("A");
        let leave = switch.leave().unwrap();
        assert!(leave.covers(&m.at("A")) && !leave.covers(&m.at("B")));
        assert!(leave.stands());
        // Written again and still a yes.
        let text = std::fs::read_to_string(m.record()).unwrap();
        std::fs::write(m.record(), text.replace('{', "{\"later\":1,")).unwrap();
        assert!(leave.stands());
        // As another Scoria turns Restricted mode on.
        m.write("A", true).unwrap();
        assert!(!leave.stands());
        m.write("A", false).unwrap();
        assert!(leave.stands());
        std::fs::remove_file(m.record()).unwrap();
        assert!(!leave.stands());
    }
}
