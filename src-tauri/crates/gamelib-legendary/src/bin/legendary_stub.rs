//! Stand-in for the legendary binary, used only by the flow tests behind feature `harness` (D-28: CI never runs
//! the real legendary). It replays a recorded transcript case directory.
//!
//! The case directory (written by 91-03, or by a test) holds:
//! - `chunks.json`: a JSON array of `{ "pipe": "stdout" | "stderr", "text": string, "delayMs": number }`.
//! - `meta.json`: at least `exit` `{ "code": number | null, "signal": string | null }`. Optional `"hold": true`
//!   makes the stub sleep after the replay until it is killed (the abort tests end it with `run_abort`). The
//!   other keys (`legendaryVersion`, `capturedOn`, `source`, `owedLive`, `argv`, `env`, `redaction`) describe the
//!   capture and are not read here. Optional `"installed"`: a JSON object the stub writes, as the whole of
//!   `installed.json` in `LEGENDARY_CONFIG_PATH`, after the replay and before it holds or exits, as legendary records
//!   the game at the end of a run.
//!
//! A folder in it named like the app the run is for (the second argument) is a case of its own, replayed for that app in
//! its place; the stub also writes the record (below) into it as `record.json`.
//!
//! Environment (test-harness variables; never one of the eight home or config variables):
//! - `GAMELIB_LEGENDARY_STUB_CASE`: the case directory to replay. Required.
//! - `GAMELIB_LEGENDARY_STUB_RECORD`: when set, a file the stub writes first, holding one JSON object
//!   `{ "argv": [...], "legendaryConfigPath": string | null }`: the arguments after the program name and the
//!   `LEGENDARY_CONFIG_PATH` the stub was given.
//!
//! - `GAMELIB_LEGENDARY_STUB_SPAWNS`: when set, a file the stub appends one line to, its own process id, before it
//!   replays anything. Unlike the record (one object, overwritten by every run) it counts spawns, and it names the
//!   pid a shutdown test checks is gone afterwards.
//!
//! Replay: each chunk is written whole to its pipe and flushed, then the stub sleeps `delayMs` capped at
//! [`MAX_DELAY_MS`], so a replayed install of thousands of chunks stays fast. A pipe may coalesce consecutive
//! chunks on the reading side, so chunk-exact parser proofs replay in process (91-11); a test over this binary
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

fn fail(message: &str) -> ! {
    eprintln!("gamelib-legendary-stub: {message}");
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
    let config = std::env::var_os("LEGENDARY_CONFIG_PATH")
        .map(|v| Value::String(v.to_string_lossy().into_owned()))
        .unwrap_or(Value::Null);
    let body = json!({ "argv": argv, "legendaryConfigPath": config });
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

/// Writes `installed.json` where `LEGENDARY_CONFIG_PATH` says legendary keeps it.
fn write_installed(installed: &Value) {
    let Some(config) = std::env::var_os("LEGENDARY_CONFIG_PATH") else {
        fail("the case records an install and LEGENDARY_CONFIG_PATH is not set")
    };
    std::fs::write(
        Path::new(&config).join("installed.json"),
        installed.to_string(),
    )
    .unwrap_or_else(|e| fail(&format!("cannot write installed.json: {e}")));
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

fn main() {
    let case = std::env::var_os("GAMELIB_LEGENDARY_STUB_CASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| fail("GAMELIB_LEGENDARY_STUB_CASE names no case directory"));
    if let Some(path) = std::env::var_os("GAMELIB_LEGENDARY_STUB_SPAWNS") {
        note_spawn(Path::new(&path));
    }
    if let Some(path) = std::env::var_os("GAMELIB_LEGENDARY_STUB_RECORD") {
        record(Path::new(&path));
    }
    // A case for this app alone, in a folder of its name, comes before the case for every app.
    let own = std::env::args_os().nth(2).map(|app| case.join(app));
    let case = match own.filter(|own| own.join("chunks.json").is_file()) {
        Some(own) => {
            record(&own.join("record.json"));
            own
        }
        None => case,
    };
    let chunks = read_json(&case.join("chunks.json"));
    let meta = read_json(&case.join("meta.json"));
    replay(&chunks);
    if let Some(installed) = meta.get("installed") {
        write_installed(installed);
    }
    if meta.get("hold").and_then(Value::as_bool) == Some(true) {
        hold();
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
