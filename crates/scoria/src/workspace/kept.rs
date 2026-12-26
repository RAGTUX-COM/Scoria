//! Unsaved edits whose file cannot take them: another program changed the
//! file underneath them, or deleted it.
//!
//! Nothing here keeps a list of its own. What holds unsaved edits is asked
//! each time ([`Workspace::held`]): every group's note, canvas and base, a
//! note open in a canvas card, a base embedded in a note, an editing
//! popover, and the text of a view that is gone and could not be copied
//! ([`Loose`]). [`fate`] says what the file allows, from what is on disk
//! now, so a notice comes, changes and goes with the state it is about.
//! The one thing the disk cannot be asked is whether a write would work: a
//! save the system refused is remembered ([`FailedSaves`]) until one goes
//! through, and tried again meanwhile.
//!
//! Three things follow, described in
//! [[Development#Unsaved canvas and base edits, 2026-12-24]]:
//!
//! - a note's edits are merged with the other program's when the two are
//!   apart ([`scoria_text::merge`]);
//! - edits that cannot be saved stay where they are under a notice that
//!   stays too, with "Save a copy" and "Use the version on disk";
//! - whatever would drop such edits writes the copy first
//!   ([`Workspace::rescue`]).

use super::*;
use scoria_canvas::note_edit::same_note;

/// What is in a file, against what holds unsaved edits of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OnDisk {
    /// The bytes last read or written here.
    Known,
    /// The bytes a save would write: somebody wrote the same.
    Same,
    /// Another program's bytes.
    Other,
    Gone,
    Unreadable,
}

/// Why unsaved edits cannot be saved in their file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// Another program changed the file, in the way of the edits or in a
    /// file that is not merged (a canvas, a base).
    Changed,
    /// Undo took a merged change of another program out again: a save would
    /// write over that change.
    Undone,
    Gone,
    Unreadable,
    /// The view the edits were made in is gone, and the copy of them could
    /// not be written.
    NoCopy,
}

/// What becomes of unsaved edits at a save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// The file holds them already.
    Settled,
    Save,
    /// The other program's change goes in beside them, then both are saved.
    Merge,
    Refuse(Why),
}

/// The one rule for a note, a card's note, a canvas and a base. `withheld`
/// is [`scoria_text::TextBuffer::is_withheld`]; `mergeable` is asked only of
/// another program's bytes, and is always false for a canvas and a base.
pub(super) fn fate(disk: OnDisk, withheld: bool, mergeable: impl FnOnce() -> bool) -> Fate {
    match disk {
        OnDisk::Same => Fate::Settled,
        OnDisk::Gone => Fate::Refuse(Why::Gone),
        OnDisk::Unreadable => Fate::Refuse(Why::Unreadable),
        OnDisk::Known | OnDisk::Other if withheld => Fate::Refuse(Why::Undone),
        OnDisk::Known => Fate::Save,
        OnDisk::Other if mergeable() => Fate::Merge,
        OnDisk::Other => Fate::Refuse(Why::Changed),
    }
}

impl Why {
    /// The notice, in one sentence.
    fn message(self, path: &str) -> String {
        match self {
            Why::Changed => {
                format!("“{path}” was changed by another program. Your edits to it are not saved.")
            }
            Why::Undone => format!(
                "Undo took another program's change out of “{path}”. \
                 It is not saved over that change; redo puts it back."
            ),
            Why::Gone => {
                format!("“{path}” was deleted by another program. Your edits to it are not saved.")
            }
            Why::Unreadable => {
                format!("“{path}” cannot be read. Your edits to it are not saved.")
            }
            Why::NoCopy => {
                format!("Your edits to “{path}” are in no file: a copy could not be written.")
            }
        }
    }

    /// Whether there is a version on disk to go back to.
    fn has_file(self) -> bool {
        matches!(self, Why::Changed | Why::Undone)
    }

    fn word(self) -> &'static str {
        match self {
            Why::Changed => "changed",
            Why::Undone => "undone",
            Why::Gone => "deleted",
            Why::Unreadable => "unreadable",
            Why::NoCopy => "no-copy",
        }
    }
}

/// Edits whose view is gone and whose copy could not be written: kept here
/// until one can be.
pub(super) struct Loose {
    id: u64,
    path: String,
    contents: String,
}

/// What holds unsaved edits.
#[derive(Clone)]
pub(super) enum Holder {
    Note(Entity<Editor>),
    Canvas(Entity<CanvasView>),
    /// A note open in one of the canvas's cards.
    Card(Entity<CanvasView>),
    Base(Entity<BasesView>),
    Loose(u64),
}

/// Unsaved edits, wherever they are.
#[derive(Clone)]
pub(super) struct Held {
    /// The vault path of the file they were made in.
    path: String,
    /// The group whose leaf holds them and the file that leaf shows, which
    /// for a card's note is the canvas. `None` for an embedded base, a
    /// popover and a [`Loose`].
    leaf: Option<(u64, String)>,
    holder: Holder,
}

/// What a notice about unsaved edits is about, to find them again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct KeptKey {
    path: String,
    holder: String,
}

impl Held {
    fn key(&self) -> KeptKey {
        let holder = match &self.holder {
            Holder::Note(e) => format!("note {:?}", e.entity_id()),
            Holder::Canvas(c) => format!("canvas {:?}", c.entity_id()),
            Holder::Card(c) => format!("card {:?}", c.entity_id()),
            Holder::Base(b) => format!("base {:?}", b.entity_id()),
            Holder::Loose(id) => format!("loose {id}"),
        };
        KeptKey {
            path: self.path.clone(),
            holder,
        }
    }

    fn kind(&self) -> &'static str {
        match self.holder {
            Holder::Note(_) => "note",
            Holder::Canvas(_) => "canvas",
            Holder::Card(_) => "card",
            Holder::Base(_) => "base",
            Holder::Loose(_) => "loose",
        }
    }
}

/// Which held edits go when `closed` tabs do and `left` stay: those made in
/// a file one of the closed tabs shows or came from, unless a tab that stays
/// shows it.
fn goes_with(leaf: &str, closed: &[Tab], left: &[Tab]) -> bool {
    closed.iter().any(|t| {
        t.path.as_deref() == Some(leaf) || t.history.iter().any(|entry| entry.path == leaf)
    }) && !left.iter().any(|t| t.path.as_deref() == Some(leaf))
}

/// Whether `path` is the file or in the folder at `under`.
fn is_under(path: &str, under: &str) -> bool {
    path == under
        || path
            .strip_prefix(under)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether edits made in `held` are saved before the file or folder at
/// `deleted` is deleted in Scoria: what was typed in the two seconds the
/// autosave waits belongs in the copy the trash keeps. Not before a delete
/// that keeps no copy, and not for text that is in no view any more
/// (`loose`), which has no file to go into.
fn saved_before_delete(held: &str, loose: bool, deleted: &str, option: TrashOption) -> bool {
    option != TrashOption::None && !loose && is_under(held, deleted)
}

/// Whether edits made in `held` go with the file or folder at `deleted`,
/// deleted in Scoria: those in a view do. Text held without one (`loose`)
/// is there only because no copy of it could be written when its view
/// went, under a notice that says it is kept; deleting the file it was
/// typed in, or a folder above it, is not an answer to that notice.
fn goes_with_deleted(held: &str, loose: bool, deleted: &str) -> bool {
    !loose && is_under(held, deleted)
}

/// Where the file at `path` is after a rename in Scoria, `None` when it is
/// where it was. `renamed` lists the files that moved, and `moved` is what
/// was renamed, from and to. A file another program deleted is in no list,
/// but the edits kept of it belong beside where it was, and that folder is
/// now the one under the new name: left at the old path, their copy would
/// make the folder the user just renamed again.
pub(super) fn path_after(
    path: &str,
    renamed: &HashMap<&str, &str>,
    moved: (&str, &str),
) -> Option<String> {
    if let Some(new) = renamed.get(path) {
        return Some(new.to_string());
    }
    let (from, to) = (moved.0.trim_matches('/'), moved.1.trim_matches('/'));
    let rest = path.strip_prefix(from)?;
    (from != to && rest.starts_with('/')).then(|| format!("{to}{rest}"))
}

/// How often a save may find the file changed again after merging.
const MERGE_TRIES: usize = 3;

/// A file changed this short a time ago may still be being written: one
/// written in parts would be merged half, and the other half then lands in
/// the middle of what the save wrote.
const STILL_WRITTEN: Duration = Duration::from_secs(1);

/// How long a merge waits for a file that is never left alone (a log).
const WRITTEN_LONG_ENOUGH: Duration = Duration::from_secs(10);

/// Why a merge that can be done is not done yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waits {
    /// The other program may not be done with the file.
    Written,
    /// Something is open in the note ([`Editor::is_mid_input`]).
    Input,
}

/// Edits whose merge had to wait, since when, and for what if it still has
/// to. Forgotten once they are saved, not once they are merged: a file that
/// changes again before the save must not start the wait anew.
pub(super) struct MergeWait {
    key: KeptKey,
    since: Instant,
    on: Option<Waits>,
}

/// Whether the file at `path` was changed so short a time ago that whoever
/// did may not be done.
fn just_written(path: &Path) -> bool {
    let changed = std::fs::metadata(path).and_then(|m| m.modified());
    changed.is_ok_and(|at| at.elapsed().is_ok_and(|past| past < STILL_WRITTEN))
}

/// What a merge waits for. Edits that are about to go (`going`: their view
/// closes, the app quits) wait for nothing that is open in the note, which
/// goes with them. A file that may still be being written is not merged with
/// even then: the half that is there would be saved as the whole, under the
/// other program's hands. Such edits go to a copy instead.
fn waits_on(going: bool, input: bool, written: bool) -> Option<Waits> {
    match (input && !going, written) {
        (true, _) => Some(Waits::Input),
        (false, true) => Some(Waits::Written),
        (false, false) => None,
    }
}

/// A file as a save of Scoria's own left it. Two panes on one note with an
/// edit each save one after the other, and the second merges with what the
/// first wrote a moment before: that file is not one another program may
/// still be writing, and at quit the second pane's edits must not go to a
/// copy for it.
pub(super) struct OwnWrite {
    file: PathBuf,
    left: Option<Stamp>,
}

/// When a file was changed and how long it is.
type Stamp = (std::time::SystemTime, u64);

fn stamp(file: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

impl OwnWrite {
    fn of(file: &Path) -> Self {
        OwnWrite {
            file: file.to_path_buf(),
            left: stamp(file),
        }
    }

    /// Whether `file` is this one and nobody has written to it since.
    fn is_last_to(&self, file: &Path) -> bool {
        self.file == file && self.left.is_some() && self.left == stamp(file)
    }
}

/// A save that the file allowed and the system refused (a full disk, a file
/// or a share that takes no writes): the edits stay under a notice, and the
/// save is tried again until it goes through.
pub(super) struct FailedSave {
    key: KeptKey,
    /// The system's words for the last failure.
    error: String,
    tries: u32,
    /// The file and its folder as the failure left them.
    seen: Seen,
}

/// The saves that failed, and the timer of the next try.
#[derive(Default)]
pub(super) struct FailedSaves {
    list: Vec<FailedSave>,
    retry: Option<Task<()>>,
}

/// What can be told of a file and of its folder without reading them: when
/// they changed, how long they are, who may write. A change to either after
/// a save failed may be what the save waited for (the file made writable
/// again, room made beside it), and the save's own failure changes neither
/// once it is over.
type Seen = [Option<(Option<std::time::SystemTime>, u64, std::fs::Permissions)>; 2];

fn seen(file: &Path) -> Seen {
    let of = |path: &Path| {
        let meta = std::fs::symlink_metadata(path).ok()?;
        Some((meta.modified().ok(), meta.len(), meta.permissions()))
    };
    [of(file), file.parent().and_then(of)]
}

/// The longest a failed save waits for its next try.
const RETRY_AT_MOST: Duration = Duration::from_secs(60);

/// How long after its `tries`th failure a save is tried again: the
/// autosave's two seconds, then twice as long each time, a minute at most.
/// A disk that stays full is not written to every two seconds for hours.
fn retry_after(tries: u32) -> Duration {
    let doubled = 1u32
        .checked_shl(tries.saturating_sub(1))
        .unwrap_or(u32::MAX);
    AUTOSAVE_DELAY.saturating_mul(doubled).min(RETRY_AT_MOST)
}

/// The notice over edits whose save failed.
fn failed_message(path: &str, error: &str) -> String {
    format!(
        "“{path}” could not be saved: {error}. Your edits to it are not saved; \
         saving them is tried again until it works."
    )
}

/// How long after a refusal to quit or to leave the vault the same question
/// is refused again. Longer than a keyboard waits before it repeats a key
/// that is held down, and long enough for the notice to be on screen.
const REFUSED_FOR: Duration = Duration::from_secs(1);

/// Whether asking again to quit or to leave the vault goes through, with
/// edits that can be written nowhere: only when the same edits were refused
/// before (`same`), and that was not just now. Ctrl+Q pressed twice, or held
/// down until the key repeats, asked a second time before the refusal was
/// even drawn, and the edits went with the app unread.
fn gives_way(same: bool, since_refused: Option<Duration>) -> bool {
    same && since_refused.is_some_and(|since| since >= REFUSED_FOR)
}

/// Where the copies written as the vault at `root` was left are listed:
/// `kept-copies/<vault id>.json` under Scoria's configuration folder, beside
/// the fold records and never in the vault. The notice that names such a
/// copy goes with the window, so the list is what says it again when the
/// vault is opened next ([`Workspace::report_left_copies`]).
pub(super) fn left_copies_file(root: &Path) -> Option<PathBuf> {
    let dir = scoria_vault::registry::config_dir()?;
    let name = format!("{}.json", crate::fold::vault_id(root));
    Some(dir.join("kept-copies").join(name))
}

/// The list in `file`: each file whose edits went to a copy, and the copy.
/// A file that is missing or is something else lists nothing.
fn left_copies(file: &Path) -> Vec<(String, String)> {
    let bytes = std::fs::read(file).ok();
    let list = bytes.and_then(|b| serde_json::from_slice(&b).ok());
    list.unwrap_or_default()
}

/// Adds `copies` to the list in `file`, after those of an earlier leaving
/// that have not been said yet.
pub(super) fn note_left_copies(file: &Path, copies: &[(String, String)]) -> std::io::Result<()> {
    if copies.is_empty() {
        return Ok(());
    }
    let mut all = left_copies(file);
    all.extend(copies.iter().cloned());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, serde_json::to_vec(&all)?)
}

/// The list in `file`, which is then forgotten: each copy is said once.
pub(super) fn take_left_copies(file: &Path) -> Vec<(String, String)> {
    let all = left_copies(file);
    std::fs::remove_file(file).ok();
    all
}

/// What is said of a copy written as the vault was left.
fn left_copy_message(path: &str, copy: &str) -> String {
    format!(
        "When this vault was last closed, your unsaved edits to “{path}” could not \
         be saved in it. They are in “{copy}”."
    )
}

/// How many copies get a notice each. More would push the first ones off
/// the top of the window before anybody has read them.
const LEFT_COPIES_SAID: usize = 5;

/// The notices for `copies`, file and copy: one each, or one for all of
/// them when they are many, which names the first few copies.
fn left_copy_messages(copies: &[(String, String)]) -> Vec<String> {
    if copies.len() <= LEFT_COPIES_SAID {
        let one = |(path, copy): &(String, String)| left_copy_message(path, copy);
        return copies.iter().map(one).collect();
    }
    let named = LEFT_COPIES_SAID - 1;
    let names: Vec<String> = copies[..named]
        .iter()
        .map(|(_, copy)| format!("“{copy}”"))
        .collect();
    vec![format!(
        "When this vault was last closed, your unsaved edits to {} files could not be \
         saved in them. They are in copies beside them: {} and {} more.",
        copies.len(),
        names.join(", "),
        copies.len() - named
    )]
}

impl Workspace {
    // ----- what is held, and what its file allows ---------------------------------

    /// Everything that holds edits in no file, in every group and window.
    pub(super) fn held(&self, cx: &App) -> Vec<Held> {
        let mut out = Vec::new();
        let mut note = |editor: &Entity<Editor>, group: Option<u64>| {
            let e = editor.read(cx);
            if e.is_dirty() && !e.name.is_empty() && !e.is_scratch() {
                let path = e.name.to_string();
                out.push(Held {
                    leaf: group.map(|g| (g, path.clone())),
                    path,
                    holder: Holder::Note(editor.clone()),
                });
            }
        };
        for group in &self.groups {
            note(&group.editor, Some(group.id));
        }
        for shown in &self.hover_preview.shown {
            if let Some(editor) = &shown.editing {
                note(editor, None);
            }
        }
        for group in &self.groups {
            let canvas = group.canvas.read(cx);
            if let Some(path) = canvas.path() {
                let leaf = Some((group.id, path.to_string()));
                if canvas.is_dirty() {
                    out.push(Held {
                        path: path.to_string(),
                        leaf: leaf.clone(),
                        holder: Holder::Canvas(group.canvas.clone()),
                    });
                }
                for (path, _, _) in canvas.held_notes(cx) {
                    out.push(Held {
                        path,
                        leaf: leaf.clone(),
                        holder: Holder::Card(group.canvas.clone()),
                    });
                }
            }
            out.extend(held_base(&group.bases, Some(group.id), cx));
        }
        for view in self.embed_views.all() {
            out.extend(held_base(&view, None, cx));
        }
        out.extend(self.loose.iter().map(|l| Held {
            path: l.path.clone(),
            leaf: None,
            holder: Holder::Loose(l.id),
        }));
        out
    }

    /// The bytes a save would write, `None` once nothing is unsaved.
    fn contents_of(&self, held: &Held, cx: &App) -> Option<String> {
        match &held.holder {
            Holder::Note(e) => {
                let e = e.read(cx);
                e.is_dirty().then(|| e.file_contents())
            }
            Holder::Canvas(c) => {
                let c = c.read(cx);
                c.is_dirty().then(|| c.to_json())
            }
            Holder::Card(c) => c
                .read(cx)
                .held_notes(cx)
                .into_iter()
                .find(|(path, _, _)| same_note(path, &held.path))
                .map(|(_, _, write)| write.contents),
            Holder::Base(b) => {
                let b = b.read(cx);
                b.is_dirty().then(|| b.file_contents()).flatten()
            }
            Holder::Loose(id) => self
                .loose
                .iter()
                .find(|l| l.id == *id)
                .map(|l| l.contents.clone()),
        }
    }

    /// Every file with unsaved edits and the bytes a save would write.
    pub(super) fn unsaved_texts(&self, cx: &App) -> Vec<(String, String)> {
        let held = self.held(cx);
        let text = |held: &Held| Some((held.path.clone(), self.contents_of(held, cx)?));
        held.iter().filter_map(text).collect()
    }

    /// What the file allows now, with the bytes it was judged by.
    fn fate_of(&self, held: &Held, cx: &App) -> (Fate, Option<String>) {
        if let Holder::Loose(_) = held.holder {
            return (Fate::Refuse(Why::NoCopy), None);
        }
        let (Some(state), Some(contents)) = (self.state.as_ref(), self.contents_of(held, cx))
        else {
            return (Fate::Settled, None);
        };
        let raw = match std::fs::read_to_string(state.vault().absolute(&held.path)) {
            Ok(raw) => raw,
            Err(err) => {
                let disk = match err.kind() {
                    std::io::ErrorKind::NotFound => OnDisk::Gone,
                    _ => OnDisk::Unreadable,
                };
                return (fate(disk, false, || false), None);
            }
        };
        let disk = |known: bool| match (raw == contents, known) {
            (true, _) => OnDisk::Same,
            (_, true) => OnDisk::Known,
            _ => OnDisk::Other,
        };
        let fate = match &held.holder {
            Holder::Note(e) => {
                let e = e.read(cx);
                let known = e.disk_unchanged(&raw);
                fate(disk(known), e.is_withheld(), || e.can_merge(&raw))
            }
            Holder::Card(c) => {
                let c = c.read(cx);
                let write = c
                    .held_notes(cx)
                    .into_iter()
                    .find(|(path, _, _)| same_note(path, &held.path))
                    .map(|(_, _, write)| write);
                let known = write.as_ref().is_some_and(|w| w.before == raw);
                let withheld = write.is_some_and(|w| w.withheld);
                fate(disk(known), withheld, || {
                    c.can_merge_note(&held.path, &raw, cx)
                })
            }
            Holder::Canvas(c) => fate(disk(c.read(cx).matches_file(&raw)), false, || false),
            Holder::Base(b) => fate(disk(b.read(cx).matches_file(&raw)), false, || false),
            Holder::Loose(_) => Fate::Refuse(Why::NoCopy),
        };
        (fate, Some(raw))
    }

    // ----- saving ------------------------------------------------------------------

    /// Saves what `held` holds if its file takes it, with another program's
    /// change merged in first where that can be done. Says whether nothing
    /// is unsaved there any more.
    ///
    /// The bytes on disk are read and compared each time right before they
    /// are written over, also after a merge.
    pub(super) fn settle(&mut self, held: &Held, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.state.clone() else {
            return false;
        };
        let path = &held.path;
        for _ in 0..MERGE_TRIES {
            let Some(contents) = self.contents_of(held, cx) else {
                return true;
            };
            // The one place such bytes are written: the path is checked for
            // links and the open does not follow one, so a save can never
            // land outside the vault.
            let absolute = match state.vault().write_path(path) {
                Ok(absolute) => absolute,
                Err(err) => {
                    self.report(format!("{path} not saved: {err}"), cx);
                    return false;
                }
            };
            match self.fate_of(held, cx) {
                (Fate::Refuse(_), _) => {
                    self.merge_waits.retain(|w| w.key != held.key());
                    return false;
                }
                (Fate::Settled, _) => {
                    self.saved(held, &contents, &absolute, cx);
                    return true;
                }
                (Fate::Save, _) => {
                    // Synced: a failure that only shows once the bytes are
                    // on their way (a network share, a disk that fills) is
                    // one of this save, not of nobody.
                    match scoria_vault::write_no_follow_synced(&absolute, contents.as_bytes()) {
                        Ok(()) => {
                            self.own_writes.retain(|w| w.file != absolute);
                            self.own_writes.push(OwnWrite::of(&absolute));
                            self.saved(held, &contents, &absolute, cx);
                            self.report_saved(path, cx);
                        }
                        Err(err) => {
                            self.save_failed(held, &absolute, &err, cx);
                            return false;
                        }
                    }
                    cx.notify();
                    return true;
                }
                (Fate::Merge, raw) => {
                    let raw = raw.unwrap_or_default();
                    if !self.merge(held, &raw, cx) {
                        // Something is in the way of a merge for now
                        // (`merge_waits`): tried again once the next save is
                        // due.
                        self.schedule_save(cx);
                        return false;
                    }
                }
            }
        }
        self.schedule_save(cx);
        false
    }

    /// The file allowed the save of `held` and the system did not: the edits
    /// are kept under a notice that stays ([`Self::review_kept`], which
    /// every caller of a save runs), and the save is tried again later, each
    /// time later than the last ([`retry_after`]). A change to the file or
    /// its folder tries at once ([`Self::retry_held`]).
    fn save_failed(
        &mut self,
        held: &Held,
        absolute: &Path,
        err: &std::io::Error,
        cx: &mut Context<Self>,
    ) {
        let key = held.key();
        let before = self.failed_saves.list.iter().position(|f| f.key == key);
        let tries = before.map_or(0, |ix| self.failed_saves.list.remove(ix).tries) + 1;
        self.failed_saves.list.push(FailedSave {
            key,
            error: err.to_string(),
            tries,
            seen: seen(absolute),
        });
        // The soonest of them: one that just failed anew is tried before
        // one that has failed for an hour.
        let soonest = self.failed_saves.list.iter().map(|f| f.tries).min();
        let wait = retry_after(soonest.unwrap_or(tries));
        self.failed_saves.retry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |ws, cx| ws.retry_failed_saves(cx)).ok();
        }));
        cx.notify();
    }

    /// The vault is left: its failed saves and the timer of their next try
    /// are not the next vault's, where a group's editor is the same one and
    /// a note may have the same name.
    pub(super) fn forget_failed_saves(&mut self) {
        self.failed_saves = FailedSaves::default();
        self.own_writes.clear();
    }

    /// Tries every save again, as the autosave does and as quietly.
    fn retry_failed_saves(&mut self, cx: &mut Context<Self>) {
        self.failed_saves.retry = None;
        let autosaving = std::mem::replace(&mut self.autosaving, true);
        self.flush_save(cx);
        self.autosaving = autosaving;
    }

    /// `contents` is in the file, written here or by somebody else.
    fn saved(&mut self, held: &Held, contents: &str, absolute: &Path, cx: &mut Context<Self>) {
        self.merge_waits.retain(|w| w.key != held.key());
        self.failed_saves.list.retain(|f| f.key != held.key());
        let state = self.state.clone();
        match &held.holder {
            Holder::Note(e) => {
                e.update(cx, |e, _| e.settle_file(contents));
                // Another view of the note that holds nothing unsaved has
                // it as it is now: what is typed there next is typed into
                // this, and is not an edit of the older text for a merge to
                // fit beside these (two rows of the properties, one line
                // apart, cannot be).
                for other in self.other_views_of(e, &held.path, cx) {
                    other.update(cx, |e, cx| e.absorb(contents, cx));
                    self.reading_follows_editor(&other, cx);
                }
                if let Some(state) = state {
                    state.take_snapshot(&held.path, contents);
                }
                self.note_written(&held.path, cx);
            }
            Holder::Card(c) => {
                for editor in self.editors_holding(&held.path, cx) {
                    if !editor.read(cx).is_dirty() {
                        editor.update(cx, |e, cx| e.absorb(contents, cx));
                    }
                }
                if let Some(state) = state {
                    state.take_snapshot(&held.path, contents);
                }
                self.note_written(&held.path, cx);
                c.update(cx, |c, cx| c.note_saved(&held.path, contents, cx));
                self.files_changed(vec![absolute.to_path_buf()], cx);
            }
            Holder::Canvas(c) => c.update(cx, |c, _| c.mark_saved(contents.to_string())),
            Holder::Base(b) => b.update(cx, |b, _| b.mark_saved(contents.to_string())),
            Holder::Loose(_) => {}
        }
        cx.notify();
    }

    /// What the merge of `held` has to wait for, noted in `merge_waits`
    /// ([`waits_on`]).
    fn merge_waits_on(&mut self, held: &Held, cx: &App) -> Option<Waits> {
        let key = held.key();
        let since = self.merge_waits.iter().find(|w| w.key == key);
        let since = since.map_or_else(Instant::now, |w| w.since);
        let input = match &held.holder {
            Holder::Note(e) => e.read(cx).is_mid_input(),
            Holder::Card(c) => c.read(cx).note_mid_input(cx),
            _ => false,
        };
        let file = self
            .state
            .as_ref()
            .map(|s| s.vault().absolute(&held.path))
            .filter(|_| since.elapsed() < WRITTEN_LONG_ENOUGH);
        // Scoria's own save a moment ago is no other program at work. Only
        // asked of edits about to go: the others lose nothing by the wait.
        let own = |f: &Path| self.rescuing && self.own_writes.iter().any(|w| w.is_last_to(f));
        let written = file.is_some_and(|f| just_written(&f) && !own(&f));
        let on = waits_on(self.rescuing, input, written);
        self.merge_waits.retain(|w| w.key != key);
        self.merge_waits.push(MergeWait { key, since, on });
        on
    }

    /// Takes another program's `raw` in beside the edits `held` holds. Not
    /// while something open there has places in the text (a composition, a
    /// property field), unless the edits are about to go, and never while
    /// the file may still be being written.
    fn merge(&mut self, held: &Held, raw: &str, cx: &mut Context<Self>) -> bool {
        if self.merge_waits_on(held, cx).is_some() {
            return false;
        }
        let changed = match &held.holder {
            Holder::Note(e) => {
                let before = e.read(cx).text().to_string();
                if !e.update(cx, |e, cx| e.merge_file(raw, cx)) {
                    return false;
                }
                let e = e.clone();
                self.views_follow(&e, cx);
                e.read(cx).text() != before
            }
            Holder::Card(c) => {
                let merged = c.update(cx, |c, cx| c.merge_note(&held.path, raw, cx));
                if !merged {
                    return false;
                }
                merged
            }
            _ => return false,
        };
        if changed {
            let name = held.path.rsplit('/').next().unwrap_or(&held.path);
            self.report(
                format!("“{name}” has been modified externally, merging changes automatically."),
                cx,
            );
        }
        true
    }

    /// The text of `editor` was changed for it: the reading view of its
    /// group, and the panes when that group is the active one, follow it
    /// rather than the file, which is behind.
    pub(super) fn views_follow(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        let (path, text) = {
            let e = editor.read(cx);
            (e.name.to_string(), e.text().to_string())
        };
        let Some(state) = self.state.clone() else {
            return;
        };
        for group in &self.groups {
            if group.editor == *editor && group.reading.read(cx).path.as_deref() == Some(&*path) {
                let (path, text, state) = (path.clone(), text.clone(), state.clone());
                group
                    .reading
                    .update(cx, |r, cx| r.set_note_later(path, text, state, cx));
            }
        }
        if *editor == self.editor {
            self.count_note(&text);
            self.refresh_outline_from_buffer(cx);
        }
    }

    /// The open note's file was read and is not what the editor's unsaved
    /// edits were made in: they are merged now, or stay under a notice.
    pub(super) fn note_changed_underneath(&mut self, cx: &mut Context<Self>) {
        let id = self.editor.entity_id();
        let mine = |h: &Held| matches!(&h.holder, Holder::Note(e) if e.entity_id() == id);
        let Some(held) = self.held(cx).into_iter().find(mine) else {
            return;
        };
        if let (Fate::Merge, Some(raw)) = self.fate_of(&held, cx) {
            self.merge(&held, &raw, cx);
        }
        // Merged or not yet: the next save writes both, or tries again.
        if !matches!(self.fate_of(&held, cx).0, Fate::Refuse(_)) {
            self.schedule_save(cx);
        }
    }

    /// Whether edits made in the file at `path` are in no file, after a save.
    pub(super) fn holds_unsaved(&self, path: &str, cx: &App) -> bool {
        self.held(cx).iter().any(|h| same_note(&h.path, path))
    }

    /// Saves everything held in a view. Notes go before the cards on them,
    /// which then take what the tab wrote.
    pub(super) fn settle_all(&mut self, cx: &mut Context<Self>) {
        for held in self.held(cx) {
            if !matches!(held.holder, Holder::Loose(_)) {
                self.settle(&held, cx);
            }
        }
        self.review_kept(cx);
    }

    /// The editors showing the note at `path` besides `editor`, in a group
    /// or a popover, that can take the note's text as another view just
    /// wrote it ([`Editor::takes_a_save`]).
    fn other_views_of(&self, editor: &Entity<Editor>, path: &str, cx: &App) -> Vec<Entity<Editor>> {
        let groups = self.groups.iter().map(|g| &g.editor);
        let previews = self.hover_preview.shown.iter();
        groups
            .chain(previews.filter_map(|s| s.editing.as_ref()))
            .filter(|other| *other != editor)
            .filter(|other| {
                let other = other.read(cx);
                same_note(&other.name, path) && !other.is_scratch() && other.takes_a_save()
            })
            .cloned()
            .collect()
    }

    /// Writes one editor's buffer to its file, unless the file cannot take
    /// it.
    pub(super) fn write_buffer(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        let mine = |h: &Held| matches!(&h.holder, Holder::Note(e) if e == editor);
        if let Some(held) = self.held(cx).into_iter().find(mine) {
            self.settle(&held, cx);
            self.review_kept(cx);
        }
    }

    /// Saves the notes held in cards, the tabs' own edits of them first.
    pub(super) fn flush_card_notes(&mut self, cx: &mut Context<Self>) {
        let held = self.held(cx);
        for h in held.iter().filter(|h| matches!(h.holder, Holder::Card(_))) {
            self.settle_card(h, cx);
        }
    }

    fn settle_card(&mut self, held: &Held, cx: &mut Context<Self>) -> bool {
        for editor in self.editors_holding(&held.path, cx) {
            if editor.read(cx).is_dirty() {
                self.write_buffer(&editor, cx);
            }
        }
        self.settle(held, cx)
    }

    /// A card's editor closed holding `write`: saved, or `false` when the
    /// card (`card`, its canvas still showing it) has to open again with it.
    /// With no card to go back to, what cannot be saved is copied.
    pub(super) fn save_closed_card(
        &mut self,
        canvas: &Entity<CanvasView>,
        path: &str,
        write: &scoria_canvas::note_edit::NoteWrite,
        card: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if card {
            let mine = |h: &Held| {
                matches!(&h.holder, Holder::Card(c) if c == canvas) && same_note(&h.path, path)
            };
            let saved = match self.held(cx).into_iter().find(mine) {
                Some(held) => self.settle_card(&held, cx),
                None => true,
            };
            self.review_kept(cx);
            return saved;
        }
        // Whoever let the canvas go rescued what it held first, so this is
        // a write that nothing else has seen.
        let written = self.state.clone().map(|s| s.write_card_note(path, write));
        match written {
            Some(Ok(absolute)) => {
                self.note_written(path, cx);
                self.files_changed(vec![absolute], cx);
            }
            _ => {
                self.keep_loose(path, &write.contents);
                let loose = self.held(cx).into_iter().filter(|h| h.path == path);
                let loose = loose.filter(|h| matches!(h.holder, Holder::Loose(_)));
                self.rescue(loose.collect(), cx);
            }
        }
        true
    }

    // ----- the notices ----------------------------------------------------------------

    /// Puts the notices about edits that cannot be saved in step with the
    /// edits there are: one each, up for as long as they are held. Called
    /// after every save and every change to the vault's files.
    pub(super) fn review_kept(&mut self, cx: &mut Context<Self>) {
        if self.rescuing {
            return;
        }
        // An embedded base no note draws any more has nowhere to show what
        // it holds.
        let orphans = self.embed_views.take_orphans();
        if !orphans.is_empty() {
            let held = orphans.iter().filter_map(|v| held_base(v, None, cx));
            let held = held.collect();
            self.rescue(held, cx);
        }
        let mut wanted = Vec::new();
        let all = self.held(cx);
        self.merge_waits
            .retain(|w| all.iter().any(|h| h.key() == w.key));
        let failed = &mut self.failed_saves;
        failed.list.retain(|f| all.iter().any(|h| h.key() == f.key));
        if failed.list.is_empty() {
            failed.retry = None;
        }
        // Only the write that is the file's last change is asked for.
        self.own_writes.retain(|w| just_written(&w.file));
        for held in all {
            let group = held.leaf.as_ref().map(|(g, _)| *g);
            let window = self.window_of_group(group.unwrap_or(self.active_group_id()));
            // A merge that a save found waiting for what is open in the note
            // can wait for as long as that stays open, with nothing saved.
            // A popup is gone again before it is worth a word.
            let long = |w: &MergeWait| w.since.elapsed() >= AUTOSAVE_DELAY;
            let waits =
                |w: &MergeWait| w.on == Some(Waits::Input) && w.key == held.key() && long(w);
            let waits = self.merge_waits.iter().any(waits);
            let why = match self.fate_of(&held, cx).0 {
                Fate::Refuse(why) => why,
                Fate::Merge if waits => {
                    let message = format!(
                        "“{}” was changed by another program. Your edits to it are saved \
                         with that change once you leave the field you are typing in.",
                        held.path
                    );
                    wanted.push((held.key(), message, window, Vec::new()));
                    continue;
                }
                // The file would take them and the system did not: the same
                // two ways out, and a save that is tried again meanwhile.
                Fate::Save => {
                    let failed = |f: &&FailedSave| f.key == held.key();
                    if let Some(failed) = self.failed_saves.list.iter().find(failed) {
                        let message = failed_message(&held.path, &failed.error);
                        let actions = vec![NoticeAction::SaveCopy, NoticeAction::UseDisk];
                        wanted.push((held.key(), message, window, actions));
                    }
                    continue;
                }
                _ => continue,
            };
            let mut actions = vec![NoticeAction::SaveCopy];
            if why.has_file() {
                actions.push(NoticeAction::UseDisk);
            }
            wanted.push((held.key(), why.message(&held.path), window, actions));
        }
        if self.notices.keep_only(wanted) {
            cx.notify();
        }
    }

    /// A change to the vault's files may have made room for held edits: a
    /// merge that waited, a file put back as it was.
    pub(super) fn retry_held(&mut self, cx: &mut Context<Self>) {
        // A save that failed is tried at once when its file or folder is
        // not as the failure left it: made writable again, or with room
        // made beside it. Not for any change at all: a failed write is one
        // itself, and would be its own reason to write again.
        let absolute = |f: &FailedSave| {
            let state = self.state.as_ref()?;
            Some(state.vault().absolute(&f.key.path))
        };
        let changed = |f: &FailedSave| absolute(f).is_some_and(|at| seen(&at) != f.seen);
        if self.failed_saves.list.iter().any(changed) {
            self.retry_failed_saves(cx);
        }
        // The others have their own timer: a full disk would be written to
        // every two seconds otherwise, each failed write being a change.
        let failing = |h: &Held| self.failed_saves.list.iter().any(|f| f.key == h.key());
        if self.save_task.is_none()
            && self
                .held(cx)
                .iter()
                .any(|h| !failing(h) && !matches!(self.fate_of(h, cx).0, Fate::Refuse(_)))
        {
            self.schedule_save(cx);
        }
    }

    pub(super) fn describe_kept(&self, cx: &App) -> Value {
        let kept = self.held(cx).into_iter().filter_map(|held| {
            let failed = |f: &&FailedSave| f.key == held.key();
            let why = match self.fate_of(&held, cx).0 {
                Fate::Refuse(why) => why,
                Fate::Save => {
                    let failed = self.failed_saves.list.iter().find(failed)?;
                    return Some(json!({
                        "path": held.path,
                        "kind": held.kind(),
                        "why": "save-failed",
                        "error": failed.error,
                        "tries": failed.tries,
                        "actions": ["copy", "disk"],
                    }));
                }
                _ => return None,
            };
            Some(json!({
                "path": held.path,
                "kind": held.kind(),
                "why": why.word(),
                "actions": if why.has_file() { vec!["copy", "disk"] } else { vec!["copy"] },
            }))
        });
        Value::Array(kept.collect())
    }

    /// A button of the notice about the edits `key` names.
    pub(super) fn run_kept_action(
        &mut self,
        key: &KeptKey,
        action: NoticeAction,
        cx: &mut Context<Self>,
    ) -> Result<Option<String>, String> {
        let held = self.held(cx).into_iter().find(|h| h.key() == *key);
        let Some(held) = held else {
            self.review_kept(cx);
            return Err("those edits are not held any more".into());
        };
        let done = match action {
            NoticeAction::SaveCopy => self.save_copy_of(&held, cx).map(Some),
            _ => self.use_disk(&held, cx).map(|()| None),
        };
        if let Err(err) = &done {
            self.report(err.clone(), cx);
        }
        self.review_kept(cx);
        done
    }

    /// "Save a copy": the edits in a new file beside theirs, and the view
    /// back on the file as it is; on the copy when there is no file.
    fn save_copy_of(&mut self, held: &Held, cx: &mut Context<Self>) -> Result<String, String> {
        let copy = self.write_copy_of(held, cx)?;
        let on_screen = self.current.as_deref() == Some(&*held.path)
            || self.current.is_none() && self.detached.as_deref() == Some(&*held.path);
        let active = Some(self.active_group_id());
        let was_leaf = !matches!(held.holder, Holder::Card(_))
            && held.leaf.as_ref().map(|(g, _)| *g) == active
            && on_screen;
        if self.use_disk(held, cx).is_err() {
            self.discard(held, cx);
            if was_leaf {
                self.open_file(copy.clone(), None, cx);
            }
        }
        self.report(
            format!("Saved your edits to “{}” as “{copy}”.", held.path),
            cx,
        );
        Ok(copy)
    }

    /// The copy's bytes to disk, under a name nothing has.
    fn write_copy_of(&mut self, held: &Held, cx: &mut Context<Self>) -> Result<String, String> {
        let state = self.state.clone().ok_or("no vault is open")?;
        let contents = self
            .contents_of(held, cx)
            .ok_or("nothing is unsaved there")?;
        let copy = state.vault().write_copy(&held.path, &contents);
        let copy = copy.map_err(|e| {
            format!(
                "Could not save a copy of “{}”: {}. Your edits are kept.",
                held.path,
                e.user_message().trim_end_matches('.')
            )
        })?;
        self.files_changed(vec![state.vault().absolute(&copy)], cx);
        Ok(copy)
    }

    /// "Use the version on disk": the edits are given up for the file as it
    /// is, in a note as a step undo can take back. An error leaves them.
    fn use_disk(&mut self, held: &Held, cx: &mut Context<Self>) -> Result<(), String> {
        let state = self.state.clone().ok_or("no vault is open")?;
        let raw = std::fs::read_to_string(state.vault().absolute(&held.path))
            .map_err(|err| format!("Could not read {}: {err}", held.path))?;
        // Kept behind another file, there is no view to put the file in.
        let shown = held.leaf.as_ref().is_none_or(|(group, leaf)| {
            let at = match *group == self.active_group_id() {
                true => self.current.clone(),
                false => self
                    .group_ix(*group)
                    .map(|ix| &self.groups[ix])
                    .and_then(|g| g.tabs.get(g.active_tab))
                    .and_then(|t| t.path.clone()),
            };
            at.as_deref() == Some(leaf)
        });
        match &held.holder {
            Holder::Note(e) if shown => {
                e.update(cx, |e, cx| e.take_file(&raw, cx));
                self.views_follow(&e.clone(), cx);
            }
            Holder::Canvas(c) if shown => c.update(cx, |c, cx| c.reload(&raw, cx)),
            Holder::Base(b) if shown => b.update(cx, |b, cx| b.reload(&raw, cx)),
            _ => self.discard(held, cx),
        }
        cx.notify();
        Ok(())
    }

    // ----- edits about to be dropped -----------------------------------------------------

    /// `held` is about to go: what can still be saved is, and the rest is
    /// written to a copy the notice names. When even that fails the text is
    /// kept without a view ([`Loose`]) and the notice says so. Nothing of
    /// `held` is unsaved in its view afterwards.
    pub(super) fn rescue(&mut self, held: Vec<Held>, cx: &mut Context<Self>) {
        let nested = std::mem::replace(&mut self.rescuing, true);
        for held in held {
            if !matches!(held.holder, Holder::Loose(_)) && self.settle(&held, cx) {
                continue;
            }
            if let Some(contents) = self.copy_away(&held, cx) {
                if !matches!(held.holder, Holder::Loose(_)) {
                    self.keep_loose(&held.path, &contents);
                    self.discard(&held, cx);
                }
            }
        }
        self.rescuing = nested;
        // The window stays, and the notices of these copies with it.
        self.copied.clear();
        self.review_kept(cx);
    }

    /// Writes the copy and lets the edits go. What could not be written is
    /// answered, still held where it was.
    fn copy_away(&mut self, held: &Held, cx: &mut Context<Self>) -> Option<String> {
        let contents = self.contents_of(held, cx)?;
        match self.write_copy_of(held, cx) {
            Ok(copy) => {
                self.report(
                    format!(
                        "Your unsaved edits to “{}” could not be saved in it. \
                         They are in “{copy}”.",
                        held.path
                    ),
                    cx,
                );
                self.copied.push((held.path.clone(), copy));
                self.discard(held, cx);
                None
            }
            Err(err) => {
                self.report(err, cx);
                Some(contents)
            }
        }
    }

    fn keep_loose(&mut self, path: &str, contents: &str) {
        self.last_loose += 1;
        self.loose.push(Loose {
            id: self.last_loose,
            path: path.to_string(),
            contents: contents.to_string(),
        });
    }

    /// Everything one of a group's views holds, about to show another file.
    pub(super) fn rescue_view(&mut self, view: gpui::EntityId, cx: &mut Context<Self>) {
        let of_view = |h: &Held| match &h.holder {
            Holder::Note(e) => e.entity_id() == view,
            Holder::Canvas(c) | Holder::Card(c) => c.entity_id() == view,
            Holder::Base(b) => b.entity_id() == view,
            Holder::Loose(_) => false,
        };
        let held = self.held(cx).into_iter().filter(of_view).collect();
        self.rescue(held, cx);
    }

    /// Group `id` closes, with everything its views and the bases embedded
    /// in its note hold.
    pub(super) fn rescue_group(&mut self, id: u64, cx: &mut Context<Self>) {
        let of_group = |h: &Held| h.leaf.as_ref().is_some_and(|(g, _)| *g == id);
        let held = self.held(cx).into_iter().filter(of_group).collect();
        self.rescue(held, cx);
        if let Some(ix) = self.group_ix(id) {
            let group = &self.groups[ix];
            for host in [group.editor.entity_id(), group.reading.entity_id()] {
                self.embed_views.forget(host, cx);
            }
            self.review_kept(cx);
        }
    }

    /// Tabs of the active group were closed, `left` stay.
    pub(super) fn rescue_tabs(&mut self, closed: &[Tab], left: &[Tab], cx: &mut Context<Self>) {
        let id = self.active_group_id();
        let going = |h: &Held| {
            h.leaf
                .as_ref()
                .is_some_and(|(g, leaf)| *g == id && goes_with(leaf, closed, left))
        };
        let held: Vec<Held> = self.held(cx).into_iter().filter(going).collect();
        if !held.is_empty() {
            self.rescue(held, cx);
        }
    }

    /// The popovers from the `keep`th on close. Their edits were just tried.
    pub(super) fn rescue_previews(&mut self, keep: usize, cx: &mut Context<Self>) {
        let going: Vec<Entity<Editor>> = self.hover_preview.shown[keep..]
            .iter()
            .filter_map(|s| s.editing.clone())
            .collect();
        for editor in going {
            if editor.read(cx).is_dirty() {
                self.rescue_view(editor.entity_id(), cx);
            }
        }
    }

    /// Everything unsaved, before the vault or the app goes. False, with a
    /// notice, when some of it could be written nowhere: whoever asked must
    /// not go on, and the edits are where they were. Asked again with the
    /// same edits still held, it gives up and answers true, or a full disk
    /// would keep the app open for good; but not when it is asked again at
    /// once ([`gives_way`]).
    pub(super) fn rescue_all(&mut self, cx: &mut Context<Self>) -> bool {
        let mut left = Vec::new();
        let nested = std::mem::replace(&mut self.rescuing, true);
        for held in self.held(cx) {
            if matches!(held.holder, Holder::Loose(_)) || !self.settle(&held, cx) {
                let contents = self.copy_away(&held, cx);
                left.extend(contents.map(|c| (held.path.clone(), c)));
            }
        }
        self.rescuing = nested;
        self.note_copies_for_next_time();
        self.review_kept(cx);
        let since = self.refused_at.map(|at| at.elapsed());
        let asked_before = gives_way(left == self.given_up, since);
        if !left.is_empty() && !asked_before {
            let names: Vec<&str> = left.iter().map(|(path, _)| path.as_str()).collect();
            let names = names.join(", ");
            self.report(
                format!("Your edits to {names} are in no file. Do that again to lose them."),
                cx,
            );
        }
        let safe = left.is_empty() || asked_before;
        // Every refusal starts the wait again, so a key that is held down
        // never gets through.
        self.refused_at = (!safe).then(Instant::now);
        self.given_up = left;
        safe
    }

    /// "Reload app without saving": edits the next save would have written
    /// are dropped, as Obsidian drops them, and named. Those it could not
    /// have written as they are go to a copy. False when one could not be.
    pub(super) fn rescue_for_reload(&mut self, cx: &mut Context<Self>) -> bool {
        self.save_task = None;
        self.preview_save_task = None;
        let mut safe = true;
        for held in self.held(cx) {
            match self.fate_of(&held, cx).0 {
                Fate::Save => {
                    self.report(format!("Discarded the unsaved edits in {}", held.path), cx);
                    self.discard(&held, cx);
                }
                Fate::Settled => self.discard(&held, cx),
                Fate::Merge | Fate::Refuse(_) => {
                    let nested = std::mem::replace(&mut self.rescuing, true);
                    safe &= self.copy_away(&held, cx).is_none();
                    self.rescuing = nested;
                }
            }
        }
        if safe {
            self.note_copies_for_next_time();
        }
        safe || self.rescue_all(cx)
    }

    /// The copies just written are named in notices of a window that is
    /// about to go, or of a vault about to be left: they are listed outside
    /// the vault, to be said when it opens next. A list that cannot be
    /// written is done without; the copies are beside their files.
    fn note_copies_for_next_time(&mut self) {
        let copied = std::mem::take(&mut self.copied);
        let file = self.state.as_ref().and_then(|s| left_copies_file(&s.root));
        if let Some(file) = file {
            note_left_copies(&file, &copied).ok();
        }
    }

    /// The vault has opened: says which copies were written as it was last
    /// left, by quitting among other ways, when nobody could read the
    /// notice. One that is gone since is not named, and many are named in
    /// one notice.
    pub(super) fn report_left_copies(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let Some(file) = left_copies_file(&state.root) else {
            return;
        };
        // The list is outside the vault and anything may be in it: only a
        // file in the vault is named, and no link; or a copy a termination
        // or a panic put in the vault's folder beside the list, when the
        // vault took none ([`sudden_exit::write_rescue`]).
        let there = |copy: &str| {
            state.vault().write_path(copy).is_ok_and(|at| at.is_file())
                || sudden_exit::is_outside_copy(&file, copy)
        };
        let mut copies = take_left_copies(&file);
        copies.retain(|(_, copy)| there(copy));
        for message in left_copy_messages(&copies) {
            self.report(message, cx);
        }
    }

    /// The file or folder at `path` is about to go to the trash: edits made
    /// in it are saved first, so the copy in the trash holds them
    /// ([`saved_before_delete`]), what a field open in it holds among them
    /// ([`Self::commit_fields_under`]). Those their file cannot take (another
    /// program changed or deleted it, it cannot be written) are written to a
    /// copy beside it under a notice, as they are when their tab closes; for
    /// a folder that copy is trashed with the rest.
    ///
    /// Nothing is let go of here: the delete may still fail, and the edits
    /// are then where they were ([`Self::discard_deleted`] lets go of them
    /// once the file has gone). Answered are the edits no copy could be
    /// written of, file and text, for [`Self::keep_undeleted`]. No "saved"
    /// notice: Obsidian shows nothing for a delete.
    pub(super) fn save_before_delete(
        &mut self,
        path: &str,
        cx: &mut Context<Self>,
    ) -> Vec<(String, String)> {
        let Some(option) = self.state.as_ref().map(|s| s.trash_option()) else {
            return Vec::new();
        };
        if option != TrashOption::None {
            self.commit_fields_under(path, cx);
        }
        let going = |h: &Held| {
            let loose = matches!(h.holder, Holder::Loose(_));
            saved_before_delete(&h.path, loose, path, option)
        };
        let held: Vec<Held> = self.held(cx).into_iter().filter(going).collect();
        let mut left = Vec::new();
        let nested = std::mem::replace(&mut self.rescuing, true);
        let quiet = std::mem::replace(&mut self.autosaving, true);
        for held in held {
            if self.settle(&held, cx) {
                continue;
            }
            let Some(contents) = self.contents_of(&held, cx) else {
                continue;
            };
            match self.write_copy_of(&held, cx) {
                Ok(copy) => self.report(
                    format!(
                        "Your unsaved edits to “{}” could not be saved in it. \
                         They are in “{copy}”.",
                        held.path
                    ),
                    cx,
                ),
                Err(err) => {
                    self.report(err, cx);
                    left.push((held.path.clone(), contents));
                }
            }
        }
        self.autosaving = quiet;
        self.rescuing = nested;
        left
    }

    /// What an open field of a note at or under `path` holds was typed
    /// too, and is in no text until the field is written
    /// ([`Editor::commit_open_fields`]): written here, it is among the edits
    /// [`Self::save_before_delete`] saves into the file the trash takes. A
    /// canvas there writes the field of the card open in it. Fields of
    /// other files stay open: nothing takes their text.
    fn commit_fields_under(&mut self, path: &str, cx: &mut Context<Self>) {
        let mut editors: Vec<Entity<Editor>> =
            self.groups.iter().map(|g| g.editor.clone()).collect();
        let previews = self.hover_preview.shown.iter();
        editors.extend(previews.filter_map(|s| s.editing.clone()));
        for editor in editors {
            if is_under(&editor.read(cx).name, path) {
                editor.update(cx, |e, cx| {
                    e.commit_open_fields(cx);
                });
            }
        }
        let canvases: Vec<Entity<CanvasView>> =
            self.groups.iter().map(|g| g.canvas.clone()).collect();
        for canvas in canvases {
            if canvas.read(cx).path().is_some_and(|p| is_under(p, path)) {
                canvas.update(cx, |c, cx| c.commit_open_fields(cx));
            }
        }
    }

    /// The file or folder was deleted, and `left` is what
    /// [`Self::save_before_delete`] could write nowhere: kept without a view
    /// under its notice, which offers to write the copy again.
    pub(super) fn keep_undeleted(&mut self, left: Vec<(String, String)>, cx: &mut Context<Self>) {
        for (path, contents) in &left {
            self.keep_loose(path, contents);
        }
        self.review_kept(cx);
    }

    /// The file or folder at `path` was deleted in Scoria: edits made in it
    /// go with it ([`goes_with_deleted`]). A card's edit of a note that is
    /// still there does not go with its canvas.
    pub(super) fn discard_deleted(&mut self, path: &str, cx: &mut Context<Self>) {
        let mut cards = Vec::new();
        for held in self.held(cx) {
            let loose = matches!(held.holder, Holder::Loose(_));
            if goes_with_deleted(&held.path, loose, path) {
                self.discard(&held, cx);
            } else if held.leaf.as_ref().is_some_and(|(_, l)| is_under(l, path)) {
                cards.push(held);
            }
        }
        self.rescue(cards, cx);
    }

    /// Lets go of the edits. What the view shows then is nobody's: a view
    /// that stays up is given its file by the caller.
    fn discard(&mut self, held: &Held, cx: &mut Context<Self>) {
        match &held.holder {
            Holder::Note(e) => {
                let kept_behind = held.leaf.is_some();
                e.update(cx, |e, cx| {
                    e.discard_edits();
                    if kept_behind {
                        e.set_text("", String::new(), cx);
                    }
                });
            }
            Holder::Canvas(c) => c.update(cx, |c, cx| {
                c.discard_edits();
                // A card's edit of its note is not the canvas's.
                if !c.holds_unsaved(cx) {
                    c.release(cx);
                }
            }),
            Holder::Card(c) => c.update(cx, |c, cx| c.give_up_note(&held.path, cx)),
            Holder::Base(b) => b.update(cx, |b, cx| {
                b.discard_edits();
                if !b.is_embedded() {
                    b.release(cx);
                }
            }),
            Holder::Loose(id) => self.loose.retain(|l| l.id != *id),
        }
        // The line over a view that belongs to no file goes with it.
        if let Some((group, leaf)) = &held.leaf {
            let of_leaf = |d: &Option<SharedString>| d.as_deref() == Some(&**leaf);
            if *group == self.active_group_id() && of_leaf(&self.detached) {
                self.detached = None;
            }
            if let Some(ix) = self.group_ix(*group) {
                if of_leaf(&self.groups[ix].detached) {
                    self.groups[ix].detached = None;
                }
            }
        }
    }

    /// Files were renamed in Scoria: what is unsaved follows them, to where
    /// `after` says each file is now ([`path_after`]).
    pub(super) fn kept_renamed(
        &mut self,
        after: &dyn Fn(&str) -> Option<String>,
        cx: &mut Context<Self>,
    ) {
        for group in &self.groups {
            group.canvas.update(cx, |c, cx| c.renamed(after, cx));
        }
        let mut bases: Vec<Entity<BasesView>> =
            self.groups.iter().map(|g| g.bases.clone()).collect();
        bases.extend(self.embed_views.all());
        for view in bases {
            view.update(cx, |b, _| {
                if let Some(new) = b.path().and_then(after) {
                    b.renamed(&new);
                }
            });
        }
        for shown in &self.hover_preview.shown {
            if let Some(editor) = &shown.editing {
                editor.update(cx, |e, _| {
                    if let Some(new) = after(e.name.as_ref()) {
                        e.set_name(new);
                    }
                });
            }
        }
        for loose in &mut self.loose {
            if let Some(new) = after(&loose.path) {
                loose.path = new;
            }
        }
        // The line over a view whose file is gone names the file, and is
        // how that view is found again.
        let groups = self.groups.iter_mut().map(|g| &mut g.detached);
        for detached in groups.chain([&mut self.detached]) {
            if let Some(new) = detached.as_deref().and_then(after) {
                *detached = Some(new.into());
            }
        }
    }

    // ----- the notices' buttons, from the keyboard and the socket ------------------------

    /// The buttons of the notices in window `here`, newest notice first.
    fn notice_buttons(&self, here: Option<u64>) -> Vec<(u64, NoticeAction)> {
        let open = |id| self.popout_open(id);
        let shown: Vec<&Notice> = self.notices.in_window(here, &open).collect();
        shown
            .iter()
            .rev()
            .flat_map(|n| n.actions.iter().map(|a| (n.id, *a)))
            .collect()
    }

    /// F6: the keyboard to the newest notice's first button, in the window
    /// it was pressed in. Nothing when no notice there has one.
    pub(super) fn focus_notice(
        &mut self,
        _: &FocusNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.popout_of_window(window.window_handle());
        if let Some(first) = self.notice_buttons(here).first() {
            self.notice_pick = Some(*first);
            window.focus(&self.notice_focus, cx);
            cx.notify();
        }
    }

    /// Which button the keyboard is on: the picked one, or the first when
    /// that notice went.
    pub(super) fn picked_notice(&self, here: Option<u64>) -> Option<(u64, NoticeAction)> {
        let buttons = self.notice_buttons(here);
        let picked = self.notice_pick.filter(|p| buttons.contains(p));
        picked.or(buttons.first().copied())
    }

    pub(super) fn notice_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.popout_of_window(window.window_handle());
        let buttons = self.notice_buttons(here);
        let at = self
            .picked_notice(here)
            .and_then(|p| buttons.iter().position(|b| *b == p));
        let step = match event.keystroke.key.as_str() {
            "tab" if event.keystroke.modifiers.shift => buttons.len().saturating_sub(1),
            "left" | "up" => buttons.len().saturating_sub(1),
            "tab" | "right" | "down" => 1,
            "enter" | "space" => {
                if let Some((id, action)) = at.map(|ix| buttons[ix]) {
                    self.press_notice(id, action, cx).ok();
                }
                // The next notice's buttons, or back to the note.
                if self.notice_buttons(here).is_empty() {
                    self.focus_main(window, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            "escape" => {
                self.focus_main(window, cx);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            _ => return,
        };
        self.notice_pick = at.map(|ix| buttons[(ix + step) % buttons.len()]);
        cx.stop_propagation();
        cx.notify();
    }

    /// A notice's button, however it was pressed. The copy's path, for
    /// "Save a copy".
    pub(super) fn press_notice(
        &mut self,
        id: u64,
        action: NoticeAction,
        cx: &mut Context<Self>,
    ) -> Result<Option<String>, String> {
        let kept = self.notices.live.iter().find(|n| n.id == id);
        let kept = kept.and_then(|n| n.kept.clone());
        self.notices.expire(id);
        cx.notify();
        match (action, kept) {
            (NoticeAction::UndoMigration, _) => {
                self.undo_migration(cx);
                Ok(None)
            }
            (_, Some(key)) => self.run_kept_action(&key, action, cx),
            (_, None) => Err("that notice is about no edits".into()),
        }
    }

    /// The socket's `notice_action`: the newest notice with that button,
    /// about `path` when one is given.
    pub fn notice_action(
        &mut self,
        action: &str,
        path: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let action = match action {
            "copy" => NoticeAction::SaveCopy,
            "disk" => NoticeAction::UseDisk,
            "undo" => NoticeAction::UndoMigration,
            other => return Err(format!("no notice action {other}; one of copy, disk, undo")),
        };
        // The file may have changed too short a time ago for a notice.
        self.review_kept(cx);
        let of_path = |n: &&Notice| {
            path.is_none_or(|p| n.kept.as_ref().is_some_and(|k| same_note(&k.path, p)))
        };
        let mut shown = self.notices.live.iter().rev().filter(of_path);
        let id = shown
            .find(|n| n.actions.contains(&action))
            .map(|n| n.id)
            .ok_or("no notice on screen offers that")?;
        let copy = self.press_notice(id, action, cx)?;
        Ok(json!({"ok": true, "copy": copy}))
    }
}

/// A base view's unsaved edits, in a leaf of `group` or embedded.
fn held_base(view: &Entity<BasesView>, group: Option<u64>, cx: &App) -> Option<Held> {
    let base = view.read(cx);
    let path = base.path().filter(|_| base.is_dirty())?.to_string();
    Some(Held {
        leaf: group.map(|g| (g, path.clone())),
        path,
        holder: Holder::Base(view.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another program's bytes are written over in no case: a save is
    /// answered only for the bytes last read or written here, and never for
    /// a text undo took such a change out of.
    #[test]
    fn edits_are_saved_only_over_what_was_read() {
        for withheld in [false, true] {
            for mergeable in [false, true] {
                let of = |disk| fate(disk, withheld, || mergeable);
                assert_eq!(of(OnDisk::Same), Fate::Settled);
                assert_eq!(of(OnDisk::Gone), Fate::Refuse(Why::Gone));
                assert_eq!(of(OnDisk::Unreadable), Fate::Refuse(Why::Unreadable));
                let undone = Fate::Refuse(Why::Undone);
                let known = if withheld { undone } else { Fate::Save };
                assert_eq!(of(OnDisk::Known), known);
                let other = match (withheld, mergeable) {
                    (true, _) => undone,
                    (_, true) => Fate::Merge,
                    _ => Fate::Refuse(Why::Changed),
                };
                assert_eq!(of(OnDisk::Other), other);
            }
        }
    }

    #[test]
    fn the_version_on_disk_is_offered_only_when_there_is_one() {
        assert!(Why::Changed.has_file() && Why::Undone.has_file());
        assert!(!Why::Gone.has_file() && !Why::Unreadable.has_file() && !Why::NoCopy.has_file());
    }

    /// A file is left alone for a moment after each write to it. A clock
    /// that is ahead (a network share's) does not make that for good.
    #[test]
    fn a_file_just_changed_may_still_be_being_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("N.md");
        let file = std::fs::File::create(&path).unwrap();
        let now = std::time::SystemTime::now();
        assert!(just_written(&path));
        file.set_modified(now - STILL_WRITTEN * 2).unwrap();
        assert!(!just_written(&path));
        file.set_modified(now + STILL_WRITTEN * 60).unwrap();
        assert!(!just_written(&path));
        assert!(!just_written(&dir.path().join("gone")));
    }

    /// Edits about to go wait for nothing open in their note, but are never
    /// merged with a file another program may still be writing: quitting
    /// then saved the half that was there.
    #[test]
    fn a_file_still_being_written_is_not_merged_with_even_at_quit() {
        for going in [false, true] {
            assert_eq!(waits_on(going, false, true), Some(Waits::Written));
            assert_eq!(waits_on(going, false, false), None);
        }
        assert_eq!(waits_on(false, true, false), Some(Waits::Input));
        assert_eq!(waits_on(false, true, true), Some(Waits::Input));
        assert_eq!(waits_on(true, true, false), None);
        assert_eq!(waits_on(true, true, true), Some(Waits::Written));
    }

    /// A failed save is tried again after the autosave's two seconds, then
    /// later each time, and every minute for as long as it goes on failing.
    #[test]
    fn a_failed_save_is_tried_again_later_each_time() {
        let secs = |tries| retry_after(tries).as_secs();
        assert_eq!(
            [secs(0), secs(1), secs(2), secs(3), secs(4)],
            [2, 2, 4, 8, 16]
        );
        assert_eq!(
            [secs(5), secs(6), secs(7), secs(40), secs(u32::MAX)],
            [32, 60, 60, 60, 60]
        );
        let said = failed_message("F/N.md", "Permission denied (os error 13)");
        assert!(said.contains("“F/N.md” could not be saved: Permission denied (os error 13)."));
    }

    /// What a failed save remembers of its file and folder is the same when
    /// asked again, so its own failure starts no new try; it differs once
    /// the file is made writable, or changed, or its folder is.
    #[cfg(unix)]
    #[test]
    fn a_failed_save_sees_its_file_or_folder_change() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("N.md");
        std::fs::write(&path, "old\n").unwrap();
        let mode = |m| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(m));
        mode(0o444).unwrap();
        let failed = seen(&path);
        assert!(failed == seen(&path));
        mode(0o644).unwrap();
        assert!(failed != seen(&path));
        mode(0o444).unwrap();
        assert!(failed == seen(&path));
        // Room made beside it: another file of the folder goes.
        let other = dir.path().join("Big.bin");
        let old = std::time::SystemTime::now() - Duration::from_secs(60);
        std::fs::write(&other, "x").unwrap();
        let folder = std::fs::File::open(dir.path()).unwrap();
        folder.set_modified(old).unwrap();
        let failed = seen(&path);
        std::fs::remove_file(&other).unwrap();
        assert!(failed != seen(&path));
        // A file that is gone is seen as that, beside its folder.
        std::fs::remove_file(&path).unwrap();
        assert!(seen(&path)[0].is_none() && seen(&path)[1].is_some());
    }

    /// A file is Scoria's own last write until anybody writes to it again,
    /// with other bytes or with as many, and no other file is.
    #[test]
    fn a_file_is_ones_own_write_until_it_is_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("N.md");
        std::fs::write(&path, "mine\n").unwrap();
        let own = OwnWrite::of(&path);
        assert!(own.is_last_to(&path));
        assert!(!own.is_last_to(&dir.path().join("M.md")));
        let later = std::time::SystemTime::now() + Duration::from_secs(1);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(later).unwrap();
        assert!(!own.is_last_to(&path));
        let own = OwnWrite::of(&path);
        std::fs::write(&path, "theirs, longer\n").unwrap();
        file.set_modified(later).unwrap();
        assert!(!own.is_last_to(&path));
        // A file that was not there when it was asked about is nobody's.
        let gone = dir.path().join("Gone.md");
        let own = OwnWrite::of(&gone);
        assert!(!own.is_last_to(&gone));
        std::fs::write(&gone, "back\n").unwrap();
        assert!(!own.is_last_to(&gone));
    }

    fn tab(path: Option<&str>, came_from: &[&str]) -> Tab {
        let mut tab = Tab::empty(ViewMode::Reading);
        tab.path = path.map(str::to_string);
        let entry = |p: &&str| HistoryEntry::new(p.to_string(), ViewMode::Reading);
        tab.history = came_from.iter().map(entry).collect();
        tab
    }

    #[test]
    fn a_closed_tab_takes_the_edits_made_in_it_and_no_others() {
        let note = tab(Some("N.md"), &["N.md"]);
        // An image opened over the note, whose edits are kept behind it.
        let image = tab(Some("P.png"), &["N.md", "P.png"]);
        let other = tab(Some("O.md"), &["O.md"]);
        assert!(goes_with("N.md", std::slice::from_ref(&note), &[]));
        assert!(goes_with(
            "N.md",
            std::slice::from_ref(&image),
            std::slice::from_ref(&other)
        ));
        assert!(!goes_with(
            "N.md",
            std::slice::from_ref(&other),
            std::slice::from_ref(&image)
        ));
        // Another tab still shows it.
        assert!(!goes_with("N.md", &[image], &[note]));
    }

    #[test]
    fn a_folder_holds_what_is_in_it() {
        assert!(is_under("F/N.md", "F") && is_under("F/G/N.md", "F") && is_under("F.md", "F.md"));
        assert!(!is_under("Fa/N.md", "F") && !is_under("F.md", "F") && !is_under("F", "F/N.md"));
    }

    /// What was typed is in the trashed copy: the file's own edits and those
    /// of everything in a folder are saved before either trash takes it.
    /// A permanent delete keeps no copy to save them into, and text held
    /// without a view has no file.
    #[test]
    fn edits_are_saved_before_their_file_goes_to_the_trash() {
        for option in [TrashOption::System, TrashOption::Local] {
            assert!(saved_before_delete("N.md", false, "N.md", option));
            assert!(saved_before_delete("F/G/B.canvas", false, "F", option));
            assert!(!saved_before_delete("Fa/N.md", false, "F", option));
            assert!(!saved_before_delete("N.md", true, "N.md", option));
        }
        let none = TrashOption::None;
        assert!(!saved_before_delete("N.md", false, "N.md", none));
    }

    /// Deleting a file lets go of what a view holds of it and of everything
    /// in its folder, and never of text kept because no copy could be
    /// written: that went silently, under a notice saying it was kept.
    #[test]
    fn a_delete_takes_the_views_edits_and_leaves_text_kept_without_a_copy() {
        assert!(goes_with_deleted("N.md", false, "N.md"));
        assert!(goes_with_deleted("F/G/N.md", false, "F"));
        assert!(!goes_with_deleted("Fa/N.md", false, "F"));
        assert!(!goes_with_deleted("N.md", true, "N.md"));
        assert!(!goes_with_deleted("F/N.md", true, "F"));
    }

    /// Edits kept of a canvas, a base or a note follow a rename in Scoria:
    /// the file's own, its folder's, and its folder's when another program
    /// deleted the file and no list names it.
    #[test]
    fn kept_edits_follow_a_rename_also_of_a_file_that_is_gone() {
        let listed = [
            ("F/In.canvas", "G/In.canvas"),
            ("F/Sub/B.base", "G/Sub/B.base"),
        ];
        let renamed: HashMap<&str, &str> = listed.into_iter().collect();
        let after = |path: &str| path_after(path, &renamed, ("F", "G"));
        assert_eq!(after("F/In.canvas").as_deref(), Some("G/In.canvas"));
        assert_eq!(after("F/Sub/B.base").as_deref(), Some("G/Sub/B.base"));
        // Deleted by another program: in the vault's list no more.
        assert_eq!(after("F/Gone.canvas").as_deref(), Some("G/Gone.canvas"));
        assert_eq!(after("F/Sub/Gone.md").as_deref(), Some("G/Sub/Gone.md"));
        // Not in that folder.
        assert_eq!(after("Fa/In.canvas"), None);
        assert_eq!(after("F.canvas"), None);
        assert_eq!(after("Other/F/In.canvas"), None);
        assert_eq!(after("F"), None);

        // A move to another folder and to the vault's top.
        let none = HashMap::new();
        let moved = path_after("A/F/Gone.base", &none, ("A/F", "B/C/F"));
        assert_eq!(moved.as_deref(), Some("B/C/F/Gone.base"));
        let moved = path_after("A/F/Gone.base", &none, ("A/F/", "F"));
        assert_eq!(moved.as_deref(), Some("F/Gone.base"));

        // One file renamed takes nothing along that only begins like it.
        let one: HashMap<&str, &str> = [("C.canvas", "D.canvas")].into_iter().collect();
        let after = |path: &str| path_after(path, &one, ("C.canvas", "D.canvas"));
        assert_eq!(after("C.canvas").as_deref(), Some("D.canvas"));
        assert_eq!(after("C.canvas.md"), None);
        assert_eq!(after("C 1.canvas"), None);
    }

    /// The copies written as a vault is left are listed outside it, said
    /// once when it opens next and then forgotten.
    #[test]
    fn copies_written_at_quit_are_listed_until_they_are_said() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("kept-copies").join("0123.json");
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert!(take_left_copies(&file).is_empty());
        // Nothing copied writes nothing.
        note_left_copies(&file, &[]).unwrap();
        assert!(!file.exists());

        let first = [
            pair("C.canvas", "C 1.canvas"),
            pair("F/B.base", "F/B 1.base"),
        ];
        note_left_copies(&file, &first).unwrap();
        // Left a second time before it was opened: both are still to say.
        note_left_copies(&file, &[pair("N.md", "N 2.md")]).unwrap();
        let mut all = first.to_vec();
        all.push(pair("N.md", "N 2.md"));
        assert_eq!(left_copies(&file), all);
        assert_eq!(take_left_copies(&file), all);
        assert!(!file.exists());
        assert!(take_left_copies(&file).is_empty());

        // A list that is something else says nothing and is cleared away.
        std::fs::write(&file, "{").unwrap();
        assert!(take_left_copies(&file).is_empty());
        assert!(!file.exists());

        let said = left_copy_message("F/B.base", "F/B 1.base");
        assert!(said.contains("“F/B.base”") && said.contains("“F/B 1.base”"));
    }

    /// A few copies get a notice each; dozens would push the first off the
    /// window, so they share one that counts them all.
    #[test]
    fn many_copies_written_at_quit_are_said_in_one_notice() {
        let copies = |n: usize| -> Vec<(String, String)> {
            (0..n)
                .map(|i| (format!("N{i}.md"), format!("N{i} 1.md")))
                .collect()
        };
        assert!(left_copy_messages(&[]).is_empty());
        let few = left_copy_messages(&copies(LEFT_COPIES_SAID));
        assert_eq!(few.len(), LEFT_COPIES_SAID);
        assert_eq!(few[0], left_copy_message("N0.md", "N0 1.md"));

        let many = left_copy_messages(&copies(40));
        assert_eq!(many.len(), 1);
        assert!(many[0].contains("to 40 files"));
        assert!(many[0].contains("“N0 1.md”, “N1 1.md”, “N2 1.md”, “N3 1.md” and 36 more."));
        assert!(!many[0].contains("N4 1.md"));
    }

    /// Quitting is refused once for edits that can be written nowhere, and
    /// the second ask goes through. Not one that comes at once: Ctrl+Q
    /// pressed twice or held down asked again before the notice was drawn.
    #[test]
    fn a_refused_quit_asked_again_at_once_is_refused_again() {
        let ms = |n| Some(Duration::from_millis(n));
        // Never refused, or other edits than were refused.
        assert!(!gives_way(false, None) && !gives_way(true, None));
        assert!(!gives_way(false, ms(60_000)));
        // A second press in the same moment, and a held key's repeats.
        assert!(!gives_way(true, ms(0)) && !gives_way(true, ms(40)));
        assert!(!gives_way(true, ms(660)));
        // Asked again by somebody who could read the notice.
        assert!(gives_way(true, Some(REFUSED_FOR)) && gives_way(true, ms(5000)));
    }

    fn key(path: &str) -> KeptKey {
        KeptKey {
            path: path.into(),
            holder: "note 1".into(),
        }
    }

    /// A notice about held edits is up for as long as they are, and is not
    /// put up again by every save that is refused.
    #[test]
    fn a_notice_about_held_edits_stays_with_them() {
        let mut notices = Notices::default();
        let want = |path: &str, text: &str| {
            (
                key(path),
                text.to_string(),
                None,
                vec![NoticeAction::SaveCopy],
            )
        };
        assert!(notices.keep_only(vec![want("A.md", "a"), want("B.md", "b")]));
        let ids: Vec<u64> = notices.live.iter().map(|n| n.id).collect();
        assert!(!notices.keep_only(vec![want("A.md", "a"), want("B.md", "b")]));
        assert_eq!(notices.live.iter().map(|n| n.id).collect::<Vec<_>>(), ids);
        // Clearing the passing messages leaves it.
        notices.push("saved".into(), None);
        notices.clear();
        assert_eq!(notices.texts(), ["a", "b"]);
        // The reason changed; the other's edits are gone.
        assert!(notices.keep_only(vec![want("A.md", "a, deleted")]));
        assert_eq!(notices.texts(), ["a, deleted"]);
        assert!(notices.keep_only(Vec::new()));
        assert!(notices.texts().is_empty());
    }
}
