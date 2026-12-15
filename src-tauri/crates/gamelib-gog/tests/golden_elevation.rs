//! The Rust replay of `golden/elevation` (92-11 recorded it from the TypeScript `windowsElevation.ts` and the shared
//! `powershellLiteral.ts`, D-13): every vector of every file, through `gamelib_gog::elevation`.
//!
//! The quoting builders are replayed through the one shared single-quote escaper (`call_runner::powershell_literal`
//! in `gamelib-launch`); this crate has no second one, and `toPowerShellLiteral.json` is replayed through that
//! function directly. The two run files replay the whole runner over a scripted [`ElevatedSpawn`]: what each run
//! handed to `powershell` (argv and working directory), the scripted exit codes consumed, the answer, and the log
//! lines in order (level, prefix, text). A long string is recorded as a digest (`length`, `utf8Bytes`, `sha256`) and
//! compared as one, and an argument written `{repeat, count}` is expanded before the call.
//!
//! The file count must equal the MANIFEST's, and the vector count the MANIFEST's floor; a tempdir copy of a case
//! with one expected value edited fails naming the vector.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use common::{RecordingLog, Rig};
use gamelib_gog::elevation::{
    batch_statement, elevated_start_process_args, gog_uninstall_step, js_length, path_literal,
    powershell_command_args, run_elevated_steps, run_elevated_steps_with_retry,
    start_process_argument_list, start_process_statement, windows_argument, ElevatedFuture,
    ElevatedSpawn, ElevatedStep, ElevationError, StartProcessOpts,
};
use gamelib_gog::testing::{
    assert_floor, elevated_line_without_path, golden_cases_in, golden_dir, manifest_of,
};
use gamelib_launch::runner::call_runner;
use gamelib_launch::runner::spawn_async::SpawnAsyncResult;
use serde_json::{json, Value};

/// The vectors of `runElevatedSteps.json`, measured (the tracer's file).
const RUN_STEPS_VECTORS: usize = 18;
/// The plan's floor for the vectors every file replays together (the MANIFEST's own count is higher).
const ELEVATION_VECTOR_FLOOR: usize = 80;

// ---------------------------------------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), for the digests the recording stands long strings for. The crate has no digest dependency.
// ---------------------------------------------------------------------------------------------------------

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (slot, add) in h.iter_mut().zip(v) {
            *slot = slot.wrapping_add(add);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

#[test]
fn elevation_replay_digest_matches_the_fips_vectors() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

// ---------------------------------------------------------------------------------------------------------
// Reading a vector
// ---------------------------------------------------------------------------------------------------------

/// One argument: a string, or `{repeat, count}` for the long ones the recording stands a digest for.
fn expand(value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Object(map) => {
            let unit = map
                .get("repeat")
                .and_then(Value::as_str)
                .ok_or("repeat is not a string")?;
            let count = map
                .get("count")
                .and_then(Value::as_u64)
                .ok_or("count is not a number")?;
            Ok(unit.repeat(count as usize))
        }
        other => Err(format!(
            "an argument that is neither text nor a repeat: {other}"
        )),
    }
}

fn step_of(value: &Value) -> Result<ElevatedStep, String> {
    Ok(ElevatedStep {
        file_path: value["filePath"].as_str().ok_or("filePath")?.to_string(),
        args: value["args"]
            .as_array()
            .ok_or("args")?
            .iter()
            .map(expand)
            .collect::<Result<_, _>>()?,
        working_directory: value
            .get("workingDirectory")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn steps_of(value: &Value) -> Result<Vec<ElevatedStep>, String> {
    value
        .as_array()
        .ok_or("steps")?
        .iter()
        .map(step_of)
        .collect()
}

/// `actual` against a recorded text: the text itself, or its digest.
fn same_text(what: &str, actual: &str, expected: &Value) -> Result<(), String> {
    match expected {
        Value::String(text) => {
            if actual == text {
                Ok(())
            } else {
                Err(format!("{what}: got {actual:?}, recorded {text:?}"))
            }
        }
        Value::Object(map) => {
            let want_length = map.get("length").and_then(Value::as_u64).ok_or("length")?;
            let want_bytes = map
                .get("utf8Bytes")
                .and_then(Value::as_u64)
                .ok_or("utf8Bytes")?;
            let want_hash = map.get("sha256").and_then(Value::as_str).ok_or("sha256")?;
            let got = (
                js_length(actual) as u64,
                actual.len() as u64,
                sha256_hex(actual.as_bytes()),
            );
            if got == (want_length, want_bytes, want_hash.to_string()) {
                Ok(())
            } else {
                Err(format!(
                    "{what}: got length {} utf8Bytes {} sha256 {}, recorded length {want_length} utf8Bytes {want_bytes} sha256 {want_hash}",
                    got.0, got.1, got.2
                ))
            }
        }
        other => Err(format!(
            "{what}: a recorded value that is neither text nor a digest: {other}"
        )),
    }
}

fn same_json(what: &str, actual: &Value, expected: &Value) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{what}: got {actual}, recorded {expected}"))
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted spawn
// ---------------------------------------------------------------------------------------------------------

struct Scripted {
    codes: Mutex<VecDeque<Value>>,
    consumed: Mutex<Vec<Value>>,
    calls: Mutex<Vec<(Vec<String>, Option<String>)>>,
}

impl Scripted {
    fn new(codes: &Value) -> Result<Scripted, String> {
        Ok(Scripted {
            codes: Mutex::new(codes.as_array().ok_or("codes")?.iter().cloned().collect()),
            consumed: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
        })
    }
}

impl ElevatedSpawn for Scripted {
    fn spawn<'a>(&'a self, args: Vec<String>, cwd: Option<String>) -> ElevatedFuture<'a> {
        Box::pin(async move {
            self.calls.lock().unwrap().push((args, cwd));
            let Some(next) = self.codes.lock().unwrap().pop_front() else {
                // More spawns than the recording had: the call list differs, and the case fails on it.
                return Err(ElevationError::Spawn);
            };
            if next["reject"] == json!(true) {
                self.consumed.lock().unwrap().push(json!("reject"));
                return Err(ElevationError::Spawn);
            }
            self.consumed.lock().unwrap().push(next["code"].clone());
            Ok(SpawnAsyncResult {
                code: next["code"].as_i64().map(|c| c as i32),
                stdout: String::new(),
                stderr: next["stderr"].as_str().unwrap_or_default().to_string(),
                timed_out: false,
                aborted: false,
            })
        })
    }
}

/// The log lines a run added, as `(level, prefix, text)` with the level in the recording's lower case.
fn new_logs(log: &RecordingLog, from: usize) -> Vec<(String, String, String)> {
    log.all()
        .into_iter()
        .skip(from)
        .map(|line| {
            let (level, rest) = line.split_once(" [").expect("a general log line");
            let (prefix, text) = rest.split_once("] ").expect("a general log line");
            (level.to_lowercase(), prefix.to_string(), text.to_string())
        })
        .collect()
}

/// A recorded log text as Rust writes it (`gog-elevated-log-names-no-path`): a `Running elevated` line says `<path>` where the TS
/// named the program. A line too long to record is a digest; it is matched to the TS line of one of the run's steps (the
/// digest must be that line's, so the recording is still what anchors it) and expected as that line says `<path>`.
fn recorded_text(recorded: &Value, steps: &[ElevatedStep]) -> Value {
    match recorded {
        Value::String(line) => json!(elevated_line_without_path(line)),
        Value::Object(map) => {
            for step in steps {
                let line = format!(
                    "Running elevated {} {}",
                    step.file_path,
                    step.args.join(" ")
                );
                if map.get("sha256").and_then(Value::as_str)
                    == Some(sha256_hex(line.as_bytes()).as_str())
                {
                    return json!(elevated_line_without_path(&line));
                }
            }
            recorded.clone()
        }
        _ => recorded.clone(),
    }
}

fn same_logs(
    actual: &[(String, String, String)],
    expected: &Value,
    steps: &[ElevatedStep],
) -> Result<(), String> {
    let want = expected.as_array().ok_or("logs")?;
    if actual.len() != want.len() {
        return Err(format!(
            "logs: {} lines, recorded {}: {actual:?}",
            actual.len(),
            want.len()
        ));
    }
    for (at, ((level, prefix, text), recorded)) in actual.iter().zip(want).enumerate() {
        same_json(
            &format!("logs[{at}].level"),
            &json!(level),
            &recorded["level"],
        )?;
        same_json(
            &format!("logs[{at}].prefix"),
            &json!(prefix),
            &recorded["prefix"],
        )?;
        // `gog-elevated-log-names-no-path`: the `Running elevated` line says `<path>` where the TS named the program.
        let want = recorded_text(&recorded["text"], steps);
        same_text(&format!("logs[{at}].text"), text, &want)?;
    }
    Ok(())
}

/// The recorded `spawns` against the calls the run made: command, argv, `windowsHide` and `cwd`. The command and
/// `windowsHide` are the production spawn's own ([`SpawnAsyncElevation`]), checked there.
fn same_spawns(calls: &[(Vec<String>, Option<String>)], expected: &Value) -> Result<(), String> {
    let want = expected.as_array().ok_or("spawns")?;
    if calls.len() != want.len() {
        return Err(format!(
            "spawns: {} calls, recorded {}",
            calls.len(),
            want.len()
        ));
    }
    for (at, ((args, cwd), recorded)) in calls.iter().zip(want).enumerate() {
        same_json(
            &format!("spawns[{at}].command"),
            &json!("powershell"),
            &recorded["command"],
        )?;
        let argv = recorded["argv"].as_array().ok_or("argv")?;
        if args.len() != argv.len() {
            return Err(format!(
                "spawns[{at}].argv: {} words, recorded {}",
                args.len(),
                argv.len()
            ));
        }
        for (index, (word, recorded_word)) in args.iter().zip(argv).enumerate() {
            same_text(&format!("spawns[{at}].argv[{index}]"), word, recorded_word)?;
        }
        let mut options = serde_json::Map::new();
        options.insert("windowsHide".to_string(), json!(true));
        if let Some(cwd) = cwd {
            options.insert("cwd".to_string(), json!(cwd));
        }
        same_json(
            &format!("spawns[{at}].options"),
            &Value::Object(options),
            &recorded["options"],
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// runElevatedSteps
// ---------------------------------------------------------------------------------------------------------

async fn replay_run_elevated_steps(
    rig: &(Rig, std::sync::Arc<RecordingLog>),
    vector: &Value,
) -> Result<(), String> {
    let (rig, log) = rig;
    let steps = steps_of(&vector["input"]["steps"])?;
    let spawn = Scripted::new(&vector["input"]["codes"])?;
    let from = log.all().len();
    let outcome = run_elevated_steps(&rig.ctx, &spawn, &steps).await;
    let out = &vector["output"];

    let got_result = match outcome {
        Ok(run) => json!({ "spawns": run.spawns, "failed": run.failed }),
        // The harness named the rejection `spawn failed`.
        Err(ElevationError::Spawn) => json!({ "threw": "spawn failed" }),
    };
    same_json("result", &got_result, &out["result"])?;

    let calls = spawn.calls.lock().unwrap().clone();
    same_spawns(&calls, &out["spawns"])?;
    same_json(
        "codes",
        &Value::Array(spawn.consumed.lock().unwrap().clone()),
        &out["codes"],
    )?;

    // The statement the first spawn carried, and the batch the run built.
    let statement_length = calls
        .first()
        .and_then(|(args, _)| args.get(3))
        .map(|statement| json!(js_length(statement)))
        .unwrap_or(Value::Null);
    same_json(
        "statementLength",
        &statement_length,
        &out["statementLength"],
    )?;
    let batch_length = if steps.len() > 1 {
        json!(js_length(&batch_statement(&steps, true)))
    } else {
        Value::Null
    };
    same_json("batchLength", &batch_length, &out["batchLength"])?;

    same_logs(&new_logs(log, from), &out["logs"], &steps)
}

// ---------------------------------------------------------------------------------------------------------
// runElevatedStepsWithRetry
// ---------------------------------------------------------------------------------------------------------

async fn replay_retry(
    rig: &(Rig, std::sync::Arc<RecordingLog>),
    vector: &Value,
) -> Result<(), String> {
    let (rig, log) = rig;
    let steps = steps_of(&vector["input"]["steps"])?;
    let spawn = Scripted::new(&vector["input"]["codes"])?;
    let mut answers: VecDeque<bool> = vector["input"]["answers"]
        .as_array()
        .ok_or("answers")?
        .iter()
        .map(|a| a.as_bool().unwrap_or(false))
        .collect();
    let asks = std::cell::Cell::new(0usize);
    let from = log.all().len();
    let outcome = run_elevated_steps_with_retry(&rig.ctx, &spawn, &steps, || {
        asks.set(asks.get() + 1);
        // Past the script the answer is the safe decline.
        let answer = answers.pop_front().unwrap_or(false);
        async move { answer }
    })
    .await;
    let out = &vector["output"];
    let got_result = match outcome {
        Ok(run) => json!({ "spawns": run.spawns, "failed": run.failed, "attempts": run.attempts }),
        Err(ElevationError::Spawn) => json!({ "threw": "spawn failed" }),
    };
    same_json("result", &got_result, &out["result"])?;
    same_json("asks", &json!(asks.get()), &out["asks"])?;
    let calls = spawn.calls.lock().unwrap().clone();
    same_spawns(&calls, &out["spawns"])?;
    same_json(
        "codes",
        &Value::Array(spawn.consumed.lock().unwrap().clone()),
        &out["codes"],
    )?;
    same_logs(&new_logs(log, from), &out["logs"], &steps)
}

// ---------------------------------------------------------------------------------------------------------
// The pure builders
// ---------------------------------------------------------------------------------------------------------

fn opts_of(value: &Value) -> StartProcessOpts {
    StartProcessOpts {
        elevate: value["elevate"].as_bool().unwrap_or(false),
        hidden: value["hidden"].as_bool().unwrap_or(false),
    }
}

/// The recorded harness read the `-EncodedCommand` word out of the statement with a pattern that wants at least one
/// base64 character, and threw this text when it found none.
const NO_ENCODED: &str = "no -EncodedCommand in statement";

fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let value = |c: u8| -> Result<u32, String> {
        match c {
            b'A'..=b'Z' => Ok(u32::from(c - b'A')),
            b'a'..=b'z' => Ok(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(c - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("not base64: {}", char::from(c))),
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

fn replay_batch(vector: &Value) -> Result<(), String> {
    let steps = steps_of(&vector["input"]["steps"])?;
    let elevate = vector["input"]["opts"]["elevate"]
        .as_bool()
        .unwrap_or(false);
    let statement = batch_statement(&steps, elevate);
    let out = &vector["output"];
    let encoded = statement
        .split_once("'-EncodedCommand','")
        .and_then(|(_, rest)| rest.split_once('\''))
        .map(|(encoded, _)| encoded)
        .filter(|encoded| {
            !encoded.is_empty()
                && encoded
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
        });
    let Some(encoded) = encoded else {
        return same_json("threw", &json!(NO_ENCODED), &out["threw"]);
    };
    if out.get("threw").is_some() {
        return Err(format!(
            "threw: recorded {}, but the batch has an encoded command",
            out["threw"]
        ));
    }
    same_text("statement", &statement, &out["statement"])?;
    same_json("length", &json!(js_length(&statement)), &out["length"])?;
    same_json("utf8Bytes", &json!(statement.len()), &out["utf8Bytes"])?;
    same_text("encoded", encoded, &out["encoded"])?;
    let raw = base64_decode(encoded)?;
    let units: Vec<u16> = raw
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let script = String::from_utf16(&units).map_err(|_| "the script is not UTF-16".to_string())?;
    let lines: Vec<&str> = script.split('\n').collect();
    let want = out["lines"].as_array().ok_or("lines")?;
    if lines.len() != want.len() {
        return Err(format!(
            "lines: {} lines, recorded {}",
            lines.len(),
            want.len()
        ));
    }
    for (at, (line, recorded)) in lines.iter().zip(want).enumerate() {
        same_text(&format!("lines[{at}]"), line, recorded)?;
    }
    Ok(())
}

fn string_vec(value: &Value, what: &str) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or_else(|| what.to_string())?
        .iter()
        .map(expand)
        .collect()
}

fn replay_pure(name: &str, vector: &Value) -> Result<(), String> {
    let input = &vector["input"];
    let out = &vector["output"];
    match name {
        "toPowerShellLiteral" => same_text(
            "output",
            &call_runner::powershell_literal(input["value"].as_str().ok_or("value")?),
            out,
        ),
        "toPowerShellPathLiteral" => same_text(
            "output",
            &path_literal(input["value"].as_str().ok_or("value")?),
            out,
        ),
        "toWindowsArgument" => same_text(
            "output",
            &windows_argument(input["value"].as_str().ok_or("value")?),
            out,
        ),
        "toStartProcessArgumentList" => same_text(
            "output",
            &start_process_argument_list(&string_vec(&input["args"], "args")?),
            out,
        ),
        "startProcessStatement" => same_text(
            "output",
            &start_process_statement(&step_of(&input["step"])?, opts_of(&input["opts"])),
            out,
        ),
        "elevatedStartProcessArgs" => same_json(
            "output",
            &json!(elevated_start_process_args(&step_of(&input["step"])?)),
            out,
        ),
        "powershellCommandArgs" => same_json(
            "output",
            &json!(powershell_command_args(
                input["statement"].as_str().ok_or("statement")?
            )),
            out,
        ),
        "gogUninstallStep" => {
            let step = gog_uninstall_step(
                input["uninstallerPath"].as_str().ok_or("uninstallerPath")?,
                input["productId"].as_str().ok_or("productId")?,
                input["installDirectory"]
                    .as_str()
                    .ok_or("installDirectory")?,
            );
            same_json(
                "output",
                &json!({ "filePath": step.file_path, "args": step.args }),
                out,
            )
        }
        "batchStatement" => replay_batch(vector),
        other => Err(format!("{other}: no replay for this file")),
    }
}

async fn replay_case(name: &str, case: &Value) -> Result<usize, String> {
    let vectors = case["vectors"]
        .as_array()
        .ok_or_else(|| format!("{name}: no vectors"))?;
    let rig = Rig::logged();
    for vector in vectors {
        let id = vector["id"].as_str().unwrap_or("?");
        let replayed = match name {
            "runElevatedSteps" => replay_run_elevated_steps(&rig, vector).await,
            "runElevatedStepsWithRetry" => replay_retry(&rig, vector).await,
            other => replay_pure(other, vector),
        };
        replayed.map_err(|e| format!("{name}/{id}: {e}"))?;
    }
    Ok(vectors.len())
}

/// Replays the named files of a directory; the count of vectors compared.
async fn replay_files(dir: &Path, names: &[&str]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in golden_cases_in(dir) {
        if names.contains(&name.as_str()) {
            compared += replay_case(&name, &case).await?;
        }
    }
    Ok(compared)
}

async fn replay_file(name: &str) -> usize {
    let compared = replay_files(&golden_dir("elevation"), &[name])
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    println!("golden/elevation {name} compared {compared}");
    compared
}

#[tokio::test]
async fn golden_elevation_run_elevated_steps_replays_through_the_batched_encoded_form() {
    let compared = replay_file("runElevatedSteps").await;
    assert_eq!(compared, RUN_STEPS_VECTORS);
    assert_floor(
        "golden/elevation runElevatedSteps",
        compared,
        RUN_STEPS_VECTORS,
    );
}

#[tokio::test]
async fn golden_elevation_run_elevated_steps_with_retry_replays() {
    assert!(replay_file("runElevatedStepsWithRetry").await > 0);
}

#[tokio::test]
async fn golden_elevation_batch_statement_replays() {
    assert!(replay_file("batchStatement").await > 0);
}

#[tokio::test]
async fn golden_elevation_elevated_start_process_args_replays() {
    assert!(replay_file("elevatedStartProcessArgs").await > 0);
}

#[tokio::test]
async fn golden_elevation_gog_uninstall_step_replays() {
    assert!(replay_file("gogUninstallStep").await > 0);
}

#[tokio::test]
async fn golden_elevation_command_args_replays() {
    assert!(replay_file("powershellCommandArgs").await > 0);
}

#[tokio::test]
async fn golden_elevation_start_process_statement_replays() {
    assert!(replay_file("startProcessStatement").await > 0);
}

#[tokio::test]
async fn golden_elevation_literal_replays() {
    assert!(replay_file("toPowerShellLiteral").await > 0);
}

#[tokio::test]
async fn golden_elevation_path_literal_replays() {
    assert!(replay_file("toPowerShellPathLiteral").await > 0);
}

#[tokio::test]
async fn golden_elevation_argument_list_replays() {
    assert!(replay_file("toStartProcessArgumentList").await > 0);
}

#[tokio::test]
async fn golden_elevation_windows_argument_replays() {
    assert!(replay_file("toWindowsArgument").await > 0);
}

/// Every file, together: the file count is the MANIFEST's, the vector count its own, and the plan's floor of 80
/// holds. A file nobody replays fails here too (`replay_case` refuses a name it does not know).
#[tokio::test]
async fn golden_elevation_replays_every_file_to_the_manifest_floor() {
    let dir = golden_dir("elevation");
    let (files, floor) = manifest_of(&dir);
    assert_eq!(files, 11);
    assert_eq!(floor, files);
    let cases = golden_cases_in(&dir);
    assert_eq!(cases.len(), files, "the files of golden/elevation");
    let mut compared = 0;
    for (name, case) in &cases {
        compared += replay_case(name, case)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("MANIFEST.json")).unwrap()).unwrap();
    assert_eq!(
        compared as u64,
        manifest["vectors"].as_u64().unwrap(),
        "the vectors of the MANIFEST"
    );
    assert_floor("golden/elevation", compared, ELEVATION_VECTOR_FLOOR);
}

#[tokio::test]
async fn golden_elevation_replay_of_an_edited_copy_fails_naming_the_vector() {
    let dir = tempfile::tempdir().unwrap();
    let source = golden_dir("elevation").join("runElevatedSteps.json");
    let mut case: Value = serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    let at = case["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .position(|v| v["id"] == "three-steps-one-spawn")
        .unwrap();
    // One character of the recorded encoded script, changed.
    let argv = case["vectors"][at]["output"]["spawns"][0]["argv"][3]
        .as_str()
        .unwrap()
        .replacen("UwB0AGEA", "UwB0AGEB", 1);
    case["vectors"][at]["output"]["spawns"][0]["argv"][3] = json!(argv);
    std::fs::write(
        dir.path().join("runElevatedSteps.json"),
        serde_json::to_string(&case).unwrap(),
    )
    .unwrap();
    let err = replay_files(dir.path(), &["runElevatedSteps"])
        .await
        .expect_err("an edited recording must fail");
    assert!(
        err.contains("three-steps-one-spawn") && err.contains("argv[3]"),
        "{err}"
    );
}
