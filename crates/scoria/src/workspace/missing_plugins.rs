//! An enabled community plugin that is no longer in the vault. Obsidian
//! lists a Scoria plugin as an installed plugin of its own, and its
//! Uninstall deletes the folder with everything in it; Scoria's enabled
//! list, which Obsidian does not know, goes on naming the id
//! (`docs/scoria/Plugin SDK.md`, "Beside Obsidian"). That is nobody's
//! error, so it is not reported as one at every open: it is said once, and
//! Settings > Community plugins lists the id as missing with the toggle
//! that takes it off the list.
//!
//! Which ids were said is kept for this machine in the vault's window file
//! (`window/<vault id>.json` under Scoria's configuration folder, see
//! [`crate::zoom::window_file`]), never in the vault: writing the enabled
//! list, or anything beside it, because a folder went away would be a
//! write the person did not ask for.

use super::*;

/// The window file's key: the ids already said to be missing.
const KEY: &str = "missing-plugins-said";
/// How many ids one notice names; the rest are counted.
const NAMED: usize = 5;

/// The ids of `missing` not said yet.
fn unsaid(missing: &[String], said: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in missing {
        if !said.contains(id) && !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// What is said of `ids`, none of them said before.
fn notice(ids: &[String]) -> Option<String> {
    let named = ids
        .iter()
        .take(NAMED)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let rest = ids.len().saturating_sub(NAMED);
    let more = if rest > 0 {
        format!(" and {rest} more")
    } else {
        String::new()
    };
    let what = match ids.len() {
        0 => return None,
        1 => format!("The community plugin {named} is enabled but is no longer in this vault"),
        _ => format!(
            "The community plugins {named}{more} are enabled but are no longer in this vault"
        ),
    };
    Some(format!(
        "{what}. Settings > Community plugins can take {} off the list.",
        if ids.len() == 1 { "it" } else { "them" }
    ))
}

fn read_said(path: &Path) -> Vec<String> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| serde_json::from_value(v.get(KEY)?.clone()).ok())
        .unwrap_or_default()
}

/// Keeps `ids` as the ones said, with every other key the file holds. No
/// ids, no key; a failure to write costs the notice being said again.
fn write_said(path: &Path, ids: &[String]) {
    let mut json = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    if ids.is_empty() {
        if let Some(map) = json.as_object_mut() {
            map.remove(KEY);
        }
    } else {
        json[KEY] = serde_json::json!(ids);
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, json.to_string());
}

/// The notice for `missing`, if any of it is new, and the file brought up
/// to date: the ids said are exactly the ones missing now, so one that
/// comes back and goes again is said again.
fn say_once(file: Option<&Path>, missing: &[String]) -> Option<String> {
    let said = file.map(read_said).unwrap_or_default();
    let mut now: Vec<String> = Vec::new();
    for id in missing {
        if !now.contains(id) {
            now.push(id.clone());
        }
    }
    if let Some(file) = file.filter(|_| now != said) {
        write_said(file, &now);
    }
    notice(&unsaid(missing, &said))
}

impl Workspace {
    /// Says which enabled plugins are gone, the first time each is.
    pub(super) fn say_missing_plugins(
        &mut self,
        root: &Path,
        missing: &[String],
        cx: &mut Context<Self>,
    ) {
        let file = crate::zoom::window_file(root);
        if let Some(text) = say_once(file.as_deref(), missing) {
            self.report(text, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_gone_plugin_is_said_in_plain_words() {
        assert_eq!(notice(&[]), None);
        assert_eq!(
            notice(&ids(&["clipper"])).unwrap(),
            "The community plugin clipper is enabled but is no longer in this vault. \
             Settings > Community plugins can take it off the list."
        );
        assert_eq!(
            notice(&ids(&["a", "b", "c", "d", "e", "f", "g"])).unwrap(),
            "The community plugins a, b, c, d, e and 2 more are enabled but are no longer in \
             this vault. Settings > Community plugins can take them off the list."
        );
    }

    #[test]
    fn a_gone_plugin_is_said_once_and_again_only_if_it_went_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("window/abc.json");
        // Another key of the file is another's: the zoom.
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"zoom":1}"#).unwrap();
        // Nothing missing: nothing said, nothing written.
        assert_eq!(say_once(Some(&file), &[]), None);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"zoom":1}"#);
        // The first open after the folder went says so; the next do not.
        let gone = ids(&["ghost", "ghost"]);
        assert!(say_once(Some(&file), &gone)
            .unwrap()
            .contains("plugin ghost is"));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            r#"{"zoom":1,"missing-plugins-said":["ghost"]}"#
        );
        let written = std::fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(say_once(Some(&file), &gone), None);
        assert_eq!(say_once(Some(&file), &gone), None);
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            written
        );
        // A second one going is said alone.
        let two = ids(&["ghost", "other"]);
        let text = say_once(Some(&file), &two).unwrap();
        assert!(
            text.contains("plugin other is") && !text.contains("ghost"),
            "{text}"
        );
        // Taken off the list, or installed again: forgotten, the key with it.
        assert_eq!(say_once(Some(&file), &[]), None);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"zoom":1}"#);
        // And gone once more is news once more.
        assert!(say_once(Some(&file), &ids(&["ghost"])).is_some());
        // With nowhere to keep it, it is said rather than swallowed.
        assert!(say_once(None, &ids(&["ghost"])).is_some());
        assert!(say_once(None, &ids(&["ghost"])).is_some());
    }
}
