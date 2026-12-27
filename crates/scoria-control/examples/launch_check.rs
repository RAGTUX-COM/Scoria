//! Starts a built `scoria` on a throwaway vault, drives it over the control
//! socket until it has painted a note, quits it the same way and fails if
//! any of that does not happen. CI runs it after every build of the app, so
//! a binary that crashes on start (a Metal, DirectX, Vulkan or gpui failure),
//! never binds its socket or never paints a frame fails the job instead of
//! reaching a release.
//!
//! ```text
//! cargo run -p scoria-control --example launch_check -- target/release/scoria \
//!     [--timeout <secs>] [--before-quit <program>]
//! ```
//!
//! It opens `Welcome.md`, waits for three painted frames with nothing left
//! to do, checks the window's state names the vault and the note, runs
//! `--before-quit` (a program, no arguments) if given while the window is
//! still up, then sends `quit` and wants a zero exit. `tools/ci/launch-check.sh`
//! is how CI calls it.
//!
//! What it proves is that the window came up and drew on whatever renderer
//! the machine has: on a CI runner that is a software one (WARP, lavapipe or
//! a virtual GPU), not the hardware a person runs it on.

use scoria_control::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    const USAGE: &str =
        "usage: launch_check <scoria binary> [--timeout <secs>] [--before-quit <program>]";
    let Some(binary) = args.next().map(PathBuf::from) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut timeout = Duration::from_secs(120);
    let mut before_quit = None;
    while let Some(arg) = args.next() {
        match (arg.to_str(), args.next()) {
            (Some("--timeout"), Some(secs)) => match secs.to_str().and_then(|s| s.parse().ok()) {
                Some(secs) => timeout = Duration::from_secs(secs),
                None => {
                    eprintln!("launch_check: --timeout takes whole seconds, not {secs:?}");
                    return ExitCode::from(2);
                }
            },
            (Some("--before-quit"), Some(program)) => before_quit = Some(PathBuf::from(program)),
            _ => {
                eprintln!("launch_check: unknown argument {arg:?}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }

    // A vault of one note and a socket beside it, both new. The socket path
    // is kept short: a Unix socket's path has to fit in about a hundred bytes,
    // and macOS's temporary folder is already half of that.
    let tmp = std::env::temp_dir();
    let tag = format!("scoria-launch-{}", std::process::id());
    let vault = tmp.join(&tag);
    let socket = tmp.join(format!("{tag}.sock"));
    let _ = std::fs::remove_file(&socket);
    if let Err(e) = std::fs::create_dir_all(&vault)
        .and_then(|()| std::fs::write(vault.join("Welcome.md"), "# Welcome\n\nStarted by CI.\n"))
    {
        eprintln!(
            "launch_check: cannot make the vault at {}: {e}",
            vault.display()
        );
        return ExitCode::FAILURE;
    }

    println!(
        "launch_check: starting {} on {}",
        binary.display(),
        vault.display()
    );
    #[allow(clippy::disallowed_methods)] // the app that is checked
    let child = Command::new(&binary)
        .arg(&vault)
        .arg("--control")
        .arg(&socket)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            eprintln!("launch_check: cannot start {}: {e}", binary.display());
            return ExitCode::FAILURE;
        }
    };

    let started = Instant::now();
    let result = drive(
        &mut child,
        &socket,
        before_quit.as_deref(),
        started + timeout,
    );
    let code = match result {
        Ok(()) => {
            println!(
                "launch_check: ok, up, painted and quit in {:.1} s",
                started.elapsed().as_secs_f32()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("launch_check: FAILED: {e}");
            let _ = child.kill();
            let _ = child.wait();
            ExitCode::FAILURE
        }
    };
    let _ = std::fs::remove_dir_all(&vault);
    let _ = std::fs::remove_file(&socket);
    code
}

fn drive(
    child: &mut Child,
    socket: &Path,
    before_quit: Option<&Path>,
    deadline: Instant,
) -> Result<(), String> {
    let mut client = connect(child, socket, deadline)?;
    let ping = call(&mut client, "ping", json!({}), deadline)?;
    println!("launch_check: socket up: {ping}");

    let loaded = call(
        &mut client,
        "wait_loaded",
        json!({"timeout_ms": 60_000}),
        deadline,
    )?;
    if loaded["loaded"] != json!(true) {
        return Err(format!("the vault never finished loading: {loaded}"));
    }
    call(&mut client, "open", json!({"name": "Welcome"}), deadline)?;
    // Frames painted with nothing left to do: the renderer drew the note.
    let idle = call(
        &mut client,
        "wait_idle",
        json!({"frames": 3, "timeout_ms": 60_000}),
        deadline,
    )?;
    println!("launch_check: painted: {idle}");
    if idle["timed_out"] != json!(false) || idle["frames"].as_u64().unwrap_or(0) == 0 {
        return Err(format!("the window never painted a quiet frame: {idle}"));
    }
    let state = call(&mut client, "state", json!({"rows": 3}), deadline)?;
    let (loaded, path) = (&state["vault"]["loaded"], &state["file"]["path"]);
    if *loaded != json!(true) || *path != json!("Welcome.md") {
        return Err(format!(
            "the window does not show the note: vault.loaded = {loaded}, file.path = {path}"
        ));
    }
    println!("launch_check: showing {path}");

    // Whatever else the caller wants checked while the window is up: on
    // Linux, CI looks at the X server's pixels.
    if let Some(program) = before_quit {
        #[allow(clippy::disallowed_methods)] // what CI named on the command line
        let status = Command::new(program)
            .status()
            .map_err(|e| format!("cannot run {}: {e}", program.display()))?;
        if !status.success() {
            return Err(format!("{} failed: {status}", program.display()));
        }
    }

    call(&mut client, "quit", json!({}), deadline)?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("quit, but exited with {status}")),
            Ok(None) if Instant::now() >= deadline => {
                return Err("asked to quit, but still running".into())
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("cannot wait for the app: {e}")),
        }
    }
}

/// Connects once the app has bound its socket, noticing an app that exited
/// (crashed) on the way rather than waiting out the whole timeout for it.
fn connect(child: &mut Child, socket: &Path, deadline: Instant) -> Result<Client, String> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the app exited before its control socket came up: {status}"
            ));
        }
        match Client::connect(socket, Duration::from_millis(250)) {
            Ok(client) => return Ok(client),
            Err(e) if Instant::now() >= deadline => {
                return Err(format!(
                    "no control socket at {} in time: {e}",
                    socket.display()
                ))
            }
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn call(
    client: &mut Client,
    method: &str,
    params: Value,
    deadline: Instant,
) -> Result<Value, String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(format!("out of time before `{method}`"));
    }
    client
        .call_timeout(method, params, left)
        .map_err(|e| format!("`{method}`: {e}"))
}
