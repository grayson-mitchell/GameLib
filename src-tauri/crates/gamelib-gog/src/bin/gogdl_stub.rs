//! Stand-in for the gogdl binary, used only by the flow tests behind feature `harness` (D-28: CI never runs
//! the real gogdl). It replays a recorded transcript case directory.
//!
//! The case directory (a committed transcript, or one a test writes) holds:
//! - `chunks.json`: a JSON array of `{ "pipe": "stdout" | "stderr", "text": string, "delayMs": number }`.
//! - `meta.json`: at least `exit` `{ "code": number | null, "signal": string | null }`. Optional `"hold": true`
//!   makes the stub sleep after the replay until it is killed (the abort tests end it with `run_abort`). Optional
//!   `"authFile"` (any JSON value) makes the stub write that value's text to the path after `--auth-config-path`, with a
//!   plain write that creates no folder, before the replay, as the real gogdl writes `auth.json` before it prints: when
//!   the write fails it prints one line on stderr and exits 1 with nothing on stdout, as the real gogdl does. Optional
//!   `"manifest"` (a file name) makes the stub write `{}` to that name in gogdl's manifests folder under
//!   `GOGDL_CONFIG_PATH` after the replay, as the real gogdl writes a manifest when a download ends. Optional
//!   `"waitFor"` (a file path) makes the stub wait, at most [`WAIT_LIMIT`], until that file has content before it exits. The
//!   other keys (`gogdlVersion`, `capturedOn`, `source`, `owedLive`, `argv`, `env`, `redaction`) describe the
//!   capture and are not read here.
//!
//! Environment (test-harness variables; never one of the eight home or config variables):
//! - `GAMELIB_GOG_STUB_CASE`: the case directory to replay. Required.
//! - `GAMELIB_GOG_STUB_RECORD`: when set, a file the stub writes first, holding one JSON object
//!   `{ "argv": [...], "gogdlConfigPath": string | null }`: the arguments after the program name and the
//!   `GOGDL_CONFIG_PATH` the stub was given.
//!
//! - `GAMELIB_GOG_STUB_COMET_CASE`, `_COMET_SPAWNS`, `_COMET_RECORD`: what the same three mean when the stub is run as comet (its
//!   first argument starts with `--access-token=`); each falls back to the plain variable.
//! - `GAMELIB_GOG_STUB_SPAWNS`: when set, a file the stub appends one line to, its own process id, before it
//!   replays anything. Unlike the record (one object, overwritten by every run) it counts spawns, and it names the
//!   pid a shutdown test checks is gone afterwards.
//!
//! Replay: each chunk is written whole to its pipe and flushed, then the stub sleeps `delayMs` capped at
//! [`MAX_DELAY_MS`], so a replayed install of thousands of chunks stays fast. A pipe may coalesce consecutive
//! chunks on the reading side, so chunk-exact parser proofs replay in process; a test over this binary
//! asserts on a stream's text and the final state, never on per-chunk boundaries.
//!
//! Exit: a `code` exits with it; a `signal` name (`SIGTERM`, `SIGKILL`, ...) is raised on the stub itself, as
//! the launch crate's stub game does (unix; elsewhere the stub exits 1); neither exits 0.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::time::Duration;

use serde_json::{json, Value};

/// The longest a chunk's recorded delay is honoured.
const MAX_DELAY_MS: u64 = 5;
/// The longest a case's `waitFor` file is waited for.
const WAIT_LIMIT: Duration = Duration::from_secs(30);

fn fail(message: &str) -> ! {
    eprintln!("gamelib-gog-stub: {message}");
    // A game's stderr goes to a launch log nobody reads, so a launch test that finds its game never started needs the reason
    // somewhere it can look: beside the stub binary, with the names (never the values) of the stub variables it was given.
    if let Ok(exe) = std::env::current_exe() {
        let mut path = exe.into_os_string();
        path.push(".failure.txt");
        let given: Vec<&str> = [
            "GAMELIB_GOG_STUB_CASE",
            "GAMELIB_GOG_STUB_RECORD",
            "GAMELIB_GOG_STUB_SPAWNS",
        ]
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| writeln!(file, "{message} (given: {given:?})"));
    }
    exit(70)
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| fail(&format!("cannot read {}: {e}", path.display())));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| fail(&format!("{} is not JSON: {e}", path.display())))
}

fn record(path: &Path) {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let config = std::env::var_os("GOGDL_CONFIG_PATH")
        .map(|v| Value::String(v.to_string_lossy().into_owned()))
        .unwrap_or(Value::Null);
    let body = json!({ "argv": argv, "gogdlConfigPath": config });
    std::fs::write(path, body.to_string())
        .unwrap_or_else(|e| fail(&format!("cannot write the record file: {e}")));
}

fn note_spawn(path: &Path) {
    use std::io::Write as _;
    let line = format!("{}\n", std::process::id());
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(line.as_bytes()));
    if let Err(e) = written {
        fail(&format!("cannot append to the spawn file: {e}"));
    }
}

fn replay(chunks: &Value) {
    let Some(chunks) = chunks.as_array() else {
        fail("chunks.json is not an array")
    };
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    for chunk in chunks {
        let text = chunk.get("text").and_then(Value::as_str).unwrap_or("");
        let result = match chunk.get("pipe").and_then(Value::as_str) {
            Some("stdout") => {
                let mut out = stdout.lock();
                out.write_all(text.as_bytes()).and_then(|()| out.flush())
            }
            Some("stderr") => {
                let mut err = stderr.lock();
                err.write_all(text.as_bytes()).and_then(|()| err.flush())
            }
            _ => fail("a chunk's pipe is neither stdout nor stderr"),
        };
        // A closed pipe (the run was aborted) ends the replay quietly.
        if result.is_err() {
            return;
        }
        let delay = chunk.get("delayMs").and_then(Value::as_u64).unwrap_or(0);
        if delay > 0 {
            std::thread::sleep(Duration::from_millis(delay.min(MAX_DELAY_MS)));
        }
    }
}

/// Writes a case's `authFile` where `--auth-config-path` points, with a plain write that makes no folder (the real gogdl
/// opens the file the same way). A failed write is the real gogdl's: one line on stderr, exit 1, nothing on stdout.
fn write_auth_file(auth_file: &Value) {
    let mut args = std::env::args_os().skip(1);
    let target = loop {
        match args.next() {
            Some(arg) if arg == "--auth-config-path" => break args.next(),
            Some(_) => {}
            None => break None,
        }
    };
    let Some(target) = target else {
        fail("authFile is set but no --auth-config-path was given")
    };
    if let Err(e) = std::fs::write(&target, auth_file.to_string()) {
        eprintln!("gamelib-gog-stub: cannot write the auth file: {e}");
        exit(1)
    }
}

/// Writes a case's `manifest` where gogdl keeps manifests (`$GOGDL_CONFIG_PATH/heroic_gogdl/manifests`).
fn write_manifest(name: &str) {
    let root = std::env::var_os("GOGDL_CONFIG_PATH")
        .unwrap_or_else(|| fail("manifest is set but no GOGDL_CONFIG_PATH was given"));
    let folder = PathBuf::from(root).join("heroic_gogdl").join("manifests");
    if let Err(e) =
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(name), "{}"))
    {
        fail(&format!("cannot write the manifest: {e}"));
    }
}

/// Waits until `path` has content, or fails at [`WAIT_LIMIT`].
fn wait_for(path: &Path) {
    let waited = std::time::Instant::now();
    while std::fs::metadata(path).map_or(0, |m| m.len()) == 0 {
        if waited.elapsed() > WAIT_LIMIT {
            fail("the waitFor file never had content");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Sleeps until killed.
fn hold() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Ends this process with the named signal (a name like `SIGTERM`), which nothing here handles.
#[cfg(unix)]
fn raise(signal: &str) -> ! {
    let name = signal.strip_prefix("SIG").unwrap_or(signal);
    let _ = std::process::Command::new("kill")
        .arg(format!("-{name}"))
        .arg(std::process::id().to_string())
        .status();
    // The signal lands while this sleeps.
    hold()
}

#[cfg(not(unix))]
fn raise(_signal: &str) -> ! {
    exit(1)
}

/// A stub variable. Run as comet (its command line opens with `--access-token=`), a `GAMELIB_GOG_STUB_COMET_<NAME>` wins over the
/// plain `GAMELIB_GOG_STUB_<NAME>`, so one process env can name both comet's case and the game's: a Windows launch applies no
/// game-settings env (the TS skips `setupEnvVars` there), which is what otherwise tells the two runs apart.
fn stub_var(name: &str) -> Option<std::ffi::OsString> {
    let comet = std::env::args_os()
        .nth(1)
        .is_some_and(|first| first.to_string_lossy().starts_with("--access-token="));
    comet
        .then(|| std::env::var_os(format!("GAMELIB_GOG_STUB_COMET_{name}")))
        .flatten()
        .or_else(|| std::env::var_os(format!("GAMELIB_GOG_STUB_{name}")))
}

fn main() {
    let case = stub_var("CASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| fail("GAMELIB_GOG_STUB_CASE names no case directory"));
    if let Some(path) = stub_var("SPAWNS") {
        note_spawn(Path::new(&path));
    }
    if let Some(path) = stub_var("RECORD") {
        record(Path::new(&path));
    }
    let chunks = read_json(&case.join("chunks.json"));
    let meta = read_json(&case.join("meta.json"));
    if let Some(auth_file) = meta.get("authFile") {
        write_auth_file(auth_file);
    }
    replay(&chunks);
    if let Some(name) = meta.get("manifest").and_then(Value::as_str) {
        write_manifest(name);
    }
    if meta.get("hold").and_then(Value::as_bool) == Some(true) {
        hold();
    }
    if let Some(path) = meta.get("waitFor").and_then(Value::as_str) {
        wait_for(Path::new(path));
    }
    let exit_info = meta.get("exit");
    if let Some(signal) = exit_info
        .and_then(|e| e.get("signal"))
        .and_then(Value::as_str)
    {
        raise(signal);
    }
    let code = exit_info
        .and_then(|e| e.get("code"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    exit(code as i32)
}
