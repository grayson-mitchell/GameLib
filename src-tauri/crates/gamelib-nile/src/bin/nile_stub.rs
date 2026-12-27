//! Stand-in for the nile binary, used only by the flow tests behind feature `harness` (D-28: CI never runs the real
//! nile). It prints a scripted transcript and exits with its code (92.2-12 grew it to chunks, delays and a hang).
//!
//! Environment (test-harness variables; never one of the eight home or config variables):
//! - `NILE_STUB_SCRIPT`: a JSON file; every key is optional (empty text, exit 0). Required.
//!   - `stdout`, `stderr`: text printed whole (stdout first), when there is no `chunks`.
//!   - `chunks`: `[{ "pipe": "stdout" | "stderr", "text": string, "delayMs": number }]`, replayed in order instead of
//!     `stdout` and `stderr`. Each chunk is written whole and flushed, then the stub sleeps `delayMs` capped at
//!     [`MAX_DELAY_MS`], so a replayed run of hundreds of chunks stays fast.
//!   - `code`: the exit code.
//!   - `hold`: `true` sleeps after the replay until the process is killed (the same as `NILE_STUB_HANG=1`).
//!   - `files`: `[{ "path": string, "text": string }]`, files written after the replay (absolute paths inside the test's own
//!     folder), as nile writes the game.
//!   - `manifest`: `{ "app": string, "bytes": number[] }`, written after `files` as
//!     `<NILE_CONFIG_PATH>/nile/manifests/<app>.raw`.
//!   - `installed`: a JSON value written as `<NILE_CONFIG_PATH>/nile/installed.json` last, as nile writes its record of the game
//!     when an install ends (so a test proves the run, not a seed, left it). nile writes these three in this order.
//! - `NILE_STUB_HANG`: `1` makes the stub never exit after it has printed; the abort and shutdown tests end it.
//! - `NILE_STUB_RECORD`: when set, a file the stub writes first, holding `{ "argv": [...], "nileConfigPath": string | null }`:
//!   the arguments after the program name and the `NILE_CONFIG_PATH` the stub was given.
//! - `NILE_STUB_SPAWNS`: when set, a file the stub appends one line to, its own process id, before it replays
//!   anything. Unlike the record (one object, overwritten by every run) it counts spawns, and it names the pid a
//!   shutdown test checks is gone afterwards.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::time::Duration;

use serde_json::{json, Value};

/// The longest a chunk's recorded delay is honoured.
const MAX_DELAY_MS: u64 = 5;

fn fail(message: &str) -> ! {
    eprintln!("gamelib-nile-stub: {message}");
    exit(70)
}

fn record(path: &Path) {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let config = std::env::var_os("NILE_CONFIG_PATH")
        .map(|v| Value::String(v.to_string_lossy().into_owned()))
        .unwrap_or(Value::Null);
    let body = json!({ "argv": argv, "nileConfigPath": config });
    std::fs::write(path, body.to_string())
        .unwrap_or_else(|e| fail(&format!("cannot write the record file: {e}")));
}

fn note_spawn(path: &Path) {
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

/// Writes `text` to one pipe and flushes. `false` when the pipe is closed (the run was aborted).
fn print(pipe: &str, text: &str) -> bool {
    let result = match pipe {
        "stdout" => {
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes()).and_then(|()| out.flush())
        }
        "stderr" => {
            let mut err = std::io::stderr().lock();
            err.write_all(text.as_bytes()).and_then(|()| err.flush())
        }
        _ => fail("a chunk's pipe is neither stdout nor stderr"),
    };
    result.is_ok()
}

/// Replays the script's output. A closed pipe ends the replay quietly.
fn replay(script: &Value) {
    if let Some(chunks) = script.get("chunks") {
        let Some(chunks) = chunks.as_array() else {
            fail("chunks is not an array")
        };
        for chunk in chunks {
            let pipe = chunk.get("pipe").and_then(Value::as_str).unwrap_or("");
            let text = chunk.get("text").and_then(Value::as_str).unwrap_or("");
            if !print(pipe, text) {
                return;
            }
            let delay = chunk.get("delayMs").and_then(Value::as_u64).unwrap_or(0);
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay.min(MAX_DELAY_MS)));
            }
        }
        return;
    }
    let out = script.get("stdout").and_then(Value::as_str).unwrap_or("");
    let err = script.get("stderr").and_then(Value::as_str).unwrap_or("");
    if print("stdout", out) {
        print("stderr", err);
    }
}

/// `<NILE_CONFIG_PATH>/nile`.
fn nile_dir(key: &str) -> PathBuf {
    let config = std::env::var_os("NILE_CONFIG_PATH")
        .unwrap_or_else(|| fail(&format!("`{key}` needs NILE_CONFIG_PATH")));
    Path::new(&config).join("nile")
}

/// Writes one file, with its folders.
fn write(path: &Path, bytes: &[u8]) {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, bytes))
        .unwrap_or_else(|e| fail(&format!("cannot write a scripted file: {e}")));
}

/// What the script has nile leave behind: the game's files, its manifest, its record.
fn leave(script: &Value) {
    for file in script
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let path = file.get("path").and_then(Value::as_str).unwrap_or("");
        let text = file.get("text").and_then(Value::as_str).unwrap_or("");
        write(Path::new(path), text.as_bytes());
    }
    if let Some(manifest) = script.get("manifest") {
        let app = manifest.get("app").and_then(Value::as_str).unwrap_or("");
        let bytes: Vec<u8> = serde_json::from_value(manifest["bytes"].clone())
            .unwrap_or_else(|e| fail(&format!("`manifest.bytes` is not bytes: {e}")));
        let dir = nile_dir("manifest").join("manifests");
        write(&dir.join(format!("{app}.raw")), &bytes);
    }
    if let Some(installed) = script.get("installed") {
        let path = nile_dir("installed").join("installed.json");
        write(&path, installed.to_string().as_bytes());
    }
}

/// Sleeps until killed.
fn hold() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn main() {
    let script = std::env::var_os("NILE_STUB_SCRIPT")
        .unwrap_or_else(|| fail("NILE_STUB_SCRIPT names no script file"));
    if let Some(path) = std::env::var_os("NILE_STUB_SPAWNS") {
        note_spawn(Path::new(&path));
    }
    if let Some(path) = std::env::var_os("NILE_STUB_RECORD") {
        record(Path::new(&path));
    }
    let text = std::fs::read_to_string(&script)
        .unwrap_or_else(|e| fail(&format!("cannot read the script: {e}")));
    let script: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| fail(&format!("the script is not JSON: {e}")));
    replay(&script);
    leave(&script);
    let hang = std::env::var_os("NILE_STUB_HANG").is_some_and(|v| v == "1")
        || script.get("hold").and_then(Value::as_bool) == Some(true);
    if hang {
        hold();
    }
    let code = script.get("code").and_then(Value::as_i64).unwrap_or(0);
    exit(code as i32)
}
