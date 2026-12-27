//! Experimental capability-limited component host. No WASI, direct guest
//! filesystem access, network, subprocesses or native artifact loading.
use scoria_cache::CachedMetadata;
use scoria_text::FileText;
use scoria_vault::restricted::Leave;
use scoria_vault::{Vault, VaultFile};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use wasmtime::component::{Component, ComponentType, HasSelf, Instance, Linker, Lower, TypedFunc};
use wasmtime::{Config, Engine, ResourceLimiter, Store};

wasmtime::component::bindgen!({
    world: "plugin",
    path: "wit",
    additional_derives: [PartialEq],
});

/// The `plugin-settings` world, bound for the one thing it adds: the
/// `settings` export. Everything it shares with `plugin` is the bindings
/// above. The host never asks a component for this world whole; it looks the
/// export up, so a component without it loads and has no settings tab.
mod tab {
    wasmtime::component::bindgen!({
        world: "plugin-settings",
        path: "wit",
        additional_derives: [PartialEq],
        with: {
            "scoria:plugin/types": super::scoria::plugin::types,
            "scoria:plugin/vault": super::scoria::plugin::vault,
            "scoria:plugin/metadata": super::scoria::plugin::metadata,
            "scoria:plugin/data": super::scoria::plugin::data,
            "scoria:plugin/workspace": super::scoria::plugin::workspace,
        },
    });
    pub use exports::scoria::plugin::settings::{Guest, GuestIndices};
}

/// A settings tab as a plugin describes it: the world's `settings`
/// interface, in the shapes the app draws from.
pub mod settings {
    pub use super::tab::exports::scoria::plugin::settings::{
        ButtonComponent, Control, DropdownComponent, DropdownOption, Setting, SliderComponent,
        TextComponent, Value,
    };
}
use settings::{Control, Setting, Value};

/// The `plugin-menus` world, bound for its `menus` export alone, which is
/// looked up in the component as `settings` is.
mod menu_world {
    wasmtime::component::bindgen!({
        world: "plugin-menus",
        path: "wit",
        additional_derives: [PartialEq],
        with: {
            "scoria:plugin/types": super::scoria::plugin::types,
            "scoria:plugin/vault": super::scoria::plugin::vault,
            "scoria:plugin/metadata": super::scoria::plugin::metadata,
            "scoria:plugin/data": super::scoria::plugin::data,
            "scoria:plugin/workspace": super::scoria::plugin::workspace,
        },
    });
    pub use exports::scoria::plugin::menus::{Guest, GuestIndices};
}

/// Rows a plugin adds to a context menu: the world's `menus` interface.
pub mod menus {
    pub use super::menu_world::exports::scoria::plugin::menus::{
        EditorTarget, FileTarget, MenuItem, Target,
    };
}
use menus::{MenuItem, Target};

/// The `plugin-suggest` world: the `suggest` import every component is
/// offered, and the `suggest-handler` export looked up as `settings` is.
mod suggest_world {
    wasmtime::component::bindgen!({
        world: "plugin-suggest",
        path: "wit",
        additional_derives: [PartialEq],
        with: {
            "scoria:plugin/types": super::scoria::plugin::types,
            "scoria:plugin/vault": super::scoria::plugin::vault,
            "scoria:plugin/metadata": super::scoria::plugin::metadata,
            "scoria:plugin/data": super::scoria::plugin::data,
            "scoria:plugin/workspace": super::scoria::plugin::workspace,
        },
    });
    pub use exports::scoria::plugin::suggest_handler::{Guest, GuestIndices};
}

/// A suggest modal as a plugin describes it: the world's `suggest`
/// interface.
pub mod suggest {
    pub use super::suggest_world::scoria::plugin::suggest::{SuggestModal, Suggestion};
}
use suggest::SuggestModal;

/// The export a plugin with a settings tab has: the world's `settings`
/// interface. It is looked up in the component rather than required of it.
const SETTINGS_INTERFACE: &str = "scoria:plugin/settings@0.1.0";
/// The export of a plugin that adds menu rows, and of one that opens
/// suggest modals, looked up the same way.
const MENUS_INTERFACE: &str = "scoria:plugin/menus@0.1.0";
const SUGGEST_HANDLER_INTERFACE: &str = "scoria:plugin/suggest-handler@0.1.0";

const EPOCH_TICK: Duration = Duration::from_millis(5);
// Relative epochs, not exact wall-clock deadlines: scheduling can add jitter.
const CHECK_EPOCHS: u64 = 2;
const RUN_EPOCHS: u64 = 20;
/// How many entries of the enabled list are looked at.
const MAX_ENABLED: usize = 32;
const MAX_MANIFEST: usize = 64 * 1024;
const MAX_COMPONENT: usize = 8 * 1024 * 1024;
const MAX_NOTE: usize = 2 * 1024 * 1024;
/// The changes one call may ask for, in bytes: each one's new text and, for
/// a file, the text it replaces, which are what the host holds until the call
/// returns. Past it the call changes nothing at all. 32 MiB of notes can be
/// rewritten by one call, more than fits a command's time.
const MAX_STAGED: usize = 64 * 1024 * 1024;
/// A plugin's linear memories and tables together, in however many modules
/// ([`Limits`]), and the most one crossing from it to the host --
/// what an export returns, or the arguments of one host call -- may copy
/// into the host's: a list can name one string many times, so without a
/// bound of its own a crossing outgrows the memory it came from. wasmtime
/// counts it as it copies, before any of the limits below can be checked,
/// and traps past it; its own default is 128 MiB. The largest answer these
/// limits allow a suggest modal, 20 MiB, fits.
const MAX_MEMORY: usize = 32 * 1024 * 1024;
/// The entries of one table, and how many memories, tables and module
/// instances a plugin may have.
const MAX_TABLE: usize = 10_000;
const MAX_PARTS: usize = 16;
/// A notice, and the message of an error a plugin answers with.
const MAX_MESSAGE: usize = 4096;
/// A plugin's fence languages, and the code-block results kept per runtime:
/// how many, and the bytes they and the blocks they answer come to. The
/// largest block with the largest answer is 4 MiB, so any one fits.
const MAX_LANGUAGES: usize = 16;
const MAX_PROCESSED: usize = 512;
const MAX_PROCESSED_BYTES: usize = 32 * 1024 * 1024;
/// A settings tab's rows, a dropdown's options, and the bytes of a row's
/// name, its description and a text control's value.
const MAX_SETTINGS: usize = 256;
const MAX_OPTIONS: usize = 256;
const MAX_SETTING_NAME: usize = 256;
const MAX_SETTING_DESC: usize = 4096;
const MAX_SETTING_TEXT: usize = 64 * 1024;
/// The most steps a slider's limits may make.
const MAX_SLIDER_STEPS: f64 = 10_000.0;
/// The events one call of a plugin's handler is given, and how many may wait
/// for it: past that, new ones are dropped and the next delivery says so.
const MAX_BATCH: usize = 1024;
const MAX_PENDING: usize = 65_536;
/// How long the host remembers what a handler wrote to a file, to tell that
/// write's own `modify` from somebody else's.
const OWN_WRITE: Duration = Duration::from_secs(60);
/// A handler that traps or runs out of time this many deliveries in a row
/// hears no more events until the plugin is loaded again. One that answers
/// this many in a row with an error of its own is still called, and its
/// errors are shown no more.
const MAX_STRIKES: u8 = 3;
/// A menu's rows are asked as it opens, on the window's thread: a check's
/// budget, since the menu waits for every plugin's answer.
const MENU_EPOCHS: u64 = CHECK_EPOCHS;
/// The rows one plugin adds to one menu, and the bytes of a row's title,
/// its icon's name and its section's.
const MAX_MENU_ITEMS: usize = 16;
const MAX_MENU_TITLE: usize = 128;
const MAX_MENU_NAME: usize = 64;
/// A suggest modal's items, and the bytes of an item's id and text and of
/// the modal's placeholder and empty-state text.
const MAX_SUGGESTIONS: usize = 10_000;
const MAX_SUGGESTION: usize = 1024;
const MAX_SUGGEST_LABEL: usize = 256;
/// The actions a manifest may list under `protocolHandlers`, and what one
/// link may carry to a handler: how many parameters, the bytes of one's key,
/// and the bytes of all the keys and values together. A link is written by
/// whoever made the page or the program it came from, so one past these is
/// refused whole, never cut to fit: half a message is another message.
const MAX_ACTIONS: usize = 16;
const MAX_PARAMS: usize = 64;
const MAX_PARAM_KEY: usize = 256;
const MAX_PARAMS_BYTES: usize = 64 * 1024;

/// The fence languages Obsidian renders itself, which a plugin cannot claim:
/// `mermaid` diagrams, the Search plugin's `query` and the Bases plugin's
/// `base`. Obsidian refuses a second processor for a language with an error.
pub const RESERVED_LANGUAGES: &[&str] = &["mermaid", "query", "base"];

/// The `obsidian://` actions that are Obsidian's own, which a plugin cannot
/// list under `protocolHandlers`: the six Scoria acts on (`open`, `new`,
/// `search`, `daily`, `unique`, `choose-vault`), the one more Obsidian's
/// help documents under "Obsidian URI" (`hook-get-address`), and the
/// three its community site links to (`show-plugin`, `show-theme`,
/// `plugin-browser`). Obsidian 1.15.1 refuses a plugin `open` with "Action
/// "open" is already registered as a handler." (probed 2026-12-25); the
/// others were not tried.
pub const RESERVED_ACTIONS: &[&str] = &[
    "open",
    "new",
    "search",
    "daily",
    "unique",
    "choose-vault",
    "hook-get-address",
    "show-plugin",
    "show-theme",
    "plugin-browser",
];

/// What a plugin's manifest asks for, under its `scoria` key. Every
/// capability is off unless the manifest says `true`, and a key the host
/// does not know fails the load rather than being ignored.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Permissions {
    pub api_version: u32,
    /// `vault.read` of the active note, as its editor holds it.
    #[serde(default)]
    pub read_active_note: bool,
    /// `vault.modify` of the active note, as an edit in its editor.
    #[serde(default)]
    pub write_active_note: bool,
    /// `vault.read` of any file in the vault.
    #[serde(default)]
    pub read_vault: bool,
    /// `vault.modify` of any file in the vault.
    #[serde(default)]
    pub write_vault: bool,
    /// `data.load` and `data.save` of the plugin's own `data.json`.
    #[serde(default)]
    pub plugin_data: bool,
    /// The events the plugin's handlers are called for, by Obsidian's names
    /// ([`EVENT_NAMES`] and [`WORKSPACE_EVENT_NAMES`]). They need
    /// `readVault`, or `readActiveNote` to hear of the active note alone.
    #[serde(default)]
    pub events: Vec<String>,
    /// The `obsidian://` actions the plugin answers, Obsidian's
    /// `registerObsidianProtocolHandler`: lower-case ASCII letters, digits,
    /// `-` and `_`, none of them one of [`RESERVED_ACTIONS`]. They need no
    /// other grant: a link tells a plugin nothing about the vault.
    #[serde(default)]
    pub protocol_handlers: Vec<String>,
}
impl Permissions {
    /// What the capabilities let a plugin do, in words, for the toggle that
    /// enables it: the wider grant of a pair names it alone.
    pub fn grants(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.read_vault {
            out.push("read the vault");
        } else if self.read_active_note {
            out.push("read the active note");
        }
        if self.write_vault {
            out.push("edit the vault");
        } else if self.write_active_note {
            out.push("edit the active note");
        }
        if self.plugin_data {
            out.push("keep its settings");
        }
        if self.lists(EVENT_NAMES) {
            out.push(if self.read_vault {
                "run when files change"
            } else {
                "run when the active note changes"
            });
        }
        if self.lists(WORKSPACE_EVENT_NAMES) {
            out.push("run when you switch tabs or files");
        }
        if !self.protocol_handlers.is_empty() {
            out.push("be started by links from web pages and other programs, after asking you");
        }
        out
    }
    /// Whether they are ones the host can give, or why not.
    fn check(&self) -> Result<(), String> {
        let events = &self.events;
        for (ix, name) in events.iter().enumerate() {
            let known = EVENT_NAMES.contains(&name.as_str())
                || WORKSPACE_EVENT_NAMES.contains(&name.as_str());
            if !known || events[..ix].contains(name) {
                return Err(format!("unknown or repeated event {name:?}"));
            }
        }
        if !events.is_empty() && !(self.read_vault || self.read_active_note) {
            return Err("events need readVault or readActiveNote".into());
        }
        let actions = &self.protocol_handlers;
        if actions.len() > MAX_ACTIONS {
            return Err(format!(
                "more than {MAX_ACTIONS} actions under protocolHandlers"
            ));
        }
        for (ix, action) in actions.iter().enumerate() {
            if !valid_action(action) {
                return Err(format!(
                    "protocolHandlers: {} is not an action (lower-case letters, digits, - and _, 64 at most)",
                    quoted(action)
                ));
            }
            if actions[..ix].contains(action) {
                return Err(format!("protocolHandlers: {action} is listed twice"));
            }
            if RESERVED_ACTIONS.contains(&action.as_str()) {
                return Err(format!(
                    "protocolHandlers: obsidian://{action} is Obsidian's own"
                ));
            }
        }
        Ok(())
    }
    /// Whether the manifest lists an event among `names`.
    fn lists(&self, names: &[&str]) -> bool {
        (self.events.iter()).any(|event| names.contains(&event.as_str()))
    }
}
#[derive(Deserialize)]
struct ManifestFile {
    id: String,
    name: String,
    scoria: Permissions,
}

/// A plugin's manifest as the host goes by it. What a person is told of a
/// plugin -- what it may do, whether it starts at all -- has to come from
/// here and not from another reading of the file: any file one of the two
/// readings takes and the other does not is a plugin that runs with nobody
/// told what it may do.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub permissions: Permissions,
    /// What the host has no use for, for a person to read: each empty where
    /// the manifest has none or something that is no text.
    pub version: String,
    pub author: String,
    pub description: String,
}

impl Manifest {
    /// The manifest of the plugin `id` from the bytes of its file, or why
    /// that plugin does not load.
    fn parse(id: &str, bytes: &[u8]) -> Result<Manifest, String> {
        let read: ManifestFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if read.id != id
            || read.scoria.api_version != 1
            || read.name.is_empty()
            || read.name.len() > 128
        {
            return Err("invalid manifest id, name, or unsupported Scoria API version".into());
        }
        read.scoria.check()?;
        let all: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
        let text = |key: &str| all[key].as_str().unwrap_or_default().to_string();
        Ok(Manifest {
            id: read.id,
            name: read.name,
            permissions: read.scoria,
            version: text("version"),
            author: text("author"),
            description: text("description"),
        })
    }

    fn read(vault: &Vault, folders: &Folders, id: &str) -> Result<(Manifest, Vec<u8>), String> {
        if !valid_id(id) {
            return Err("invalid plugin id".into());
        }
        folders.has(id)?;
        let bytes = plugin_file(vault, id, "manifest.json", MAX_MANIFEST)?;
        Ok((Manifest::parse(id, &bytes)?, bytes))
    }
}

/// The names in the vault's `plugins` folder, listed once for all the
/// plugins that are looked for: there can be thousands.
struct Folders(std::collections::HashSet<String>);

impl Folders {
    fn of(vault: &Vault) -> Folders {
        #[cfg(test)]
        tests::LISTED.set(tests::LISTED.get() + 1);
        let folder = vault.root().join(vault.config_dir()).join("plugins");
        let names = std::fs::read_dir(folder).into_iter().flatten().flatten();
        Folders(
            names
                .filter_map(|e| e.file_name().into_string().ok())
                .collect(),
        )
    }

    /// Refuses the plugin `id` unless a folder has exactly that name. A
    /// file system that ignores case opens others by it all the same: one
    /// plugin would have two names, the list's and the folder's, and what is
    /// said of the one would not be said of the other.
    fn has(&self, id: &str) -> Result<(), String> {
        if self.0.contains(id) {
            return Ok(());
        }
        let other = (self.0.iter()).find(|name| name.to_lowercase() == id.to_lowercase());
        Err(match other {
            Some(name) => format!("its folder is named {name}, which is not its id to the letter"),
            None => "no folder has its id for a name".into(),
        })
    }
}

/// A file of the plugin `id`, never through a link and never more than
/// `limit` of it.
fn plugin_file(vault: &Vault, id: &str, file: &str, limit: usize) -> Result<Vec<u8>, String> {
    let path = vault
        .write_path(&format!("{}/plugins/{id}/{file}", vault.config_dir()))
        .map_err(|e| e.to_string())?;
    bounded_file(&path, limit)
}

/// The plugins in the vault that are Scoria's, by the folder each is in:
/// the manifest the host would load it by, or why it would not load. A
/// folder with a manifest that asks nothing of Scoria is Obsidian's
/// business and is left out, unless Scoria's list has it `enabled`: then
/// it is there with the reason it does not start.
pub fn installed(vault: &Vault, enabled: &[String]) -> BTreeMap<String, Result<Manifest, String>> {
    let folders = Folders::of(vault);
    let read = |id: &str| Manifest::read(vault, &folders, id).map(|(manifest, _)| manifest);
    let mut found = BTreeMap::new();
    for id in &folders.0 {
        let scorias = || {
            let folder = vault.root().join(vault.config_dir()).join("plugins");
            (bounded_file(&folder.join(id).join("manifest.json"), MAX_MANIFEST).ok())
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|all| all.get("scoria").is_some())
        };
        let read = read(id);
        if read.is_ok() || scorias() {
            found.insert(id.clone(), read);
        }
    }
    for id in enabled {
        if valid_id(id) && !found.contains_key(id) && !is_gone(vault, id) {
            found.insert(id.clone(), read(id));
        }
    }
    found
}

/// What the enabled list comes to, read from the vault and not started: the
/// one reading that a person is asked about and that [`Runtime::load`] then
/// starts, bytes and all, so that a file changed in between changes nothing.
#[derive(Default)]
pub struct Enabled {
    entries: Vec<(String, Entry)>,
    /// Entries past the [`MAX_ENABLED`] that are looked at.
    over: usize,
}

enum Entry {
    /// A manifest and a component, and the digest of both.
    Plugin(Box<Manifest>, Vec<u8>, [u8; 32]),
    /// A plugin that is there and cannot be read.
    Unreadable(String),
    /// An id with no plugin: see [`is_gone`].
    Missing,
    /// Not an id: nothing the host could look for.
    Nothing,
}

impl Enabled {
    pub fn read(vault: &Vault, enabled: &[String]) -> Enabled {
        let folders = Folders::of(vault);
        let mut entries: Vec<(String, Entry)> = Vec::new();
        for id in enabled.iter().take(MAX_ENABLED) {
            if entries.iter().any(|(known, _)| known == id) {
                continue;
            }
            let entry = if !valid_id(id) {
                Entry::Nothing
            } else if is_gone(vault, id) {
                Entry::Missing
            } else {
                Self::read_one(vault, &folders, id).unwrap_or_else(Entry::Unreadable)
            };
            entries.push((id.clone(), entry));
        }
        Enabled {
            entries,
            over: enabled.len().saturating_sub(MAX_ENABLED),
        }
    }

    fn read_one(vault: &Vault, folders: &Folders, id: &str) -> Result<Entry, String> {
        use sha2::Digest;
        let (manifest, bytes) = Manifest::read(vault, folders, id)?;
        let component = plugin_file(vault, id, "scoria.wasm", MAX_COMPONENT)?;
        let mut sha = sha2::Sha256::new();
        sha.update((bytes.len() as u64).to_le_bytes());
        sha.update(&bytes);
        sha.update(&component);
        let digest = sha.finalize().into();
        Ok(Entry::Plugin(Box::new(manifest), component, digest))
    }

    /// The plugins on the list, in its order: the manifest each loads by,
    /// or why it cannot be read and does not start.
    pub fn plugins(&self) -> impl Iterator<Item = (&str, Result<&Manifest, &str>)> {
        self.entries.iter().filter_map(|(id, entry)| match entry {
            Entry::Plugin(manifest, ..) => Some((id.as_str(), Ok(&**manifest))),
            Entry::Unreadable(why) => Some((id.as_str(), Err(why.as_str()))),
            Entry::Missing | Entry::Nothing => None,
        })
    }

    /// How many entries of the list are no plugin in this vault, those past
    /// the most the host looks at included: nothing of them starts.
    pub fn others(&self) -> usize {
        let not = |(_, entry): &&(String, Entry)| matches!(entry, Entry::Missing | Entry::Nothing);
        self.entries.iter().filter(not).count() + self.over
    }

    /// Whether `other` would start the same: the same plugins in the same
    /// order, each the same bytes.
    pub fn same(&self, other: &Enabled) -> bool {
        self.over == other.over
            && self.entries.len() == other.entries.len()
            && (self.entries.iter().zip(&other.entries)).all(|((a, x), (b, y))| {
                a == b
                    && match (x, y) {
                        (Entry::Plugin(.., x), Entry::Plugin(.., y)) => x == y,
                        (Entry::Unreadable(x), Entry::Unreadable(y)) => x == y,
                        (Entry::Missing, Entry::Missing) | (Entry::Nothing, Entry::Nothing) => true,
                        _ => false,
                    }
            })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// An `obsidian://` action a manifest may list: what a link's action is once
/// it is read, which is in lower case, and nothing a URI would need escaped.
fn valid_action(action: &str) -> bool {
    !action.is_empty()
        && action.len() <= 64
        && (action.as_bytes()[0].is_ascii_lowercase() || action.as_bytes()[0].is_ascii_digit())
        && action
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

/// A link's parameters as a handler may be given them, or why not.
fn checked_params(params: &[(String, String)]) -> Result<(), String> {
    if params.len() > MAX_PARAMS {
        return Err(format!("the link has more than {MAX_PARAMS} parameters"));
    }
    let mut bytes = 0;
    for (key, value) in params {
        if key.is_empty() || key.len() > MAX_PARAM_KEY {
            return Err(format!(
                "a parameter of the link has a name that is empty or longer than {MAX_PARAM_KEY} bytes"
            ));
        }
        if key.contains('\0') || value.contains('\0') {
            return Err("the link has a NUL character in it".into());
        }
        bytes += key.len() + value.len();
    }
    if bytes > MAX_PARAMS_BYTES {
        return Err(format!(
            "the link's parameters come to more than {} KiB",
            MAX_PARAMS_BYTES / 1024
        ));
    }
    Ok(())
}

fn bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err("plugin file is not regular or exceeds its size limit".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("plugin file exceeds its size limit".into());
    }
    Ok(bytes)
}

/// The vault as the host reaches it while a command runs: the app's open
/// vault, or a test's. Paths are vault-relative with `/`. Only the files the
/// vault lists are reachable -- its configuration folder and every other
/// dot-folder are not among them -- and every write goes to the path
/// [`Access::write_path`] gives, which refuses anything outside the vault.
pub trait Access: Send + Sync {
    /// Whether `path` is a file the vault lists.
    fn is_file(&self, path: &str) -> bool;
    /// Where to read `path` from.
    fn read_path(&self, path: &str) -> PathBuf;
    /// Where a write to `path` may go: [`Vault::write_path`].
    fn write_path(&self, path: &str) -> Result<PathBuf, String>;
    /// Every file the vault lists, sorted by path.
    fn files(&self) -> Vec<VaultFile>;
    /// The metadata cache's record of the note at `path`.
    fn metadata(&self, path: &str) -> Option<CachedMetadata>;
    /// The file `linktext` resolves to from the note at `source`.
    fn resolve(&self, linktext: &str, source: &str) -> Option<String>;
}

/// A vault on its own, with no app around it: what the tests and a headless
/// caller hand the host.
impl Access for Vault {
    fn is_file(&self, path: &str) -> bool {
        self.files()
            .binary_search_by(|f| f.path.as_str().cmp(path))
            .is_ok()
    }
    fn read_path(&self, path: &str) -> PathBuf {
        self.absolute(path)
    }
    fn write_path(&self, path: &str) -> Result<PathBuf, String> {
        Vault::write_path(self, path).map_err(|e| e.to_string())
    }
    fn files(&self) -> Vec<VaultFile> {
        Vault::files(self).to_vec()
    }
    /// Indexed from the file as it is now: a vault alone keeps no cache.
    fn metadata(&self, path: &str) -> Option<CachedMetadata> {
        let file = Vault::files(self)
            .iter()
            .find(|f| f.path == path && f.kind == scoria_formats::FileKind::Markdown)?;
        let text = std::fs::read_to_string(self.absolute(&file.path)).ok()?;
        Some(scoria_cache::index_markdown(&text))
    }
    fn resolve(&self, linktext: &str, source: &str) -> Option<String> {
        self.link_resolver()
            .resolve(linktext, source)
            .map(str::to_string)
    }
}

/// A note an editor holds while a command runs. A plugin reads it as the
/// editor has it, unsaved edits included, and a change to it comes back as
/// an edit for that editor to make rather than a write, so the buffer and
/// the file never part ways.
#[derive(Clone, Debug)]
pub struct OpenNote {
    pub path: String,
    /// The text with `\n` endings and no byte order mark, as the editor holds it.
    pub text: String,
    /// Whether the editor is in an editing mode. A note open in reading view
    /// is read like any other and cannot be changed.
    pub editable: bool,
}

/// Everything one command runs against.
#[derive(Clone, Default)]
pub struct RunContext {
    /// The active note's path: what `check` and `run` are told.
    pub active: Option<String>,
    /// The notes open in an editor, the active one first. A path listed
    /// twice is taken from its first entry.
    pub open: Vec<OpenNote>,
    /// The vault, for a plugin granted `readVault` or `writeVault`.
    pub access: Option<Arc<dyn Access>>,
}

/// The events a manifest may list under `scoria.events`: Obsidian's names for
/// `vault.on` (`create`, `modify`, `delete`, `rename`) and `metadataCache.on`
/// (`changed`, `deleted`, `resolve`, `resolved`).
pub const EVENT_NAMES: &[&str] = &[
    "create", "modify", "delete", "rename", "changed", "deleted", "resolve", "resolved",
];

/// The export a plugin that lists events must have: the world's `events`
/// interface and its `handle` function. It is looked up by name rather than
/// bound with the rest of the world, so a component without it still loads.
const EVENTS_INTERFACE: &str = "scoria:plugin/events@0.1.0";
const EVENTS_HANDLER: &str = "handle";

/// A file that moved: the world's `renamed`.
#[derive(ComponentType, Lower, Clone, Debug, PartialEq, Eq, Hash)]
#[component(record)]
pub struct Renamed {
    pub path: String,
    #[component(name = "old-path")]
    pub old_path: String,
}

/// Something that happened in the vault or its metadata cache: the world's
/// `event`, its cases in the world's order. Paths are vault-relative.
#[derive(ComponentType, Lower, Clone, Debug, PartialEq, Eq, Hash)]
#[component(variant)]
pub enum Event {
    #[component(name = "create")]
    Create(String),
    #[component(name = "modify")]
    Modify(String),
    #[component(name = "delete")]
    Delete(String),
    #[component(name = "rename")]
    Rename(Renamed),
    #[component(name = "changed")]
    Changed(String),
    #[component(name = "deleted")]
    Deleted(String),
    #[component(name = "resolve")]
    Resolve(String),
    #[component(name = "resolved")]
    Resolved,
    /// Not one a manifest lists: the host's word to a handler that events
    /// it was owed were lost, and that it should look at the vault again.
    #[component(name = "rescan")]
    Rescan,
}

impl Event {
    /// The name a manifest subscribes to it by.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Create(_) => "create",
            Event::Modify(_) => "modify",
            Event::Delete(_) => "delete",
            Event::Rename(_) => "rename",
            Event::Changed(_) => "changed",
            Event::Deleted(_) => "deleted",
            Event::Resolve(_) => "resolve",
            Event::Resolved => "resolved",
            Event::Rescan => "rescan",
        }
    }
    /// The file it is about, a renamed one under its new path; `resolved`
    /// is about the whole vault.
    pub fn path(&self) -> Option<&str> {
        match self {
            Event::Create(p)
            | Event::Modify(p)
            | Event::Delete(p)
            | Event::Changed(p)
            | Event::Deleted(p)
            | Event::Resolve(p) => Some(p),
            Event::Rename(renamed) => Some(&renamed.path),
            Event::Resolved | Event::Rescan => None,
        }
    }
    /// Which of a file's histories the event belongs to, with the file: an
    /// event is a repeat only of the last one waiting in the same history.
    /// A `rename` is in none, being about two files.
    fn strand(&self) -> Option<(String, Strand)> {
        let (path, strand) = match self {
            Event::Create(p) | Event::Modify(p) | Event::Delete(p) => (p, Strand::File),
            Event::Changed(p) | Event::Deleted(p) => (p, Strand::Record),
            Event::Resolve(p) => (p, Strand::Links),
            Event::Resolved => return Some((String::new(), Strand::Whole)),
            Event::Rename(_) | Event::Rescan => return None,
        };
        Some((path.clone(), strand))
    }
    /// The path of an event a write to a file causes: the ones a handler's
    /// own write would bring back to it.
    fn written(&self) -> Option<&str> {
        match self {
            Event::Modify(p) | Event::Changed(p) | Event::Resolve(p) => Some(p),
            _ => None,
        }
    }
}

/// The histories a file has in the events: the file itself in the vault
/// (`create`, `modify`, `delete`), its record in the metadata cache
/// (`changed`, `deleted`) and its links (`resolve`); and the vault's one
/// `resolved`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Strand {
    File,
    Record,
    Links,
    Whole,
}
const STRANDS: [Strand; 3] = [Strand::File, Strand::Record, Strand::Links];

/// A handler of events of one kind: the `handle` of its interface.
type HandlerOf<E> = TypedFunc<(Vec<E>,), (Result<(), String>,)>;
type Handler = HandlerOf<Event>;

/// The workspace events a manifest may list under `scoria.events` beside
/// the vault's: Obsidian's names for `workspace.on`.
pub const WORKSPACE_EVENT_NAMES: &[&str] = &["file-open", "active-leaf-change"];

/// The export a plugin that lists a workspace event must have: the
/// `workspace-events` interface and its `handle`. An interface of its own
/// rather than two more cases of [`Event`], which every component built
/// with an event handler has the nine cases of: they would all stop loading.
const WORKSPACE_EVENTS_INTERFACE: &str = "scoria:plugin/workspace-events@0.1.0";

/// A leaf of the workspace as a plugin is told of it: the world's `leaf`.
#[derive(ComponentType, Lower, Clone, Debug, PartialEq, Eq, Hash)]
#[component(record)]
pub struct Leaf {
    /// Obsidian's `view.getViewType()`: `markdown`, `canvas`, `graph`,
    /// `empty` and the rest of what `workspace.json` names a tab's view.
    #[component(name = "view-type")]
    pub view_type: String,
    /// The view's file, vault-relative; none for a view without one.
    pub file: Option<String>,
}

/// Something that happened in the workspace: the world's `workspace-event`,
/// its cases in the world's order.
#[derive(ComponentType, Lower, Clone, Debug, PartialEq, Eq, Hash)]
#[component(variant)]
pub enum WorkspaceEvent {
    #[component(name = "file-open")]
    FileOpen(Option<String>),
    #[component(name = "active-leaf-change")]
    ActiveLeafChange(Option<Leaf>),
    /// Not one a manifest lists: workspace events were lost.
    #[component(name = "rescan")]
    Rescan,
}

impl WorkspaceEvent {
    /// The name a manifest subscribes to it by.
    pub fn name(&self) -> &'static str {
        match self {
            WorkspaceEvent::FileOpen(_) => "file-open",
            WorkspaceEvent::ActiveLeafChange(_) => "active-leaf-change",
            WorkspaceEvent::Rescan => "rescan",
        }
    }
    /// The file it names, if it names one.
    pub fn path(&self) -> Option<&str> {
        match self {
            WorkspaceEvent::FileOpen(file) => file.as_deref(),
            WorkspaceEvent::ActiveLeafChange(leaf) => leaf.as_ref()?.file.as_deref(),
            WorkspaceEvent::Rescan => None,
        }
    }
}

type WorkspaceHandler = HandlerOf<WorkspaceEvent>;

/// The export a plugin that lists `protocolHandlers` must have: the
/// `protocol-handler` interface and its `handle`, looked up by name as the
/// event handlers are, and only for such a plugin.
const PROTOCOL_INTERFACE: &str = "scoria:plugin/protocol-handler@0.1.0";
type ProtocolHandler = TypedFunc<(String, Vec<(String, String)>), (Result<(), String>,)>;

/// The plugin that answers an `obsidian://` action, for the app to ask the
/// person about before the link is handed over: who it is and what its
/// manifest lets it do once it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkHandler {
    /// The plugin's id and its manifest's name.
    pub plugin: String,
    pub name: String,
    /// [`Permissions::grants`].
    pub grants: Vec<&'static str>,
}

/// A link action and the plugin its links reach, as the plugins are loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkOwner {
    pub action: String,
    /// The plugin's id and its manifest's name.
    pub plugin: String,
    pub name: String,
}

/// Link actions that reach another plugin than they did at the load before:
/// `was` had them and `now` has. Both ids, each with its manifest's name,
/// which is its author's writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkTakeover {
    /// In order, each once.
    pub actions: Vec<String>,
    pub was: String,
    pub was_name: String,
    pub now: String,
    pub now_name: String,
}

/// The actions that `before` gave to one plugin and `now` gives to another,
/// one entry for each pair of plugins: what a load changed about whose
/// handler a link runs, for the app to say. Two enabled plugins may list
/// one action; the first in the enabled list has it and the second is not
/// loaded, so turning the first off hands its links to the second at that
/// load, and nothing else would tell the person. An action that had no
/// plugin, or has none now, has not changed hands.
pub fn link_takeovers(before: &[LinkOwner], now: &[LinkOwner]) -> Vec<LinkTakeover> {
    let mut out: Vec<LinkTakeover> = Vec::new();
    for owner in now {
        let Some(was) =
            (before.iter()).find(|b| b.action == owner.action && b.plugin != owner.plugin)
        else {
            continue;
        };
        match (out.iter_mut()).find(|t| t.was == was.plugin && t.now == owner.plugin) {
            Some(takeover) => takeover.actions.push(owner.action.clone()),
            None => out.push(LinkTakeover {
                actions: vec![owner.action.clone()],
                was: was.plugin.clone(),
                was_name: was.name.clone(),
                now: owner.plugin.clone(),
                now_name: owner.name.clone(),
            }),
        }
    }
    out
}

/// The most actions whose last plugin is remembered ([`remember_link_owners`]).
const MAX_REMEMBERED_OWNERS: usize = 4096;

/// Who last had each link action, kept across loads: `now`, the owners as
/// the plugins are loaded, is written over `known`, and an action nobody
/// has now keeps the plugin that had it last. Comparing each load with the
/// one before alone ([`link_takeovers`] of two loads' owners) misses an
/// action that changes hands across two of them: the plugin that had it is
/// turned off, so that for a while nobody has it, and at a later load
/// another plugin lists it. `known` is what [`link_takeovers`] is given as
/// `before` instead. It is bounded: past [`MAX_REMEMBERED_OWNERS`] actions
/// the ones remembered longest that nobody has now are forgotten.
pub fn remember_link_owners(known: &mut Vec<LinkOwner>, now: &[LinkOwner]) {
    known.retain(|k| !now.iter().any(|n| n.action == k.action));
    known.extend(now.iter().cloned());
    if known.len() > MAX_REMEMBERED_OWNERS {
        known.drain(..known.len() - MAX_REMEMBERED_OWNERS);
    }
}

/// How a plugin's link handler has done, as [`Inbox`] keeps it of an event
/// handler: calls in a row that trapped or ran out of time, calls in a row
/// it answered with an error, and what each came to at [`MAX_STRIKES`].
#[derive(Default)]
struct Links {
    strikes: u8,
    errors: u8,
    /// Its errors are no longer shown.
    muted: bool,
    /// It is no longer called.
    off: bool,
}

/// Something a plugin may be told of, of either kind: what the app queues,
/// in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happened {
    Vault(Event),
    Workspace(WorkspaceEvent),
}
impl From<Event> for Happened {
    fn from(event: Event) -> Self {
        Happened::Vault(event)
    }
}
impl From<WorkspaceEvent> for Happened {
    fn from(event: WorkspaceEvent) -> Self {
        Happened::Workspace(event)
    }
}

/// What one call hands over: a run of the queue that is all of one kind,
/// for that kind's handler.
enum Batch {
    Vault(Vec<Event>),
    Workspace(Vec<WorkspaceEvent>),
}
impl Batch {
    fn len(&self) -> usize {
        match self {
            Batch::Vault(events) => events.len(),
            Batch::Workspace(events) => events.len(),
        }
    }
}

/// What one call of a plugin's event handler came to.
#[derive(Debug)]
pub struct Delivery {
    pub plugin: String,
    /// How many events the handler was given.
    pub events: usize,
    /// What the handler changed, or why it changed nothing.
    pub result: Result<Outcome, String>,
}

/// The events waiting for one plugin's handler.
#[derive(Default)]
struct Inbox {
    /// Each with the number it was queued under.
    queue: VecDeque<(u64, Happened)>,
    /// The last event waiting in each history of each file, and its number:
    /// an event that only repeats it is not queued again, and one that
    /// differs is, so the last event waiting about a file is always the
    /// last thing that happened to it.
    latest: HashMap<(String, Strand), (u64, Event)>,
    queued: u64,
    /// The text a handler last left in each file, hashed, and when: the
    /// `modify` that write causes is not handed back to the plugin.
    own: HashMap<String, ([u8; 32], Instant)>,
    /// Events dropped because [`MAX_PENDING`] were waiting.
    dropped: usize,
    /// Events were lost -- dropped, or in a batch whose call did not come
    /// back -- and the handler has not been told: its next batch starts
    /// with [`Event::Rescan`].
    rescan: bool,
    /// The same of workspace events and [`WorkspaceEvent::Rescan`].
    workspace_rescan: bool,
    /// Deliveries that ended in a trap or past the time limit since the
    /// last that succeeded.
    strikes: u8,
    /// The same for those the handler answered with an error of its own,
    /// and whether that reached [`MAX_STRIKES`]: its errors are then not
    /// shown again until the plugin is loaded again.
    errors: u8,
    muted: bool,
    /// Set after [`MAX_STRIKES`]: the handler is not called again.
    off: bool,
}

fn text_hash(text: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes()).into()
}

/// What a command did, once it returned.
#[derive(Debug, Default)]
pub struct Outcome {
    /// New text for open notes, path first, for their editors to apply as
    /// edits. Only notes whose text changed are listed.
    pub edits: Vec<(String, String)>,
    /// Files written to disk.
    pub written: Vec<String>,
    pub notices: Vec<String>,
    /// Writes that could not be made after the command returned: the file
    /// changed on disk while it ran, or the write failed.
    pub errors: Vec<String>,
    /// A suggest modal the call opened, for the app to draw. The plugin's
    /// choice from it goes to [`Runtime::choose`], or [`Runtime::close_suggest`]
    /// says it was closed without one.
    pub suggest: Option<SuggestModal>,
}

/// One change a command asked for, held until it returns: a failed or
/// stopped command changes nothing.
struct Change {
    path: String,
    text: String,
    /// The file's bytes when the command first read or changed it, or
    /// `None` for a note an editor holds.
    disk: Option<Arc<str>>,
}

/// The state of one command while it runs.
#[derive(Default)]
struct Call {
    active: Option<String>,
    open: Vec<OpenNote>,
    access: Option<Arc<dyn Access>>,
    /// The bytes of each vault file read so far, so a change is written
    /// only over the bytes it was made from.
    seen: BTreeMap<String, Arc<str>>,
    changes: Vec<Change>,
    /// What `changes` holds, in bytes, against [`MAX_STAGED`].
    staged: usize,
    /// Set by a change past it: the call then fails whatever it answers,
    /// and what it staged before is not made either.
    overstaged: bool,
    /// `data.json` as the command last saved it, written when it returns.
    data: Option<String>,
    /// Which export is running, for what it may change.
    phase: Phase,
    /// The suggest modal the call opened, opened when it returns `ok`.
    suggest: Option<SuggestModal>,
}

/// The export a call is in. A command reads and changes what the manifest
/// grants, and so do a menu row's click and a suggest modal's choice. An
/// event handler does too, and opens no modal: nobody asked for one. A
/// link's handler is the same: the person said the link may run the plugin,
/// not that it may put a list of the link's making in front of them. A
/// settings tab being displayed, and a menu's rows being asked for, read
/// the same and change nothing; a change to one of a tab's settings may
/// save `data.json` and leaves the vault's files alone, which are a
/// command's to change.
#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    #[default]
    Command,
    Events,
    Protocol,
    Display,
    Change,
    Menu,
}

/// What `vault.modify` and `data.save` answer while a tab is displayed.
const DISPLAY_IS_READ_ONLY: &str = "a settings tab changes nothing while it is displayed";
/// What `vault.modify` answers a setting's change.
const CHANGE_KEEPS_THE_VAULT: &str =
    "a setting's change saves the plugin's data only; change the vault from a command";
/// What `vault.modify` and `data.save` answer while a menu's rows are asked.
const MENU_IS_READ_ONLY: &str =
    "a menu's rows change nothing as it opens; change things when a row is clicked";

/// What `vault.modify` answers past [`MAX_STAGED`], and what the call that
/// asked for it comes to.
fn too_many_changes() -> String {
    format!(
        "the changes of one call come to at most {} MiB, with the text of the files they replace; nothing was changed",
        MAX_STAGED / (1024 * 1024)
    )
}

impl Call {
    /// Holds a change until the call returns, or refuses it, and with it
    /// every change of the call, when they come to too much together.
    fn stage(&mut self, change: Change) -> Result<(), String> {
        let held = self.changes.iter().position(|old| old.path == change.path);
        let size =
            |change: &Change| change.text.len() + change.disk.as_ref().map_or(0, |d| d.len());
        let staged = self.staged + size(&change) - held.map_or(0, |ix| size(&self.changes[ix]));
        if staged > MAX_STAGED {
            self.overstaged = true;
            self.changes = Vec::new();
            return Err(too_many_changes());
        }
        self.staged = staged;
        match held {
            Some(ix) => self.changes[ix] = change,
            None => self.changes.push(change),
        }
        Ok(())
    }
    fn open_note(&self, path: &str) -> Option<&OpenNote> {
        self.open.iter().find(|note| note.path == path)
    }
    fn change(&self, path: &str) -> Option<&Change> {
        self.changes.iter().find(|change| change.path == path)
    }
    /// A vault file's bytes, read once per call and bounded like a note.
    fn disk(&mut self, path: &str) -> Result<Arc<str>, String> {
        if let Some(raw) = self.seen.get(path) {
            return Ok(raw.clone());
        }
        let access = self.access.as_ref().ok_or("no vault is open")?;
        if !access.is_file(path) {
            return Err(format!("{path} is not a file in the vault"));
        }
        let bytes = bounded_file(&access.read_path(path), MAX_NOTE)
            .map_err(|_| format!("{path} is not a regular file within 2 MiB"))?;
        let raw = String::from_utf8(bytes).map_err(|_| format!("{path} is not UTF-8 text"))?;
        let raw: Arc<str> = raw.into();
        self.seen.insert(path.to_string(), raw.clone());
        Ok(raw)
    }
}

/// A guest's answer to a call that stages changes: its own error, or the
/// host's when it asked for more than [`MAX_STAGED`] and answered `ok` all the
/// same, since some of what it meant to change would be missing.
fn answered(answer: Result<(), String>, call: Option<&Call>) -> Result<(), String> {
    answer.map_err(message)?;
    match call {
        Some(call) if call.overstaged => Err(too_many_changes()),
        _ => Ok(()),
    }
}

/// What a plugin's memories and tables may grow to: [`MAX_MEMORY`] for all of
/// them together, where wasmtime's own `StoreLimits` holds each to a limit
/// and leaves the sum to their number. Neither ever shrinks, and a trap
/// starts the plugin in a new store, so what was granted is only added up.
#[derive(Default)]
struct Limits {
    granted: usize,
}
impl Limits {
    /// Whether `more` bytes fit, counting them if they do.
    fn grant(&mut self, more: usize) -> bool {
        let granted = self.granted.saturating_add(more);
        let fits = granted <= MAX_MEMORY;
        if fits {
            self.granted = granted;
        }
        fits
    }
}
impl ResourceLimiter for Limits {
    /// Growth past the memory's own maximum is refused here because wasmtime
    /// would refuse it after it was counted. (It has a call to say so,
    /// `memory_grow_failed`, but makes it for growth it never asked about
    /// too, so nothing can be given back on its word.)
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(maximum.is_none_or(|max| desired <= max) && self.grant(desired - current))
    }
    /// An entry takes a pointer's worth of the host's memory.
    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= MAX_TABLE
            && maximum.is_none_or(|max| desired <= max)
            && self.grant((desired - current) * size_of::<usize>()))
    }
    fn instances(&self) -> usize {
        MAX_PARTS
    }
    fn tables(&self) -> usize {
        MAX_PARTS
    }
    fn memories(&self) -> usize {
        MAX_PARTS
    }
}

struct Host {
    permissions: Permissions,
    /// The plugin's `data.json`, vault-relative: `<config>/plugins/<id>/data.json`.
    data_path: String,
    limits: Limits,
    /// Set while a command runs; every vault call outside one is refused.
    call: Option<Call>,
    notices: Vec<String>,
    /// Whether the component exports `suggest-handler`, without which a
    /// modal it opened could tell it nothing.
    can_suggest: bool,
}
impl Host {
    fn new(permissions: Permissions) -> Self {
        Self {
            permissions,
            data_path: String::new(),
            limits: Limits::default(),
            call: None,
            notices: Vec::new(),
            can_suggest: false,
        }
    }
    fn clear(&mut self) {
        self.call = None;
        self.notices.clear();
    }
}
impl scoria::plugin::types::Host for Host {}
impl scoria::plugin::vault::Host for Host {
    fn read(&mut self, path: String) -> Result<String, String> {
        let p = &self.permissions;
        let (vault, active) = (p.read_vault, p.read_active_note);
        let call = self.call.as_mut().ok_or("read permission denied")?;
        let is_active = call.active.as_deref() == Some(path.as_str());
        if !(vault || active && is_active) {
            return Err(if active {
                "only the active note is accessible".into()
            } else {
                "read permission denied".into()
            });
        }
        if let Some(change) = call.change(&path) {
            return Ok(change.text.clone());
        }
        if let Some(note) = call.open_note(&path) {
            return Ok(note.text.clone());
        }
        Ok(FileText::parse(&call.disk(&path)?).text)
    }
    fn files(&mut self) -> Result<Vec<wit::FileStat>, String> {
        Ok(self
            .vault_to_read()?
            .files()
            .into_iter()
            .map(|f| wit::FileStat {
                path: f.path,
                size: f.size,
                ctime: f.ctime,
                mtime: f.mtime,
            })
            .collect())
    }
    fn modify(&mut self, path: String, text: String) -> Result<(), String> {
        let p = &self.permissions;
        let (vault, active) = (p.write_vault, p.write_active_note);
        let call = self.call.as_mut().ok_or("write permission denied")?;
        let is_active = call.active.as_deref() == Some(path.as_str());
        if !(vault || active && is_active) {
            return Err(if active {
                "only the active note is accessible".into()
            } else {
                "write permission denied".into()
            });
        }
        match call.phase {
            Phase::Command | Phase::Events | Phase::Protocol => {}
            Phase::Display => return Err(DISPLAY_IS_READ_ONLY.into()),
            Phase::Change => return Err(CHANGE_KEEPS_THE_VAULT.into()),
            Phase::Menu => return Err(MENU_IS_READ_ONLY.into()),
        }
        if text.len() > MAX_NOTE || text.contains('\r') || text.contains('\0') {
            return Err("invalid note replacement (use LF text within 2 MiB)".into());
        }
        if call.overstaged {
            return Err(too_many_changes());
        }
        let disk = match call.open_note(&path) {
            Some(note) if !note.editable => {
                return Err(format!(
                    "{path} is open in reading view; switch to editing to change it"
                ))
            }
            Some(_) => None,
            None => Some(call.disk(&path)?),
        };
        call.stage(Change { path, text, disk })
    }
}
impl Host {
    /// The vault, for a call `readVault` gates.
    fn vault_to_read(&self) -> Result<Arc<dyn Access>, String> {
        let call = self.call.as_ref().filter(|_| self.permissions.read_vault);
        let call = call.ok_or("vault read permission denied")?;
        call.access.clone().ok_or_else(|| "no vault is open".into())
    }
}
/// A plugin's `data.json` as it is on disk: `None` when there is none.
fn data_on_disk(access: &dyn Access, path: &str) -> Result<Option<String>, String> {
    let absolute = access.write_path(path)?;
    match std::fs::symlink_metadata(&absolute) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let bytes = bounded_file(&absolute, MAX_NOTE)
        .map_err(|_| "data.json is not a regular file within 2 MiB".to_string())?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "data.json is not UTF-8 text".into())
}

impl Host {
    /// The open vault, for a call `pluginData` gates.
    fn data_access(&self) -> Result<Arc<dyn Access>, String> {
        let call = self.call.as_ref().filter(|_| self.permissions.plugin_data);
        let call = call.ok_or("plugin data permission denied")?;
        call.access.clone().ok_or_else(|| "no vault is open".into())
    }
}
impl scoria::plugin::data::Host for Host {
    fn load(&mut self) -> Result<Option<String>, String> {
        let access = self.data_access()?;
        if let Some(saved) = self.call.as_ref().and_then(|c| c.data.clone()) {
            return Ok(Some(saved));
        }
        Ok(data_on_disk(access.as_ref(), &self.data_path)?
            .map(|raw| raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string()))
    }
    fn save(&mut self, json: String) -> Result<(), String> {
        self.data_access()?;
        match self.call.as_ref().map(|call| call.phase) {
            Some(Phase::Display) => return Err(DISPLAY_IS_READ_ONLY.into()),
            Some(Phase::Menu) => return Err(MENU_IS_READ_ONLY.into()),
            _ => {}
        }
        if json.len() > MAX_NOTE {
            return Err("plugin data is larger than 2 MiB".into());
        }
        if serde_json::from_str::<serde_json::Value>(&json).is_err() {
            return Err("plugin data is not JSON".into());
        }
        if let Some(call) = self.call.as_mut() {
            call.data = Some(json);
        }
        Ok(())
    }
}
impl scoria::plugin::metadata::Host for Host {
    fn file(&mut self, path: String) -> Result<Option<wit::CachedMetadata>, String> {
        Ok(self
            .vault_to_read()?
            .metadata(&path)
            .map(|m| wit::metadata(&m)))
    }
    fn resolve(&mut self, linktext: String, source: String) -> Result<Option<String>, String> {
        Ok(self.vault_to_read()?.resolve(&linktext, &source))
    }
}
impl scoria::plugin::workspace::Host for Host {
    fn notice(&mut self, message: String) {
        if self.call.is_some() && self.notices.len() < 8 && message.len() <= MAX_MESSAGE {
            self.notices.push(message);
        }
    }
}
impl suggest_world::scoria::plugin::suggest::Host for Host {
    fn open(&mut self, modal: SuggestModal) -> Result<(), String> {
        if !self.can_suggest {
            return Err(format!(
                "a suggest modal tells its choice to {SUGGEST_HANDLER_INTERFACE}, which the component does not export"
            ));
        }
        let call = self
            .call
            .as_mut()
            .filter(|call| call.phase == Phase::Command);
        let call = call.ok_or("a suggest modal is opened by a command, a menu row or a choice")?;
        if call.suggest.is_some() {
            return Err("a call opens one suggest modal".into());
        }
        call.suggest = Some(checked_suggest(modal)?);
        Ok(())
    }
}

/// The message of an error a plugin answered with, cut to [`MAX_MESSAGE`]
/// bytes: it is shown as a notice or in a block's place, and a block's is
/// kept.
fn message(text: String) -> String {
    if text.len() <= MAX_MESSAGE {
        return text;
    }
    format!("{}…", &text[..text.floor_char_boundary(MAX_MESSAGE)])
}

/// A name a plugin gave that may be anything, quoted to be told what is
/// wrong with it: its first 64 characters.
fn quoted(name: &str) -> String {
    match name.char_indices().nth(64) {
        Some((end, _)) => format!("{:?}…", &name[..end]),
        None => format!("{name:?}"),
    }
}

/// Whether a line of text a plugin gave can be drawn as one: within `limit`
/// bytes and without control characters.
fn one_line(text: &str, limit: usize) -> bool {
    text.len() <= limit && !text.chars().any(char::is_control)
}

/// A suggest modal the chooser can draw and whose items it can name back:
/// otherwise what is wrong with it.
fn checked_suggest(modal: SuggestModal) -> Result<SuggestModal, String> {
    if !valid_id(&modal.id) {
        return Err("a suggest modal needs an id of letters, digits, - and _".into());
    }
    if !one_line(&modal.placeholder, MAX_SUGGEST_LABEL)
        || !one_line(&modal.empty_state_text, MAX_SUGGEST_LABEL)
    {
        return Err(format!(
            "a suggest modal's placeholder and empty-state text are one line within {MAX_SUGGEST_LABEL} bytes"
        ));
    }
    if modal.items.len() > MAX_SUGGESTIONS {
        return Err(format!(
            "a suggest modal lists at most {MAX_SUGGESTIONS} items"
        ));
    }
    let mut ids = std::collections::HashSet::new();
    for item in &modal.items {
        if item.id.is_empty() || !one_line(&item.id, MAX_SUGGESTION) {
            return Err(format!(
                "a suggestion's id is one line of 1 to {MAX_SUGGESTION} bytes"
            ));
        }
        if item.text.trim().is_empty() || !one_line(&item.text, MAX_SUGGESTION) {
            return Err(format!(
                "suggestion {:?}: its text is one line of 1 to {MAX_SUGGESTION} bytes",
                item.id
            ));
        }
        if !ids.insert(item.id.as_str()) {
            return Err(format!("suggestion {:?} is listed twice", item.id));
        }
    }
    Ok(modal)
}

/// Writes a plugin's `data.json` exactly as the plugin wrote the JSON -- the
/// host never reformats it, since Obsidian's half of a plugin may share the
/// file -- keeping a byte order mark the file had, and only when the bytes
/// differ, so a plugin that saves what it loaded changes nothing on disk. Written like
/// every config file, through a temporary file and a rename
/// (`scoria_vault::write_config_file`).
fn save_data(
    access: &dyn Access,
    path: &str,
    json: &str,
    outcome: &mut Outcome,
) -> Result<(), String> {
    let old = data_on_disk(access, path)?;
    let bom = old
        .as_deref()
        .is_some_and(|raw| raw.starts_with('\u{feff}'));
    let new = if bom {
        format!("\u{feff}{json}")
    } else {
        json.to_string()
    };
    if old.as_deref() == Some(new.as_str()) {
        return Ok(());
    }
    let absolute = access.write_path(path)?;
    scoria_vault::write_config_file(&absolute, new.as_bytes()).map_err(|e| e.to_string())?;
    outcome.written.push(path.to_string());
    Ok(())
}

/// The cache's records in the world's shapes.
mod wit {
    pub use super::scoria::plugin::types::{
        BlockCache, CachedMetadata, FileStat, FootnoteCache, FrontmatterLinkCache, HeadingCache,
        LinkCache, ListItemCache, Loc, Pos, SectionCache, TagCache,
    };
    use scoria_cache as cache;

    fn pos(p: cache::Pos) -> Pos {
        Pos {
            line: p.line,
            col: p.col,
            offset: p.offset as u64,
        }
    }
    fn loc(l: cache::Loc) -> Loc {
        Loc {
            start: pos(l.start),
            end: pos(l.end),
        }
    }
    fn link(l: &cache::LinkCache) -> LinkCache {
        LinkCache {
            link: l.link.clone(),
            original: l.original.clone(),
            display_text: l.display_text.clone(),
            position: loc(l.position),
        }
    }
    fn footnote(f: &cache::FootnoteCache) -> FootnoteCache {
        FootnoteCache {
            id: f.id.clone(),
            position: loc(f.position),
        }
    }

    /// YAML as JSON, the way Obsidian hands frontmatter to a plugin: a key
    /// that is not a string is written as one, a tag is dropped for its value.
    fn json(value: &serde_yaml::Value) -> serde_json::Value {
        use serde_yaml::Value as Y;
        match value {
            Y::Null => serde_json::Value::Null,
            Y::Bool(b) => (*b).into(),
            Y::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
                (Some(i), _, _) => i.into(),
                (_, Some(u), _) => u.into(),
                (_, _, Some(f)) => serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null),
                _ => serde_json::Value::Null,
            },
            Y::String(s) => s.clone().into(),
            Y::Sequence(items) => items.iter().map(json).collect(),
            Y::Mapping(map) => map
                .iter()
                .map(|(k, v)| {
                    let key = match k {
                        Y::String(s) => s.clone(),
                        other => match json(other) {
                            serde_json::Value::String(s) => s,
                            other => other.to_string(),
                        },
                    };
                    (key, json(v))
                })
                .collect::<serde_json::Map<_, _>>()
                .into(),
            Y::Tagged(tagged) => json(&tagged.value),
        }
    }

    pub fn metadata(m: &cache::CachedMetadata) -> CachedMetadata {
        CachedMetadata {
            links: m.links.iter().map(link).collect(),
            embeds: m.embeds.iter().map(link).collect(),
            tags: m
                .tags
                .iter()
                .map(|t| TagCache {
                    tag: t.tag.clone(),
                    position: loc(t.position),
                })
                .collect(),
            headings: m
                .headings
                .iter()
                .map(|h| HeadingCache {
                    heading: h.heading.clone(),
                    level: h.level,
                    position: loc(h.position),
                })
                .collect(),
            sections: m
                .sections
                .iter()
                .map(|s| SectionCache {
                    type_: s.kind.as_str().to_string(),
                    id: s.id.clone(),
                    position: loc(s.position),
                })
                .collect(),
            list_items: m
                .list_items
                .iter()
                .map(|i| ListItemCache {
                    parent: i.parent,
                    task: i.task,
                    id: i.id.clone(),
                    position: loc(i.position),
                })
                .collect(),
            blocks: m
                .blocks
                .values()
                .map(|b| BlockCache {
                    id: b.id.clone(),
                    position: loc(b.position),
                })
                .collect(),
            frontmatter: m.frontmatter.as_ref().map(|f| json(f).to_string()),
            frontmatter_position: m.frontmatter_position.map(loc),
            frontmatter_links: m
                .frontmatter_links
                .iter()
                .map(|l| FrontmatterLinkCache {
                    key: l.key.clone(),
                    link: l.link.clone(),
                    original: l.original.clone(),
                    display_text: l.display_text.clone(),
                })
                .collect(),
            footnotes: m.footnotes.iter().map(footnote).collect(),
            footnote_refs: m.footnote_refs.iter().map(footnote).collect(),
        }
    }
}

/// Makes the changes a command that returned asked for: an open note's as
/// an edit for its editor, a file's as a write -- with the file's own byte
/// order mark and line endings, only when the text differs, and only over
/// the bytes the change was made from.
fn commit(mut call: Call, data_path: &str, outcome: &mut Outcome) {
    if let (Some(json), Some(access)) = (call.data.take(), call.access.as_ref()) {
        if let Err(error) = save_data(access.as_ref(), data_path, &json, outcome) {
            outcome
                .errors
                .push(format!("data.json not written: {error}"));
        }
    }
    for change in std::mem::take(&mut call.changes) {
        let Some(disk) = change.disk else {
            if call
                .open_note(&change.path)
                .is_some_and(|note| note.text != change.text)
            {
                outcome.edits.push((change.path, change.text));
            }
            continue;
        };
        let file = FileText::parse(&disk);
        if file.text == change.text {
            continue;
        }
        let Some(access) = call.access.as_ref() else {
            continue;
        };
        let path = &change.path;
        let written = access.write_path(path).and_then(|absolute| {
            match std::fs::read(&absolute) {
                Ok(now) if now == disk.as_bytes() => {}
                Ok(_) => return Err("it changed on disk while the command ran".into()),
                Err(error) => return Err(error.to_string()),
            }
            let bytes = FileText::join(file.bom, file.crlf, &change.text);
            scoria_vault::write_no_follow(&absolute, bytes.as_bytes()).map_err(|e| e.to_string())
        });
        match written {
            Ok(()) => outcome.written.push(change.path),
            Err(error) => outcome.errors.push(format!("{path} not written: {error}")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RegisteredCommand {
    pub id: String,
    pub name: String,
    guest_id: String,
    has_check: bool,
}
/// A plugin's settings tab, for the Settings window to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingTab {
    /// The plugin's id and its manifest's name, which titles the tab.
    pub plugin: String,
    pub name: String,
    /// Whether the manifest grants `pluginData`. Without it the plugin has
    /// nowhere to keep a value, and a setting lasts only until the plugin
    /// is next started.
    pub keeps_data: bool,
    /// The rows, or why they could not be had.
    pub settings: Result<Vec<Setting>, String>,
}

/// Whether a row carries something to change.
fn has_control(setting: &Setting) -> bool {
    !setting.heading && setting.control != Control::None
}

/// The rows a plugin displayed, if the host can draw them and name each
/// control back to the plugin: otherwise what is wrong with which row.
fn checked_settings(settings: Vec<Setting>) -> Result<Vec<Setting>, String> {
    if settings.len() > MAX_SETTINGS {
        return Err(format!("more than {MAX_SETTINGS} settings"));
    }
    for (ix, setting) in settings.iter().enumerate() {
        let row = if setting.id.is_empty() {
            format!("setting {}", ix + 1)
        } else {
            format!("setting {}", quoted(&setting.id))
        };
        if setting.name.len() > MAX_SETTING_NAME || setting.desc.len() > MAX_SETTING_DESC {
            return Err(format!("{row}: its name or description is too long"));
        }
        if !has_control(setting) {
            continue;
        }
        if !valid_id(&setting.id) {
            return Err(format!(
                "{row}: a control needs an id of letters, digits, - and _"
            ));
        }
        if settings[..ix]
            .iter()
            .any(|old| has_control(old) && old.id == setting.id)
        {
            return Err(format!("{row}: the id is used twice"));
        }
        match &setting.control {
            Control::None | Control::Toggle(_) => {}
            Control::Text(text) | Control::TextArea(text) => {
                if text.value.len() > MAX_SETTING_TEXT || text.placeholder.len() > MAX_SETTING_NAME
                {
                    return Err(format!("{row}: its text is too long"));
                }
            }
            Control::Dropdown(dropdown) => {
                let options = &dropdown.options;
                if options.is_empty() || options.len() > MAX_OPTIONS {
                    return Err(format!("{row}: a dropdown has 1 to {MAX_OPTIONS} options"));
                }
                for (n, option) in options.iter().enumerate() {
                    if option.value.len() > MAX_SETTING_NAME
                        || option.display.len() > MAX_SETTING_NAME
                    {
                        return Err(format!("{row}: an option is too long"));
                    }
                    if options[..n].iter().any(|old| old.value == option.value) {
                        return Err(format!("{row}: option {:?} is listed twice", option.value));
                    }
                }
            }
            Control::Slider(slider) => {
                let finite = [slider.min, slider.max, slider.step, slider.value]
                    .iter()
                    .all(|n| n.is_finite());
                if !finite
                    || slider.min >= slider.max
                    || slider.step <= 0.0
                    || (slider.max - slider.min) / slider.step > MAX_SLIDER_STEPS
                {
                    return Err(format!(
                        "{row}: a slider needs min < max and a step making at most {MAX_SLIDER_STEPS} steps"
                    ));
                }
            }
            Control::Button(button) => {
                if button.text.trim().is_empty() || button.text.len() > MAX_SETTING_NAME {
                    return Err(format!("{row}: a button needs a text"));
                }
            }
        }
    }
    Ok(settings)
}

/// The value a slider holds for `value`: the nearest of its steps, within
/// its limits.
pub fn slider_step(slider: &settings::SliderComponent, value: f64) -> f64 {
    let steps = ((value - slider.min) / slider.step).round();
    (slider.min + steps * slider.step).clamp(slider.min, slider.max)
}

/// `value` as the control of `setting` can hold it, or why it cannot: the
/// plugin is only ever told of a change its own tab could have made.
fn checked_value(setting: &Setting, value: Value) -> Result<Value, String> {
    match (&setting.control, value) {
        (Control::Toggle(_), Value::Toggle(on)) => Ok(Value::Toggle(on)),
        (Control::Text(_), Value::Text(text)) => {
            if text.len() > MAX_SETTING_TEXT || text.chars().any(char::is_control) {
                return Err("a text setting takes one line within 64 KiB".into());
            }
            Ok(Value::Text(text))
        }
        (Control::TextArea(_), Value::Text(text)) => {
            if text.len() > MAX_SETTING_TEXT || text.contains(['\r', '\0']) {
                return Err("a text area takes LF text within 64 KiB".into());
            }
            Ok(Value::Text(text))
        }
        (Control::Dropdown(dropdown), Value::Dropdown(picked)) => {
            if !dropdown.options.iter().any(|o| o.value == picked) {
                return Err(format!("{picked:?} is not one of the dropdown's options"));
            }
            Ok(Value::Dropdown(picked))
        }
        (Control::Slider(slider), Value::Slider(n)) => {
            if !n.is_finite() || n < slider.min || n > slider.max {
                return Err("the value is outside the slider's limits".into());
            }
            Ok(Value::Slider(slider_step(slider, n)))
        }
        (Control::Button(_), Value::Click) => Ok(Value::Click),
        _ => Err("the value is not one the setting's control holds".into()),
    }
}

/// A Lucide icon's name, or a menu section's: lowercase ASCII letters,
/// digits and `-` (a section may also have `_` and `.`), within
/// [`MAX_MENU_NAME`] bytes.
fn valid_menu_name(name: &str, extra: &[u8]) -> bool {
    name.len() <= MAX_MENU_NAME
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || extra.contains(&b)
        })
}

/// The rows a plugin added to a menu, if the host can draw them and name
/// each back to the plugin: otherwise what is wrong with which row.
fn checked_menu_items(items: Vec<MenuItem>) -> Result<Vec<MenuItem>, String> {
    if items.len() > MAX_MENU_ITEMS {
        return Err(format!("more than {MAX_MENU_ITEMS} menu rows"));
    }
    for (ix, item) in items.iter().enumerate() {
        let row = format!("menu row {}", quoted(&item.id));
        if !valid_id(&item.id) {
            return Err(format!(
                "menu row {}: it needs an id of letters, digits, - and _",
                ix + 1
            ));
        }
        if items[..ix].iter().any(|old| old.id == item.id) {
            return Err(format!("{row}: the id is used twice"));
        }
        if item.title.trim().is_empty() || !one_line(&item.title, MAX_MENU_TITLE) {
            return Err(format!(
                "{row}: a title is one line of 1 to {MAX_MENU_TITLE} bytes"
            ));
        }
        if !valid_menu_name(&item.icon, &[]) {
            return Err(format!(
                "{row}: {} is not a Lucide icon's name",
                quoted(&item.icon)
            ));
        }
        if !valid_menu_name(&item.section, b"_.") {
            return Err(format!(
                "{row}: {} is not a section's name",
                quoted(&item.section)
            ));
        }
    }
    Ok(items)
}

/// One row a plugin added to a menu, with the plugin's id: what the app
/// draws, and what it names back to [`Runtime::click`].
#[derive(Clone, Debug, PartialEq)]
pub struct PluginMenuItem {
    pub plugin: String,
    pub item: MenuItem,
}

/// What asking the plugins for a menu's rows came to: the rows, in the
/// plugins' order and each plugin's own, and what went wrong with whom.
#[derive(Debug, Default)]
pub struct MenuRows {
    pub items: Vec<PluginMenuItem>,
    pub errors: Vec<String>,
}

struct Loaded {
    /// The manifest's name.
    name: String,
    /// The settings tab as last displayed, which a change is checked
    /// against; empty until it is first asked for.
    tab: Vec<Setting>,
    /// The linked component and what its manifest was granted, kept to
    /// start it again after a trap.
    pre: PluginPre<Host>,
    permissions: Permissions,
    instance: Plugin,
    store: Store<Host>,
    /// Where the component exports the `settings` interface, for a plugin
    /// with a settings tab: read from the component when it loads, without
    /// running it.
    settings_at: Option<tab::GuestIndices>,
    /// That export of the running instance.
    settings: Option<tab::Guest>,
    /// The same for the `menus` and `suggest-handler` exports.
    menus_at: Option<menu_world::GuestIndices>,
    menus: Option<menu_world::Guest>,
    suggest_at: Option<suggest_world::GuestIndices>,
    suggest_handler: Option<suggest_world::Guest>,
    /// The menu the plugin was last asked about and the rows it answered,
    /// which a click is checked against.
    menu: Option<(Target, Vec<MenuItem>)>,
    /// Menus in a row whose rows trapped, ran out of time or could not be
    /// drawn, and whether that reached [`MAX_STRIKES`]: the plugin is then
    /// asked about no more menus until it is loaded again.
    menu_strikes: u8,
    menus_off: bool,
    /// The suggest modal open for the plugin and the ids of its items,
    /// which a choice is checked against.
    open_suggest: Option<(String, std::collections::HashSet<String>)>,
    /// Why the plugin could not be started again after a trap, while it
    /// could not: its next call starts it ([`Loaded::started`]).
    stopped: Option<String>,
    /// For tests ([`Runtime::fail_restarts`]): every restart fails.
    restarts_fail: bool,
    commands: Vec<RegisteredCommand>,
    /// The fence languages its code-block processor renders.
    languages: Vec<String>,
    /// The event handler, for a plugin whose manifest lists events.
    handler: Option<Handler>,
    /// The workspace events' handler, for one whose manifest lists those.
    workspace_handler: Option<WorkspaceHandler>,
    inbox: Inbox,
    /// The links' handler, for one whose manifest lists `protocolHandlers`,
    /// and how its calls have gone.
    protocol: Option<ProtocolHandler>,
    links: Links,
}
// One ticker per loaded runtime, not per plugin. Dropping the runtime stops
// its ticker, including when a vault closes or plugins are reloaded.
struct EpochTicker {
    stop: mpsc::Sender<()>,
    thread: Option<thread::JoinHandle<()>>,
}
impl EpochTicker {
    fn start(engine: &Engine) -> Result<Self, String> {
        let (stop, receive) = mpsc::channel();
        let engine = engine.clone();
        let thread = thread::Builder::new()
            .name("scoria-plugin-epoch".into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) = receive.recv_timeout(EPOCH_TICK) {
                    engine.increment_epoch();
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}
impl Drop for EpochTicker {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A code block a processor has seen: its language, source and note.
type Processed = (String, String, String);

/// What code blocks came out as, at most [`MAX_PROCESSED`] of them and
/// [`MAX_PROCESSED_BYTES`] in all: past either, those longest unused go. One
/// that is gone is only asked for again when a note with it is next built,
/// so a note of more than fits calls its plugin once for each such block of
/// each build.
#[derive(Default)]
struct Blocks {
    kept: HashMap<Processed, KeptBlock>,
    bytes: usize,
    /// Counts the uses, to tell the longest unused.
    uses: u64,
}
struct KeptBlock {
    result: Result<String, String>,
    size: usize,
    used: u64,
}
impl Blocks {
    fn get(&mut self, key: &Processed) -> Option<Result<String, String>> {
        self.uses += 1;
        let block = self.kept.get_mut(key)?;
        block.used = self.uses;
        Some(block.result.clone())
    }
    fn keep(&mut self, key: Processed, result: Result<String, String>) {
        let (Ok(text) | Err(text)) = &result;
        let size = key.0.len() + key.1.len() + key.2.len() + text.len();
        if size > MAX_PROCESSED_BYTES {
            return;
        }
        while self.kept.len() >= MAX_PROCESSED || self.bytes + size > MAX_PROCESSED_BYTES {
            let Some(oldest) = self.kept.values().map(|block| block.used).min() else {
                break;
            };
            self.kept.retain(|_, block| block.used != oldest);
            self.bytes = self.kept.values().map(|block| block.size).sum();
        }
        self.uses += 1;
        self.bytes += size;
        let used = self.uses;
        self.kept.insert(key, KeptBlock { result, size, used });
    }
}

#[derive(Default)]
pub struct Runtime {
    plugins: BTreeMap<String, Loaded>,
    /// Their ids in the order they were loaded, which is the enabled list's.
    order: Vec<String>,
    /// Fence language to the id of the plugin that renders it.
    languages: BTreeMap<String, String>,
    /// `obsidian://` action to the id of the plugin that answers it.
    actions: BTreeMap<String, String>,
    /// The enabled ids with no `manifest.json` to load: plugins that are
    /// gone, as after Obsidian's Uninstall, which deletes the folder and
    /// leaves Scoria's list naming it.
    missing: Vec<String>,
    /// What each code block came out as, so a note drawn again does not
    /// call into the plugin again: a processor sees no vault, so its block's
    /// language, source and note are all its answer can depend on.
    processed: Blocks,
    /// The engine the plugins run on, whose epoch is their clock.
    engine: Option<Engine>,
    _ticker: Option<EpochTicker>,
    /// What the plugins run by; none for a runtime without any.
    leave: Option<Leave>,
}

/// A runtime's epoch, to advance by hand: the clock of a runtime loaded with
/// [`Runtime::load_by_hand`], which has no ticker. For tests. A budget is a
/// number of epochs, and the ticker counts them off by the wall clock,
/// whether or not the thread inside the guest was given the processor
/// meanwhile; on a machine with more to run than cores, a call that needs
/// microseconds can sit out its whole budget waiting. A test that turns the
/// clock itself is not at the mercy of that: no tick comes while a call
/// that should return is running, and they come without end while one that
/// should not is.
#[doc(hidden)]
#[derive(Clone)]
pub struct EpochHand(Engine);
impl EpochHand {
    /// One tick: what the ticker does every 5 ms.
    pub fn tick(&self) {
        self.0.increment_epoch();
    }
}

/// The budget of one call into a guest: a number of the ticker's epochs.
/// Time is the only budget. Fuel was tried beside it and ran out on an
/// ordinary command over a 200 KB note in well under a millisecond.
fn arm(store: &mut Store<Host>, epochs: u64) {
    store.set_epoch_deadline(epochs);
}

/// A plugin as started: its store and instance, and the two exports the
/// host looks up rather than binds, each only for a plugin that has it.
struct Started {
    instance: Plugin,
    store: Store<Host>,
    settings: Option<tab::Guest>,
    handler: Option<Handler>,
    workspace_handler: Option<WorkspaceHandler>,
    menus: Option<menu_world::Guest>,
    suggest_handler: Option<suggest_world::Guest>,
    protocol: Option<ProtocolHandler>,
}

/// Where a component exports each optional interface the host looks up in
/// the component itself, read as it loads: `None` for one it lacks.
#[derive(Default)]
struct Exports<'a> {
    settings: Option<&'a tab::GuestIndices>,
    menus: Option<&'a menu_world::GuestIndices>,
    suggest: Option<&'a suggest_world::GuestIndices>,
}

/// A store and an instance of a plugin, as new: what loading makes, and what
/// a trap is answered with, because a component that trapped cannot be
/// entered again.
fn instantiate(
    engine: &Engine,
    pre: &PluginPre<Host>,
    permissions: Permissions,
    data_path: &str,
    exports: Exports,
) -> Result<Started, String> {
    let wants_events = permissions.lists(EVENT_NAMES);
    let wants_workspace = permissions.lists(WORKSPACE_EVENT_NAMES);
    let wants_links = !permissions.protocol_handlers.is_empty();
    let mut host = Host::new(permissions);
    host.data_path = data_path.to_string();
    host.can_suggest = exports.suggest.is_some();
    let mut store = Store::new(engine, host);
    store.limiter(|host| &mut host.limits);
    store.epoch_deadline_trap();
    store.set_hostcall_fuel(MAX_MEMORY);
    arm(&mut store, RUN_EPOCHS);
    let instance = pre
        .instance_pre()
        .instantiate(&mut store)
        .map_err(|e| e.to_string())?;
    let plugin = Plugin::new(&mut store, &instance).map_err(|e| e.to_string())?;
    let settings = match exports.settings {
        Some(at) => Some(settings_export(at, &instance, &mut store)?),
        None => None,
    };
    let menus = match exports.menus {
        Some(at) => Some(
            at.load(&mut store, &instance)
                .map_err(|e| format!("the component's menus interface is not the world's: {e}"))?,
        ),
        None => None,
    };
    let suggest_handler = match exports.suggest {
        Some(at) => Some(at.load(&mut store, &instance).map_err(|e| {
            format!("the component's suggest-handler interface is not the world's: {e}")
        })?),
        None => None,
    };
    let handler = match wants_events {
        true => Some(event_handler(&instance, &mut store, EVENTS_INTERFACE)?),
        false => None,
    };
    let workspace_handler = match wants_workspace {
        true => Some(event_handler(
            &instance,
            &mut store,
            WORKSPACE_EVENTS_INTERFACE,
        )?),
        false => None,
    };
    let protocol = match wants_links {
        true => Some(protocol_handler(&instance, &mut store)?),
        false => None,
    };
    Ok(Started {
        instance: plugin,
        store,
        settings,
        handler,
        workspace_handler,
        menus,
        suggest_handler,
        protocol,
    })
}

/// The `handle` of the `protocol-handler` interface, of a component that
/// exports it with the world's types.
fn protocol_handler(
    instance: &Instance,
    store: &mut Store<Host>,
) -> Result<ProtocolHandler, String> {
    let missing = || {
        format!(
            "the manifest lists protocolHandlers but the component does not export {PROTOCOL_INTERFACE}"
        )
    };
    let interface = instance
        .get_export_index(&mut *store, None, PROTOCOL_INTERFACE)
        .ok_or_else(missing)?;
    let handle = instance
        .get_export_index(&mut *store, Some(&interface), EVENTS_HANDLER)
        .ok_or_else(missing)?;
    instance
        .get_typed_func(&mut *store, handle)
        .map_err(|e| format!("the component's protocol handler is not the world's: {e}"))
}

/// The `handle` of the `events` or the `workspace-events` interface, of a
/// component that exports it with the world's types.
fn event_handler<E>(
    instance: &Instance,
    store: &mut Store<Host>,
    name: &str,
) -> Result<HandlerOf<E>, String>
where
    E: Lower + ComponentType,
{
    let missing = || {
        let which = match name == EVENTS_INTERFACE {
            true => "events",
            false => "workspace events",
        };
        format!("the manifest lists {which} but the component does not export {name}")
    };
    let interface = instance
        .get_export_index(&mut *store, None, name)
        .ok_or_else(missing)?;
    let handle = instance
        .get_export_index(&mut *store, Some(&interface), EVENTS_HANDLER)
        .ok_or_else(missing)?;
    instance
        .get_typed_func(&mut *store, handle)
        .map_err(|e| format!("the component's event handler is not the world's: {e}"))
}

/// Where a component exports the `settings` interface, or `None` for one
/// that does not: a component built for the `plugin` world alone, which has
/// no settings tab. An interface of that name without the world's two
/// functions is an error.
fn settings_indices(
    component: &Component,
    pre: &PluginPre<Host>,
) -> Result<Option<tab::GuestIndices>, String> {
    if component
        .get_export_index(None, SETTINGS_INTERFACE)
        .is_none()
    {
        return Ok(None);
    }
    tab::GuestIndices::new(pre.instance_pre())
        .map(Some)
        .map_err(|e| format!("the component's settings interface is not the world's: {e}"))
}

/// Where a component exports `menus`, or `None` for one that does not.
fn menus_indices(
    component: &Component,
    pre: &PluginPre<Host>,
) -> Result<Option<menu_world::GuestIndices>, String> {
    if component.get_export_index(None, MENUS_INTERFACE).is_none() {
        return Ok(None);
    }
    menu_world::GuestIndices::new(pre.instance_pre())
        .map(Some)
        .map_err(|e| format!("the component's menus interface is not the world's: {e}"))
}

/// Where a component exports `suggest-handler`, or `None` for one that
/// does not.
fn suggest_indices(
    component: &Component,
    pre: &PluginPre<Host>,
) -> Result<Option<suggest_world::GuestIndices>, String> {
    if component
        .get_export_index(None, SUGGEST_HANDLER_INTERFACE)
        .is_none()
    {
        return Ok(None);
    }
    suggest_world::GuestIndices::new(pre.instance_pre())
        .map(Some)
        .map_err(|e| format!("the component's suggest-handler interface is not the world's: {e}"))
}

/// The `settings` export of an instance, with the world's types.
fn settings_export(
    at: &tab::GuestIndices,
    instance: &Instance,
    store: &mut Store<Host>,
) -> Result<tab::Guest, String> {
    at.load(&mut *store, instance)
        .map_err(|e| format!("the component's settings interface is not the world's: {e}"))
}

/// What a call that did not come back says to the user.
fn failure(error: &wasmtime::Error) -> String {
    stopped(error, "the command")
}

/// The same for a call that is not a command's: `what` names it.
fn stopped(error: &wasmtime::Error, what: &str) -> String {
    match error.downcast_ref::<wasmtime::Trap>() {
        Some(wasmtime::Trap::Interrupt) => format!("{what} ran past its time limit"),
        Some(trap) => format!("the plugin stopped: {trap}"),
        None => {
            let cause = error.root_cause().to_string();
            // wasmtime's error for a crossing past the store's hostcall fuel
            // has no public type; were its words to change, they are shown.
            if cause.starts_with("too much data is being copied") {
                return format!(
                    "the plugin stopped: it handed over more than {} MiB at once",
                    MAX_MEMORY / (1024 * 1024)
                );
            }
            format!("the plugin stopped: {cause}")
        }
    }
}

/// A fence's language as the reading view reads it: the info string's first
/// word, so no whitespace, and no backtick (a fence's info string has none).
fn valid_language(language: &str) -> bool {
    !language.is_empty()
        && language.len() <= 64
        && !language
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '`')
}

fn command_id(plugin: &str, command: &str) -> String {
    format!("{plugin}:{command}")
}

fn engine() -> Result<Engine, String> {
    let mut config = Config::new();
    config.epoch_interruption(true);
    Engine::new(&config).map_err(|e| e.to_string())
}
/// How many compiled components the cache keeps; the least recently written
/// go first.
const MAX_CACHED: usize = 64;

/// Feeds what wasmtime hashes into SHA-256.
struct Sha(sha2::Sha256);
impl std::hash::Hasher for Sha {
    fn write(&mut self, bytes: &[u8]) {
        sha2::Digest::update(&mut self.0, bytes);
    }
    fn finish(&self) -> u64 {
        0
    }
}

/// The name a component's compiled code is kept under: the component's
/// bytes and everything about the engine that compiled code depends on --
/// wasmtime's version, its configuration, the machine -- so a new plugin or
/// a new wasmtime is a new name rather than stale code.
fn cache_key(engine: &Engine, bytes: &[u8]) -> String {
    use sha2::Digest;
    use std::hash::Hash;
    let mut sha = Sha(sha2::Sha256::new());
    engine.precompile_compatibility_hash().hash(&mut sha);
    sha.0.update((bytes.len() as u64).to_le_bytes());
    sha.0.update(bytes);
    sha.0
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A compiled component as the cache keeps it: the SHA-256 of the code, then
/// the code `Component::serialize` wrote.
fn from_cache(engine: &Engine, stored: &[u8]) -> Option<Component> {
    use sha2::Digest;
    let (digest, code) = stored.split_at_checked(32)?;
    if sha2::Sha256::digest(code).as_slice() != digest {
        return None;
    }
    // SAFETY: `deserialize` runs the bytes as native code without checking
    // them. These are what `Component::serialize` wrote for an engine with
    // this one's compatibility hash (it is in the file's name), read back
    // whole -- the digest beside them matches -- from Scoria's own folder
    // outside the vault, which only the user's own programs can write.
    unsafe { Component::deserialize(engine, code) }.ok()
}

/// A component compiled for `engine`, from `cache` when it holds the code
/// already, and kept there when it did not. Without a cache, or when the
/// cache cannot be read or written, the component is simply compiled.
fn compile(engine: &Engine, bytes: &[u8], cache: Option<&Path>) -> Result<Component, String> {
    let Some(dir) = cache else {
        return Component::new(engine, bytes).map_err(|e| e.to_string());
    };
    let file = dir.join(format!("{}.cwasm", cache_key(engine, bytes)));
    if let Some(component) = std::fs::read(&file)
        .ok()
        .and_then(|stored| from_cache(engine, &stored))
    {
        return Ok(component);
    }
    let component = Component::new(engine, bytes).map_err(|e| e.to_string())?;
    if let Ok(code) = component.serialize() {
        let _ = keep(dir, &file, &code);
    }
    Ok(component)
}

/// Writes compiled code into the cache beside a digest of it, through a
/// temporary file so a reader never sees half of one, and drops the oldest
/// entries past [`MAX_CACHED`].
fn keep(dir: &Path, file: &Path, code: &[u8]) -> std::io::Result<()> {
    use sha2::Digest;
    std::fs::create_dir_all(dir)?;
    let mut stored = sha2::Sha256::digest(code).to_vec();
    stored.extend_from_slice(code);
    let temporary = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&temporary, &stored)?;
    std::fs::rename(&temporary, file)?;
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cwasm"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if entries.len() > MAX_CACHED {
        entries.sort();
        for (_, old) in &entries[..entries.len() - MAX_CACHED] {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(())
}

/// Whether an enabled plugin is gone: a well-formed id with no
/// `manifest.json` under it, which is what makes a folder a plugin to
/// Obsidian too. Anything else that stops a plugin loading is an error to
/// report; this is a plugin that was taken away.
pub fn is_gone(vault: &Vault, id: &str) -> bool {
    if !valid_id(id) {
        return false;
    }
    let manifest = format!("{}/plugins/{id}/manifest.json", vault.config_dir());
    vault.write_path(&manifest).is_ok_and(|path| {
        std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    })
}

/// Starts one plugin from what was read of it.
fn load_one(
    engine: &Engine,
    vault: &Vault,
    manifest: &Manifest,
    component: &[u8],
    cache: Option<&Path>,
) -> Result<Loaded, String> {
    let id = manifest.id.as_str();
    let folder = format!("{}/plugins/{id}", vault.config_dir());
    let component = compile(engine, component, cache)?;
    let mut linker = Linker::<Host>::new(engine);
    Plugin::add_to_linker::<Host, HasSelf<Host>>(&mut linker, |host| host)
        .map_err(|e| e.to_string())?;
    // Offered to every component, used by those that open a modal: a
    // component that does not import it is linked as before.
    suggest_world::scoria::plugin::suggest::add_to_linker::<Host, HasSelf<Host>>(
        &mut linker,
        |host| host,
    )
    .map_err(|e| e.to_string())?;
    let pre = PluginPre::new(
        linker
            .instantiate_pre(&component)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let settings_at = settings_indices(&component, &pre)?;
    let menus_at = menus_indices(&component, &pre)?;
    let suggest_at = suggest_indices(&component, &pre)?;
    let data_path = format!("{folder}/data.json");
    let Started {
        instance,
        mut store,
        settings,
        handler,
        workspace_handler,
        menus,
        suggest_handler,
        protocol,
    } = instantiate(
        engine,
        &pre,
        manifest.permissions.clone(),
        &data_path,
        Exports {
            settings: settings_at.as_ref(),
            menus: menus_at.as_ref(),
            suggest: suggest_at.as_ref(),
        },
    )?;
    arm(&mut store, RUN_EPOCHS);
    let guest_commands = instance
        .call_commands(&mut store)
        .map_err(|e| stopped(&e, "listing its commands"))?;
    if guest_commands.len() > 64 {
        return Err("too many plugin commands".into());
    }
    let mut commands: Vec<RegisteredCommand> = Vec::new();
    for c in guest_commands {
        if !valid_id(&c.id)
            || c.name.trim().is_empty()
            || c.name.len() > 128
            || commands.iter().any(|old| old.guest_id == c.id)
        {
            return Err("invalid or duplicate plugin command".into());
        }
        commands.push(RegisteredCommand {
            id: command_id(id, &c.id),
            name: format!("{}: {}", manifest.name, c.name),
            guest_id: c.id,
            has_check: c.has_check,
        });
    }
    arm(&mut store, RUN_EPOCHS);
    let languages = instance
        .call_code_blocks(&mut store)
        .map_err(|e| stopped(&e, "listing its code-block languages"))?;
    if languages.len() > MAX_LANGUAGES {
        return Err("too many code-block languages".into());
    }
    for (ix, language) in languages.iter().enumerate() {
        if !valid_language(language) || languages[..ix].contains(language) {
            return Err(format!(
                "invalid or duplicate code-block language {}",
                quoted(language)
            ));
        }
        if RESERVED_LANGUAGES.contains(&language.as_str()) {
            return Err(format!("code-block language {language} is Obsidian's own"));
        }
    }
    Ok(Loaded {
        name: manifest.name.clone(),
        tab: Vec::new(),
        pre,
        permissions: manifest.permissions.clone(),
        instance,
        store,
        settings_at,
        settings,
        menus_at,
        menus,
        suggest_at,
        suggest_handler,
        menu: None,
        menu_strikes: 0,
        menus_off: false,
        open_suggest: None,
        stopped: None,
        restarts_fail: false,
        commands,
        languages,
        handler,
        workspace_handler,
        inbox: Inbox::default(),
        protocol,
        links: Links::default(),
    })
}
impl Loaded {
    /// Starts the plugin again after a trap, so one command that failed does
    /// not take the plugin's others with it. The commands stay as they were
    /// registered; whatever the guest held in memory is gone.
    ///
    /// Starting runs the component's own start-up code under a command's
    /// time limit, and that can be missed too, by a plugin that is slow to
    /// start or on a machine too busy to run it. The instance that trapped
    /// cannot be entered again, so the plugin is then left stopped and
    /// started at its next call.
    fn restart(&mut self) {
        let engine = self.store.engine().clone();
        let data_path = self.store.data().data_path.clone();
        let restarted = match self.restarts_fail {
            true => Err("a test's failure to start".to_string()),
            false => instantiate(
                &engine,
                &self.pre,
                self.permissions.clone(),
                &data_path,
                Exports {
                    settings: self.settings_at.as_ref(),
                    menus: self.menus_at.as_ref(),
                    suggest: self.suggest_at.as_ref(),
                },
            ),
        };
        match restarted {
            Ok(started) => {
                // What the old instance answered is not the new one's: a
                // click or a choice on it is refused rather than handed to
                // an instance that never saw the menu or the modal.
                self.menu = None;
                self.open_suggest = None;
                self.instance = started.instance;
                self.store = started.store;
                self.settings = started.settings;
                self.handler = started.handler;
                self.workspace_handler = started.workspace_handler;
                self.menus = started.menus;
                self.suggest_handler = started.suggest_handler;
                self.protocol = started.protocol;
                self.stopped = None;
            }
            Err(error) => self.stopped = Some(error),
        }
    }

    /// Before a call into the plugin: starts one that could not be started
    /// when it last trapped, or says why it still cannot be.
    fn started(&mut self) -> Result<(), String> {
        if self.stopped.is_some() {
            self.restart();
        }
        match &self.stopped {
            None => Ok(()),
            Some(error) => Err(format!("the plugin could not be started again: {error}")),
        }
    }
}
impl Loaded {
    /// Makes what a call that returned `ok` asked for, and opens the suggest
    /// modal it opened: the plugin's choice from it is checked against it.
    fn conclude(&mut self, mut call: Call, data_path: &str, outcome: &mut Outcome) {
        if let Some(modal) = call.suggest.take() {
            let ids = modal.items.iter().map(|item| item.id.clone()).collect();
            self.open_suggest = Some((modal.id.clone(), ids));
            outcome.suggest = Some(modal);
        }
        commit(call, data_path, outcome);
    }

    /// A call that runs as a command's `run` does -- a menu row's click, a
    /// suggest modal's choice -- under a command's time limit and with its
    /// host calls; what it changed is made once it returns `ok`, and a trap
    /// or the limit starts the plugin again. `what` names it to the user.
    fn command_call(
        &mut self,
        context: RunContext,
        what: &str,
        call: impl FnOnce(&mut Store<Host>) -> wasmtime::Result<Result<(), String>>,
    ) -> Result<Outcome, String> {
        let RunContext {
            active,
            open,
            access,
        } = context;
        let open = open
            .into_iter()
            .filter(|note| note.text.len() <= MAX_NOTE)
            .collect();
        arm(&mut self.store, RUN_EPOCHS);
        let host = self.store.data_mut();
        host.clear();
        host.call = Some(Call {
            active,
            open,
            access,
            ..Call::default()
        });
        let result = call(&mut self.store);
        let host = self.store.data_mut();
        let pending = host.call.take();
        let data_path = host.data_path.clone();
        let mut outcome = Outcome {
            notices: std::mem::take(&mut host.notices),
            ..Outcome::default()
        };
        host.clear();
        match result {
            Ok(answer) => answered(answer, pending.as_ref())?,
            Err(error) => {
                self.restart();
                return Err(stopped(&error, what));
            }
        }
        if let Some(pending) = pending {
            self.conclude(pending, &data_path, &mut outcome);
        }
        Ok(outcome)
    }

    /// Whether the manifest lets the plugin read what a menu was opened on:
    /// anything under `readVault`, the active note alone under
    /// `readActiveNote`.
    fn may_read(&self, target: &Target, active: Option<&str>) -> bool {
        let (path, folder) = match target {
            Target::File(file) => (file.path.as_str(), file.folder),
            Target::Editor(editor) => (editor.path.as_str(), false),
        };
        let p = &self.permissions;
        p.read_vault || (p.read_active_note && !folder && active == Some(path))
    }

    /// Asks the plugin for the rows it adds to a menu opened on `target`,
    /// under [`MENU_EPOCHS`], and keeps them for a click to be checked
    /// against. `None` for a plugin that adds no rows to menus, has been
    /// switched off for them, or may not read what the menu is on.
    fn menu_items(
        &mut self,
        target: &Target,
        context: &RunContext,
    ) -> Option<Result<Vec<MenuItem>, String>> {
        self.menus_at.as_ref()?;
        if self.menus_off || !self.may_read(target, context.active.as_deref()) {
            return None;
        }
        self.menu = None;
        let asked = match self.started() {
            Err(error) => Err(error),
            Ok(()) => {
                let menus = self.menus.clone()?;
                arm(&mut self.store, MENU_EPOCHS);
                let host = self.store.data_mut();
                host.clear();
                host.call = Some(Call {
                    active: context.active.clone(),
                    open: (context.open.iter())
                        .filter(|note| note.text.len() <= MAX_NOTE)
                        .cloned()
                        .collect(),
                    access: context.access.clone(),
                    phase: Phase::Menu,
                    ..Call::default()
                });
                let result = menus.call_items(&mut self.store, target);
                // What it posted while asked is not shown: a menu is no
                // place for a notice.
                self.store.data_mut().clear();
                result.map_err(|error| {
                    self.restart();
                    stopped(&error, "its menu rows")
                })
            }
        };
        // Rows that cannot be drawn count like a call that did not come
        // back: each is a menu the plugin failed and a notice about it.
        let items = match asked.and_then(checked_menu_items) {
            Ok(items) => {
                self.menu_strikes = 0;
                Ok(items)
            }
            Err(mut message) => {
                self.menu_strikes += 1;
                if self.menu_strikes >= MAX_STRIKES {
                    self.menus_off = true;
                    message.push_str("; it adds no more menu rows until it is loaded again");
                }
                Err(message)
            }
        };
        if let Ok(rows) = &items {
            if !rows.is_empty() {
                self.menu = Some((target.clone(), rows.clone()));
            }
        }
        Some(items)
    }

    /// Asks the plugin for its settings tab and keeps what it answered, for
    /// the next change to be checked against. `None` for a plugin whose
    /// component has no tab.
    fn display(&mut self, access: Option<Arc<dyn Access>>) -> Option<Result<Vec<Setting>, String>> {
        self.settings_at.as_ref()?;
        if let Err(error) = self.started() {
            return Some(Err(error));
        }
        let tab = self.settings.clone()?;
        arm(&mut self.store, RUN_EPOCHS);
        let host = self.store.data_mut();
        host.clear();
        host.call = Some(Call {
            access,
            phase: Phase::Display,
            ..Call::default()
        });
        let result = tab.call_display(&mut self.store);
        self.store.data_mut().clear();
        let settings = match result {
            Ok(settings) => checked_settings(settings),
            Err(error) => {
                self.restart();
                Err(stopped(&error, "the settings tab"))
            }
        };
        self.tab = settings.clone().unwrap_or_default();
        Some(settings)
    }

    /// A batch of events was lost to this plugin: its handler trapped or ran
    /// out of time on it, or the plugin could not be started to be given
    /// it. The next batch starts with [`Event::Rescan`], and after
    /// [`MAX_STRIKES`] in a row the plugin hears no more events. Returns
    /// `message` with that added when it is so. `workspace` says which of
    /// the two handlers the batch was for, and so which is owed the rescan.
    fn strike(&mut self, mut message: String, workspace: bool) -> String {
        self.inbox.strikes += 1;
        match workspace {
            true => self.inbox.workspace_rescan = true,
            false => self.inbox.rescan = true,
        }
        if self.inbox.strikes >= MAX_STRIKES || !self.hears() {
            self.inbox = Inbox {
                off: true,
                ..Inbox::default()
            };
            message.push_str("; it gets no more events until it is loaded again");
        }
        message
    }

    /// The handler answered a batch with an error of its own. It was given
    /// the events, so nothing is lost and it goes on being called -- what it
    /// cannot do while a note is in reading view it may do later -- but after
    /// [`MAX_STRIKES`] with none that succeeded between them its errors are
    /// not shown again. Returns `error` as it is to be shown, if it is.
    fn failed(&mut self, mut error: String) -> Option<String> {
        if self.inbox.muted {
            return None;
        }
        self.inbox.errors += 1;
        if self.inbox.errors >= MAX_STRIKES {
            self.inbox.muted = true;
            error.push_str("; its event errors are not shown again until it is loaded again");
        }
        Some(error)
    }

    /// Whether the manifest lists this event.
    fn listens_for(&self, event: &Event) -> bool {
        self.permissions.events.iter().any(|n| n == event.name())
    }

    /// Whether the plugin has a handler of either kind.
    fn hears(&self) -> bool {
        self.handler.is_some() || self.workspace_handler.is_some()
    }

    /// Up to [`MAX_BATCH`] of the waiting events this delivery may hand over,
    /// all for one handler: the vault's events up to the first workspace
    /// event that waits behind them, or the other way round, so the two
    /// handlers are called in the order things happened.
    /// Without `readVault` only the active note's are; and a write's events
    /// are left out when the file still holds what this plugin's handler
    /// last wrote there, so a handler is not called for its own change.
    fn next_batch(&mut self, context: &RunContext) -> Option<Batch> {
        let now = Instant::now();
        self.inbox
            .own
            .retain(|_, (_, at)| now.duration_since(*at) < OWN_WRITE);
        let mut batch = Vec::new();
        let mut workspace = Vec::new();
        // A handler that is not there is owed nothing.
        self.inbox.rescan &= self.handler.is_some();
        self.inbox.workspace_rescan &= self.workspace_handler.is_some();
        let room = MAX_BATCH - usize::from(self.inbox.rescan || self.inbox.workspace_rescan);
        // Whether each file this plugin wrote still holds that, read once.
        let mut still_own: HashMap<String, bool> = HashMap::new();
        let mut echoed = false;
        while batch.len() + workspace.len() < room {
            let other = match self.inbox.queue.front() {
                None => break,
                Some((_, Happened::Vault(_))) => !workspace.is_empty(),
                Some((_, Happened::Workspace(_))) => !batch.is_empty(),
            };
            if other {
                break;
            }
            let Some((number, happened)) = self.inbox.queue.pop_front() else {
                break;
            };
            let event = match happened {
                Happened::Vault(event) => event,
                Happened::Workspace(event) => {
                    // A plugin that may read the active note alone is told
                    // of that note and of leaves that show no file.
                    let hidden = !self.permissions.read_vault
                        && event.path().is_some()
                        && event.path() != context.active.as_deref();
                    if !hidden {
                        workspace.push(event);
                    }
                    continue;
                }
            };
            if let Some(strand) = event.strand() {
                if (self.inbox.latest.get(&strand)).is_some_and(|(last, _)| *last == number) {
                    self.inbox.latest.remove(&strand);
                }
            }
            if !self.permissions.read_vault && event.path() != context.active.as_deref() {
                continue;
            }
            if let Some(path) = event.written() {
                if let Some((hash, _)) = self.inbox.own.get(path) {
                    let own = *still_own.entry(path.to_string()).or_insert_with(|| {
                        current_text(context, path).is_some_and(|t| text_hash(&t) == *hash)
                    });
                    if own {
                        echoed = true;
                        continue;
                    }
                }
            }
            // Queued only to tell whose write it was (`queue_events`).
            if !self.listens_for(&event) {
                continue;
            }
            batch.push(event);
        }
        // The `resolved` that closes a batch of nothing but the plugin's own
        // writes is theirs too: a handler that writes when it hears one
        // would otherwise be called by each of its writes.
        if echoed && batch.iter().all(|event| *event == Event::Resolved) {
            batch.clear();
        }
        for (path, own) in still_own {
            if !own {
                self.inbox.own.remove(&path);
            }
        }
        // What was lost is said first, to the handler that lost it; a
        // rescan with no events behind it is a batch of its own.
        if workspace.is_empty() {
            if std::mem::take(&mut self.inbox.rescan) {
                batch.insert(0, Event::Rescan);
            }
            if !batch.is_empty() {
                return Some(Batch::Vault(batch));
            }
        }
        if std::mem::take(&mut self.inbox.workspace_rescan) {
            workspace.insert(0, WorkspaceEvent::Rescan);
        }
        (!workspace.is_empty()).then_some(Batch::Workspace(workspace))
    }
}

/// A file's text as a plugin would read it now: from the editor holding it,
/// or from disk without its byte order mark and carriage returns.
fn current_text(context: &RunContext, path: &str) -> Option<String> {
    if let Some(note) = context.open.iter().find(|note| note.path == path) {
        return Some(note.text.clone());
    }
    let access = context.access.as_ref()?;
    if !access.is_file(path) {
        return None;
    }
    let bytes = bounded_file(&access.read_path(path), MAX_NOTE).ok()?;
    Some(FileText::parse(&String::from_utf8(bytes).ok()?).text)
}
impl Runtime {
    /// Starts the plugins of `enabled`, read from `vault`, by `leave`, which
    /// has to be leave for that vault. Their compiled code is kept in
    /// `cache`, a folder of Scoria's own outside the vault: a component
    /// compiled once loads again in a fraction of the time, until it or
    /// wasmtime changes. Without one each is compiled afresh.
    pub fn load(
        leave: &Leave,
        vault: &Vault,
        enabled: &Enabled,
        reserved: impl Fn(&str) -> bool,
        cache: Option<PathBuf>,
    ) -> (Self, Vec<String>) {
        Self::load_with(leave, vault, enabled, reserved, cache, true)
    }

    /// [`Runtime::load`] without the ticker, for tests: the epoch
    /// stands still, so nothing runs out of time, until
    /// [`Runtime::epoch_hand`] moves it or [`Runtime::start_ticker`] hands
    /// it to the clock. A guest that never returns is then never stopped
    /// either.
    #[doc(hidden)]
    pub fn load_by_hand(
        leave: &Leave,
        vault: &Vault,
        enabled: &Enabled,
        reserved: impl Fn(&str) -> bool,
        cache: Option<PathBuf>,
    ) -> (Self, Vec<String>) {
        Self::load_with(leave, vault, enabled, reserved, cache, false)
    }

    /// The leave its plugins were loaded by, to be looked at
    /// ([`Leave::stands`]) before anything is asked of them. A runtime
    /// without any plugin has none and nothing to be stopped.
    pub fn leave(&self) -> Option<&Leave> {
        self.leave.as_ref()
    }

    /// The epoch of this runtime's engine, to advance by hand; `None` for a
    /// runtime with no plugin enabled, which has no engine.
    #[doc(hidden)]
    pub fn epoch_hand(&self) -> Option<EpochHand> {
        self.engine.clone().map(EpochHand)
    }

    /// Makes every restart of `plugin` fail, or lets them work again. For
    /// tests: a restart fails in earnest when the component's start-up code
    /// misses a command's ticks, which a test cannot bring about on cue.
    #[doc(hidden)]
    pub fn fail_restarts(&mut self, plugin: &str, fail: bool) {
        if let Some(p) = self.plugins.get_mut(plugin) {
            p.restarts_fail = fail;
        }
    }

    /// Starts the ticker of a runtime loaded without one.
    #[doc(hidden)]
    pub fn start_ticker(&mut self) -> Result<(), String> {
        if let (None, Some(engine)) = (&self._ticker, &self.engine) {
            self._ticker = Some(EpochTicker::start(engine)?);
        }
        Ok(())
    }

    fn load_with(
        leave: &Leave,
        vault: &Vault,
        enabled: &Enabled,
        reserved: impl Fn(&str) -> bool,
        cache: Option<PathBuf>,
        ticking: bool,
    ) -> (Self, Vec<String>) {
        let mut runtime = Self::default();
        let mut errors = Vec::new();
        if enabled.entries.is_empty() {
            return (runtime, errors);
        }
        if !leave.covers(vault.root()) {
            return (runtime, vec!["plugins may not run in this vault".into()]);
        }
        runtime.leave = Some(leave.clone());
        let engine = match engine() {
            Ok(engine) => engine,
            Err(error) => return (runtime, vec![error]),
        };
        runtime.engine = Some(engine.clone());
        if ticking {
            if let Err(error) = runtime.start_ticker() {
                return (runtime, vec![error]);
            }
        }
        if enabled.over > 0 {
            errors.push(format!(
                "Only the first {MAX_ENABLED} enabled plugins will be loaded"
            ));
        }
        for (id, entry) in &enabled.entries {
            let loaded = match entry {
                Entry::Plugin(manifest, component, _) => {
                    load_one(&engine, vault, manifest, component, cache.as_deref())
                }
                Entry::Unreadable(why) => Err(why.clone()),
                Entry::Nothing => Err("invalid plugin id".into()),
                Entry::Missing => {
                    runtime.missing.push(id.clone());
                    continue;
                }
            };
            match loaded {
                Ok(plugin) => {
                    let taken = plugin
                        .languages
                        .iter()
                        .find_map(|l| Some((l, runtime.languages.get(l)?)));
                    let answered = (plugin.permissions.protocol_handlers.iter())
                        .find_map(|a| Some((a, runtime.actions.get(a)?)));
                    if let Some(command) = plugin.commands.iter().find(|c| reserved(&c.id)) {
                        errors.push(format!("{id}: reserved command id {}", command.id));
                    } else if let Some((action, owner)) = answered {
                        // Which of two a link reaches must not turn on
                        // anything a link's author could know or change, so
                        // the second is not loaded, whole: a plugin that
                        // runs without one of its handlers would leave its
                        // links going to the other, unsaid.
                        errors.push(format!(
                            "{id}: obsidian://{action} links are already {owner}'s; turn one of the two off"
                        ));
                    } else if let Some((language, owner)) = taken {
                        errors.push(format!(
                            "{id}: code-block language {language} is already {owner}'s"
                        ));
                    } else {
                        for language in &plugin.languages {
                            runtime.languages.insert(language.clone(), id.clone());
                        }
                        for action in &plugin.permissions.protocol_handlers {
                            runtime.actions.insert(action.clone(), id.clone());
                        }
                        runtime.order.push(id.clone());
                        runtime.plugins.insert(id.clone(), plugin);
                    }
                }
                Err(error) => errors.push(format!("{id}: {error}")),
            }
        }
        (runtime, errors)
    }
    /// The enabled ids that named no plugin when this was loaded, in the
    /// enabled list's order: no `manifest.json` in `plugins/<id>/`, or no
    /// such folder. They are not among the load's errors.
    pub fn missing(&self) -> &[String] {
        &self.missing
    }
    /// Whether a plugin renders fences of `language`.
    pub fn claims(&self, language: &str) -> bool {
        self.languages.contains_key(language)
    }
    /// The fence languages plugins render, each with its plugin's id.
    pub fn languages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.languages.iter().map(|(l, p)| (l.as_str(), p.as_str()))
    }
    /// A fenced block of `language` in the note at `source_path`, rendered
    /// by the plugin that claims it: Markdown to draw in its place, or what
    /// went wrong. `None` when no plugin claims the language.
    pub fn process(
        &mut self,
        language: &str,
        source: &str,
        source_path: &str,
    ) -> Option<Result<String, String>> {
        let plugin_id = self.languages.get(language)?;
        if source.len() > MAX_NOTE {
            return Some(Err("the code block is larger than 2 MiB".into()));
        }
        let key = (
            language.to_string(),
            source.to_string(),
            source_path.to_string(),
        );
        if let Some(done) = self.processed.get(&key) {
            return Some(done);
        }
        let p = self.plugins.get_mut(plugin_id)?;
        // Not kept: the block is tried again when it is next drawn.
        if let Err(error) = p.started() {
            return Some(Err(error));
        }
        p.store.data_mut().clear();
        arm(&mut p.store, RUN_EPOCHS);
        let result = match p
            .instance
            .call_process(&mut p.store, language, source, source_path)
        {
            Ok(Ok(markdown)) if markdown.len() > MAX_NOTE => {
                Err("the plugin's Markdown is larger than 2 MiB".into())
            }
            Ok(answer) => answer.map_err(message),
            Err(error) => {
                p.restart();
                Err(match error.downcast_ref::<wasmtime::Trap>() {
                    Some(wasmtime::Trap::Interrupt) => {
                        "the code block ran past its time limit".into()
                    }
                    _ => failure(&error),
                })
            }
        };
        p.store.data_mut().clear();
        self.processed.keep(key, result.clone());
        Some(result)
    }
    pub fn commands(&self) -> impl Iterator<Item = &RegisteredCommand> {
        self.plugins.values().flat_map(|p| p.commands.iter())
    }
    pub fn contains_command(&self, id: &str) -> bool {
        id.split_once(':')
            .and_then(|(plugin_id, _)| self.plugins.get(plugin_id))
            .is_some_and(|plugin| plugin.commands.iter().any(|command| command.id == id))
    }
    fn find(&mut self, id: &str) -> Option<(&mut Loaded, RegisteredCommand)> {
        let (plugin_id, _) = id.split_once(':')?;
        let plugin = self.plugins.get_mut(plugin_id)?;
        let command = plugin.commands.iter().find(|c| c.id == id)?.clone();
        Some((plugin, command))
    }
    pub fn can_run(&mut self, id: &str, active: Option<&str>) -> bool {
        let Some((p, c)) = self.find(id) else {
            return false;
        };
        if !c.has_check {
            return true;
        }
        if p.started().is_err() {
            return false;
        }
        p.store.data_mut().clear();
        arm(&mut p.store, CHECK_EPOCHS);
        match p.instance.call_check(&mut p.store, &c.guest_id, active) {
            Ok(answer) => answer,
            Err(_) => {
                p.restart();
                false
            }
        }
    }
    /// Whether any loaded plugin hears events. When none does, nothing
    /// needs to be queued or delivered.
    pub fn wants_events(&self) -> bool {
        self.plugins.values().any(|p| p.hears() && !p.inbox.off)
    }

    /// Whether any loaded plugin hears workspace events
    /// ([`WORKSPACE_EVENT_NAMES`]): when none does, the app need not watch
    /// its active leaf for them.
    pub fn wants_workspace_events(&self) -> bool {
        (self.plugins.values()).any(|p| p.workspace_handler.is_some() && !p.inbox.off)
    }

    /// Queues what happened for every plugin subscribed to it. Cheap, and
    /// calls no guest. An event that repeats the last one waiting about its
    /// file is not queued again, so a file saved ten times between
    /// deliveries is one `modify`; one that differs from it is, so a file
    /// made, deleted and made again is `create`, `delete`, `create`, and
    /// the last event a handler is given about a file is what last happened
    /// to it. `resolved`, which names no file, is for `readVault` only.
    ///
    /// A workspace event waits in the same queue, in its place among the
    /// vault's, and is never left out as a repeat: two tabs on one file,
    /// gone to and come back from, are two changes of the active leaf. One
    /// that finds [`MAX_PENDING`] waiting is lost, and the workspace events
    /// that wait are lost with it: the handler's next batch is
    /// [`WorkspaceEvent::Rescan`] and what happened after it, never a leaf
    /// from before the loss told as if it were the latest.
    pub fn queue_events<E: Into<Happened>>(&mut self, events: impl IntoIterator<Item = E>) {
        let events: Vec<Happened> = events.into_iter().map(Into::into).collect();
        for p in self.plugins.values_mut() {
            if !p.hears() || p.inbox.off {
                continue;
            }
            for happened in &events {
                let event = match happened {
                    Happened::Vault(event) => event,
                    Happened::Workspace(event) => {
                        let listed = (p.permissions.events.iter()).any(|n| n == event.name());
                        if !listed || p.workspace_handler.is_none() {
                            continue;
                        }
                        if p.inbox.queue.len() >= MAX_PENDING {
                            // The workspace events still waiting say where
                            // the person was before this one, and the
                            // `rescan` is told first: handed over behind
                            // it, the last of them would be the handler's
                            // last word on a leaf that is no longer the
                            // active one. They are lost with it.
                            let before = p.inbox.queue.len();
                            (p.inbox.queue).retain(|(_, h)| matches!(h, Happened::Vault(_)));
                            p.inbox.dropped += 1 + before - p.inbox.queue.len();
                            p.inbox.workspace_rescan = true;
                            continue;
                        }
                        p.inbox.queued += 1;
                        (p.inbox.queue).push_back((p.inbox.queued, happened.clone()));
                        continue;
                    }
                };
                if p.handler.is_none() {
                    continue;
                }
                // An event the plugin does not list still waits with the
                // rest when it is about a file the plugin's handler wrote:
                // it is never handed over, but it is how the `resolved`
                // behind it is known for the echo of that write.
                let own = || {
                    let written = event.written();
                    written.is_some_and(|path| p.inbox.own.contains_key(path))
                };
                if !(p.listens_for(event) || own())
                    || (event.path().is_none() && !p.permissions.read_vault)
                {
                    continue;
                }
                let strand = event.strand();
                match (&strand, event) {
                    (Some(strand), _) => {
                        let last = p.inbox.latest.get(strand);
                        if last.is_some_and(|(_, last)| last == event) {
                            continue;
                        }
                    }
                    // A file that moved is never a repeat, and nothing said
                    // of either name after the move repeats what was said
                    // of it before.
                    (None, Event::Rename(moved)) => {
                        for path in [&moved.path, &moved.old_path] {
                            for strand in STRANDS {
                                p.inbox.latest.remove(&(path.clone(), strand));
                            }
                        }
                    }
                    (None, _) => {}
                }
                if p.inbox.queue.len() >= MAX_PENDING {
                    p.inbox.dropped += 1;
                    p.inbox.rescan = true;
                    continue;
                }
                p.inbox.queued += 1;
                let number = p.inbox.queued;
                if let Some(strand) = strand {
                    p.inbox.latest.insert(strand, (number, event.clone()));
                }
                (p.inbox.queue).push_back((number, Happened::Vault(event.clone())));
            }
        }
    }

    /// The plugins with events waiting, by id.
    pub fn pending_events(&self) -> Vec<String> {
        self.plugins
            .iter()
            .filter(|(_, p)| {
                let owed = p.inbox.rescan || p.inbox.workspace_rescan;
                !p.inbox.queue.is_empty() || p.inbox.dropped > 0 || owed
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Calls one plugin's handler with the oldest of its waiting events, at
    /// most [`MAX_BATCH`] of them, under a command's time limit and with a
    /// command's host calls; the rest wait for the next call. What the
    /// handler changed is made only once it returns `Ok`. `None` when the
    /// plugin had nothing it may hear, or its handler answered with an error
    /// again after the last that is shown.
    ///
    /// A handler that traps or runs past its limit loses that batch -- it
    /// is not tried again -- and the plugin is started anew, as after a
    /// command, with [`Event::Rescan`] the first thing its handler is told
    /// next; after [`MAX_STRIKES`] such deliveries in a row the plugin
    /// hears no more events.
    pub fn deliver_events(&mut self, plugin: &str, context: RunContext) -> Option<Delivery> {
        let p = self.plugins.get_mut(plugin)?;
        if !p.hears() {
            return None;
        }
        let batch = p.next_batch(&context);
        let dropped = std::mem::take(&mut p.inbox.dropped);
        let overflow = (dropped > 0)
            .then(|| format!("{dropped} events were dropped: {MAX_PENDING} were already waiting"));
        let delivery = |events, result| {
            Some(Delivery {
                plugin: plugin.to_string(),
                events,
                result,
            })
        };
        let Some(batch) = batch else {
            return delivery(0, Err(overflow?));
        };
        let events = batch.len();
        let workspace = matches!(batch, Batch::Workspace(_));
        // A plugin left stopped by its last trap is started here, as at any
        // other call, and the handler is the new instance's. One that still
        // cannot be started has lost the batch like one that trapped on it:
        // a round that only waited would be called for again without end.
        if let Err(error) = p.started() {
            return delivery(events, Err(p.strike(error, workspace)));
        }
        let (handler, workspace_handler) = (p.handler, p.workspace_handler);
        let RunContext {
            active,
            open,
            access,
        } = context;
        let open = open
            .into_iter()
            .filter(|note| note.text.len() <= MAX_NOTE)
            .collect();
        arm(&mut p.store, RUN_EPOCHS);
        let host = p.store.data_mut();
        host.clear();
        host.call = Some(Call {
            active,
            open,
            access,
            phase: Phase::Events,
            ..Call::default()
        });
        let result = match batch {
            Batch::Vault(batch) => handler?.call(&mut p.store, (batch,)),
            Batch::Workspace(batch) => workspace_handler?.call(&mut p.store, (batch,)),
        };
        let host = p.store.data_mut();
        let call = host.call.take();
        let data_path = host.data_path.clone();
        let mut outcome = Outcome {
            notices: std::mem::take(&mut host.notices),
            ..Outcome::default()
        };
        host.clear();
        match result.map(|(answer,)| answered(answer, call.as_ref())) {
            Ok(Ok(())) => (p.inbox.strikes, p.inbox.errors) = (0, 0),
            Ok(Err(error)) => return delivery(events, Err(p.failed(error)?)),
            Err(error) => {
                p.restart();
                let message = match error.downcast_ref::<wasmtime::Trap>() {
                    Some(wasmtime::Trap::Interrupt) => {
                        "the event handler ran past its time limit".to_string()
                    }
                    _ => failure(&error),
                };
                return delivery(events, Err(p.strike(message, workspace)));
            }
        }
        if let Some(call) = call {
            let wrote: Vec<(String, [u8; 32])> = call
                .changes
                .iter()
                .map(|change| (change.path.clone(), text_hash(&change.text)))
                .collect();
            commit(call, &data_path, &mut outcome);
            // Remember what was really changed, to know its echo.
            let now = Instant::now();
            for (path, hash) in wrote {
                if outcome.written.contains(&path) || outcome.edits.iter().any(|(p, _)| *p == path)
                {
                    p.inbox.own.insert(path, (hash, now));
                }
            }
        }
        outcome.errors.extend(overflow);
        delivery(events, Ok(outcome))
    }

    /// Runs a command. What it changed is made only once it returns `Ok`:
    /// an error, a trap or the time limit discards every change it asked for.
    pub fn run(&mut self, id: &str, context: RunContext) -> Result<Outcome, String> {
        let RunContext {
            active,
            open,
            access,
        } = context;
        let open = open
            .into_iter()
            .filter(|note| note.text.len() <= MAX_NOTE)
            .collect();
        if let Some((p, _)) = self.find(id) {
            p.started()?;
        }
        if !self.can_run(id, active.as_deref()) {
            return Err("plugin command is unavailable".into());
        }
        let (p, c) = self.find(id).ok_or("plugin command is not loaded")?;
        arm(&mut p.store, RUN_EPOCHS);
        let host = p.store.data_mut();
        host.clear();
        host.call = Some(Call {
            active: active.clone(),
            open,
            access,
            ..Call::default()
        });
        let result = p
            .instance
            .call_run(&mut p.store, &c.guest_id, active.as_deref());
        let host = p.store.data_mut();
        let call = host.call.take();
        let data_path = host.data_path.clone();
        let mut outcome = Outcome {
            notices: std::mem::take(&mut host.notices),
            ..Outcome::default()
        };
        host.clear();
        match result {
            Ok(answer) => answered(answer, call.as_ref())?,
            Err(error) => {
                p.restart();
                return Err(failure(&error));
            }
        }
        if let Some(call) = call {
            p.conclude(call, &data_path, &mut outcome);
        }
        Ok(outcome)
    }

    /// Every loaded plugin's id with its manifest's name, in the order they
    /// were loaded: for the app to say whose words a notice is.
    pub fn names(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.order.iter())
            .filter_map(|id| Some((id.as_str(), self.plugins.get(id)?.name.as_str())))
    }

    /// The plugin that answers `obsidian://<action>`, if one that is loaded
    /// lists it: the one plugin, since a second that lists an action is not
    /// loaded. No guest is run to answer.
    pub fn link_handler(&self, action: &str) -> Option<LinkHandler> {
        let id = self.actions.get(action)?;
        let p = self.plugins.get(id)?;
        Some(LinkHandler {
            plugin: id.clone(),
            name: p.name.clone(),
            grants: p.permissions.grants(),
        })
    }

    /// Every link action a loaded plugin answers, with its plugin, in the
    /// actions' order: to compare with the next load's
    /// ([`link_takeovers`]).
    pub fn link_owners(&self) -> Vec<LinkOwner> {
        (self.actions.iter())
            .filter_map(|(action, id)| {
                Some(LinkOwner {
                    action: action.clone(),
                    plugin: id.clone(),
                    name: self.plugins.get(id)?.name.clone(),
                })
            })
            .collect()
    }

    /// Whether the link `obsidian://<action>?<params>` could be handed to a
    /// plugin now, and to which: what [`Runtime::handle_link`] checks before
    /// it calls, for the app to check before it asks the person. No guest
    /// is run.
    pub fn check_link(
        &self,
        action: &str,
        params: &[(String, String)],
    ) -> Result<LinkHandler, String> {
        let handler = (self.link_handler(action))
            .ok_or_else(|| format!("no enabled plugin answers obsidian://{}", quoted(action)))?;
        let off = (self.plugins.get(&handler.plugin)).is_some_and(|p| p.links.off);
        if off {
            return Err(format!(
                "its link handler failed {MAX_STRIKES} times in a row; it answers no more links until it is loaded again"
            ));
        }
        checked_params(params)?;
        Ok(handler)
    }

    /// Hands the link `obsidian://<action>?<params>` to the plugin that
    /// lists the action, under a command's time limit and with a command's
    /// host calls, a suggest modal apart; what the handler changed is made
    /// only once it returns `Ok`. The link is somebody else's writing: the
    /// caller has asked the person first, and the parameters are bounded
    /// here ([`MAX_PARAMS`], [`MAX_PARAM_KEY`], [`MAX_PARAMS_BYTES`], no
    /// NUL) and refused past that.
    ///
    /// A handler that traps or runs past its limit is started anew, and
    /// after [`MAX_STRIKES`] such calls in a row it is called for no more
    /// links until the plugin is loaded again: a page that opens links in a
    /// loop costs three time limits, not one for each (how many links run
    /// at all without the person's answer to each is the app's to bound).
    /// One that answers
    /// that many in a row with an error of its own is still called, and
    /// its errors are shown no more: `None` is such an error.
    pub fn handle_link(
        &mut self,
        action: &str,
        params: Vec<(String, String)>,
        context: RunContext,
    ) -> Option<Result<Outcome, String>> {
        let handler = match self.check_link(action, &params) {
            Ok(handler) => handler,
            Err(error) => return Some(Err(error)),
        };
        let p = self.plugins.get_mut(&handler.plugin)?;
        let strike = |p: &mut Loaded, mut message: String| {
            p.links.strikes += 1;
            if p.links.strikes >= MAX_STRIKES {
                p.links.off = true;
                message.push_str("; it answers no more links until it is loaded again");
            }
            message
        };
        if let Err(error) = p.started() {
            return Some(Err(strike(p, error)));
        }
        let Some(handle) = p.protocol else {
            return Some(Err("the plugin is not running".into()));
        };
        let RunContext {
            active,
            open,
            access,
        } = context;
        let open = open
            .into_iter()
            .filter(|note| note.text.len() <= MAX_NOTE)
            .collect();
        arm(&mut p.store, RUN_EPOCHS);
        let host = p.store.data_mut();
        host.clear();
        host.call = Some(Call {
            active,
            open,
            access,
            phase: Phase::Protocol,
            ..Call::default()
        });
        let result = handle.call(&mut p.store, (action.to_string(), params));
        let host = p.store.data_mut();
        let call = host.call.take();
        let data_path = host.data_path.clone();
        let mut outcome = Outcome {
            notices: std::mem::take(&mut host.notices),
            ..Outcome::default()
        };
        host.clear();
        match result.map(|(answer,)| answered(answer, call.as_ref())) {
            Ok(Ok(())) => (p.links.strikes, p.links.errors) = (0, 0),
            Ok(Err(mut error)) => {
                if p.links.muted {
                    return None;
                }
                p.links.errors += 1;
                if p.links.errors >= MAX_STRIKES {
                    p.links.muted = true;
                    error
                        .push_str("; its link errors are not shown again until it is loaded again");
                }
                return Some(Err(error));
            }
            Err(error) => {
                p.restart();
                return Some(Err(strike(p, stopped(&error, "the link's handler"))));
            }
        }
        if let Some(call) = call {
            commit(call, &data_path, &mut outcome);
        }
        Some(Ok(outcome))
    }

    /// Whether a loaded plugin adds rows to menus: whether its component
    /// exports the `menus` interface. Known since it loaded.
    pub fn has_menus(&self, plugin: &str) -> bool {
        self.plugins
            .get(plugin)
            .is_some_and(|p| p.menus_at.is_some())
    }

    /// Whether any loaded plugin is still asked about menus. When none is,
    /// a menu opens without anything being made for them.
    pub fn wants_menus(&self) -> bool {
        self.plugins
            .values()
            .any(|p| p.menus_at.is_some() && !p.menus_off)
    }

    /// The rows the plugins add to a menu opened on `target`, asked of each
    /// plugin that exports `menus` and may read what the menu is on, in the
    /// order they were loaded, each under a check's time limit. A plugin
    /// that traps, runs out of time or answers rows that cannot be drawn adds
    /// none, and is said in `errors`; one that does so three menus in a row
    /// is asked about no more until it is loaded again. Nothing is changed
    /// while they are asked.
    pub fn menu_items(&mut self, target: &Target, context: &RunContext) -> MenuRows {
        let mut rows = MenuRows::default();
        for id in &self.order {
            let Some(p) = self.plugins.get_mut(id) else {
                continue;
            };
            match p.menu_items(target, context) {
                None => {}
                Some(Ok(items)) => {
                    rows.items
                        .extend(items.into_iter().map(|item| PluginMenuItem {
                            plugin: id.clone(),
                            item,
                        }))
                }
                Some(Err(error)) => rows.errors.push(format!("{id}: {error}")),
            }
        }
        rows
    }

    /// A row `plugin` added to the menu opened on `target` was clicked.
    /// Refused unless the plugin's last answer was for that menu and listed
    /// the row enabled; then run as a command is, with `context`.
    pub fn click(
        &mut self,
        plugin: &str,
        target: &Target,
        id: &str,
        context: RunContext,
    ) -> Result<Outcome, String> {
        let p = self
            .plugins
            .get_mut(plugin)
            .ok_or("the plugin is not loaded")?;
        if p.menus_at.is_none() {
            return Err("the plugin adds no menu rows".into());
        }
        let (_, rows) = (p.menu.take())
            .filter(|(asked, _)| asked == target)
            .ok_or("the plugin added no rows to this menu")?;
        let row = (rows.iter().find(|row| row.id == id))
            .ok_or_else(|| format!("the plugin added no menu row {id:?}"))?;
        if row.disabled {
            return Err(format!("menu row {id:?} is disabled"));
        }
        p.started()?;
        let menus = p.menus.clone().ok_or("the plugin is not running")?;
        p.command_call(context, "the menu row", |store| {
            menus.call_click(store, target, id)
        })
    }

    /// An item was chosen from the suggest modal `plugin` opened. Refused
    /// unless that modal is the one open and listed the item; then run as a
    /// command is, with `context`. The modal is closed either way.
    pub fn choose(
        &mut self,
        plugin: &str,
        modal: &str,
        item: &str,
        context: RunContext,
    ) -> Result<Outcome, String> {
        let p = self
            .plugins
            .get_mut(plugin)
            .ok_or("the plugin is not loaded")?;
        let (open, items) = (p.open_suggest.take())
            .filter(|(open, _)| open == modal)
            .ok_or_else(|| format!("the plugin has no suggest modal {modal:?} open"))?;
        if !items.contains(item) {
            return Err(format!("suggest modal {open:?} listed no item {item:?}"));
        }
        p.started()?;
        let handler = (p.suggest_handler.clone()).ok_or("the plugin is not running")?;
        p.command_call(context, "the choice", |store| {
            handler.call_choose(store, modal, item)
        })
    }

    /// The suggest modal `plugin` opened was closed with nothing chosen.
    pub fn close_suggest(&mut self, plugin: &str) {
        if let Some(p) = self.plugins.get_mut(plugin) {
            p.open_suggest = None;
        }
    }

    /// Whether a loaded plugin has a settings tab: whether its component
    /// exports the world's `settings` interface. Known since it loaded; no
    /// guest is run to answer.
    pub fn has_setting_tab(&self, plugin: &str) -> bool {
        self.plugins
            .get(plugin)
            .is_some_and(|p| p.settings_at.is_some())
    }

    /// Every loaded plugin's settings tab, by plugin id. A plugin whose
    /// component exports no `settings` interface has none and is not run.
    pub fn setting_tabs(&mut self, access: Option<Arc<dyn Access>>) -> Vec<SettingTab> {
        let ids: Vec<String> = self.plugins.keys().cloned().collect();
        ids.iter()
            .filter_map(|id| self.setting_tab(id, access.clone()))
            .collect()
    }

    /// One plugin's settings tab as it stands now, asked of the plugin
    /// under a command's time limit: `None` for a plugin that is not
    /// loaded or has no tab. The plugin reads its `data.json` and the
    /// vault as its manifest grants, and can change neither.
    pub fn setting_tab(
        &mut self,
        plugin: &str,
        access: Option<Arc<dyn Access>>,
    ) -> Option<SettingTab> {
        let p = self.plugins.get_mut(plugin)?;
        let settings = p.display(access)?;
        Some(SettingTab {
            plugin: plugin.to_string(),
            name: p.name.clone(),
            keeps_data: p.permissions.plugin_data,
            settings,
        })
    }

    /// Tells a plugin that a control of its settings tab was used. The row
    /// is looked up in the tab the plugin last displayed (asked for now if
    /// it never was), and a row that is missing or disabled, or a value its
    /// control cannot hold, is refused before the plugin hears of it. The
    /// call then runs under a command's time limit: what it saved to
    /// `data.json` is written only once it returns `Ok`, and a trap or the
    /// limit starts the plugin again. It reads the vault as the manifest
    /// grants, from the files, and changes none of them.
    pub fn change_setting(
        &mut self,
        plugin: &str,
        id: &str,
        value: Value,
        access: Option<Arc<dyn Access>>,
    ) -> Result<Outcome, String> {
        let p = self
            .plugins
            .get_mut(plugin)
            .ok_or("the plugin is not loaded")?;
        if p.settings_at.is_none() {
            return Err("the plugin has no settings tab".into());
        }
        p.started()?;
        if p.tab.is_empty() {
            p.display(access.clone()).transpose()?;
        }
        let tab = p.settings.clone().ok_or("the plugin is not running")?;
        let setting = p
            .tab
            .iter()
            .find(|s| has_control(s) && s.id == id)
            .ok_or_else(|| format!("the plugin displays no setting {id:?}"))?;
        if setting.disabled {
            return Err(format!("setting {id:?} is disabled"));
        }
        let value = checked_value(setting, value).map_err(|e| format!("setting {id:?}: {e}"))?;
        arm(&mut p.store, RUN_EPOCHS);
        let host = p.store.data_mut();
        host.clear();
        host.call = Some(Call {
            access,
            phase: Phase::Change,
            ..Call::default()
        });
        let result = tab.call_change(&mut p.store, id, &value);
        // The rows may depend on what just changed: the next change is
        // checked against a tab displayed after this one.
        p.tab.clear();
        let host = p.store.data_mut();
        let call = host.call.take();
        let data_path = host.data_path.clone();
        let mut outcome = Outcome {
            notices: std::mem::take(&mut host.notices),
            ..Outcome::default()
        };
        host.clear();
        match result {
            Ok(answer) => answer.map_err(message)?,
            Err(error) => {
                p.restart();
                return Err(stopped(&error, "the setting's change"));
            }
        }
        if let Some(call) = call {
            commit(call, &data_path, &mut outcome);
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How often this thread listed a `plugins` folder.
        pub(super) static LISTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_folder_is_the_plugins_only_by_its_id_to_the_letter() {
        let among = |names: &[&str], id: &str| {
            Folders(names.iter().map(|n| n.to_string()).collect()).has(id)
        };
        assert!(among(&["other", "test-guest"], "test-guest").is_ok());
        assert!(among(&["TEST-guest", "test-guest"], "test-guest").is_ok());
        assert!(among(&["TEST-guest"], "test-guest")
            .unwrap_err()
            .contains("TEST-guest"));
        // A Kelvin sign is a k to a disk that ignores case, not to ASCII.
        assert!(among(&["tes\u{212a}"], "tesk").is_err());
        assert!(among(&[], "test-guest").is_err());
    }

    /// The folder is a received vault's, with as many plugins in it as
    /// somebody liked: it is listed once, not for each.
    #[test]
    fn however_many_plugins_there_are_their_folder_is_listed_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut ids = Vec::new();
        for n in 0..200 {
            let id = format!("p{n}");
            let folder = dir.path().join(".obsidian/plugins").join(&id);
            std::fs::create_dir_all(&folder).unwrap();
            let manifest = format!(r#"{{"id":"{id}","name":"n","scoria":{{"apiVersion":1}}}}"#);
            std::fs::write(folder.join("manifest.json"), manifest).unwrap();
            ids.push(id);
        }
        let vault = Vault::open(dir.path()).unwrap();
        LISTED.set(0);
        assert_eq!(installed(&vault, &ids).len(), 200);
        assert_eq!(LISTED.get(), 1);
        assert_eq!(Enabled::read(&vault, &ids).plugins().count(), MAX_ENABLED);
        assert_eq!(LISTED.get(), 2);
    }

    use scoria::plugin::vault::Host as _;

    fn permissions(read_active: bool, write_active: bool, vault: bool) -> Permissions {
        Permissions {
            api_version: 1,
            read_active_note: read_active,
            write_active_note: write_active,
            read_vault: vault,
            write_vault: vault,
            plugin_data: false,
            events: Vec::new(),
            protocol_handlers: Vec::new(),
        }
    }

    fn running(host: &mut Host, editable: bool) {
        host.call = Some(Call {
            active: Some("Note.md".into()),
            open: vec![OpenNote {
                path: "Note.md".into(),
                text: "hello".into(),
                editable,
            }],
            ..Call::default()
        });
    }

    #[test]
    fn command_ids_match_the_sdk_contract() {
        assert_eq!(
            command_id("example-plugin", "count-words"),
            "example-plugin:count-words"
        );
        assert!(!Runtime::default().contains_command("example-plugin:count-words"));
    }
    /// The toggle's words for a plugin with events and a settings tab. The
    /// tab asks for nothing: what it keeps is `pluginData`'s, and a plugin
    /// without that grant has a tab that keeps nothing.
    #[test]
    fn the_grants_of_a_plugin_with_events_and_a_tab() {
        let both = Permissions {
            plugin_data: true,
            events: vec!["create".into(), "resolved".into()],
            ..permissions(false, false, true)
        };
        assert_eq!(
            both.grants(),
            [
                "read the vault",
                "edit the vault",
                "keep its settings",
                "run when files change"
            ]
        );
        let active = Permissions {
            events: vec!["modify".into()],
            ..permissions(true, false, false)
        };
        assert_eq!(
            active.grants(),
            ["read the active note", "run when the active note changes"]
        );
        let manifest: ManifestFile = serde_json::from_str(
            r#"{"id":"p","name":"P","scoria":{"apiVersion":1,"pluginData":true,"readVault":true,"events":["delete"]}}"#,
        )
        .unwrap();
        assert_eq!(
            manifest.scoria.grants(),
            [
                "read the vault",
                "keep its settings",
                "run when files change"
            ]
        );
        // The workspace's events are said in words of their own, beside the
        // vault's or alone.
        let leaves = Permissions {
            events: vec!["modify".into(), "file-open".into()],
            ..permissions(true, false, false)
        };
        assert_eq!(
            leaves.grants(),
            [
                "read the active note",
                "run when the active note changes",
                "run when you switch tabs or files"
            ]
        );
        let leaves = Permissions {
            events: vec!["active-leaf-change".into()],
            ..permissions(false, false, true)
        };
        assert_eq!(
            leaves.grants(),
            [
                "read the vault",
                "edit the vault",
                "run when you switch tabs or files"
            ]
        );
        // Links are said last, with the asking that goes with them, whatever
        // else is granted; they need no other grant.
        let links: ManifestFile = serde_json::from_str(
            r#"{"id":"p","name":"P","scoria":{"apiVersion":1,"writeVault":true,"protocolHandlers":["clip"]}}"#,
        )
        .unwrap();
        assert_eq!(
            links.scoria.grants(),
            [
                "edit the vault",
                "be started by links from web pages and other programs, after asking you"
            ]
        );
        // A tab is not a key of the manifest: the export says it.
        assert!(serde_json::from_str::<ManifestFile>(
            r#"{"id":"p","name":"P","scoria":{"apiVersion":1,"settings":true}}"#
        )
        .is_err());
    }
    #[test]
    fn memories_and_tables_are_counted_together() {
        const MIB: usize = 1024 * 1024;
        let mut limits = Limits::default();
        assert!(limits.memory_growing(0, 20 * MIB, None).unwrap());
        assert!(!limits.memory_growing(0, 13 * MIB, None).unwrap());
        // What was refused, for the total or a maximum, is not counted.
        assert!(!limits.memory_growing(0, 2 * MIB, Some(MIB)).unwrap());
        assert!(limits.memory_growing(20 * MIB, 32 * MIB - 1, None).unwrap());
        assert!(!limits.table_growing(0, 1, None).unwrap());
        let mut limits = Limits::default();
        assert!(!limits.table_growing(0, MAX_TABLE + 1, None).unwrap());
        assert!(!limits.table_growing(0, 2, Some(1)).unwrap());
        assert!(limits.table_growing(0, MAX_TABLE, None).unwrap());
        assert!(!limits.memory_growing(0, MAX_MEMORY, None).unwrap());
        let left = MAX_MEMORY - MAX_TABLE * size_of::<usize>();
        assert!(limits.memory_growing(0, left, None).unwrap());
    }
    #[test]
    fn the_code_blocks_longest_unused_make_room() {
        let key = |n: usize| ("l".to_string(), String::new(), n.to_string());
        let text = |bytes: usize| Ok("x".repeat(bytes));
        let half = MAX_PROCESSED_BYTES / 2 - 2;
        let mut blocks = Blocks::default();
        blocks.keep(key(1), text(half));
        blocks.keep(key(2), text(half));
        assert_eq!(blocks.bytes, MAX_PROCESSED_BYTES);
        // The first is used, so the second is the one to go.
        assert!(blocks.get(&key(1)).is_some());
        blocks.keep(key(3), text(1));
        assert!(blocks.get(&key(2)).is_none());
        assert!(blocks.get(&key(1)).is_some() && blocks.get(&key(3)).is_some());
        assert_eq!(blocks.bytes, half + 5);
        // One that could never fit is not kept, and drops nothing.
        blocks.keep(key(4), text(MAX_PROCESSED_BYTES));
        assert_eq!(blocks.kept.len(), 2);
        for n in 100..100 + 2 * MAX_PROCESSED {
            blocks.keep(key(n), text(1));
        }
        assert_eq!(blocks.kept.len(), MAX_PROCESSED);
        assert!(blocks.get(&key(99 + 2 * MAX_PROCESSED)).is_some());
        let sizes: usize = blocks.kept.values().map(|block| block.size).sum();
        assert_eq!(blocks.bytes, sizes);
    }
    /// The total counts each file once, its new text and its old, and a file
    /// changed again by its last text.
    #[test]
    fn the_changes_of_a_call_are_counted_as_they_are_held() {
        let change = |path: &str, text: usize, disk: usize| Change {
            path: path.into(),
            text: "x".repeat(text),
            disk: Some("y".repeat(disk).into()),
        };
        let mut call = Call::default();
        let half = MAX_STAGED / 2;
        call.stage(change("a", half, 10)).unwrap();
        call.stage(change("a", 5, 10)).unwrap();
        call.stage(change("b", half, half - 15)).unwrap();
        assert_eq!(call.staged, MAX_STAGED);
        assert!(answered(Ok(()), Some(&call)).is_ok());
        assert_eq!(call.stage(change("c", 1, 0)), Err(too_many_changes()));
        assert!(call.changes.is_empty());
        assert_eq!(answered(Ok(()), Some(&call)), Err(too_many_changes()));
        assert_eq!(answered(Err("own".into()), Some(&call)), Err("own".into()));
    }
    #[test]
    fn epoch_ticker_can_start_and_stop() {
        let engine = engine().unwrap();
        let ticker = EpochTicker::start(&engine).unwrap();
        drop(ticker);
    }
    #[test]
    fn active_note_only_and_permissions() {
        let mut host = Host::new(permissions(true, true, false));
        assert!(host.read("Note.md".into()).is_err());
        running(&mut host, false);
        assert_eq!(host.read("Note.md".into()).unwrap(), "hello");
        assert!(host.read("../secret".into()).is_err());
        assert!(host.modify("Note.md".into(), "new".into()).is_err());
        running(&mut host, true);
        assert!(host.modify("other.md".into(), "new".into()).is_err());
        host.modify("Note.md".into(), "new".into()).unwrap();
        assert_eq!(host.read("Note.md".into()).unwrap(), "new");
        host.clear();
        assert!(host.read("Note.md".into()).is_err());
    }
    #[test]
    fn rejects_unsafe_ids_and_undeclared_capabilities() {
        for id in ["", "..", "a/b", "a\\b", "a:b"] {
            assert!(!valid_id(id));
        }
        assert!(valid_id("word-count"));
        let mut host = Host::new(permissions(false, false, false));
        running(&mut host, true);
        assert!(host.read("Note.md".into()).is_err());
        assert!(host.modify("Note.md".into(), "new".into()).is_err());
    }
    #[test]
    fn the_cache_key_changes_with_the_component() {
        let engine = engine().unwrap();
        let a = cache_key(&engine, b"one");
        assert_eq!(a.len(), 64);
        assert_eq!(a, cache_key(&engine, b"one"));
        assert_ne!(a, cache_key(&engine, b"two"));
        // Code that is not what its digest says is never deserialized.
        assert!(from_cache(&engine, b"short").is_none());
        assert!(from_cache(&engine, &[0; 40]).is_none());
    }
    #[test]
    fn an_action_is_what_a_link_can_name_without_escapes() {
        for action in ["clip", "a", "0day", "word-count_2", &"a".repeat(64)] {
            assert!(valid_action(action), "{action}");
        }
        let long = "a".repeat(65);
        for action in [
            "", "Clip", "a b", "a.b", "a/b", "a%20b", "_a", "-a", "é", &long,
        ] {
            assert!(!valid_action(action), "{action}");
        }
        // No reserved action is one a manifest could not otherwise list:
        // each is refused for being Obsidian's, not for its spelling.
        for action in RESERVED_ACTIONS {
            assert!(valid_action(action), "{action}");
        }
    }
    #[test]
    fn a_fence_language_is_one_word() {
        for language in ["chart", "c++", "dataview-js", "日本"] {
            assert!(valid_language(language), "{language}");
        }
        for language in ["", "two words", "tab\there", "a`b", &"x".repeat(65)] {
            assert!(!valid_language(language), "{language}");
        }
    }
    fn setting(id: &str, control: Control) -> Setting {
        Setting {
            id: id.into(),
            name: "Name".into(),
            desc: String::new(),
            heading: false,
            disabled: false,
            control,
        }
    }
    fn slider(min: f64, max: f64, step: f64) -> Control {
        Control::Slider(settings::SliderComponent {
            min,
            max,
            step,
            value: min,
        })
    }
    fn dropdown(values: &[&str]) -> Control {
        Control::Dropdown(settings::DropdownComponent {
            options: values
                .iter()
                .map(|v| settings::DropdownOption {
                    value: v.to_string(),
                    display: v.to_uppercase(),
                })
                .collect(),
            value: String::new(),
        })
    }
    #[test]
    fn a_settings_tab_is_checked_row_by_row() {
        let heading = Setting {
            heading: true,
            ..setting("", Control::None)
        };
        let fine = vec![
            heading.clone(),
            setting("", Control::None),
            setting("on", Control::Toggle(true)),
            setting("pick", dropdown(&["a", "b"])),
            setting("size", slider(0.0, 1.0, 0.1)),
            // A heading's id is nobody's, so it clashes with none.
            Setting {
                id: "on".into(),
                ..heading.clone()
            },
        ];
        assert_eq!(checked_settings(fine.clone()), Ok(fine));
        let button = |text: &str| {
            Control::Button(settings::ButtonComponent {
                text: text.into(),
                cta: false,
                warning: false,
            })
        };
        let wrong = [
            (vec![setting("", Control::Toggle(true))], "needs an id"),
            (vec![setting("a b", Control::Toggle(true))], "needs an id"),
            (
                vec![
                    setting("on", Control::Toggle(true)),
                    setting("on", Control::Toggle(false)),
                ],
                "used twice",
            ),
            (vec![setting("pick", dropdown(&[]))], "1 to 256 options"),
            (vec![setting("pick", dropdown(&["a", "a"]))], "listed twice"),
            (vec![setting("size", slider(1.0, 1.0, 0.1))], "min < max"),
            (vec![setting("size", slider(0.0, 1.0, 0.0))], "min < max"),
            (vec![setting("size", slider(0.0, 1e9, 1.0))], "steps"),
            (
                vec![setting("size", slider(0.0, f64::NAN, 1.0))],
                "min < max",
            ),
            (vec![setting("go", button(" "))], "needs a text"),
            (
                vec![Setting {
                    name: "x".repeat(MAX_SETTING_NAME + 1),
                    ..heading.clone()
                }],
                "too long",
            ),
            (vec![heading; MAX_SETTINGS + 1], "more than 256"),
        ];
        for (rows, why) in wrong {
            let error = checked_settings(rows).expect_err(why);
            assert!(error.contains(why), "{error}");
        }
    }
    #[test]
    fn a_slider_value_lands_on_a_step_within_the_limits() {
        let Control::Slider(s) = slider(1.0, 10.0, 2.5) else {
            unreachable!()
        };
        assert_eq!(slider_step(&s, 1.0), 1.0);
        assert_eq!(slider_step(&s, 4.9), 6.0);
        assert_eq!(slider_step(&s, 9.9), 10.0);
        assert_eq!(slider_step(&s, 99.0), 10.0);
    }
    fn menu_item(id: &str, title: &str, icon: &str, section: &str) -> MenuItem {
        MenuItem {
            id: id.into(),
            title: title.into(),
            icon: icon.into(),
            section: section.into(),
            disabled: false,
            checked: false,
        }
    }
    #[test]
    fn menu_rows_are_checked_row_by_row() {
        let fine = vec![
            menu_item("a", "A", "", ""),
            menu_item("b", "B", "file-plus", "action"),
            menu_item("c", "C", "x", "view.linked_2"),
        ];
        assert_eq!(checked_menu_items(fine.clone()), Ok(fine));
        let wrong = [
            (vec![menu_item("", "A", "", "")], "needs an id"),
            (
                vec![menu_item("a", "A", "", ""), menu_item("a", "B", "", "")],
                "used twice",
            ),
            (vec![menu_item("a", " ", "", "")], "a title is one line"),
            (vec![menu_item("a", "A\nB", "", "")], "a title is one line"),
            (
                vec![menu_item("a", &"x".repeat(MAX_MENU_TITLE + 1), "", "")],
                "a title is one line",
            ),
            (vec![menu_item("a", "A", "File", "")], "Lucide icon"),
            (vec![menu_item("a", "A", "../x", "")], "Lucide icon"),
            (vec![menu_item("a", "A", "", "a b")], "section"),
            (vec![menu_item("a", "A", "", ""); 17], "more than 16"),
        ];
        for (rows, why) in wrong {
            let error = checked_menu_items(rows).expect_err(why);
            assert!(error.contains(why), "{error}");
        }
    }
    /// A refused name is quoted in the notice, not copied whole into it.
    #[test]
    fn what_a_plugin_said_is_cut_before_it_is_repeated() {
        let long = "\u{1}é".repeat(100_000);
        let refused = [
            checked_menu_items(vec![menu_item("a", "A", &long, "")]).unwrap_err(),
            checked_menu_items(vec![menu_item("a", "A", "", &long)]).unwrap_err(),
            checked_settings(vec![setting(&long, Control::Toggle(true))]).unwrap_err(),
        ];
        for error in refused {
            assert!(error.len() < 1024, "{}", error.len());
        }
        assert_eq!(quoted("a b"), "\"a b\"");
        assert_eq!(message("no".into()), "no");
        let cut = message("é".repeat(MAX_MESSAGE));
        assert_eq!(cut.len(), MAX_MESSAGE + '…'.len_utf8());
        // Not on a character's boundary: cut before it.
        assert!(message(format!("a{}", "é".repeat(MAX_MESSAGE))).ends_with("é…"));
    }
    #[test]
    fn a_suggest_modal_is_checked_and_opened_by_a_command_only() {
        use suggest::Suggestion;
        let modal = |items: &[(&str, &str)]| SuggestModal {
            id: "m".into(),
            placeholder: "Pick".into(),
            empty_state_text: String::new(),
            items: items
                .iter()
                .map(|(id, text)| Suggestion {
                    id: id.to_string(),
                    text: text.to_string(),
                })
                .collect(),
        };
        assert!(checked_suggest(modal(&[("a", "A"), ("b", "B")])).is_ok());
        for (items, why) in [
            (&[("a", "A"), ("a", "B")][..], "listed twice"),
            (&[("", "A")][..], "id is one line"),
            (&[("a", "")][..], "text is one line"),
            (&[("a", "A\tB")][..], "text is one line"),
        ] {
            let error = checked_suggest(modal(items)).expect_err(why);
            assert!(error.contains(why), "{error}");
        }
        let bad_id = SuggestModal {
            id: "a b".into(),
            ..modal(&[])
        };
        assert!(checked_suggest(bad_id).is_err());
        use suggest_world::scoria::plugin::suggest::Host as _;
        let mut host = Host::new(permissions(false, false, false));
        running(&mut host, true);
        // Without the export there is nobody to tell the choice.
        let error = host.open(modal(&[])).unwrap_err();
        assert!(error.contains("does not export"), "{error}");
        host.can_suggest = true;
        host.open(modal(&[])).unwrap();
        assert!(host.open(modal(&[])).is_err());
        let phases = [
            Phase::Events,
            Phase::Protocol,
            Phase::Display,
            Phase::Change,
            Phase::Menu,
        ];
        for phase in phases {
            running(&mut host, true);
            host.call.as_mut().unwrap().phase = phase;
            assert!(host.open(modal(&[])).is_err());
        }
    }
    #[test]
    fn the_vault_grant_reaches_no_vault_when_none_is_open() {
        let mut host = Host::new(permissions(false, false, true));
        running(&mut host, true);
        // The open note is read from its editor; anything else needs a vault.
        assert_eq!(host.read("Note.md".into()).unwrap(), "hello");
        assert!(host
            .read("Other.md".into())
            .unwrap_err()
            .contains("no vault"));
        assert!(host.modify("Other.md".into(), "x".into()).is_err());
    }
    #[test]
    fn a_file_that_changed_while_the_command_ran_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Other.md"), "before\n").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut host = Host::new(permissions(false, false, true));
        host.call = Some(Call {
            access: Some(Arc::new(vault)),
            ..Call::default()
        });
        host.modify("Other.md".into(), "mine\n".into()).unwrap();
        std::fs::write(dir.path().join("Other.md"), "theirs\n").unwrap();
        let mut outcome = Outcome::default();
        commit(host.call.take().unwrap(), "", &mut outcome);
        assert!(outcome.written.is_empty());
        assert!(outcome.errors[0].contains("changed on disk"), "{outcome:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Other.md")).unwrap(),
            "theirs\n"
        );
    }
}
