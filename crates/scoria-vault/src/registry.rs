//! The vaults this machine has opened: what the vault switcher lists.
//!
//! Obsidian keeps the list outside every vault, in `obsidian.json` under
//! the app's configuration folder, as `{"vaults": {<id>: {"path", "ts",
//! "open"}}}` — a sixteen-hex-digit id per vault, the folder's absolute
//! path, the millisecond time it was last opened, and `open: true` on the
//! vaults a window is showing. Scoria writes the same document as
//! `scoria.json` under its own folder (`~/.config/scoria` on Linux,
//! `%APPDATA%\scoria` on Windows, `~/Library/Application Support/scoria`
//! on macOS, or `$SCORIA_CONFIG_DIR`), never inside a vault, and keeps
//! every key it does not know.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// The file's name under the configuration folder.
pub const FILE_NAME: &str = "scoria.json";

/// One remembered vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    /// The vault folder, absolute.
    pub path: PathBuf,
    /// When it was last opened, in milliseconds since the epoch.
    pub ts: i64,
    /// Whether a window is showing it now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl VaultEntry {
    /// The vault's name: its folder's, as the switcher shows it.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Document {
    #[serde(default)]
    vaults: IndexMap<String, VaultEntry>,
    /// The "Window frame style" of Settings → Interface: `hidden`, `custom`
    /// or `native`. Obsidian keeps the choice in its own `obsidian.json`
    /// beside the vault list rather than under any vault's `.obsidian`
    /// (changing it wrote nothing there, probed 2026-10-20), and so does
    /// Scoria. Absent means `hidden`, the default on Linux and Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame: Option<String>,
    /// "Custom app icon" of Settings → Appearance: the name of the copy of
    /// the chosen image kept beside this file, `icon.png` (or `.ico`,
    /// `.icns`). Obsidian copies the picked file into its user-data folder
    /// under that name and writes `"icon": "icon.png"` into `obsidian.json`;
    /// "Restore default" deletes the copy and drops the key (probed
    /// 2026-11-04).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    /// "Spellcheck languages" of Settings → Editor. Obsidian keeps the list
    /// in the browser's local storage under `spellcheck-languages`, a JSON
    /// array of codes such as `["en-US","de"]`, with no vault in the key
    /// and nothing under any `.obsidian` (probed 2026-11-15), so it is the
    /// machine's, like the frame style. Absent means `["en-US"]`.
    #[serde(
        default,
        rename = "spellcheck-languages",
        skip_serializing_if = "Option::is_none"
    )]
    spellcheck_languages: Option<Vec<String>>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// The list, read from and written back to one file.
#[derive(Debug, Clone)]
pub struct VaultRegistry {
    path: PathBuf,
    doc: Document,
}

impl VaultRegistry {
    /// Where the file lives on this machine, or `None` when the desktop
    /// gives no configuration folder to put it in.
    pub fn default_path() -> Option<PathBuf> {
        Some(config_dir()?.join(FILE_NAME))
    }

    /// Reads the file at `path`; a missing file is an empty list, and a
    /// file that is not the document is an error rather than something to
    /// overwrite.
    pub fn load(path: impl Into<PathBuf>) -> std::io::Result<VaultRegistry> {
        let path = path.into();
        let doc = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{}: {e}", path.display()),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Document::default(),
            Err(e) => return Err(e),
        };
        Ok(VaultRegistry { path, doc })
    }

    /// The machine's own list, from [`Self::default_path`].
    pub fn open() -> std::io::Result<Option<VaultRegistry>> {
        Self::default_path().map(Self::load).transpose()
    }

    /// Where this list is written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The vaults in the document's own order, which is the order the
    /// switcher lists them in: a vault keeps the place it was first opened
    /// in and a new one goes last, whatever `ts` says. Obsidian's switcher
    /// does the same — the menu of a registry whose entries were out of
    /// recency order listed them in key order, with the open vault fourth
    /// of six rather than first (probe of 2026-10-29).
    pub fn vaults(&self) -> Vec<(&str, &VaultEntry)> {
        self.doc
            .vaults
            .iter()
            .map(|(id, entry)| (id.as_str(), entry))
            .collect()
    }

    /// The entry for `root`, if the folder is on the list.
    pub fn find(&self, root: &Path) -> Option<(&str, &VaultEntry)> {
        self.doc
            .vaults
            .iter()
            .find(|(_, e)| same_folder(&e.path, root))
            .map(|(id, e)| (id.as_str(), e))
    }

    /// Notes that `root` is the vault this window shows now: its entry
    /// (made if it is new) gets the time and `open`, and every other entry
    /// loses `open`, since Scoria shows one vault per process. Returns the
    /// vault's id.
    ///
    /// An entry that is already there keeps its path as it is spelled. If
    /// the folder is on the list more than once -- a list written before
    /// `docs/scoria` and `docs\scoria` were known to be one folder on
    /// Windows -- the first entry is the vault's and the rest are dropped.
    pub fn record_open(&mut self, root: &Path, now_ms: i64) -> String {
        let root = absolute(root);
        for entry in self.doc.vaults.values_mut() {
            entry.open = false;
        }
        let id = match self.find(&root) {
            Some((id, _)) => id.to_string(),
            None => {
                let id = fresh_id(&root, now_ms, |id| !self.doc.vaults.contains_key(id));
                self.doc.vaults.insert(
                    id.clone(),
                    VaultEntry {
                        path: root.clone(),
                        ts: now_ms,
                        open: false,
                        extra: Map::new(),
                    },
                );
                id
            }
        };
        self.doc
            .vaults
            .retain(|other, e| *other == id || !same_folder(&e.path, &root));
        let entry = self.doc.vaults.get_mut(&id).expect("just inserted");
        entry.ts = now_ms;
        entry.open = true;
        id
    }

    /// Drops the entry with `id`, which does not touch the folder.
    pub fn forget(&mut self, id: &str) -> bool {
        self.doc.vaults.shift_remove(id).is_some()
    }

    /// Updates the stored path of the entry with `id`, keeping its `ts`,
    /// `open` flag, and any unknown keys. Returns `false` if no entry has
    /// `id`.
    pub fn set_path(&mut self, id: &str, path: &Path) -> bool {
        let Some(entry) = self.doc.vaults.get_mut(id) else {
            return false;
        };
        entry.path = absolute(path);
        true
    }

    /// The stored window frame style, if one was ever chosen.
    pub fn frame(&self) -> Option<&str> {
        self.doc.frame.as_deref()
    }

    /// Records the window frame style; `None` drops the key.
    pub fn set_frame(&mut self, frame: Option<&str>) {
        self.doc.frame = frame.map(str::to_string);
    }

    /// The spellcheck languages, if they were ever changed.
    pub fn spellcheck_languages(&self) -> Option<&[String]> {
        self.doc.spellcheck_languages.as_deref()
    }

    /// Records the spellcheck languages; `None` drops the key.
    pub fn set_spellcheck_languages(&mut self, languages: Option<Vec<String>>) {
        self.doc.spellcheck_languages = languages;
    }

    /// Whether links of `scheme` (in lower case) open without the question
    /// first. Obsidian keeps "Always open mailto:// links" in its own
    /// `obsidian.json` beside the vault list, as `"openSchemes":
    /// {"mailto": true}`, and nothing in the vault (probed 2026-12-25).
    pub fn opens_scheme(&self, scheme: &str) -> bool {
        self.doc
            .extra
            .get("openSchemes")
            .and_then(|schemes| schemes.get(scheme))
            == Some(&Value::Bool(true))
    }

    /// Records that links of `scheme` open without the question.
    pub fn open_scheme_always(&mut self, scheme: &str) {
        let schemes = self
            .doc
            .extra
            .entry("openSchemes")
            .or_insert_with(|| Value::Object(Map::new()));
        if !schemes.is_object() {
            *schemes = Value::Object(Map::new());
        }
        schemes[scheme] = Value::Bool(true);
    }

    /// The custom app icon's file name, relative to the folder this file
    /// lives in, if one was chosen.
    pub fn icon(&self) -> Option<&str> {
        self.doc.icon.as_deref()
    }

    /// Where the custom app icon is kept, if one was chosen.
    pub fn icon_path(&self) -> Option<PathBuf> {
        let name = self.icon()?;
        Some(self.path.parent()?.join(name))
    }

    /// Records the custom app icon's file name; `None` drops the key.
    pub fn set_icon(&mut self, icon: Option<&str>) {
        self.doc.icon = icon.map(str::to_string);
    }

    /// "Choose" on the Custom app icon row: copies `source` beside this
    /// file as `icon.<ext>`, records it, and writes the document. Only the
    /// three kinds Obsidian's dialog offers are taken — PNG, ICO and ICNS —
    /// and a copy left by an earlier choice of another kind is deleted.
    /// Returns the name recorded.
    pub fn install_icon(&mut self, source: &Path) -> std::io::Result<String> {
        let ext = source
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| ICON_EXTENSIONS.contains(&e.as_str()))
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("{} is not a PNG, ICO or ICNS file", source.display()),
                )
            })?;
        let dir = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        std::fs::create_dir_all(&dir)?;
        let name = format!("icon.{ext}");
        let target = dir.join(&name);
        std::fs::copy(source, &target)?;
        if let Some(old) = self.icon_path().filter(|old| *old != target) {
            match std::fs::remove_file(&old) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        self.set_icon(Some(&name));
        self.save()?;
        Ok(name)
    }

    /// "Restore default" on the Custom app icon row: deletes the copy and
    /// drops the key, and writes the document.
    pub fn clear_icon(&mut self) -> std::io::Result<()> {
        if let Some(path) = self.icon_path() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        self.set_icon(None);
        self.save()
    }

    /// Writes the document back, making the folder it lives in.
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string(&self.doc)?;
        std::fs::write(&self.path, text)
    }
}

/// What "Custom app icon" accepts: the filter of Obsidian's dialog,
/// `PNG/ICO/ICNS` (probed 2026-11-04).
pub const ICON_EXTENSIONS: &[&str] = &["png", "ico", "icns"];

/// The folder `scoria.json` lives under: `$SCORIA_CONFIG_DIR` when set,
/// otherwise the desktop's per-user configuration folder. Everything
/// Scoria keeps outside a vault goes under it.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SCORIA_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData/Roaming"))
            })
            .map(|p| p.join("scoria"))
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support/scoria"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".config")))
            .map(|p| p.join("scoria"))
    }
}

/// `root` as an absolute path in the platform's own spelling, so the same
/// folder opened from two working directories, or typed with either
/// separator on Windows, is one entry. A relative path that cannot be
/// resolved stays as given.
fn absolute(root: &Path) -> PathBuf {
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(root))
            .unwrap_or_else(|_| root.to_path_buf())
    };
    spelled(&root)
}

/// `path` rebuilt from its components: on Windows `/` becomes `\`, and
/// everywhere a doubled or trailing separator and a `.` go. `Z:\a/b`,
/// which is what a working directory joined to `a/b` gives, is `Z:\a\b`.
fn spelled(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Whether two entries name one folder: by path, whichever separators it
/// is written with, and case-insensitively on Windows where the file
/// system is.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let (a, b) = (spelled(a), spelled(b));
    if cfg!(target_os = "windows") {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// A sixteen-hex-digit id like Obsidian's, from the path and the time so
/// two machines opening the same folder do not collide on the id. `free`
/// says whether an id is unused; the time is stepped until one is.
fn fresh_id(root: &Path, now_ms: i64, free: impl Fn(&str) -> bool) -> String {
    let mut salt = now_ms;
    loop {
        let mut h = DefaultHasher::new();
        root.hash(&mut h);
        salt.hash(&mut h);
        let id = format!("{:016x}", h.finish());
        if free(&id) {
            return id;
        }
        salt += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_an_empty_list_and_saving_makes_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config/scoria/scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert!(reg.vaults().is_empty());
        let id = reg.record_open(&dir.path().join("Notes"), 1000);
        assert_eq!(id.len(), 16);
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"open\":true"), "{text}");
        assert!(text.contains("\"ts\":1000"), "{text}");
    }

    #[test]
    fn opening_again_keeps_the_id_and_the_place_and_clears_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        let a = reg.record_open(&dir.path().join("A"), 1);
        let b = reg.record_open(&dir.path().join("B"), 2);
        assert_ne!(a, b);
        let again = reg.record_open(&dir.path().join("A"), 3);
        assert_eq!(again, a);
        // Reopening A does not move it: the list keeps the document's order,
        // the order the vaults were first opened in.
        let listed = reg.vaults();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].0, a);
        assert!(listed[0].1.open);
        assert_eq!(listed[1].0, b);
        assert!(!listed[1].1.open);
        assert!(reg.forget(&b));
        assert_eq!(reg.vaults().len(), 1);
    }

    /// The fixture's vault folders are absolute on the platform the test
    /// runs on: a rootless path is relative on Windows and would be
    /// resolved against the current drive.
    const V: &str = if cfg!(windows) { "C:/v" } else { "/v" };

    #[test]
    fn obsidians_document_round_trips_with_its_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        std::fs::write(
            &path,
            format!(
                r#"{{"vaults":{{"d9bdd8d517a88dd3":{{"path":"{V}/one","ts":1792091578741,"open":true,"color":"red"}},"0260ef8a33e2e677":{{"path":"{V}/two","ts":1792369318734}}}},"updateChannel":"insider"}}"#
            ),
        )
        .unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        let (one, two) = (format!("{V}/one"), format!("{V}/two"));
        // Key order, not recency: `two` is the newer `ts` and still second.
        assert_eq!(reg.vaults()[0].1.path, Path::new(&one));
        assert_eq!(reg.vaults()[1].1.path, Path::new(&two));
        assert_eq!(reg.find(Path::new(&one)).unwrap().0, "d9bdd8d517a88dd3");
        reg.record_open(Path::new(&two), 1792400000000);
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""color":"red""#), "{text}");
        assert!(text.contains(r#""updateChannel":"insider""#), "{text}");
        assert!(
            text.contains(&format!(
                r#""0260ef8a33e2e677":{{"path":"{two}","ts":1792400000000,"open":true}}"#
            )),
            "{text}"
        );
        assert!(
            !text.contains(&format!(r#""{one}","ts":1792091578741,"open""#)),
            "one lost open: {text}"
        );
    }

    /// A relative `docs/scoria` joined to a Windows working directory is
    /// `Z:\repo\docs/scoria`, which used to be a second entry beside
    /// `Z:\repo\docs\scoria`.
    #[cfg(windows)]
    #[test]
    fn either_separator_names_one_vault_and_old_duplicates_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        let a = reg.record_open(Path::new(r"C:\v\docs/scoria"), 1);
        assert_eq!(reg.vaults()[0].1.path, Path::new(r"C:\v\docs\scoria"));
        assert_eq!(reg.record_open(Path::new(r"c:/v/docs\scoria\"), 2), a);
        assert_eq!(reg.vaults().len(), 1);

        // A list that already has the folder twice keeps the first entry.
        std::fs::write(
            &path,
            r#"{"vaults":{"1111111111111111":{"path":"C:\\v\\docs/scoria","ts":1},"2222222222222222":{"path":"C:\\other","ts":2},"3333333333333333":{"path":"C:\\v\\docs\\scoria","ts":3}}}"#,
        )
        .unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert_eq!(
            reg.record_open(Path::new(r"C:\v\docs\scoria"), 4),
            "1111111111111111"
        );
        let ids: Vec<&str> = reg.vaults().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["1111111111111111", "2222222222222222"]);
    }

    /// What the components leave out on every platform -- a doubled or
    /// trailing separator, a `.` -- is no second vault either, and the
    /// entry opened keeps the path it was written with.
    #[test]
    fn a_path_spelled_another_way_is_one_vault_and_old_duplicates_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        let a = reg.record_open(&dir.path().join("docs").join("scoria"), 1);
        let spelled = format!("{}/./docs//scoria/", dir.path().display());
        assert_eq!(reg.record_open(Path::new(&spelled), 2), a);
        assert_eq!(reg.vaults().len(), 1);

        std::fs::write(
            &path,
            format!(
                r#"{{"vaults":{{"1111111111111111":{{"path":"{V}/docs//scoria/","ts":1}},"2222222222222222":{{"path":"{V}/other","ts":2}},"3333333333333333":{{"path":"{V}/./docs/scoria","ts":3}}}}}}"#
            ),
        )
        .unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        let docs = format!("{V}/docs/scoria");
        assert_eq!(reg.record_open(Path::new(&docs), 4), "1111111111111111");
        let listed = reg.vaults();
        let ids: Vec<&str> = listed.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec!["1111111111111111", "2222222222222222"]);
        let kept = format!("{V}/docs//scoria/");
        assert_eq!(listed[0].1.path.to_str(), Some(kept.as_str()));
        assert!(listed[0].1.open);
    }

    #[test]
    fn a_new_vault_goes_last_and_an_old_one_stays_where_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        let a = reg.record_open(&dir.path().join("A"), 10);
        let b = reg.record_open(&dir.path().join("B"), 20);
        reg.record_open(&dir.path().join("A"), 30);
        let c = reg.record_open(&dir.path().join("C"), 40);
        let ids: Vec<&str> = reg.vaults().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec![a.as_str(), b.as_str(), c.as_str()]);
    }

    #[test]
    fn a_file_that_is_not_the_document_is_an_error_not_a_blank_slate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        std::fs::write(&path, "not json").unwrap();
        assert!(VaultRegistry::load(&path).is_err());
    }

    #[test]
    fn the_custom_icon_is_a_file_name_beside_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, r#"{"vaults":{},"keep":1}"#).unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert_eq!(reg.icon(), None);
        assert_eq!(reg.icon_path(), None);
        reg.set_icon(Some("icon.png"));
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"icon\":\"icon.png\""), "{text}");
        assert!(text.contains("\"keep\":1"), "{text}");
        let mut again = VaultRegistry::load(&path).unwrap();
        assert_eq!(again.icon_path(), Some(dir.path().join("icon.png")));
        again.set_icon(None);
        again.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("icon"), "{text}");
    }

    #[test]
    fn choosing_an_icon_copies_it_beside_the_list_and_restoring_deletes_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("scoria");
        let path = home.join(FILE_NAME);
        let png = dir.path().join("Mine.PNG");
        std::fs::write(&png, b"png bytes").unwrap();
        let ico = dir.path().join("other.ico");
        std::fs::write(&ico, b"ico bytes").unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert_eq!(reg.install_icon(&png).unwrap(), "icon.png");
        assert_eq!(std::fs::read(home.join("icon.png")).unwrap(), b"png bytes");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"icon\":\"icon.png\""), "{text}");
        // Another kind replaces the copy rather than leaving both.
        assert_eq!(reg.install_icon(&ico).unwrap(), "icon.ico");
        assert!(!home.join("icon.png").exists());
        assert!(home.join("icon.ico").exists());
        // Anything else is refused and changes nothing.
        let txt = dir.path().join("icon.txt");
        std::fs::write(&txt, b"no").unwrap();
        assert!(reg.install_icon(&txt).is_err());
        assert_eq!(reg.icon(), Some("icon.ico"));
        reg.clear_icon().unwrap();
        assert!(!home.join("icon.ico").exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("icon"), "{text}");
        // Restoring with nothing chosen is harmless.
        reg.clear_icon().unwrap();
    }

    #[test]
    fn spellcheck_languages_live_beside_the_vaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert_eq!(reg.spellcheck_languages(), None);
        reg.set_spellcheck_languages(Some(vec!["en-US".into(), "de".into()]));
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"spellcheck-languages\":[\"en-US\",\"de\"]"),
            "{text}"
        );
        let mut again = VaultRegistry::load(&path).unwrap();
        assert_eq!(again.spellcheck_languages().unwrap(), ["en-US", "de"]);
        again.set_spellcheck_languages(None);
        again.save().unwrap();
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("spellcheck"));
    }

    /// Obsidian's own key and shape; a value that is not that opens nothing.
    #[test]
    fn schemes_always_opened_live_beside_the_vaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        std::fs::write(&path, r#"{"vaults":{},"later":1}"#).unwrap();
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert!(!reg.opens_scheme("mailto"));
        reg.open_scheme_always("foo");
        reg.open_scheme_always("mailto");
        reg.save().unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"vaults":{},"later":1,"openSchemes":{"foo":true,"mailto":true}}"#
        );
        let again = VaultRegistry::load(&path).unwrap();
        assert!(again.opens_scheme("mailto") && !again.opens_scheme("tel"));

        for odd in [r#"["foo"]"#, r#""foo""#, r#"{"foo":false}"#, r#"{"foo":1}"#] {
            std::fs::write(&path, format!(r#"{{"openSchemes":{odd}}}"#)).unwrap();
            let mut reg = VaultRegistry::load(&path).unwrap();
            assert!(!reg.opens_scheme("foo"), "{odd}");
            reg.open_scheme_always("foo");
            assert!(reg.opens_scheme("foo"), "{odd}");
        }
    }

    #[test]
    fn the_frame_style_lives_beside_the_vaults_and_an_absent_key_stays_absent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scoria.json");
        let mut reg = VaultRegistry::load(&path).unwrap();
        assert_eq!(reg.frame(), None);
        reg.record_open(&dir.path().join("A"), 1);
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("frame"), "{text}");

        reg.set_frame(Some("native"));
        reg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"frame\":\"native\""), "{text}");
        let again = VaultRegistry::load(&path).unwrap();
        assert_eq!(again.frame(), Some("native"));
        assert_eq!(again.vaults().len(), 1);

        let mut again = again;
        again.set_frame(None);
        again.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("frame"), "{text}");
    }
}
