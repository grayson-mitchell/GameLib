//! Stand-in for the nile binary, used only by the flow tests behind feature `harness` (D-28: CI never runs the real
//! nile). It prints a scripted transcript and exits with its code (92.2-12 grows it).
//!
//! Environment (test-harness variables; never one of the eight home or config variables):
//! - `NILE_STUB_SCRIPT`: a JSON file `{ "stdout": string, "stderr": string, "code": number }`; every key is optional
//!   (empty text, exit 0). Required.
//! - `NILE_STUB_RECORD`: when set, a file the stub writes first, holding `{ "argv": [...], "nileConfigPath": string | null }`:
//!   the arguments after the program name and the `NILE_CONFIG_PATH` the stub was given.

use std::io::Write;
use std::path::Path;
use std::process::exit;

use serde_json::{json, Value};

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

fn main() {
    let script = std::env::var_os("NILE_STUB_SCRIPT")
        .unwrap_or_else(|| fail("NILE_STUB_SCRIPT names no script file"));
    if let Some(path) = std::env::var_os("NILE_STUB_RECORD") {
        record(Path::new(&path));
    }
    let text = std::fs::read_to_string(&script)
        .unwrap_or_else(|e| fail(&format!("cannot read the script: {e}")));
    let script: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| fail(&format!("the script is not JSON: {e}")));
    let out = script.get("stdout").and_then(Value::as_str).unwrap_or("");
    let err = script.get("stderr").and_then(Value::as_str).unwrap_or("");
    // A closed pipe (the run was aborted) ends the replay quietly.
    let _ = std::io::stdout().write_all(out.as_bytes());
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().write_all(err.as_bytes());
    let _ = std::io::stderr().flush();
    let code = script.get("code").and_then(Value::as_i64).unwrap_or(0);
    exit(code as i32)
}
