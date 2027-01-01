//! Repositories inside the vault's own: a folder somebody sent that has a
//! `.git`, a clone kept among the notes, a submodule. Git run in the vault
//! starts Git in them as well, with their configuration, and the yes for
//! the vault was not about them. So a commit leaves them out.
//!
//! Their names are the vault's words, and Git reads a path that starts with
//! `:` as an instruction. So no name goes to Git by itself: it follows
//! `:(exclude,literal)`, after which Git takes it as it is, or `./`.

use crate::{git, git_with, Permit};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

pub(crate) struct Nested {
    /// What `git add` is told to leave out, as paths from the vault's root.
    /// None is below a submodule: Git fails over a path in there, and what
    /// leaves the submodule out leaves out what is in it.
    out: Vec<PathBuf>,
    /// The ones to tell of: not those the vault ignores, which no commit
    /// would have taken in.
    pub(crate) named: Vec<String>,
}

/// The folders below the vault's root that Git takes for repositories.
pub(crate) fn find(permit: &Permit) -> Result<Nested, String> {
    let root = &permit.folder;
    // Submodules, and what an earlier commit took in, by the name the index
    // has for them, which on a disk that ignores case need not be the
    // folder's. Also those with no `.git` now, which may hold one further
    // down.
    let links = git_with(permit, &["ls-files", "--stage", "-z"], &[], None, None)?;
    let links: BTreeSet<PathBuf> = (links.split(|b| *b == 0).filter_map(link))
        .map(|(_, path)| path_of(path))
        .filter(|path| std::fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.is_dir()))
        .collect();
    let mut repositories: BTreeSet<PathBuf> = (links.iter())
        .filter(|path| is_repository(&root.join(path)))
        .cloned()
        .collect();
    let mut out = links.clone();
    for path in below(root) {
        match path
            .ancestors()
            .skip(1)
            .find(|above| links.contains(*above))
        {
            Some(link) => repositories.insert(link.to_path_buf()),
            None => {
                out.insert(path.clone());
                repositories.insert(path)
            }
        };
    }
    Ok(Nested {
        named: not_ignored(permit, &repositories),
        out: out.into_iter().collect(),
    })
}

/// The commit and the path of a line of `ls-files --stage` or `ls-tree` that
/// is about another repository.
fn link(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let tab = line.iter().position(|b| *b == b'\t')?;
    let told = line[..tab].strip_prefix(b"160000 ")?;
    let told = told.strip_prefix(b"commit ").unwrap_or(told);
    Some((told.split(|b| *b == b' ').next()?, &line[tab + 1..]))
}

#[cfg(unix)]
fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(bytes).into()
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> PathBuf {
    String::from_utf8_lossy(bytes).into_owned().into()
}

/// `path` as Git writes one.
#[cfg(unix)]
fn bytes_of(path: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn bytes_of(path: &OsStr) -> Vec<u8> {
    path.to_string_lossy().replace('\\', "/").into_bytes()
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

/// Stages every change outside of `nested`.
pub(crate) fn add_all_but(permit: &Permit, nested: &Nested) -> Result<(), String> {
    let mut specs = vec![OsString::from(".")];
    specs.extend(nested.out.iter().map(|path| {
        let mut spec = OsString::from(":(exclude,literal)");
        spec.push(path);
        spec
    }));
    let add = ["add", "--all", "--no-ignore-errors"];
    // What it exits with, everything added, where one of them is in a folder
    // that the vault ignores. Every failure to add something is a 128.
    let fine = Some(1);
    if cfg!(target_os = "macos") {
        // Git composes the accents of the names it finds on the disk and of
        // those on its command line, and not of those in a file. A command
        // line is a megabyte here.
        if specs.iter().map(|spec| spec.len() + 9).sum::<usize>() > 500_000 {
            return Err(format!(
                "{} folders in the vault are Git repositories of their own, more than can be left out of a commit. Many are in {:?}: if they are no notes of yours, move that folder out of the vault",
                nested.out.len(),
                fullest(&nested.out),
            ));
        }
        let add = [&add[..], &["--"]].concat();
        git_with(permit, &add, &specs, None, fine)?;
    } else {
        let add = [&add[..], &["--pathspec-from-file=-", "--pathspec-file-nul"]].concat();
        let input = ended(specs.iter().map(|spec| bytes_of(spec)));
        git_with(permit, &add, &[], Some(input), fine)?;
    }
    Ok(())
}

/// Each with a NUL behind it.
fn ended(items: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    items.flat_map(|item| [item, vec![0]].concat()).collect()
}

/// The top folder that the most of `paths` are in.
fn fullest(paths: &[PathBuf]) -> String {
    let mut count: BTreeMap<&OsStr, usize> = BTreeMap::new();
    for top in paths.iter().filter_map(|path| path.iter().next()) {
        *count.entry(top).or_default() += 1;
    }
    let most = count.into_iter().max_by_key(|(_, n)| *n);
    most.map(|(top, _)| top.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `paths` to tell of, without those the vault ignores. All of them where
/// Git does not say: this is about the notice alone, and what is left out
/// does not depend on it.
fn not_ignored(permit: &Permit, paths: &BTreeSet<PathBuf>) -> Vec<String> {
    let mut ignored = BTreeSet::new();
    if !paths.is_empty() {
        let input =
            ended((paths.iter()).map(|path| [b"./", &bytes_of(path.as_os_str())[..]].concat()));
        // It exits with 1 where none is ignored.
        let args = ["check-ignore", "--stdin", "-z"];
        if let Ok(output) = git_with(permit, &args, &[], Some(input), Some(1)) {
            ignored.extend(output.split(|b| *b == 0).map(<[u8]>::to_vec));
        }
    }
    (paths.iter())
        .map(|path| bytes_of(path.as_os_str()))
        .filter(|path| !ignored.contains(&[b"./", &path[..]].concat()))
        .map(|path| String::from_utf8_lossy(&path).into_owned())
        .collect()
}

/// Refuses a merge of `heads` into the branch over which Git would have to
/// look into a repository inside the vault: where both sides have moved it,
/// Git searches its history for a commit that has both, and may start its
/// ssh command to fetch what is missing there.
pub(crate) fn refuse_merge_within(permit: &Permit, heads: &[String]) -> Result<(), String> {
    let mut sides = vec!["HEAD"];
    sides.extend(heads.iter().map(String::as_str));
    for (ix, ours) in sides.iter().enumerate() {
        for theirs in &sides[ix + 1..] {
            // It exits with 1 where they have nothing in common.
            let args = ["merge-base", "--all", ours, theirs];
            let bases = git_with(permit, &args, &[], None, Some(1))?;
            let bases = String::from_utf8_lossy(&bases);
            let bases: Vec<&str> = bases.lines().collect();
            // Nothing to merge: one has all of the other.
            if let [base] = bases[..] {
                let is = |side: &str| {
                    git(permit, &["rev-parse", "--verify", side]).map(|id| id.trim() == base)
                };
                if is(ours)? || is(theirs)? {
                    continue;
                }
            }
            let read = |side: &str| links_of(permit, side);
            let (ours, theirs) = (read(ours)?, read(theirs)?);
            let bases = (bases.into_iter())
                .map(read)
                .collect::<Result<Vec<_>, _>>()?;
            if let Some(path) = moved_by_both(&ours, &theirs, &bases) {
                let name: String = String::from_utf8_lossy(&path).chars().take(80).collect();
                return Err(format!(
                    "Not merged: {name:?} is a Git repository of its own, and this branch and its upstream have each moved it to another commit. Git would have to run in it to merge them. Run git pull in a terminal if you trust it"
                ));
            }
        }
    }
    Ok(())
}

type Links = BTreeMap<Vec<u8>, Vec<u8>>;

fn links_of(permit: &Permit, commit: &str) -> Result<Links, String> {
    let tree = git_with(permit, &["ls-tree", "-r", "-z", commit], &[], None, None)?;
    Ok((tree.split(|b| *b == 0).filter_map(link))
        .map(|(id, path)| (path.to_vec(), id.to_vec()))
        .collect())
}

/// A repository whose commit is another one in `ours`, in `theirs` and in
/// what they have in common. With several `bases` Git merges those first, so
/// then any difference counts.
fn moved_by_both(ours: &Links, theirs: &Links, bases: &[Links]) -> Option<Vec<u8>> {
    let all = || [ours, theirs].into_iter().chain(bases);
    let paths: BTreeSet<&Vec<u8>> = all().flat_map(BTreeMap::keys).collect();
    let path = paths.into_iter().find(|path| {
        let (a, b) = (ours.get(*path), theirs.get(*path));
        match bases {
            [base] => a != b && a != base.get(*path) && b != base.get(*path),
            [] => a.is_some() && b.is_some() && a != b,
            _ => all().any(|links| links.get(*path) != a),
        }
    });
    path.cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_that_both_sides_moved_a_repository_in_is_told() {
        let links = |id: &str| match id {
            "" => Links::new(),
            _ => Links::from([(b"sub".to_vec(), id.as_bytes().to_vec())]),
        };
        let both = |a, b, bases: &[&str]| {
            let bases: Vec<Links> = bases.iter().map(|id| links(id)).collect();
            moved_by_both(&links(a), &links(b), &bases).is_some()
        };
        assert!(both("1", "2", &["0"]) && both("1", "2", &[""]) && both("", "2", &["0"]));
        assert!(!both("1", "0", &["0"]) && !both("1", "1", &["0"]) && !both("", "", &["0"]));
        // Bases that are merged themselves.
        assert!(both("1", "1", &["1", "0"]) && !both("1", "1", &["1", "1"]));
        // Unrelated histories.
        assert!(both("1", "2", &[]) && !both("1", "", &[]));
    }

    #[test]
    fn the_folder_with_most_is_named() {
        let paths = ["a/1", "recv/1", "recv/2", "z"].map(PathBuf::from);
        assert_eq!(fullest(&paths), "recv");
    }
}
