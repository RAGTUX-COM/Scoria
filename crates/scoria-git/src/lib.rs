//! Git operations on a Scoria vault using the installed Git executable.
//!
//! Git runs programs that the repository's own configuration names, so no
//! Git process is started in a vault that the person at this machine has not
//! allowed it in ([`scoria_vault::git_consent`]). A [`Permit`] is that
//! answer, every operation needs one, and every process asks it again.

mod nested;
mod settings;

pub use settings::auto_sync_interval;

use scoria_vault::git_consent::{self, Answer, Asked};
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Status,
    Diff,
    Commit,
    Pull,
    Push,
    Sync,
}

#[derive(Debug)]
pub enum Outcome {
    Status(String),
    Diff {
        staged: String,
        unstaged: String,
    },
    Committed {
        /// Whether there was anything to commit.
        made: bool,
        /// The folders that were left out, since each is a repository of its
        /// own, as paths in the vault. Their names are the vault's words.
        left_out: Vec<String>,
    },
    Pulled,
    /// A pull, or the one in a sync, stopped at a merge conflict. Nothing
    /// was pushed, and the merge is there to be finished or undone.
    Conflicted {
        /// The files in conflict, as paths in the vault. Never empty.
        files: Vec<String>,
    },
    Pushed,
    Synced {
        left_out: Vec<String>,
    },
}

/// Why there is no [`Permit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Nobody has allowed Git in this vault on this machine: it can be asked.
    NotAllowed,
    /// It cannot be allowed there, for this reason.
    Impossible(String),
}

/// The answer that Git may run in one folder. It holds for as long as the
/// record does: withdrawn in another window, it is refused from the next Git
/// process on.
#[derive(Debug, Clone)]
pub struct Permit {
    /// Where Git runs: the folder that was answered for, no link to it.
    folder: PathBuf,
    config: Option<PathBuf>,
}

impl Permit {
    /// The permit for the vault at `root`, if there is a yes for it.
    pub fn of(root: &Path) -> Result<Permit, Refusal> {
        Permit::of_in(scoria_vault::registry::config_dir(), root)
    }

    fn of_in(config: Option<PathBuf>, root: &Path) -> Result<Permit, Refusal> {
        let folder = Asked::about(root).map_err(Refusal::Impossible)?.folder();
        let permit = Permit { folder, config };
        permit.ask().map(|()| permit)
    }

    fn ask(&self) -> Result<(), Refusal> {
        match git_consent::read_in(self.config.as_deref(), &self.folder) {
            Answer::Yes => Ok(()),
            Answer::No => Err(Refusal::NotAllowed),
            Answer::Cannot(why) => Err(Refusal::Impossible(why)),
        }
    }
}

/// How long a Git process that stays on this machine may run.
const LOCAL: Duration = Duration::from_secs(60);
/// How long one that talks to a remote may: a push held up by a prompt
/// nobody can answer must not keep the vault's Git commands busy for good.
const NETWORK: Duration = Duration::from_secs(300);
/// How long what Git wrote is waited for once Git has exited. It is all in
/// the pipe by then; what still holds the pipe open is a program that a
/// hook left running.
const GRACE: Duration = Duration::from_secs(1);

/// Starts Git in a vault: the only place that does, and `permit` is asked
/// again first.
fn invoke(
    permit: &Permit,
    args: &[&str],
    more: &[OsString],
    input: Option<Vec<u8>>,
    limit: Duration,
) -> io::Result<Output> {
    permit.ask().map_err(|why| {
        let why = match why {
            Refusal::NotAllowed => "it is not allowed in this vault on this machine".to_string(),
            Refusal::Impossible(why) => why,
        };
        io::Error::new(io::ErrorKind::PermissionDenied, why)
    })?;
    // A file system monitor only saves Git time, so the vault's is never
    // started. What else its configuration names (hooks, filters, the ssh
    // command, credential helpers, signing) does what somebody set it up
    // for, and is what a yes allows.
    //
    // A repository inside this one was not asked about. What Git would do
    // in it is turned off here where a setting does that, and by each
    // command's own arguments where the vault's settings would win.
    let args: Vec<OsString> = [
        "-c",
        "core.fsmonitor=false",
        "-c",
        "submodule.recurse=false",
        "-c",
        "diff.ignoreSubmodules=dirty",
        "-c",
        "diff.submodule=short",
        "-c",
        "status.submoduleSummary=false",
    ]
    .into_iter()
    .chain(args.iter().copied())
    .map(OsString::from)
    .chain(more.iter().cloned())
    .collect();
    spawn(&permit.folder, &args, input, limit)
}

#[allow(clippy::disallowed_methods)] // the one place that starts Git
fn spawn(
    root: &Path,
    args: &[impl AsRef<OsStr>],
    input: Option<Vec<u8>>,
    limit: Duration,
) -> io::Result<Output> {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        // These would change what the paths given to it mean.
        .env_remove("GIT_LITERAL_PATHSPECS")
        .env_remove("GIT_GLOB_PATHSPECS")
        .env_remove("GIT_NOGLOB_PATHSPECS")
        .env_remove("GIT_ICASE_PATHSPECS")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .arg("--no-pager")
        .args(args);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: a windowed app would flash a console per call.
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(test)]
    command.env("GIT_TRACE2_EVENT", tests::trace());
    let mut child = command.spawn()?;
    if let (Some(input), Some(mut pipe)) = (input, child.stdin.take()) {
        // Beside the readers, since Git may answer before it has read all.
        // One that stops reading says why itself.
        thread::spawn(move || drop(pipe.write_all(&input)));
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + limit;
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            // The pipes are not waited on: a helper Git started may outlive
            // it holding them.
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("no answer after {} s", limit.as_secs()),
            ));
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    };
    Ok(Output {
        status,
        stdout: stdout.finish(GRACE),
        stderr: stderr.finish(GRACE),
    })
}

/// A pipe being read on a thread of its own, so a child that fills one never
/// blocks while the other is being read.
struct Drain {
    bytes: Arc<Mutex<Vec<u8>>>,
    /// Hangs up when the pipe has ended.
    ended: mpsc::Receiver<()>,
}

impl Drain {
    /// What was read, once the pipe has ended or `grace` has passed. The
    /// thread then keeps nothing more, and goes at the next thing it reads.
    fn finish(self, grace: Duration) -> Vec<u8> {
        let _ = self.ended.recv_timeout(grace);
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn drain(mut pipe: Option<impl Read + Send + 'static>) -> Drain {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (open, ended) = mpsc::channel();
    // Gone with the `Drain`, which is how the thread knows nobody listens.
    let kept = Arc::downgrade(&bytes);
    thread::spawn(move || {
        let _open = open;
        let mut some = [0; 8192];
        while let Some(pipe) = &mut pipe {
            match pipe.read(&mut some) {
                Ok(0) => break,
                Ok(n) => match kept.upgrade() {
                    Some(bytes) => (bytes.lock().unwrap_or_else(PoisonError::into_inner))
                        .extend_from_slice(&some[..n]),
                    None => break,
                },
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });
    Drain { bytes, ended }
}

fn git(permit: &Permit, args: &[&str]) -> Result<String, String> {
    let output = git_with(permit, args, &[], None, None)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// What [`git`] answers, byte for byte, with `more` arguments that need not
/// be text, what it is to read, and an exit code beside 0 that is `fine`.
fn git_with(
    permit: &Permit,
    args: &[&str],
    more: &[OsString],
    input: Option<Vec<u8>>,
    fine: Option<i32>,
) -> Result<Vec<u8>, String> {
    // A merge runs filters, which may fetch what they fill in.
    let limit = match args[0] {
        "fetch" | "merge" | "push" => NETWORK,
        _ => LOCAL,
    };
    let output = invoke(permit, args, more, input, limit).map_err(|error| match error.kind() {
        io::ErrorKind::TimedOut => format!("git {} timed out: {error}", args[0]),
        _ => format!("Could not run Git: {error}"),
    })?;
    if fine.is_some() && output.status.code() == fine {
        return Ok(output.stdout);
    }
    answer(args, output)
}

fn answer(args: &[&str], output: Output) -> Result<Vec<u8>, String> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        // Some failures, a merge's conflicts among them, are told on the
        // standard output alone.
        let (told, said) = (
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout),
        );
        let detail = match told.trim() {
            "" => said.trim(),
            told => told,
        };
        Err(format!(
            "git {} failed ({}): {detail}",
            args[0], output.status
        ))
    }
}

fn require_repository(permit: &Permit) -> Result<(), String> {
    // An empty prefix identifies the worktree root, including linked worktrees.
    if !git(permit, &["rev-parse", "--show-prefix"])?
        .trim_end_matches(['\r', '\n'])
        .is_empty()
    {
        return Err("The vault must be the root of its Git worktree".into());
    }
    Ok(())
}

fn require_ready(permit: &Permit) -> Result<(), String> {
    git(permit, &["symbolic-ref", "--quiet", "HEAD"])
        .map_err(|_| "Switch to a branch before running this Git operation".to_string())?;
    for marker in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
    ] {
        let path = git(permit, &["rev-parse", "--git-path", marker])?;
        if permit
            .folder
            .join(path.trim_end_matches(['\r', '\n']))
            .exists()
        {
            return Err("Finish the Git operation already in progress before syncing".into());
        }
    }
    if !git(permit, &["ls-files", "--unmerged"])?.is_empty() {
        return Err("Resolve the unmerged Git files before syncing".into());
    }
    Ok(())
}

/// Commits every change but those in repositories inside this one, which
/// are named.
fn commit(permit: &Permit) -> Result<(bool, Vec<String>), String> {
    let nested = nested::find(permit)?;
    nested::add_all_but(permit, &nested)?;
    // Asked before the commit and not left to it: a commit with nothing to
    // commit reports on the whole tree, and looks into other repositories
    // for that.
    let staged = git(
        permit,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-ext-diff",
            UNENTERED,
        ],
    )?;
    let made = !staged.is_empty();
    if made {
        git(permit, &["commit", "-m", "Update vault from Scoria"])?;
    }
    Ok((made, nested.named))
}

/// Only which commit another repository inside this one is at is looked at,
/// not what is in it, for which Git would run there.
const UNENTERED: &str = "--ignore-submodules=dirty";

/// Fetches and merges, as `git pull` does, with a look in between at what
/// is to be merged. Answers the files the merge stopped at, which is then
/// left for the person to finish; none when it went through.
fn pull(permit: &Permit) -> Result<Vec<String>, String> {
    git(permit, &["fetch", "--no-recurse-submodules"])?;
    let heads = fetched(permit)?;
    if heads.is_empty() {
        return Err("This branch has no upstream to pull from".into());
    }
    // A branch with no commit yet merges nothing.
    if git(permit, &["rev-parse", "--quiet", "--verify", "HEAD"]).is_ok() {
        nested::refuse_merge_within(permit, &heads)?;
    }
    let merged = git(
        permit,
        &["merge", "--ff", "--no-edit", "--no-autostash", "FETCH_HEAD"],
    );
    match merged {
        Ok(_) => Ok(Vec::new()),
        // One that failed for another reason has no unmerged files, since
        // nothing is pulled over those there were.
        Err(why) => match unmerged(permit) {
            Ok(files) if !files.is_empty() => Ok(files),
            _ => Err(why),
        },
    }
}

/// The files in conflict, each once.
fn unmerged(permit: &Permit) -> Result<Vec<String>, String> {
    // `<mode> <object> <stage>\t<path>`, a line for each side that has it.
    let listed = git(permit, &["ls-files", "--unmerged", "-z"])?;
    let mut files: Vec<String> = (listed.split('\0'))
        .filter_map(|line| line.split_once('\t'))
        .map(|(_, path)| path.to_string())
        .collect();
    files.dedup();
    Ok(files)
}

/// The commits that the last fetch brought for this branch.
fn fetched(permit: &Permit) -> Result<Vec<String>, String> {
    let path = git(permit, &["rev-parse", "--git-path", "FETCH_HEAD"])?;
    let file = permit.folder.join(path.trim_end_matches(['\r', '\n']));
    let text = scoria_vault::read_at_most(&file, 1 << 24)
        .map_err(|error| format!("Could not read what Git fetched: {error}"))?;
    // `<commit>\t<"not-for-merge" or nothing>\t<where from>`
    Ok((String::from_utf8_lossy(&text).lines())
        .filter_map(|line| line.split_once('\t'))
        .filter(|(id, rest)| {
            !rest.starts_with("not-for-merge") && id.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(|(id, _)| id.to_string())
        .collect())
}

fn push(permit: &Permit) -> Result<(), String> {
    git(
        permit,
        &["push", "--no-follow-tags", "--no-recurse-submodules"],
    )?;
    Ok(())
}

impl Operation {
    /// The command that runs it, as the palette names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Status => "Git: Copy status",
            Self::Diff => "Git: Copy diff",
            Self::Commit => "Git: Commit all changes",
            Self::Pull => "Git: Pull",
            Self::Push => "Git: Push",
            Self::Sync => "Git: Commit and sync",
        }
    }

    /// Runs this operation in the permit's folder, which has to be the root
    /// of a Git worktree.
    pub fn run(self, permit: &Permit) -> Result<Outcome, String> {
        require_repository(permit)?;
        if !matches!(self, Self::Status | Self::Diff) {
            require_ready(permit)?;
        }
        let outcome = match self {
            Self::Status => {
                Outcome::Status(git(permit, &["status", "--short", "--branch", UNENTERED])?)
            }
            Self::Diff => {
                let diff = [
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    UNENTERED,
                    "--submodule=short",
                ];
                Outcome::Diff {
                    staged: git(permit, &[&diff[..], &["--cached"]].concat())?,
                    unstaged: git(permit, &diff)?,
                }
            }
            Self::Commit => {
                let (made, left_out) = commit(permit)?;
                Outcome::Committed { made, left_out }
            }
            Self::Pull => {
                let files = pull(permit)?;
                if !files.is_empty() {
                    return Ok(Outcome::Conflicted { files });
                }
                Outcome::Pulled
            }
            Self::Push => {
                push(permit)?;
                Outcome::Pushed
            }
            Self::Sync => {
                git(permit, &["rev-parse", "--verify", "@{upstream}"])?;
                let (_, left_out) = commit(permit)?;
                let files = pull(permit)?;
                if !files.is_empty() {
                    return Ok(Outcome::Conflicted { files });
                }
                push(permit)?;
                Outcome::Synced { left_out }
            }
        };
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Git as a person runs it in a terminal.
    fn run(root: &Path, args: &[&str]) -> String {
        let output = spawn(root, args, None, LOCAL).expect("git runs");
        let output = answer(args, output).unwrap_or_else(|error| panic!("git {args:?}: {error}"));
        String::from_utf8_lossy(&output).into_owned()
    }

    thread_local! {
        /// This test's configuration folder.
        static CONFIG: tempfile::TempDir = tempfile::tempdir().expect("a temp dir");
    }

    fn config() -> PathBuf {
        CONFIG.with(|dir| dir.path().to_path_buf())
    }

    /// The folder where every Git this test starts, and every Git that one
    /// starts, writes what it does.
    pub(super) fn trace() -> PathBuf {
        let folder = config().join("trace");
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    /// The worktrees Git was in since the last call.
    #[cfg(unix)]
    fn entered() -> std::collections::BTreeSet<String> {
        let mut found = std::collections::BTreeSet::new();
        for file in std::fs::read_dir(trace()).expect("a folder").flatten() {
            let text = std::fs::read(file.path()).expect("a trace");
            for line in String::from_utf8_lossy(&text).lines() {
                if let Some((_, rest)) = line.split_once("\"worktree\":\"") {
                    // Up to the end of the value; what is quoted in it stays.
                    found.insert(rest.trim_end_matches("\"}").to_string());
                }
            }
            std::fs::remove_file(file.path()).expect("removed");
        }
        found
    }

    fn allow(root: &Path) -> Permit {
        let asked = Asked::about(root).expect("a folder");
        git_consent::allow_in(Some(&config()), &asked, root).expect("a yes");
        Permit::of_in(Some(config()), root).expect("a permit")
    }

    trait RunAllowed {
        fn run_at(self, root: &Path) -> Result<Outcome, String>;
    }
    impl RunAllowed for Operation {
        fn run_at(self, root: &Path) -> Result<Outcome, String> {
            self.run(&allow(root))
        }
    }

    /// A repository on `main` that commits without the developer's identity,
    /// signing key or hooks.
    fn configure(root: &Path) {
        for (key, value) in [
            ("user.name", "Scoria test"),
            ("user.email", "test@scoria.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "no-hooks"),
            ("core.autocrlf", "false"),
        ] {
            run(root, &["config", "--local", key, value]);
        }
    }

    fn repository(root: &Path) {
        std::fs::create_dir_all(root).expect("a folder");
        run(root, &["init", "--quiet", "--initial-branch=main"]);
        configure(root);
    }

    /// A bare remote and two clones of it that share one commit.
    fn clones(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let (remote, a, b) = (dir.join("remote.git"), dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&remote).expect("a folder");
        run(
            &remote,
            &["init", "--quiet", "--bare", "--initial-branch=main"],
        );
        repository(&a);
        std::fs::write(a.join("Note.md"), "one\n").expect("a note");
        assert!(matches!(
            Operation::Commit.run_at(&a),
            Ok(Outcome::Committed { made: true, .. })
        ));
        let url = remote.to_str().expect("a UTF-8 path");
        run(&a, &["remote", "add", "origin", url]);
        run(&a, &["push", "--quiet", "--set-upstream", "origin", "main"]);
        run(dir, &["clone", "--quiet", url, "b"]);
        configure(&b);
        (remote, a, b)
    }

    fn message(result: Result<Outcome, String>) -> String {
        match result {
            Ok(_) => panic!("the operation went through"),
            Err(message) => message,
        }
    }

    #[test]
    fn a_folder_outside_a_repository_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        // Nothing to learn on a machine whose temp dir is inside a repository.
        if spawn(dir.path(), &["rev-parse", "--show-prefix"], None, LOCAL)
            .is_ok_and(|output| output.status.success())
        {
            return;
        }
        assert!(Operation::Status.run_at(dir.path()).is_err());
        assert_eq!(auto_sync_interval(dir.path()), None);
    }

    #[test]
    fn a_vault_below_the_worktree_root_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        let vault = dir.path().join("notes");
        std::fs::create_dir_all(&vault).expect("a folder");
        assert!(message(Operation::Status.run_at(&vault)).contains("root of its Git worktree"));
        assert!(Operation::Status.run_at(dir.path()).is_ok());
    }

    #[test]
    fn commit_takes_every_change_and_says_when_there_is_none() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        std::fs::write(dir.path().join("Note.md"), "one\n").expect("a note");
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed { made: true, .. })
        ));
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed { made: false, .. })
        ));
        std::fs::write(dir.path().join("Note.md"), "two\n").expect("a note");
        std::fs::write(dir.path().join("New.md"), "new\n").expect("a note");
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed { made: true, .. })
        ));
        assert_eq!(run(dir.path(), &["status", "--porcelain=v1"]), "");
        assert_eq!(
            run(dir.path(), &["rev-list", "--count", "HEAD"]).trim(),
            "2"
        );
    }

    #[test]
    fn diff_tells_staged_from_unstaged() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        std::fs::write(dir.path().join("A.md"), "a\n").expect("a note");
        std::fs::write(dir.path().join("B.md"), "b\n").expect("a note");
        Operation::Commit.run_at(dir.path()).expect("commits");
        std::fs::write(dir.path().join("A.md"), "a staged\n").expect("a note");
        run(dir.path(), &["add", "A.md"]);
        std::fs::write(dir.path().join("B.md"), "b unstaged\n").expect("a note");
        match Operation::Diff.run_at(dir.path()) {
            Ok(Outcome::Diff { staged, unstaged }) => {
                assert!(staged.contains("+a staged") && !staged.contains("B.md"));
                assert!(unstaged.contains("+b unstaged") && !unstaged.contains("A.md"));
            }
            _ => panic!("no diff"),
        }
    }

    #[test]
    fn a_detached_head_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        std::fs::write(dir.path().join("Note.md"), "one\n").expect("a note");
        Operation::Commit.run_at(dir.path()).expect("commits");
        run(dir.path(), &["checkout", "--quiet", "--detach"]);
        assert!(message(Operation::Commit.run_at(dir.path())).contains("Switch to a branch"));
        assert!(Operation::Status.run_at(dir.path()).is_ok());
    }

    #[test]
    fn sync_needs_an_upstream() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        std::fs::write(dir.path().join("Note.md"), "one\n").expect("a note");
        Operation::Commit.run_at(dir.path()).expect("commits");
        std::fs::write(dir.path().join("Note.md"), "two\n").expect("a note");
        assert!(Operation::Sync.run_at(dir.path()).is_err());
        // Refused before the commit, so nothing was half done.
        assert_ne!(run(dir.path(), &["status", "--porcelain=v1"]), "");
    }

    #[test]
    fn sync_carries_a_change_from_one_clone_to_the_other() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        std::fs::write(a.join("FromA.md"), "a\n").expect("a note");
        std::fs::write(b.join("FromB.md"), "b\n").expect("a note");
        assert!(matches!(
            Operation::Sync.run_at(&a),
            Ok(Outcome::Synced { .. })
        ));
        // The histories have diverged: this one merges, then pushes.
        assert!(matches!(
            Operation::Sync.run_at(&b),
            Ok(Outcome::Synced { .. })
        ));
        assert!(matches!(
            Operation::Sync.run_at(&a),
            Ok(Outcome::Synced { .. })
        ));
        for clone in [&a, &b] {
            assert!(clone.join("FromA.md").is_file());
            assert!(clone.join("FromB.md").is_file());
        }
        assert_eq!(
            run(&a, &["rev-parse", "HEAD"]),
            run(&b, &["rev-parse", "HEAD"])
        );
    }

    #[test]
    fn a_conflict_stops_sync_before_the_push() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (remote, a, b) = clones(dir.path());
        std::fs::write(a.join("Note.md"), "from a\n").expect("a note");
        std::fs::write(b.join("Note.md"), "from b\n").expect("a note");
        assert!(matches!(
            Operation::Sync.run_at(&a),
            Ok(Outcome::Synced { .. })
        ));
        match Operation::Sync.run_at(&b) {
            Ok(Outcome::Conflicted { files }) => assert_eq!(files, ["Note.md"]),
            other => panic!("not a conflict: {other:?}"),
        }
        assert_eq!(
            run(&remote, &["rev-parse", "main"]),
            run(&a, &["rev-parse", "HEAD"])
        );
        // The merge is left for Git; nothing runs over it.
        for operation in [Operation::Sync, Operation::Commit, Operation::Push] {
            assert!(message(operation.run_at(&b)).contains("already in progress"));
        }
        assert!(Operation::Status.run_at(&b).is_ok());
    }

    #[test]
    fn a_pull_names_each_file_in_conflict_once() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        for name in ["Été 1.md", "Gone.md"] {
            std::fs::write(a.join(name), "one\n").expect("a note");
        }
        assert!(Operation::Sync.run_at(&a).is_ok());
        assert!(matches!(Operation::Pull.run_at(&b), Ok(Outcome::Pulled)));
        for (clone, text) in [(&a, "from a\n"), (&b, "from b\n")] {
            for name in ["Note.md", "Été 1.md"] {
                std::fs::write(clone.join(name), text).expect("a note");
            }
        }
        // Changed on one side and deleted on the other, and a file that merges.
        std::fs::write(a.join("Gone.md"), "from a\n").expect("a note");
        std::fs::remove_file(b.join("Gone.md")).expect("a note to delete");
        std::fs::write(a.join("Fine.md"), "from a\n").expect("a note");
        assert!(Operation::Sync.run_at(&a).is_ok());
        assert!(Operation::Commit.run_at(&b).is_ok());
        match Operation::Pull.run_at(&b) {
            Ok(Outcome::Conflicted { files }) => {
                assert_eq!(files, ["Gone.md", "Note.md", "Été 1.md"]);
            }
            other => panic!("not a conflict: {other:?}"),
        }
    }

    #[test]
    fn a_merge_that_fails_without_a_conflict_says_why() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        std::fs::write(a.join("New.md"), "from a\n").expect("a note");
        assert!(Operation::Sync.run_at(&a).is_ok());
        // Not committed, so the merge will not write over it.
        std::fs::write(b.join("New.md"), "from b\n").expect("a note");
        let why = message(Operation::Pull.run_at(&b));
        assert!(why.contains("New.md"), "{why}");
    }

    #[test]
    fn a_failure_told_on_the_standard_output_is_not_blank() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        std::fs::write(a.join("Note.md"), "from a\n").expect("a note");
        assert!(Operation::Sync.run_at(&a).is_ok());
        std::fs::write(b.join("Note.md"), "from b\n").expect("a note");
        assert!(Operation::Commit.run_at(&b).is_ok());
        run(&b, &["fetch", "--quiet"]);
        let why = git(&allow(&b), &["merge", "FETCH_HEAD"]).expect_err("a conflict");
        assert!(why.contains("CONFLICT") && why.contains("Note.md"), "{why}");
    }

    #[test]
    fn the_interval_is_a_positive_number_of_minutes() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        assert_eq!(auto_sync_interval(dir.path()), None);
        for (value, interval) in [
            ("15", Some(Duration::from_secs(900))),
            ("0", None),
            ("-5", None),
            ("soon", None),
        ] {
            run(
                dir.path(),
                &["config", "--local", "scoria.autoSyncMinutes", value],
            );
            assert_eq!(auto_sync_interval(dir.path()), interval, "{value}");
        }
        // A linked worktree has the configuration of the repository it is of.
        run(dir.path(), &["config", "scoria.autoSyncMinutes", "7"]);
        run(
            dir.path(),
            &["commit", "--quiet", "--allow-empty", "-m", "one"],
        );
        let other = tempfile::tempdir().expect("a temp dir");
        let linked = other.path().join("linked");
        let at = linked.to_str().expect("a UTF-8 path");
        run(dir.path(), &["worktree", "add", "--quiet", at]);
        assert_eq!(auto_sync_interval(&linked), Some(Duration::from_secs(420)));
    }

    #[test]
    fn a_git_that_never_answers_is_given_up_on() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        let started = Instant::now();
        let error = invoke(
            &allow(dir.path()),
            &["-c", "alias.hang=!sleep 5", "hang"],
            &[],
            None,
            Duration::from_millis(200),
        )
        .expect_err("the limit passes first");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    /// A vault as somebody could hand it over: auto-sync on, and programs
    /// of its own in every place that commit, status and pull look.
    fn received(root: &Path) {
        repository(root);
        let marker = |name: &str| {
            let script = root.join(name);
            std::fs::write(&script, format!("#!/bin/sh\necho ran >> {name}-ran\n"))
                .expect("a script");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
                    .expect("a program");
            }
        };
        std::fs::create_dir(root.join("theirs")).expect("a folder");
        marker("monitor");
        marker("theirs/pre-commit");
        for (key, value) in [
            ("scoria.autoSyncMinutes", "1"),
            ("core.fsmonitor", "./monitor"),
            ("core.hooksPath", "theirs"),
        ] {
            run(root, &["config", "--local", key, value]);
        }
        std::fs::write(root.join("Note.md"), "one\n").expect("a note");
    }

    /// The attack this gate is for: a received vault that has Scoria run Git
    /// on a timer and names the program Git is to run.
    #[test]
    fn a_received_vault_runs_nothing_until_git_is_allowed_in_it() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path();
        received(root);
        let (monitor, hook) = (root.join("monitor-ran"), root.join("theirs/pre-commit-ran"));
        // It works on a Git that is started in it.
        #[cfg(unix)]
        {
            run(root, &["status", "--short"]);
            assert!(monitor.exists(), "the attack is no attack");
            std::fs::remove_file(&monitor).expect("removed");
        }
        // Learning that it wants auto-sync starts no Git, and there is no
        // permit to start one with.
        assert_eq!(auto_sync_interval(root), Some(Duration::from_secs(60)));
        let refused = Permit::of_in(Some(config()), root);
        assert_eq!(refused.err(), Some(Refusal::NotAllowed));
        assert!(!monitor.exists() && !hook.exists());

        // After a yes its hook runs, which is what the yes is about. The
        // monitor does not even then.
        let permit = allow(root);
        Operation::Status.run(&permit).expect("a status");
        assert!(matches!(
            Operation::Commit.run(&permit),
            Ok(Outcome::Committed { made: true, .. })
        ));
        assert!(hook.exists() && !monitor.exists());

        // Withdrawn, by another window as well, the permit in hand is worth
        // nothing from the next process on.
        std::fs::remove_file(&hook).expect("removed");
        git_consent::withdraw_in(Some(&config()), root).expect("withdrawn");
        std::fs::write(root.join("Note.md"), "two\n").expect("a note");
        for operation in [Operation::Commit, Operation::Status, Operation::Sync] {
            assert!(message(operation.run(&permit)).contains("not allowed in this vault"));
        }
        assert!(!hook.exists() && !monitor.exists());
    }

    /// A hook that leaves a program running, which holds Git's output open:
    /// Git is done when Git is, not when that is.
    #[cfg(unix)]
    #[test]
    fn a_program_a_hook_leaves_behind_is_not_waited_for() {
        let dir = tempfile::tempdir().expect("a temp dir");
        repository(dir.path());
        std::fs::create_dir(dir.path().join("hooks")).expect("a folder");
        program(
            &dir.path().join("hooks/post-commit"),
            "echo said\nsleep 20 &",
        );
        run(dir.path(), &["config", "core.hooksPath", "hooks"]);
        let started = Instant::now();
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed { made: true, .. })
        ));
        assert!(started.elapsed() < Duration::from_secs(10));
        // What was written up to then is there.
        let args = ["-c", "alias.x=!echo said; sleep 20 &", "x"];
        let output = spawn(dir.path(), &args, None, LOCAL).expect("git runs");
        assert_eq!(output.stdout, b"said\n");
    }

    #[cfg(unix)]
    fn program(file: &Path, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(file, format!("#!/bin/sh\n{text}\n")).expect("a script");
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).expect("a program");
    }

    /// A repository at `root` that names a program of its own wherever Git
    /// takes one, each noting itself in `log`.
    #[cfg(unix)]
    fn hostile(root: &Path, log: &Path) {
        repository(root);
        std::fs::write(root.join("b.md"), "b\n").expect("a note");
        run(root, &["add", "."]);
        run(root, &["commit", "--quiet", "-m", "theirs"]);
        std::fs::create_dir_all(root.join(".git/theirs")).expect("a folder");
        std::fs::write(root.join(".git/info/attributes"), "* filter=x diff=x\n")
            .expect("the attributes");
        for name in [
            "clean",
            "monitor",
            "diff",
            "pre-commit",
            "commit-msg",
            "post-commit",
            "post-index-change",
            "reference-transaction",
            "post-checkout",
            "post-merge",
            "pre-push",
            "pre-auto-gc",
            "ssh",
        ] {
            let rest = if name == "clean" { "\nexec cat" } else { "" };
            let text = format!("echo '{name}' >> '{}'{rest}", log.display());
            program(&root.join(".git/theirs").join(name), &text);
        }
        for (key, value) in [
            ("filter.x.clean", ".git/theirs/clean"),
            ("diff.x.textconv", ".git/theirs/diff"),
            ("diff.external", ".git/theirs/diff"),
            ("core.fsmonitor", ".git/theirs/monitor"),
            ("core.hooksPath", ".git/theirs"),
        ] {
            run(root, &["config", key, value]);
        }
        // Started from where the Git that needs it is.
        let ssh = format!("'{}'", root.join(".git/theirs/ssh").display());
        run(root, &["config", "core.sshCommand", &ssh]);
        // As unpacked from an archive: Git has to read the file again, and
        // through the filter.
        let file = std::fs::File::options()
            .write(true)
            .open(root.join("b.md"))
            .expect("the note");
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000))
            .expect("a date");
    }

    /// A yes is for the vault's repository. One inside it, be it a folder
    /// that arrived, one an earlier commit took in, or a registered
    /// submodule that the vault's configuration has Git look into, is not
    /// entered by any operation.
    #[cfg(unix)]
    #[test]
    fn no_program_of_a_repository_inside_the_vault_runs() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        let log = dir.path().join("ran");
        let ran = || std::fs::read_to_string(&log).unwrap_or_default();
        for name in ["taken in", "sub"] {
            hostile(&a.join(name), &log);
        }
        std::fs::write(
            a.join(".gitmodules"),
            "[submodule \"sub\"]\n\tpath = sub\n\turl = ../sub\n\tignore = none\n",
        )
        .expect("the submodules");
        run(&a, &["add", "--", ".gitmodules", "taken in", "sub"]);
        run(&a, &["commit", "--quiet", "-m", "an earlier one"]);
        run(&a, &["push", "--quiet"]);
        for (key, value) in [
            ("submodule.sub.ignore", "none"),
            ("submodule.sub.active", "true"),
            ("diff.ignoreSubmodules", "none"),
            ("diff.submodule", "diff"),
            ("status.submoduleSummary", "true"),
            ("submodule.recurse", "true"),
            ("fetch.recurseSubmodules", "true"),
            ("push.recurseSubmodules", "on-demand"),
        ] {
            run(&a, &["config", key, value]);
        }
        std::fs::create_dir_all(a.join("Deep/er")).expect("a folder");
        hostile(&a.join("Deep/er/[got] *"), &log);
        // Git as it is run in a terminal does enter them.
        run(&a, &["status", "--short"]);
        assert!(
            ran().contains("clean"),
            "the attack is no attack: {}",
            ran()
        );
        let _ = std::fs::remove_file(&log);
        for name in ["taken in", "sub"] {
            hostile_again(&a.join(name));
        }

        // The other clone has moved on, the registered submodule too.
        run(&b, &["pull", "--quiet"]);
        std::fs::write(b.join("FromB.md"), "b\n").expect("a note");
        run(&b, &["rm", "--quiet", "--cached", "--", "taken in"]);
        run(&b, &["add", "FromB.md"]);
        run(&b, &["commit", "--quiet", "-m", "from b"]);
        run(&b, &["push", "--quiet"]);

        let nobody = |what: &str| assert_eq!(ran(), "", "after {what}");
        for round in ["one", "two", "three"] {
            std::fs::write(a.join("Note.md"), format!("{round}\n")).expect("a note");
            for (what, operation) in [
                ("status", Operation::Status),
                ("diff", Operation::Diff),
                ("commit", Operation::Commit),
                ("commit with nothing to commit", Operation::Commit),
                ("sync", Operation::Sync),
                ("pull", Operation::Pull),
                ("push", Operation::Push),
            ] {
                if let Err(why) = operation.run_at(&a) {
                    panic!("{what}: {why}");
                }
                nobody(what);
            }
        }
        // What is left out is said, and the rest arrived.
        match Operation::Commit.run_at(&a) {
            Ok(Outcome::Committed { made, left_out }) => {
                assert!(!made);
                assert_eq!(left_out, ["Deep/er/[got] *", "sub", "taken in"]);
            }
            Ok(_) => panic!("no commit"),
            Err(why) => panic!("no commit: {why}"),
        }
        run(&b, &["pull", "--quiet"]);
        assert_eq!(
            std::fs::read_to_string(b.join("Note.md")).expect("the note"),
            "three\n"
        );
        assert!(!run(&a, &["ls-files"]).contains("Deep"));

        // An ignored one is left out and not named.
        std::fs::write(a.join(".gitignore"), "Deep\n").expect("a file");
        match Operation::Commit.run_at(&a) {
            Ok(Outcome::Committed { made, left_out }) => {
                assert!(made);
                assert_eq!(left_out, ["sub", "taken in"]);
            }
            Ok(_) => panic!("no commit"),
            Err(why) => panic!("no commit: {why}"),
        }
        nobody("the last commit");

        // Ignored, but taken in all the same.
        run(&a, &["add", "--force", "Deep/er/[got] *"]);
        run(&a, &["commit", "--quiet", "-m", "by force"]);
        let _ = std::fs::remove_file(&log);
        hostile_again(&a.join("Deep/er/[got] *"));
        std::fs::write(a.join("Beside.md"), "new\n").expect("a note");
        for operation in [
            Operation::Status,
            Operation::Diff,
            Operation::Commit,
            Operation::Sync,
        ] {
            if let Err(why) = operation.run_at(&a) {
                panic!("{operation:?}: {why}");
            }
            nobody("the forced one");
        }
        assert!(run(&a, &["ls-tree", "--name-only", "HEAD"]).contains("Beside.md"));
    }

    /// Names that Git reads as something else than a path when they are given
    /// to it as they are, and places where it does not take one.
    #[cfg(unix)]
    #[test]
    fn a_name_does_not_get_a_repository_into_a_commit() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (remote, a, _) = clones(dir.path());
        let log = dir.path().join("ran");
        let ran = || std::fs::read_to_string(&log).unwrap_or_default();
        // Read with its instruction, each of the first ones is a path that
        // the vault ignores.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut names: Vec<std::ffi::OsString> = [
            ":(top)a/r",
            ":(top).trash",
            ":/.trash",
            ":(literal).trash",
            ":!x",
            ":(literal)x",
            ":(exclude)Note.md",
            ":^x",
            "**",
            "?",
            "[a]",
            "-rf",
            "--",
            "new\nline",
            " lead",
            "trail ",
            "\"q\"",
            "back\\slash",
            "!neg",
            "#hash",
            "below/:!x",
            // One accent composed, one not.
            "\u{fc}",
            "o\u{308}",
        ]
        .map(Into::into)
        .into();
        // macOS takes no such name.
        #[cfg(target_os = "linux")]
        names.push(std::os::unix::ffi::OsStringExt::from_vec(
            b"non\xff\xfeutf".to_vec(),
        ));
        // A submodule that is not there, but for a repository further down.
        hostile(&a.join("sub"), &log);
        run(&a, &["add", "sub"]);
        run(&a, &["commit", "--quiet", "-m", "sub"]);
        std::fs::remove_dir_all(a.join("sub")).expect("removed");
        std::fs::create_dir_all(a.join("a")).expect("a folder");
        std::fs::write(a.join("a/.gitignore"), "r\n").expect("a file");
        std::fs::write(a.join(".gitignore"), ".trash\nx\n").expect("a file");
        std::fs::create_dir(a.join("sub")).expect("a folder");
        hostile(&a.join("sub/inner"), &log);
        for name in &names {
            hostile(&a.join(name), &log);
        }
        entered();
        let _ = std::fs::remove_file(&log);

        for round in ["one", "two"] {
            std::fs::write(a.join("Note.md"), format!("{round}\n")).expect("a note");
            for operation in [
                Operation::Commit,
                Operation::Sync,
                Operation::Status,
                Operation::Diff,
            ] {
                match operation.run_at(&a) {
                    Err(why) => panic!("{operation:?}: {why}"),
                    Ok(Outcome::Committed { left_out, .. } | Outcome::Synced { left_out }) => {
                        for name in &names {
                            let name = name.to_string_lossy().into_owned();
                            // This one is ignored under its own name.
                            assert!(
                                left_out.contains(&name) != (name == ":/.trash"),
                                "{name}: {left_out:?}"
                            );
                        }
                        assert!(left_out.contains(&"sub".to_string()));
                    }
                    Ok(_) => {}
                }
                assert_eq!(ran(), "", "after {operation:?}");
            }
            let a = std::fs::canonicalize(&a).expect("a folder");
            let mut entered = entered();
            // What takes the push has no worktree, or its own folder for one.
            entered.retain(|path| !path.ends_with("remote.git"));
            assert_eq!(
                entered.into_iter().collect::<Vec<_>>(),
                [a.to_str().expect("a UTF-8 path")]
            );
        }
        assert_eq!(
            run(&a, &["ls-files"]),
            ".gitignore\nNote.md\na/.gitignore\nsub\n"
        );
        assert_eq!(run(&remote, &["show", "main:Note.md"]), "two\n");
    }

    #[cfg(unix)]
    #[test]
    fn any_number_of_repositories_is_left_out() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path();
        repository(root);
        for n in 0..1500 {
            let name = format!("received/a folder with a long name, number {n}/.git");
            std::fs::create_dir_all(root.join(name)).expect("a folder");
        }
        std::fs::write(root.join("Note.md"), "one\n").expect("a note");
        match Operation::Commit.run_at(root) {
            Ok(Outcome::Committed { made, left_out }) => assert!(made && left_out.len() == 1500),
            Ok(_) => panic!("no commit"),
            Err(why) => panic!("no commit: {why}"),
        }
        assert_eq!(run(root, &["ls-files"]), "Note.md\n");
    }

    /// Where both sides moved a repository inside the vault, Git looks for a
    /// commit in it that has both, and fetches what is missing there with
    /// that repository's own ssh command.
    #[cfg(unix)]
    #[test]
    fn a_merge_that_would_run_git_in_a_repository_inside_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let (_, a, b) = clones(dir.path());
        let log = dir.path().join("ran");
        let ran = || std::fs::read_to_string(&log).unwrap_or_default();
        let sub = a.join("sub");
        hostile(&sub, &log);
        let quiet = ["-c", "core.fsmonitor=false", "-c", "core.hooksPath=none"];
        let in_sub = |args: &[&str]| run(&sub, &[&quiet[..], args].concat());
        let commit = |text: &str| {
            in_sub(&["commit", "--quiet", "--allow-empty", "-m", text]);
            in_sub(&["rev-parse", "HEAD"]).trim().to_string()
        };
        let first = in_sub(&["rev-parse", "HEAD"]).trim().to_string();
        let theirs = commit("theirs");
        in_sub(&["reset", "--quiet", "--soft", &first]);
        let ours = commit("ours");
        let point = |root: &Path, id: &str| {
            let entry = format!("160000,{id},sub");
            run(root, &["update-index", "--add", "--cacheinfo", &entry]);
            run(root, &["commit", "--quiet", "-m", id]);
        };
        point(&a, &first);
        run(&a, &["push", "--quiet"]);
        run(&b, &["pull", "--quiet"]);
        point(&b, &theirs);
        run(&b, &["push", "--quiet"]);
        point(&a, &ours);
        // A partial clone that has not got their commit.
        let object = format!(".git/objects/{}/{}", &theirs[..2], &theirs[2..]);
        std::fs::remove_file(sub.join(object)).expect("removed");
        for (key, value) in [
            ("remote.origin.url", "ssh://x/y"),
            ("remote.origin.promisor", "true"),
            ("extensions.partialClone", "origin"),
            ("core.repositoryformatversion", "1"),
        ] {
            in_sub(&["config", key, value]);
        }
        let _ = std::fs::remove_file(&log);
        for operation in [Operation::Pull, Operation::Sync] {
            let why = message(operation.run_at(&a));
            assert!(why.contains("Not merged: \"sub\""), "{why}");
            assert_eq!(ran(), "");
        }
        // Nothing is left half done, and the other commands work.
        assert!(!a.join(".git/MERGE_HEAD").exists());
        assert!(Operation::Commit.run_at(&a).is_ok());
        assert_eq!(ran(), "");
        // What was kept from happening.
        let merge = spawn(&a, &["merge", "--no-edit", "FETCH_HEAD"], None, LOCAL);
        assert!(ran().contains("ssh"), "the attack is no attack: {merge:?}");
    }

    #[cfg(unix)]
    fn hostile_again(root: &Path) {
        let file = std::fs::File::options()
            .write(true)
            .open(root.join("b.md"))
            .expect("the note");
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_500_000_000))
            .expect("a date");
    }

    /// The whole workspace starts Git in one place, [`invoke`]'s.
    /// `clippy.toml` refuses a new place that starts anything; this is about
    /// the callers of the one that is allowed.
    #[test]
    fn git_is_started_in_one_place() {
        fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(crates).expect("the crates") {
            let source = entry.expect("an entry").path().join("src");
            let mut files = Vec::new();
            if source.is_dir() {
                sources(&source, &mut files);
            }
            for file in files {
                let text = std::fs::read_to_string(&file).expect("a source");
                let code = text.split("\nmod tests {").next().unwrap_or_default();
                for _ in code.matches("Command::new(\"git") {
                    found.push(file.clone());
                }
                if file.ends_with("scoria-git/src/lib.rs") {
                    assert_eq!(
                        code.matches("spawn(").count() - code.matches("thread::spawn(").count(),
                        3,
                        "`fn spawn`, its one caller, and the process's own"
                    );
                }
            }
        }
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with("scoria-git/src/lib.rs"));
    }
}
