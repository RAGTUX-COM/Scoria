//! The operating system's trash on macOS and Windows: the Trash through
//! `NSFileManager`, the Recycle Bin through the shell's `IFileOperation`.
//! (The freedesktop.org trash of the other desktops is plain file work and
//! lives beside its caller in `ops.rs`.)
//!
//! Both ask the system the way Electron's `shell.trashItem` does, which is
//! what Obsidian calls, and neither may put a window on the screen: the caller
//! has already asked the person. An [`ErrorKind::Unsupported`] answer means
//! "this item cannot go to the system trash at all" (a volume without one, a
//! path the shell cannot hold) and the caller then uses the vault's `.trash`;
//! every other error is a failure it reports.
//!
//! [`ErrorKind::Unsupported`]: std::io::ErrorKind::Unsupported

use std::path::{Path, PathBuf};

/// Moves the file, folder or link at `abs` to the system trash.
pub(crate) fn system_trash(abs: &Path) -> std::io::Result<()> {
    move_to_trash(abs).map(|_| ())
}

/// [`system_trash`], answering where the item now is when the system says.
#[cfg(target_os = "macos")]
fn move_to_trash(abs: &Path) -> std::io::Result<Option<PathBuf>> {
    use objc2_foundation::{NSFileManager, NSURL};
    use std::io::{Error, ErrorKind};

    // Cocoa's own error codes (`FoundationErrors.h`), and its two domains.
    const NO_SUCH_FILE: isize = 4;
    const READ_NO_PERMISSION: isize = 257;
    const READ_NO_SUCH_FILE: isize = 260;
    const WRITE_NO_PERMISSION: isize = 513;
    const WRITE_VOLUME_READ_ONLY: isize = 642;
    const FEATURE_UNSUPPORTED: isize = 3328;

    // A link is trashed as the link it is, so only a real folder is a
    // directory URL.
    let is_dir = std::fs::symlink_metadata(abs)?.is_dir();
    objc2::rc::autoreleasepool(|_| {
        let url = if is_dir {
            NSURL::from_directory_path(abs)
        } else {
            NSURL::from_file_path(abs)
        }
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "the path cannot be a file URL"))?;
        let mut landed = None;
        // `trashItemAtURL:resultingItemURL:error:` never asks or shows
        // progress, and renames the item itself when the Trash already holds
        // one of its name.
        match NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        {
            Ok(()) => Ok(landed.and_then(|url| url.to_file_path())),
            Err(err) => {
                let code = err.code();
                let domain = err.domain().to_string();
                let message = err.localizedDescription().to_string();
                Err(match (domain.as_str(), code) {
                    // The volume has no Trash (some network and foreign
                    // file systems).
                    ("NSCocoaErrorDomain", FEATURE_UNSUPPORTED) => {
                        Error::new(ErrorKind::Unsupported, message)
                    }
                    ("NSCocoaErrorDomain", NO_SUCH_FILE | READ_NO_SUCH_FILE) => {
                        Error::new(ErrorKind::NotFound, message)
                    }
                    ("NSCocoaErrorDomain", READ_NO_PERMISSION | WRITE_NO_PERMISSION) => {
                        Error::new(ErrorKind::PermissionDenied, message)
                    }
                    ("NSCocoaErrorDomain", WRITE_VOLUME_READ_ONLY) => {
                        Error::new(ErrorKind::ReadOnlyFilesystem, message)
                    }
                    ("NSPOSIXErrorDomain", errno) if i32::try_from(errno).is_ok() => {
                        Error::from_raw_os_error(errno as i32)
                    }
                    _ => Error::other(message),
                })
            }
        }
    })
}

/// [`system_trash`], answering where the item now is when the shell says.
///
/// The shell's file operation is a single-threaded-apartment COM object, and
/// the caller's thread may already be in another kind of apartment (or in
/// none), so the work has a thread of its own for as long as it takes.
#[cfg(windows)]
fn move_to_trash(abs: &Path) -> std::io::Result<Option<PathBuf>> {
    let abs = abs.to_path_buf();
    std::thread::spawn(move || recycle_bin::recycle(&abs))
        .join()
        .unwrap_or_else(|_| Err(std::io::Error::other("the Recycle Bin thread panicked")))
}

#[cfg(windows)]
mod recycle_bin {
    use std::ffi::OsString;
    use std::io::{Error, ErrorKind};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Component, Path, PathBuf, Prefix};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use windows::core::{implement, IUnknown, Ref, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
        IShellItem, SHCreateItemFromParsingName, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE,
        FOF_NO_UI, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };

    /// The shell's `MAX_PATH`: the Recycle Bin does not take a longer path.
    const MAX_PATH: usize = 260;

    /// What the shell told [`Sink`] while it worked.
    #[derive(Default)]
    struct Seen {
        /// The shell was about to delete an item for good.
        refused: AtomicBool,
        /// Where the last recycled item now is.
        landed: Mutex<Option<PathBuf>>,
    }

    /// Watches one delete so that it can only ever be a move to the Recycle
    /// Bin. With every window suppressed the shell deletes for good what the
    /// bin cannot hold (too large, a drive whose bin is switched off) without
    /// a word; it says so first, here, and is stopped.
    #[implement(IFileOperationProgressSink)]
    struct Sink {
        seen: Arc<Seen>,
    }

    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn StartOperations(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn FinishOperations(&self, _result: HRESULT) -> windows::core::Result<()> {
            Ok(())
        }

        fn PreRenameItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _new_name: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PostRenameItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _new_name: &PCWSTR,
            _result: HRESULT,
            _created: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PreMoveItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PostMoveItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
            _result: HRESULT,
            _created: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PreCopyItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PostCopyItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
            _result: HRESULT,
            _created: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> windows::core::Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                self.seen.refused.store(true, Ordering::SeqCst);
                return Err(E_ABORT.into());
            }
            Ok(())
        }

        fn PostDeleteItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            result: HRESULT,
            created: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            // `created` is the item in the Recycle Bin, and null when the
            // item was deleted for good.
            if let (true, Some(created)) = (result.is_ok(), created.as_ref()) {
                // SAFETY: the shell hands a string it allocated for us,
                // which is read and then freed once.
                let path = unsafe {
                    created.GetDisplayName(SIGDN_FILESYSPATH).ok().map(|name| {
                        let path = PathBuf::from(OsString::from_wide(name.as_wide()));
                        CoTaskMemFree(Some(name.0 as *const _));
                        path
                    })
                };
                if let (Some(path), Ok(mut landed)) = (path, self.seen.landed.lock()) {
                    *landed = Some(path);
                }
            }
            Ok(())
        }

        fn PreNewItem(
            &self,
            _flags: u32,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn PostNewItem(
            &self,
            _flags: u32,
            _destination: Ref<IShellItem>,
            _new_name: &PCWSTR,
            _template: &PCWSTR,
            _attributes: u32,
            _result: HRESULT,
            _created: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }

        fn UpdateProgress(&self, _total: u32, _so_far: u32) -> windows::core::Result<()> {
            Ok(())
        }

        fn ResetTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn PauseTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn ResumeTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Recycles `abs` on this thread, which must be the caller's to give: it
    /// joins a COM apartment for the duration.
    pub(super) fn recycle(abs: &Path) -> std::io::Result<Option<PathBuf>> {
        // SAFETY: the apartment is entered and left on this one thread, and
        // every COM object made in between is dropped inside `recycle_here`.
        unsafe {
            let entered = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            if entered.is_err() {
                return Err(shell_error(&entered.into()));
            }
            let result = recycle_here(abs);
            CoUninitialize();
            result
        }
    }

    /// # Safety
    /// The thread is in a COM apartment.
    unsafe fn recycle_here(abs: &Path) -> std::io::Result<Option<PathBuf>> {
        // Beyond `MAX_PATH` the shell either cannot name the item or cannot
        // recycle it; that is its limit and not a fault of the disk, so the
        // answer is "not here" whichever call says it.
        let long = abs.as_os_str().encode_wide().count() >= MAX_PATH;
        let failed = |err: windows::core::Error| {
            if long {
                Error::new(
                    ErrorKind::Unsupported,
                    "the path is too long for the Recycle Bin",
                )
            } else {
                shell_error(&err)
            }
        };
        let seen = Arc::new(Seen::default());
        let (performed, aborted) = unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(
                &HSTRING::from(shell_path(abs).as_path()),
                None::<&IBindCtx>,
            )
            .map_err(failed)?;
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None::<&IUnknown>, CLSCTX_ALL).map_err(failed)?;
            // No confirmation, no progress, no error box, no "create this
            // folder?" (`FOF_NO_UI`); to the Recycle Bin, and on Explorer's
            // undo stack as a delete made there would be.
            operation
                .SetOperationFlags(FOF_NO_UI | FOFX_ADDUNDORECORD | FOFX_RECYCLEONDELETE)
                .map_err(failed)?;
            let sink: IFileOperationProgressSink = Sink { seen: seen.clone() }.into();
            operation.DeleteItem(&item, &sink).map_err(failed)?;
            let performed = operation.PerformOperations();
            let aborted = operation
                .GetAnyOperationsAborted()
                .map(|aborted| aborted.as_bool())
                .unwrap_or(false);
            (performed, aborted)
        };
        if seen.refused.load(Ordering::SeqCst) {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "the Recycle Bin cannot hold this item",
            ));
        }
        performed.map_err(failed)?;
        if aborted || std::fs::symlink_metadata(abs).is_ok() {
            return Err(failed(E_ABORT.into()));
        }
        Ok(seen.landed.lock().ok().and_then(|mut landed| landed.take()))
    }

    /// The shell's errors as the caller reads them: a Win32 error keeps its
    /// code (and so its kind: not found, access denied), the shell's own keep
    /// their text.
    fn shell_error(err: &windows::core::Error) -> Error {
        const FACILITY_WIN32: u32 = 0x8007_0000;
        let code = err.code().0 as u32;
        if code & 0xFFFF_0000 == FACILITY_WIN32 {
            Error::from_raw_os_error((code & 0xFFFF) as i32)
        } else {
            let message = err.message();
            if message.is_empty() {
                Error::other(format!("the shell answered {code:#010X}"))
            } else {
                Error::other(message)
            }
        }
    }

    /// `abs` as the shell parses it: without the `\\?\` that Rust's own
    /// canonical paths carry and the shell's name parser does not take.
    pub(super) fn shell_path(abs: &Path) -> PathBuf {
        let mut parts = abs.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return abs.to_path_buf();
        };
        let mut plain = match prefix.kind() {
            Prefix::VerbatimDisk(letter) => OsString::from(format!("{}:", letter as char)),
            Prefix::VerbatimUNC(server, share) => {
                let mut unc = OsString::from(r"\\");
                unc.push(server);
                unc.push(r"\");
                unc.push(share);
                unc
            }
            _ => return abs.to_path_buf(),
        };
        plain.push(parts.as_path());
        PathBuf::from(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Takes a test's item back out of the trash.
    fn discard(landed: &Path) {
        if landed.is_dir() {
            let _ = fs::remove_dir_all(landed);
        } else {
            let _ = fs::remove_file(landed);
        }
        // The Recycle Bin keeps a `$I…` record beside each `$R…` item.
        #[cfg(windows)]
        if let Some(record) = landed
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("$R"))
        {
            let _ = fs::remove_file(landed.with_file_name(format!("$I{record}")));
        }
    }

    /// Whether a test may look at what it trashed. It must be there; but
    /// macOS keeps a program without Full Disk Access out of `~/.Trash`, its
    /// own items included, and that is no failure of the move.
    fn reachable(landed: &Path) -> bool {
        match fs::symlink_metadata(landed) {
            Ok(_) => true,
            Err(err)
                if cfg!(target_os = "macos")
                    && err.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                false
            }
            Err(err) => panic!("{} is not in the trash: {err}", landed.display()),
        }
    }

    #[test]
    fn a_file_goes_to_the_system_trash_and_can_be_had_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Ünïcode 笔记 scoria-trash-test.md");
        fs::write(&file, "kept").unwrap();
        let landed = move_to_trash(&file)
            .unwrap()
            .expect("the system says where the file went");
        assert!(fs::symlink_metadata(&file).is_err(), "gone from the vault");
        assert_ne!(landed, file);
        assert!(!landed.starts_with(dir.path()));
        if reachable(&landed) {
            assert_eq!(fs::read_to_string(&landed).unwrap(), "kept");
            discard(&landed);
        }
    }

    #[test]
    fn a_folder_goes_to_the_system_trash_with_what_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Mappe ž scoria-trash-test");
        fs::create_dir_all(folder.join("Tiefer é")).unwrap();
        fs::write(folder.join("Tiefer é/Blatt ø.md"), "leaf").unwrap();
        fs::write(folder.join("top.md"), "top").unwrap();
        let landed = move_to_trash(&folder)
            .unwrap()
            .expect("the system says where the folder went");
        assert!(
            fs::symlink_metadata(&folder).is_err(),
            "gone from the vault"
        );
        assert!(dir.path().is_dir(), "and only the folder");
        assert!(!landed.starts_with(dir.path()));
        if reachable(&landed) {
            assert!(landed.is_dir());
            assert_eq!(
                fs::read_to_string(landed.join("Tiefer é/Blatt ø.md")).unwrap(),
                "leaf"
            );
            assert_eq!(fs::read_to_string(landed.join("top.md")).unwrap(), "top");
            discard(&landed);
        }
    }

    #[test]
    fn two_items_of_one_name_both_go() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("scoria-trash-test twice.md");
        fs::write(&file, "one").unwrap();
        let first = move_to_trash(&file).unwrap();
        fs::write(&file, "two").unwrap();
        let second = move_to_trash(&file).unwrap();
        assert!(fs::symlink_metadata(&file).is_err());
        if let (Some(first), Some(second)) = (&first, &second) {
            assert_ne!(first, second);
            if reachable(first) && reachable(second) {
                assert_eq!(fs::read_to_string(first).unwrap(), "one");
                assert_eq!(fs::read_to_string(second).unwrap(), "two");
            }
        }
        for landed in [first, second].into_iter().flatten() {
            discard(&landed);
        }
    }

    #[test]
    fn what_is_not_there_is_an_error_and_not_a_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let err = move_to_trash(&dir.path().join("never was.md")).unwrap_err();
        assert_ne!(err.kind(), std::io::ErrorKind::Unsupported, "{err:?}");
    }

    /// A path deep enough to pass Windows' `MAX_PATH` and well inside macOS's
    /// `PATH_MAX`, every part of it under 255 bytes.
    fn deep(root: &Path) -> PathBuf {
        let mut path = root.to_path_buf();
        for n in 0..8 {
            path.push(format!("{n} ein ziemlich langer Ordnername mit Ümlauten"));
        }
        path
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_long_path_goes_to_the_trash() {
        let dir = tempfile::tempdir().unwrap();
        let folder = deep(dir.path());
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Notiz ü.md");
        fs::write(&file, "deep").unwrap();
        assert!(file.as_os_str().len() > 300);
        let landed = move_to_trash(&file).unwrap();
        assert!(fs::symlink_metadata(&file).is_err());
        if let Some(landed) = landed.filter(|landed| reachable(landed)) {
            assert_eq!(fs::read_to_string(&landed).unwrap(), "deep");
            discard(&landed);
        }
    }

    /// The shell stops at `MAX_PATH`. Whether this Windows recycles a longer
    /// path or not, the answer is one the caller can act on: gone, or "not
    /// here" with the file untouched for the vault's own trash to take.
    #[cfg(windows)]
    #[test]
    fn a_long_path_is_recycled_or_left_for_the_vault_trash() {
        let dir = tempfile::tempdir().unwrap();
        let folder = deep(dir.path());
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Notiz ü.md");
        fs::write(&file, "deep").unwrap();
        assert!(file.as_os_str().len() > 300);
        match move_to_trash(&file) {
            Ok(landed) => {
                assert!(fs::symlink_metadata(&file).is_err());
                if let Some(landed) = landed {
                    discard(&landed);
                }
            }
            Err(err) => {
                assert_eq!(err.kind(), std::io::ErrorKind::Unsupported, "{err:?}");
                assert_eq!(fs::read_to_string(&file).unwrap(), "deep");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_shell_is_given_a_path_without_the_verbatim_prefix() {
        use recycle_bin::shell_path;
        assert_eq!(
            shell_path(Path::new(r"\\?\C:\Vault\Ä.md")),
            Path::new(r"C:\Vault\Ä.md")
        );
        assert_eq!(
            shell_path(Path::new(r"\\?\UNC\server\share\Vault\A.md")),
            Path::new(r"\\server\share\Vault\A.md")
        );
        assert_eq!(
            shell_path(Path::new(r"C:\Vault\A.md")),
            Path::new(r"C:\Vault\A.md")
        );
        assert_eq!(
            shell_path(Path::new(r"\\server\share\A.md")),
            Path::new(r"\\server\share\A.md")
        );
    }
}
