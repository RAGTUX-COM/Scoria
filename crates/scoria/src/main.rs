//! Scoria application.
//!
//! `scoria <vault> [--note <path>]` opens a vault in the three-pane shell:
//! Files on the left, the reading view (or the source editor, Ctrl+E) in the
//! middle, and Backlinks, Outline and Tags on the right. A file argument
//! (`scoria Rocks/Basalt.md`) opens the vault that holds it and then the
//! note, and a `scoria://` or `obsidian://` argument is acted on once the
//! vault has loaded. `--synthetic N` and `--stress` keep the editor spike
//! from the first gate runnable; the other flags open the app in a given
//! state for screenshots and smoke tests, and `--control <socket>` lets a
//! test or the MCP server drive the running app instead (see
//! `docs/scoria/Development.md`).
//!
//! The command line itself lives in `scoria-cli`, which has no gpui in it:
//! the flag table and its help text, the file argument, and the handover
//! that makes a second `scoria` on an open vault raise that window instead
//! of starting a second one.

// A GUI program on Windows: started from Explorer or the taskbar it gets no
// console window. `attach_parent_console` gives a run from a terminal its
// output back.
#![windows_subsystem = "windows"]

mod a11y;
mod assets;
mod backlinks;
mod bases;
mod bookmarks;
mod canvas;
mod caret;
mod chooser;
mod clipboard_extra;
mod colour_picker;
mod control;
mod copy_results;
mod debug_info;
mod editor;
mod explorer;
mod export_modals;
mod file_menu;
mod fold;
mod git_question;
mod graph;
mod gutter;
mod help;
mod hover_preview;
mod inline_field;
mod keys;
mod main_window;
mod math;
mod media;
mod mentions;
mod mermaid;
mod migrate_modal;
mod open_link;
mod palette;
mod panes;
mod pdf;
mod plugin_tab;
mod popout;
mod preview;
mod prompt;
mod properties;
mod reading;
mod recovery_modal;
mod remote;
mod ribbon;
mod rtl;
mod search;
mod settings;
mod slides;
mod spellcheck;
mod suggest;
mod superseded;
mod switcher;
mod text_input;
mod theme;
mod title_field;
mod tree;
mod uri;
mod vaults;
mod watch;
mod workspace;
mod zoom;

use gpui::{
    actions, point, prelude::*, px, size, App, Bounds, Focusable, TitlebarOptions,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
};
use scoria_cli::{instance, Args, Forward, Target};
use scoria_commands::CommandRegistry;
use std::fmt::Write as _;
use std::sync::Arc;
use theme::Theme;
use workspace::{Commands, ViewMode, Workspace};

actions!(scoria, [Quit]);

/// A deterministic note of `lines` lines exercising headings, wikilinks,
/// tags, emphasis, code, lists, and callouts, for the 50k-line spike.
fn synthetic_note(lines: usize) -> String {
    const WORDS: &[&str] = &[
        "vault", "note", "link", "graph", "heading", "callout", "tag", "cursor", "scroll",
        "render", "parser", "cache", "index", "editor", "canvas", "search", "theme", "plugin",
    ];
    let mut out = String::with_capacity(lines * 48);
    let mut seed: u64 = 7;
    let mut pick = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        WORDS[(seed % WORDS.len() as u64) as usize]
    };
    out.push_str("---\ntitle: Synthetic\ntags: [spike]\n---\n");
    let mut n = 4;
    while n < lines {
        match n % 40 {
            0 => {
                let _ = writeln!(out, "\n## Section {} {}", n / 40, pick());
                n += 2;
            }
            7 => {
                let _ = writeln!(
                    out,
                    "> [!tip] {} {}\n> {} {} [[Note {}]]",
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    n
                );
                n += 2;
            }
            12..=15 => {
                let _ = writeln!(
                    out,
                    "- [ ] {} {} #{} [[Note {}|{}]]",
                    pick(),
                    pick(),
                    pick(),
                    n % 97,
                    pick()
                );
                n += 1;
            }
            20 => {
                let _ = writeln!(out, "```rust\nfn {}() {{ // [[not a link]] }}\n```", pick());
                n += 3;
            }
            _ => {
                let _ = writeln!(
                    out,
                    "{} {} **{}** {} [[Note {}#{}]] {} `{}` #{}/{} {} *{}* =={}== {}.",
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    n % 211,
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    pick(),
                    pick()
                );
                n += 1;
            }
        }
    }
    out
}

/// What the command line asked this process to do.
enum Startup {
    /// Open a window with these arguments.
    Run(Box<Args>),
    /// Nothing more to do: the help or the version was printed, or a Scoria
    /// that is already running took the arguments over.
    Done,
    /// Give up with this exit status, the message already printed.
    Failed(i32),
}

/// Everything the arguments decide before a window exists: the help text,
/// the version, what a path argument names, and whether this run belongs to
/// the Scoria that already has the vault open.
///
/// The exit statuses are the usual ones — 2 for a command line that could
/// not be used, 1 for a handover that was refused — so a script can tell a
/// typo from a vault that answered.
fn startup() -> Startup {
    let mut args = match scoria_cli::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("scoria: {error}");
            eprintln!("try `scoria --help`");
            return Startup::Failed(2);
        }
    };
    if args.help {
        print!("{}", scoria_cli::usage());
        return Startup::Done;
    }
    if args.version {
        println!("{}", scoria_cli::version());
        return Startup::Done;
    }
    // A folder is the vault; a file is a note (or a canvas, a base, a PDF)
    // in the vault above it, which is what a file manager hands over and
    // what shell completion produces.
    if let Some(given) = args.vault.clone() {
        match scoria_cli::resolve(&given) {
            Ok(Target::Vault(root)) => args.vault = Some(root),
            Ok(Target::File { vault, path }) => {
                args.vault = Some(vault);
                if args.note.is_none() && args.open_path.is_none() {
                    args.open_path = Some(path);
                }
            }
            Err(error) => {
                eprintln!("scoria: {error}");
                return Startup::Failed(2);
            }
        }
    }
    // `obsidian://open?vault=Rocks` is for the window showing Rocks, and
    // the app refuses a URI meant for another vault, so the vault the URI
    // names is what routes it.
    let named = args
        .uri
        .as_deref()
        .and_then(|uri| uri::parse(uri).ok())
        .and_then(|uri| uri.vault().map(str::to_string));
    match instance::forward(&args, named.as_deref()) {
        Ok(Forward::Handled) => return Startup::Done,
        Ok(Forward::NoInstance) => {}
        Err(error) => {
            eprintln!("scoria: {error}");
            return Startup::Failed(1);
        }
    }
    // No window has the vault the link names: this run opens that vault,
    // as Obsidian opens a vault it knows and has not open before it acts
    // on the link. Only a vault of the machine's list, whose folder is
    // there; any other name leaves the launch as it was, and the window
    // refuses the link.
    if args.vault.is_none() {
        let known = named.as_deref().and_then(instance::vault_named);
        if let Some(root) = known.filter(|root| root.is_dir()) {
            args.vault = Some(root);
        }
    }
    Startup::Run(Box::new(args))
}

/// Whether the window is opened without the desktop's own title bar, which
/// is what Obsidian's "Hidden" frame style means and its default on Linux
/// and Windows. Answered once: the window asks on the way up, and the
/// workspace asks again on every frame.
pub fn hidden_frame() -> bool {
    static HIDDEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIDDEN.get_or_init(|| frame_style() != "native")
}

/// The "Window frame style" this process runs with: `--frame`'s value,
/// `SCORIA_FRAME`'s, the one stored in `scoria.json`, or `hidden`. Obsidian
/// keeps the choice beside its vault list rather than under any vault, so
/// the stored value is the registry's (`VaultRegistry::frame`); the flag
/// and the variable are a way to try the other style for one run without
/// changing what the next run gets.
fn frame_style() -> String {
    // Parsed again rather than threaded through: `hidden_frame` is asked
    // from inside a paint, where there is no `Args` to hand it, and the
    // answer is kept in a `OnceLock` either way.
    if let Some(frame) = scoria_cli::parse(std::env::args().skip(1))
        .ok()
        .and_then(|args| args.frame)
    {
        return frame;
    }
    if let Ok(v) = std::env::var("SCORIA_FRAME") {
        return v;
    }
    stored_frame_style()
}

/// The frame style `scoria.json` holds, or `hidden`: what the Settings
/// dropdown shows, since the file is what the next start reads. Read once
/// and kept in step by [`remember_frame_style`], so the Interface tab does
/// not open the file on every frame.
pub fn stored_frame_style() -> String {
    stored_frame()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Writes the frame style to `scoria.json` and remembers it. The window
/// keeps the frame it opened with; the next start reads the file.
pub fn write_frame_style(value: &str) -> Result<(), String> {
    let Some(mut registry) =
        scoria_vault::registry::VaultRegistry::open().map_err(|e| e.to_string())?
    else {
        return Err("no configuration folder to keep it in".into());
    };
    registry.set_frame((value != "hidden").then_some(value));
    registry.save().map_err(|e| e.to_string())?;
    *stored_frame().lock().unwrap_or_else(|e| e.into_inner()) = value.to_string();
    Ok(())
}

fn stored_frame() -> &'static std::sync::Mutex<String> {
    static STORED: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
    STORED.get_or_init(|| {
        let stored = scoria_vault::registry::VaultRegistry::open()
            .ok()
            .flatten()
            .and_then(|r| r.frame().map(str::to_string))
            .unwrap_or_else(|| "hidden".into());
        std::sync::Mutex::new(stored)
    })
}

/// The families Settings → Appearance's font pages offer, and that a font
/// list is tested against. gpui's list adds its own fallback stack whether
/// the platform has those families or not, so each of them is kept only if
/// asking for it really lands on it; the display face Scoria bundles for
/// its wordmark (one weight, not a reading face) is left out.
fn installed_families(cx: &App) -> Vec<String> {
    const GPUI_FALLBACKS: &[&str] = &[
        "Helvetica",
        "Segoe UI",
        "Ubuntu",
        "Adwaita Sans",
        "Cantarell",
        "Noto Sans",
        "DejaVu Sans",
        "Arial",
    ];
    let text = cx.text_system().clone();
    theme::fonts::pickable(text.all_font_names(), |name| {
        if name == assets::DISPLAY_FONT_FAMILY {
            return true;
        }
        if !GPUI_FALLBACKS.contains(&name) {
            return false;
        }
        let id = text.resolve_font(&gpui::font(name.to_string()));
        !text
            .get_font_for_id(id)
            .is_some_and(|f| f.family.eq_ignore_ascii_case(name))
    })
}

/// The "Custom app icon" `scoria.json` records, for a window to carry.
/// Only X11 takes an icon from the app (gpui reads `WindowOptions::icon`
/// there alone); everywhere else the icon is the executable's or the
/// desktop entry's, so the file is not even read.
pub fn custom_window_icon() -> Option<Arc<image::RgbaImage>> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let path = scoria_vault::registry::VaultRegistry::open()
        .ok()
        .flatten()?
        .icon_path()?;
    Some(Arc::new(image::open(path).ok()?.into_rgba8()))
}

/// Every key binding in the app, from scratch: the views' own and the
/// registry's hotkeys. Called at startup and again whenever `hotkeys.json`
/// changes, since a binding made from the old registry would otherwise stay.
pub fn bind_all_keys(cx: &mut App, registry: &CommandRegistry) {
    cx.clear_key_bindings();
    editor::bind_keys(cx);
    workspace::bind_keys(cx, registry);
    text_input::bind_keys(cx);
    switcher::bind_keys(cx);
    graph::bind_keys(cx);
    canvas::view::bind_keys(cx);
    pdf::view::bind_keys(cx);
    bases::toolbar::bind_keys(cx);
    explorer::bind_keys(cx);
    file_menu::bind_keys(cx);
    settings::bind_keys(cx);
    help::bind_keys(cx);
    vaults::bind_keys(cx);
    prompt::bind_keys(cx);
    copy_results::bind_keys(cx);
    debug_info::bind_keys(cx);
    open_link::bind_keys(cx);
    git_question::bind_keys(cx);
    slides::bind_keys(cx);
    migrate_modal::bind_keys(cx);
    export_modals::bind_keys(cx);
    media::bind_keys(cx);
    // Quit is Ctrl+Q on Windows and Linux and Cmd+Q on macOS, where Ctrl+Q
    // is nothing.
    keys::bind(cx, vec![keys::key("mod-q", Quit, None)]);
}

/// Joins the console of the terminal that started this process, so `--help`,
/// `--version`, `--stress` and errors still print there now that the program
/// is not a console one. Without a parent console (Explorer, the taskbar, a
/// launcher) the call fails and there is nothing to print to, which is the
/// point. Handles the parent redirected are kept: attaching only fills in
/// the ones that were missing.
#[cfg(windows)]
fn attach_parent_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: no pointers; the call only changes which console this process has.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// The app is going and nothing can stop it: the main window saves what a
/// quit saves, and copies what a quit would have stayed for
/// ([`Workspace::on_termination`]). A window that is closed, or is being
/// updated right now, has no answer; there is nothing more to try then.
fn save_before_going(cx: &mut App) {
    if let Some(main) = main_window::handle(cx) {
        main.update(cx, |ws, _, cx| ws.on_termination(cx)).ok();
    }
}

/// Whether `signal` was set to be ignored by whoever started the app
/// (`nohup` does that to SIGHUP, a shell to a background job's SIGINT): it
/// stays ignored then.
#[cfg(unix)]
fn is_ignored(signal: libc::c_int) -> bool {
    // SAFETY: with no new action given, `sigaction` only reads the present
    // one into `old`, which is a plain struct of integers and pointers.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal, std::ptr::null(), &mut old) == 0
            && old.sa_sigaction == libc::SIG_IGN
    }
}

/// SIGTERM, SIGINT and SIGHUP (a `kill`, a logout or shutdown, Ctrl+C in
/// the terminal the app was started from, that terminal closing) save
/// everything and quit, instead of ending the process where it stands.
///
/// The handler itself only writes a byte to a pipe (`async-signal` on
/// `signal-hook-registry`); the saving is done here, on the main thread,
/// between two events like any other task. The handlers stay installed, so
/// a second signal during the save waits its turn and cannot cut a file
/// short. A process that no longer runs its event loop does not get here:
/// [`end_unanswered`] ends that one.
#[cfg(unix)]
fn quit_on_signals(cx: &mut App) {
    use async_signal::{Signal, Signals};
    use futures::StreamExt;
    use std::sync::atomic::Ordering;
    let heard: Vec<Signal> = [Signal::Term, Signal::Int, Signal::Hup]
        .into_iter()
        .filter(|signal| !is_ignored(*signal as libc::c_int))
        .collect();
    let Ok(mut signals) = Signals::new(heard.iter().copied()) else {
        return;
    };
    // Heard a second time, by a thread of its own.
    if let Ok(watched) = Signals::new(heard) {
        end_unanswered(watched);
    }
    cx.spawn(async move |cx| {
        while signals.next().await.is_some() {
            SIGNAL_TAKEN.store(true, Ordering::SeqCst);
            cx.update(|cx| {
                save_before_going(cx);
                control::cleanup();
                cx.quit();
            });
        }
    })
    .detach();
}

/// The main thread has taken a signal and is saving, or has saved: from
/// here on it is given all the time it needs.
#[cfg(unix)]
static SIGNAL_TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long the main thread has to take a signal before the process is
/// ended without it.
#[cfg(unix)]
const SIGNAL_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// How long after a signal a write still under way is waited for before
/// the process is ended with it unfinished.
#[cfg(unix)]
const WRITE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether a signal heard `waited` ago is given up on: the main thread has
/// not `taken` it in [`SIGNAL_PATIENCE`], so it is not running its event
/// loop and never will save. While it is `writing` a file, which is the
/// one thing it may be slow at that must not be cut (a save to a share that
/// answers late), it is given `write_patience` instead
/// ([`WRITE_PATIENCE`]): a write that has not come back by then (an
/// `fsync` on a mount that is gone) never will, and the process would
/// otherwise outlive every signal but SIGKILL. Never once it has taken the
/// signal.
///
/// Both waits count from the signal, not from when a write began: a main
/// thread that goes from one hung write into the next cannot hold the
/// process for longer, and a write that was under way when the signal came
/// has all of `write_patience` to finish.
#[cfg(unix)]
fn gives_up_on_signal(
    waited: std::time::Duration,
    taken: bool,
    writing: bool,
    write_patience: std::time::Duration,
) -> bool {
    !taken && waited >= SIGNAL_PATIENCE && (!writing || waited >= write_patience)
}

/// SIGTERM always ends the app: when the main thread does not take a signal
/// (it hangs, in a loop or in a read that never answers), a thread of its
/// own ends the process [`SIGNAL_PATIENCE`] later ([`WRITE_PATIENCE`] when
/// it hangs inside a write), by the signal's own
/// default so whoever sent it sees what it would have seen before the app
/// heard signals. The unsaved text as last noted for the panic hook goes to
/// copies first ([`workspace::copy_noted_unsaved`]).
#[cfg(unix)]
fn end_unanswered(mut signals: async_signal::Signals) {
    use futures::StreamExt;
    use std::sync::atomic::Ordering;
    let watch = move || {
        // Parked until the first signal; `async-io`'s own thread wakes it.
        let Some(Ok(signal)) = futures::executor::block_on(signals.next()) else {
            return;
        };
        let heard = std::time::Instant::now();
        let given_up = || {
            let taken = SIGNAL_TAKEN.load(Ordering::SeqCst);
            gives_up_on_signal(
                heard.elapsed(),
                taken,
                scoria_vault::write_in_flight(),
                WRITE_PATIENCE,
            )
        };
        while !SIGNAL_TAKEN.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if !given_up() {
                continue;
            }
            workspace::copy_noted_unsaved();
            // The copies took a moment: the main thread may be back.
            if !given_up() {
                continue;
            }
            control::cleanup();
            let signal = signal as libc::c_int;
            // SAFETY: `signal` and `raise` are async-signal-safe calls with
            // plain integer arguments; putting the default action back and
            // raising the signal ends the process as the signal would have.
            unsafe {
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
                libc::_exit(128 + signal);
            }
        }
    };
    let _ = std::thread::Builder::new()
        .name("signals".into())
        .spawn(watch);
}

fn main() {
    #[cfg(windows)]
    attach_parent_console();
    let args = match startup() {
        Startup::Run(args) => args,
        Startup::Done => return,
        Startup::Failed(code) => std::process::exit(code),
    };
    // From here on a panic on this thread first copies what is unsaved.
    workspace::install_panic_hook();
    // A run that opens a vault binds the socket named after it, so the next
    // `scoria` on the same vault finds this window. Taken before gpui
    // starts, since binding happens inside the app.
    let handover = args
        .single_instance()
        .then(|| args.vault.as_deref().and_then(instance::prepare))
        .flatten();
    // The theme comes from appearance.json and the key bindings from
    // hotkeys.json; read both before the window opens so the first frame
    // already has the right colors and keys.
    let vault = args
        .vault
        .as_ref()
        .and_then(|root| scoria_vault::Vault::open(root).ok());
    // The window is what knows the desktop's colour scheme, and it does not
    // exist yet; dark is assumed here and the theme is rebuilt below once
    // the window can answer, which only matters for `theme: "system"`.
    let appearance = vault.as_ref().and_then(|v| v.appearance_config().ok());
    let theme = match (vault.as_ref(), appearance.as_ref()) {
        (Some(v), Some(a)) => {
            let mut theme = Theme::load(v.root(), v.config_dir(), a, true);
            // The size kept for the vault, read only: the workspace's first
            // theme reload copies the file's size in when none is kept.
            theme.base_font_size = theme::fonts::vault_font_size(v.root(), a.base_font_size, false);
            theme
        }
        _ => Theme::dark(),
    };
    let mut registry = CommandRegistry::with_known_ids();
    // A core plugin that is off has no commands: not in the palette, and
    // nothing bound to its keys. `core-plugins.json` is read here so the
    // first frame is already right, and `change_setting` rebuilds this the
    // same way when a toggle changes it.
    if let Some(vault) = vault.as_ref() {
        let core = vault.core_plugins().unwrap_or_default();
        registry.retain_enabled(|id| {
            scoria_formats::config::CORE_PLUGINS
                .iter()
                .find(|p| p.id == id)
                .is_none_or(|p| {
                    scoria_formats::config::CorePlugins::is_enabled_or_default(core.as_ref(), p)
                })
        });
    }
    if let Some(hotkeys) = vault.as_ref().and_then(|v| v.hotkeys().ok()) {
        registry.apply_overrides(&hotkeys);
    }
    drop(vault);
    let registry = Arc::new(registry);

    // Obsidian's "Window frame style" is "Hidden" on Linux and Windows: no
    // title bar of the desktop's, the tab strip at the window's top edge and
    // the window buttons in its right corner. `--frame native` asks the
    // desktop for its own frame instead, which is the choice for a
    // compositor that draws client windows badly.
    let frame = args.frame.clone().unwrap_or_else(frame_style);
    let decorations = if frame == "native" {
        WindowDecorations::Server
    } else {
        WindowDecorations::Client
    };

    let app = gpui::Application::with_platform(zoom::ZoomPlatform::wrap(
        gpui_platform::current_platform(false),
    ))
    .with_assets(assets::Assets);
    // macOS keeps the app running when its last window closes, and then the
    // Dock icon or the Finder launching it again is this event, not a new
    // process: it brings the main window back. Only macOS sends it, and only
    // when no window is open. Nothing runs against the window here, so the
    // wait for it is dropped; the window opens all the same.
    app.on_reopen(|cx| {
        drop(main_window::ensure(cx));
    });
    app.run(move |cx: &mut App| {
        cx.set_global(theme);
        // Remote images (`![alt](https://...)`) load through gpui's `img()`,
        // which fetches with the app's HTTP client; the default refuses all.
        cx.set_http_client(std::sync::Arc::new(remote::RemoteClient::new()));
        if let Err(e) = cx.text_system().add_fonts(assets::fonts()) {
            eprintln!("could not register the bundled fonts: {e}");
        }
        scoria_mermaid::set_fonts(assets::mermaid_fonts());
        theme::fonts::set_installed(installed_families(cx));
        bind_all_keys(cx, &registry);
        cx.set_global(Commands(registry));

        let (width, height) = args.size.unwrap_or((1400.0, 900.0));
        // `theme: "system"` follows the desktop, which is Obsidian's default
        // and what a vault with no theme key means; only a window can say
        // which the desktop is.
        let follows_system = appearance
            .as_ref()
            .is_some_and(|a| !matches!(a.theme.as_deref(), Some("moonstone") | Some("obsidian")));
        // How a main window is opened: now, and again on macOS after the
        // last one was closed (see `main_window`).
        let open: main_window::Opener =
            std::rc::Rc::new(move |vault: Option<std::path::PathBuf>, cx: &mut App| {
                let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
                let opening = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some("Scoria".into()),
                            // What hides the caption on Windows and macOS,
                            // where `window_decorations` is not read at all:
                            // the window keeps the system's shadow and resize
                            // border and loses only the title bar, which is
                            // the frame Obsidian draws there. macOS keeps its
                            // traffic lights, at the point Obsidian's window
                            // options put them; the workspace pads the header
                            // under them (see `frame_left_space`).
                            appears_transparent: (cfg!(target_os = "windows")
                                || cfg!(target_os = "macos"))
                                && frame != "native",
                            traffic_light_position: (cfg!(target_os = "macos")
                                && frame != "native")
                                .then(|| point(px(19.), px(12.))),
                        }),
                        // The see-through title bar would otherwise drag
                        // the window from a press on a tab; see
                        // `frame_window_options`.
                        is_movable: !(cfg!(target_os = "macos") && frame != "native"),
                        // KWin only honours the xdg-activation token that
                        // `activate_window` asks for when it can tie it to an
                        // application, which is what this id is for.
                        app_id: Some("scoria".into()),
                        window_decorations: Some(decorations),
                        // A client-drawn frame paints its shadow in a margin
                        // around the content, which has to be see-through.
                        // Only Linux draws that margin: Windows keeps the
                        // system's shadow outside the window, so a
                        // transparent background there would only show the
                        // desktop through the app's own rounded corners.
                        window_background: match decorations {
                            WindowDecorations::Client if !cfg!(target_os = "windows") => {
                                WindowBackgroundAppearance::Transparent
                            }
                            _ => WindowBackgroundAppearance::Opaque,
                        },
                        window_min_size: Some(size(px(480.), px(320.))),
                        icon: custom_window_icon(),
                        ..Default::default()
                    },
                    |window, cx| cx.new(|cx| Workspace::new(vault, window, cx)),
                );
                // gpui opens a window from a task of its own, so the theme
                // check follows it there. The task is awaited rather than
                // dropped: dropping it while pending cancels the window.
                cx.spawn(async move |cx| {
                    let window = opening.await?;
                    // Now there is a window to ask.
                    if follows_system {
                        cx.update(|cx| {
                            let dark = window
                                .update(cx, |_, window, _| {
                                    matches!(
                                        window.appearance(),
                                        WindowAppearance::Dark | WindowAppearance::VibrantDark
                                    )
                                })
                                .unwrap_or(true);
                            window
                                .update(cx, |ws, _, cx| ws.set_system_dark(dark, cx))
                                .ok();
                        });
                    }
                    Ok(window)
                })
            });
        let opening = main_window::init(args.vault.clone(), open, cx);
        cx.on_action(move |_: &Quit, cx| {
            // Save the note and the layout before the window goes away. The
            // window is the main window as it is now: on macOS the one this
            // run opened may have been closed and another opened since.
            //
            // Not from in here: Ctrl+Q arrives while the window that took
            // the key is being updated, and a window cannot be updated from
            // inside its own update. Asked here, `on_quit` never ran, and
            // the app went with whatever the autosave had not written yet.
            cx.defer(|cx| {
                if let Some(main) = main_window::handle(cx) {
                    // No answer is a window that is closed: nothing is open
                    // in it to lose.
                    if !main.update(cx, |ws, _, cx| ws.on_quit(cx)).unwrap_or(true) {
                        return;
                    }
                }
                control::cleanup();
                cx.quit();
            });
        });
        // Ctrl+Q is not the only way out: closing the window from the
        // titlebar quits too on Linux and Windows (on macOS the app stays,
        // as macOS apps do, until it is quit from the Dock), and a socket
        // file left behind makes the next run look like one that is
        // already listening.
        //
        // Nor is a quit the only end. gpui comes here for all of them but a
        // kill: after `cx.quit()`, when the session ends (WM_ENDSESSION on
        // Windows, applicationWillTerminate on macOS), and on Linux when
        // the event loop stops because the compositor's connection closed.
        // None of them can be refused any more, so everything is saved now
        // (after a quit that already did, this finds nothing to write).
        cx.on_app_quit(|cx| {
            save_before_going(cx);
            control::cleanup();
            // A recording still being encoded is finished first.
            scoria_audio::session::wait_pending();
            async {}
        })
        .detach();
        #[cfg(unix)]
        quit_on_signals(cx);

        // Everything that needs the window follows it into a task: gpui
        // opens it from a task of its own (see `main_window`).
        cx.spawn(async move |cx| {
            let window = opening.await.expect("open main window");
            cx.update(move |cx| {
                // Bound before the startup flags are applied, so `--control`
                // composes with `--note`, `--source` and the rest of them.
                if let Some(path) = args.control.clone() {
                    control::start(path, control::Scope::Full, cx);
                }
                if let Some(path) = handover.clone() {
                    control::start(path, control::Scope::Instance, cx);
                }

                let note = args.note.clone();
                let open_path = args.open_path.clone();
                let search = args.search.clone();
                let switcher = args.switcher.clone();
                let pane = args.pane.clone();
                let graph = args.graph.clone();
                let palette = args.palette.clone();
                let settings_tab = args.settings.clone();
                let source = args.source;
                let type_text = args.type_text.clone();
                let accept = args.accept.clone();
                let uri = args.uri.clone();
                let cell = args.cell;
                let command = args.command.clone();
                let template = args.template.clone();
                let menu = args.menu.clone();
                let reading = args.reading;
                let find = args.find.clone();
                let find_all = args.find_all.clone();
                let rename = args.rename.clone();
                let prompt = args.prompt.clone();
                let synthetic = args.synthetic;
                window
                    .update(cx, |ws, window, cx| {
                        if let Some(lines) = synthetic {
                            let text = synthetic_note(lines);
                            ws.editor().update(cx, |editor, cx| {
                                editor.set_text(format!("synthetic-{lines}.md"), text, cx);
                                editor.set_scratch();
                            });
                            ws.set_mode(ViewMode::Source, window, cx);
                            // The flag loop below never runs for a synthetic note, so
                            // this is as arranged as the window is going to get.
                            ws.mark_started();
                        } else {
                            window.focus(&ws.focus_handle(cx), cx);
                        }
                    })
                    .expect("window update");
                cx.activate(true);

                // The vault indexes in the background; open the requested note once it lands.
                if synthetic.is_none() {
                    cx.spawn(async move |cx| loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(16))
                            .await;
                        let done = window
                            .update(cx, |ws, window, cx| {
                                if !ws.is_loaded() {
                                    return false;
                                }
                                // The vault's default view mode, unless a flag says
                                // otherwise — or `workspace.json` restored the tabs,
                                // each in the mode it recorded.
                                let mode = if source {
                                    Some(ViewMode::Source)
                                } else if reading {
                                    Some(ViewMode::Reading)
                                } else if ws.layout_restored() {
                                    None
                                } else {
                                    Some(ws.default_mode())
                                };
                                if let Some(mode) = mode {
                                    ws.set_mode(mode, window, cx);
                                }
                                // With a layout restored and no note asked for, the
                                // window stays as `workspace.json` left it, which is
                                // the empty state when nothing was open.
                                let opened = match (&open_path, &note) {
                                    // A file argument names the file itself, so
                                    // it is opened by path rather than resolved
                                    // as a link: a `.canvas`, `.base` or `.pdf`
                                    // is no link target, and two notes of the
                                    // same name in different folders are
                                    // distinct files.
                                    (Some(path), _) => match ws.vault_file_path(path) {
                                        Some(key) => {
                                            ws.open_file(key, None, cx);
                                            true
                                        }
                                        None => {
                                            eprintln!("scoria: no such file in the vault: {path}");
                                            false
                                        }
                                    },
                                    (None, Some(n)) => ws.open_by_name(n, cx),
                                    (None, None) => false,
                                };
                                if !opened && !ws.layout_restored() {
                                    ws.open_first(cx);
                                }
                                if let Some(q) = &search {
                                    ws.show_search(q, Some(window), cx);
                                }
                                if let Some(q) = &switcher {
                                    ws.open_switcher(q, window, cx);
                                }
                                if let Some(p) = &pane {
                                    ws.show_right_tab(p, cx);
                                }
                                if let Some(g) = &graph {
                                    ws.show_graph(g == "local", window, cx);
                                }
                                if let Some(q) = &palette {
                                    ws.open_palette(q, window, cx);
                                }
                                if let Some(t) = &settings_tab {
                                    ws.open_settings(settings::Tab::parse(t), window, cx);
                                }
                                if let Some(q) = &find {
                                    ws.open_find(q, false, window, cx);
                                }
                                if let Some(q) = &find_all {
                                    ws.open_find(q, false, window, cx);
                                    ws.editor()
                                        .update(cx, |e, cx| e.find_all_matches(window, cx));
                                }
                                if let Some(name) = &rename {
                                    ws.rename_current(name, window, cx);
                                }
                                if let Some(kind) = &prompt {
                                    ws.open_file_prompt(kind, window, cx);
                                }
                                if let Some(ix) = cell {
                                    ws.editor().update(cx, |e, cx| e.edit_cell(ix, window, cx));
                                }
                                if let Some(t) = &type_text {
                                    ws.editor().update(cx, |e, cx| e.type_text(t, window, cx));
                                }
                                if let Some(keys) = &accept {
                                    ws.editor()
                                        .update(cx, |e, cx| e.press_keys(keys, window, cx));
                                }
                                if let Some(ids) = &command {
                                    for id in ids.split(',') {
                                        ws.run_command(id.trim(), window, cx);
                                    }
                                }
                                if let Some(q) = &template {
                                    ws.pick_template(q, window, cx);
                                }
                                if let Some(key) = &menu {
                                    ws.open_settings_menu(key, cx);
                                }
                                if let Some(u) = &uri {
                                    if let Err(err) = ws.handle_uri(u, window, cx) {
                                        eprintln!("{err}");
                                    }
                                }
                                ws.mark_started();
                                true
                            })
                            .unwrap_or(true);
                        if done {
                            break;
                        }
                    })
                    .detach();
                }

                let stress = match args.stress {
                    Some(_) if args.control.is_some() => {
                        eprintln!("--stress is ignored with --control: the socket drives the app");
                        None
                    }
                    steps => steps,
                };
                if let Some(steps) = stress {
                    cx.spawn(async move |cx| {
                        // Without `--synthetic` the run edits the opened note (and
                        // saves it): wait for the vault to index and the note to open.
                        while synthetic.is_none() {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(50))
                                .await;
                            let ready = window
                                .update(cx, |ws, window, cx| {
                                    let open = ws.is_loaded() && ws.current().is_some();
                                    if open && !ws.mode().is_editing() {
                                        ws.set_mode(ViewMode::Source, window, cx);
                                    }
                                    open
                                })
                                .unwrap_or(true);
                            if ready {
                                break;
                            }
                        }
                        let started = std::time::Instant::now();
                        for step in 0..steps {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(8))
                                .await;
                            let _ = window.update(cx, |ws, window, cx| {
                                ws.editor()
                                    .update(cx, |editor, cx| editor.stress_step(step, window, cx));
                            });
                        }
                        // Let the last parse land (and, on a real note, the autosave
                        // fire) before reporting.
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(if synthetic.is_some() {
                                1500
                            } else {
                                3000
                            }))
                            .await;
                        let report = window
                            .update(cx, |ws, _, cx| ws.editor().read(cx).report())
                            .unwrap_or_default();
                        eprintln!(
                            "stress: {steps} steps in {:.1} s\n{report}",
                            started.elapsed().as_secs_f64()
                        );
                        cx.update(|cx| cx.quit());
                    })
                    .detach();
                }
            });
        })
        .detach();
    });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_signal_is_given_up_on_only_when_the_main_thread_neither_took_it_nor_writes() {
        let (soon, late) = (SIGNAL_PATIENCE / 2, SIGNAL_PATIENCE);
        let long = WRITE_PATIENCE;
        assert!(long > late);
        let gives_up = |waited, taken, writing| gives_up_on_signal(waited, taken, writing, long);
        // A busy main thread is waited for.
        assert!(!gives_up(soon, false, false));
        assert!(!gives_up(Duration::ZERO, false, false));
        // One that never took the signal is not, any longer.
        assert!(gives_up(late, false, false));
        // A write under way is not cut while it may still be a slow one.
        assert!(!gives_up(late, false, true));
        assert!(!gives_up(long - Duration::from_millis(1), false, true));
        // One that has not come back a minute after the signal never
        // will: the process ends all the same.
        assert!(gives_up(long, false, true));
        assert!(gives_up(long * 100, false, true));
        // The wait is counted from the signal, whichever write is under
        // way by then: with a shorter one given, it is over sooner.
        assert!(gives_up_on_signal(late, false, true, late));
        assert!(!gives_up_on_signal(soon, false, true, Duration::ZERO));
        // Never the save the signal itself started.
        assert!(!gives_up(long * 100, true, false));
        assert!(!gives_up(long * 100, true, true));
    }
}
