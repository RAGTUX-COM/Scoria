//! The app going without being asked to, and what is on disk when it does.
//!
//! A quit asks first ([`Workspace::on_quit`]) and may be refused. Three ends
//! ask nobody:
//!
//! - **a termination**: SIGTERM, SIGINT or SIGHUP (`main.rs` hears them on
//!   the main thread), the session ending on Windows and macOS, the
//!   compositor's connection closing on Linux. gpui runs the app's quit
//!   observers for each, and they call [`Workspace::on_termination`]: the
//!   quit's own save, and for edits it would have refused to go without, a
//!   copy outside the vault ([`write_rescue`]). A signal the main thread
//!   does not take is answered by a thread of `main.rs`, which ends the
//!   process after [`copy_noted_unsaved`].
//! - **a kill or a power cut**, which runs nothing: `workspace.json` is
//!   written within [`LAYOUT_WRITE_DELAY`] of a change instead of only on
//!   the way out ([`Workspace::arm_unasked_writes`]), off the main thread
//!   ([`layout_disk`]). The way out's own write is waited for by the main
//!   thread, and comes after one under way.
//! - **a panic on the main thread**: the hook [`install_panic_hook`] sets
//!   writes each unsaved text it was last told of ([`UNSAVED`]) to a copy
//!   beside its file, as a quit does for edits their file cannot take, and
//!   lists it for the next launch to say.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// How long after a change to the layout `workspace.json` holds it at the
/// latest. Obsidian 1.15.1 writes the file about this long after a change
/// ([[Specification#Observed when workspace.json is written, Obsidian 1.15.1]]).
pub(super) const LAYOUT_WRITE_DELAY: Duration = Duration::from_secs(1);

/// How old the panic hook's copy of the unsaved text may be.
const UNSAVED_NOTE_DELAY: Duration = Duration::from_millis(250);

/// What the panic hook writes from: it can ask no view for its text, since
/// the panic may have come from inside one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unsaved {
    root: PathBuf,
    /// The vault's list of copies ([`kept::left_copies_file`]), found while
    /// the app was well.
    list: Option<PathBuf>,
    /// Each file with unsaved edits and the bytes a save would write.
    texts: Vec<(String, String)>,
}

/// The unsaved text as the main thread last noted it. The hook only ever
/// tries the lock: the thread that panicked may be the one holding it.
static UNSAVED: parking_lot::Mutex<Option<Unsaved>> = parking_lot::Mutex::new(None);

/// The thread the app runs on. A panic on any other one ends that thread
/// and not the app, whose views still hold their text.
static MAIN_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// The copies are written once: a second panic is one from the unwinding.
static HOOK_RAN: AtomicBool = AtomicBool::new(false);

/// Before the panic message: unsaved text goes to copies. Called once, on
/// the main thread, before the app starts.
pub fn install_panic_hook() {
    MAIN_THREAD.set(std::thread::current().id()).ok();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if MAIN_THREAD.get() == Some(&std::thread::current().id()) {
            copy_noted_unsaved();
        }
        default(info);
    }));
}

/// Writes the unsaved text as the main thread last noted it to copies
/// ([`write_rescue`]) and says where on stderr. Once for the process, and
/// from any thread: the panic hook's, or the one that ends an app whose main
/// thread no longer answers a signal (`main.rs`). Neither can ask the views.
pub fn copy_noted_unsaved() {
    use std::io::Write;
    if HOOK_RAN.swap(true, Ordering::SeqCst) {
        return;
    }
    // Taken out, so the lock is not held while files are written.
    let Some(unsaved) = UNSAVED.try_lock().and_then(|mut slot| slot.take()) else {
        return;
    };
    for (path, copy) in write_rescue(&unsaved) {
        // Not `eprintln!`, which panics when stderr is closed.
        let said = format!("scoria: unsaved edits to “{path}” are in “{copy}”");
        let _ = writeln!(std::io::stderr(), "{said}");
    }
}

/// Where a copy goes that the vault itself cannot take (it is read-only, or
/// gone): `kept-copies/<vault id>/` under Scoria's configuration folder,
/// beside `list`, the vault's list of copies.
fn outside_folder(list: &Path) -> PathBuf {
    list.with_extension("")
}

/// Writes `text` into `folder` under the first free `Name N.ext` for
/// `path`'s file name, never over a file: the copy's absolute path.
fn write_outside(folder: &Path, path: &str, text: &str) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(folder)?;
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut n = 1u32;
    loop {
        let target = folder.join(format!("{stem} {n}{ext}"));
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target);
        match made {
            Ok(mut file) => {
                let written = file
                    .write_all(text.as_bytes())
                    .and_then(|()| file.sync_all());
                return match written {
                    Ok(()) => Ok(target),
                    Err(err) => {
                        drop(file);
                        std::fs::remove_file(&target).ok();
                        Err(err)
                    }
                };
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && n < 10_000 => n += 1,
            Err(err) => return Err(err),
        }
    }
}

/// A copy of every text in `unsaved` its file does not hold: beside the
/// file under the name a kept edit's copy takes
/// ([`scoria_vault::Vault::write_copy_under`]), and when the vault takes no
/// file, in [`outside_folder`]. No file that exists is written to. The
/// copies are listed for the next launch ([`Workspace::report_left_copies`])
/// and answered, file and copy.
///
/// Called from the panic hook: nothing in here takes a lock or reads a
/// view, and a failure is passed over.
pub(super) fn write_rescue(unsaved: &Unsaved) -> Vec<(String, String)> {
    let outside = unsaved.list.as_deref().map(outside_folder);
    let mut copies = Vec::new();
    for (path, text) in &unsaved.texts {
        let file = unsaved.root.join(path);
        if std::fs::read(&file).is_ok_and(|on_disk| on_disk == text.as_bytes()) {
            continue;
        }
        let copy = scoria_vault::Vault::write_copy_under(&unsaved.root, path, text)
            .ok()
            .or_else(|| {
                let at = write_outside(outside.as_deref()?, path, text).ok()?;
                Some(at.to_string_lossy().into_owned())
            });
        if let Some(copy) = copy {
            copies.push((path.clone(), copy));
        }
    }
    if let Some(list) = &unsaved.list {
        kept::note_left_copies(list, &copies).ok();
    }
    copies
}

/// Whether `copy`, an entry of the list of copies `list`, is a copy
/// [`write_rescue`] put outside the vault and is still there. The list is a
/// file anybody may have written: only a file directly in this vault's own
/// folder of copies is believed, and no link.
pub(super) fn is_outside_copy(list: &Path, copy: &str) -> bool {
    let copy = Path::new(copy);
    copy.parent() == Some(&*outside_folder(list))
        && std::fs::symlink_metadata(copy).is_ok_and(|meta| meta.is_file())
}

/// Whether a refusal to write `workspace.json` is said: once per reason,
/// since the write is tried again after every change to the layout.
fn says_refusal(last: Option<&str>, now: &str) -> bool {
    last != Some(now)
}

/// The write of a layout to `state`'s `workspace.json`, for any thread.
pub(super) fn layout_write(
    state: &Arc<VaultState>,
) -> impl FnOnce(&Value) -> layout_disk::LayoutResult + Send + 'static {
    let state = state.clone();
    move |layout| {
        state
            .vault()
            .write_workspace_json(layout)
            .map_err(|err| err.to_string())
    }
}

impl Workspace {
    /// The app is going and cannot be kept: a signal, the session ending,
    /// the compositor gone. Everything a quit writes is written
    /// ([`Self::on_quit`]). Where a quit would have been refused, for edits
    /// neither their file nor a copy beside it could take, they go to a copy
    /// outside the vault and the rest of the quit's writes are made all the
    /// same. Run once: gpui's quit observers come after a signal's own call.
    pub fn on_termination(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.terminated, true) {
            return;
        }
        let quit = self.on_quit(cx);
        // Whatever is still held went nowhere: the quit was refused, or it
        // gave way because it was asked a second time
        // ([`Self::rescue_all`]), which is an answer for somebody who can
        // still choose to stay.
        if let Some(unsaved) = self.unsaved(cx) {
            write_rescue(&unsaved);
        }
        if !quit {
            self.finish_quit(cx);
        }
        // Nothing is left for a panic on the way out to copy.
        *UNSAVED.lock() = None;
    }

    /// Every unsaved text, for [`write_rescue`]. `None` with no vault open.
    fn unsaved(&self, cx: &App) -> Option<Unsaved> {
        let root = self.state.as_ref()?.root.clone();
        let list = kept::left_copies_file(&root);
        let texts = self.unsaved_texts(cx);
        Some(Unsaved { root, list, texts })
    }

    /// Tells the panic hook what is unsaved now.
    fn note_unsaved(&mut self, cx: &mut Context<Self>) {
        let unsaved = self.unsaved(cx).filter(|u| !u.texts.is_empty());
        // Built before the lock is taken: a panic in a view's `contents_of`
        // must not find it held.
        let mut slot = UNSAVED.lock();
        if *slot != unsaved {
            *slot = unsaved;
        }
    }

    /// Called at every frame: starts the two writes nobody asks for, unless
    /// each is already waiting. `workspace.json` is written
    /// [`LAYOUT_WRITE_DELAY`] later when the layout is not what the file
    /// holds ([`Self::save_layout`], so the bytes are a quit's), and the
    /// panic hook is told what is unsaved [`UNSAVED_NOTE_DELAY`] later.
    ///
    /// A frame is drawn for whatever changes the layout, and for much else;
    /// a wait that ends with nothing changed writes nothing, and with no
    /// frame drawn nothing waits at all. Not before the startup flags have
    /// run: until then the window is still becoming what the file says.
    ///
    /// The layout is described on the main thread, since the views are
    /// what is asked, and written off it ([`Self::save_layout_unasked`]).
    /// Measured with 50 tabs in four groups (release build, 2026-12-26):
    /// about 1 ms to describe the layout, at most once a second and only
    /// while frames are drawn; the write it no longer waits for took 17 ms
    /// (median) on ext4 and 270 ms on a slow mount.
    pub(super) fn arm_unasked_writes(&mut self, cx: &mut Context<Self>) {
        if self.state.is_none() || !self.started || self.terminated {
            return;
        }
        if self.layout_write.is_none() {
            // The first frame after a layout was restored: the window's own
            // description of it is what later ones are compared with, key
            // order included, before anybody could have changed it.
            if self.layout_book.needs_baseline() {
                let fresh = self.describe_layout(cx);
                self.layout_book.file_holds(&fresh);
            }
            self.layout_write = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LAYOUT_WRITE_DELAY).await;
                this.update(cx, |ws, cx| {
                    ws.layout_write = None;
                    ws.save_layout_unasked(cx);
                })
                .ok();
            }));
        }
        if self.unsaved_note.is_none() {
            self.unsaved_note = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(UNSAVED_NOTE_DELAY).await;
                this.update(cx, |ws, cx| {
                    ws.unsaved_note = None;
                    ws.note_unsaved(cx);
                })
                .ok();
            }));
        }
    }

    /// [`Self::save_layout`] when nobody asked, and off the main thread:
    /// the layout is described here (the views are what is asked) and,
    /// when it is not what the file holds or is about to, handed to a
    /// thread of the background executor to be written
    /// ([`layout_disk::LayoutDisk`]). A file that cannot be written is said
    /// once for each reason, not once a second.
    fn save_layout_unasked(&mut self, cx: &mut Context<Self>) {
        if self.state.is_none() || !self.started {
            return;
        }
        let fresh = self.describe_layout(cx);
        if !self.layout_book.wants_write(&fresh) {
            return;
        }
        let Some(disk) = self.layout_disk() else {
            return;
        };
        let number = disk.queue(fresh.clone());
        self.layout_book.handed(number, fresh);
        self.start_layout_io(cx);
    }

    /// Starts the write of the layout handed over, unless one is under way:
    /// that one starts the next when its answer is back, so no more than
    /// one thread ever waits on the file, however long a write takes.
    fn start_layout_io(&mut self, cx: &mut Context<Self>) {
        let (Some(state), Some(disk)) = (self.state.clone(), self.layout_disk()) else {
            return;
        };
        if self.layout_io.is_some() {
            return;
        }
        self.layout_io = Some(cx.spawn(async move |this, cx| {
            let writer = disk.clone();
            let write = layout_write(&state);
            let written = cx
                .background_executor()
                .spawn(async move { writer.write_queued(write) })
                .await;
            this.update(cx, |ws, cx| {
                // Another vault's since, or this one's opened again.
                if !ws.layout_disk.as_ref().is_some_and(|d| d.same(&disk)) {
                    return;
                }
                ws.layout_io = None;
                if let Some(written) = written {
                    ws.layout_written(written, cx);
                }
                if disk.has_queued() && !ws.terminated {
                    ws.start_layout_io(cx);
                }
            })
            .ok();
        }));
    }

    /// Writes what waits for `workspace.json` before the vault is let go of
    /// without a save of the layout (a reload): the write under way and the
    /// layout handed over after it, the main thread waiting for them as for
    /// a quit's ([`layout_disk::LayoutDisk::settle`]). Otherwise the new
    /// vault's start would find a temporary file of a write still going on.
    pub(super) fn settle_layout_writes(&mut self, cx: &mut Context<Self>) {
        let (Some(state), Some(disk)) = (self.state.clone(), self.layout_disk.clone()) else {
            return;
        };
        self.layout_io = None;
        match disk.settle(layout_disk::LAYOUT_WAIT, layout_write(&state)) {
            Ok(Some(written)) => self.layout_written(written, cx),
            Ok(None) => {}
            Err(err) => self.report(format!("workspace.json could not be written: {err}"), cx),
        }
    }

    /// A write made off the main thread is back. Only the answer for the
    /// newest layout handed over is what the file now holds, or the reason
    /// it does not; an older one's is past (a newer write follows it, or a
    /// write on the main thread came after it).
    fn layout_written(&mut self, written: layout_disk::Written, cx: &mut Context<Self>) {
        let ok = written.result.is_ok();
        let newest = self
            .layout_book
            .answered(written.number, written.layout.clone(), ok);
        match written.result {
            Ok(aside) => {
                if let Some(name) = aside {
                    let config_dir = self.state.as_ref().map(|s| s.config_dir());
                    self.say_layout_set_aside(&config_dir.unwrap_or_default(), &name, cx);
                }
                if newest {
                    self.layout = Some(written.layout);
                    self.layout_refusal = None;
                }
            }
            Err(err) if newest => {
                if says_refusal(self.layout_refusal.as_deref(), &err) {
                    self.report(format!("workspace.json could not be written: {err}"), cx);
                }
                self.layout_refusal = Some(err);
            }
            Err(_) => {}
        }
    }

    /// The vault is being left: nothing waits to be written to it, and the
    /// hook has nothing of it to copy. A write under way off the main
    /// thread was waited for (the quit's own write, or
    /// [`Self::settle_layout_writes`]), or was given up on and keeps its
    /// turn on the file; its answer is dropped.
    pub(super) fn drop_unasked_writes(&mut self) {
        self.layout_write = None;
        self.unsaved_note = None;
        self.layout_refusal = None;
        self.layout_disk = None;
        self.layout_io = None;
        self.layout_book = layout_disk::LayoutBook::default();
        *UNSAVED.lock() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault folder, and its list of copies in a folder of the test's.
    fn vault() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir_all(root.join("Sub")).unwrap();
        let list = dir.path().join("config/kept-copies/abc.json");
        (dir, root, list)
    }

    fn unsaved(root: &Path, list: &Path, texts: &[(&str, &str)]) -> Unsaved {
        Unsaved {
            root: root.to_path_buf(),
            list: Some(list.to_path_buf()),
            texts: texts
                .iter()
                .map(|(p, t)| (p.to_string(), t.to_string()))
                .collect(),
        }
    }

    #[test]
    fn a_rescue_copies_what_its_file_does_not_hold_and_touches_no_file() {
        let (_dir, root, list) = vault();
        std::fs::write(root.join("Sub/N.md"), "old\r\n").unwrap();
        std::fs::write(root.join("Saved.md"), "same").unwrap();
        std::fs::write(root.join("Sub/N 1.md"), "taken").unwrap();
        let unsaved = unsaved(
            &root,
            &list,
            &[
                ("Sub/N.md", "old\r\nTYPED"),
                ("Saved.md", "same"),
                ("Gone.canvas", "{}"),
            ],
        );
        let copies = write_rescue(&unsaved);
        assert_eq!(
            copies,
            [
                ("Sub/N.md".to_string(), "Sub/N 2.md".to_string()),
                ("Gone.canvas".to_string(), "Gone 1.canvas".to_string()),
            ]
        );
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        // The copies hold the bytes a save would have written.
        assert_eq!(read("Sub/N 2.md"), "old\r\nTYPED");
        assert_eq!(read("Gone 1.canvas"), "{}");
        // The original and the name that was taken are as they were, and a
        // file that already holds its text gets no copy.
        assert_eq!(read("Sub/N.md"), "old\r\n");
        assert_eq!(read("Sub/N 1.md"), "taken");
        assert!(!root.join("Saved 1.md").exists());
        // A deleted file's copy does not look like the file coming back.
        assert!(!root.join("Gone.canvas").exists());
        // The next launch reads the copies out of the list.
        assert_eq!(kept::take_left_copies(&list), copies);
    }

    #[test]
    fn a_rescue_goes_outside_a_vault_that_takes_no_file() {
        let (dir, root, list) = vault();
        // The vault is gone (a drive taken out): no folder is made again.
        let gone = dir.path().join("unplugged");
        let copies = write_rescue(&unsaved(&gone, &list, &[("Sub/N.md", "TYPED")]));
        // Beside the list, in the folder named after it.
        let copy = outside_folder(&list).join("N 1.md");
        assert!(copy.ends_with("kept-copies/abc/N 1.md"));
        let named = copy.to_string_lossy().into_owned();
        assert_eq!(copies, [("Sub/N.md".to_string(), named.clone())]);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "TYPED");
        assert!(!gone.exists());
        assert!(is_outside_copy(&list, &named));
        // Nothing else the list may name is believed.
        assert!(!is_outside_copy(&list, "/etc/passwd"));
        assert!(!is_outside_copy(&list, "N 1.md"));
        let elsewhere = write_outside(&root, "N.md", "x").unwrap();
        assert!(!is_outside_copy(&list, &elsewhere.to_string_lossy()));
        assert_eq!(kept::take_left_copies(&list), copies);
    }

    #[test]
    fn a_copy_outside_the_vault_takes_a_free_name() {
        let (dir, _root, _list) = vault();
        let folder = dir.path().join("copies");
        let first = write_outside(&folder, "Sub/N.md", "one").unwrap();
        let second = write_outside(&folder, "Other/N.md", "two").unwrap();
        assert_eq!(first, folder.join("N 1.md"));
        assert_eq!(second, folder.join("N 2.md"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        let bare = write_outside(&folder, "Makefile", "x").unwrap();
        assert_eq!(bare, folder.join("Makefile 1"));
    }

    #[test]
    fn a_tab_never_written_is_the_same_leaf_each_time_it_is_described() {
        // Otherwise the layout differs from the file every time it is
        // looked at, and is written once a second for good.
        let mut tab = Tab::empty(ViewMode::LivePreview);
        tab.path = Some("N.md".to_string());
        let other = Tab::empty(ViewMode::LivePreview);
        assert_eq!(leaf_json(&tab), leaf_json(&tab));
        assert_eq!(leaf_json(&other), leaf_json(&other.clone()));
        let id = |tab: &Tab| leaf_json(tab)["id"].as_str().map(str::to_string);
        assert_eq!(id(&tab).map(|id| id.len()), Some(16));
        // Two tabs are two leaves, also on the same file.
        let mut twin = Tab::empty(ViewMode::LivePreview);
        twin.path = tab.path.clone();
        assert_ne!(id(&tab), id(&twin));
        assert_ne!(id(&tab), id(&other));
        // The mode is the leaf's state, not another leaf.
        let mut reading = tab.clone();
        reading.mode = ViewMode::Reading;
        assert_eq!(id(&tab), id(&reading));
    }

    #[test]
    fn a_layout_that_cannot_be_written_is_said_once_for_each_reason() {
        assert!(says_refusal(None, "invalid JSON"));
        assert!(!says_refusal(Some("invalid JSON"), "invalid JSON"));
        assert!(says_refusal(Some("invalid JSON"), "read-only"));
    }
}
