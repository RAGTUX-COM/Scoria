//! The vault's Git commands and its auto-sync. Git runs programs that the
//! vault's own files name, so neither does anything until the person at this
//! machine has allowed Git in this vault ([`scoria_vault::git_consent`]): a
//! command asks, at that moment, and the timer is not started. The gate
//! itself is [`Permit`], without which `scoria_git` starts no process.

use super::{Modal, Workspace};
use crate::git_question::GitQuestionEvent;
use crate::open_link::{shown, shown_start};
use gpui::{Context, Window};
use scoria_git::{auto_sync_interval, Operation, Outcome, Permit, Refusal};
use scoria_vault::git_consent::{self, Asked};
use std::path::PathBuf;
use std::time::Duration;

/// What the vault's auto-sync is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AutoSync {
    /// The vault asks for none.
    Off,
    /// It asks for it, and Git is not allowed here: no timer runs.
    Waiting,
    On,
}

impl AutoSync {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            AutoSync::Off => "off",
            AutoSync::Waiting => "waiting",
            AutoSync::On => "on",
        }
    }
}

/// What is said as a vault opens whose auto-sync waits for an answer. Of the
/// vault it has the number of minutes and nothing else.
fn waiting_notice(interval: Duration, refusal: &Refusal) -> String {
    let every = match interval.as_secs() / 60 {
        1 => "every minute".to_string(),
        n => format!("every {n} minutes"),
    };
    let start = format!("This vault is set to commit and sync with Git {every}. That is off");
    match refusal {
        Refusal::NotAllowed => format!(
            "{start} until you allow Git in this vault on this machine: run \u{201c}Git: Allow Git in this vault...\u{201d} from the command palette."
        ),
        Refusal::Impossible(why) => format!("{start}: {}.", shown_start(why, 600)),
    }
}

fn impossible(why: &str) -> String {
    format!(
        "Git cannot be allowed in this vault: {}",
        shown_start(why, 600)
    )
}

/// Three of `paths` by name, each cut short, since the vault chose the names,
/// and how many more there are.
fn named(paths: &[String]) -> String {
    const NAMED: usize = 3;
    let mut names: Vec<String> = (paths.iter().take(NAMED))
        .map(|name| format!("\u{201c}{}\u{201d}", shown_start(name, 80)))
        .collect();
    if paths.len() > NAMED {
        names.push(format!("{} more", paths.len() - NAMED));
    }
    names.join(", ")
}

/// What is said of a merge that stopped at a conflict. Scoria commits nothing
/// while a merge is open, so both ways out are a terminal's.
fn conflict_notice(files: &[String]) -> String {
    format!(
        "Git could not merge the changes it pulled. In conflict: {}. Resolve this and commit in a terminal, or undo the merge there with git merge --abort.",
        named(files)
    )
}

/// `done`, and the folders a commit left out.
fn with_left_out(done: &str, left_out: &[String]) -> String {
    if left_out.is_empty() {
        return done.to_string();
    }
    let why = match left_out.len() {
        1 => "a Git repository of its own",
        _ => "Git repositories of their own",
    };
    format!("{done}. Left out, as {why}: {}", named(left_out))
}

impl Workspace {
    /// The permit for the vault that is open.
    fn git_permit(&self) -> Result<Permit, Refusal> {
        match &self.state {
            Some(state) if !self.git_refused_here => Permit::of(&state.root),
            _ => Err(Refusal::NotAllowed),
        }
    }

    pub(super) fn git_allowed(&self) -> Option<bool> {
        self.state.as_ref().map(|_| self.git_permit().is_ok())
    }

    /// Starts the vault's auto-sync if it asks for one and Git is allowed
    /// here, and says so if it is not. Nothing of the vault runs to find out.
    pub(super) fn start_git_timer(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.git_auto_sync = AutoSync::Off;
        if let Some(text) = self.git_waits.take() {
            self.notices.expire_text(&text);
        }
        self.git_timer = Some(cx.spawn(async move |this, cx| {
            let Some(interval) = cx
                .background_executor()
                .spawn(async move { auto_sync_interval(&root) })
                .await
            else {
                return;
            };
            // The permit is asked for before the first wait, for the
            // notice, and again at every tick: the answer may have been
            // taken back in another window.
            let mut first = true;
            loop {
                let on = this.update(cx, |ws, cx| ws.auto_sync_tick(interval, first, cx));
                if !matches!(on, Ok(true)) {
                    return;
                }
                first = false;
                cx.background_executor().timer(interval).await;
            }
        }));
    }

    /// One turn of the auto-sync timer, the `first` as it starts, which
    /// syncs nothing yet. False ends the timer.
    fn auto_sync_tick(&mut self, interval: Duration, first: bool, cx: &mut Context<Self>) -> bool {
        match self.git_permit() {
            Ok(permit) => {
                self.git_auto_sync = AutoSync::On;
                if !first && !self.git_busy {
                    self.run_vault_git(Operation::Sync, permit, cx);
                }
                true
            }
            Err(refusal) => {
                self.git_auto_sync = AutoSync::Waiting;
                let text = waiting_notice(interval, &refusal);
                self.git_waits = Some(text.clone());
                self.report(text, cx);
                false
            }
        }
    }

    /// A Git command the person ran: done if Git is allowed here, asked
    /// about if it is not, and then done on a yes.
    pub(super) fn ask_vault_git(
        &mut self,
        operation: Operation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.is_none() {
            self.report("Open a Git vault first", cx);
            return;
        }
        match self.git_permit() {
            Ok(permit) => self.run_vault_git(operation, permit, cx),
            Err(Refusal::NotAllowed) => self.raise_git_question(Some(operation), window, cx),
            Err(Refusal::Impossible(why)) => self.report(impossible(&why), cx),
        }
    }

    /// "Git: Allow Git in this vault...".
    pub(super) fn ask_to_allow_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.is_none() {
            self.report("Open a Git vault first", cx);
            return;
        }
        match self.git_permit() {
            Ok(_) => self.report("Git is already allowed in this vault on this machine", cx),
            Err(Refusal::NotAllowed) => self.raise_git_question(None, window, cx),
            Err(Refusal::Impossible(why)) => self.report(impossible(&why), cx),
        }
    }

    fn raise_git_question(
        &mut self,
        then: Option<Operation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.vault_root() else {
            return;
        };
        let asked = match Asked::about(&root) {
            Ok(asked) => asked,
            Err(why) => {
                self.report(impossible(&why), cx);
                return;
            }
        };
        self.make_way(Modal::GitQuestion, window, cx);
        self.close_editor_suggest(cx);
        self.git_question
            .update(cx, |q, cx| q.open(asked, then, window, cx));
        self.modal = Modal::GitQuestion;
        cx.notify();
    }

    pub(super) fn on_git_question(
        &mut self,
        event: &GitQuestionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_modal(window, cx);
        let GitQuestionEvent::Allow { asked, then } = event else {
            return;
        };
        let Some(root) = self.vault_root() else {
            return;
        };
        // Refused if the vault that is open now is not the folder shown.
        if let Err(why) = git_consent::allow(asked, &root) {
            self.report(impossible(&why), cx);
            return;
        }
        self.git_refused_here = false;
        self.report(
            format!(
                "Git is allowed on this machine in {}",
                shown(&asked.folder().display().to_string())
            ),
            cx,
        );
        self.start_git_timer(root, cx);
        if let Some(operation) = then {
            self.ask_vault_git(*operation, window, cx);
        }
    }

    /// "Git: Stop allowing Git in this vault": no Git process is started
    /// from here on, by this window or another one on the same vault. One
    /// that is running is let finish.
    pub(super) fn withdraw_git(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root() else {
            self.report("Open a Git vault first", cx);
            return;
        };
        self.git_timer = None;
        if self.git_auto_sync == AutoSync::On {
            self.git_auto_sync = AutoSync::Waiting;
        }
        match git_consent::withdraw(&root) {
            Ok(()) => self.report("Git no longer runs in this vault on this machine", cx),
            Err(why) => {
                self.git_refused_here = true;
                self.report(
                    format!(
                        "Git no longer runs in this window, but the answer could not be removed and holds when the vault is opened again: {}",
                        shown_start(&why, 600)
                    ),
                    cx,
                );
            }
        }
    }

    fn run_vault_git(&mut self, operation: Operation, permit: Permit, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root() else {
            return;
        };
        if self.git_busy {
            self.report("Another vault Git operation is running", cx);
            return;
        }
        if matches!(
            operation,
            Operation::Commit | Operation::Pull | Operation::Sync
        ) {
            self.flush_save(cx);
            self.flush_preview_save(cx);
            let dirty_group = self.groups.iter().any(|group| {
                group.editor.read(cx).is_dirty()
                    || group.canvas.read(cx).is_dirty()
                    || group.bases.read(cx).is_dirty()
            });
            let dirty_preview = self
                .hover_preview
                .shown
                .iter()
                .filter_map(|preview| preview.editing.as_ref())
                .any(|editor| editor.read(cx).is_dirty());
            let dirty_embed = self
                .embed_views
                .all()
                .iter()
                .any(|view| view.read(cx).is_dirty());
            if dirty_group
                || dirty_preview
                || dirty_embed
                || self.editor.read(cx).is_dirty()
                || self.canvas.read(cx).is_dirty()
                || self.bases.read(cx).is_dirty()
            {
                self.report("Save all open files before running Git", cx);
                return;
            }
        }
        self.git_busy = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { operation.run(&permit) })
                .await;
            this.update(cx, |ws, cx| {
                ws.git_busy = false;
                if ws.vault_root().as_ref() != Some(&root) {
                    return;
                }
                match result {
                    Ok(Outcome::Status(text)) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        ws.report("Git status copied", cx);
                    }
                    Ok(Outcome::Diff { staged, unstaged }) => {
                        let diff = [("Staged", staged), ("Unstaged", unstaged)]
                            .into_iter()
                            .filter(|(_, text)| !text.is_empty())
                            .map(|(label, text)| format!("{label}\n{text}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        if diff.is_empty() {
                            ws.report("No staged or unstaged diff", cx);
                        } else {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(diff));
                            ws.report("Git diff copied", cx);
                        }
                    }
                    Ok(Outcome::Committed { made, left_out }) => {
                        let done = match made {
                            true => "Vault committed",
                            false => "No Git changes to commit",
                        };
                        ws.report(with_left_out(done, &left_out), cx);
                    }
                    Ok(Outcome::Pulled) => ws.report("Git pull complete", cx),
                    Ok(Outcome::Conflicted { files }) => ws.report(conflict_notice(&files), cx),
                    Ok(Outcome::Pushed) => ws.report("Git push complete", cx),
                    Ok(Outcome::Synced { left_out }) => {
                        ws.report(with_left_out("Vault synchronized", &left_out), cx);
                    }
                    Err(message) => ws.report(message, cx),
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_of_a_vault_that_waits_says_where_to_answer() {
        let minutes = |n: u64| Duration::from_secs(n * 60);
        let text = waiting_notice(minutes(15), &Refusal::NotAllowed);
        assert!(
            text.contains("every 15 minutes") && text.contains("Git: Allow Git in this vault...")
        );
        assert!(super::super::RUNNABLE.contains(&"scoria-git:allow"));
        assert!(scoria_commands::COMMAND_NAMES.contains("Git: Allow Git in this vault...\n"));
        let why = Refusal::Impossible("a\nb".into());
        assert_eq!(
            waiting_notice(minutes(1), &why),
            "This vault is set to commit and sync with Git every minute. That is off: a‹U+000A›b."
        );
    }

    #[test]
    fn folders_left_out_of_a_commit_are_named_plainly() {
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(with_left_out("Done", &[]), "Done");
        assert_eq!(
            with_left_out("Done", &names(&["a\nb"])),
            "Done. Left out, as a Git repository of its own: \u{201c}a‹U+000A›b\u{201d}"
        );
        let many = with_left_out("Done", &names(&["a", &"x".repeat(500), "c", "d", "e"]));
        assert!(many.ends_with("\u{201c}c\u{201d}, 2 more") && many.chars().count() < 200);
    }

    #[test]
    fn a_conflict_is_told_with_its_files_and_the_ways_out() {
        let files = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let text = conflict_notice(&files(&["Daily/a\nb.md"]));
        assert!(text.contains("In conflict: \u{201c}Daily/a‹U+000A›b.md\u{201d}. "));
        assert!(text.contains("commit in a terminal") && text.contains("git merge --abort"));
        let long = "x".repeat(500);
        let text = conflict_notice(&files(&[&long, &long, &long, "d", "e"]));
        assert!(
            text.contains(", 2 more. ") && text.chars().count() < 450,
            "{text}"
        );
    }

    /// Every operation goes by the name its command has in the palette,
    /// which is what the question says will run.
    #[test]
    fn an_operation_is_named_as_its_command() {
        for (id, operation) in [
            ("status", Operation::Status),
            ("diff", Operation::Diff),
            ("commit", Operation::Commit),
            ("pull", Operation::Pull),
            ("push", Operation::Push),
            ("sync", Operation::Sync),
        ] {
            let line = format!("scoria-git:{id}\t{}\n", operation.name());
            assert!(scoria_commands::COMMAND_NAMES.contains(&line), "{line}");
        }
    }
}
