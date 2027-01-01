//! The clipboard formats a paste needs that gpui does not read: the files
//! a file manager copied (`text/uri-list`) and copied rich text
//! (`text/html`).
//!
//! gpui's Linux clipboard (the pinned Zed commit's `gpui_linux`) reads
//! `text/plain` and the image types only, on Wayland and X11 alike, and its
//! data offer is private to it. A second Wayland connection cannot read the
//! selection without the data-control protocol, and patching gpui means
//! forking the pinned commit, so the least invasive way in is the desktop's
//! own clipboard tools: `wl-paste` (wl-clipboard) on Wayland, `xclip` on
//! X11, run for the paste with a short deadline. Without them a paste is
//! what it was before: the plain text, or an image. Nothing is read on the
//! other platforms yet (gpui's macOS and Windows clipboards have the same
//! gap; their native calls are left for a session on those machines).
//!
//! One write goes the same way: an image ([`write_png`]). gpui's Wayland
//! clipboard offers text alone, so an image item would put an empty offer
//! on the clipboard; `wl-copy` serves the PNG instead. gpui writes images
//! on X11, macOS and Windows itself.

use std::path::PathBuf;

/// What the side channel found on the clipboard.
#[derive(Debug, Default)]
pub struct Extra {
    /// Local files, from a file manager's copy.
    pub files: Vec<PathBuf>,
    /// The `text/html` on offer, when it was asked for and there are no
    /// files.
    pub html: Option<String>,
}

/// What [`write_png`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
// Only the Linux tools ever succeed or fail here; elsewhere gpui writes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Written {
    /// The desktop's tool holds the image.
    Done,
    /// Not a session the tool serves: gpui writes the image.
    Gpui,
    /// The tool is missing or failed; the reason, for the notice.
    Failed(String),
}

/// Puts `png` on the clipboard as `image/png` through the desktop's tool,
/// where gpui cannot. Blocks for as long as the tool takes to read it.
pub fn write_png(png: &[u8]) -> Written {
    #[cfg(target_os = "linux")]
    {
        linux::write_png(png)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = png;
        Written::Gpui
    }
}

/// Reads the clipboard's files, and its HTML when `want_html`.
pub fn read(want_html: bool) -> Extra {
    #[cfg(target_os = "linux")]
    {
        linux::read(want_html)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = want_html;
        Extra::default()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Extra;
    use std::io::Read;
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// How long one tool may take before the paste goes on without it.
    const DEADLINE: Duration = Duration::from_millis(800);

    #[derive(Clone, Copy)]
    enum Session {
        Wayland,
        X11,
    }

    /// The session gpui itself chose: Wayland when `WAYLAND_DISPLAY` is set.
    fn session() -> Option<Session> {
        let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
        if set("WAYLAND_DISPLAY") {
            Some(Session::Wayland)
        } else if set("DISPLAY") {
            Some(Session::X11)
        } else {
            None
        }
    }

    /// Runs `program` and returns its stdout, or `None` when it is missing,
    /// fails or overruns the deadline.
    fn run(program: &str, args: &[&str]) -> Option<Vec<u8>> {
        #[allow(clippy::disallowed_methods)] // the clipboard's own reader, no program of a vault's
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        // Read on a thread of its own: a large offer would fill the pipe
        // and the tool would never exit.
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            stdout.read_to_end(&mut out).ok().map(|_| out)
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let out = reader.join().ok().flatten()?;
                    return status.success().then_some(out);
                }
                Ok(None) if start.elapsed() < DEADLINE => {
                    std::thread::sleep(Duration::from_millis(3));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }

    fn types(session: Session) -> Vec<String> {
        let out = match session {
            Session::Wayland => run("wl-paste", &["--list-types"]),
            Session::X11 => run("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"]),
        };
        out.map(|b| {
            String::from_utf8_lossy(&b)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
    }

    fn get(session: Session, ty: &str) -> Option<Vec<u8>> {
        match session {
            Session::Wayland => run("wl-paste", &["--no-newline", "--type", ty]),
            Session::X11 => run("xclip", &["-selection", "clipboard", "-t", ty, "-o"]),
        }
    }

    pub(super) fn read(want_html: bool) -> Extra {
        let Some(session) = session() else {
            return Extra::default();
        };
        let types = types(session);
        // gpui marks its own Wayland offer with `pid/<pid>`: Scoria's own
        // copy is text gpui reads, and asking this process for it from a
        // tool would wait on the very thread that is asking.
        let own = format!("pid/{}", std::process::id());
        if types.is_empty() || types.contains(&own) {
            return Extra::default();
        }
        let mut extra = Extra::default();
        if types.iter().any(|t| t == "text/uri-list") {
            if let Some(list) = get(session, "text/uri-list") {
                extra.files = scoria_paste::clipboard::uri_list_paths(
                    &scoria_paste::clipboard::decode_text(&list),
                )
                .into_iter()
                .map(|p| PathBuf::from(std::ffi::OsString::from_vec(p)))
                .filter(|p| p.is_file())
                .collect();
            }
        }
        if extra.files.is_empty() && want_html && types.iter().any(|t| t == "text/html") {
            extra.html = get(session, "text/html")
                .map(|b| scoria_paste::clipboard::decode_text(&b))
                .filter(|h| !h.trim().is_empty());
        }
        extra
    }

    pub(super) fn write_png(png: &[u8]) -> super::Written {
        use super::Written;
        use std::io::Write;
        if !matches!(session(), Some(Session::Wayland)) {
            return Written::Gpui;
        }
        // wl-copy reads its input, forks a child to serve the selection and
        // exits, so the wait is short; the child outlives it, as the copy
        // must.
        #[allow(clippy::disallowed_methods)] // the clipboard's own writer
        let child = Command::new("wl-copy")
            .args(["--type", "image/png"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(err) => return Written::Failed(format!("wl-copy: {err}")),
        };
        // Fed from a thread of its own: a tool that stalls before reading
        // would otherwise block this thread on a full pipe for good. Killing
        // the tool on the deadline closes the pipe, which ends the writer.
        let feeder = child.stdin.take().map(|mut stdin| {
            let png = png.to_vec();
            std::thread::spawn(move || stdin.write_all(&png).is_ok())
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let fed = feeder.and_then(|f| f.join().ok()).unwrap_or(true);
                    return if status.success() && fed {
                        Written::Done
                    } else {
                        Written::Failed(format!("wl-copy: {status}"))
                    };
                }
                Ok(None) if start.elapsed() < DEADLINE * 4 => {
                    std::thread::sleep(Duration::from_millis(3));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Written::Failed("wl-copy did not finish".into());
                }
            }
        }
    }
}
