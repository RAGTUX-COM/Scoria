//! Hidden files and folders: the two switches of issue #64.
//!
//! Obsidian leaves out every file and folder whose name starts with a dot.
//! Scoria does too until a vault says otherwise, in a file of its own,
//! `.obsidian/scoria-hidden-files.json`, beside `scoria-community-plugins.json`
//! and never in a key of Obsidian's files:
//!
//! ```json
//! { "show": true, "index": false }
//! ```
//!
//! *show* lists them in the Files view; *index* puts them in search,
//! backlinks, the graph and the quick switcher. Neither brings in `.git`,
//! `.trash` or the config directory, and a path that Excluded files
//! (`userIgnoreFilters`) names stays out whatever the switches say.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file's name under the config directory.
pub const HIDDEN_FILES_CONFIG: &str = "scoria-hidden-files.json";

/// The two switches; both off is Obsidian's behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HiddenFiles {
    /// List hidden files and folders in the Files view.
    pub show: bool,
    /// Index them: search, backlinks, graph, quick switcher.
    pub index: bool,
    /// Keys this version does not know.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl HiddenFiles {
    /// Whether either switch is on.
    pub fn any(&self) -> bool {
        self.show || self.index
    }
}

/// Which list of the vault a scanned file goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// [`crate::Vault::files`]: indexed.
    Files,
    /// Shown in the Files view only.
    ShownOnly,
}

/// Whether a vault-relative path has a component that starts with a dot.
pub fn is_hidden_path(rel: &str) -> bool {
    rel.split('/').any(|part| part.starts_with('.'))
}
