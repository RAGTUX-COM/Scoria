//! Git operations on a Scoria vault using the installed Git executable.
//!
//! Git runs programs that the repository's own configuration names, so no
//! Git process is started in a vault that the person at this machine has not
//! allowed it in ([`scoria_vault::git_consent`]). A [`Permit`] is that
//! answer, every operation needs one, and every process asks it again.

mod settings;

pub use settings::auto_sync_interval;

use scoria_vault::git_consent::{self, Answer, Asked};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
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

pub enum Outcome {
    Status(String),
    Diff { staged: String, unstaged: String },
    Committed(bool),
    Pulled,
    Pushed,
    Synced,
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

/// Starts Git in a vault: the only place that does, and `permit` is asked
/// again first.
fn invoke(permit: &Permit, args: &[&str], limit: Duration) -> io::Result<Output> {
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
    let args: Vec<&str> = ["-c", "core.fsmonitor=false"]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    spawn(&permit.folder, &args, limit)
}

fn spawn(root: &Path, args: &[&str], limit: Duration) -> io::Result<Output> {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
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
    let mut child = command.spawn()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + limit;
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            // The readers are left behind on purpose: a helper Git started
            // may outlive it holding the pipes, and joining would wait on it.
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
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Reads a pipe to its end on a thread of its own, so a child that fills
/// one never blocks while the other is being read.
fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

fn git(permit: &Permit, args: &[&str]) -> Result<String, String> {
    let limit = if matches!(args[0], "pull" | "push") {
        NETWORK
    } else {
        LOCAL
    };
    let output = invoke(permit, args, limit).map_err(|error| match error.kind() {
        io::ErrorKind::TimedOut => format!("git {} timed out: {error}", args[0]),
        _ => format!("Could not run Git: {error}"),
    })?;
    answer(args, output)
}

fn answer(args: &[&str], output: Output) -> Result<String, String> {
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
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

fn commit(permit: &Permit) -> Result<bool, String> {
    if git(
        permit,
        &["status", "--porcelain=v1", "--untracked-files=normal"],
    )?
    .is_empty()
    {
        return Ok(false);
    }
    git(permit, &["add", "--all", "--", "."])?;
    git(permit, &["commit", "-m", "Update vault from Scoria"])?;
    Ok(true)
}

fn pull(permit: &Permit) -> Result<(), String> {
    git(
        permit,
        &["pull", "--ff", "--no-rebase", "--no-edit", "--no-autostash"],
    )?;
    Ok(())
}

fn push(permit: &Permit) -> Result<(), String> {
    git(permit, &["push", "--no-follow-tags"])?;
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
            Self::Status => Outcome::Status(git(permit, &["status", "--short", "--branch"])?),
            Self::Diff => Outcome::Diff {
                staged: git(
                    permit,
                    &["diff", "--no-ext-diff", "--no-textconv", "--cached"],
                )?,
                unstaged: git(permit, &["diff", "--no-ext-diff", "--no-textconv"])?,
            },
            Self::Commit => Outcome::Committed(commit(permit)?),
            Self::Pull => {
                pull(permit)?;
                Outcome::Pulled
            }
            Self::Push => {
                push(permit)?;
                Outcome::Pushed
            }
            Self::Sync => {
                git(permit, &["rev-parse", "--verify", "@{upstream}"])?;
                commit(permit)?;
                pull(permit)?;
                push(permit)?;
                Outcome::Synced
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
        let output = spawn(root, args, LOCAL).expect("git runs");
        answer(args, output).unwrap_or_else(|error| panic!("git {args:?}: {error}"))
    }

    thread_local! {
        /// This test's configuration folder.
        static CONFIG: tempfile::TempDir = tempfile::tempdir().expect("a temp dir");
    }

    fn config() -> PathBuf {
        CONFIG.with(|dir| dir.path().to_path_buf())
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
            Ok(Outcome::Committed(true))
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
        if spawn(dir.path(), &["rev-parse", "--show-prefix"], LOCAL)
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
            Ok(Outcome::Committed(true))
        ));
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed(false))
        ));
        std::fs::write(dir.path().join("Note.md"), "two\n").expect("a note");
        std::fs::write(dir.path().join("New.md"), "new\n").expect("a note");
        assert!(matches!(
            Operation::Commit.run_at(dir.path()),
            Ok(Outcome::Committed(true))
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
        assert!(matches!(Operation::Sync.run_at(&a), Ok(Outcome::Synced)));
        // The histories have diverged: this one merges, then pushes.
        assert!(matches!(Operation::Sync.run_at(&b), Ok(Outcome::Synced)));
        assert!(matches!(Operation::Sync.run_at(&a), Ok(Outcome::Synced)));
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
        assert!(matches!(Operation::Sync.run_at(&a), Ok(Outcome::Synced)));
        assert!(Operation::Sync.run_at(&b).is_err());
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
            Ok(Outcome::Committed(true))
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

    /// The whole workspace starts Git in one place, [`invoke`]'s.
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
