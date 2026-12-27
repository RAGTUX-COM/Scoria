//! What Scoria reads of a repository's configuration itself. It is read
//! before anybody has said that Git may run in the vault, so no Git is asked:
//! the file is parsed here, for the one key that is Scoria's own.

use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

/// A configuration file longer than this is not read.
const MOST: u64 = 1 << 20;

/// `scoria.autoSyncMinutes` of the repository's own configuration, as
/// `git config --local` finds it (which follows no `include`). An absent,
/// disabled or invalid setting yields no interval. Starts no process.
pub fn auto_sync_interval(root: &Path) -> Option<Duration> {
    let config = read(&git_folder(root)?.join("config"))?;
    let minutes: u32 = value(&config, "scoria", "autosyncminutes")?.parse().ok()?;
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

/// The folder with the repository's `config`: `.git`, or for a linked
/// worktree the one that its `.git` file leads to.
fn git_folder(root: &Path) -> Option<PathBuf> {
    let git = root.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let text = read(&git)?;
    let linked = follow(root, text.strip_prefix("gitdir:")?)?;
    match read(&linked.join("commondir")) {
        Some(common) => follow(&linked, &common),
        None => Some(linked),
    }
}

/// The path a file of Git's holds, from `base`. Not one on another machine:
/// on Windows, only looking there sends that machine the person's sign-in.
fn follow(base: &Path, written: &str) -> Option<PathBuf> {
    let path = base.join(written.trim());
    let elsewhere = |path: &Path| {
        matches!(path.components().next(), Some(Component::Prefix(p))
            if !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    };
    (!elsewhere(&path) || elsewhere(base)).then_some(path)
}

/// A file's text; nothing for one that is no plain file, is too long or is
/// not text.
fn read(file: &Path) -> Option<String> {
    String::from_utf8(scoria_vault::read_at_most(file, MOST).ok()?).ok()
}

/// The last value of `section.key` (both in lower case) in a configuration
/// file, by Git's rules for one: `[section]` without a subsection, `#` and
/// `;` comments, quotes, escapes, and a line continued by a backslash.
fn value(config: &str, section: &str, key: &str) -> Option<String> {
    let config = config.strip_prefix('\u{feff}').unwrap_or(config);
    let mut rest = config.chars().peekable();
    let (mut here, mut found) = (false, None);
    while let Some(c) = rest.next() {
        match c {
            c if c.is_whitespace() => {}
            '#' | ';' => while rest.next().is_some_and(|c| c != '\n') {},
            '[' => {
                let (mut name, mut quoted) = (String::new(), false);
                while let Some(c) = rest.next() {
                    match c {
                        '\\' if quoted => name.extend(rest.next()),
                        '"' => {
                            quoted = !quoted;
                            name.push(c);
                        }
                        ']' if !quoted => break,
                        _ => name.push(c),
                    }
                }
                here = name.eq_ignore_ascii_case(section);
            }
            first => {
                let mut name = String::from(first);
                while let Some(c) = rest.next_if(|c| *c != '=' && *c != '\n') {
                    name.push(c);
                }
                let written = if rest.next() == Some('=') {
                    value_of_line(&mut rest)
                } else {
                    String::new()
                };
                if here && name.trim().eq_ignore_ascii_case(key) {
                    found = Some(written);
                }
            }
        }
    }
    found
}

/// What stands after the `=`, to the end of the line, which is taken too.
fn value_of_line(rest: &mut impl Iterator<Item = char>) -> String {
    let (mut out, mut quoted) = (String::new(), false);
    // Up to where `out` is kept whatever follows: past the last character
    // that is no plain space.
    let mut kept = 0;
    while let Some(c) = rest.next() {
        match c {
            '\n' => break,
            '#' | ';' if !quoted => {
                while rest.next().is_some_and(|c| c != '\n') {}
                break;
            }
            '"' => {
                quoted = !quoted;
                kept = out.len();
            }
            '\\' => {
                match rest.next() {
                    Some('\r') => {
                        rest.next();
                        continue;
                    }
                    Some('\n') | None => continue,
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c) => out.push(c),
                }
                kept = out.len();
            }
            c if c.is_whitespace() && !quoted => {
                if !out.is_empty() {
                    out.push(c);
                }
            }
            c => {
                out.push(c);
                kept = out.len();
            }
        }
    }
    out.truncate(kept);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(config: &str) -> Option<String> {
        value(config, "scoria", "autosyncminutes")
    }

    #[test]
    fn the_key_is_found_where_git_finds_it() {
        for (config, expected) in [
            ("[scoria]\n\tautoSyncMinutes = 15\n", Some("15")),
            ("\u{feff}[Scoria]\r\nAUTOSYNCMINUTES=15\r\n", Some("15")),
            ("[scoria] autoSyncMinutes = 15 ; often", Some("15")),
            ("[scoria]\nautoSyncMinutes = \"1\"5 # x", Some("15")),
            ("[scoria]\nautoSyncMinutes = 1\\\n5\n", Some("15")),
            (
                "[scoria]\nautoSyncMinutes = 5\nautoSyncMinutes = 15\n",
                Some("15"),
            ),
            (
                "[scoria]\nautoSyncMinutes = 15\n[core]\nautoSyncMinutes = 3\n",
                Some("15"),
            ),
            (
                "[scoria]\nautoSyncMinutes = 15\n[scoria \"x\"]\nautoSyncMinutes = 3\n",
                Some("15"),
            ),
            ("[a \"]\\\"[scoria]\"]\nautoSyncMinutes = 3\n", None),
            ("# [scoria]\n; [scoria]\nautoSyncMinutes = 3\n", None),
            ("[scoria]\n# autoSyncMinutes = 3\n", None),
            ("[core]\nx = \"[scoria]\\n\"\nautoSyncMinutes = 3\n", None),
            ("[scoria]\nautoSyncMinutes\n", Some("")),
            ("[scoria", None),
            ("", None),
        ] {
            assert_eq!(minutes(config).as_deref(), expected, "{config:?}");
        }
    }

    #[test]
    fn a_vault_that_is_no_repository_has_no_interval() {
        let dir = tempfile::tempdir().expect("a temp dir");
        assert_eq!(auto_sync_interval(dir.path()), None);
        std::fs::write(dir.path().join(".git"), "gitdir: nowhere\n").expect("a file");
        assert_eq!(auto_sync_interval(dir.path()), None);
    }

    /// A received vault can lead each file read here to one that says it is
    /// empty and never ends. Opening the vault read it until memory ran out.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_without_an_end_is_not_read() {
        let endless = "/proc/self/pagemap";
        let link = |at: PathBuf| std::os::unix::fs::symlink(endless, at).expect("a link");
        let dir = tempfile::tempdir().expect("a temp dir");
        for name in ["config", "file", "common", "linked"] {
            std::fs::create_dir(dir.path().join(name)).expect("a folder");
        }
        std::fs::create_dir(dir.path().join("config/.git")).expect("a folder");
        link(dir.path().join("config/.git/config"));
        link(dir.path().join("file/.git"));
        std::fs::write(dir.path().join("common/.git"), "gitdir: ../linked\n").expect("a file");
        link(dir.path().join("linked/commondir"));
        for vault in ["config", "file", "common"] {
            assert_eq!(auto_sync_interval(&dir.path().join(vault)), None, "{vault}");
        }
    }
}
