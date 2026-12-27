//! Restricted mode: whether a vault's community plugins may run on this
//! machine.
//!
//! A vault that came from someone else, or from another machine, can carry
//! plugins and the list that enables them. Nothing in the vault may say
//! that they run, so the answer is kept outside it, in Scoria's own
//! configuration folder, a file for each vault:
//! `restricted-mode/<id>.json`, holding
//! `{"path": "<the vault's folder>", "restricted": false}` once the person
//! at this machine has turned Restricted mode off there. **No file is
//! restricted**, and so is everything that is not exactly that answer for
//! exactly this folder ([`Switch`]). Obsidian's own switch, which lives in
//! its profile, is not read ([[Plugin SDK#Security model]]).
//!
//! The vault is known by the **canonical path of its folder**, links
//! resolved, and by nothing in it: one vault opened by two paths has one
//! answer, a link pointed at another folder does not take the answer along,
//! and a vault that is moved, renamed or copied has none where it now is.
//! As in Obsidian, whose registry knows a vault by its path too, another
//! folder put at a path that was answered for has that answer.
//!
//! A file each, written whole through a temporary file and a rename
//! ([`crate::write_config_file`]): two Scorias answering for two vaults
//! never write the same one.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The folder under the configuration folder.
pub const FOLDER: &str = "restricted-mode";

const PATH: &str = "path";
const RESTRICTED: &str = "restricted";

/// Whether Restricted mode is on for a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Turned off here, for this folder: its enabled plugins run.
    Off,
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
        *self == Switch::Off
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
        (Switch::Off, _) if !restricted => return Ok(()),
        (Switch::On, _) if restricted => return Ok(()),
        (_, map) => map,
    };
    map.insert(PATH.into(), place.root.clone().into());
    map.insert(RESTRICTED.into(), restricted.into());
    let failed = |e: std::io::Error| format!("{}: {e}", place.file.display());
    if let Some(folder) = place.file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    crate::write_config_file(&place.file, Value::Object(map).to_string().as_bytes()).map_err(failed)
}

/// [`forget`], under the configuration folder `config`. Where no answer
/// could be kept there is none to forget.
pub fn forget_in(config: Option<&Path>, root: &Path) -> Result<(), String> {
    let Ok(place) = Place::of(config, root) else {
        return Ok(());
    };
    match std::fs::remove_file(&place.file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", place.file.display()))
        }
        _ => Ok(()),
    }
}

/// Where a vault's answer is kept.
struct Place {
    file: PathBuf,
    /// The vault's canonical path as the file has it. A name that is not
    /// Unicode loses what cannot be written; the file's own name, made from
    /// the path itself, still tells two such apart.
    root: String,
}

impl Place {
    fn of(config: Option<&Path>, root: &Path) -> Result<Place, String> {
        let config = config.ok_or("there is no configuration folder to keep it in")?;
        let vault = std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
        if is_inside(config, &vault)? {
            // A vault made of somebody's whole home, or a configuration
            // folder named by a relative path: whatever can write the
            // vault, a sync or a plugin, could write the answer.
            return Err(format!(
                "Scoria's configuration folder ({}) is inside this vault, where the vault's own files could turn it off",
                config.display()
            ));
        }
        let name = format!("{}.json", crate::recovery::vault_id(&vault));
        Ok(Place {
            file: config.join(FOLDER).join(name),
            root: vault.to_string_lossy().into_owned(),
        })
    }

    /// The answer, and the keys the file holds.
    fn read(&self) -> (Switch, Map<String, Value>) {
        let unknown = |why: String| {
            let why = format!("{} {why}", self.file.display());
            (Switch::Unknown(why), Map::new())
        };
        let bytes = match std::fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Switch::Unset, Map::new())
            }
            Err(e) => return unknown(format!("cannot be read: {e}")),
        };
        let Ok(map) = serde_json::from_slice::<Map<String, Value>>(&bytes) else {
            return unknown("cannot be understood".into());
        };
        if map.get(PATH).and_then(Value::as_str) != Some(self.root.as_str()) {
            return unknown("is about another folder".into());
        }
        match map.get(RESTRICTED) {
            Some(Value::Bool(false)) => (Switch::Off, map),
            Some(Value::Bool(true)) => (Switch::On, map),
            _ => unknown("cannot be understood".into()),
        }
    }
}

/// Whether Scoria's folder under `config` is in `vault` (canonical), links
/// resolved in the part of it that exists. A `..` after that part cannot be
/// resolved and is an error.
fn is_inside(config: &Path, vault: &Path) -> Result<bool, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", config.display());
    let config = std::path::absolute(config.join(FOLDER)).map_err(failed)?;
    let mut there = config.as_path();
    loop {
        match std::fs::canonicalize(there) {
            Ok(real) => return Ok(real.starts_with(vault)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                there = match (there.parent(), there.file_name()) {
                    (Some(parent), Some(_)) => parent,
                    _ => return Err(failed(e)),
                }
            }
            Err(e) => return Err(failed(e)),
        }
    }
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
        assert_eq!(m.read("A"), Switch::Off);
        assert!(m.read("A").allows_plugins());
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
        assert_eq!(m.read("A"), Switch::Off);
        assert_eq!(m.read("link"), Switch::Off);
        // The link pointed at another vault does not take the answer along.
        std::fs::remove_file(m.at("link")).unwrap();
        symlink(m.at("B"), m.at("link")).unwrap();
        assert_eq!(m.read("link"), Switch::Unset);
        assert_eq!(m.read("A"), Switch::Off);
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
        for bad in [
            "", "[]", "true", "null", cut, &other, &zero, &missing, &nowhere,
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
        assert_eq!(read_in(Some(&inside), &m.at("B")), Switch::Off);
        std::fs::create_dir(inside.join("sandbox")).unwrap();
        assert_eq!(
            read_in(Some(&inside), &inside.join("sandbox")),
            Switch::Unset
        );
        // The answer that is there now is still none for the vault around.
        assert!(!read_in(Some(&inside), &m.at("A")).allows_plugins());
    }
}
