//! Repositories inside the vault's own: a folder somebody sent that has a
//! `.git`, a clone kept among the notes, a submodule. Git run in the vault
//! starts Git in them as well, with their configuration, and the yes for
//! the vault was not about them. So a commit leaves them out.

use crate::{git, git_or, Permit};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// The most characters of paths handed to one Git: a command line is 32,767
/// on Windows.
const MOST: usize = 16_000;

/// The folders below the vault's root that Git takes for repositories, as
/// paths from there, in order. Not those the vault ignores: no commit takes
/// them in, and Git fails a commit told to leave them out.
pub(crate) fn find(permit: &Permit) -> Result<Vec<PathBuf>, String> {
    let root = &permit.folder;
    let mut found = below(root);
    // Ones an earlier commit took in, by the name the index has for them,
    // which on a disk that ignores case need not be the folder's.
    for entry in git(permit, &["ls-files", "--stage", "-z"])?.split('\0') {
        let link = entry
            .strip_prefix("160000 ")
            .and_then(|e| e.split_once('\t'));
        if let Some((_, path)) = link {
            if is_repository(&root.join(path)) {
                found.push(path.into());
            }
        }
    }
    found.sort();
    found.dedup();
    without_ignored(permit, found)
}

/// Whether Git would enter `folder`: it has a `.git`, of whatever kind.
fn is_repository(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join(".git")).is_ok()
}

fn below(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut left = vec![PathBuf::new()];
    while let Some(folder) = left.pop() {
        // What cannot be listed here cannot be listed by Git.
        let Ok(entries) = std::fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            // Git does not go through a link either.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let path = folder.join(entry.file_name());
            if path == Path::new(".git") {
                continue;
            }
            if is_repository(&root.join(&path)) {
                found.push(path);
            } else {
                left.push(path);
            }
        }
    }
    found
}

/// `path` as Git writes one.
fn slashed(path: &Path) -> OsString {
    if cfg!(windows) {
        path.to_string_lossy().replace('\\', "/").into()
    } else {
        path.into()
    }
}

/// The pathspecs that leave `nested` out.
pub(crate) fn excluded(nested: &[PathBuf]) -> Result<Vec<OsString>, String> {
    let specs: Vec<OsString> = (nested.iter())
        .map(|path| {
            let mut spec = OsString::from(":(exclude,literal)");
            spec.push(slashed(path));
            spec
        })
        .collect();
    if specs.iter().map(|spec| spec.len() + 3).sum::<usize>() > MOST {
        return Err(format!(
            "{} folders in the vault are Git repositories of their own, more than can be left out of a commit. Move some of them out of the vault",
            specs.len()
        ));
    }
    Ok(specs)
}

fn without_ignored(permit: &Permit, found: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut kept = Vec::new();
    for path in found {
        // One at a time: asked about several, Git names the ignored ones in
        // a quoted form. It prints this one if it is ignored, and else
        // exits with 1.
        let args = ["check-ignore", "--"];
        if git_or(permit, &args, &[slashed(&path)], Some(1))?.is_empty() {
            kept.push(path);
        }
    }
    Ok(kept)
}

/// Their paths, to tell of.
pub(crate) fn named(nested: &[PathBuf]) -> Vec<String> {
    (nested.iter())
        .map(|path| OsStr::to_string_lossy(&slashed(path)).into_owned())
        .collect()
}
